use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use tony_core::{
    CockpitSnapshot, ConfirmTarget, DaemonCommand, DaemonResponse, DockEdge, DockSize,
    FakeKittyPort, FakeToolResolver, KittyPort, LaunchDockRequest, LayoutPreset, Pane, PaneRole,
    PaneTarget, Workspace,
};
use tony_daemon::daemon::{DaemonConfig, DaemonEngine, startup_dock_requests};
use tony_daemon::persistence::WorkspaceConfigStore;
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
                    layout_tree: None,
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
                    layout_tree: None,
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
            command: vec!["tony-ui".into()],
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
            ..DaemonConfig::default()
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
            ..DaemonConfig::default()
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

#[test]
fn manages_panes_focus_add_rename_folder_swap_main_and_magnify_with_persistence() {
    let temp = TempDir::new().expect("tempdir");
    let config_path = temp.path().join("workspaces.toml");
    let alpha_dir = temp.path().join("alpha");
    let new_alpha_dir = temp.path().join("alpha-v2");
    fs::create_dir_all(&alpha_dir).expect("create alpha");
    fs::create_dir_all(&new_alpha_dir).expect("create alpha-v2");

    let tools = Arc::new(
        FakeToolResolver::new()
            .with_binary("claude", "/fake/bin/claude")
            .with_binary("gemini", "/fake/bin/gemini")
            .with_binary("codex", "/fake/bin/codex"),
    );
    let fake_kitty = FakeKittyPort::with_initial_workspace("alpha", &alpha_dir);
    let mut engine = DaemonEngine::bootstrap_with_tools(
        fake_kitty,
        DaemonConfig {
            workspaces_config_path: config_path.clone(),
            seed_roots: vec![],
            home_dir: Some(temp.path().to_path_buf()),
            default_workspace_dir: Some(alpha_dir.clone()),
            chrome_window_ids: vec![],
            ..DaemonConfig::default()
        },
        tools,
    )
    .expect("bootstrap daemon");

    let snap0 = engine.snapshot();
    let ws_id = snap0.workspaces[0].id.clone();
    let shell_pane_id = snap0.workspaces[0].panes[0].id.clone();
    let shell_win_id = snap0.workspaces[0].panes[0]
        .kitty_window_id
        .expect("shell kitty window id");

    // Add Claude, Gemini, Codex, and another Shell pane in workspace root_dir.
    for role in [
        PaneRole::Claude,
        PaneRole::Gemini,
        PaneRole::Codex,
        PaneRole::Shell,
    ] {
        let out = engine.handle_command(DaemonCommand::AddPane {
            workspace_id: ws_id.clone(),
            role,
        });
        assert_eq!(out.response, DaemonResponse::Ok);
        assert!(out.mutated);
    }

    let snap1 = engine.snapshot();
    assert_eq!(snap1.workspaces[0].panes.len(), 5);
    let claude_pane = &snap1.workspaces[0].panes[1];
    assert_eq!(claude_pane.role, PaneRole::Claude);
    assert_eq!(claude_pane.title, "Claude");
    assert_eq!(claude_pane.cwd.as_deref(), Some(alpha_dir.as_path()));
    let claude_pane_id = claude_pane.id.clone();
    let claude_win_id = claude_pane.kitty_window_id.expect("claude kitty window id");

    // Verify 70/30 bias on companion spawn: primary Shell keeps 70% and companion Claude gets 30%.
    assert_eq!(engine.kitty().split_bias_for(shell_win_id), Some(70));
    assert_eq!(engine.kitty().split_bias_for(claude_win_id), Some(30));

    // Verify Kitty received launch_pane in workspace root_dir with resolved role command.
    let ls1 = engine.kitty().ls().expect("ls");
    let kitty_claude = ls1[0].workspaces[0]
        .panes
        .iter()
        .find(|p| p.id == claude_win_id)
        .expect("kitty claude pane");
    assert_eq!(kitty_claude.cmdline, vec!["/fake/bin/claude"]);
    assert_eq!(kitty_claude.cwd.as_deref(), Some(alpha_dir.as_path()));

    // Focus back to the original Shell pane.
    let out = engine.handle_command(DaemonCommand::FocusPane {
        pane_id: shell_pane_id.clone(),
    });
    assert_eq!(out.response, DaemonResponse::Ok);
    let snap2 = engine.snapshot();
    assert!(snap2.workspaces[0].panes[0].is_focused);
    assert!(!snap2.workspaces[0].panes[1].is_focused);

    // Rename workspace and change workspace folder.
    let out = engine.handle_command(DaemonCommand::RenameWorkspace {
        workspace_id: ws_id.clone(),
        name: "core-api".into(),
    });
    assert_eq!(out.response, DaemonResponse::Ok);
    let out = engine.handle_command(DaemonCommand::ChangeWorkspaceFolder {
        workspace_id: ws_id.clone(),
        root_dir: PathBuf::from("~/alpha-v2"),
    });
    assert_eq!(out.response, DaemonResponse::Ok);

    // Rename the Claude pane and verify sync_from_kitty preserves title + role.
    let out = engine.handle_command(DaemonCommand::RenamePane {
        target: PaneTarget::new(&ws_id, &claude_pane_id),
        title: "Claude Architect".into(),
    });
    assert_eq!(out.response, DaemonResponse::Ok);

    // Swap Claude pane to main slot (index 0).
    let out = engine.handle_command(DaemonCommand::SwapMainPane {
        target: PaneTarget::new(&ws_id, &claude_pane_id),
    });
    assert_eq!(out.response, DaemonResponse::Ok);

    let snap3 = engine.snapshot();
    assert_eq!(snap3.workspaces[0].name, "core-api");
    assert_eq!(snap3.workspaces[0].root_dir, new_alpha_dir);
    assert_eq!(snap3.workspaces[0].panes[0].id, claude_pane_id);
    assert_eq!(snap3.workspaces[0].panes[0].title, "Claude Architect");
    assert_eq!(snap3.workspaces[0].panes[0].role, PaneRole::Claude);
    assert_eq!(snap3.workspaces[0].layout, LayoutPreset::Split70_30);

    // Magnify -> LayoutPreset::Focus, then toggle again -> restores Split70_30.
    let out = engine.handle_command(DaemonCommand::ToggleMagnifyPane {
        target: PaneTarget::new(&ws_id, &claude_pane_id),
    });
    assert_eq!(out.response, DaemonResponse::Ok);
    assert_eq!(engine.snapshot().workspaces[0].layout, LayoutPreset::Focus);

    let out = engine.handle_command(DaemonCommand::ToggleMagnifyPane {
        target: PaneTarget::new(&ws_id, &claude_pane_id),
    });
    assert_eq!(out.response, DaemonResponse::Ok);
    assert_eq!(
        engine.snapshot().workspaces[0].layout,
        LayoutPreset::Split70_30
    );

    // Persistence round-trip preserves renamed workspace, folder, roles, and renamed pane title.
    let persisted = WorkspaceConfigStore::new(&config_path)
        .load()
        .expect("reload workspaces.toml");
    assert_eq!(persisted.workspaces[0].name, "core-api");
    assert_eq!(persisted.workspaces[0].root_dir, new_alpha_dir);
    assert_eq!(persisted.workspaces[0].layout, LayoutPreset::Split70_30);
    assert_eq!(persisted.workspaces[0].panes[0].title, "Claude Architect");
    assert_eq!(persisted.workspaces[0].panes[0].role, PaneRole::Claude);
}

#[test]
fn close_pane_and_remove_workspace_require_confirmation_only_for_active_child_processes() {
    let temp = TempDir::new().expect("tempdir");
    let config_path = temp.path().join("workspaces.toml");
    let alpha_dir = temp.path().join("alpha");
    let beta_dir = temp.path().join("beta");
    fs::create_dir_all(&alpha_dir).expect("create alpha");
    fs::create_dir_all(&beta_dir).expect("create beta");

    let fake_kitty = FakeKittyPort::with_initial_workspace("alpha", &alpha_dir);
    let mut engine = DaemonEngine::bootstrap(
        fake_kitty,
        DaemonConfig {
            workspaces_config_path: config_path.clone(),
            seed_roots: vec![],
            home_dir: Some(temp.path().to_path_buf()),
            default_workspace_dir: Some(alpha_dir),
            chrome_window_ids: vec![],
            ..DaemonConfig::default()
        },
    )
    .expect("bootstrap daemon");

    // Add a second pane to alpha (idle) and create a second workspace beta.
    assert_eq!(
        engine
            .handle_command(DaemonCommand::AddPane {
                workspace_id: "ws-1".into(),
                role: PaneRole::Shell,
            })
            .response,
        DaemonResponse::Ok
    );
    assert_eq!(
        engine
            .handle_command(DaemonCommand::CreateWorkspace {
                root_dir: beta_dir,
                name: Some("beta".into()),
            })
            .response,
        DaemonResponse::Ok
    );

    let snap = engine.snapshot();
    let ws1_pane2 = &snap.workspaces[0].panes[1];
    let ws1_pane2_id = ws1_pane2.id.clone();
    let ws1_pane2_wid = ws1_pane2.kitty_window_id.expect("wid");

    // Start a child process directly in Kitty *after* the last snapshot (daemon must double-check `ls`).
    engine
        .kitty()
        .set_pane_active_child(ws1_pane2_wid, Some(vec!["cargo".into(), "test".into()]))
        .expect("mark active child");

    // 1. Closing active pane with force=false returns ConfirmRequired and leaves pane open.
    let close_blocked = engine.handle_command(DaemonCommand::ClosePane {
        target: PaneTarget::new("ws-1", &ws1_pane2_id),
        force: false,
    });
    assert!(!close_blocked.mutated);
    assert_eq!(
        close_blocked.response,
        DaemonResponse::ConfirmRequired {
            target: ConfirmTarget::Pane {
                workspace_id: "ws-1".into(),
                pane_id: ws1_pane2_id.clone(),
            },
            reason: "Pane 'Shell' has an active running process".into(),
        }
    );
    assert_eq!(engine.snapshot().workspaces[0].panes.len(), 2);

    // 2. Removing workspace with an active child pane and force=false returns ConfirmRequired.
    let remove_blocked = engine.handle_command(DaemonCommand::RemoveWorkspace {
        workspace_id: "ws-1".into(),
        force: false,
    });
    assert!(!remove_blocked.mutated);
    assert_eq!(
        remove_blocked.response,
        DaemonResponse::ConfirmRequired {
            target: ConfirmTarget::Workspace {
                workspace_id: "ws-1".into(),
            },
            reason: "Workspace 'alpha' has active running processes".into(),
        }
    );
    assert_eq!(engine.snapshot().workspaces.len(), 2);

    // 3. Closing active pane with force=true closes it immediately.
    let close_forced = engine.handle_command(DaemonCommand::ClosePane {
        target: PaneTarget::new("ws-1", &ws1_pane2_id),
        force: true,
    });
    assert!(close_forced.mutated);
    assert_eq!(close_forced.response, DaemonResponse::Ok);
    assert_eq!(engine.snapshot().workspaces[0].panes.len(), 1);

    // 4. Now ws-1 has only idle pane-1; removing ws-1 with force=false succeeds immediately.
    let remove_idle = engine.handle_command(DaemonCommand::RemoveWorkspace {
        workspace_id: "ws-1".into(),
        force: false,
    });
    assert!(remove_idle.mutated);
    assert_eq!(remove_idle.response, DaemonResponse::Ok);

    let final_snap = engine.snapshot();
    assert_eq!(final_snap.workspaces.len(), 1);
    assert_eq!(final_snap.workspaces[0].name, "beta");
    assert_eq!(final_snap.active_workspace_id.as_deref(), Some("ws-2"));

    // 5. Idle pane in beta closes immediately with force=false and clears kitty_tab_id while keeping workspace entry.
    let beta_pane_id = final_snap.workspaces[0].panes[0].id.clone();
    let close_idle = engine.handle_command(DaemonCommand::ClosePane {
        target: PaneTarget::new("ws-2", &beta_pane_id),
        force: false,
    });
    assert!(close_idle.mutated);
    assert_eq!(close_idle.response, DaemonResponse::Ok);
    assert!(engine.snapshot().workspaces[0].panes.is_empty());

    let persisted = WorkspaceConfigStore::new(&config_path)
        .load()
        .expect("reload workspaces.toml");
    assert_eq!(persisted.workspaces.len(), 1);
    assert_eq!(persisted.workspaces[0].name, "beta");
}

#[test]
fn toggle_resources_pane_opens_focuses_and_closes_resources_pane_in_active_workspace() {
    let temp = TempDir::new().expect("tempdir");
    let config_path = temp.path().join("workspaces.toml");
    let alpha_dir = temp.path().join("alpha");
    fs::create_dir_all(&alpha_dir).expect("create alpha");

    let fake_kitty = FakeKittyPort::with_initial_workspace("alpha", &alpha_dir);
    let mut engine = DaemonEngine::bootstrap(
        fake_kitty,
        DaemonConfig {
            workspaces_config_path: config_path,
            seed_roots: vec![],
            home_dir: Some(temp.path().to_path_buf()),
            default_workspace_dir: Some(alpha_dir),
            chrome_window_ids: vec![],
            ..DaemonConfig::default()
        },
    )
    .expect("bootstrap daemon");

    engine.set_ui_launch(
        Some(PathBuf::from("/usr/local/bin/tony-ui")),
        Some(PathBuf::from("/tmp/tony-daemon.sock")),
    );

    // 1. First toggle opens the Resources pane inside the active workspace.
    let open_out = engine.handle_command(DaemonCommand::ToggleResourcesPane);
    assert!(open_out.mutated);
    assert_eq!(open_out.response, DaemonResponse::Ok);

    let snap = engine.snapshot();
    assert_eq!(snap.workspaces[0].panes.len(), 2);
    let shell_id = snap.workspaces[0].panes[0].id.clone();
    let res_pane = &snap.workspaces[0].panes[1];
    assert_eq!(res_pane.role, PaneRole::Resources);
    assert_eq!(res_pane.title, "Resources");
    assert!(res_pane.is_focused);

    let ls = engine.kitty().ls().expect("kitty ls");
    let launched = ls[0].workspaces[0]
        .panes
        .iter()
        .find(|p| Some(p.id) == res_pane.kitty_window_id)
        .expect("resources pane in kitty");
    assert_eq!(
        launched.cmdline,
        vec![
            "/usr/local/bin/tony-ui".to_string(),
            "--role".to_string(),
            "resources".to_string(),
            "--socket".to_string(),
            "/tmp/tony-daemon.sock".to_string(),
        ]
    );

    // 2. Focusing another pane then toggling focuses the existing Resources pane without duplicating it.
    assert_eq!(
        engine
            .handle_command(DaemonCommand::FocusPane {
                pane_id: shell_id.clone(),
            })
            .response,
        DaemonResponse::Ok
    );
    assert!(!engine.snapshot().workspaces[0].panes[1].is_focused);

    let focus_out = engine.handle_command(DaemonCommand::ToggleResourcesPane);
    assert!(focus_out.mutated);
    assert_eq!(focus_out.response, DaemonResponse::Ok);
    let focused_snap = engine.snapshot();
    assert_eq!(focused_snap.workspaces[0].panes.len(), 2);
    assert!(focused_snap.workspaces[0].panes[1].is_focused);

    // 3. Toggling while the Resources pane is already focused closes it cleanly.
    let close_out = engine.handle_command(DaemonCommand::ToggleResourcesPane);
    assert!(close_out.mutated);
    assert_eq!(close_out.response, DaemonResponse::Ok);
    let closed_snap = engine.snapshot();
    assert_eq!(closed_snap.workspaces[0].panes.len(), 1);
    assert_eq!(closed_snap.workspaces[0].panes[0].id, shell_id);
}

#[test]
fn quick_action_focuses_existing_ai_pane_or_spawns_new_when_forced_or_shell() {
    let temp = TempDir::new().expect("tempdir");
    let config_path = temp.path().join("workspaces.toml");
    let project_dir = temp.path().join("studio");
    fs::create_dir_all(&project_dir).expect("create studio");

    let fake_kitty = FakeKittyPort::with_initial_workspace("studio", &project_dir);
    let mut engine = DaemonEngine::bootstrap(
        fake_kitty,
        DaemonConfig {
            workspaces_config_path: config_path.clone(),
            seed_roots: vec![],
            home_dir: Some(temp.path().to_path_buf()),
            default_workspace_dir: Some(project_dir.clone()),
            chrome_window_ids: vec![],
            ..DaemonConfig::default()
        },
    )
    .expect("bootstrap daemon");

    let initial_snap = engine.snapshot();
    let shell_pane_id = initial_snap.workspaces[0].panes[0].id.clone();

    // 1. QuickAction(Claude, force_new=false) spawns a Claude pane when none exists in active workspace.
    let out = engine.handle_command(DaemonCommand::QuickAction {
        role: PaneRole::Claude,
        force_new: false,
    });
    assert_eq!(out.response, DaemonResponse::Ok);
    assert!(out.mutated);

    let snap1 = engine.snapshot();
    assert_eq!(snap1.workspaces[0].panes.len(), 2);
    let claude1 = &snap1.workspaces[0].panes[1];
    assert_eq!(claude1.role, PaneRole::Claude);
    assert_eq!(claude1.cwd.as_deref(), Some(project_dir.as_path()));
    assert!(claude1.is_focused);
    let claude1_id = claude1.id.clone();

    // Focus back to Shell so Claude is no longer focused.
    assert_eq!(
        engine
            .handle_command(DaemonCommand::FocusPane {
                pane_id: shell_pane_id,
            })
            .response,
        DaemonResponse::Ok
    );
    assert!(engine.snapshot().workspaces[0].panes[0].is_focused);

    // 2. QuickAction(Claude, force_new=false) focuses the existing Claude pane without spawning a duplicate.
    let out = engine.handle_command(DaemonCommand::QuickAction {
        role: PaneRole::Claude,
        force_new: false,
    });
    assert_eq!(out.response, DaemonResponse::Ok);
    assert!(out.mutated);

    let snap2 = engine.snapshot();
    assert_eq!(snap2.workspaces[0].panes.len(), 2);
    assert_eq!(snap2.workspaces[0].panes[1].id, claude1_id);
    assert!(snap2.workspaces[0].panes[1].is_focused);

    // 3. QuickAction(Claude, force_new=true) spawns an extra Claude pane in root_dir.
    let out = engine.handle_command(DaemonCommand::QuickAction {
        role: PaneRole::Claude,
        force_new: true,
    });
    assert_eq!(out.response, DaemonResponse::Ok);
    assert!(out.mutated);

    let snap3 = engine.snapshot();
    assert_eq!(snap3.workspaces[0].panes.len(), 3);
    assert_eq!(snap3.workspaces[0].panes[2].role, PaneRole::Claude);
    assert_eq!(
        snap3.workspaces[0].panes[2].cwd.as_deref(),
        Some(project_dir.as_path())
    );
    assert!(snap3.workspaces[0].panes[2].is_focused);

    // 4. Gemini & Codex follow the same focus-vs-spawn rule.
    assert_eq!(
        engine
            .handle_command(DaemonCommand::QuickAction {
                role: PaneRole::Gemini,
                force_new: false,
            })
            .response,
        DaemonResponse::Ok
    );
    assert_eq!(
        engine
            .handle_command(DaemonCommand::QuickAction {
                role: PaneRole::Codex,
                force_new: false,
            })
            .response,
        DaemonResponse::Ok
    );
    assert_eq!(engine.snapshot().workspaces[0].panes.len(), 5);
    assert_eq!(
        engine
            .handle_command(DaemonCommand::QuickAction {
                role: PaneRole::Gemini,
                force_new: false,
            })
            .response,
        DaemonResponse::Ok
    );
    assert_eq!(engine.snapshot().workspaces[0].panes.len(), 5);
    assert!(engine.snapshot().workspaces[0].panes[3].is_focused);

    // 5. Shell always spawns a new shell pane even when force_new=false.
    assert_eq!(
        engine
            .handle_command(DaemonCommand::QuickAction {
                role: PaneRole::Shell,
                force_new: false,
            })
            .response,
        DaemonResponse::Ok
    );
    let snap_final = engine.snapshot();
    assert_eq!(snap_final.workspaces[0].panes.len(), 6);
    assert_eq!(snap_final.workspaces[0].panes[5].role, PaneRole::Shell);
    assert!(snap_final.workspaces[0].panes[5].is_focused);
}

#[test]
fn set_layout_preset_applies_kitty_layout_and_bias_and_persists_preset() {
    let temp = TempDir::new().expect("tempdir");
    let config_path = temp.path().join("workspaces.toml");
    let project_dir = temp.path().join("app");
    fs::create_dir_all(&project_dir).expect("create app");

    let fake_kitty = FakeKittyPort::with_initial_workspace("app", &project_dir);
    let mut engine = DaemonEngine::bootstrap(
        fake_kitty,
        DaemonConfig {
            workspaces_config_path: config_path.clone(),
            seed_roots: vec![],
            home_dir: Some(temp.path().to_path_buf()),
            default_workspace_dir: Some(project_dir),
            chrome_window_ids: vec![],
            ..DaemonConfig::default()
        },
    )
    .expect("bootstrap daemon");

    assert_eq!(
        engine
            .handle_command(DaemonCommand::AddPane {
                workspace_id: "ws-1".into(),
                role: PaneRole::Claude,
            })
            .response,
        DaemonResponse::Ok
    );
    let main_wid = engine.snapshot().workspaces[0].panes[0]
        .kitty_window_id
        .expect("main pane window id");

    // 1. Switch to 50/50 split preset.
    let out = engine.handle_command(DaemonCommand::SetLayoutPreset {
        workspace_id: "ws-1".into(),
        preset: LayoutPreset::Split50_50,
    });
    assert_eq!(out.response, DaemonResponse::Ok);
    assert!(out.mutated);
    assert_eq!(
        engine.snapshot().workspaces[0].layout,
        LayoutPreset::Split50_50
    );
    assert_eq!(engine.kitty().split_bias_for(main_wid), Some(50));
    assert_eq!(
        engine.kitty().ls().expect("ls")[0].workspaces[0].layout,
        "splits"
    );

    // 2. Switch to Focus (stack) preset.
    let out = engine.handle_command(DaemonCommand::SetLayoutPreset {
        workspace_id: "ws-1".into(),
        preset: LayoutPreset::Focus,
    });
    assert_eq!(out.response, DaemonResponse::Ok);
    assert_eq!(engine.snapshot().workspaces[0].layout, LayoutPreset::Focus);
    assert_eq!(
        engine.kitty().ls().expect("ls")[0].workspaces[0].layout,
        "stack"
    );

    // 3. Switch back to 70/30 split preset and verify persistence.
    let out = engine.handle_command(DaemonCommand::SetLayoutPreset {
        workspace_id: "ws-1".into(),
        preset: LayoutPreset::Split70_30,
    });
    assert_eq!(out.response, DaemonResponse::Ok);
    assert_eq!(
        engine.snapshot().workspaces[0].layout,
        LayoutPreset::Split70_30
    );
    assert_eq!(engine.kitty().split_bias_for(main_wid), Some(70));
    assert_eq!(
        engine.kitty().ls().expect("ls")[0].workspaces[0].layout,
        "splits"
    );

    let persisted = WorkspaceConfigStore::new(&config_path)
        .load()
        .expect("reload workspaces.toml");
    assert_eq!(persisted.workspaces[0].layout, LayoutPreset::Split70_30);
}

#[test]
fn startup_dock_requests_allow_focus_and_startup_refocuses_main_content_pane() {
    let ui_bin = PathBuf::from("/usr/local/bin/tony-ui");
    let socket = PathBuf::from("/tmp/tony-daemon.sock");
    let requests = startup_dock_requests(&ui_bin, &socket, 28);

    assert_eq!(requests.len(), 3);
    assert_eq!(
        requests,
        vec![
            LaunchDockRequest {
                edge: DockEdge::Left,
                size: DockSize::Cells(28),
                skip_focus: false,
                title: Some("rail".into()),
                cwd: None,
                command: vec![
                    "/usr/local/bin/tony-ui".into(),
                    "--role".into(),
                    "rail".into(),
                    "--socket".into(),
                    "/tmp/tony-daemon.sock".into(),
                ],
                env: vec![],
            },
            LaunchDockRequest {
                edge: DockEdge::Top,
                size: DockSize::Cells(1),
                skip_focus: false,
                title: Some("topbar".into()),
                cwd: None,
                command: vec![
                    "/usr/local/bin/tony-ui".into(),
                    "--role".into(),
                    "topbar".into(),
                    "--socket".into(),
                    "/tmp/tony-daemon.sock".into(),
                ],
                env: vec![],
            },
            LaunchDockRequest {
                edge: DockEdge::Bottom,
                size: DockSize::Cells(1),
                skip_focus: false,
                title: Some("dock".into()),
                cwd: None,
                command: vec![
                    "/usr/local/bin/tony-ui".into(),
                    "--role".into(),
                    "dock".into(),
                    "--socket".into(),
                    "/tmp/tony-daemon.sock".into(),
                ],
                env: vec![],
            },
        ]
    );

    let temp = TempDir::new().expect("tempdir");
    let dir = temp.path().join("project");
    fs::create_dir_all(&dir).expect("mkdir");
    let fake_kitty = FakeKittyPort::with_initial_workspace("project", &dir);
    let mut engine = DaemonEngine::bootstrap(
        fake_kitty,
        DaemonConfig {
            workspaces_config_path: temp.path().join("workspaces.toml"),
            seed_roots: vec![],
            home_dir: Some(temp.path().to_path_buf()),
            default_workspace_dir: Some(dir),
            chrome_window_ids: vec![],
            ..DaemonConfig::default()
        },
    )
    .expect("bootstrap");

    engine
        .launch_startup_docks(&ui_bin, &socket, 26)
        .expect("launch startup docks");

    let snap = engine.snapshot();
    assert_eq!(snap.workspaces[0].panes.len(), 1);
    assert!(
        snap.workspaces[0].panes[0].is_focused,
        "main content pane must regain focus after launching docks"
    );

    let ls = engine.kitty().ls().expect("ls");
    let docks: Vec<_> = ls[0].workspaces[0]
        .panes
        .iter()
        .filter(|p| matches!(p.title.as_str(), "rail" | "topbar" | "dock"))
        .collect();
    assert_eq!(docks.len(), 3);
    assert!(docks.iter().all(|d| !d.is_focused));
}

#[test]
fn restores_saved_non_shell_panes_with_resolved_commands_and_primary_70_bias() {
    let temp = TempDir::new().expect("tempdir");
    let config_path = temp.path().join("workspaces.toml");
    let proj_dir = temp.path().join("my-app");
    fs::create_dir_all(&proj_dir).expect("mkdir my-app");

    WorkspaceConfigStore::new(&config_path)
        .save(
            &[Workspace {
                id: "ws-1".into(),
                name: "my-app".into(),
                root_dir: proj_dir.clone(),
                kitty_tab_id: None,
                layout: LayoutPreset::Split70_30,
                layout_tree: None,
                panes: vec![
                    Pane {
                        id: "pane-1".into(),
                        title: "Shell".into(),
                        role: PaneRole::Shell,
                        kitty_window_id: None,
                        cwd: Some(proj_dir.clone()),
                    },
                    Pane {
                        id: "pane-2".into(),
                        title: "Claude".into(),
                        role: PaneRole::Claude,
                        kitty_window_id: None,
                        cwd: Some(proj_dir.clone()),
                    },
                    Pane {
                        id: "pane-3".into(),
                        title: "Gemini".into(),
                        role: PaneRole::Gemini,
                        kitty_window_id: None,
                        cwd: Some(proj_dir.clone()),
                    },
                    Pane {
                        id: "pane-4".into(),
                        title: "Codex".into(),
                        role: PaneRole::Codex,
                        kitty_window_id: None,
                        cwd: Some(proj_dir.clone()),
                    },
                    Pane {
                        id: "pane-5".into(),
                        title: "Browser".into(),
                        role: PaneRole::Browser,
                        kitty_window_id: None,
                        cwd: Some(proj_dir.clone()),
                    },
                    Pane {
                        id: "pane-6".into(),
                        title: "Editor".into(),
                        role: PaneRole::Editor,
                        kitty_window_id: None,
                        cwd: Some(proj_dir.clone()),
                    },
                    Pane {
                        id: "pane-7".into(),
                        title: "Resources".into(),
                        role: PaneRole::Resources,
                        kitty_window_id: None,
                        cwd: Some(proj_dir.clone()),
                    },
                ],
            }],
            Some("ws-1"),
        )
        .expect("seed saved workspace");

    let tools = Arc::new(
        FakeToolResolver::new()
            .with_binary("claude", "/opt/ai/claude")
            .with_binary("gemini", "/opt/ai/gemini")
            .with_binary("codex", "/opt/ai/codex")
            .with_binary("kb", "/opt/bin/kb")
            .with_binary("micro", "/usr/bin/micro")
            .with_binary("nvim", "/usr/bin/nvim")
            .with_env("EDITOR", "nvim"),
    );

    let engine = DaemonEngine::bootstrap_with_tools(
        FakeKittyPort::with_initial_workspace("startup", temp.path()),
        DaemonConfig {
            workspaces_config_path: config_path,
            seed_roots: vec![],
            home_dir: Some(temp.path().to_path_buf()),
            default_workspace_dir: Some(proj_dir.clone()),
            chrome_window_ids: vec![],
            ui_bin: Some(PathBuf::from("/usr/local/bin/tony-ui")),
            daemon_socket: Some(PathBuf::from("/tmp/tony-daemon.sock")),
        },
        tools,
    )
    .expect("bootstrap restore");

    let ls = engine.kitty().ls().expect("ls");
    let panes = &ls[0].workspaces[0].panes;
    assert_eq!(panes.len(), 7);

    // Primary pane received 70% bias, first companion received 30%.
    assert_eq!(engine.kitty().split_bias_for(panes[0].id), Some(70));
    assert_eq!(engine.kitty().split_bias_for(panes[1].id), Some(30));

    // Each non-Shell role restored with its resolved command instead of default shell.
    assert_eq!(panes[0].cmdline, vec!["zsh"]);
    assert_eq!(panes[1].cmdline, vec!["/opt/ai/claude"]);
    assert_eq!(panes[2].cmdline, vec!["/opt/ai/gemini"]);
    assert_eq!(panes[3].cmdline, vec!["/opt/ai/codex"]);
    assert_eq!(panes[4].cmdline, vec!["/opt/bin/kb"]);
    assert_eq!(panes[5].cmdline, vec!["/usr/bin/nvim"]);
    assert_eq!(
        panes[6].cmdline,
        vec![
            "/usr/local/bin/tony-ui",
            "--role",
            "resources",
            "--socket",
            "/tmp/tony-daemon.sock",
        ]
    );
}
