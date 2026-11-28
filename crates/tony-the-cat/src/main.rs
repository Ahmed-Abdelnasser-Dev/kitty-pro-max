use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use clap::{Parser, Subcommand};
use tony_the_cat::config::RuntimePaths;
use tony_the_cat::ctl::{CtlArgs, execute_ctl};
use tony_the_cat::desktop::{
    default_applications_dir, default_icons_dir, install_desktop_entry_with_icon,
    install_desktop_icon,
};
use tony_the_cat::launcher::{
    LaunchOptions, build_daemon_args, build_launch_plan, resolve_sibling_binary,
};

struct ChildGuard(Option<Child>);

impl ChildGuard {
    fn new(child: Child) -> Self {
        Self(Some(child))
    }

    fn wait(&mut self) -> std::io::Result<std::process::ExitStatus> {
        if let Some(mut child) = self.0.take() {
            child.wait()
        } else {
            unreachable!("child already consumed")
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "tony-the-cat",
    about = "Launch Tony The Cat, a Wave-inspired developer Cockpit on Kitty"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<CliSubcommand>,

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

    /// Override Icon name or path written into the `.desktop` entry.
    #[arg(long)]
    desktop_icon: Option<String>,

    /// Override `workspaces.toml` path passed to `kpm-daemon`.
    #[arg(long)]
    workspaces_config: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
enum CliSubcommand {
    /// Send a Cockpit control command to a running `kpm-daemon`.
    Ctl(CtlArgs),
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    if let Some(CliSubcommand::Ctl(args)) = cli.command {
        return execute_ctl(&args.socket, &args.command);
    }

    if cli.install_desktop {
        let target_dir = cli.desktop_dir.unwrap_or_else(default_applications_dir);
        let exec_cmd = match cli.desktop_exec {
            Some(exec) => exec,
            None => std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| "tony-the-cat".to_string()),
        };
        let icon_ref = match cli.desktop_icon {
            Some(icon) => icon,
            None => install_desktop_icon(&default_icons_dir())?
                .display()
                .to_string(),
        };
        let path = install_desktop_entry_with_icon(&target_dir, &exec_cmd, &icon_ref)?;
        println!(
            "Installed desktop entry at {} (icon: {})",
            path.display(),
            icon_ref
        );
        return Ok(());
    }

    let paths = RuntimePaths::from_env();
    let default_dir = cli.directory.clone();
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

    let mut kitty_child = ChildGuard::new(plan.spawn()?);
    let _port = plan.wait_for_socket(Duration::from_secs(10))?;

    let daemon_bin = resolve_sibling_binary("kpm-daemon");
    let ui_bin = resolve_sibling_binary("kpm-ui");
    let daemon_args = build_daemon_args(
        &plan,
        cli.workspaces_config.as_deref(),
        Some(&ui_bin),
        default_dir.as_deref(),
    );
    let _daemon_child = ChildGuard::new(
        Command::new(&daemon_bin)
            .args(&daemon_args)
            .stdin(Stdio::null())
            .spawn()?,
    );

    let status = kitty_child.wait()?;
    if !status.success() {
        anyhow::bail!("kitty exited with status {status}");
    }
    Ok(())
}
