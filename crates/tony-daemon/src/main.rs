#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::sync::{Arc, Mutex};
#[cfg(unix)]
use std::time::Duration;

#[cfg(unix)]
use clap::Parser;
#[cfg(unix)]
use tony_core::{KittyCliPort, SystemProcessRunner};
#[cfg(unix)]
use tony_daemon::adapters::LinuxHostAdapters;
#[cfg(unix)]
use tony_daemon::daemon::{DaemonConfig, DaemonEngine};
#[cfg(unix)]
use tony_daemon::folders::default_seed_roots;
#[cfg(unix)]
use tony_daemon::persistence::default_workspaces_config_path;

#[cfg(unix)]
#[derive(Debug, Parser)]
#[command(name = "tony-daemon", about = "Tony The Cat workspace and Kitty state daemon")]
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

    /// Optional `tony-ui` binary path; if provided, launches the Cockpit chrome docks (rail, topbar, dock).
    #[arg(long)]
    ui_bin: Option<PathBuf>,

    /// Width (in terminal cells) of the left Workspace Rail dock.
    #[arg(long, default_value_t = 26)]
    rail_width: u16,

    /// Host and container telemetry polling interval in milliseconds.
    #[arg(long, default_value_t = 2000)]
    telemetry_interval_ms: u64,
}

#[cfg(unix)]
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    use tony_daemon::server::DaemonServer;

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
        ui_bin: cli.ui_bin.clone(),
        daemon_socket: Some(cli.socket.clone()),
    };

    let kitty = KittyCliPort::with_runner(&cli.kitty_socket, cli.kitty_bin, SystemProcessRunner);
    let mut engine = DaemonEngine::bootstrap(kitty, config)?;
    let adapters = Arc::new(LinuxHostAdapters::new());
    engine.poll_telemetry(adapters.as_ref());

    if let Some(ui_bin) = cli.ui_bin {
        engine.launch_startup_docks(&ui_bin, &cli.socket, cli.rail_width)?;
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

#[cfg(not(unix))]
fn main() {
    eprintln!("tony-daemon server mode requires a Unix platform");
    std::process::exit(2);
}
