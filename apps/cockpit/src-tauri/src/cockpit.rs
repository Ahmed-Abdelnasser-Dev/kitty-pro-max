use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use tony_core::{
    FolderSuggestion, LayoutNode, LayoutPreset, Pane, PaneRole, SystemToolResolver, ToolResolver,
    Workspace,
};
use tony_daemon::folders::{
    default_seed_roots, derive_workspace_name, discover_folder_suggestions, expand_tilde,
};
use tony_daemon::persistence::WorkspaceConfigStore;
use tony_pty::{PtySpawnConfig, ShellOption, detect_available_shells};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    Claude,
    Gemini,
    Codex,
}

impl AgentKind {
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Gemini => "Gemini",
            Self::Codex => "Codex",
        }
    }

    #[must_use]
    pub const fn candidates(self) -> &'static [&'static str] {
        match self {
            Self::Claude => &["claude"],
            Self::Gemini => &["gemini", "agy"],
            Self::Codex => &["codex"],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PaneKind {
    Terminal { shell_id: Option<String> },
    Agent { agent: AgentKind },
    Files,
    Editor { file_path: Option<PathBuf> },
    System,
    Webpage { url: String },
}

impl PaneKind {
    #[must_use]
    pub fn is_pty(&self) -> bool {
        matches!(self, Self::Terminal { .. } | Self::Agent { .. })
    }

    #[must_use]
    pub fn default_title(&self) -> String {
        match self {
            Self::Terminal { .. } => "Main Shell".into(),
            Self::Agent { agent } => agent.display_name().into(),
            Self::Files => "File Explorer".into(),
            Self::Editor { file_path } => file_path
                .as_deref()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .map_or_else(|| "Text Editor".into(), ToString::to_string),
            Self::System => "System & Containers".into(),
            Self::Webpage { .. } => "Webpage".into(),
        }
    }

    fn to_core_role(&self) -> PaneRole {
        match self {
            Self::Terminal { .. } => PaneRole::Shell,
            Self::Agent {
                agent: AgentKind::Claude,
            } => PaneRole::Claude,
            Self::Agent {
                agent: AgentKind::Gemini,
            } => PaneRole::Gemini,
            Self::Agent {
                agent: AgentKind::Codex,
            } => PaneRole::Codex,
            Self::Files => PaneRole::Custom("files".into()),
            Self::Editor { .. } => PaneRole::Editor,
            Self::System => PaneRole::Resources,
            Self::Webpage { .. } => PaneRole::Browser,
        }
    }

    fn from_core_role(role: &PaneRole) -> Self {
        match role {
            PaneRole::Shell | PaneRole::Chrome => Self::Terminal { shell_id: None },
            PaneRole::Claude => Self::Agent {
                agent: AgentKind::Claude,
            },
            PaneRole::Gemini => Self::Agent {
                agent: AgentKind::Gemini,
            },
            PaneRole::Codex => Self::Agent {
                agent: AgentKind::Codex,
            },
            PaneRole::Editor => Self::Editor { file_path: None },
            PaneRole::Resources => Self::System,
            PaneRole::Browser => Self::Webpage {
                url: "http://localhost:5173".into(),
            },
            PaneRole::Custom(tag) if tag == "files" => Self::Files,
            PaneRole::Custom(_) => Self::Terminal { shell_id: None },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopPane {
    pub id: String,
    pub title: String,
    pub kind: PaneKind,
    pub cwd: Option<PathBuf>,
    pub running: bool,
    pub needs_attention: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopWorkspace {
    pub id: String,
    pub name: String,
    pub root_dir: PathBuf,
    pub git_branch: Option<String>,
    pub layout: LayoutPreset,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_tree: Option<LayoutNode>,
    pub focused_pane_id: Option<String>,
    pub panes: Vec<DesktopPane>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrationItem {
    pub id: String,
    pub name: String,
    pub command: String,
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirEntryItem {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootstrapSnapshot {
    pub workspaces: Vec<DesktopWorkspace>,
    pub active_workspace_id: Option<String>,
    pub available_shells: Vec<ShellOption>,
    pub suggested_folders: Vec<FolderSuggestion>,
    pub integrations: Vec<IntegrationItem>,
}

pub struct CockpitManager {
    store: WorkspaceConfigStore,
    workspaces: Vec<DesktopWorkspace>,
    active_workspace_id: Option<String>,
    last_split_layout: HashMap<String, LayoutPreset>,
    next_id: u64,
}

impl CockpitManager {
    pub fn load(store: WorkspaceConfigStore) -> anyhow::Result<Self> {
        let config_exists = store.path().exists();
        let loaded = store.load()?;
        let mut workspaces: Vec<DesktopWorkspace> = loaded
            .workspaces
            .into_iter()
            .map(|ws| {
                let git_branch = read_git_branch(&ws.root_dir);
                let panes: Vec<DesktopPane> = ws
                    .panes
                    .into_iter()
                    .map(|p| DesktopPane {
                        id: p.id,
                        title: p.title,
                        kind: PaneKind::from_core_role(&p.role),
                        cwd: p.cwd,
                        running: false,
                        needs_attention: false,
                    })
                    .collect();
                let focused_pane_id = panes.first().map(|p| p.id.clone());
                DesktopWorkspace {
                    id: ws.id,
                    name: ws.name,
                    root_dir: ws.root_dir,
                    git_branch,
                    layout: ws.layout,
                    layout_tree: ws.layout_tree.map(LayoutNode::normalized),
                    focused_pane_id,
                    panes,
                }
            })
            .collect();

        let mut next_id = 100u64;
        for ws in &workspaces {
            if let Some(n) = parse_seq_id(&ws.id) {
                next_id = next_id.max(n + 1);
            }
            for p in &ws.panes {
                if let Some(n) = parse_seq_id(&p.id) {
                    next_id = next_id.max(n + 1);
                }
            }
        }

        if workspaces.is_empty() && !config_exists {
            let fallback_dir = default_workspace_dir();
            let name = derive_workspace_name(&fallback_dir, None);
            let branch = read_git_branch(&fallback_dir);
            let pane_id = "pane-1".to_string();
            workspaces.push(DesktopWorkspace {
                id: "ws-1".to_string(),
                name,
                root_dir: fallback_dir.clone(),
                git_branch: branch,
                layout: LayoutPreset::Split70_30,
                layout_tree: None,
                focused_pane_id: Some(pane_id.clone()),
                panes: vec![DesktopPane {
                    id: pane_id,
                    title: "Main Shell".into(),
                    kind: PaneKind::Terminal { shell_id: None },
                    cwd: Some(fallback_dir),
                    running: false,
                    needs_attention: false,
                }],
            });
        }

        let active_workspace_id = loaded
            .active_workspace_id
            .filter(|id| workspaces.iter().any(|w| &w.id == id))
            .or_else(|| workspaces.first().map(|w| w.id.clone()));

        let last_split_layout = workspaces
            .iter()
            .filter(|w| w.layout != LayoutPreset::Focus)
            .map(|w| (w.id.clone(), w.layout))
            .collect();

        let manager = Self {
            store,
            workspaces,
            active_workspace_id,
            last_split_layout,
            next_id,
        };
        manager.persist()?;
        Ok(manager)
    }

    fn alloc_id(&mut self, prefix: &str) -> String {
        self.next_id += 1;
        format!("{prefix}-{}", self.next_id)
    }

    pub fn persist(&self) -> anyhow::Result<()> {
        let core_ws: Vec<Workspace> = self
            .workspaces
            .iter()
            .map(|ws| Workspace {
                id: ws.id.clone(),
                name: ws.name.clone(),
                root_dir: ws.root_dir.clone(),
                kitty_tab_id: None,
                layout: ws.layout,
                layout_tree: ws.layout_tree.clone(),
                panes: ws
                    .panes
                    .iter()
                    .map(|p| Pane {
                        id: p.id.clone(),
                        title: p.title.clone(),
                        role: p.kind.to_core_role(),
                        kitty_window_id: None,
                        cwd: p.cwd.clone(),
                    })
                    .collect(),
            })
            .collect();
        self.store
            .save(&core_ws, self.active_workspace_id.as_deref())
    }

    #[must_use]
    pub fn snapshot(&self, resolver: &dyn ToolResolver) -> BootstrapSnapshot {
        let seed_roots = default_seed_roots(None);
        BootstrapSnapshot {
            workspaces: self.workspaces.clone(),
            active_workspace_id: self.active_workspace_id.clone(),
            available_shells: detect_available_shells(resolver),
            suggested_folders: discover_folder_suggestions(&seed_roots),
            integrations: detect_integrations(resolver),
        }
    }

    #[must_use]
    pub fn workspaces(&self) -> &[DesktopWorkspace] {
        &self.workspaces
    }

    #[must_use]
    pub fn active_workspace_id(&self) -> Option<&str> {
        self.active_workspace_id.as_deref()
    }

    pub fn create_workspace(
        &mut self,
        root_dir: &Path,
        requested_name: Option<&str>,
    ) -> anyhow::Result<DesktopWorkspace> {
        let expanded = expand_tilde(root_dir, None);
        if !expanded.is_dir() {
            anyhow::bail!("folder does not exist: {}", expanded.display());
        }
        let ws_id = self.alloc_id("ws");
        let pane_id = self.alloc_id("pane");
        let name = derive_workspace_name(&expanded, requested_name);
        let branch = read_git_branch(&expanded);
        let ws = DesktopWorkspace {
            id: ws_id.clone(),
            name,
            root_dir: expanded.clone(),
            git_branch: branch,
            layout: LayoutPreset::Split70_30,
            layout_tree: None,
            focused_pane_id: Some(pane_id.clone()),
            panes: vec![DesktopPane {
                id: pane_id,
                title: "Main Shell".into(),
                kind: PaneKind::Terminal { shell_id: None },
                cwd: Some(expanded),
                running: false,
                needs_attention: false,
            }],
        };
        self.workspaces.push(ws.clone());
        self.last_split_layout
            .insert(ws_id.clone(), LayoutPreset::Split70_30);
        self.active_workspace_id = Some(ws_id);
        self.persist()?;
        Ok(ws)
    }

    pub fn switch_workspace(&mut self, workspace_id: &str) -> anyhow::Result<()> {
        if !self.workspaces.iter().any(|w| w.id == workspace_id) {
            anyhow::bail!("workspace not found: {workspace_id}");
        }
        self.active_workspace_id = Some(workspace_id.to_string());
        self.persist()
    }

    pub fn rename_workspace(
        &mut self,
        workspace_id: &str,
        new_name: &str,
    ) -> anyhow::Result<()> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            anyhow::bail!("workspace name cannot be empty");
        }
        let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == workspace_id) else {
            anyhow::bail!("workspace not found: {workspace_id}");
        };
        ws.name = trimmed.to_string();
        self.persist()
    }

    pub fn remove_workspace(&mut self, workspace_id: &str) -> anyhow::Result<Vec<String>> {
        let Some(idx) = self.workspaces.iter().position(|w| w.id == workspace_id) else {
            anyhow::bail!("workspace not found: {workspace_id}");
        };
        let removed = self.workspaces.remove(idx);
        self.last_split_layout.remove(workspace_id);
        let pane_ids: Vec<String> = removed.panes.into_iter().map(|p| p.id).collect();
        if self.active_workspace_id.as_deref() == Some(workspace_id) {
            self.active_workspace_id = self.workspaces.first().map(|w| w.id.clone());
        }
        self.persist()?;
        Ok(pane_ids)
    }

    pub fn set_layout(
        &mut self,
        workspace_id: &str,
        layout: LayoutPreset,
    ) -> anyhow::Result<()> {
        let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == workspace_id) else {
            anyhow::bail!("workspace not found: {workspace_id}");
        };
        ws.layout = layout;
        if layout != LayoutPreset::Focus {
            self.last_split_layout.insert(workspace_id.to_string(), layout);
        }
        self.persist()
    }

    pub fn set_layout_tree(
        &mut self,
        workspace_id: &str,
        layout: LayoutPreset,
        layout_tree: Option<LayoutNode>,
        pane_order: Option<Vec<String>>,
    ) -> anyhow::Result<()> {
        let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == workspace_id) else {
            anyhow::bail!("workspace not found: {workspace_id}");
        };
        ws.layout = layout;
        if layout != LayoutPreset::Focus {
            self.last_split_layout.insert(workspace_id.to_string(), layout);
        }
        ws.layout_tree = layout_tree.map(LayoutNode::normalized);
        if let Some(order) = pane_order {
            reorder_panes(&mut ws.panes, &order);
        }
        self.persist()
    }

    pub fn open_or_focus_pane(
        &mut self,
        workspace_id: &str,
        kind: PaneKind,
        force_new: bool,
        custom_title: Option<String>,
    ) -> anyhow::Result<(DesktopPane, bool)> {
        let existing_id = if !force_new {
            let ws = self
                .workspaces
                .iter()
                .find(|w| w.id == workspace_id)
                .ok_or_else(|| anyhow::anyhow!("workspace not found: {workspace_id}"))?;
            match &kind {
                PaneKind::Agent { agent } => ws
                    .panes
                    .iter()
                    .find(|p| matches!(p.kind, PaneKind::Agent { agent: a } if a == *agent))
                    .map(|p| p.id.clone()),
                PaneKind::Files => ws
                    .panes
                    .iter()
                    .find(|p| matches!(p.kind, PaneKind::Files))
                    .map(|p| p.id.clone()),
                PaneKind::System => ws
                    .panes
                    .iter()
                    .find(|p| matches!(p.kind, PaneKind::System))
                    .map(|p| p.id.clone()),
                PaneKind::Editor { file_path: Some(fp) } => ws
                    .panes
                    .iter()
                    .find(|p| matches!(&p.kind, PaneKind::Editor { file_path: Some(efp) } if efp == fp))
                    .map(|p| p.id.clone()),
                _ => None,
            }
        } else {
            None
        };

        if let Some(pid) = existing_id {
            let ws = self
                .workspaces
                .iter_mut()
                .find(|w| w.id == workspace_id)
                .expect("workspace exists");
            ws.focused_pane_id = Some(pid.clone());
            let pane = ws
                .panes
                .iter_mut()
                .find(|p| p.id == pid)
                .expect("pane exists");
            pane.needs_attention = false;
            let cloned = pane.clone();
            self.persist()?;
            return Ok((cloned, false));
        }

        let pane_id = self.alloc_id("pane");
        let ws = self
            .workspaces
            .iter_mut()
            .find(|w| w.id == workspace_id)
            .ok_or_else(|| anyhow::anyhow!("workspace not found: {workspace_id}"))?;

        let pane = DesktopPane {
            id: pane_id.clone(),
            title: custom_title.unwrap_or_else(|| kind.default_title()),
            kind,
            cwd: Some(ws.root_dir.clone()),
            running: false,
            needs_attention: false,
        };
        ws.panes.push(pane.clone());
        ws.focused_pane_id = Some(pane_id);
        if ws.layout == LayoutPreset::Focus {
            ws.layout = self
                .last_split_layout
                .get(workspace_id)
                .copied()
                .unwrap_or(LayoutPreset::Split70_30);
        }
        self.persist()?;
        Ok((pane, true))
    }

    pub fn focus_pane(&mut self, workspace_id: &str, pane_id: &str) -> anyhow::Result<()> {
        let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == workspace_id) else {
            anyhow::bail!("workspace not found: {workspace_id}");
        };
        let Some(pane) = ws.panes.iter_mut().find(|p| p.id == pane_id) else {
            anyhow::bail!("pane not found: {pane_id}");
        };
        pane.needs_attention = false;
        ws.focused_pane_id = Some(pane_id.to_string());
        self.persist()
    }

    pub fn close_pane(&mut self, workspace_id: &str, pane_id: &str) -> anyhow::Result<()> {
        let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == workspace_id) else {
            anyhow::bail!("workspace not found: {workspace_id}");
        };
        ws.panes.retain(|p| p.id != pane_id);
        ws.layout_tree = ws
            .layout_tree
            .take()
            .and_then(|tree| prune_pane_from_tree(tree, pane_id));
        if ws.focused_pane_id.as_deref() == Some(pane_id) {
            ws.focused_pane_id = ws.panes.first().map(|p| p.id.clone());
        }
        self.persist()
    }

    pub fn update_pane_url(
        &mut self,
        workspace_id: &str,
        pane_id: &str,
        url: String,
    ) -> anyhow::Result<()> {
        let trimmed = url.trim();
        if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
            anyhow::bail!("only http:// or https:// URLs are supported");
        }
        let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == workspace_id) else {
            anyhow::bail!("workspace not found: {workspace_id}");
        };
        let Some(pane) = ws.panes.iter_mut().find(|p| p.id == pane_id) else {
            anyhow::bail!("pane not found: {pane_id}");
        };
        if let PaneKind::Webpage { url: slot } = &mut pane.kind {
            *slot = trimmed.to_string();
        }
        self.persist()
    }

    pub fn swap_panes(
        &mut self,
        workspace_id: &str,
        source_pane_id: &str,
        target_pane_id: &str,
    ) -> anyhow::Result<()> {
        let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == workspace_id) else {
            anyhow::bail!("workspace not found: {workspace_id}");
        };
        let Some(src_idx) = ws.panes.iter().position(|p| p.id == source_pane_id) else {
            anyhow::bail!("pane not found: {source_pane_id}");
        };
        let Some(dst_idx) = ws.panes.iter().position(|p| p.id == target_pane_id) else {
            anyhow::bail!("pane not found: {target_pane_id}");
        };
        if src_idx != dst_idx {
            ws.panes.swap(src_idx, dst_idx);
            if let Some(ref mut tree) = ws.layout_tree {
                swap_panes_in_tree(tree, source_pane_id, target_pane_id);
            }
            self.persist()?;
        }
        Ok(())
    }

    pub fn set_pane_running(&mut self, pane_id: &str, running: bool) {
        for ws in &mut self.workspaces {
            if let Some(p) = ws.panes.iter_mut().find(|p| p.id == pane_id) {
                p.running = running;
            }
        }
    }

    #[must_use]
    pub fn find_pane(&self, pane_id: &str) -> Option<(&DesktopWorkspace, &DesktopPane)> {
        for ws in &self.workspaces {
            if let Some(p) = ws.panes.iter().find(|p| p.id == pane_id) {
                return Some((ws, p));
            }
        }
        None
    }

    #[must_use]
    pub fn build_spawn_config(
        &self,
        pane_id: &str,
        cols: u16,
        rows: u16,
        resolver: &dyn ToolResolver,
    ) -> Option<PtySpawnConfig> {
        let (ws, pane) = self.find_pane(pane_id)?;
        let cwd = pane.cwd.clone().or_else(|| Some(ws.root_dir.clone()));
        let shells = detect_available_shells(resolver);

        match &pane.kind {
            PaneKind::Terminal { shell_id } => {
                let chosen = shell_id
                    .as_deref()
                    .and_then(|id| shells.iter().find(|s| s.id == id))
                    .or_else(|| shells.iter().find(|s| s.is_default))
                    .or_else(|| shells.first());
                let (program, args) = if let Some(s) = chosen {
                    (s.program.clone(), s.args.clone())
                } else {
                    #[cfg(windows)]
                    {
                        ("cmd.exe".into(), vec![])
                    }
                    #[cfg(not(windows))]
                    {
                        ("/bin/sh".into(), vec![])
                    }
                };
                Some(PtySpawnConfig {
                    pane_id: pane.id.clone(),
                    cwd,
                    program,
                    args,
                    env: vec![],
                    cols,
                    rows,
                })
            }
            PaneKind::Agent { agent } => {
                let bin = resolver.resolve_binary(agent.candidates());
                let default_shell = shells
                    .iter()
                    .find(|s| s.is_default)
                    .or_else(|| shells.first());
                let (program, args) = agent_spawn_command(
                    bin.as_deref(),
                    default_shell,
                    agent.display_name(),
                    SpawnPlatform::current(),
                );
                Some(PtySpawnConfig {
                    pane_id: pane.id.clone(),
                    cwd,
                    program,
                    args,
                    env: vec![],
                    cols,
                    rows,
                })
            }
            _ => None,
        }
    }
}

/// Target platform for [`agent_spawn_command`]; a plain enum so every branch is testable anywhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnPlatform {
    Unix,
    Windows,
}

impl SpawnPlatform {
    #[must_use]
    pub const fn current() -> Self {
        #[cfg(windows)]
        {
            Self::Windows
        }
        #[cfg(not(windows))]
        {
            Self::Unix
        }
    }
}

/// Builds the `(program, args)` that starts an agent **Pane**.
///
/// With a resolved binary it is launched directly, except Windows batch shims (`.cmd`, `.bat`)
/// which must run through `cmd.exe`. Without one, a "not found" notice is shown and the user is
/// left in the default shell.
#[must_use]
pub fn agent_spawn_command(
    bin: Option<&Path>,
    default_shell: Option<&ShellOption>,
    display_name: &str,
    platform: SpawnPlatform,
) -> (String, Vec<String>) {
    match (platform, bin) {
        (SpawnPlatform::Unix, Some(bin)) => (bin.display().to_string(), vec![]),
        (SpawnPlatform::Unix, None) => {
            let shell_prog = default_shell.map_or_else(|| "/bin/sh".to_string(), |s| s.program.clone());
            let msg = format!(
                "printf '\\033[33m{display_name} CLI not found on PATH.\\033[0m\\n'; exec {shell_prog}"
            );
            ("/bin/sh".into(), vec!["-c".into(), msg])
        }
        (SpawnPlatform::Windows, Some(bin)) => {
            let path = bin.display().to_string();
            let lower = path.to_ascii_lowercase();
            if lower.ends_with(".cmd") || lower.ends_with(".bat") {
                if path.contains(CMD_METACHARACTERS) {
                    return windows_notice(
                        default_shell,
                        &format!(
                            "{display_name} CLI found at {path}, but cmd.exe cannot run that path safely. Move it to a folder without & ^ % ( ) < > | ! characters."
                        ),
                        &format!("{display_name} CLI is installed in a folder whose name cmd.exe cannot run safely."),
                    );
                }
                ("cmd.exe".into(), vec!["/C".into(), path])
            } else {
                (path, vec![])
            }
        }
        (SpawnPlatform::Windows, None) => {
            let msg = format!("{display_name} CLI not found on PATH.");
            windows_notice(default_shell, &msg, &msg)
        }
    }
}

/// Characters `cmd.exe /C` would strip, split on, or interpret inside a shim path.
const CMD_METACHARACTERS: [char; 10] = ['&', '^', '%', '(', ')', '<', '>', '|', '!', '"'];

/// Windows notice shell: PowerShell prints `pwsh_msg` (single-quoted, quotes doubled); `cmd.exe`
/// echoes `cmd_msg`, which must not contain anything cmd treats specially.
fn windows_notice(default_shell: Option<&ShellOption>, pwsh_msg: &str, cmd_msg: &str) -> (String, Vec<String>) {
    match default_shell {
        Some(s) if s.id == "pwsh" || s.id == "powershell" => (
            s.program.clone(),
            vec![
                "-NoLogo".into(),
                "-NoExit".into(),
                "-Command".into(),
                format!("Write-Host '{}' -ForegroundColor Yellow", pwsh_msg.replace('\'', "''")),
            ],
        ),
        _ => ("cmd.exe".into(), vec!["/K".into(), format!("echo {cmd_msg}")]),
    }
}

#[must_use]
pub fn detect_integrations(resolver: &dyn ToolResolver) -> Vec<IntegrationItem> {
    let specs = [
        ("code", "VS Code", &["code"][..]),
        ("kb", "kb Browser", &["kb"][..]),
        ("nvim", "Neovim", &["nvim"][..]),
        ("micro", "Micro Editor", &["micro"][..]),
        ("emulator", "Android Emulator", &["emulator"][..]),
        ("godot", "Godot", &["godot", "godot-mono"][..]),
    ];
    specs
        .into_iter()
        .map(|(id, name, cands)| {
            let resolved = resolver.resolve_binary(cands);
            IntegrationItem {
                id: id.to_string(),
                name: name.to_string(),
                command: resolved
                    .as_ref()
                    .map_or_else(|| id.to_string(), |p| p.display().to_string()),
                available: resolved.is_some(),
            }
        })
        .collect()
}

pub fn list_directory(dir: &Path) -> anyhow::Result<Vec<DirEntryItem>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if name == ".git" || name == "target" || name == "node_modules" {
            continue;
        }
        let meta = entry.metadata()?;
        entries.push(DirEntryItem {
            name: name.to_string(),
            path,
            is_dir: meta.is_dir(),
            size_bytes: meta.len(),
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(entries)
}

#[must_use]
pub fn read_git_branch(dir: &Path) -> Option<String> {
    let mut cur = Some(dir);
    while let Some(d) = cur {
        let head = d.join(".git").join("HEAD");
        if let Ok(raw) = fs::read_to_string(head) {
            let trimmed = raw.trim();
            if let Some(branch) = trimmed.strip_prefix("ref: refs/heads/") {
                return Some(branch.to_string());
            }
            return Some(trimmed.chars().take(7).collect());
        }
        cur = d.parent();
    }
    None
}

fn default_workspace_dir() -> PathBuf {
    if let Some(home) = dirs::home_dir() {
        let prog = home.join("Programming");
        if prog.is_dir() {
            return prog;
        }
        return home;
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn parse_seq_id(id: &str) -> Option<u64> {
    id.rsplit('-').next()?.parse().ok()
}

fn reorder_panes(panes: &mut Vec<DesktopPane>, order: &[String]) {
    let mut remaining = std::mem::take(panes);
    let mut reordered = Vec::with_capacity(remaining.len());
    for id in order {
        if let Some(pos) = remaining.iter().position(|p| p.id == *id) {
            reordered.push(remaining.remove(pos));
        }
    }
    reordered.extend(remaining);
    *panes = reordered;
}

fn prune_pane_from_tree(node: LayoutNode, pane_id: &str) -> Option<LayoutNode> {
    match node {
        LayoutNode::Leaf { pane_id: id } => (id != pane_id).then_some(LayoutNode::Leaf { pane_id: id }),
        LayoutNode::Split {
            axis,
            ratio_bp,
            first,
            second,
        } => {
            let left = prune_pane_from_tree(*first, pane_id);
            let right = prune_pane_from_tree(*second, pane_id);
            match (left, right) {
                (Some(a), Some(b)) => Some(LayoutNode::Split {
                    axis,
                    ratio_bp,
                    first: Box::new(a),
                    second: Box::new(b),
                }),
                (Some(child), None) | (None, Some(child)) => Some(child),
                (None, None) => None,
            }
        }
    }
}

fn swap_panes_in_tree(node: &mut LayoutNode, a: &str, b: &str) {
    match node {
        LayoutNode::Leaf { pane_id } => {
            if pane_id == a {
                *pane_id = b.to_string();
            } else if pane_id == b {
                *pane_id = a.to_string();
            }
        }
        LayoutNode::Split { first, second, .. } => {
            swap_panes_in_tree(first, a, b);
            swap_panes_in_tree(second, a, b);
        }
    }
}

#[must_use]
pub fn system_tool_resolver() -> SystemToolResolver {
    SystemToolResolver::new()
}

#[cfg(test)]
mod agent_spawn_tests {
    use super::*;

    fn shell(id: &str, program: &str) -> ShellOption {
        ShellOption {
            id: id.into(),
            name: id.into(),
            program: program.into(),
            args: vec![],
            is_default: true,
        }
    }

    #[test]
    fn unix_found_runs_binary_directly() {
        let (p, a) = agent_spawn_command(
            Some(Path::new("/usr/bin/claude")),
            Some(&shell("zsh", "/usr/bin/zsh")),
            "Claude",
            SpawnPlatform::Unix,
        );
        assert_eq!(p, "/usr/bin/claude");
        assert!(a.is_empty());
    }

    #[test]
    fn unix_missing_prints_notice_then_execs_default_shell() {
        let (p, a) = agent_spawn_command(None, Some(&shell("zsh", "/usr/bin/zsh")), "Claude", SpawnPlatform::Unix);
        assert_eq!(p, "/bin/sh");
        assert_eq!(
            a,
            vec![
                "-c".to_string(),
                "printf '\\033[33mClaude CLI not found on PATH.\\033[0m\\n'; exec /usr/bin/zsh".to_string()
            ]
        );
    }

    #[test]
    fn unix_missing_without_shells_uses_bin_sh() {
        let (_, a) = agent_spawn_command(None, None, "Codex", SpawnPlatform::Unix);
        assert!(a[1].ends_with("; exec /bin/sh"), "{a:?}");
    }

    #[test]
    fn windows_cmd_shim_runs_through_cmd_exe() {
        let path = r"C:\Users\Jane Doe\AppData\Roaming\npm\claude.cmd";
        let (p, a) = agent_spawn_command(Some(Path::new(path)), None, "Claude", SpawnPlatform::Windows);
        assert_eq!(p, "cmd.exe");
        assert_eq!(a, vec!["/C".to_string(), path.to_string()]);
    }

    #[test]
    fn windows_uppercase_cmd_shim_runs_through_cmd_exe() {
        let path = r"C:\npm\CLAUDE.CMD";
        let (p, a) = agent_spawn_command(Some(Path::new(path)), None, "Claude", SpawnPlatform::Windows);
        assert_eq!(p, "cmd.exe");
        assert_eq!(a, vec!["/C".to_string(), path.to_string()]);
    }

    #[test]
    fn windows_bat_shim_runs_through_cmd_exe() {
        let path = r"C:\tools\codex.bat";
        let (p, a) = agent_spawn_command(Some(Path::new(path)), None, "Codex", SpawnPlatform::Windows);
        assert_eq!(p, "cmd.exe");
        assert_eq!(a, vec!["/C".to_string(), path.to_string()]);
    }

    #[test]
    fn windows_exe_runs_directly() {
        let path = r"C:\tools\claude.exe";
        let (p, a) = agent_spawn_command(Some(Path::new(path)), None, "Claude", SpawnPlatform::Windows);
        assert_eq!(p, path);
        assert!(a.is_empty());
    }

    #[test]
    fn windows_missing_with_pwsh_default() {
        let (p, a) = agent_spawn_command(None, Some(&shell("pwsh", "pwsh.exe")), "Claude", SpawnPlatform::Windows);
        assert_eq!(p, "pwsh.exe");
        assert_eq!(
            a,
            vec![
                "-NoLogo".to_string(),
                "-NoExit".to_string(),
                "-Command".to_string(),
                "Write-Host 'Claude CLI not found on PATH.' -ForegroundColor Yellow".to_string()
            ]
        );
    }

    #[test]
    fn windows_missing_with_powershell_default() {
        let (p, a) = agent_spawn_command(
            None,
            Some(&shell("powershell", "powershell.exe")),
            "Codex",
            SpawnPlatform::Windows,
        );
        assert_eq!(p, "powershell.exe");
        assert_eq!(a[0], "-NoLogo");
        assert_eq!(a[3], "Write-Host 'Codex CLI not found on PATH.' -ForegroundColor Yellow");
    }

    #[test]
    fn windows_missing_with_cmd_default_or_no_shells() {
        let expected = vec!["/K".to_string(), "echo Claude CLI not found on PATH.".to_string()];
        let (p, a) = agent_spawn_command(None, Some(&shell("cmd", "cmd.exe")), "Claude", SpawnPlatform::Windows);
        assert_eq!((p.as_str(), &a), ("cmd.exe", &expected));
        let (p, a) = agent_spawn_command(None, None, "Claude", SpawnPlatform::Windows);
        assert_eq!((p.as_str(), &a), ("cmd.exe", &expected));
    }

    #[test]
    fn windows_cmd_shim_with_metacharacter_path_never_uses_cmd_exe() {
        for ch in ['&', '^', '%', '(', ')', '<', '>', '|', '!', '"'] {
            let path = format!(r"C:\Users\a{ch}b\npm\claude.cmd");
            let (p, a) = agent_spawn_command(
                Some(Path::new(&path)),
                Some(&shell("pwsh", "pwsh.exe")),
                "Claude",
                SpawnPlatform::Windows,
            );
            assert_eq!(p, "pwsh.exe", "char {ch}");
            assert!(!a.iter().any(|x| x == "/C"), "char {ch}: {a:?}");
            assert!(a[3].contains("cmd.exe cannot run that path safely"), "char {ch}: {a:?}");
            let (p, a) = agent_spawn_command(Some(Path::new(&path)), None, "Claude", SpawnPlatform::Windows);
            assert_eq!(p, "cmd.exe", "char {ch}");
            assert_eq!(a[0], "/K", "char {ch}: {a:?}");
            assert_eq!(
                a[1],
                "echo Claude CLI is installed in a folder whose name cmd.exe cannot run safely.",
                "char {ch}"
            );
            assert!(!a[1].contains(ch), "char {ch}: {a:?}");
        }
    }

    #[test]
    fn windows_bat_shim_with_metacharacter_path_falls_back() {
        let (p, a) = agent_spawn_command(
            Some(Path::new(r"C:\a&b\codex.bat")),
            Some(&shell("pwsh", "pwsh.exe")),
            "Codex",
            SpawnPlatform::Windows,
        );
        assert_eq!(p, "pwsh.exe");
        assert_eq!(
            a[3],
            "Write-Host 'Codex CLI found at C:\\a&b\\codex.bat, but cmd.exe cannot run that path safely. Move it to a folder without & ^ % ( ) < > | ! characters.' -ForegroundColor Yellow"
        );
    }

    #[test]
    fn windows_pwsh_fallback_escapes_single_quotes_in_path() {
        let (_, a) = agent_spawn_command(
            Some(Path::new(r"C:\O'Neil&co\claude.cmd")),
            Some(&shell("pwsh", "pwsh.exe")),
            "Claude",
            SpawnPlatform::Windows,
        );
        assert!(a[3].contains(r"C:\O''Neil&co\claude.cmd"), "{a:?}");
        assert!(a[3].starts_with("Write-Host '"), "{a:?}");
    }

    #[test]
    fn windows_cmd_shim_with_only_spaces_still_uses_cmd_exe() {
        let path = r"C:\Program Files\my tools\claude.cmd";
        let (p, a) = agent_spawn_command(Some(Path::new(path)), None, "Claude", SpawnPlatform::Windows);
        assert_eq!(p, "cmd.exe");
        assert_eq!(a, vec!["/C".to_string(), path.to_string()]);
    }
}
