use std::fmt;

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

/// Lifecycle state of an individual container reported by the container runtime adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerState {
    Running,
    Exited,
    Paused,
    Created,
    Dead,
    #[serde(untagged)]
    Other(String),
}

impl ContainerState {
    /// Parses a raw state string from Docker/Podman into a typed `ContainerState`.
    #[must_use]
    pub fn from_raw(raw: &str) -> Self {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("running") {
            Self::Running
        } else if trimmed.eq_ignore_ascii_case("exited") {
            Self::Exited
        } else if trimmed.eq_ignore_ascii_case("paused") {
            Self::Paused
        } else if trimmed.eq_ignore_ascii_case("created") {
            Self::Created
        } else if trimmed.eq_ignore_ascii_case("dead") {
            Self::Dead
        } else {
            Self::Other(trimmed.to_string())
        }
    }

    /// Returns `true` when the container is in the `Running` state.
    #[must_use]
    pub const fn is_running(&self) -> bool {
        matches!(self, Self::Running)
    }

    /// Returns the lowercase canonical string representation of this state.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Running => "running",
            Self::Exited => "exited",
            Self::Paused => "paused",
            Self::Created => "created",
            Self::Dead => "dead",
            Self::Other(s) => s.as_str(),
        }
    }
}

impl fmt::Display for ContainerState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Summary of an individual container reported by the container runtime adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerSummary {
    pub id: String,
    pub name: String,
    pub image: String,
    pub state: ContainerState,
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
