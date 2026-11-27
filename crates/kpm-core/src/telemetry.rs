use serde::{Deserialize, Serialize};

/// Live host + container telemetry snapshot attached to `CockpitSnapshot`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct TelemetrySnapshot {
    pub cpu_percent: Option<f32>,
    pub ram_used_bytes: u64,
    pub ram_total_bytes: u64,
    pub gpu: GpuTelemetry,
    pub net_rx_bytes_per_sec: u64,
    pub net_tx_bytes_per_sec: u64,
    pub docker: DockerTelemetry,
    #[serde(default)]
    pub top_processes: Vec<ProcessMetrics>,
}

/// Host system metrics excluding container runtime status.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HostMetrics {
    pub cpu_percent: Option<f32>,
    pub ram_used_bytes: u64,
    pub ram_total_bytes: u64,
    pub gpu: GpuTelemetry,
    pub net_rx_bytes_per_sec: u64,
    pub net_tx_bytes_per_sec: u64,
    pub top_processes: Vec<ProcessMetrics>,
}

/// Vendor-neutral GPU telemetry state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum GpuTelemetry {
    Available {
        name: String,
        util_percent: Option<f32>,
        vram_used_mb: Option<u64>,
        vram_total_mb: Option<u64>,
        #[serde(default)]
        temp_c: Option<f32>,
        #[serde(default)]
        power_watts: Option<f32>,
    },
    #[default]
    Unavailable,
}

/// Container runtime status summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum DockerTelemetry {
    Running {
        running_count: usize,
        total_count: usize,
        #[serde(default)]
        containers: Vec<ContainerSummary>,
    },
    #[default]
    Off,
}

/// Summary of an individual container reported by the container runtime adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerSummary {
    pub id: String,
    pub name: String,
    pub image: String,
    pub state: String,
    pub status: String,
}

/// Per-process resource sample for the Resources detail pane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessMetrics {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub rss_bytes: u64,
}
