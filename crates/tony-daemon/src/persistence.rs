use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Context;
use tony_core::{LayoutNode, LayoutPreset, Pane, PaneRole, Workspace};
use serde::{Deserialize, Serialize};

/// Resolves the default `workspaces.toml` path under XDG config (`~/.config/tony-the-cat/workspaces.toml`).
#[must_use]
pub fn default_workspaces_config_path(xdg_config_override: Option<&Path>) -> PathBuf {
    let base = xdg_config_override
        .map(Path::to_path_buf)
        .or_else(|| {
            std::env::var_os("XDG_CONFIG_HOME")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        })
        .or_else(dirs::config_dir)
        .unwrap_or_else(|| PathBuf::from(".config"));

    base.join("tony-the-cat").join("workspaces.toml")
}

/// Loaded persistent **Workspace** configuration from `workspaces.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LoadedWorkspaces {
    pub active_workspace_id: Option<String>,
    pub workspaces: Vec<Workspace>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PersistedConfig {
    #[serde(default)]
    active_workspace_id: Option<String>,
    #[serde(default)]
    workspaces: Vec<PersistedWorkspace>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedWorkspace {
    id: String,
    name: String,
    root_dir: PathBuf,
    #[serde(default = "default_layout_preset")]
    layout: LayoutPreset,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    layout_tree: Option<LayoutNode>,
    #[serde(default)]
    panes: Vec<PersistedPane>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedPane {
    id: String,
    title: String,
    role: PaneRole,
    #[serde(default)]
    cwd: Option<PathBuf>,
}

const fn default_layout_preset() -> LayoutPreset {
    LayoutPreset::Split70_30
}

impl From<&Workspace> for PersistedWorkspace {
    fn from(ws: &Workspace) -> Self {
        Self {
            id: ws.id.clone(),
            name: ws.name.clone(),
            root_dir: ws.root_dir.clone(),
            layout: ws.layout,
            layout_tree: ws.layout_tree.clone().map(LayoutNode::normalized),
            panes: ws.panes.iter().map(PersistedPane::from).collect(),
        }
    }
}

impl From<PersistedWorkspace> for Workspace {
    fn from(ws: PersistedWorkspace) -> Self {
        Self {
            id: ws.id,
            name: ws.name,
            root_dir: ws.root_dir,
            kitty_tab_id: None,
            layout: ws.layout,
            layout_tree: ws.layout_tree.map(LayoutNode::normalized),
            panes: ws.panes.into_iter().map(Pane::from).collect(),
        }
    }
}

impl From<&Pane> for PersistedPane {
    fn from(pane: &Pane) -> Self {
        Self {
            id: pane.id.clone(),
            title: pane.title.clone(),
            role: pane.role.clone(),
            cwd: pane.cwd.clone(),
        }
    }
}

impl From<PersistedPane> for Pane {
    fn from(pane: PersistedPane) -> Self {
        Self {
            id: pane.id,
            title: pane.title,
            role: pane.role,
            kitty_window_id: None,
            cwd: pane.cwd,
        }
    }
}

/// File-backed store for `workspaces.toml`.
#[derive(Debug, Clone)]
pub struct WorkspaceConfigStore {
    path: PathBuf,
}

impl WorkspaceConfigStore {
    /// Creates a store targeting `path`.
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Returns the underlying config file path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads saved **Workspaces**, returning an empty config if the file does not yet exist.
    pub fn load(&self) -> anyhow::Result<LoadedWorkspaces> {
        if !self.path.exists() {
            return Ok(LoadedWorkspaces::default());
        }
        let raw = fs::read_to_string(&self.path)
            .with_context(|| format!("reading {}", self.path.display()))?;
        if raw.trim().is_empty() {
            return Ok(LoadedWorkspaces::default());
        }
        let parsed: PersistedConfig =
            toml::from_str(&raw).with_context(|| format!("parsing {}", self.path.display()))?;
        Ok(LoadedWorkspaces {
            active_workspace_id: parsed.active_workspace_id,
            workspaces: parsed
                .workspaces
                .into_iter()
                .map(Workspace::from)
                .collect(),
        })
    }

    /// Atomically saves **Workspaces** and active workspace ID to `workspaces.toml`.
    pub fn save(&self, workspaces: &[Workspace], active_workspace_id: Option<&str>) -> anyhow::Result<()> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .with_context(|| format!("creating config dir {}", parent.display()))?;
        }

        let payload = PersistedConfig {
            active_workspace_id: active_workspace_id.map(str::to_string),
            workspaces: workspaces.iter().map(PersistedWorkspace::from).collect(),
        };
        let encoded = toml::to_string_pretty(&payload).context("serializing workspaces.toml")?;

        let tmp_path = self.path.with_extension("toml.tmp");
        fs::write(&tmp_path, encoded)
            .with_context(|| format!("writing temp config {}", tmp_path.display()))?;
        fs::rename(&tmp_path, &self.path)
            .with_context(|| format!("renaming {} to {}", tmp_path.display(), self.path.display()))?;
        Ok(())
    }
}
