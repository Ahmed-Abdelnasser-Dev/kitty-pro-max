use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use kpm_core::{
    CockpitSnapshot, DaemonCommand, FakeKittyPort, LayoutPreset, PaneRole, WorkspaceState,
};
use kpm_daemon::daemon::{DaemonConfig, DaemonEngine};
use kpm_daemon::server::DaemonServer;
use tempfile::TempDir;
use tony_the_cat::ctl::{CtlCommand, CtlPreset, CtlRole, build_ctl_daemon_command, execute_ctl};

fn sample_snapshot() -> CockpitSnapshot {
    CockpitSnapshot {
        revision: 1,
        active_workspace_id: Some("ws-1".into()),
        workspaces: vec![
            WorkspaceState {
                id: "ws-1".into(),
                name: "alpha".into(),
                root_dir: PathBuf::from("/tmp/alpha"),
                kitty_tab_id: Some(1),
                layout: LayoutPreset::Split70_30,
                is_active: true,
                panes: vec![],
            },
            WorkspaceState {
                id: "ws-2".into(),
                name: "beta".into(),
                root_dir: PathBuf::from("/tmp/beta"),
                kitty_tab_id: Some(2),
                layout: LayoutPreset::Split50_50,
                is_active: false,
                panes: vec![],
            },
        ],
        folder_suggestions: vec![],
        telemetry: None,
    }
}

#[test]
fn ctl_builds_daemon_commands_for_resources_layouts_workspace_cycling_and_quick_actions() {
    let snap = sample_snapshot();

    assert_eq!(
        build_ctl_daemon_command(&CtlCommand::ToggleResources, None).expect("toggle resources"),
        DaemonCommand::ToggleResourcesPane
    );

    assert_eq!(
        build_ctl_daemon_command(
            &CtlCommand::Layout {
                preset: CtlPreset::Split50_50,
            },
            Some(&snap),
        )
        .expect("layout 50/50"),
        DaemonCommand::SetLayoutPreset {
            workspace_id: "ws-1".into(),
            preset: LayoutPreset::Split50_50,
        }
    );

    assert_eq!(
        build_ctl_daemon_command(&CtlCommand::NextWorkspace, Some(&snap)).expect("next ws"),
        DaemonCommand::SwitchWorkspace {
            workspace_id: "ws-2".into(),
        }
    );

    assert_eq!(
        build_ctl_daemon_command(&CtlCommand::PrevWorkspace, Some(&snap)).expect("prev ws"),
        DaemonCommand::SwitchWorkspace {
            workspace_id: "ws-2".into(),
        }
    );

    assert_eq!(
        build_ctl_daemon_command(
            &CtlCommand::SwitchWorkspace {
                target: "beta".into(),
            },
            Some(&snap),
        )
        .expect("switch by name"),
        DaemonCommand::SwitchWorkspace {
            workspace_id: "ws-2".into(),
        }
    );

    assert_eq!(
        build_ctl_daemon_command(
            &CtlCommand::QuickAction {
                role: CtlRole::Claude,
                force_new: false,
            },
            None,
        )
        .expect("quick action"),
        DaemonCommand::QuickAction {
            role: PaneRole::Claude,
            force_new: false,
        }
    );
}

#[tokio::test]
async fn execute_ctl_sends_commands_to_live_daemon_socket() {
    let temp = TempDir::new().expect("tempdir");
    let config_path = temp.path().join("workspaces.toml");
    let socket_path = temp.path().join("daemon.sock");
    let alpha_dir = temp.path().join("alpha");
    let beta_dir = temp.path().join("beta");
    std::fs::create_dir_all(&alpha_dir).expect("mkdir alpha");
    std::fs::create_dir_all(&beta_dir).expect("mkdir beta");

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
    .expect("bootstrap");

    engine.handle_command(DaemonCommand::CreateWorkspace {
        root_dir: beta_dir,
        name: Some("beta".into()),
    });
    engine.handle_command(DaemonCommand::SwitchWorkspace {
        workspace_id: "ws-1".into(),
    });

    let shared_engine = Arc::new(Mutex::new(engine));
    let server = DaemonServer::bind(&socket_path, Arc::clone(&shared_engine)).expect("bind server");
    let server_handle = tokio::spawn(async move {
        let _ = server.serve().await;
    });

    let sock_clone = socket_path.clone();
    tokio::task::spawn_blocking(move || {
        execute_ctl(&sock_clone, &CtlCommand::NextWorkspace).expect("ctl next-workspace");
        execute_ctl(&sock_clone, &CtlCommand::ToggleResources).expect("ctl toggle-resources");
        execute_ctl(
            &sock_clone,
            &CtlCommand::Layout {
                preset: CtlPreset::Focus,
            },
        )
        .expect("ctl layout focus");
    })
    .await
    .expect("blocking ctl");

    let snap = shared_engine.lock().expect("lock").snapshot();
    assert_eq!(snap.active_workspace_id.as_deref(), Some("ws-2"));
    assert_eq!(snap.workspaces[1].layout, LayoutPreset::Focus);
    assert!(
        snap.workspaces[1]
            .panes
            .iter()
            .any(|p| p.role == PaneRole::Resources)
    );

    server_handle.abort();
}
