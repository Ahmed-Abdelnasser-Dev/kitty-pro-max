use std::fs;
use std::path::PathBuf;

use kpm_core::{
    CockpitSnapshot, DaemonCommand, DaemonResponse, DockEdge, DockSize, FakeKittyPort, KittyPort,
    LaunchDockRequest, LayoutPreset, Pane, PaneRole, Workspace,
};
use kpm_daemon::daemon::{DaemonConfig, DaemonEngine};
use kpm_daemon::persistence::WorkspaceConfigStore;
use tempfile::TempDir;

#[test]
fn restores_saved_workspaces_in_their_root_dirs_and_filters_chrome_docks() {
    let temp = TempDir::new().expect("tempdir");
    let config_path = temp.path().join("workspaces.toml");
    let dir_alpha = temp.path().join("alpha");
    let dir_beta = temp.path().join("beta");
    fs::create_dir_all(&dir_alpha).expect("create alpha");
    fs::create_dir_all(&dir_beta).expect("create beta");

    let store = WorkspaceConfigStore::new(&config_path);
    store
        .save(
            &[
                Workspace {
                    id: "ws-1".into(),
                    name: "alpha".into(),
                    root_dir: dir_alpha.clone(),
                    kitty_tab_id: None,
                    layout: LayoutPreset::Split70_30,
                    panes: vec![Pane {
                        id: "pane-1".into(),
                        title: "Shell".into(),
                        role: PaneRole::Shell,
                        kitty_window_id: None,
                        cwd: Some(dir_alpha.clone()),
                    }],
                },
                Workspace {
                    id: "ws-2".into(),
                    name: "beta".into(),
                    root_dir: dir_beta.clone(),
                    kitty_tab_id: None,
                    layout: LayoutPreset::Split50_50,
                    panes: vec![
                        Pane {
                            id: "pane-2".into(),
                            title: "Shell".into(),
                            role: PaneRole::Shell,
                            kitty_window_id: None,
                            cwd: Some(dir_beta.clone()),
                        },
                        Pane {
                            id: "pane-3".into(),
                            title: "Editor".into(),
                            role: PaneRole::Editor,
                            kitty_window_id: None,
                            cwd: Some(dir_beta.clone()),
                        },
                    ],
                },
            ],
            Some("ws-2"),
        )
        .expect("seed workspaces.toml");

    let fake_kitty = FakeKittyPort::with_initial_workspace("startup", temp.path());
    let dock_id = fake_kitty
        .launch_dock(&LaunchDockRequest {
            edge: DockEdge::Left,
            size: DockSize::Cells(26),
            skip_focus: true,
            title: Some("rail".into()),
            cwd: None,
            command: vec!["kpm-ui".into()],
            env: vec![],
        })
        .expect("launch chrome rail dock");

    let engine = DaemonEngine::bootstrap(
        fake_kitty,
        DaemonConfig {
            workspaces_config_path: config_path,
            seed_roots: vec![],
            home_dir: Some(temp.path().to_path_buf()),
            default_workspace_dir: Some(temp.path().to_path_buf()),
            chrome_window_ids: vec![dock_id],
        },
    )
    .expect("bootstrap daemon");

    let snap: CockpitSnapshot = engine.snapshot();
    assert_eq!(snap.active_workspace_id.as_deref(), Some("ws-2"));
    assert_eq!(snap.workspaces.len(), 2);

    assert_eq!(snap.workspaces[0].name, "alpha");
    assert_eq!(snap.workspaces[0].root_dir, dir_alpha);
    assert!(!snap.workspaces[0].is_active);
    assert_eq!(snap.workspaces[0].panes.len(), 1);

    assert_eq!(snap.workspaces[1].name, "beta");
    assert_eq!(snap.workspaces[1].root_dir, dir_beta);
    assert!(snap.workspaces[1].is_active);
    assert_eq!(snap.workspaces[1].panes.len(), 2);

    // Chrome dock window must NEVER appear in any workspace pane list even though Kitty ls includes it on the active tab.
    for ws in &snap.workspaces {
        assert!(
            ws.panes.iter().all(|p| p.kitty_window_id != Some(dock_id)),
            "chrome dock leaked into workspace {}",
            ws.name
        );
    }

    // Verify KittyPort state matches restored tabs and active focus.
    let os_windows = engine.kitty().ls().expect("kitty ls");
    assert_eq!(os_windows[0].workspaces.len(), 2);
    let active_tab = os_windows[0]
        .workspaces
        .iter()
        .find(|w| w.is_active)
        .expect("active kitty tab");
    assert_eq!(active_tab.title, "beta");
    assert_eq!(active_tab.panes[0].cwd.as_deref(), Some(dir_beta.as_path()));
}

#[test]
fn switches_and_creates_workspaces_with_basename_default_and_persists() {
    let temp = TempDir::new().expect("tempdir");
    let config_path = temp.path().join("workspaces.toml");
    let seed_prog = temp.path().join("Programming");
    let seed_proj = temp.path().join("Projects");
    let portfolio_dir = seed_prog.join("portfolio");
    let studio_dir = seed_proj.join("Fake MC Studio");
    fs::create_dir_all(&portfolio_dir).expect("create portfolio");
    fs::create_dir_all(&studio_dir).expect("create studio");

    let fake_kitty = FakeKittyPort::with_initial_workspace("initial", &portfolio_dir);
    let mut engine = DaemonEngine::bootstrap(
        fake_kitty,
        DaemonConfig {
            workspaces_config_path: config_path.clone(),
            seed_roots: vec![seed_prog, seed_proj],
            home_dir: Some(temp.path().to_path_buf()),
            default_workspace_dir: Some(portfolio_dir.clone()),
            chrome_window_ids: vec![],
        },
    )
    .expect("bootstrap default workspace");

    let initial_snap = engine.snapshot();
    assert_eq!(initial_snap.workspaces.len(), 1);
    let first_id = initial_snap.workspaces[0].id.clone();
    assert_eq!(initial_snap.workspaces[0].name, "portfolio");
    assert_eq!(initial_snap.folder_suggestions.len(), 2);

    // Create workspace with blank name -> defaults to folder basename "Fake MC Studio".
    let outcome = engine.handle_command(DaemonCommand::CreateWorkspace {
        root_dir: studio_dir.clone(),
        name: Some("   ".into()),
    });
    assert_eq!(outcome.response, DaemonResponse::Ok);
    assert!(outcome.mutated);

    let after_create = engine.snapshot();
    assert_eq!(after_create.workspaces.len(), 2);
    let second_ws = &after_create.workspaces[1];
    assert_eq!(second_ws.name, "Fake MC Studio");
    assert_eq!(second_ws.root_dir, studio_dir);
    assert!(second_ws.is_active);
    let second_id = second_ws.id.clone();

    // Create workspace with explicit custom name and arbitrary typed path.
    let custom_dir = PathBuf::from("/tmp/custom-typed-workspace");
    let outcome = engine.handle_command(DaemonCommand::CreateWorkspace {
        root_dir: custom_dir.clone(),
        name: Some("Custom App".into()),
    });
    assert_eq!(outcome.response, DaemonResponse::Ok);
    let after_custom = engine.snapshot();
    assert_eq!(after_custom.workspaces.len(), 3);
    assert_eq!(after_custom.workspaces[2].name, "Custom App");
    assert_eq!(after_custom.workspaces[2].root_dir, custom_dir);

    // Switch back to the first workspace and verify Kitty tab focus updated.
    let switch_outcome = engine.handle_command(DaemonCommand::SwitchWorkspace {
        workspace_id: first_id.clone(),
    });
    assert_eq!(switch_outcome.response, DaemonResponse::Ok);
    assert!(switch_outcome.mutated);

    let after_switch = engine.snapshot();
    assert_eq!(after_switch.active_workspace_id.as_deref(), Some(first_id.as_str()));
    assert!(after_switch.workspaces[0].is_active);
    assert!(!after_switch.workspaces[1].is_active);

    let os_windows = engine.kitty().ls().expect("kitty ls");
    let active_kitty_tab = os_windows[0]
        .workspaces
        .iter()
        .find(|w| w.is_active)
        .expect("active kitty tab");
    assert_eq!(Some(active_kitty_tab.id), after_switch.workspaces[0].kitty_tab_id);

    // Verify workspaces.toml persisted all 3 workspaces and the active workspace.
    let persisted = WorkspaceConfigStore::new(&config_path)
        .load()
        .expect("reload workspaces.toml");
    assert_eq!(persisted.workspaces.len(), 3);
    assert_eq!(persisted.active_workspace_id.as_deref(), Some(first_id.as_str()));
    assert_eq!(persisted.workspaces[1].id, second_id);
    assert_eq!(persisted.workspaces[1].name, "Fake MC Studio");
}
