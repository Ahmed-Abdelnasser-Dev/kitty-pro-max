use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::domain::{LayoutPreset, PaneRole};
use crate::telemetry::TelemetrySnapshot;

/// Commands sent from `kpm-ui` (or launcher/CLI) to `kpm-daemon` over the local Unix socket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DaemonCommand {
    /// Subscribes the connection to live `CockpitSnapshot` broadcasts (and receives the current snapshot).
    Subscribe,
    /// Requests the current `CockpitSnapshot` once without subscribing.
    GetSnapshot,
    /// Activates the target **Workspace** and focuses its Kitty tab.
    SwitchWorkspace { workspace_id: String },
    /// Creates a new **Workspace** at `root_dir` (defaulting blank `name` to the folder basename).
    CreateWorkspace {
        root_dir: PathBuf,
        name: Option<String>,
    },
    /// Rescans configured seed roots for folder suggestions.
    RefreshFolderSuggestions,
    /// Registers a persistent `os-window-dock` Kitty window id to exclude from **Workspace** **Panes**.
    RegisterChromeWindow { window_id: u64 },
}

/// Messages sent from `kpm-daemon` to connected clients over the local Unix socket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum DaemonResponse {
    /// Authoritative **Cockpit** state snapshot.
    Snapshot(CockpitSnapshot),
    /// Command succeeded.
    Ok,
    /// Command failed with a human-readable error message.
    Error { message: String },
}

/// Full **Cockpit** state snapshot broadcast to `kpm-ui` panes.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CockpitSnapshot {
    pub revision: u64,
    pub active_workspace_id: Option<String>,
    pub workspaces: Vec<WorkspaceState>,
    pub folder_suggestions: Vec<FolderSuggestion>,
    #[serde(default)]
    pub telemetry: Option<TelemetrySnapshot>,
}

/// Authoritative **Workspace** state inside a `CockpitSnapshot`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceState {
    pub id: String,
    pub name: String,
    pub root_dir: PathBuf,
    pub kitty_tab_id: Option<u64>,
    pub layout: LayoutPreset,
    pub is_active: bool,
    pub panes: Vec<PaneState>,
}

/// Authoritative **Pane** state inside a `WorkspaceState` (chrome docks excluded).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneState {
    pub id: String,
    pub title: String,
    pub role: PaneRole,
    pub kitty_window_id: Option<u64>,
    pub cwd: Option<PathBuf>,
    pub is_active: bool,
    pub is_focused: bool,
    pub has_active_child: bool,
}

/// Suggested project directory discovered from configured seed roots (e.g. `~/Programming`, `~/Projects`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderSuggestion {
    pub name: String,
    pub path: PathBuf,
    pub source_root: String,
}
