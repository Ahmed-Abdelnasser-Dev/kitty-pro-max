use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context;
use clap::{Args, Subcommand, ValueEnum};
use kpm_core::{CockpitSnapshot, DaemonCommand, DaemonResponse, LayoutPreset, PaneRole};

/// CLI arguments for `tony-the-cat ctl`.
#[derive(Debug, Clone, PartialEq, Eq, Args)]
pub struct CtlArgs {
    /// Path to `kpm-daemon`'s Unix domain socket.
    #[arg(long)]
    pub socket: PathBuf,

    /// Cockpit control action to send to `kpm-daemon`.
    #[command(subcommand)]
    pub command: CtlCommand,
}

/// Layout preset choices accepted by `tony-the-cat ctl layout`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CtlPreset {
    #[value(name = "70/30", alias = "70-30")]
    Split70_30,
    #[value(name = "50/50", alias = "50-50")]
    Split50_50,
    #[value(name = "focus")]
    Focus,
}

impl From<CtlPreset> for LayoutPreset {
    fn from(preset: CtlPreset) -> Self {
        match preset {
            CtlPreset::Split70_30 => Self::Split70_30,
            CtlPreset::Split50_50 => Self::Split50_50,
            CtlPreset::Focus => Self::Focus,
        }
    }
}

/// Pane role choices accepted by `tony-the-cat ctl quick-action`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CtlRole {
    Claude,
    Gemini,
    Codex,
    Shell,
}

impl From<CtlRole> for PaneRole {
    fn from(role: CtlRole) -> Self {
        match role {
            CtlRole::Claude => Self::Claude,
            CtlRole::Gemini => Self::Gemini,
            CtlRole::Codex => Self::Codex,
            CtlRole::Shell => Self::Shell,
        }
    }
}

/// Subcommands supported by `tony-the-cat ctl`.
#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum CtlCommand {
    /// Toggle the live Resources detail Pane in the active Workspace.
    ToggleResources,
    /// Apply a layout preset (`70/30`, `50/50`, `focus`) to the active Workspace.
    Layout {
        #[arg(value_enum)]
        preset: CtlPreset,
    },
    /// Switch to the next Workspace in the rail.
    NextWorkspace,
    /// Switch to the previous Workspace in the rail.
    PrevWorkspace,
    /// Switch to a Workspace by id or name.
    SwitchWorkspace { target: String },
    /// Focus or spawn a Pane for the given role in the active Workspace.
    QuickAction {
        #[arg(value_enum)]
        role: CtlRole,
        #[arg(long)]
        force_new: bool,
    },
}

impl CtlCommand {
    #[must_use]
    pub const fn needs_snapshot(&self) -> bool {
        matches!(
            self,
            Self::Layout { .. }
                | Self::NextWorkspace
                | Self::PrevWorkspace
                | Self::SwitchWorkspace { .. }
        )
    }
}

/// Resolves a `CtlCommand` (with an optional live `CockpitSnapshot`) into a `DaemonCommand`.
pub fn build_ctl_daemon_command(
    cmd: &CtlCommand,
    snapshot: Option<&CockpitSnapshot>,
) -> anyhow::Result<DaemonCommand> {
    match cmd {
        CtlCommand::ToggleResources => Ok(DaemonCommand::ToggleResourcesPane),
        CtlCommand::QuickAction { role, force_new } => Ok(DaemonCommand::QuickAction {
            role: (*role).into(),
            force_new: *force_new,
        }),
        CtlCommand::Layout { preset } => {
            let snap = snapshot.context("snapshot required for layout command")?;
            let workspace_id = active_workspace_id(snap)?;
            Ok(DaemonCommand::SetLayoutPreset {
                workspace_id,
                preset: (*preset).into(),
            })
        }
        CtlCommand::NextWorkspace => cycle_workspace(snapshot, 1),
        CtlCommand::PrevWorkspace => cycle_workspace(snapshot, -1),
        CtlCommand::SwitchWorkspace { target } => {
            let snap = snapshot.context("snapshot required for switch-workspace command")?;
            let ws = snap
                .workspaces
                .iter()
                .find(|w| w.id == *target || w.name == *target)
                .with_context(|| format!("workspace '{target}' not found"))?;
            Ok(DaemonCommand::SwitchWorkspace {
                workspace_id: ws.id.clone(),
            })
        }
    }
}

/// Connects to `kpm-daemon` over `socket_path` and executes `cmd`.
pub fn execute_ctl(socket_path: &Path, cmd: &CtlCommand) -> anyhow::Result<()> {
    let stream = UnixStream::connect(socket_path)
        .with_context(|| format!("connecting to daemon socket {}", socket_path.display()))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let mut writer = stream.try_clone().context("cloning daemon socket stream")?;
    let mut reader = BufReader::new(stream);

    let snapshot = if cmd.needs_snapshot() {
        match send_and_read(&mut writer, &mut reader, &DaemonCommand::GetSnapshot)? {
            DaemonResponse::Snapshot(snap) => Some(snap),
            DaemonResponse::Error { message } => anyhow::bail!("{message}"),
            other => anyhow::bail!("unexpected daemon response to GetSnapshot: {other:?}"),
        }
    } else {
        None
    };

    let daemon_cmd = build_ctl_daemon_command(cmd, snapshot.as_ref())?;
    match send_and_read(&mut writer, &mut reader, &daemon_cmd)? {
        DaemonResponse::Ok | DaemonResponse::Snapshot(_) => Ok(()),
        DaemonResponse::ConfirmRequired { reason, .. } => anyhow::bail!("{reason}"),
        DaemonResponse::Error { message } => anyhow::bail!("{message}"),
    }
}

fn send_and_read(
    writer: &mut UnixStream,
    reader: &mut BufReader<UnixStream>,
    cmd: &DaemonCommand,
) -> anyhow::Result<DaemonResponse> {
    let mut line = serde_json::to_string(cmd)?;
    line.push('\n');
    writer.write_all(line.as_bytes())?;
    writer.flush()?;

    let mut resp_line = String::new();
    let bytes = reader.read_line(&mut resp_line)?;
    if bytes == 0 {
        anyhow::bail!("unexpected EOF from daemon socket");
    }
    serde_json::from_str(resp_line.trim_end()).context("parsing daemon response")
}

fn active_workspace_id(snap: &CockpitSnapshot) -> anyhow::Result<String> {
    snap.active_workspace_id
        .clone()
        .or_else(|| {
            snap.workspaces
                .iter()
                .find(|w| w.is_active)
                .map(|w| w.id.clone())
        })
        .or_else(|| snap.workspaces.first().map(|w| w.id.clone()))
        .context("no workspace available")
}

fn cycle_workspace(
    snapshot: Option<&CockpitSnapshot>,
    step: isize,
) -> anyhow::Result<DaemonCommand> {
    let snap = snapshot.context("snapshot required for workspace cycling")?;
    if snap.workspaces.is_empty() {
        anyhow::bail!("no workspaces available");
    }
    let active_id = active_workspace_id(snap)?;
    let cur_idx = snap
        .workspaces
        .iter()
        .position(|w| w.id == active_id)
        .unwrap_or(0);
    let len = snap.workspaces.len() as isize;
    let next_idx = ((cur_idx as isize + step).rem_euclid(len)) as usize;
    Ok(DaemonCommand::SwitchWorkspace {
        workspace_id: snap.workspaces[next_idx].id.clone(),
    })
}
