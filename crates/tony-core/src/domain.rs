use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Semantic role of a **Pane** inside a **Workspace**.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaneRole {
    Shell,
    Claude,
    Gemini,
    Codex,
    Browser,
    Editor,
    Resources,
    Chrome,
    Custom(String),
}

/// Supported **Workspace** layout presets mapped onto Kitty's `splits` and `stack` layouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutPreset {
    Split70_30,
    Split50_50,
    Focus,
}

impl LayoutPreset {
    /// Returns the Kitty layout name associated with this preset.
    #[must_use]
    pub const fn kitty_layout_name(self) -> &'static str {
        match self {
            Self::Split70_30 | Self::Split50_50 => "splits",
            Self::Focus => "stack",
        }
    }

    /// Returns the primary **Pane** bias percentage when using `splits`.
    #[must_use]
    pub const fn primary_bias_percent(self) -> Option<u8> {
        match self {
            Self::Split70_30 => Some(70),
            Self::Split50_50 => Some(50),
            Self::Focus => None,
        }
    }

    /// Returns the companion **Pane** bias percentage passed to `kitty @ launch --bias=N`.
    #[must_use]
    pub const fn companion_bias_percent(self) -> Option<u8> {
        match self.primary_bias_percent() {
            Some(primary) => Some(100 - primary),
            None => None,
        }
    }
}

/// Split axis for a binary **Pane** layout tree node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitAxis {
    Row,
    Col,
}

/// Recursive binary split tree representing **Pane** placement inside a **Workspace**.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LayoutNode {
    Leaf {
        pane_id: String,
    },
    Split {
        axis: SplitAxis,
        ratio_bp: u16,
        first: Box<LayoutNode>,
        second: Box<LayoutNode>,
    },
}

impl LayoutNode {
    /// Clamps split ratios into `[100, 900]` basis points recursively.
    #[must_use]
    pub fn normalized(self) -> Self {
        match self {
            Self::Leaf { pane_id } => Self::Leaf { pane_id },
            Self::Split {
                axis,
                ratio_bp,
                first,
                second,
            } => Self::Split {
                axis,
                ratio_bp: ratio_bp.clamp(100, 900),
                first: Box::new(first.normalized()),
                second: Box::new(second.normalized()),
            },
        }
    }
}

/// Persistent or managed **Workspace** domain entity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub root_dir: PathBuf,
    pub kitty_tab_id: Option<u64>,
    pub layout: LayoutPreset,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_tree: Option<LayoutNode>,
    pub panes: Vec<Pane>,
}

/// Persistent or managed **Pane** domain entity inside a **Workspace**.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pane {
    pub id: String,
    pub title: String,
    pub role: PaneRole,
    pub kitty_window_id: Option<u64>,
    pub cwd: Option<PathBuf>,
}

/// Screen edge for a Kitty `os-window-dock`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockEdge {
    Left,
    Top,
    Right,
    Bottom,
}

impl DockEdge {
    #[must_use]
    pub const fn as_cli_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Top => "top",
            Self::Right => "right",
            Self::Bottom => "bottom",
        }
    }
}

/// Size specification for a Kitty `os-window-dock`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DockSize {
    Cells(u16),
    Percent(u8),
}

impl DockSize {
    #[must_use]
    pub fn as_cli_arg(self) -> String {
        match self {
            Self::Cells(cells) => cells.to_string(),
            Self::Percent(pct) => format!("{pct}%"),
        }
    }
}

/// Split placement for launching a new **Pane** inside an existing **Workspace**.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SplitLocation {
    #[default]
    Default,
    First,
    After,
    Before,
    Neighbor,
    Last,
    VSplit,
    HSplit,
    Split,
}

impl SplitLocation {
    #[must_use]
    pub const fn as_cli_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::First => "first",
            Self::After => "after",
            Self::Before => "before",
            Self::Neighbor => "neighbor",
            Self::Last => "last",
            Self::VSplit => "vsplit",
            Self::HSplit => "hsplit",
            Self::Split => "split",
        }
    }
}

/// Request to open a new Kitty tab representing a **Workspace**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchWorkspaceRequest {
    pub title: String,
    pub cwd: Option<PathBuf>,
    pub pane_title: Option<String>,
    pub command: Vec<String>,
    pub env: Vec<(String, String)>,
    pub keep_focus: bool,
}

/// Request to open a new **Pane** inside an existing **Workspace** tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPaneRequest {
    pub tab_id: u64,
    pub title: Option<String>,
    pub cwd: Option<PathBuf>,
    pub location: SplitLocation,
    pub bias_percent: Option<u8>,
    pub command: Vec<String>,
    pub env: Vec<(String, String)>,
    pub keep_focus: bool,
}

/// Request to launch a persistent `os-window-dock` chrome **Pane**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchDockRequest {
    pub edge: DockEdge,
    pub size: DockSize,
    pub skip_focus: bool,
    pub title: Option<String>,
    pub cwd: Option<PathBuf>,
    pub command: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// Live OS-window snapshot returned by `KittyPort::ls`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CockpitOsWindow {
    pub id: u64,
    pub is_active: bool,
    pub is_focused: bool,
    pub wm_class: String,
    pub wm_name: String,
    pub workspaces: Vec<WorkspaceSnapshot>,
}

/// Live Kitty tab snapshot mapped to a **Workspace**.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceSnapshot {
    pub id: u64,
    pub title: String,
    pub title_overridden: bool,
    pub is_active: bool,
    pub is_focused: bool,
    pub layout: String,
    pub enabled_layouts: Vec<String>,
    pub panes: Vec<PaneSnapshot>,
}

/// Live Kitty window snapshot mapped to a **Pane**.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneSnapshot {
    pub id: u64,
    pub title: String,
    pub title_overridden: bool,
    pub is_active: bool,
    pub is_focused: bool,
    pub is_self: bool,
    pub pid: Option<u32>,
    pub cwd: Option<PathBuf>,
    pub cmdline: Vec<String>,
    pub foreground_processes: Vec<ForegroundProcess>,
    pub at_prompt: bool,
    pub in_alternate_screen: bool,
}

impl PaneSnapshot {
    /// Returns `true` when the **Pane** appears to host an active foreground process beyond an idle shell prompt.
    #[must_use]
    pub fn has_active_child_process(&self) -> bool {
        self.in_alternate_screen
            || !self.at_prompt
            || self.foreground_processes.len() > 1
            || self
                .foreground_processes
                .iter()
                .any(|proc_info| Some(proc_info.pid) != self.pid)
    }
}

/// Live foreground process entry inside a Kitty window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForegroundProcess {
    pub pid: u32,
    pub cwd: Option<PathBuf>,
    pub cmdline: Vec<String>,
}

/// Errors returned by a `KittyPort` implementation.
#[derive(Debug, Error)]
pub enum KittyError {
    #[error("kitty command `{command}` failed (exit={code:?}): {stderr}")]
    CommandFailed {
        command: String,
        code: Option<i32>,
        stderr: String,
    },
    #[error("io error communicating with kitty: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid kitty output while {context}: {details}")]
    InvalidOutput { context: String, details: String },
    #[error("{kind} with id {id} was not found")]
    NotFound { kind: &'static str, id: u64 },
    #[error("invalid kitty argument: {0}")]
    InvalidArgument(String),
}
