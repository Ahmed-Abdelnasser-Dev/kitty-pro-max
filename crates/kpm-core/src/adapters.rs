use std::sync::Mutex;

use crate::telemetry::{DockerTelemetry, HostMetrics, TelemetrySnapshot};

/// Swappable host telemetry provider (CPU, RAM, network, GPU, and optional top processes).
pub trait TelemetryProvider: Send + Sync {
    fn sample_host(&self) -> HostMetrics;
}

/// Swappable container runtime provider (Docker, Podman, etc.).
pub trait ContainerProvider: Send + Sync {
    fn sample_containers(&self) -> DockerTelemetry;
}

/// Combined **Adapter** seam polled by `kpm-daemon` for live host and container telemetry.
pub trait HostAdapters: Send + Sync {
    fn sample_telemetry(&self) -> TelemetrySnapshot;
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
}

/// Deterministic in-memory `HostAdapters` fake for daemon and UI tests.
#[derive(Debug, Default)]
pub struct FakeHostAdapters {
    snapshot: Mutex<TelemetrySnapshot>,
}

impl FakeHostAdapters {
    #[must_use]
    pub fn new(snapshot: TelemetrySnapshot) -> Self {
        Self {
            snapshot: Mutex::new(snapshot),
        }
    }

    pub fn set_telemetry(&self, snapshot: TelemetrySnapshot) {
        *self.snapshot.lock().expect("fake host adapters mutex") = snapshot;
    }
}

impl HostAdapters for FakeHostAdapters {
    fn sample_telemetry(&self) -> TelemetrySnapshot {
        self.snapshot
            .lock()
            .expect("fake host adapters mutex")
            .clone()
    }
}
