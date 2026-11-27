use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::Context;
use kpm_core::{KittyCliPort, KittyPort, SystemProcessRunner};

use crate::config::{RuntimePaths, RuntimeSession, prepare_runtime_session_with_socket};

/// Options controlling how **Tony The Cat** spawns its dedicated Kitty OS window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchOptions {
    pub directory: Option<PathBuf>,
    pub headless: bool,
    pub kitty_bin: String,
    pub socket_override: Option<PathBuf>,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            directory: None,
            headless: false,
            kitty_bin: "kitty".to_string(),
            socket_override: None,
        }
    }
}

/// Concrete Kitty process invocation plus generated runtime session paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    pub program: String,
    pub args: Vec<String>,
    pub session: RuntimeSession,
}

impl LaunchPlan {
    /// Formats the shell-equivalent command string for `--dry-run` output.
    #[must_use]
    pub fn display_command(&self) -> String {
        let mut parts = Vec::with_capacity(1 + self.args.len());
        parts.push(self.program.clone());
        parts.extend(self.args.iter().map(|a| {
            if a.contains(' ') {
                format!("{a:?}")
            } else {
                a.clone()
            }
        }));
        parts.join(" ")
    }

    /// Spawns Kitty as a child process using this launch plan.
    pub fn spawn(&self) -> anyhow::Result<Child> {
        Command::new(&self.program)
            .args(&self.args)
            .stdin(Stdio::null())
            .spawn()
            .with_context(|| format!("spawning `{}`", self.display_command()))
    }

    /// Replaces the current process with Kitty using `execvp` on Unix.
    #[cfg(unix)]
    pub fn exec(&self) -> anyhow::Error {
        use std::os::unix::process::CommandExt;
        let err = Command::new(&self.program).args(&self.args).exec();
        anyhow::Error::new(err).context(format!("exec `{}`", self.display_command()))
    }

    /// Waits until Kitty's remote-control socket responds to `kitty @ ls`.
    pub fn wait_for_socket(
        &self,
        timeout: Duration,
    ) -> anyhow::Result<KittyCliPort<SystemProcessRunner>> {
        let port = KittyCliPort::with_runner(
            &self.session.socket_path,
            self.program.clone(),
            SystemProcessRunner,
        );
        let deadline = Instant::now() + timeout;
        loop {
            if self.session.socket_path.exists() && port.ls().is_ok() {
                return Ok(port);
            }
            if Instant::now() >= deadline {
                anyhow::bail!(
                    "timed out waiting for kitty remote-control socket at {}",
                    self.session.socket_path.display()
                );
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

/// Prepares the layered runtime config and builds the Kitty launch command.
pub fn build_launch_plan(
    paths: &RuntimePaths,
    opts: &LaunchOptions,
) -> anyhow::Result<LaunchPlan> {
    let session = prepare_runtime_session_with_socket(paths, opts.socket_override.as_deref())?;

    let mut args = vec![
        "--app-id=tony-the-cat".to_string(),
        "--title=Tony The Cat".to_string(),
        "-c".to_string(),
        session.config_path.display().to_string(),
        format!("--listen-on=unix:{}", session.socket_path.display()),
    ];

    if opts.headless {
        args.push("--start-as=hidden".to_string());
    }
    if let Some(dir) = &opts.directory {
        args.push(format!("--directory={}", dir.display()));
    }

    Ok(LaunchPlan {
        program: opts.kitty_bin.clone(),
        args,
        session,
    })
}

/// Resolves a sibling helper binary next to the current executable, falling back to `PATH`.
#[must_use]
pub fn resolve_sibling_binary(name: &str) -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(name)
}

/// Builds CLI arguments for spawning `kpm-daemon` paired with this Kitty session.
#[must_use]
pub fn build_daemon_args(
    plan: &LaunchPlan,
    workspaces_config: Option<&Path>,
    ui_bin: Option<&Path>,
    default_dir: Option<&Path>,
) -> Vec<String> {
    let mut args = vec![
        "--socket".to_string(),
        plan.session.daemon_socket_path.display().to_string(),
        "--kitty-socket".to_string(),
        plan.session.socket_path.display().to_string(),
        "--kitty-bin".to_string(),
        plan.program.clone(),
    ];
    if let Some(cfg) = workspaces_config {
        args.push("--config".to_string());
        args.push(cfg.display().to_string());
    }
    if let Some(ui) = ui_bin {
        args.push("--ui-bin".to_string());
        args.push(ui.display().to_string());
    }
    if let Some(dir) = default_dir {
        args.push("--default-dir".to_string());
        args.push(dir.display().to_string());
    }
    args
}
