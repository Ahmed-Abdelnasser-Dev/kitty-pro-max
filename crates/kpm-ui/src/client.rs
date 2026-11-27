use std::io;
use std::path::Path;
use std::time::Duration;

use anyhow::Context;
use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use kpm_core::{DaemonCommand, DaemonResponse};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::mpsc;

use crate::dock::{DockAction, DockApp};
use crate::rail::{RailAction, RailApp};
use crate::resources::{ResourcesAction, ResourcesApp};
use crate::theme::Theme;
use crate::topbar::{TopbarAction, TopbarApp};

struct TerminalGuard;

impl TerminalGuard {
    fn acquire() -> anyhow::Result<Self> {
        let prev_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore_terminal();
            prev_hook(info);
        }));
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        if let Err(err) = execute!(stdout, EnterAlternateScreen, EnableMouseCapture) {
            let _ = disable_raw_mode();
            return Err(err.into());
        }
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore_terminal();
    }
}

fn restore_terminal() {
    let mut stdout = io::stdout();
    let _ = execute!(stdout, DisableMouseCapture, LeaveAlternateScreen);
    let _ = disable_raw_mode();
}

trait PaneApp {
    fn apply_response(&mut self, resp: DaemonResponse);
    fn handle_event(&mut self, ev: Event) -> PaneLoopAction;
    fn render(&mut self, frame: &mut ratatui::Frame<'_>, area: ratatui::layout::Rect);
}

enum PaneLoopAction {
    None,
    SendCommand(DaemonCommand),
    Quit,
}

impl PaneApp for RailApp {
    fn apply_response(&mut self, resp: DaemonResponse) {
        self.apply_response(resp);
    }

    fn handle_event(&mut self, ev: Event) -> PaneLoopAction {
        match self.handle_event(ev) {
            RailAction::None => PaneLoopAction::None,
            RailAction::SendCommand(cmd) => PaneLoopAction::SendCommand(cmd),
            RailAction::Quit => PaneLoopAction::Quit,
        }
    }

    fn render(&mut self, frame: &mut ratatui::Frame<'_>, area: ratatui::layout::Rect) {
        self.render(frame, area);
    }
}

/// Maps a `DockAction` into an optional `DaemonCommand` dispatched to `kpm-daemon`.
#[must_use]
pub fn dock_action_to_command(action: DockAction) -> Option<DaemonCommand> {
    match action {
        DockAction::ToggleResources => Some(DaemonCommand::ToggleResourcesPane),
        DockAction::None | DockAction::Quit => None,
    }
}

impl PaneApp for DockApp {
    fn apply_response(&mut self, resp: DaemonResponse) {
        self.apply_response(resp);
    }

    fn handle_event(&mut self, ev: Event) -> PaneLoopAction {
        let action = self.handle_event(ev);
        if action == DockAction::Quit {
            return PaneLoopAction::Quit;
        }
        match dock_action_to_command(action) {
            Some(cmd) => PaneLoopAction::SendCommand(cmd),
            None => PaneLoopAction::None,
        }
    }

    fn render(&mut self, frame: &mut ratatui::Frame<'_>, area: ratatui::layout::Rect) {
        self.render(frame, area);
    }
}

impl PaneApp for ResourcesApp {
    fn apply_response(&mut self, resp: DaemonResponse) {
        self.apply_response(resp);
    }

    fn handle_event(&mut self, ev: Event) -> PaneLoopAction {
        match self.handle_event(ev) {
            ResourcesAction::None => PaneLoopAction::None,
            ResourcesAction::SendCommand(cmd) => PaneLoopAction::SendCommand(cmd),
            ResourcesAction::Quit => PaneLoopAction::Quit,
        }
    }

    fn render(&mut self, frame: &mut ratatui::Frame<'_>, area: ratatui::layout::Rect) {
        self.render(frame, area);
    }
}

impl PaneApp for TopbarApp {
    fn apply_response(&mut self, resp: DaemonResponse) {
        self.apply_response(resp);
    }

    fn handle_event(&mut self, ev: Event) -> PaneLoopAction {
        match self.handle_event(ev) {
            TopbarAction::None => PaneLoopAction::None,
            TopbarAction::SendCommand(cmd) => PaneLoopAction::SendCommand(cmd),
            TopbarAction::Quit => PaneLoopAction::Quit,
        }
    }

    fn render(&mut self, frame: &mut ratatui::Frame<'_>, area: ratatui::layout::Rect) {
        self.render(frame, area);
    }
}

/// Connects to `kpm-daemon` over `socket_path` and runs the interactive vertical **Workspace** rail.
pub async fn run_rail(socket_path: &Path) -> anyhow::Result<()> {
    run_rail_with_theme(socket_path, Theme::from_env()).await
}

/// Connects to `kpm-daemon` over `socket_path` and runs the rail with an explicit `Theme`.
pub async fn run_rail_with_theme(socket_path: &Path, theme: Theme) -> anyhow::Result<()> {
    run_pane(socket_path, RailApp::new(theme)).await
}

/// Connects to `kpm-daemon` over `socket_path` and runs the Top Quick-Action Strip.
pub async fn run_topbar(socket_path: &Path) -> anyhow::Result<()> {
    run_topbar_with_theme(socket_path, Theme::from_env()).await
}

/// Connects to `kpm-daemon` over `socket_path` and runs the Top Quick-Action Strip with an explicit `Theme`.
pub async fn run_topbar_with_theme(socket_path: &Path, theme: Theme) -> anyhow::Result<()> {
    run_pane(socket_path, TopbarApp::new(theme)).await
}

/// Connects to `kpm-daemon` over `socket_path` and runs the single-line Bottom Telemetry Dock.
pub async fn run_dock(socket_path: &Path) -> anyhow::Result<()> {
    run_dock_with_theme(socket_path, Theme::from_env()).await
}

/// Connects to `kpm-daemon` over `socket_path` and runs the Bottom Telemetry Dock with an explicit `Theme`.
pub async fn run_dock_with_theme(socket_path: &Path, theme: Theme) -> anyhow::Result<()> {
    run_pane(socket_path, DockApp::new(theme)).await
}

/// Connects to `kpm-daemon` over `socket_path` and runs the live Resources detail **Pane**.
pub async fn run_resources(socket_path: &Path) -> anyhow::Result<()> {
    run_resources_with_theme(socket_path, Theme::from_env()).await
}

/// Connects to `kpm-daemon` over `socket_path` and runs the Resources detail **Pane** with an explicit `Theme`.
pub async fn run_resources_with_theme(socket_path: &Path, theme: Theme) -> anyhow::Result<()> {
    run_pane(socket_path, ResourcesApp::new(theme)).await
}

async fn run_pane<A: PaneApp>(socket_path: &Path, mut app: A) -> anyhow::Result<()> {
    let stream = connect_with_retry(socket_path, Duration::from_secs(5)).await?;
    let (read_half, mut write_half) = stream.into_split();
    write_command(&mut write_half, &DaemonCommand::Subscribe).await?;

    let (resp_tx, mut resp_rx) = mpsc::unbounded_channel::<DaemonResponse>();
    tokio::spawn(async move {
        let mut reader = BufReader::new(read_half);
        let mut line = String::new();
        while let Ok(n) = reader.read_line(&mut line).await {
            if n == 0 {
                break;
            }
            if let Ok(resp) = serde_json::from_str::<DaemonResponse>(line.trim_end())
                && resp_tx.send(resp).is_err()
            {
                break;
            }
            line.clear();
        }
    });

    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<Event>();
    std::thread::spawn(move || {
        while let Ok(ev) = event::read() {
            if ev_tx.send(ev).is_err() {
                break;
            }
        }
    });

    let _guard = TerminalGuard::acquire()?;
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;

    loop {
        terminal.draw(|frame| app.render(frame, frame.area()))?;

        tokio::select! {
            Some(resp) = resp_rx.recv() => {
                app.apply_response(resp);
            }
            Some(ev) = ev_rx.recv() => {
                match app.handle_event(ev) {
                    PaneLoopAction::None => {}
                    PaneLoopAction::Quit => break,
                    PaneLoopAction::SendCommand(cmd) => {
                        write_command(&mut write_half, &cmd).await?;
                    }
                }
            }
            else => break,
        }
    }

    Ok(())
}

async fn connect_with_retry(socket_path: &Path, timeout: Duration) -> anyhow::Result<UnixStream> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        match UnixStream::connect(socket_path).await {
            Ok(stream) => return Ok(stream),
            Err(err) => {
                if tokio::time::Instant::now() >= deadline {
                    return Err(err).with_context(|| {
                        format!("connecting to daemon socket {}", socket_path.display())
                    });
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        }
    }
}

async fn write_command(
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    cmd: &DaemonCommand,
) -> anyhow::Result<()> {
    let mut encoded = serde_json::to_string(cmd)?;
    encoded.push('\n');
    writer.write_all(encoded.as_bytes()).await?;
    writer.flush().await?;
    Ok(())
}
