use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::process::background_command;
use crate::domain::{
    CockpitOsWindow, ForegroundProcess, KittyError, LaunchDockRequest, LaunchPaneRequest,
    LaunchWorkspaceRequest, LayoutPreset, PaneSnapshot, SplitLocation, WorkspaceSnapshot,
};
use crate::kitty_port::KittyPort;

/// Raw stdout/stderr/exit code returned by a `ProcessRunner`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub status_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Process execution boundary for invoking external `kitty @` commands.
pub trait ProcessRunner: Send + Sync {
    fn run(&self, program: &str, args: &[String]) -> Result<CommandOutput, std::io::Error>;
}

/// Production `ProcessRunner` backed by `std::process::Command`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemProcessRunner;

impl ProcessRunner for SystemProcessRunner {
    fn run(&self, program: &str, args: &[String]) -> Result<CommandOutput, std::io::Error> {
        let output = background_command(program).args(args).output()?;
        Ok(CommandOutput {
            status_code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

/// Real `KittyPort` implementation communicating with Kitty over `kitty @ --to unix:<socket>`.
#[derive(Debug)]
pub struct KittyCliPort<R: ProcessRunner = SystemProcessRunner> {
    socket_path: PathBuf,
    kitty_bin: String,
    runner: R,
}

impl KittyCliPort<SystemProcessRunner> {
    /// Creates a `KittyCliPort` targeting the given Unix socket path using the `kitty` binary in `PATH`.
    #[must_use]
    pub fn new(socket_path: impl Into<PathBuf>) -> Self {
        Self::with_runner(socket_path, "kitty", SystemProcessRunner)
    }
}

impl<R: ProcessRunner> KittyCliPort<R> {
    /// Creates a `KittyCliPort` with an explicit Kitty binary path and process runner.
    #[must_use]
    pub fn with_runner(
        socket_path: impl Into<PathBuf>,
        kitty_bin: impl Into<String>,
        runner: R,
    ) -> Self {
        Self {
            socket_path: socket_path.into(),
            kitty_bin: kitty_bin.into(),
            runner,
        }
    }

    /// Returns the configured Unix socket path.
    #[must_use]
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Exposes the underlying `ProcessRunner` (useful for tests).
    #[must_use]
    pub fn runner(&self) -> &R {
        &self.runner
    }

    fn to_address(&self) -> String {
        format!("unix:{}", self.socket_path.display())
    }

    fn run_at(&self, subcommand_args: &[String]) -> Result<String, KittyError> {
        let mut args = Vec::with_capacity(3 + subcommand_args.len());
        args.push("@".to_string());
        args.push("--to".to_string());
        args.push(self.to_address());
        args.extend(subcommand_args.iter().cloned());

        let output = self.runner.run(&self.kitty_bin, &args)?;
        if output.status_code != Some(0) {
            return Err(KittyError::CommandFailed {
                command: format!("{} {}", self.kitty_bin, args.join(" ")),
                code: output.status_code,
                stderr: output.stderr.trim().to_string(),
            });
        }
        Ok(output.stdout)
    }

    fn run_at_target(
        &self,
        subcommand_args: &[String],
        kind: &'static str,
        id: u64,
    ) -> Result<String, KittyError> {
        self.run_at(subcommand_args)
            .map_err(|err| map_not_found(err, kind, id))
    }

    fn parse_window_id(raw: &str, context: &str) -> Result<u64, KittyError> {
        raw.trim()
            .parse::<u64>()
            .map_err(|err| KittyError::InvalidOutput {
                context: context.to_string(),
                details: format!("expected integer window id, got `{}`: {err}", raw.trim()),
            })
    }

    fn append_common_launch_args(
        args: &mut Vec<String>,
        window_title: Option<&str>,
        cwd: Option<&Path>,
        env: &[(String, String)],
    ) {
        if let Some(title) = window_title {
            args.push(format!("--window-title={title}"));
        }
        if let Some(dir) = cwd {
            args.push(format!("--cwd={}", dir.display()));
        }
        for (key, value) in env {
            args.push("--env".to_string());
            args.push(format!("{key}={value}"));
        }
    }

    fn append_command_args(args: &mut Vec<String>, command: &[String]) {
        if !command.is_empty() {
            args.extend(command.iter().cloned());
        }
    }
}

impl<R: ProcessRunner> KittyPort for KittyCliPort<R> {
    fn ls(&self) -> Result<Vec<CockpitOsWindow>, KittyError> {
        let stdout = self.run_at(&["ls".to_string()])?;
        let raw_windows: Vec<RawOsWindow> =
            serde_json::from_str(&stdout).map_err(|err| KittyError::InvalidOutput {
                context: "parsing `kitty @ ls` JSON".to_string(),
                details: err.to_string(),
            })?;
        Ok(raw_windows.into_iter().map(Into::into).collect())
    }

    fn launch_workspace(&self, req: &LaunchWorkspaceRequest) -> Result<u64, KittyError> {
        let mut args = vec![
            "launch".to_string(),
            "--type=tab".to_string(),
            format!("--tab-title={}", req.title),
        ];
        Self::append_common_launch_args(
            &mut args,
            req.pane_title.as_deref(),
            req.cwd.as_deref(),
            &req.env,
        );
        if req.keep_focus {
            args.push("--keep-focus".to_string());
        }
        Self::append_command_args(&mut args, &req.command);

        let stdout = self.run_at(&args)?;
        Self::parse_window_id(&stdout, "launching workspace")
    }

    fn launch_pane(&self, req: &LaunchPaneRequest) -> Result<u64, KittyError> {
        let mut args = vec![
            "launch".to_string(),
            "--type=window".to_string(),
            "-m".to_string(),
            format!("id:{}", req.tab_id),
        ];
        if req.location != SplitLocation::Default {
            args.push(format!("--location={}", req.location.as_cli_str()));
        }
        if let Some(bias) = req.bias_percent {
            if !(10..=90).contains(&bias) {
                return Err(KittyError::InvalidArgument(format!(
                    "pane launch bias must be in 10..=90, got {bias}"
                )));
            }
            args.push(format!("--bias={bias}"));
        }
        Self::append_common_launch_args(
            &mut args,
            req.title.as_deref(),
            req.cwd.as_deref(),
            &req.env,
        );
        if req.keep_focus {
            args.push("--keep-focus".to_string());
        }
        Self::append_command_args(&mut args, &req.command);

        let stdout = self.run_at_target(&args, "workspace", req.tab_id)?;
        Self::parse_window_id(&stdout, "launching pane")
    }

    fn launch_dock(&self, req: &LaunchDockRequest) -> Result<u64, KittyError> {
        let mut args = vec![
            "launch".to_string(),
            "--type=os-window-dock".to_string(),
            format!("--dock-edge={}", req.edge.as_cli_str()),
            format!("--dock-size={}", req.size.as_cli_arg()),
        ];
        if req.skip_focus {
            args.push("--dock-skip-focus".to_string());
        }
        Self::append_common_launch_args(
            &mut args,
            req.title.as_deref(),
            req.cwd.as_deref(),
            &req.env,
        );
        Self::append_command_args(&mut args, &req.command);

        let stdout = self.run_at(&args)?;
        Self::parse_window_id(&stdout, "launching dock")
    }

    fn focus_workspace(&self, tab_id: u64) -> Result<(), KittyError> {
        self.run_at_target(
            &[
                "focus-tab".to_string(),
                "-m".to_string(),
                format!("id:{tab_id}"),
            ],
            "workspace",
            tab_id,
        )?;
        Ok(())
    }

    fn focus_pane(&self, window_id: u64) -> Result<(), KittyError> {
        self.run_at_target(
            &[
                "focus-window".to_string(),
                "-m".to_string(),
                format!("id:{window_id}"),
            ],
            "pane",
            window_id,
        )?;
        Ok(())
    }

    fn close_pane(&self, window_id: u64) -> Result<(), KittyError> {
        self.run_at_target(
            &[
                "close-window".to_string(),
                "-m".to_string(),
                format!("id:{window_id}"),
            ],
            "pane",
            window_id,
        )?;
        Ok(())
    }

    fn close_workspace(&self, tab_id: u64) -> Result<(), KittyError> {
        self.run_at_target(
            &[
                "close-tab".to_string(),
                "-m".to_string(),
                format!("id:{tab_id}"),
            ],
            "workspace",
            tab_id,
        )?;
        Ok(())
    }

    fn rename_workspace(&self, tab_id: u64, title: &str) -> Result<(), KittyError> {
        self.run_at_target(
            &[
                "set-tab-title".to_string(),
                "-m".to_string(),
                format!("id:{tab_id}"),
                title.to_string(),
            ],
            "workspace",
            tab_id,
        )?;
        Ok(())
    }

    fn rename_pane(&self, window_id: u64, title: &str) -> Result<(), KittyError> {
        self.run_at_target(
            &[
                "set-window-title".to_string(),
                "-m".to_string(),
                format!("id:{window_id}"),
                title.to_string(),
            ],
            "pane",
            window_id,
        )?;
        Ok(())
    }

    fn set_split_bias(&self, window_id: u64, bias_percent: u8) -> Result<(), KittyError> {
        if !(10..=90).contains(&bias_percent) {
            return Err(KittyError::InvalidArgument(format!(
                "split bias must be in 10..=90, got {bias_percent}"
            )));
        }
        // Kitty's `layout_action bias` applies to the tab's active window group.
        self.focus_pane(window_id)?;
        self.run_at_target(
            &[
                "action".to_string(),
                "-m".to_string(),
                format!("id:{window_id}"),
                "layout_action".to_string(),
                "bias".to_string(),
                bias_percent.to_string(),
            ],
            "pane",
            window_id,
        )?;
        Ok(())
    }

    fn toggle_stack(&self, window_id: u64) -> Result<(), KittyError> {
        self.run_at_target(
            &[
                "action".to_string(),
                "-m".to_string(),
                format!("id:{window_id}"),
                "toggle_layout".to_string(),
                "stack".to_string(),
            ],
            "pane",
            window_id,
        )?;
        Ok(())
    }

    fn set_layout_preset(
        &self,
        tab_id: u64,
        main_window_id: u64,
        preset: LayoutPreset,
    ) -> Result<(), KittyError> {
        self.run_at_target(
            &[
                "goto-layout".to_string(),
                "-m".to_string(),
                format!("id:{tab_id}"),
                preset.kitty_layout_name().to_string(),
            ],
            "workspace",
            tab_id,
        )?;
        if let Some(bias) = preset.primary_bias_percent() {
            self.set_split_bias(main_window_id, bias)?;
        }
        Ok(())
    }

    fn swap_main(&self, window_id: u64) -> Result<(), KittyError> {
        // Kitty's `move_window_to_top` moves `active_group_idx`, so focus the target pane first.
        self.focus_pane(window_id)?;
        self.run_at_target(
            &[
                "action".to_string(),
                "-m".to_string(),
                format!("id:{window_id}"),
                "move_window_to_top".to_string(),
            ],
            "pane",
            window_id,
        )?;
        Ok(())
    }
}

fn map_not_found(err: KittyError, kind: &'static str, id: u64) -> KittyError {
    match &err {
        KittyError::CommandFailed { stderr, .. } if is_not_found_stderr(stderr) => {
            KittyError::NotFound { kind, id }
        }
        _ => err,
    }
}

fn is_not_found_stderr(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("no matching window")
        || lower.contains("no matching tab")
        || lower.contains("no matching os window")
        || lower.contains("not found")
}

#[derive(Debug, Deserialize)]
struct RawOsWindow {
    id: u64,
    #[serde(default)]
    is_active: bool,
    #[serde(default)]
    is_focused: bool,
    #[serde(default)]
    wm_class: String,
    #[serde(default)]
    wm_name: String,
    #[serde(default)]
    tabs: Vec<RawTab>,
}

#[derive(Debug, Deserialize)]
struct RawTab {
    id: u64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    title_overridden: bool,
    #[serde(default)]
    is_active: bool,
    #[serde(default)]
    is_focused: bool,
    #[serde(default)]
    layout: String,
    #[serde(default)]
    enabled_layouts: Vec<String>,
    #[serde(default)]
    groups: Vec<RawGroup>,
    #[serde(default)]
    windows: Vec<RawWindow>,
}

#[derive(Debug, Deserialize)]
struct RawGroup {
    #[serde(default)]
    windows: Vec<u64>,
    #[serde(default)]
    dock: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct RawWindow {
    id: u64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    title_overridden: bool,
    #[serde(default)]
    is_active: bool,
    #[serde(default)]
    is_focused: bool,
    #[serde(default)]
    is_self: bool,
    #[serde(default)]
    pid: Option<u32>,
    #[serde(default)]
    cwd: Option<PathBuf>,
    #[serde(default)]
    cmdline: Vec<String>,
    #[serde(default)]
    foreground_processes: Vec<RawForegroundProcess>,
    #[serde(default)]
    at_prompt: bool,
    #[serde(default)]
    in_alternate_screen: bool,
}

#[derive(Debug, Deserialize)]
struct RawForegroundProcess {
    pid: u32,
    #[serde(default)]
    cwd: Option<PathBuf>,
    #[serde(default)]
    cmdline: Vec<String>,
}

impl From<RawOsWindow> for CockpitOsWindow {
    fn from(raw: RawOsWindow) -> Self {
        Self {
            id: raw.id,
            is_active: raw.is_active,
            is_focused: raw.is_focused,
            wm_class: raw.wm_class,
            wm_name: raw.wm_name,
            workspaces: raw.tabs.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<RawTab> for WorkspaceSnapshot {
    fn from(raw: RawTab) -> Self {
        let mut panes: Vec<PaneSnapshot> = raw.windows.into_iter().map(Into::into).collect();
        if !raw.groups.is_empty() {
            // Order panes by Kitty's layout group order (normal groups before docks) so panes[0] is main.
            let mut order = std::collections::HashMap::new();
            let mut rank = 0usize;
            for group in raw.groups.iter().filter(|g| g.dock.is_none()) {
                for wid in &group.windows {
                    order.entry(*wid).or_insert(rank);
                    rank += 1;
                }
            }
            for group in raw.groups.iter().filter(|g| g.dock.is_some()) {
                for wid in &group.windows {
                    order.entry(*wid).or_insert(rank);
                    rank += 1;
                }
            }
            panes.sort_by_key(|p| order.get(&p.id).copied().unwrap_or(usize::MAX));
        }

        Self {
            id: raw.id,
            title: raw.title,
            title_overridden: raw.title_overridden,
            is_active: raw.is_active,
            is_focused: raw.is_focused,
            layout: raw.layout,
            enabled_layouts: raw.enabled_layouts,
            panes,
        }
    }
}

impl From<RawWindow> for PaneSnapshot {
    fn from(raw: RawWindow) -> Self {
        Self {
            id: raw.id,
            title: raw.title,
            title_overridden: raw.title_overridden,
            is_active: raw.is_active,
            is_focused: raw.is_focused,
            is_self: raw.is_self,
            pid: raw.pid,
            cwd: raw.cwd,
            cmdline: raw.cmdline,
            foreground_processes: raw
                .foreground_processes
                .into_iter()
                .map(|p| ForegroundProcess {
                    pid: p.pid,
                    cwd: p.cwd,
                    cmdline: p.cmdline,
                })
                .collect(),
            at_prompt: raw.at_prompt,
            in_alternate_screen: raw.in_alternate_screen,
        }
    }
}
