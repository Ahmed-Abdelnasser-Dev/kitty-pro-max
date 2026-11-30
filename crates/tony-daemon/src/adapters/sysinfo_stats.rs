use std::sync::Mutex;
use std::time::Instant;

use sysinfo::{
    MINIMUM_CPU_UPDATE_INTERVAL, Networks, ProcessRefreshKind, ProcessesToUpdate, System,
};
use tony_core::{HostMetrics, ProcessMetrics, TelemetryProvider};

use crate::adapters::gpu::{GpuProbe, LinuxGpuProbe};
use crate::adapters::proc_stats::TOP_PROCESS_LIMIT;

/// Mutable sampling state: the `sysinfo` handles plus the previous-sample baselines
/// needed to turn cumulative counters into rates.
struct SysinfoState {
    system: Option<System>,
    networks: Option<Networks>,
    /// When CPU counters were last refreshed; `None` until the first sample.
    last_cpu_refresh: Option<Instant>,
    /// Cumulative (rx, tx) byte totals and when they were read.
    last_net: Option<(u64, u64, Instant)>,
    cpu_percent: Option<f32>,
    top_processes: Vec<ProcessMetrics>,
}

/// Windows `sysinfo` + `GpuProbe` telemetry provider.
pub struct SysinfoTelemetryProvider {
    gpu_probe: Box<dyn GpuProbe>,
    state: Mutex<SysinfoState>,
}

impl std::fmt::Debug for SysinfoTelemetryProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SysinfoTelemetryProvider")
            .finish_non_exhaustive()
    }
}

impl SysinfoTelemetryProvider {
    #[must_use]
    pub fn new() -> Self {
        Self::with_gpu_probe(Box::new(LinuxGpuProbe::new()))
    }

    #[must_use]
    pub fn with_gpu_probe(gpu_probe: Box<dyn GpuProbe>) -> Self {
        Self {
            gpu_probe,
            state: Mutex::new(SysinfoState {
                system: System::new().ok(),
                networks: Networks::new().ok(),
                last_cpu_refresh: None,
                last_net: None,
                cpu_percent: None,
                top_processes: Vec::new(),
            }),
        }
    }

    fn sample_host_at(&self, now: Instant) -> HostMetrics {
        let mut guard = self.state.lock().expect("sysinfo telemetry mutex");
        let state = &mut *guard;

        let (mut ram_used_bytes, mut ram_total_bytes) = (0, 0);
        if let Some(system) = state.system.as_mut() {
            system.refresh_memory();
            ram_total_bytes = system.total_memory();
            ram_used_bytes = system.used_memory().min(ram_total_bytes);

            // CPU counters are deltas: refresh only once the minimum interval has passed,
            // otherwise keep reporting the previous reading.
            let due = state
                .last_cpu_refresh
                .is_none_or(|at| now.saturating_duration_since(at) >= MINIMUM_CPU_UPDATE_INTERVAL);
            if due {
                let had_baseline = state.last_cpu_refresh.is_some();
                system.refresh_cpu_usage();
                system.refresh_processes_specifics(
                    ProcessesToUpdate::All,
                    true,
                    ProcessRefreshKind::nothing().with_cpu().with_memory(),
                );
                state.last_cpu_refresh = Some(now);
                if had_baseline {
                    state.cpu_percent = Some(system.global_cpu_usage().clamp(0.0, 100.0));
                    state.top_processes = collect_top_processes(system);
                }
            }
        }

        let (net_rx_bytes_per_sec, net_tx_bytes_per_sec) = match state.networks.as_mut() {
            Some(networks) => {
                networks.refresh(true);
                let rx: u64 = networks.values().map(|n| n.total_received()).sum();
                let tx: u64 = networks.values().map(|n| n.total_transmitted()).sum();
                let rates = match state.last_net {
                    Some((old_rx, old_tx, old_at)) => {
                        let dt = now.saturating_duration_since(old_at).as_secs_f64();
                        if dt > 0.0 {
                            (
                                (rx.saturating_sub(old_rx) as f64 / dt).round() as u64,
                                (tx.saturating_sub(old_tx) as f64 / dt).round() as u64,
                            )
                        } else {
                            (0, 0)
                        }
                    }
                    None => (0, 0),
                };
                state.last_net = Some((rx, tx, now));
                rates
            }
            None => (0, 0),
        };

        let cpu_percent = state.cpu_percent;
        let top_processes = state.top_processes.clone();
        // Release the lock before probing the GPU, which may spawn `nvidia-smi`.
        drop(guard);

        HostMetrics {
            cpu_percent,
            ram_used_bytes,
            ram_total_bytes,
            gpu: self.gpu_probe.probe_gpu(),
            net_rx_bytes_per_sec,
            net_tx_bytes_per_sec,
            top_processes,
        }
    }
}

impl Default for SysinfoTelemetryProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetryProvider for SysinfoTelemetryProvider {
    fn sample_host(&self) -> HostMetrics {
        self.sample_host_at(Instant::now())
    }
}

/// Top processes by CPU (then RSS, then pid). `sysinfo` reports per-process CPU as a
/// share of one core, so it is divided by the core count to match the machine-wide
/// percentage the Linux provider reports. Pid 0 (System Idle Process) is not a real
/// process and would otherwise dominate the list.
fn collect_top_processes(system: &System) -> Vec<ProcessMetrics> {
    let cores = system.cpus().len().max(1) as f32;
    let mut metrics: Vec<ProcessMetrics> = system
        .processes()
        .iter()
        .filter(|(pid, _)| pid.as_u32() != 0)
        .map(|(pid, process)| ProcessMetrics {
            pid: pid.as_u32(),
            name: process.name().to_string_lossy().into_owned(),
            cpu_percent: (process.cpu_usage() / cores).clamp(0.0, 100.0),
            rss_bytes: process.memory(),
        })
        .collect();
    metrics.sort_by(|a, b| {
        b.cpu_percent
            .total_cmp(&a.cpu_percent)
            .then_with(|| b.rss_bytes.cmp(&a.rss_bytes))
            .then_with(|| a.pid.cmp(&b.pid))
    });
    metrics.truncate(TOP_PROCESS_LIMIT);
    metrics
}
