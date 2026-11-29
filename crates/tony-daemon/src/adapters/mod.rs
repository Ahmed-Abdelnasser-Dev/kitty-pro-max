pub mod docker;
pub mod gpu;
pub mod proc_stats;

pub use docker::DockerCliAdapter;
pub use gpu::{GpuProbe, LinuxGpuProbe};
pub use proc_stats::ProcTelemetryProvider;

use tony_core::{AdapterError, CompositeHostAdapters, HostAdapters, TelemetrySnapshot};

/// Production Linux **Adapter** bundle combining `/proc` + GPU telemetry and Docker CLI status.
#[derive(Debug)]
pub struct LinuxHostAdapters {
    inner: CompositeHostAdapters<ProcTelemetryProvider, DockerCliAdapter>,
}

impl LinuxHostAdapters {
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: CompositeHostAdapters::new(
                ProcTelemetryProvider::new(),
                DockerCliAdapter::new(),
            ),
        }
    }
}

impl Default for LinuxHostAdapters {
    fn default() -> Self {
        Self::new()
    }
}

impl HostAdapters for LinuxHostAdapters {
    fn sample_telemetry(&self) -> TelemetrySnapshot {
        self.inner.sample_telemetry()
    }

    fn start_container(&self, id_or_name: &str) -> Result<(), AdapterError> {
        self.inner.start_container(id_or_name)
    }

    fn stop_container(&self, id_or_name: &str) -> Result<(), AdapterError> {
        self.inner.stop_container(id_or_name)
    }
}
