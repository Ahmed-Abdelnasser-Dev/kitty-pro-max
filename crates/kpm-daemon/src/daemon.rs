use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use anyhow::Context;
use kpm_core::{
    CockpitOsWindow, CockpitSnapshot, DaemonCommand, DaemonResponse, FolderSuggestion,
    HostAdapters, KittyError, KittyPort, LaunchDockRequest, LaunchPaneRequest,
    LaunchWorkspaceRequest, LayoutPreset, Pane, PaneRole, PaneSnapshot, PaneState, SplitLocation,
    TelemetrySnapshot, Workspace, WorkspaceSnapshot, WorkspaceState,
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
        }
    }
}

/// Result of executing one `DaemonCommand` on `DaemonEngine`.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandOutcome {
    pub response: DaemonResponse,
    pub mutated: bool,
}

/// Single authoritative owner of **Workspace** state, `workspaces.toml`, and `KittyPort`.
#[derive(Debug)]
pub struct DaemonEngine<K: KittyPort> {
    kitty: K,
    store: WorkspaceConfigStore,
    config: DaemonConfig,
    workspaces: Vec<Workspace>,
    active_workspace_id: Option<String>,
    folder_suggestions: Vec<FolderSuggestion>,
    chrome_window_ids: HashSet<u64>,
    live_pane_snapshots: HashMap<u64, PaneSnapshot>,
    latest_telemetry: Option<TelemetrySnapshot>,
    revision: u64,
}

impl<K: KittyPort> DaemonEngine<K> {
    /// Loads `workspaces.toml`, restores or adopts Kitty tabs, and syncs live state.
    pub fn bootstrap(kitty: K, config: DaemonConfig) -> anyhow::Result<Self> {
        let store = WorkspaceConfigStore::new(&config.workspaces_config_path);
        let loaded = store.load()?;
        let folder_suggestions = discover_folder_suggestions(&config.seed_roots);
        let chrome_window_ids: HashSet<u64> = config.chrome_window_ids.iter().copied().collect();

        let mut engine = Self {
            kitty,
            store,
            config,
            workspaces: loaded.workspaces,
            active_workspace_id: loaded.active_workspace_id,
            folder_suggestions,
            chrome_window_ids,
            live_pane_snapshots: HashMap::new(),
            latest_telemetry: None,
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

    /// Registers an existing Kitty chrome dock window ID so it is filtered from **Workspace** **Panes**.
    pub fn register_chrome_window(&mut self, window_id: u64) {
        self.chrome_window_ids.insert(window_id);
        for ws in &mut self.workspaces {
            ws.panes
                .retain(|p| p.kitty_window_id != Some(window_id));
        }
        self.revision += 1;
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
                            title: live
                                .map(|s| s.title.clone())
                                .unwrap_or_else(|| p.title.clone()),
                            role: p.role.clone(),
                            kitty_window_id: p.kitty_window_id,
                            cwd: live.and_then(|s| s.cwd.clone()).or_else(|| p.cwd.clone()),
                            is_active: live.is_some_and(|s| s.is_active),
                            is_focused: live.is_some_and(|s| s.is_focused),
                            has_active_child: live.is_some_and(PaneSnapshot::has_active_child_process),
                        }
                    })
                    .collect();

                WorkspaceState {
                    id: ws.id.clone(),
                    name: ws.name.clone(),
                    root_dir: ws.root_dir.clone(),
                    kitty_tab_id: ws.kitty_tab_id,
                    layout: ws.layout,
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
                match self.switch_workspace(&workspace_id) {
                    Ok(()) => CommandOutcome {
                        response: DaemonResponse::Ok,
                        mutated: true,
                    },
                    Err(err) => CommandOutcome {
                        response: DaemonResponse::Error {
                            message: err.to_string(),
                        },
                        mutated: false,
                    },
                }
            }
            DaemonCommand::CreateWorkspace { root_dir, name } => {
                match self.create_workspace(root_dir, name) {
                    Ok(()) => CommandOutcome {
                        response: DaemonResponse::Ok,
                        mutated: true,
                    },
                    Err(err) => CommandOutcome {
                        response: DaemonResponse::Error {
                            message: err.to_string(),
                        },
                        mutated: false,
                    },
                }
            }
            DaemonCommand::RefreshFolderSuggestions => {
                self.folder_suggestions = discover_folder_suggestions(&self.config.seed_roots);
                self.revision += 1;
                CommandOutcome {
                    response: DaemonResponse::Ok,
                    mutated: true,
                }
            }
            DaemonCommand::RegisterChromeWindow { window_id } => {
                self.register_chrome_window(window_id);
                let _ = self.sync_from_kitty();
                CommandOutcome {
                    response: DaemonResponse::Ok,
                    mutated: true,
                }
            }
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

        let first_pane = &mut ws.panes[0];
        let first_window_id = self.kitty.launch_workspace(&LaunchWorkspaceRequest {
            title: ws.name.clone(),
            cwd: first_pane
                .cwd
                .clone()
                .or_else(|| Some(ws.root_dir.clone())),
            pane_title: Some(first_pane.title.clone()),
            command: vec![],
            env: vec![],
            keep_focus: false,
        })?;
        first_pane.kitty_window_id = Some(first_window_id);

        let tab_id = self
            .find_tab_id_for_window(first_window_id)?
            .context("newly launched workspace tab missing from kitty ls")?;

        for pane in ws.panes.iter_mut().skip(1) {
            let win_id = self.kitty.launch_pane(&LaunchPaneRequest {
                tab_id,
                title: Some(pane.title.clone()),
                cwd: pane.cwd.clone().or_else(|| Some(ws.root_dir.clone())),
                location: SplitLocation::VSplit,
                bias_percent: ws.layout.primary_bias_percent(),
                command: vec![],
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

    fn sync_from_kitty(&mut self) -> anyhow::Result<()> {
        let os_windows = self.kitty.ls().context("querying kitty ls")?;
        let tabs_by_id: HashMap<u64, WorkspaceSnapshot> = os_windows
            .into_iter()
            .flat_map(CockpitOsWindow::into_tabs)
            .map(|tab| (tab.id, tab))
            .collect();

        self.live_pane_snapshots.clear();
        let mut active_tab_workspace_id: Option<String> = None;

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

            let content_panes: Vec<&PaneSnapshot> = tab
                .panes
                .iter()
                .filter(|p| !self.chrome_window_ids.contains(&p.id))
                .collect();

            for snap in &content_panes {
                self.live_pane_snapshots.insert(snap.id, (*snap).clone());
            }

            let live_ids: HashSet<u64> = content_panes.iter().map(|p| p.id).collect();
            ws.panes
                .retain(|p| p.kitty_window_id.is_some_and(|wid| live_ids.contains(&wid)));

            for snap in content_panes {
                if let Some(existing) = ws
                    .panes
                    .iter_mut()
                    .find(|p| p.kitty_window_id == Some(snap.id))
                {
                    existing.title = snap.title.clone();
                    if snap.cwd.is_some() {
                        existing.cwd = snap.cwd.clone();
                    }
                } else {
                    let next_id = next_pane_id_from_workspaces(&[], &ws.panes);
                    ws.panes.push(Pane {
                        id: next_id,
                        title: snap.title.clone(),
                        role: PaneRole::Shell,
                        kitty_window_id: Some(snap.id),
                        cwd: snap.cwd.clone(),
                    });
                }
            }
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
}

trait IntoTabsExt {
    fn into_tabs(self) -> Vec<WorkspaceSnapshot>;
}

impl IntoTabsExt for CockpitOsWindow {
    fn into_tabs(self) -> Vec<WorkspaceSnapshot> {
        self.workspaces
    }
}

fn next_pane_id_from_workspaces(workspaces: &[Workspace], extra_panes: &[Pane]) -> String {
    let used: HashSet<&str> = workspaces
        .iter()
        .flat_map(|ws| ws.panes.iter().map(|p| p.id.as_str()))
        .chain(extra_panes.iter().map(|p| p.id.as_str()))
        .collect();
    let mut idx = 1usize;
    loop {
        let candidate = format!("pane-{idx}");
        if !used.contains(candidate.as_str()) {
            return candidate;
        }
        idx += 1;
    }
}
