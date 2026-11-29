use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Context;
use tony_core::{CockpitSnapshot, DaemonCommand, DaemonResponse, HostAdapters, KittyPort};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::broadcast;

use crate::daemon::DaemonEngine;

struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Local Unix domain socket server exposing `DaemonEngine` snapshots and commands.
pub struct DaemonServer<K: KittyPort + 'static> {
    listener: UnixListener,
    socket_path: PathBuf,
    engine: Arc<Mutex<DaemonEngine<K>>>,
    tx: broadcast::Sender<CockpitSnapshot>,
    telemetry: Option<(Arc<dyn HostAdapters>, Duration)>,
}

impl<K: KittyPort + 'static> DaemonServer<K> {
    /// Binds a Unix domain socket at `socket_path`, replacing any stale socket file.
    pub fn bind(
        socket_path: impl AsRef<Path>,
        engine: Arc<Mutex<DaemonEngine<K>>>,
    ) -> anyhow::Result<Self> {
        let socket_path = socket_path.as_ref().to_path_buf();
        if let Some(parent) = socket_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .with_context(|| format!("creating socket parent {}", parent.display()))?;
        }
        if socket_path.exists() {
            let _ = fs::remove_file(&socket_path);
        }

        let listener = UnixListener::bind(&socket_path)
            .with_context(|| format!("binding daemon socket {}", socket_path.display()))?;
        let (tx, _) = broadcast::channel(64);

        Ok(Self {
            listener,
            socket_path,
            engine,
            tx,
            telemetry: None,
        })
    }

    /// Configures periodic background polling of `adapters` at `interval`.
    #[must_use]
    pub fn with_telemetry(mut self, adapters: Arc<dyn HostAdapters>, interval: Duration) -> Self {
        self.telemetry = Some((adapters, interval));
        self
    }

    /// Returns the bound Unix socket path.
    #[must_use]
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Serves incoming client connections until the task is aborted or shutdown is requested.
    pub async fn serve(self) -> anyhow::Result<()> {
        let adapters_for_clients = self.telemetry.as_ref().map(|(a, _)| Arc::clone(a));
        let _poller = self.telemetry.map(|(adapters, interval)| {
            let interval = interval.max(Duration::from_millis(10));
            let has_initial = self
                .engine
                .lock()
                .expect("daemon engine mutex")
                .snapshot()
                .telemetry
                .is_some();
            let engine = Arc::clone(&self.engine);
            let tx = self.tx.clone();
            AbortOnDrop(tokio::spawn(async move {
                let start = if has_initial {
                    tokio::time::Instant::now() + interval
                } else {
                    tokio::time::Instant::now()
                };
                let mut ticker = tokio::time::interval_at(start, interval);
                ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                loop {
                    ticker.tick().await;
                    let adapters_clone = Arc::clone(&adapters);
                    let Ok(telemetry) =
                        tokio::task::spawn_blocking(move || adapters_clone.sample_telemetry())
                            .await
                    else {
                        break;
                    };
                    let snap = {
                        let mut guard = engine.lock().expect("daemon engine mutex");
                        guard.set_telemetry(telemetry);
                        guard.snapshot()
                    };
                    let _ = tx.send(snap);
                }
            }))
        });

        loop {
            let (stream, _) = self.listener.accept().await?;
            let engine = Arc::clone(&self.engine);
            let tx = self.tx.clone();
            let adapters = adapters_for_clients.clone();
            tokio::spawn(async move {
                let _ = handle_client(stream, engine, tx, adapters).await;
            });
        }
    }
}

async fn handle_client<K: KittyPort + 'static>(
    stream: UnixStream,
    engine: Arc<Mutex<DaemonEngine<K>>>,
    tx: broadcast::Sender<CockpitSnapshot>,
    adapters: Option<Arc<dyn HostAdapters>>,
) -> anyhow::Result<()> {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();
    let mut sub_rx: Option<broadcast::Receiver<CockpitSnapshot>> = None;

    loop {
        line.clear();
        tokio::select! {
            read_res = reader.read_line(&mut line) => {
                let bytes = read_res?;
                if bytes == 0 {
                    break;
                }
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }

                let cmd: DaemonCommand = match serde_json::from_str(trimmed) {
                    Ok(cmd) => cmd,
                    Err(err) => {
                        write_response(&mut write_half, &DaemonResponse::Error {
                            message: format!("invalid command json: {err}"),
                        }).await?;
                        continue;
                    }
                };

                let is_subscribe = matches!(cmd, DaemonCommand::Subscribe);
                if is_subscribe && sub_rx.is_none() {
                    sub_rx = Some(tx.subscribe());
                }

                let (response, maybe_snapshot) = match cmd {
                    DaemonCommand::StartContainer { container } => {
                        run_container_command(&engine, adapters.as_ref(), true, container).await?
                    }
                    DaemonCommand::StopContainer { container } => {
                        run_container_command(&engine, adapters.as_ref(), false, container).await?
                    }
                    other_cmd => {
                        let engine_clone = Arc::clone(&engine);
                        let (outcome, snap) = tokio::task::spawn_blocking(move || {
                            let mut guard = engine_clone.lock().expect("daemon engine mutex");
                            let outcome = guard.handle_command(other_cmd);
                            let snap = if outcome.mutated {
                                Some(guard.snapshot())
                            } else {
                                None
                            };
                            (outcome, snap)
                        })
                        .await?;
                        (outcome.response, snap)
                    }
                };

                write_response(&mut write_half, &response).await?;

                if let Some(snap) = maybe_snapshot {
                    let _ = tx.send(snap);
                }
            }
            Ok(snap) = async {
                match sub_rx.as_mut() {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            } => {
                write_response(&mut write_half, &DaemonResponse::Snapshot(snap)).await?;
            }
        }
    }

    Ok(())
}

async fn run_container_command<K: KittyPort + 'static>(
    engine: &Arc<Mutex<DaemonEngine<K>>>,
    adapters: Option<&Arc<dyn HostAdapters>>,
    start: bool,
    container: String,
) -> anyhow::Result<(DaemonResponse, Option<CockpitSnapshot>)> {
    let Some(adapters) = adapters else {
        return Ok((
            DaemonResponse::Error {
                message: "container adapters unavailable".into(),
            },
            None,
        ));
    };

    let adapters_clone = Arc::clone(adapters);
    let engine_clone = Arc::clone(engine);
    let result = tokio::task::spawn_blocking(move || {
        let op_res = if start {
            adapters_clone.start_container(&container)
        } else {
            adapters_clone.stop_container(&container)
        };
        match op_res {
            Ok(()) => {
                let telemetry = adapters_clone.sample_telemetry();
                let mut guard = engine_clone.lock().expect("daemon engine mutex");
                guard.set_telemetry(telemetry);
                let snap = guard.snapshot();
                (DaemonResponse::Ok, Some(snap))
            }
            Err(err) => (
                DaemonResponse::Error {
                    message: err.to_string(),
                },
                None,
            ),
        }
    })
    .await?;

    Ok(result)
}

async fn write_response(
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    resp: &DaemonResponse,
) -> anyhow::Result<()> {
    let mut encoded = serde_json::to_string(resp)?;
    encoded.push('\n');
    writer.write_all(encoded.as_bytes()).await?;
    writer.flush().await?;
    Ok(())
}
