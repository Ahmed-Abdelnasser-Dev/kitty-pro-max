use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Context;
use tony_core::{
    CockpitSnapshot, ConfirmTarget, DaemonCommand, DaemonResponse, DockEdge, DockSize,
    FolderSuggestion, HostAdapters, KittyError, KittyPort, LaunchDockRequest, LaunchPaneRequest,
    LaunchWorkspaceRequest, LayoutPreset, Pane, PaneRole, PaneSnapshot, PaneState, PaneTarget,
    SplitLocation, SystemToolResolver, TelemetrySnapshot, ToolResolver, Workspace,
    WorkspaceSnapshot, WorkspaceState,
};

use crate::folders::{
    default_seed_roots, derive_workspace_name, discover_folder_suggestions, expand_tilde,
};
use crate::persistence::{WorkspaceConfigStore, default_workspaces_config_path};

/// Configuration for `DaemonEngine` initialization and runtime paths.
#[derive(Debug, Clone)]
pub struct DaemonConfig {
    pub workspaces_config_path: PathBuf,
    pub seed_roots: Vec<PathBuf>,
    pub home_dir: Option<PathBuf>,
    pub default_workspace_dir: Option<PathBuf>,
    pub chrome_window_ids: Vec<u64>,
    pub ui_bin: Option<PathBuf>,
    pub daemon_socket: Option<PathBuf>,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        let home = dirs::home_dir();
        Self {
            workspaces_config_path: default_workspaces_config_path(None),
            seed_roots: default_seed_roots(home.as_deref()),
            home_dir: home,
            default_workspace_dir: None,
            chrome_window_ids: Vec::new(),
            ui_bin: None,
            daemon_socket: None,
        }
    }
}

/// Result of executing one `DaemonCommand` on `DaemonEngine`.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandOutcome {
    pub response: DaemonResponse,
    pub mutated: bool,
}

/// Builds the startup chrome dock requests (`rail`, `topbar`, and `dock`) for `tony-ui`.
#[must_use]
pub fn startup_dock_requests(
    ui_bin: &Path,
    socket_path: &Path,
    rail_width: u16,
) -> Vec<LaunchDockRequest> {
    let ui_bin_str = ui_bin.display().to_string();
    let socket_str = socket_path.display().to_string();
    [
        (DockEdge::Left, DockSize::Cells(rail_width), "rail"),
        (DockEdge::Top, DockSize::Cells(1), "topbar"),
        (DockEdge::Bottom, DockSize::Cells(1), "dock"),
    ]
    .into_iter()
    .map(|(edge, size, role)| LaunchDockRequest {
        edge,
        size,
        skip_focus: false,
        title: Some(role.to_string()),
        cwd: None,
        command: vec![
            ui_bin_str.clone(),
            "--role".into(),
            role.to_string(),
            "--socket".into(),
            socket_str.clone(),
        ],
        env: vec![],
    })
    .collect()
}

/// Single authoritative owner of **Workspace** state, `workspaces.toml`, and `KittyPort`.
#[derive(Debug)]
pub struct DaemonEngine<K: KittyPort> {
    kitty: K,
    store: WorkspaceConfigStore,
    config: DaemonConfig,
    tools: Arc<dyn ToolResolver>,
    workspaces: Vec<Workspace>,
    active_workspace_id: Option<String>,
    folder_suggestions: Vec<FolderSuggestion>,
    chrome_window_ids: HashSet<u64>,
    live_pane_snapshots: HashMap<u64, PaneSnapshot>,
    live_stack_workspaces: HashSet<String>,
    latest_telemetry: Option<TelemetrySnapshot>,
    ui_bin: Option<PathBuf>,
    daemon_socket: Option<PathBuf>,
    revision: u64,
}

impl<K: KittyPort> DaemonEngine<K> {
    /// Loads `workspaces.toml`, restores or adopts Kitty tabs, and syncs live state.
    pub fn bootstrap(kitty: K, config: DaemonConfig) -> anyhow::Result<Self> {
        Self::bootstrap_with_tools(kitty, config, Arc::new(SystemToolResolver::new()))
    }

    /// Loads `workspaces.toml` using an explicit `ToolResolver` (for deterministic tests).
    pub fn bootstrap_with_tools(
        kitty: K,
        config: DaemonConfig,
        tools: Arc<dyn ToolResolver>,
    ) -> anyhow::Result<Self> {
        let store = WorkspaceConfigStore::new(&config.workspaces_config_path);
        let loaded = store.load()?;
        let folder_suggestions = discover_folder_suggestions(&config.seed_roots);
        let chrome_window_ids: HashSet<u64> = config.chrome_window_ids.iter().copied().collect();
        let ui_bin = config.ui_bin.clone();
        let daemon_socket = config.daemon_socket.clone();

        let mut engine = Self {
            kitty,
            store,
            config,
            tools,
            workspaces: loaded.workspaces,
            active_workspace_id: loaded.active_workspace_id,
            folder_suggestions,
            chrome_window_ids,
            live_pane_snapshots: HashMap::new(),
            live_stack_workspaces: HashSet::new(),
            latest_telemetry: None,
            ui_bin,
            daemon_socket,
            revision: 1,
        };

        if engine.workspaces.is_empty() {
            engine.adopt_or_create_initial_workspace()?;
        } else {
            engine.restore_saved_workspaces()?;
        }

        engine.sync_from_kitty()?;
        Ok(engine)
    }

    /// Returns a shared reference to the underlying `KittyPort` (useful in tests and inspection).
    #[must_use]
    pub fn kitty(&self) -> &K {
        &self.kitty
    }

    /// Configures the `tony-ui` binary and daemon socket path used when launching UI panes (such as `Resources`).
    pub fn set_ui_launch(&mut self, ui_bin: Option<PathBuf>, daemon_socket: Option<PathBuf>) {
        self.ui_bin = ui_bin;
        self.daemon_socket = daemon_socket;
    }

    /// Launches a persistent `os-window-dock` chrome **Pane** and tracks its window ID as chrome.
    pub fn launch_dock(&mut self, req: &LaunchDockRequest) -> anyhow::Result<u64> {
        let window_id = self
            .kitty
            .launch_dock(req)
            .context("launching chrome dock")?;
        self.chrome_window_ids.insert(window_id);
        self.revision += 1;
        Ok(window_id)
    }

    /// Launches the startup chrome docks (`rail`, `topbar`, `dock`) and restores focus to the active main content **Pane**.
    pub fn launch_startup_docks(
        &mut self,
        ui_bin: &Path,
        socket_path: &Path,
        rail_width: u16,
    ) -> anyhow::Result<()> {
        for req in startup_dock_requests(ui_bin, socket_path, rail_width) {
            self.launch_dock(&req)?;
        }
        self.focus_active_content_pane()?;
        Ok(())
    }

    /// Focuses the active **Workspace**'s main content **Pane** so initial focus does not remain on a chrome dock.
    pub fn focus_active_content_pane(&mut self) -> anyhow::Result<()> {
        let Ok(ws_idx) = self.active_workspace_index() else {
            return Ok(());
        };
        let target_wid = self.workspaces[ws_idx]
            .panes
            .iter()
            .filter_map(|p| p.kitty_window_id)
            .find(|wid| {
                self.live_pane_snapshots
                    .get(wid)
                    .is_some_and(|s| s.is_active)
            })
            .or_else(|| {
                self.workspaces[ws_idx]
                    .panes
                    .iter()
                    .find_map(|p| p.kitty_window_id)
            });

        if let Some(wid) = target_wid {
            ignore_not_found(self.kitty.focus_pane(wid))?;
            self.sync_from_kitty()?;
            self.revision += 1;
        }
        Ok(())
    }

    /// Stores an externally sampled `TelemetrySnapshot` and advances the snapshot revision.
    pub fn set_telemetry(&mut self, telemetry: TelemetrySnapshot) {
        self.latest_telemetry = Some(telemetry);
        self.revision += 1;
    }

    /// Samples `adapters` once, stores the resulting `TelemetrySnapshot`, and returns it.
    pub fn poll_telemetry(&mut self, adapters: &dyn HostAdapters) -> TelemetrySnapshot {
        let telemetry = adapters.sample_telemetry();
        self.set_telemetry(telemetry.clone());
        telemetry
    }

    /// Builds an immutable `CockpitSnapshot` from current authoritative daemon state.
    #[must_use]
    pub fn snapshot(&self) -> CockpitSnapshot {
        let workspaces = self
            .workspaces
            .iter()
            .map(|ws| {
                let is_active = self.active_workspace_id.as_deref() == Some(ws.id.as_str());
                let panes = ws
                    .panes
                    .iter()
                    .filter(|p| {
                        p.kitty_window_id
                            .is_none_or(|wid| !self.chrome_window_ids.contains(&wid))
                    })
                    .map(|p| {
                        let live = p
                            .kitty_window_id
                            .and_then(|wid| self.live_pane_snapshots.get(&wid));
                        PaneState {
                            id: p.id.clone(),
                            title: p.title.clone(),
                            role: p.role.clone(),
                            kitty_window_id: p.kitty_window_id,
                            cwd: live.and_then(|s| s.cwd.clone()).or_else(|| p.cwd.clone()),
                            is_active: live.is_some_and(|s| s.is_active),
                            is_focused: live.is_some_and(|s| s.is_focused),
                            has_active_child: live.is_some_and(PaneSnapshot::has_active_child_process),
                        }
                    })
                    .collect();

                let effective_layout = if self.live_stack_workspaces.contains(&ws.id) {
                    LayoutPreset::Focus
                } else {
                    ws.layout
                };

                WorkspaceState {
                    id: ws.id.clone(),
                    name: ws.name.clone(),
                    root_dir: ws.root_dir.clone(),
                    kitty_tab_id: ws.kitty_tab_id,
                    layout: effective_layout,
                    is_active,
                    panes,
                }
            })
            .collect();

        CockpitSnapshot {
            revision: self.revision,
            active_workspace_id: self.active_workspace_id.clone(),
            workspaces,
            folder_suggestions: self.folder_suggestions.clone(),
            telemetry: self.latest_telemetry.clone(),
        }
    }

    /// Refreshes live Kitty state and executes a `DaemonCommand`.
    pub fn handle_command(&mut self, cmd: DaemonCommand) -> CommandOutcome {
        match cmd {
            DaemonCommand::GetSnapshot | DaemonCommand::Subscribe => {
                if let Err(err) = self.sync_from_kitty() {
                    return CommandOutcome {
                        response: DaemonResponse::Error {
                            message: err.to_string(),
                        },
                        mutated: false,
                    };
                }
                CommandOutcome {
                    response: DaemonResponse::Snapshot(self.snapshot()),
                    mutated: false,
                }
            }
            DaemonCommand::SwitchWorkspace { workspace_id } => {
                outcome_from_result(self.switch_workspace(&workspace_id))
            }
            DaemonCommand::CreateWorkspace { root_dir, name } => {
                outcome_from_result(self.create_workspace(root_dir, name))
            }
            DaemonCommand::FocusPane { pane_id } => outcome_from_result(self.focus_pane(&pane_id)),
            DaemonCommand::RenameWorkspace { workspace_id, name } => {
                outcome_from_result(self.rename_workspace(&workspace_id, &name))
            }
            DaemonCommand::ChangeWorkspaceFolder {
                workspace_id,
                root_dir,
            } => outcome_from_result(self.change_workspace_folder(&workspace_id, root_dir)),
            DaemonCommand::RemoveWorkspace {
                workspace_id,
                force,
            } => outcome_or_confirm(self.remove_workspace(&workspace_id, force)),
            DaemonCommand::AddPane { workspace_id, role } => {
                outcome_from_result(self.add_pane(&workspace_id, role))
            }
            DaemonCommand::RenamePane { target, title } => {
                outcome_from_result(self.rename_pane(&target, &title))
            }
            DaemonCommand::SwapMainPane { target } => {
                outcome_from_result(self.swap_main_pane(&target))
            }
            DaemonCommand::ToggleMagnifyPane { target } => {
                outcome_from_result(self.toggle_magnify_pane(&target))
            }
            DaemonCommand::ClosePane { target, force } => {
                outcome_or_confirm(self.close_pane(&target, force))
            }
            DaemonCommand::ToggleResourcesPane => outcome_from_result(self.toggle_resources_pane()),
            DaemonCommand::StartContainer { .. } | DaemonCommand::StopContainer { .. } => {
                CommandOutcome {
                    response: DaemonResponse::Error {
                        message: "container actions require daemon host adapters".into(),
                    },
                    mutated: false,
                }
            }
            DaemonCommand::QuickAction { role, force_new } => {
                outcome_from_result(self.quick_action(role, force_new))
            }
            DaemonCommand::SetLayoutPreset {
                workspace_id,
                preset,
            } => outcome_from_result(self.set_layout_preset(&workspace_id, preset)),
        }
    }

    fn adopt_or_create_initial_workspace(&mut self) -> anyhow::Result<()> {
        let os_windows = self.kitty.ls().context("querying initial kitty tabs")?;
        let first_tab = os_windows
            .first()
            .and_then(|osw| osw.workspaces.first())
            .cloned();

        let ws_id = "ws-1".to_string();
        let workspace = if let Some(tab) = first_tab {
            let content_panes: Vec<PaneSnapshot> = tab
                .panes
                .iter()
                .filter(|p| !self.chrome_window_ids.contains(&p.id))
                .cloned()
                .collect();

            let root_dir = self
                .config
                .default_workspace_dir
                .clone()
                .or_else(|| content_panes.first().and_then(|p| p.cwd.clone()))
                .or_else(|| self.config.home_dir.clone())
                .unwrap_or_else(|| PathBuf::from("."));

            let name = derive_workspace_name(&root_dir, None);
            let _ = self.kitty.rename_workspace(tab.id, &name);

            let panes = if content_panes.is_empty() {
                vec![Pane {
                    id: "pane-1".into(),
                    title: "Shell".into(),
                    role: PaneRole::Shell,
                    kitty_window_id: None,
                    cwd: Some(root_dir.clone()),
                }]
            } else {
                content_panes
                    .into_iter()
                    .enumerate()
                    .map(|(idx, p)| Pane {
                        id: format!("pane-{}", idx + 1),
                        title: p.title,
                        role: PaneRole::Shell,
                        kitty_window_id: Some(p.id),
                        cwd: p.cwd.or_else(|| Some(root_dir.clone())),
                    })
                    .collect()
            };

            Workspace {
                id: ws_id.clone(),
                name,
                root_dir,
                kitty_tab_id: Some(tab.id),
                layout: LayoutPreset::Split70_30,
                layout_tree: None,
                panes,
            }
        } else {
            let root_dir = self
                .config
                .default_workspace_dir
                .clone()
                .or_else(|| self.config.home_dir.clone())
                .unwrap_or_else(|| PathBuf::from("."));
            let name = derive_workspace_name(&root_dir, None);
            let win_id = self.kitty.launch_workspace(&LaunchWorkspaceRequest {
                title: name.clone(),
                cwd: Some(root_dir.clone()),
                pane_title: Some("Shell".into()),
                command: vec![],
                env: vec![],
                keep_focus: false,
            })?;
            let tab_id = self.find_tab_id_for_window(win_id)?;
            Workspace {
                id: ws_id.clone(),
                name,
                root_dir: root_dir.clone(),
                kitty_tab_id: tab_id,
                layout: LayoutPreset::Split70_30,
                layout_tree: None,
                panes: vec![Pane {
                    id: "pane-1".into(),
                    title: "Shell".into(),
                    role: PaneRole::Shell,
                    kitty_window_id: Some(win_id),
                    cwd: Some(root_dir),
                }],
            }
        };

        self.workspaces.push(workspace);
        self.active_workspace_id = Some(ws_id);
        self.persist()?;
        Ok(())
    }

    fn restore_saved_workspaces(&mut self) -> anyhow::Result<()> {
        let initial_tab_ids: Vec<u64> = self
            .kitty
            .ls()
            .context("listing initial kitty tabs before restore")?
            .into_iter()
            .flat_map(|osw| osw.workspaces.into_iter().map(|t| t.id))
            .collect();

        let mut restored_any = false;
        let mut workspace_list = std::mem::take(&mut self.workspaces);

        for ws in &mut workspace_list {
            let (tab_id, _) = self.launch_workspace_in_kitty(ws)?;
            ws.kitty_tab_id = Some(tab_id);
            restored_any = true;
        }

        self.workspaces = workspace_list;

        if restored_any {
            for old_tab_id in initial_tab_ids {
                if !self
                    .workspaces
                    .iter()
                    .any(|ws| ws.kitty_tab_id == Some(old_tab_id))
                {
                    let _ = self.kitty.close_workspace(old_tab_id);
                }
            }
        }

        let target_active_id = self
            .active_workspace_id
            .clone()
            .filter(|id| self.workspaces.iter().any(|ws| &ws.id == id))
            .or_else(|| self.workspaces.first().map(|ws| ws.id.clone()));

        if let Some(active_id) = target_active_id {
            if let Some(tab_id) = self
                .workspaces
                .iter()
                .find(|ws| ws.id == active_id)
                .and_then(|ws| ws.kitty_tab_id)
            {
                self.kitty.focus_workspace(tab_id)?;
            }
            self.active_workspace_id = Some(active_id);
        }

        self.persist()?;
        Ok(())
    }

    fn launch_workspace_in_kitty(&mut self, ws: &mut Workspace) -> anyhow::Result<(u64, u64)> {
        if ws.panes.is_empty() {
            ws.panes.push(Pane {
                id: self.next_pane_id_with_existing(&[]),
                title: "Shell".into(),
                role: PaneRole::Shell,
                kitty_window_id: None,
                cwd: Some(ws.root_dir.clone()),
            });
        }

        let first_cmd = self.resolve_role(&ws.panes[0].role).1;
        let first_pane = &mut ws.panes[0];
        let first_window_id = self.kitty.launch_workspace(&LaunchWorkspaceRequest {
            title: ws.name.clone(),
            cwd: first_pane
                .cwd
                .clone()
                .or_else(|| Some(ws.root_dir.clone())),
            pane_title: Some(first_pane.title.clone()),
            command: first_cmd,
            env: vec![],
            keep_focus: false,
        })?;
        first_pane.kitty_window_id = Some(first_window_id);

        let tab_id = self
            .find_tab_id_for_window(first_window_id)?
            .context("newly launched workspace tab missing from kitty ls")?;

        let companion_bias = ws.layout.companion_bias_percent();
        let companion_cmds: Vec<Vec<String>> = ws
            .panes
            .iter()
            .skip(1)
            .map(|pane| self.resolve_role(&pane.role).1)
            .collect();
        for (pane, command) in ws.panes.iter_mut().skip(1).zip(companion_cmds) {
            let win_id = self.kitty.launch_pane(&LaunchPaneRequest {
                tab_id,
                title: Some(pane.title.clone()),
                cwd: pane.cwd.clone().or_else(|| Some(ws.root_dir.clone())),
                location: SplitLocation::VSplit,
                bias_percent: companion_bias,
                command,
                env: vec![],
                keep_focus: false,
            })?;
            pane.kitty_window_id = Some(win_id);
        }

        if ws.panes.len() > 1 || ws.layout == LayoutPreset::Focus {
            self.kitty
                .set_layout_preset(tab_id, first_window_id, ws.layout)?;
        }

        Ok((tab_id, first_window_id))
    }

    fn switch_workspace(&mut self, workspace_id: &str) -> anyhow::Result<()> {
        let Some(ws_idx) = self.workspaces.iter().position(|ws| ws.id == workspace_id) else {
            anyhow::bail!("workspace '{workspace_id}' not found");
        };

        let tab_id = self.workspaces[ws_idx].kitty_tab_id;
        let focused = match tab_id {
            Some(id) => match self.kitty.focus_workspace(id) {
                Ok(()) => Ok(()),
                Err(KittyError::NotFound { .. }) => Err(()),
                Err(other) => return Err(other.into()),
            },
            None => Err(()),
        };

        if focused.is_err() {
            let mut ws_clone = self.workspaces[ws_idx].clone();
            let (new_tab_id, _) = self.launch_workspace_in_kitty(&mut ws_clone)?;
            ws_clone.kitty_tab_id = Some(new_tab_id);
            self.workspaces[ws_idx] = ws_clone;
            self.kitty.focus_workspace(new_tab_id)?;
        }

        self.active_workspace_id = Some(workspace_id.to_string());
        self.persist()?;
        self.sync_from_kitty()?;
        self.revision += 1;
        Ok(())
    }

    fn create_workspace(&mut self, root_dir: PathBuf, name: Option<String>) -> anyhow::Result<()> {
        let raw_trimmed = root_dir.to_string_lossy().trim().to_string();
        if raw_trimmed.is_empty() {
            anyhow::bail!("workspace folder path cannot be empty");
        }
        let expanded = expand_tilde(&PathBuf::from(raw_trimmed), self.config.home_dir.as_deref());
        let workspace_name = derive_workspace_name(&expanded, name.as_deref());

        let ws_id = self.next_workspace_id();
        let pane_id = self.next_pane_id();

        let mut ws = Workspace {
            id: ws_id.clone(),
            name: workspace_name,
            root_dir: expanded.clone(),
            kitty_tab_id: None,
            layout: LayoutPreset::Split70_30,
            layout_tree: None,
            panes: vec![Pane {
                id: pane_id,
                title: "Shell".into(),
                role: PaneRole::Shell,
                kitty_window_id: None,
                cwd: Some(expanded),
            }],
        };

        let (tab_id, _) = self.launch_workspace_in_kitty(&mut ws)?;
        ws.kitty_tab_id = Some(tab_id);

        self.workspaces.push(ws);
        self.active_workspace_id = Some(ws_id);
        self.persist()?;
        self.sync_from_kitty()?;
        self.revision += 1;
        Ok(())
    }

    fn focus_pane(&mut self, pane_id: &str) -> anyhow::Result<()> {
        let (ws_idx, pane_idx) = self.find_pane_indices(None, pane_id)?;
        let ws_id = self.workspaces[ws_idx].id.clone();

        if let Some(wid) = self.workspaces[ws_idx].panes[pane_idx].kitty_window_id {
            match self.kitty.focus_pane(wid) {
                Ok(()) => {}
                Err(KittyError::NotFound { .. }) => {
                    self.switch_workspace(&ws_id)?;
                    return Ok(());
                }
                Err(err) => return Err(err.into()),
            }
        } else {
            self.switch_workspace(&ws_id)?;
            return Ok(());
        }

        self.active_workspace_id = Some(ws_id);
        self.persist()?;
        self.sync_from_kitty()?;
        self.revision += 1;
        Ok(())
    }

    fn rename_workspace(&mut self, workspace_id: &str, name: &str) -> anyhow::Result<()> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            anyhow::bail!("workspace name cannot be empty");
        }
        let ws_idx = self.find_workspace_index(workspace_id)?;
        if let Some(tab_id) = self.workspaces[ws_idx].kitty_tab_id {
            ignore_not_found(self.kitty.rename_workspace(tab_id, trimmed))?;
        }
        self.workspaces[ws_idx].name = trimmed.to_string();
        self.persist()?;
        self.sync_from_kitty()?;
        self.revision += 1;
        Ok(())
    }

    fn change_workspace_folder(
        &mut self,
        workspace_id: &str,
        root_dir: PathBuf,
    ) -> anyhow::Result<()> {
        let raw_trimmed = root_dir.to_string_lossy().trim().to_string();
        if raw_trimmed.is_empty() {
            anyhow::bail!("workspace folder path cannot be empty");
        }
        let expanded = expand_tilde(&PathBuf::from(raw_trimmed), self.config.home_dir.as_deref());
        let ws_idx = self.find_workspace_index(workspace_id)?;
        self.workspaces[ws_idx].root_dir = expanded;
        self.persist()?;
        self.sync_from_kitty()?;
        self.revision += 1;
        Ok(())
    }

    fn add_pane(&mut self, workspace_id: &str, role: PaneRole) -> anyhow::Result<()> {
        let ws_idx = self.find_workspace_index(workspace_id)?;
        let (title, command) = self.resolve_role(&role);
        let bias = self.workspaces[ws_idx].layout.companion_bias_percent();
        self.launch_pane_in_workspace(ws_idx, title, role, SplitLocation::VSplit, bias, command)
    }

    fn toggle_resources_pane(&mut self) -> anyhow::Result<()> {
        self.sync_from_kitty()?;
        let ws_idx = self.active_workspace_index()?;
        let ws_id = self.workspaces[ws_idx].id.clone();

        if let Some(existing) = self.workspaces[ws_idx]
            .panes
            .iter()
            .find(|p| p.role == PaneRole::Resources)
            .cloned()
        {
            if let Some(wid) = existing.kitty_window_id {
                let is_focused = self
                    .live_pane_snapshots
                    .get(&wid)
                    .is_some_and(|s| s.is_focused);
                if is_focused {
                    let target = PaneTarget::new(&ws_id, &existing.id);
                    let _ = self.close_pane(&target, true)?;
                    return Ok(());
                }
                return self.focus_pane(&existing.id);
            }
            self.workspaces[ws_idx]
                .panes
                .retain(|p| p.id != existing.id);
        }

        let command = self.resources_command();
        self.launch_pane_in_workspace(
            ws_idx,
            "Resources".into(),
            PaneRole::Resources,
            SplitLocation::HSplit,
            Some(35),
            command,
        )
    }

    fn resources_command(&self) -> Vec<String> {
        let ui_bin = self
            .ui_bin
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "tony-ui".to_string());
        let mut cmd = vec![ui_bin, "--role".into(), "resources".into()];
        if let Some(sock) = &self.daemon_socket {
            cmd.push("--socket".into());
            cmd.push(sock.display().to_string());
        }
        cmd
    }

    fn active_workspace_index(&self) -> anyhow::Result<usize> {
        if let Some(active_id) = &self.active_workspace_id
            && let Some(idx) = self.workspaces.iter().position(|ws| &ws.id == active_id)
        {
            return Ok(idx);
        }
        if self.workspaces.is_empty() {
            anyhow::bail!("no active workspace available");
        }
        Ok(0)
    }

    fn launch_pane_in_workspace(
        &mut self,
        ws_idx: usize,
        title: String,
        role: PaneRole,
        location: SplitLocation,
        bias_percent: Option<u8>,
        command: Vec<String>,
    ) -> anyhow::Result<()> {
        let workspace_id = self.workspaces[ws_idx].id.clone();
        let cwd = self.workspaces[ws_idx].root_dir.clone();
        let new_pane_id = self.next_pane_id();

        let launched_wid = match self.workspaces[ws_idx].kitty_tab_id {
            Some(tab_id) => {
                match self.kitty.launch_pane(&LaunchPaneRequest {
                    tab_id,
                    title: Some(title.clone()),
                    cwd: Some(cwd.clone()),
                    location,
                    bias_percent,
                    command: command.clone(),
                    env: vec![],
                    keep_focus: false,
                }) {
                    Ok(wid) => Some(wid),
                    Err(KittyError::NotFound { .. }) => None,
                    Err(err) => return Err(err.into()),
                }
            }
            None => None,
        };

        let wid = match launched_wid {
            Some(wid) => wid,
            None => {
                let ws_name = self.workspaces[ws_idx].name.clone();
                let wid = self.kitty.launch_workspace(&LaunchWorkspaceRequest {
                    title: ws_name,
                    cwd: Some(cwd.clone()),
                    pane_title: Some(title.clone()),
                    command,
                    env: vec![],
                    keep_focus: false,
                })?;
                let tab_id = self.find_tab_id_for_window(wid)?;
                self.workspaces[ws_idx].kitty_tab_id = tab_id;
                wid
            }
        };

        self.workspaces[ws_idx].panes.push(Pane {
            id: new_pane_id,
            title,
            role,
            kitty_window_id: Some(wid),
            cwd: Some(cwd),
        });
        self.active_workspace_id = Some(workspace_id);
        self.persist()?;
        self.sync_from_kitty()?;
        self.revision += 1;
        Ok(())
    }

    fn rename_pane(&mut self, target: &PaneTarget, title: &str) -> anyhow::Result<()> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            anyhow::bail!("pane title cannot be empty");
        }
        let (ws_idx, pane_idx) =
            self.find_pane_indices(Some(&target.workspace_id), &target.pane_id)?;
        if let Some(wid) = self.workspaces[ws_idx].panes[pane_idx].kitty_window_id {
            ignore_not_found(self.kitty.rename_pane(wid, trimmed))?;
        }
        self.workspaces[ws_idx].panes[pane_idx].title = trimmed.to_string();
        self.persist()?;
        self.sync_from_kitty()?;
        self.revision += 1;
        Ok(())
    }

    fn swap_main_pane(&mut self, target: &PaneTarget) -> anyhow::Result<()> {
        let (ws_idx, pane_idx) =
            self.find_pane_indices(Some(&target.workspace_id), &target.pane_id)?;
        let wid = self.workspaces[ws_idx].panes[pane_idx]
            .kitty_window_id
            .context("pane has no live kitty window")?;
        self.kitty.swap_main(wid)?;

        let pane = self.workspaces[ws_idx].panes.remove(pane_idx);
        self.workspaces[ws_idx].panes.insert(0, pane);
        self.active_workspace_id = Some(target.workspace_id.clone());
        self.persist()?;
        self.sync_from_kitty()?;
        self.revision += 1;
        Ok(())
    }

    fn toggle_magnify_pane(&mut self, target: &PaneTarget) -> anyhow::Result<()> {
        let (ws_idx, pane_idx) =
            self.find_pane_indices(Some(&target.workspace_id), &target.pane_id)?;
        let wid = self.workspaces[ws_idx].panes[pane_idx]
            .kitty_window_id
            .context("pane has no live kitty window")?;
        if !self.live_stack_workspaces.contains(&target.workspace_id) {
            self.kitty.focus_pane(wid)?;
        }
        self.kitty.toggle_stack(wid)?;
        self.active_workspace_id = Some(target.workspace_id.clone());
        self.sync_from_kitty()?;
        self.revision += 1;
        Ok(())
    }

    fn remove_workspace(&mut self, workspace_id: &str, force: bool) -> anyhow::Result<CommandOutcome> {
        if !force {
            self.sync_from_kitty()?;
            let ws_idx = self.find_workspace_index(workspace_id)?;
            let has_active_child = self.workspaces[ws_idx].panes.iter().any(|p| {
                p.kitty_window_id.is_some_and(|wid| {
                    self.live_pane_snapshots
                        .get(&wid)
                        .is_some_and(PaneSnapshot::has_active_child_process)
                })
            });
            if has_active_child {
                return Ok(CommandOutcome {
                    response: DaemonResponse::ConfirmRequired {
                        target: ConfirmTarget::Workspace {
                            workspace_id: workspace_id.to_string(),
                        },
                        reason: format!(
                            "Workspace '{}' has active running processes",
                            self.workspaces[ws_idx].name
                        ),
                    },
                    mutated: false,
                });
            }
        }

        let ws_idx = self.find_workspace_index(workspace_id)?;
        let removed = self.workspaces.remove(ws_idx);
        self.live_stack_workspaces.remove(workspace_id);
        if let Some(tab_id) = removed.kitty_tab_id {
            ignore_not_found(self.kitty.close_workspace(tab_id))?;
        }

        if self.active_workspace_id.as_deref() == Some(workspace_id) {
            let next_ws = self
                .workspaces
                .get(ws_idx)
                .or_else(|| self.workspaces.last())
                .cloned();
            self.active_workspace_id = next_ws.as_ref().map(|w| w.id.clone());
            if let Some(next) = next_ws
                && let Some(next_tab) = next.kitty_tab_id
            {
                let _ = self.kitty.focus_workspace(next_tab);
            }
        }

        self.persist()?;
        let _ = self.sync_from_kitty();
        self.revision += 1;
        Ok(CommandOutcome {
            response: DaemonResponse::Ok,
            mutated: true,
        })
    }

    fn close_pane(&mut self, target: &PaneTarget, force: bool) -> anyhow::Result<CommandOutcome> {
        if !force {
            self.sync_from_kitty()?;
            let (ws_idx, pane_idx) =
                self.find_pane_indices(Some(&target.workspace_id), &target.pane_id)?;
            let pane = &self.workspaces[ws_idx].panes[pane_idx];
            let has_active_child = pane.kitty_window_id.is_some_and(|wid| {
                self.live_pane_snapshots
                    .get(&wid)
                    .is_some_and(PaneSnapshot::has_active_child_process)
            });
            if has_active_child {
                return Ok(CommandOutcome {
                    response: DaemonResponse::ConfirmRequired {
                        target: ConfirmTarget::Pane {
                            workspace_id: target.workspace_id.clone(),
                            pane_id: target.pane_id.clone(),
                        },
                        reason: format!("Pane '{}' has an active running process", pane.title),
                    },
                    mutated: false,
                });
            }
        }

        let (ws_idx, pane_idx) =
            self.find_pane_indices(Some(&target.workspace_id), &target.pane_id)?;
        let removed = self.workspaces[ws_idx].panes.remove(pane_idx);
        if let Some(wid) = removed.kitty_window_id {
            ignore_not_found(self.kitty.close_pane(wid))?;
        }
        if self.workspaces[ws_idx].panes.is_empty() {
            self.workspaces[ws_idx].kitty_tab_id = None;
            self.live_stack_workspaces.remove(&target.workspace_id);
        }

        self.persist()?;
        let _ = self.sync_from_kitty();
        self.revision += 1;
        Ok(CommandOutcome {
            response: DaemonResponse::Ok,
            mutated: true,
        })
    }

    fn quick_action(&mut self, role: PaneRole, force_new: bool) -> anyhow::Result<()> {
        self.sync_from_kitty()?;
        let active_ws_id = self
            .active_workspace_id
            .clone()
            .context("no active workspace")?;

        if !force_new && matches!(role, PaneRole::Claude | PaneRole::Gemini | PaneRole::Codex) {
            let ws_idx = self.find_workspace_index(&active_ws_id)?;
            if let Some(existing_pane_id) = self.workspaces[ws_idx]
                .panes
                .iter()
                .find(|p| p.role == role)
                .map(|p| p.id.clone())
            {
                return self.focus_pane(&existing_pane_id);
            }
        }

        self.add_pane(&active_ws_id, role)
    }

    fn set_layout_preset(&mut self, workspace_id: &str, preset: LayoutPreset) -> anyhow::Result<()> {
        self.sync_from_kitty()?;
        let ws_idx = self.find_workspace_index(workspace_id)?;
        let tab_id = self.workspaces[ws_idx]
            .kitty_tab_id
            .context("workspace has no live kitty tab")?;
        let main_window_id = self.workspaces[ws_idx]
            .panes
            .iter()
            .find_map(|p| p.kitty_window_id)
            .context("workspace has no live kitty pane")?;

        self.kitty
            .set_layout_preset(tab_id, main_window_id, preset)?;
        self.workspaces[ws_idx].layout = preset;
        self.persist()?;
        self.sync_from_kitty()?;
        self.revision += 1;
        Ok(())
    }

    fn find_workspace_index(&self, workspace_id: &str) -> anyhow::Result<usize> {
        self.workspaces
            .iter()
            .position(|ws| ws.id == workspace_id)
            .with_context(|| format!("workspace '{workspace_id}' not found"))
    }

    fn find_pane_indices(
        &self,
        workspace_id: Option<&str>,
        pane_id: &str,
    ) -> anyhow::Result<(usize, usize)> {
        if let Some(ws_id) = workspace_id {
            let ws_idx = self.find_workspace_index(ws_id)?;
            let pane_idx = self.workspaces[ws_idx]
                .panes
                .iter()
                .position(|p| p.id == pane_id)
                .with_context(|| format!("pane '{pane_id}' not found in workspace '{ws_id}'"))?;
            return Ok((ws_idx, pane_idx));
        }

        self.workspaces
            .iter()
            .enumerate()
            .find_map(|(wi, ws)| {
                ws.panes
                    .iter()
                    .position(|p| p.id == pane_id)
                    .map(|pi| (wi, pi))
            })
            .with_context(|| format!("pane '{pane_id}' not found"))
    }

    fn sync_from_kitty(&mut self) -> anyhow::Result<()> {
        let os_windows = self.kitty.ls().context("querying kitty ls")?;
        let tabs_by_id: HashMap<u64, WorkspaceSnapshot> = os_windows
            .into_iter()
            .flat_map(|osw| osw.workspaces)
            .map(|tab| (tab.id, tab))
            .collect();

        self.live_pane_snapshots.clear();
        self.live_stack_workspaces.clear();
        let mut active_tab_workspace_id: Option<String> = None;
        let mut used_pane_ids: HashSet<String> = self
            .workspaces
            .iter()
            .flat_map(|ws| ws.panes.iter().map(|p| p.id.clone()))
            .collect();

        for ws in &mut self.workspaces {
            let Some(tab_id) = ws.kitty_tab_id else {
                continue;
            };
            let Some(tab) = tabs_by_id.get(&tab_id) else {
                continue;
            };

            if tab.is_active {
                active_tab_workspace_id = Some(ws.id.clone());
            }
            if tab.layout == "stack" {
                self.live_stack_workspaces.insert(ws.id.clone());
            }

            let content_panes: Vec<&PaneSnapshot> = tab
                .panes
                .iter()
                .filter(|p| !self.chrome_window_ids.contains(&p.id))
                .collect();

            for snap in &content_panes {
                self.live_pane_snapshots.insert(snap.id, (*snap).clone());
            }

            let mut existing_by_wid: HashMap<u64, Pane> = ws
                .panes
                .drain(..)
                .filter_map(|p| p.kitty_window_id.map(|wid| (wid, p)))
                .collect();

            let mut synced_panes = Vec::with_capacity(content_panes.len());
            for snap in content_panes {
                if let Some(mut existing) = existing_by_wid.remove(&snap.id) {
                    if (snap.title_overridden && !snap.title.trim().is_empty())
                        || existing.title.trim().is_empty()
                    {
                        existing.title = snap.title.clone();
                    }
                    if snap.cwd.is_some() {
                        existing.cwd = snap.cwd.clone();
                    }
                    synced_panes.push(existing);
                } else {
                    let next_id = next_pane_id_from_used(&used_pane_ids);
                    used_pane_ids.insert(next_id.clone());
                    synced_panes.push(Pane {
                        id: next_id,
                        title: if snap.title.trim().is_empty() {
                            "Shell".into()
                        } else {
                            snap.title.clone()
                        },
                        role: PaneRole::Shell,
                        kitty_window_id: Some(snap.id),
                        cwd: snap.cwd.clone(),
                    });
                }
            }
            ws.panes = synced_panes;
        }

        if let Some(id) = active_tab_workspace_id {
            self.active_workspace_id = Some(id);
        }

        Ok(())
    }

    fn find_tab_id_for_window(&self, window_id: u64) -> anyhow::Result<Option<u64>> {
        let os_windows = self.kitty.ls().context("locating launched workspace tab")?;
        Ok(os_windows
            .into_iter()
            .flat_map(|osw| osw.workspaces.into_iter())
            .find(|tab| tab.panes.iter().any(|p| p.id == window_id))
            .map(|tab| tab.id))
    }

    fn persist(&self) -> anyhow::Result<()> {
        self.store
            .save(&self.workspaces, self.active_workspace_id.as_deref())
    }

    fn next_workspace_id(&self) -> String {
        let used: HashSet<&str> = self.workspaces.iter().map(|ws| ws.id.as_str()).collect();
        let mut idx = 1usize;
        loop {
            let candidate = format!("ws-{idx}");
            if !used.contains(candidate.as_str()) {
                return candidate;
            }
            idx += 1;
        }
    }

    fn next_pane_id(&self) -> String {
        next_pane_id_from_workspaces(&self.workspaces, &[])
    }

    fn next_pane_id_with_existing(&self, extra_panes: &[Pane]) -> String {
        next_pane_id_from_workspaces(&self.workspaces, extra_panes)
    }

    fn resolve_role(&self, role: &PaneRole) -> (String, Vec<String>) {
        match role {
            PaneRole::Shell => ("Shell".into(), Vec::new()),
            PaneRole::Claude => ("Claude".into(), self.resolve_binary_or_fallback(&["claude"])),
            PaneRole::Gemini => ("Gemini".into(), self.resolve_binary_or_fallback(&["gemini"])),
            PaneRole::Codex => ("Codex".into(), self.resolve_binary_or_fallback(&["codex"])),
            PaneRole::Browser => (
                "Browser".into(),
                self.resolve_env_or_fallback("BROWSER", &["kb"]),
            ),
            PaneRole::Editor => (
                "Editor".into(),
                self.resolve_env_or_fallback("EDITOR", &["micro", "hx", "nvim", "vim", "nano"]),
            ),
            PaneRole::Resources => ("Resources".into(), self.resources_command()),
            PaneRole::Chrome => ("Chrome".into(), Vec::new()),
            PaneRole::Custom(name) => (name.clone(), Vec::new()),
        }
    }

    fn resolve_binary_or_fallback(&self, candidates: &[&str]) -> Vec<String> {
        if let Some(path) = self.tools.resolve_binary(candidates) {
            vec![path.display().to_string()]
        } else {
            candidates
                .first()
                .map(|c| vec![(*c).to_string()])
                .unwrap_or_default()
        }
    }

    fn resolve_env_or_fallback(&self, env_var: &str, candidates: &[&str]) -> Vec<String> {
        self.tools
            .resolve_env_command(env_var, candidates)
            .unwrap_or_else(|| self.resolve_binary_or_fallback(candidates))
    }
}

fn outcome_from_result(result: anyhow::Result<()>) -> CommandOutcome {
    outcome_or_confirm(result.map(|()| CommandOutcome {
        response: DaemonResponse::Ok,
        mutated: true,
    }))
}

fn outcome_or_confirm(result: anyhow::Result<CommandOutcome>) -> CommandOutcome {
    match result {
        Ok(outcome) => outcome,
        Err(err) => CommandOutcome {
            response: DaemonResponse::Error {
                message: err.to_string(),
            },
            mutated: false,
        },
    }
}

fn ignore_not_found(res: Result<(), KittyError>) -> Result<(), KittyError> {
    match res {
        Ok(()) | Err(KittyError::NotFound { .. }) => Ok(()),
        Err(err) => Err(err),
    }
}

fn next_pane_id_from_used(used: &HashSet<String>) -> String {
    let mut idx = 1usize;
    loop {
        let candidate = format!("pane-{idx}");
        if !used.contains(&candidate) {
            return candidate;
        }
        idx += 1;
    }
}

fn next_pane_id_from_workspaces(workspaces: &[Workspace], extra_panes: &[Pane]) -> String {
    let used: HashSet<String> = workspaces
        .iter()
        .flat_map(|ws| ws.panes.iter().map(|p| p.id.clone()))
        .chain(extra_panes.iter().map(|p| p.id.clone()))
        .collect();
    next_pane_id_from_used(&used)
}
