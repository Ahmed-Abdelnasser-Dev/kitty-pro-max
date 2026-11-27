use std::path::PathBuf;

use kpm_core::{
    CockpitSnapshot, DaemonCommand, DaemonResponse, FolderSuggestion, LayoutPreset, PaneRole,
    PaneState, WorkspaceState,
};

#[test]
fn ipc_commands_and_snapshot_round_trip_as_ndjson() {
    let commands = vec![
        DaemonCommand::Subscribe,
        DaemonCommand::GetSnapshot,
        DaemonCommand::SwitchWorkspace {
            workspace_id: "ws-2".into(),
        },
        DaemonCommand::CreateWorkspace {
            root_dir: PathBuf::from("/home/user/Programming/side projects"),
            name: None,
        },
        DaemonCommand::CreateWorkspace {
            root_dir: PathBuf::from("/home/user/Projects/Fake MC Studio"),
            name: Some("Studio".into()),
        },
        DaemonCommand::RefreshFolderSuggestions,
        DaemonCommand::RegisterChromeWindow { window_id: 99 },
    ];

    for cmd in commands {
        let json = serde_json::to_string(&cmd).expect("serialize command");
        assert!(!json.contains('\n'), "NDJSON line must not contain newlines");
        let parsed: DaemonCommand = serde_json::from_str(&json).expect("deserialize command");
        assert_eq!(parsed, cmd);
    }

    let snapshot = CockpitSnapshot {
        revision: 4,
        active_workspace_id: Some("ws-1".into()),
        workspaces: vec![WorkspaceState {
            id: "ws-1".into(),
            name: "kitty-pro-max".into(),
            root_dir: PathBuf::from("/home/user/Programming/kitty-pro-max"),
            kitty_tab_id: Some(12),
            layout: LayoutPreset::Split70_30,
            is_active: true,
            panes: vec![PaneState {
                id: "pane-1".into(),
                title: "Shell".into(),
                role: PaneRole::Shell,
                kitty_window_id: Some(25),
                cwd: Some(PathBuf::from("/home/user/Programming/kitty-pro-max")),
                is_active: true,
                is_focused: true,
                has_active_child: false,
            }],
        }],
        folder_suggestions: vec![FolderSuggestion {
            name: "Fake MC Studio".into(),
            path: PathBuf::from("/home/user/Projects/Fake MC Studio"),
            source_root: "Projects".into(),
        }],
        telemetry: None,
    };

    let responses = vec![
        DaemonResponse::Snapshot(snapshot),
        DaemonResponse::Ok,
        DaemonResponse::Error {
            message: "workspace not found".into(),
        },
    ];

    for resp in responses {
        let json = serde_json::to_string(&resp).expect("serialize response");
        assert!(!json.contains('\n'), "NDJSON line must not contain newlines");
        let parsed: DaemonResponse = serde_json::from_str(&json).expect("deserialize response");
        assert_eq!(parsed, resp);
    }
}
