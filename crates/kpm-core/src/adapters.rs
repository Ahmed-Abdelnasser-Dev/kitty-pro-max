use std::sync::Mutex;

use thiserror::Error;

use crate::telemetry::{DockerTelemetry, HostMetrics, TelemetrySnapshot};

/// Errors returned by host or container **Adapters**.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AdapterError {
    #[error("adapter unavailable: {0}")]
    Unavailable(String),
    #[error("container '{0}' was not found")]
    NotFound(String),
    #[error("invalid adapter argument: {0}")]
    InvalidInput(String),
    #[error("adapter command `{command}` failed (exit={code:?}): {stderr}")]
    CommandFailed {
        command: String,
        code: Option<i32>,
        stderr: String,
    },
}

/// Recorded container lifecycle operation for `FakeHostAdapters` assertions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerAction {
    Start,
    Stop,
}

/// Swappable host telemetry provider (CPU, RAM, network, GPU, and optional top processes).
pub trait TelemetryProvider: Send + Sync {
    fn sample_host(&self) -> HostMetrics;
}

/// Swappable container runtime provider (Docker, Podman, etc.).
pub trait ContainerProvider: Send + Sync {
    fn sample_containers(&self) -> DockerTelemetry;
    fn start_container(&self, id_or_name: &str) -> Result<(), AdapterError>;
    fn stop_container(&self, id_or_name: &str) -> Result<(), AdapterError>;
}

/// Combined **Adapter** seam polled by `kpm-daemon` for live host and container telemetry.
pub trait HostAdapters: Send + Sync {
    fn sample_telemetry(&self) -> TelemetrySnapshot;
    fn start_container(&self, id_or_name: &str) -> Result<(), AdapterError>;
    fn stop_container(&self, id_or_name: &str) -> Result<(), AdapterError>;
}

/// Combines any `TelemetryProvider` and `ContainerProvider` into a `HostAdapters` bundle.
#[derive(Debug)]
pub struct CompositeHostAdapters<T: TelemetryProvider, C: ContainerProvider> {
    telemetry: T,
    containers: C,
}

impl<T: TelemetryProvider, C: ContainerProvider> CompositeHostAdapters<T, C> {
    #[must_use]
    pub fn new(telemetry: T, containers: C) -> Self {
        Self {
            telemetry,
            containers,
        }
    }
}

impl<T: TelemetryProvider, C: ContainerProvider> HostAdapters for CompositeHostAdapters<T, C> {
    fn sample_telemetry(&self) -> TelemetrySnapshot {
        let host = self.telemetry.sample_host();
        let docker = self.containers.sample_containers();
        TelemetrySnapshot {
            cpu_percent: host.cpu_percent,
            ram_used_bytes: host.ram_used_bytes,
            ram_total_bytes: host.ram_total_bytes,
            gpu: host.gpu,
            net_rx_bytes_per_sec: host.net_rx_bytes_per_sec,
            net_tx_bytes_per_sec: host.net_tx_bytes_per_sec,
            docker,
            top_processes: host.top_processes,
        }
    }

    fn start_container(&self, id_or_name: &str) -> Result<(), AdapterError> {
        self.containers.start_container(id_or_name)
    }

    fn stop_container(&self, id_or_name: &str) -> Result<(), AdapterError> {
        self.containers.stop_container(id_or_name)
    }
}

/// Deterministic in-memory `HostAdapters` fake for daemon and UI tests.
#[derive(Debug, Default)]
pub struct FakeHostAdapters {
    snapshot: Mutex<TelemetrySnapshot>,
    actions: Mutex<Vec<(ContainerAction, String)>>,
}

impl FakeHostAdapters {
    #[must_use]
    pub fn new(snapshot: TelemetrySnapshot) -> Self {
        Self {
            snapshot: Mutex::new(snapshot),
            actions: Mutex::new(Vec::new()),
        }
    }

    pub fn set_telemetry(&self, snapshot: TelemetrySnapshot) {
        *self.snapshot.lock().expect("fake host adapters mutex") = snapshot;
    }

    /// Returns all recorded container start/stop requests in call order.
    #[must_use]
    pub fn recorded_container_actions(&self) -> Vec<(ContainerAction, String)> {
        self.actions
            .lock()
            .expect("fake host adapter actions mutex")
            .clone()
    }

    fn apply_container_action(
        &self,
        action: ContainerAction,
        id_or_name: &str,
    ) -> Result<(), AdapterError> {
        let target = id_or_name.trim();
        if target.is_empty() {
            return Err(AdapterError::InvalidInput(
                "container id or name cannot be empty".into(),
            ));
        }

        let mut snap = self.snapshot.lock().expect("fake host adapters mutex");
        match &mut snap.docker {
            DockerTelemetry::Off => Err(AdapterError::Unavailable("docker daemon is off".into())),
            DockerTelemetry::Running {
                running_count,
                total_count,
                containers,
            } => {
                let Some(container) = containers
                    .iter_mut()
                    .find(|c| c.id == target || c.name == target)
                else {
                    return Err(AdapterError::NotFound(target.to_string()));
                };

                match action {
                    ContainerAction::Start => {
                        container.state = "running".into();
                        container.status = "Up just now".into();
                    }
                    ContainerAction::Stop => {
                        container.state = "exited".into();
                        container.status = "Exited (0) just now".into();
                    }
                }
                *running_count = containers
                    .iter()
                    .filter(|c| c.state.eq_ignore_ascii_case("running"))
                    .count();
                *total_count = containers.len();
                self.actions
                    .lock()
                    .expect("fake host adapter actions mutex")
                    .push((action, target.to_string()));
                Ok(())
            }
        }
    }
}

impl HostAdapters for FakeHostAdapters {
    fn sample_telemetry(&self) -> TelemetrySnapshot {
        self.snapshot
            .lock()
            .expect("fake host adapters mutex")
            .clone()
    }

    fn start_container(&self, id_or_name: &str) -> Result<(), AdapterError> {
        self.apply_container_action(ContainerAction::Start, id_or_name)
    }

    fn stop_container(&self, id_or_name: &str) -> Result<(), AdapterError> {
        self.apply_container_action(ContainerAction::Stop, id_or_name)
    }
}
