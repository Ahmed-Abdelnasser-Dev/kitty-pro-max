use std::path::PathBuf;

use clap::{Parser, ValueEnum};
use kpm_ui::client::{run_dock, run_rail};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum UiRole {
    Rail,
    Dock,
}

#[derive(Debug, Parser)]
#[command(name = "kpm-ui", about = "Thin Ratatui UI pane client for Tony The Cat")]
struct Cli {
    /// UI pane role to render.
    #[arg(long, value_enum, default_value_t = UiRole::Rail)]
    role: UiRole,

    /// Path to `kpm-daemon`'s Unix domain socket.
    #[arg(long)]
    socket: PathBuf,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.role {
        UiRole::Rail => run_rail(&cli.socket).await,
        UiRole::Dock => run_dock(&cli.socket).await,
    }
}
