use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::domain::{LayoutPreset, PaneRole};
use crate::telemetry::TelemetrySnapshot;

/// Identifies a **Pane** within a specific **Workspace**.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneTarget {
    pub workspace_id: String,
    pub pane_id: String,
}

impl PaneTarget {
    #[must_use]
    pub fn new(workspace_id: impl Into<String>, pane_id: impl Into<String>) -> Self {
        Self {
            workspace_id: workspace_id.into(),
            pane_id: pane_id.into(),
        }
    }
}

/// Commands sent from `tony-ui` (or launcher/CLI) to `tony-daemon` over the local Unix socket.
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
    /// Focuses the target **Pane** inside its **Workspace** via `KittyPort`.
    FocusPane { pane_id: String },
    /// Renames a **Workspace** (updating both its Kitty tab title and persisted state).
    RenameWorkspace { workspace_id: String, name: String },
    /// Updates a **Workspace**'s root folder path in persisted state.
    ChangeWorkspaceFolder {
        workspace_id: String,
        root_dir: PathBuf,
    },
    /// Removes a **Workspace** (prompts via `ConfirmRequired` if active child processes exist unless `force` is true).
    RemoveWorkspace { workspace_id: String, force: bool },
    /// Spawns a new **Pane** with the given `role` in the target **Workspace**'s `root_dir`.
    AddPane {
        workspace_id: String,
        role: PaneRole,
    },
    /// Renames a **Pane** (updating both its Kitty window title and persisted state).
    RenamePane {
        #[serde(flatten)]
        target: PaneTarget,
        title: String,
    },
    /// Moves a **Pane** into the primary ("main") slot of its **Workspace** layout.
    SwapMainPane {
        #[serde(flatten)]
        target: PaneTarget,
    },
    /// Toggles `stack` magnification on the **Workspace** containing the target **Pane**.
    ToggleMagnifyPane {
        #[serde(flatten)]
        target: PaneTarget,
    },
    /// Closes a **Pane** (prompts via `ConfirmRequired` if an active child process exists unless `force` is true).
    ClosePane {
        #[serde(flatten)]
        target: PaneTarget,
        force: bool,
    },
    /// Opens, focuses, or closes the live Resources detail **Pane** in the active **Workspace**.
    ToggleResourcesPane,
    /// Starts a stopped Docker container by id or name and refreshes telemetry.
    StartContainer { container: String },
    /// Stops a running Docker container by id or name and refreshes telemetry.
    StopContainer { container: String },
    /// Triggers a Top Strip quick action for `role` in the active **Workspace** (focusing existing AI panes unless `force_new`).
    QuickAction {
        role: PaneRole,
        force_new: bool,
    },
    /// Applies a `LayoutPreset` (`70/30`, `50/50`, `Focus`) to the target **Workspace** and persists it.
    SetLayoutPreset {
        workspace_id: String,
        preset: LayoutPreset,
    },
}

/// Target of a destructive action awaiting user confirmation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConfirmTarget {
    Workspace {
        workspace_id: String,
    },
    Pane {
        workspace_id: String,
        pane_id: String,
    },
}

/// Messages sent from `tony-daemon` to connected clients over the local Unix socket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum DaemonResponse {
    /// Authoritative **Cockpit** state snapshot.
    Snapshot(CockpitSnapshot),
    /// Command succeeded.
    Ok,
    /// Destructive action blocked pending user confirmation because a child process is active.
    ConfirmRequired {
        target: ConfirmTarget,
        reason: String,
    },
    /// Command failed with a human-readable error message.
    Error { message: String },
}

/// Full **Cockpit** state snapshot broadcast to `tony-ui` panes.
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
