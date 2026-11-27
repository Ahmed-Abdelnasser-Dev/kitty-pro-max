use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use clap::Parser;
use kpm_core::{DockEdge, DockSize, KittyCliPort, LaunchDockRequest, SystemProcessRunner};
use kpm_daemon::adapters::LinuxHostAdapters;
use kpm_daemon::daemon::{DaemonConfig, DaemonEngine};
use kpm_daemon::folders::default_seed_roots;
use kpm_daemon::persistence::default_workspaces_config_path;
use kpm_daemon::server::DaemonServer;

#[derive(Debug, Parser)]
#[command(name = "kpm-daemon", about = "Tony The Cat workspace and Kitty state daemon")]
struct Cli {
    /// Path to the daemon's own Unix domain socket.
    #[arg(long)]
    socket: PathBuf,

    /// Path to Kitty's remote-control Unix socket (`--listen-on`).
    #[arg(long)]
    kitty_socket: PathBuf,

    /// Kitty executable name or path.
    #[arg(long, default_value = "kitty")]
    kitty_bin: String,

    /// Override `workspaces.toml` config path.
    #[arg(long)]
    config: Option<PathBuf>,

    /// Default Workspace root directory when bootstrapping with no saved workspaces.
    #[arg(long)]
    default_dir: Option<PathBuf>,

    /// Seed folder roots for `+ New workspace` discovery (repeatable).
    #[arg(long = "seed-root")]
    seed_roots: Vec<PathBuf>,

    /// Pre-registered chrome `os-window-dock` window IDs to exclude from pane lists.
    #[arg(long = "chrome-window-id")]
    chrome_window_ids: Vec<u64>,

    /// Optional `kpm-ui` binary path; if provided, launches the left Workspace Rail dock automatically.
    #[arg(long)]
    ui_bin: Option<PathBuf>,

    /// Width (in terminal cells) of the left Workspace Rail dock.
    #[arg(long, default_value_t = 26)]
    rail_width: u16,

    /// Host and container telemetry polling interval in milliseconds.
    #[arg(long, default_value_t = 2000)]
    telemetry_interval_ms: u64,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let home_dir = dirs::home_dir();
    let seed_roots = if cli.seed_roots.is_empty() {
        default_seed_roots(home_dir.as_deref())
    } else {
        cli.seed_roots
    };

    let config = DaemonConfig {
        workspaces_config_path: cli
            .config
            .unwrap_or_else(|| default_workspaces_config_path(None)),
        seed_roots,
        home_dir,
        default_workspace_dir: cli.default_dir,
        chrome_window_ids: cli.chrome_window_ids,
    };

    let kitty = KittyCliPort::with_runner(&cli.kitty_socket, cli.kitty_bin, SystemProcessRunner);
    let mut engine = DaemonEngine::bootstrap(kitty, config)?;
    engine.set_ui_launch(cli.ui_bin.clone(), Some(cli.socket.clone()));
    let adapters = Arc::new(LinuxHostAdapters::new());
    engine.poll_telemetry(adapters.as_ref());

    if let Some(ui_bin) = cli.ui_bin {
        engine.launch_dock(&LaunchDockRequest {
            edge: DockEdge::Left,
            size: DockSize::Cells(cli.rail_width),
            skip_focus: true,
            title: Some("rail".into()),
            cwd: None,
            command: vec![
                ui_bin.display().to_string(),
                "--role".into(),
                "rail".into(),
                "--socket".into(),
                cli.socket.display().to_string(),
            ],
            env: vec![],
        })?;

        engine.launch_dock(&LaunchDockRequest {
            edge: DockEdge::Bottom,
            size: DockSize::Cells(1),
            skip_focus: true,
            title: Some("dock".into()),
            cwd: None,
            command: vec![
                ui_bin.display().to_string(),
                "--role".into(),
                "dock".into(),
                "--socket".into(),
                cli.socket.display().to_string(),
            ],
            env: vec![],
        })?;
    }

    let interval = Duration::from_millis(cli.telemetry_interval_ms.max(100));
    let server = DaemonServer::bind(&cli.socket, Arc::new(Mutex::new(engine)))?
        .with_telemetry(adapters, interval);

    tokio::select! {
        res = server.serve() => res?,
        _ = tokio::signal::ctrl_c() => {}
    }

    Ok(())
}
