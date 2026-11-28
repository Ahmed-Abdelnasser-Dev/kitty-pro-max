use std::path::PathBuf;
use std::sync::Mutex;

use crate::domain::{
    CockpitOsWindow, ForegroundProcess, KittyError, LaunchDockRequest, LaunchPaneRequest,
    LaunchWorkspaceRequest, LayoutPreset, PaneSnapshot, WorkspaceSnapshot,
};
use crate::kitty_port::KittyPort;

#[derive(Debug)]
struct FakeState {
    next_id: u64,
    os_window_id: u64,
    workspaces: Vec<WorkspaceSnapshot>,
    docks: Vec<PaneSnapshot>,
    previous_layouts: std::collections::HashMap<u64, String>,
    split_biases: std::collections::HashMap<u64, u8>,
}

/// In-memory `KittyPort` test double mirroring Kitty 0.51 tab/window/dock behavior.
#[derive(Debug)]
pub struct FakeKittyPort {
    state: Mutex<FakeState>,
}

impl FakeKittyPort {
    /// Creates a `FakeKittyPort` seeded with one OS window and one active **Workspace** tab.
    #[must_use]
    pub fn with_initial_workspace(title: impl Into<String>, cwd: impl Into<PathBuf>) -> Self {
        let initial_pane = PaneSnapshot {
            id: 2,
            title: "Shell".into(),
            title_overridden: false,
            is_active: true,
            is_focused: true,
            is_self: false,
            pid: Some(1002),
            cwd: Some(cwd.into()),
            cmdline: vec!["zsh".into()],
            foreground_processes: vec![],
            at_prompt: true,
            in_alternate_screen: false,
        };
        let initial_workspace = WorkspaceSnapshot {
            id: 1,
            title: title.into(),
            title_overridden: true,
            is_active: true,
            is_focused: true,
            layout: "splits".into(),
            enabled_layouts: vec!["splits".into(), "stack".into()],
            panes: vec![initial_pane],
        };

        Self {
            state: Mutex::new(FakeState {
                next_id: 3,
                os_window_id: 1,
                workspaces: vec![initial_workspace],
                docks: Vec::new(),
                previous_layouts: std::collections::HashMap::new(),
                split_biases: std::collections::HashMap::new(),
            }),
        }
    }

    /// Returns recorded split bias for a **Pane** window id, if adjusted.
    #[must_use]
    pub fn split_bias_for(&self, window_id: u64) -> Option<u8> {
        self.state
            .lock()
            .expect("fake kitty mutex")
            .split_biases
            .get(&window_id)
            .copied()
    }

    /// Simulates an active child process (or return to idle shell prompt) inside a **Pane** window.
    pub fn set_pane_active_child(
        &self,
        window_id: u64,
        cmdline: Option<Vec<String>>,
    ) -> Result<(), KittyError> {
        let mut state = self.state.lock().expect("fake kitty mutex");
        let Some(pane) = state
            .workspaces
            .iter_mut()
            .flat_map(|ws| ws.panes.iter_mut())
            .find(|p| p.id == window_id)
        else {
            return Err(KittyError::NotFound {
                kind: "pane",
                id: window_id,
            });
        };

        match cmdline {
            Some(args) => {
                pane.at_prompt = false;
                pane.foreground_processes = vec![ForegroundProcess {
                    pid: 90_000 + window_id as u32,
                    cwd: pane.cwd.clone(),
                    cmdline: args,
                }];
            }
            None => {
                pane.at_prompt = true;
                pane.foreground_processes.clear();
            }
        }
        Ok(())
    }

    fn alloc_id(state: &mut FakeState) -> u64 {
        let id = state.next_id;
        state.next_id += 1;
        id
    }

    fn clear_focus(state: &mut FakeState) {
        for ws in &mut state.workspaces {
            ws.is_focused = false;
            for pane in &mut ws.panes {
                pane.is_focused = false;
            }
        }
        for dock in &mut state.docks {
            dock.is_focused = false;
        }
    }

    fn activate_workspace(state: &mut FakeState, tab_id: u64) -> Result<(), KittyError> {
        if !state.workspaces.iter().any(|ws| ws.id == tab_id) {
            return Err(KittyError::NotFound {
                kind: "workspace",
                id: tab_id,
            });
        }
        for ws in &mut state.workspaces {
            let match_tab = ws.id == tab_id;
            ws.is_active = match_tab;
            ws.is_focused = match_tab;
            if match_tab && let Some(active_pane) = ws.panes.iter_mut().find(|p| p.is_active) {
                active_pane.is_focused = true;
            }
        }
        Ok(())
    }
}

impl KittyPort for FakeKittyPort {
    fn ls(&self) -> Result<Vec<CockpitOsWindow>, KittyError> {
        let state = self.state.lock().expect("fake kitty mutex");
        let workspaces = state
            .workspaces
            .iter()
            .map(|ws| {
                let mut clone = ws.clone();
                // Kitty syncs os-window-dock windows into whichever tab is currently active.
                if clone.is_active {
                    clone.panes.extend(state.docks.iter().cloned());
                }
                clone
            })
            .collect();

        Ok(vec![CockpitOsWindow {
            id: state.os_window_id,
            is_active: true,
            is_focused: true,
            wm_class: "tony-the-cat".into(),
            wm_name: "Tony The Cat".into(),
            workspaces,
        }])
    }

    fn launch_workspace(&self, req: &LaunchWorkspaceRequest) -> Result<u64, KittyError> {
        let mut state = self.state.lock().expect("fake kitty mutex");
        let tab_id = Self::alloc_id(&mut state);
        let window_id = Self::alloc_id(&mut state);

        let pane_title = req
            .pane_title
            .clone()
            .unwrap_or_else(|| req.title.clone());
        let pane = PaneSnapshot {
            id: window_id,
            title: pane_title,
            title_overridden: req.pane_title.is_some(),
            is_active: true,
            is_focused: !req.keep_focus,
            is_self: false,
            pid: Some(10_000 + window_id as u32),
            cwd: req.cwd.clone(),
            cmdline: if req.command.is_empty() {
                vec!["zsh".into()]
            } else {
                req.command.clone()
            },
            foreground_processes: vec![],
            at_prompt: true,
            in_alternate_screen: false,
        };

        if !req.keep_focus {
            for ws in &mut state.workspaces {
                ws.is_active = false;
                ws.is_focused = false;
                for p in &mut ws.panes {
                    p.is_focused = false;
                }
            }
        }

        state.workspaces.push(WorkspaceSnapshot {
            id: tab_id,
            title: req.title.clone(),
            title_overridden: true,
            is_active: !req.keep_focus,
            is_focused: !req.keep_focus,
            layout: "splits".into(),
            enabled_layouts: vec!["splits".into(), "stack".into()],
            panes: vec![pane],
        });

        Ok(window_id)
    }

    fn launch_pane(&self, req: &LaunchPaneRequest) -> Result<u64, KittyError> {
        let mut state = self.state.lock().expect("fake kitty mutex");
        let window_id = Self::alloc_id(&mut state);

        let Some(ws_idx) = state.workspaces.iter().position(|ws| ws.id == req.tab_id) else {
            return Err(KittyError::NotFound {
                kind: "workspace",
                id: req.tab_id,
            });
        };

        if !req.keep_focus {
            Self::clear_focus(&mut state);
            for ws_other in &mut state.workspaces {
                ws_other.is_active = false;
            }
            state.workspaces[ws_idx].is_active = true;
            state.workspaces[ws_idx].is_focused = true;
            for p in &mut state.workspaces[ws_idx].panes {
                p.is_active = false;
            }
        }

        let pane = PaneSnapshot {
            id: window_id,
            title: req.title.clone().unwrap_or_else(|| "Shell".into()),
            title_overridden: req.title.is_some(),
            is_active: !req.keep_focus,
            is_focused: !req.keep_focus,
            is_self: false,
            pid: Some(10_000 + window_id as u32),
            cwd: req.cwd.clone(),
            cmdline: if req.command.is_empty() {
                vec!["zsh".into()]
            } else {
                req.command.clone()
            },
            foreground_processes: vec![],
            at_prompt: true,
            in_alternate_screen: false,
        };
        let primary_id = state.workspaces[ws_idx].panes.first().map(|p| p.id);
        let existing_count = state.workspaces[ws_idx].panes.len();
        state.workspaces[ws_idx].panes.push(pane);
        if let Some(bias) = req.bias_percent {
            if !(10..=90).contains(&bias) {
                return Err(KittyError::InvalidArgument(format!(
                    "pane launch bias must be in 10..=90, got {bias}"
                )));
            }
            // Kitty's `launch --bias=N` grants N% to the newly launched companion pane and 100-N% to its sibling.
            if existing_count == 1
                && let Some(pid) = primary_id
            {
                state.split_biases.insert(pid, 100 - bias);
            }
            state.split_biases.insert(window_id, bias);
        }

        Ok(window_id)
    }

    fn launch_dock(&self, req: &LaunchDockRequest) -> Result<u64, KittyError> {
        let mut state = self.state.lock().expect("fake kitty mutex");
        let window_id = Self::alloc_id(&mut state);
        if !req.skip_focus {
            Self::clear_focus(&mut state);
        }
        let title = req
            .title
            .clone()
            .unwrap_or_else(|| format!("dock-{}", req.edge.as_cli_str()));
        state.docks.push(PaneSnapshot {
            id: window_id,
            title,
            title_overridden: req.title.is_some(),
            is_active: false,
            is_focused: !req.skip_focus,
            is_self: false,
            pid: Some(10_000 + window_id as u32),
            cwd: req.cwd.clone(),
            cmdline: req.command.clone(),
            foreground_processes: vec![],
            at_prompt: false,
            in_alternate_screen: true,
        });
        Ok(window_id)
    }

    fn focus_workspace(&self, tab_id: u64) -> Result<(), KittyError> {
        let mut state = self.state.lock().expect("fake kitty mutex");
        Self::clear_focus(&mut state);
        Self::activate_workspace(&mut state, tab_id)
    }

    fn focus_pane(&self, window_id: u64) -> Result<(), KittyError> {
        let mut state = self.state.lock().expect("fake kitty mutex");
        let Some((ws_idx, pane_idx)) = state.workspaces.iter().enumerate().find_map(|(wi, ws)| {
            ws.panes
                .iter()
                .position(|p| p.id == window_id)
                .map(|pi| (wi, pi))
        }) else {
            return Err(KittyError::NotFound {
                kind: "pane",
                id: window_id,
            });
        };

        Self::clear_focus(&mut state);
        for (idx, ws) in state.workspaces.iter_mut().enumerate() {
            ws.is_active = idx == ws_idx;
            ws.is_focused = idx == ws_idx;
        }
        for (idx, pane) in state.workspaces[ws_idx].panes.iter_mut().enumerate() {
            pane.is_active = idx == pane_idx;
            pane.is_focused = idx == pane_idx;
        }
        Ok(())
    }

    fn close_pane(&self, window_id: u64) -> Result<(), KittyError> {
        let mut state = self.state.lock().expect("fake kitty mutex");
        if let Some(dock_idx) = state.docks.iter().position(|d| d.id == window_id) {
            state.docks.remove(dock_idx);
            return Ok(());
        }

        let Some((ws_idx, pane_idx)) = state.workspaces.iter().enumerate().find_map(|(wi, ws)| {
            ws.panes
                .iter()
                .position(|p| p.id == window_id)
                .map(|pi| (wi, pi))
        }) else {
            return Err(KittyError::NotFound {
                kind: "pane",
                id: window_id,
            });
        };

        let was_focused = state.workspaces[ws_idx].panes[pane_idx].is_focused;
        state.workspaces[ws_idx].panes.remove(pane_idx);
        if state.workspaces[ws_idx].panes.is_empty() {
            let was_active = state.workspaces[ws_idx].is_active;
            state.workspaces.remove(ws_idx);
            if was_active && let Some(first_ws) = state.workspaces.first_mut() {
                first_ws.is_active = true;
                first_ws.is_focused = true;
                if let Some(first_pane) = first_ws.panes.first_mut() {
                    first_pane.is_active = true;
                    first_pane.is_focused = true;
                }
            }
        } else if was_focused && let Some(first_pane) = state.workspaces[ws_idx].panes.first_mut() {
            first_pane.is_active = true;
            first_pane.is_focused = true;
        }
        Ok(())
    }

    fn close_workspace(&self, tab_id: u64) -> Result<(), KittyError> {
        let mut state = self.state.lock().expect("fake kitty mutex");
        let Some(ws_idx) = state.workspaces.iter().position(|ws| ws.id == tab_id) else {
            return Err(KittyError::NotFound {
                kind: "workspace",
                id: tab_id,
            });
        };
        let was_active = state.workspaces[ws_idx].is_active;
        state.workspaces.remove(ws_idx);
        if was_active && let Some(first_ws) = state.workspaces.first_mut() {
            first_ws.is_active = true;
            first_ws.is_focused = true;
            if let Some(first_pane) = first_ws.panes.first_mut() {
                first_pane.is_active = true;
                first_pane.is_focused = true;
            }
        }
        Ok(())
    }

    fn rename_workspace(&self, tab_id: u64, title: &str) -> Result<(), KittyError> {
        let mut state = self.state.lock().expect("fake kitty mutex");
        let Some(ws) = state.workspaces.iter_mut().find(|ws| ws.id == tab_id) else {
            return Err(KittyError::NotFound {
                kind: "workspace",
                id: tab_id,
            });
        };
        ws.title = title.to_string();
        ws.title_overridden = true;
        Ok(())
    }

    fn rename_pane(&self, window_id: u64, title: &str) -> Result<(), KittyError> {
        let mut state = self.state.lock().expect("fake kitty mutex");
        let Some(pane) = state
            .workspaces
            .iter_mut()
            .flat_map(|ws| ws.panes.iter_mut())
            .find(|p| p.id == window_id)
        else {
            return Err(KittyError::NotFound {
                kind: "pane",
                id: window_id,
            });
        };
        pane.title = title.to_string();
        pane.title_overridden = true;
        Ok(())
    }

    fn set_split_bias(&self, window_id: u64, bias_percent: u8) -> Result<(), KittyError> {
        if !(10..=90).contains(&bias_percent) {
            return Err(KittyError::InvalidArgument(format!(
                "split bias must be in 10..=90, got {bias_percent}"
            )));
        }
        let mut state = self.state.lock().expect("fake kitty mutex");
        let exists = state
            .workspaces
            .iter()
            .flat_map(|ws| ws.panes.iter())
            .any(|p| p.id == window_id);
        if !exists {
            return Err(KittyError::NotFound {
                kind: "pane",
                id: window_id,
            });
        }
        state.split_biases.insert(window_id, bias_percent);
        Ok(())
    }

    fn toggle_stack(&self, window_id: u64) -> Result<(), KittyError> {
        let mut state = self.state.lock().expect("fake kitty mutex");
        let Some(ws_idx) = state
            .workspaces
            .iter()
            .position(|ws| ws.panes.iter().any(|p| p.id == window_id))
        else {
            return Err(KittyError::NotFound {
                kind: "pane",
                id: window_id,
            });
        };

        let tab_id = state.workspaces[ws_idx].id;
        if state.workspaces[ws_idx].layout == "stack" {
            let prev = state
                .previous_layouts
                .remove(&tab_id)
                .unwrap_or_else(|| "splits".into());
            state.workspaces[ws_idx].layout = prev;
        } else {
            let current = state.workspaces[ws_idx].layout.clone();
            state.previous_layouts.insert(tab_id, current);
            state.workspaces[ws_idx].layout = "stack".into();
        }
        Ok(())
    }

    fn set_layout_preset(
        &self,
        tab_id: u64,
        main_window_id: u64,
        preset: LayoutPreset,
    ) -> Result<(), KittyError> {
        let mut state = self.state.lock().expect("fake kitty mutex");
        let Some(ws_idx) = state.workspaces.iter().position(|ws| ws.id == tab_id) else {
            return Err(KittyError::NotFound {
                kind: "workspace",
                id: tab_id,
            });
        };
        if !state.workspaces[ws_idx]
            .panes
            .iter()
            .any(|p| p.id == main_window_id)
        {
            return Err(KittyError::NotFound {
                kind: "pane",
                id: main_window_id,
            });
        }

        state.workspaces[ws_idx].layout = preset.kitty_layout_name().into();
        if let Some(bias) = preset.primary_bias_percent() {
            state.split_biases.insert(main_window_id, bias);
        }
        Ok(())
    }

    fn swap_main(&self, window_id: u64) -> Result<(), KittyError> {
        self.focus_pane(window_id)?;
        let mut state = self.state.lock().expect("fake kitty mutex");
        let Some((ws_idx, pane_idx)) = state.workspaces.iter().enumerate().find_map(|(wi, ws)| {
            ws.panes
                .iter()
                .position(|p| p.id == window_id)
                .map(|pi| (wi, pi))
        }) else {
            return Err(KittyError::NotFound {
                kind: "pane",
                id: window_id,
            });
        };
        let pane = state.workspaces[ws_idx].panes.remove(pane_idx);
        state.workspaces[ws_idx].panes.insert(0, pane);
        Ok(())
    }
}
