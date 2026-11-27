use std::path::PathBuf;

use kpm_core::{
    CockpitSnapshot, ConfirmTarget, DaemonCommand, DaemonResponse, FolderSuggestion, LayoutPreset,
    PaneRole, PaneState, WorkspaceState,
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
        DaemonCommand::FocusPane {
            pane_id: "pane-3".into(),
        },
        DaemonCommand::RenameWorkspace {
            workspace_id: "ws-1".into(),
            name: "Renamed Workspace".into(),
        },
        DaemonCommand::ChangeWorkspaceFolder {
            workspace_id: "ws-1".into(),
            root_dir: PathBuf::from("/home/user/Projects/new-root"),
        },
        DaemonCommand::RemoveWorkspace {
            workspace_id: "ws-2".into(),
            force: false,
        },
        DaemonCommand::AddPane {
            workspace_id: "ws-1".into(),
            role: PaneRole::Claude,
        },
        DaemonCommand::RenamePane {
            workspace_id: "ws-1".into(),
            pane_id: "pane-1".into(),
            title: "API Logs".into(),
        },
        DaemonCommand::SwapMainPane {
            workspace_id: "ws-1".into(),
            pane_id: "pane-2".into(),
        },
        DaemonCommand::ToggleMagnifyPane {
            workspace_id: "ws-1".into(),
            pane_id: "pane-2".into(),
        },
        DaemonCommand::ClosePane {
            workspace_id: "ws-1".into(),
            pane_id: "pane-2".into(),
            force: true,
        },
        DaemonCommand::ToggleResourcesPane,
        DaemonCommand::StartContainer {
            container: "wp_nginx".into(),
        },
        DaemonCommand::StopContainer {
            container: "e7d3769b7853".into(),
        },
        DaemonCommand::QuickAction {
            role: PaneRole::Claude,
            force_new: false,
        },
        DaemonCommand::QuickAction {
            role: PaneRole::Shell,
            force_new: true,
        },
        DaemonCommand::SetLayoutPreset {
            workspace_id: "ws-1".into(),
            preset: LayoutPreset::Split50_50,
        },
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
        DaemonResponse::ConfirmRequired {
            target: ConfirmTarget::Pane {
                workspace_id: "ws-1".into(),
                pane_id: "pane-1".into(),
            },
            reason: "Active child process running".into(),
        },
        DaemonResponse::ConfirmRequired {
            target: ConfirmTarget::Workspace {
                workspace_id: "ws-1".into(),
            },
            reason: "Workspace has active processes".into(),
        },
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
