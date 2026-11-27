use std::path::PathBuf;

use clap::{Parser, ValueEnum};
use kpm_ui::client::{
    run_dock_with_theme, run_rail_with_theme, run_resources_with_theme, run_topbar_with_theme,
};
use kpm_ui::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum UiRole {
    Rail,
    Topbar,
    Dock,
    Resources,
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

    /// Use ASCII fallback glyphs instead of Unicode/Nerd Font icons.
    #[arg(long)]
    ascii: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let mut theme = Theme::from_env();
    if cli.ascii {
        theme = theme.with_ascii(true);
    }
    match cli.role {
        UiRole::Rail => run_rail_with_theme(&cli.socket, theme).await,
        UiRole::Topbar => run_topbar_with_theme(&cli.socket, theme).await,
        UiRole::Dock => run_dock_with_theme(&cli.socket, theme).await,
        UiRole::Resources => run_resources_with_theme(&cli.socket, theme).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_topbar_role_cli_flag() {
        let cli = Cli::try_parse_from([
            "kpm-ui",
            "--role",
            "topbar",
            "--socket",
            "/tmp/kpm-daemon.sock",
        ])
        .expect("parse --role topbar");
        assert_eq!(cli.role, UiRole::Topbar);
        assert_eq!(cli.socket, PathBuf::from("/tmp/kpm-daemon.sock"));
    }
}
