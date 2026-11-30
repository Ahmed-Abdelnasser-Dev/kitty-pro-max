use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::Context;
use tony_core::ToolResolver;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

/// Available terminal shell runtime discovered on the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellOption {
    pub id: String,
    pub name: String,
    pub program: String,
    pub args: Vec<String>,
    pub is_default: bool,
}

/// Parameters for launching an embedded PTY process inside a **Pane**.
#[derive(Debug, Clone)]
pub struct PtySpawnConfig {
    pub pane_id: String,
    pub cwd: Option<PathBuf>,
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cols: u16,
    pub rows: u16,
}

/// Asynchronous output or lifecycle event emitted by a live PTY session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PtyEvent {
    Output { pane_id: String, data: Vec<u8> },
    Exited { pane_id: String, code: Option<u32> },
}

/// Discovers installed shells on Linux/macOS/Windows via `ToolResolver`.
#[must_use]
pub fn detect_available_shells(resolver: &dyn ToolResolver) -> Vec<ShellOption> {
    let default_cmd = resolver.resolve_env_command("SHELL", &[]);
    let default_path = default_cmd.as_ref().and_then(|v| v.first()).cloned();
    let default_basename = default_path
        .as_deref()
        .and_then(|p| Path::new(p).file_name())
        .and_then(|s| s.to_str())
        .map(str::to_lowercase);

    #[cfg(windows)]
    let candidates: &[(&str, &str, &[&str])] = &[
        ("pwsh", "PowerShell 7", &["-NoLogo"]),
        ("powershell", "Windows PowerShell", &["-NoLogo"]),
        ("cmd", "Command Prompt", &[]),
        ("bash", "Git Bash", &["--login"]),
    ];

    #[cfg(not(windows))]
    let candidates: &[(&str, &str, &[&str])] = &[
        ("zsh", "Zsh", &["-l"]),
        ("bash", "Bash", &["-l"]),
        ("fish", "Fish", &["-l"]),
        ("pwsh", "PowerShell", &["-NoLogo"]),
        ("sh", "POSIX sh", &[]),
    ];

    let mut out = Vec::new();
    for (id, name, args) in candidates {
        let Some(bin) = resolver.resolve_binary(&[id]) else {
            continue;
        };
        let is_default = match default_basename.as_deref() {
            Some(def) => def == *id || def.trim_end_matches(".exe") == *id,
            None => is_fallback_default(id, &out),
        };
        out.push(ShellOption {
            id: (*id).to_string(),
            name: (*name).to_string(),
            program: bin.display().to_string(),
            args: args.iter().map(|s| (*s).to_string()).collect(),
            is_default,
        });
    }

    if let Some(def_path) = default_path
        && !out.iter().any(|s| s.is_default)
    {
        let id = Path::new(&def_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("shell")
            .to_string();
        out.insert(
            0,
            ShellOption {
                name: id.clone(),
                id,
                program: def_path,
                args: Vec::new(),
                is_default: true,
            },
        );
    }

    out
}

/// Picks the default shell when `SHELL` is unset: the first candidate found.
/// On Windows Git Bash is listed but never chosen implicitly, so a bare
/// `bash.exe` does not outrank Command Prompt (order: pwsh, powershell, cmd).
#[cfg(windows)]
fn is_fallback_default(id: &str, found: &[ShellOption]) -> bool {
    id != "bash" && !found.iter().any(|s| s.is_default)
}

#[cfg(not(windows))]
fn is_fallback_default(_id: &str, found: &[ShellOption]) -> bool {
    found.is_empty()
}

const MAX_BACKLOG_BYTES: usize = 128 * 1024;

struct ActivePty {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
    pid: Option<u32>,
}

/// Thread-safe registry owning live `portable-pty` sessions keyed by `pane_id`.
#[derive(Clone)]
pub struct PtyRegistry {
    tx: mpsc::UnboundedSender<PtyEvent>,
    sessions: Arc<Mutex<HashMap<String, ActivePty>>>,
    backlogs: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl PtyRegistry {
    /// Creates an empty registry forwarding PTY output and exit events to `event_tx`.
    #[must_use]
    pub fn new(event_tx: mpsc::UnboundedSender<PtyEvent>) -> Self {
        Self {
            tx: event_tx,
            sessions: Arc::new(Mutex::new(HashMap::new())),
            backlogs: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Spawns a new PTY process for `config.pane_id`, replacing any previous session with that ID.
    pub fn spawn(&self, config: PtySpawnConfig) -> anyhow::Result<()> {
        let _ = self.close(&config.pane_id);
        {
            let mut backlogs = self.backlogs.lock().expect("pty backlogs lock");
            backlogs.insert(config.pane_id.clone(), Vec::new());
        }

        let pty_system = native_pty_system();
        let cols = config.cols.max(20);
        let rows = config.rows.max(5);
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .context("opening pseudo-terminal")?;

        let mut cmd = CommandBuilder::new(&config.program);
        for arg in &config.args {
            cmd.arg(arg);
        }
        if let Some(cwd) = &config.cwd
            && cwd.is_dir()
        {
            cmd.cwd(cwd);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        for (k, v) in &config.env {
            cmd.env(k, v);
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .with_context(|| format!("spawning `{}` inside PTY", config.program))?;
        drop(pair.slave);

        let pid = child.process_id();
        let mut reader = pair
            .master
            .try_clone_reader()
            .context("cloning PTY reader")?;
        let writer = pair
            .master
            .take_writer()
            .context("taking PTY writer")?;

        {
            let mut map = self.sessions.lock().expect("pty registry lock");
            map.insert(
                config.pane_id.clone(),
                ActivePty {
                    master: pair.master,
                    writer,
                    child,
                    pid,
                },
            );
        }

        let pane_id = config.pane_id;
        let tx = self.tx.clone();
        let sessions = Arc::clone(&self.sessions);
        let backlogs = Arc::clone(&self.backlogs);
        let exit_slot: Arc<Mutex<Option<u32>>> = Arc::new(Mutex::new(None));

        #[cfg(windows)]
        spawn_conpty_exit_watcher(
            pane_id.clone(),
            pid,
            Arc::clone(&sessions),
            Arc::clone(&exit_slot),
        )?;

        std::thread::Builder::new()
            .name(format!("pty-reader-{pane_id}"))
            .spawn(move || {
                let mut buf = [0u8; 4096];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let chunk = &buf[..n];
                            {
                                let mut map = backlogs.lock().expect("pty backlogs lock");
                                let entry = map.entry(pane_id.clone()).or_default();
                                append_capped_backlog(entry, chunk, MAX_BACKLOG_BYTES);
                            }
                            let _ = tx.send(PtyEvent::Output {
                                pane_id: pane_id.clone(),
                                data: chunk.to_vec(),
                            });
                        }
                    }
                }

                let recorded_exit = exit_slot.lock().expect("pty exit slot lock").take();
                let exit_code = recorded_exit.or_else(|| {
                    let mut map = sessions.lock().expect("pty registry lock");
                    map.remove(&pane_id).and_then(|mut active| {
                        active
                            .child
                            .try_wait()
                            .ok()
                            .flatten()
                            .map(|status| status.exit_code())
                            .or_else(|| active.child.wait().ok().map(|status| status.exit_code()))
                    })
                });
                let _ = tx.send(PtyEvent::Exited {
                    pane_id,
                    code: exit_code,
                });
            })
            .context("spawning PTY reader thread")?;

        Ok(())
    }

    /// Writes raw input bytes to the PTY associated with `pane_id`.
    pub fn write(&self, pane_id: &str, data: &[u8]) -> anyhow::Result<()> {
        let mut map = self.sessions.lock().expect("pty registry lock");
        let Some(active) = map.get_mut(pane_id) else {
            anyhow::bail!("no active PTY for pane '{pane_id}'");
        };
        active.writer.write_all(data)?;
        active.writer.flush()?;
        Ok(())
    }

    /// Resizes the PTY grid for `pane_id`.
    pub fn resize(&self, pane_id: &str, cols: u16, rows: u16) -> anyhow::Result<()> {
        let map = self.sessions.lock().expect("pty registry lock");
        let Some(active) = map.get(pane_id) else {
            anyhow::bail!("no active PTY for pane '{pane_id}'");
        };
        active.master.resize(PtySize {
            rows: rows.max(5),
            cols: cols.max(20),
            pixel_width: 0,
            pixel_height: 0,
        })?;
        Ok(())
    }

    /// Returns buffered output emitted so far for `pane_id` (bounded to `MAX_BACKLOG_BYTES`).
    #[must_use]
    pub fn backlog(&self, pane_id: &str) -> Vec<u8> {
        let map = self.backlogs.lock().expect("pty backlogs lock");
        map.get(pane_id).cloned().unwrap_or_default()
    }

    /// Terminates and removes the PTY session for `pane_id`.
    pub fn close(&self, pane_id: &str) -> bool {
        let removed = {
            let mut map = self.sessions.lock().expect("pty registry lock");
            map.remove(pane_id)
        };
        {
            let mut backlogs = self.backlogs.lock().expect("pty backlogs lock");
            backlogs.remove(pane_id);
        }
        if let Some(mut active) = removed {
            let _ = active.child.kill();
            let _ = active.child.wait();
            true
        } else {
            false
        }
    }

    /// Returns `true` when `pane_id` still has an active running PTY process.
    #[must_use]
    pub fn is_running(&self, pane_id: &str) -> bool {
        let mut map = self.sessions.lock().expect("pty registry lock");
        let Some(active) = map.get_mut(pane_id) else {
            return false;
        };
        matches!(active.child.try_wait(), Ok(None))
    }

    /// Returns `true` when the PTY has an active foreground child process (e.g., build or AI CLI).
    #[must_use]
    pub fn has_active_child(&self, pane_id: &str) -> bool {
        let mut map = self.sessions.lock().expect("pty registry lock");
        let Some(active) = map.get_mut(pane_id) else {
            return false;
        };
        if !matches!(active.child.try_wait(), Ok(None)) {
            return false;
        }
        #[cfg(target_os = "linux")]
        if let Some(pid) = active.pid {
            return linux_pid_has_children(pid);
        }
        #[cfg(windows)]
        if let Some(pid) = active.pid {
            return windows_pid_has_children(pid);
        }
        true
    }
}

/// `true` when some process other than ConPTY's own helper (`conhost.exe` / `OpenConsole.exe`)
/// has `pid` as its parent.
#[cfg(windows)]
fn windows_pid_has_children(pid: u32) -> bool {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

    let Ok(mut system) = System::new() else {
        // Cannot inspect processes: stay on the safe side and ask for confirmation.
        return true;
    };
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let parent = Pid::from_u32(pid);
    system.processes().values().any(|p| {
        p.parent() == Some(parent) && !is_conpty_helper(&p.name().to_string_lossy())
    })
}

#[cfg(windows)]
fn is_conpty_helper(name: &str) -> bool {
    name.eq_ignore_ascii_case("conhost.exe") || name.eq_ignore_ascii_case("openconsole.exe")
}

#[cfg(target_os = "linux")]
fn linux_pid_has_children(pid: u32) -> bool {
    let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) else {
        return false;
    };
    for entry in tasks.flatten() {
        let children_path = entry.path().join("children");
        if let Ok(raw) = std::fs::read_to_string(children_path)
            && !raw.trim().is_empty()
        {
            return true;
        }
    }
    false
}

/// ConPTY keeps its output pipe open after the child exits until the pseudo console is closed,
/// so the reader thread never sees EOF on its own. This watcher notices the child exit, gives
/// pending output a moment to drain, then drops the session (closing the pseudo console) so the
/// reader reaches EOF and emits `PtyEvent::Exited`.
#[cfg(windows)]
fn spawn_conpty_exit_watcher(
    pane_id: String,
    pid: Option<u32>,
    sessions: Arc<Mutex<HashMap<String, ActivePty>>>,
    exit_slot: Arc<Mutex<Option<u32>>>,
) -> anyhow::Result<()> {
    use std::time::Duration;

    std::thread::Builder::new()
        .name(format!("pty-exit-watch-{pane_id}"))
        .spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(100));
                let mut map = sessions.lock().expect("pty registry lock");
                let Some(active) = map.get_mut(&pane_id) else {
                    return;
                };
                if active.pid != pid {
                    return;
                }
                let Ok(Some(status)) = active.child.try_wait() else {
                    continue;
                };
                *exit_slot.lock().expect("pty exit slot lock") = Some(status.exit_code());
                drop(map);
                std::thread::sleep(Duration::from_millis(300));
                let removed = {
                    let mut map = sessions.lock().expect("pty registry lock");
                    match map.get(&pane_id) {
                        Some(active) if active.pid == pid => map.remove(&pane_id),
                        _ => None,
                    }
                };
                drop(removed);
                return;
            }
        })
        .context("spawning PTY exit watcher thread")?;
    Ok(())
}

fn append_capped_backlog(buf: &mut Vec<u8>, chunk: &[u8], limit: usize) {
    if chunk.len() >= limit {
        buf.clear();
        buf.extend_from_slice(&chunk[chunk.len() - limit..]);
        return;
    }
    let total = buf.len() + chunk.len();
    if total > limit {
        buf.drain(..total - limit);
    }
    buf.extend_from_slice(chunk);
}
