use std::fs;
use std::path::PathBuf;

use clap::Parser;
use tony_the_cat::config::RuntimePaths;
use tony_the_cat::desktop::{default_applications_dir, install_desktop_entry};
use tony_the_cat::launcher::{LaunchOptions, build_launch_plan};

#[derive(Debug, Parser)]
#[command(
    name = "tony-the-cat",
    about = "Launch Tony The Cat, a Wave-inspired developer Cockpit on Kitty"
)]
struct Cli {
    /// Starting working directory for the initial Workspace pane.
    #[arg(short = 'd', long)]
    directory: Option<PathBuf>,

    /// Explicit Unix socket path for Kitty remote control.
    #[arg(long)]
    socket: Option<PathBuf>,

    /// Kitty executable path or name.
    #[arg(long, default_value = "kitty")]
    kitty_bin: String,

    /// Start Kitty without showing an OS window (`--start-as=hidden`).
    #[arg(long)]
    headless: bool,

    /// Generate the layered runtime config and print the Kitty command without launching.
    #[arg(long)]
    dry_run: bool,

    /// Generate the layered runtime config and print its contents without launching.
    #[arg(long)]
    print_config: bool,

    /// Install the Tony The Cat `.desktop` entry into XDG applications.
    #[arg(long)]
    install_desktop: bool,

    /// Override target applications directory when using `--install-desktop`.
    #[arg(long)]
    desktop_dir: Option<PathBuf>,

    /// Override Exec command written into the `.desktop` entry.
    #[arg(long)]
    desktop_exec: Option<String>,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    if cli.install_desktop {
        let target_dir = cli.desktop_dir.unwrap_or_else(default_applications_dir);
        let exec_cmd = match cli.desktop_exec {
            Some(exec) => exec,
            None => std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| "tony-the-cat".to_string()),
        };
        let path = install_desktop_entry(&target_dir, &exec_cmd)?;
        println!("Installed desktop entry at {}", path.display());
        return Ok(());
    }

    let paths = RuntimePaths::from_env();
    let plan = build_launch_plan(
        &paths,
        &LaunchOptions {
            directory: cli.directory,
            headless: cli.headless,
            kitty_bin: cli.kitty_bin,
            socket_override: cli.socket,
        },
    )?;

    if cli.print_config {
        let conf = fs::read_to_string(&plan.session.config_path)?;
        print!("{conf}");
        return Ok(());
    }

    if cli.dry_run {
        println!("{}", plan.display_command());
        return Ok(());
    }

    #[cfg(unix)]
    {
        Err(plan.exec())
    }
    #[cfg(not(unix))]
    {
        let mut child = plan.spawn()?;
        let status = child.wait()?;
        if !status.success() {
            anyhow::bail!("kitty exited with status {status}");
        }
        Ok(())
    }
}
