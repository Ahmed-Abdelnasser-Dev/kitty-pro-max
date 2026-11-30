use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use tony_core::{HostMetrics, ProcessMetrics, TelemetryProvider};

use crate::adapters::gpu::{GpuProbe, LinuxGpuProbe};

pub(crate) const TOP_PROCESS_LIMIT: usize = 12;
const PAGE_SIZE_BYTES: u64 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CpuJiffies {
    idle: u64,
    total: u64,
}

#[derive(Debug, Clone)]
struct RawProcSample {
    pid: u32,
    name: String,
    starttime: u64,
    total_ticks: u64,
    rss_bytes: u64,
}

#[derive(Debug, Default)]
struct ProcPrevSample {
    cpu: Option<CpuJiffies>,
    net: Option<(u64, u64, Instant)>,
    proc_ticks: HashMap<u32, (u64, u64)>,
}

/// Linux `/proc` + `GpuProbe` telemetry provider.
pub struct ProcTelemetryProvider {
    proc_root: PathBuf,
    gpu_probe: Box<dyn GpuProbe>,
    prev: Mutex<ProcPrevSample>,
}

impl std::fmt::Debug for ProcTelemetryProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProcTelemetryProvider")
            .field("proc_root", &self.proc_root)
            .finish()
    }
}

impl ProcTelemetryProvider {
    #[must_use]
    pub fn new() -> Self {
        Self::with_sources(PathBuf::from("/proc"), Box::new(LinuxGpuProbe::new()))
    }

    #[must_use]
    pub fn with_sources(proc_root: PathBuf, gpu_probe: Box<dyn GpuProbe>) -> Self {
        Self {
            proc_root,
            gpu_probe,
            prev: Mutex::new(ProcPrevSample::default()),
        }
    }

    /// Samples host metrics using `now` as the timestamp for delta rate calculations.
    #[must_use]
    pub fn sample_host_at(&self, now: Instant) -> HostMetrics {
        let stat_text = fs::read_to_string(self.proc_root.join("stat")).ok();
        let meminfo_text = fs::read_to_string(self.proc_root.join("meminfo")).ok();
        let net_text = fs::read_to_string(self.proc_root.join("net/dev")).ok();

        let curr_cpu = stat_text.as_deref().and_then(parse_proc_stat_cpu);
        let (ram_used_bytes, ram_total_bytes) = meminfo_text
            .as_deref()
            .and_then(parse_proc_meminfo)
            .unwrap_or((0, 0));
        let curr_net = net_text.as_deref().map(parse_proc_net_dev);
        let raw_procs = read_proc_samples(&self.proc_root);

        let mut prev = self.prev.lock().expect("proc telemetry mutex");

        let (cpu_percent, d_total_cpu) = match (prev.cpu, curr_cpu) {
            (Some(old), Some(new)) => {
                let d_total = new.total.saturating_sub(old.total);
                (
                    compute_cpu_percent(old, new),
                    (d_total > 0).then_some(d_total),
                )
            }
            _ => (None, None),
        };
        if let Some(new_cpu) = curr_cpu {
            prev.cpu = Some(new_cpu);
        }

        let (net_rx_bytes_per_sec, net_tx_bytes_per_sec) = match (prev.net, curr_net) {
            (Some((old_rx, old_tx, old_at)), Some((new_rx, new_tx))) => {
                let dt = now.saturating_duration_since(old_at).as_secs_f64();
                if dt > 0.0 {
                    let rx_rate = (new_rx.saturating_sub(old_rx) as f64 / dt).round() as u64;
                    let tx_rate = (new_tx.saturating_sub(old_tx) as f64 / dt).round() as u64;
                    (rx_rate, tx_rate)
                } else {
                    (0, 0)
                }
            }
            _ => (0, 0),
        };
        if let Some((new_rx, new_tx)) = curr_net {
            prev.net = Some((new_rx, new_tx, now));
        }

        let top_processes = compute_top_processes(raw_procs, &mut prev.proc_ticks, d_total_cpu);

        drop(prev);

        let gpu = self.gpu_probe.probe_gpu();

        HostMetrics {
            cpu_percent,
            ram_used_bytes,
            ram_total_bytes,
            gpu,
            net_rx_bytes_per_sec,
            net_tx_bytes_per_sec,
            top_processes,
        }
    }
}

impl Default for ProcTelemetryProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetryProvider for ProcTelemetryProvider {
    fn sample_host(&self) -> HostMetrics {
        self.sample_host_at(Instant::now())
    }
}

fn parse_proc_stat_cpu(contents: &str) -> Option<CpuJiffies> {
    let cpu_line = contents.lines().find(|line| line.starts_with("cpu "))?;
    let fields: Vec<u64> = cpu_line
        .split_whitespace()
        .skip(1)
        .filter_map(|s| s.parse::<u64>().ok())
        .collect();
    if fields.len() < 4 {
        return None;
    }

    let user = fields[0];
    let nice = fields[1];
    let system = fields[2];
    let idle = fields[3];
    let iowait = fields.get(4).copied().unwrap_or(0);
    let irq = fields.get(5).copied().unwrap_or(0);
    let softirq = fields.get(6).copied().unwrap_or(0);
    let steal = fields.get(7).copied().unwrap_or(0);

    // `guest` and `guest_nice` are already accounted for inside `user` and `nice` on Linux.
    let idle_ticks = idle.saturating_add(iowait);
    let total_ticks = user
        .saturating_add(nice)
        .saturating_add(system)
        .saturating_add(idle_ticks)
        .saturating_add(irq)
        .saturating_add(softirq)
        .saturating_add(steal);

    Some(CpuJiffies {
        idle: idle_ticks,
        total: total_ticks,
    })
}

fn compute_cpu_percent(prev: CpuJiffies, curr: CpuJiffies) -> Option<f32> {
    let d_total = curr.total.saturating_sub(prev.total);
    if d_total == 0 {
        return None;
    }
    let d_idle = curr.idle.saturating_sub(prev.idle).min(d_total);
    let pct = 100.0 * (1.0 - (d_idle as f64 / d_total as f64));
    Some(pct.clamp(0.0, 100.0) as f32)
}

fn parse_proc_meminfo(contents: &str) -> Option<(u64, u64)> {
    let mut mem_total_kb = None;
    let mut mem_available_kb = None;
    let mut mem_free_kb = None;
    let mut buffers_kb = 0u64;
    let mut cached_kb = 0u64;

    for line in contents.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let Some(val) = rest
            .split_whitespace()
            .next()
            .and_then(|v| v.parse::<u64>().ok())
        else {
            continue;
        };

        match key {
            "MemTotal" => mem_total_kb = Some(val),
            "MemAvailable" => mem_available_kb = Some(val),
            "MemFree" => mem_free_kb = Some(val),
            "Buffers" => buffers_kb = val,
            "Cached" => cached_kb = val,
            _ => {}
        }
    }

    let total_kb = mem_total_kb?;
    let used_kb = if let Some(avail_kb) = mem_available_kb {
        total_kb.saturating_sub(avail_kb)
    } else if let Some(free_kb) = mem_free_kb {
        total_kb.saturating_sub(free_kb.saturating_add(buffers_kb).saturating_add(cached_kb))
    } else {
        0
    };

    Some((used_kb.saturating_mul(1024), total_kb.saturating_mul(1024)))
}

fn is_ignored_net_interface(iface: &str) -> bool {
    iface == "lo"
        || iface.starts_with("docker")
        || iface.starts_with("br-")
        || iface.starts_with("veth")
}

fn parse_proc_net_dev(contents: &str) -> (u64, u64) {
    let mut total_rx = 0u64;
    let mut total_tx = 0u64;

    for line in contents.lines().skip(2) {
        let Some((raw_iface, stats)) = line.split_once(':') else {
            continue;
        };
        let iface = raw_iface.trim();
        if is_ignored_net_interface(iface) {
            continue;
        }
        let cols: Vec<u64> = stats
            .split_whitespace()
            .filter_map(|v| v.parse::<u64>().ok())
            .collect();
        if cols.len() >= 9 {
            total_rx = total_rx.saturating_add(cols[0]);
            total_tx = total_tx.saturating_add(cols[8]);
        }
    }

    (total_rx, total_tx)
}

fn read_proc_samples(proc_root: &Path) -> Vec<RawProcSample> {
    let Ok(entries) = fs::read_dir(proc_root) else {
        return Vec::new();
    };

    let mut samples = Vec::new();
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(pid_str) = file_name.to_str() else {
            continue;
        };
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };

        let proc_dir = entry.path();
        let Ok(stat_text) = fs::read_to_string(proc_dir.join("stat")) else {
            continue;
        };
        let Some((stat_comm, total_ticks, starttime, stat_rss_pages)) =
            parse_pid_stat(&stat_text)
        else {
            continue;
        };

        let rss_pages = fs::read_to_string(proc_dir.join("statm"))
            .ok()
            .and_then(|s| parse_pid_statm_rss_pages(&s))
            .unwrap_or(stat_rss_pages);

        let name = fs::read_to_string(proc_dir.join("comm"))
            .ok()
            .map(|c| c.trim_end_matches(['\r', '\n']).to_string())
            .filter(|c| !c.is_empty())
            .unwrap_or(stat_comm);

        samples.push(RawProcSample {
            pid,
            name,
            starttime,
            total_ticks,
            rss_bytes: rss_pages.saturating_mul(PAGE_SIZE_BYTES),
        });
    }
    samples
}

fn parse_pid_stat(contents: &str) -> Option<(String, u64, u64, u64)> {
    // Field 2 `(comm)` can contain spaces and `)` so split on the first `(` and last `)`.
    let open = contents.find('(')?;
    let close = contents.rfind(')')?;
    if close <= open {
        return None;
    }
    let comm = contents[open + 1..close].to_string();
    let tail = &contents[close + 1..];
    let fields: Vec<&str> = tail.split_whitespace().collect();
    if fields.len() < 22 {
        return None;
    }

    let utime = fields[11].parse::<u64>().ok()?;
    let stime = fields[12].parse::<u64>().ok()?;
    let starttime = fields[19].parse::<u64>().ok()?;
    let rss_pages = fields[21].parse::<u64>().ok().unwrap_or(0);
    Some((comm, utime.saturating_add(stime), starttime, rss_pages))
}

fn parse_pid_statm_rss_pages(contents: &str) -> Option<u64> {
    contents
        .split_whitespace()
        .nth(1)
        .and_then(|v| v.parse::<u64>().ok())
}

fn compute_top_processes(
    raw_procs: Vec<RawProcSample>,
    prev_ticks: &mut HashMap<u32, (u64, u64)>,
    d_total_cpu: Option<u64>,
) -> Vec<ProcessMetrics> {
    let mut next_ticks = HashMap::with_capacity(raw_procs.len());
    let mut metrics = Vec::with_capacity(raw_procs.len());

    for sample in raw_procs {
        let cpu_percent = match (prev_ticks.get(&sample.pid), d_total_cpu) {
            (Some(&(prev_start, prev_proc_ticks)), Some(d_total))
                if prev_start == sample.starttime && d_total > 0 =>
            {
                let d_proc = sample.total_ticks.saturating_sub(prev_proc_ticks);
                ((d_proc as f64 / d_total as f64) * 100.0).clamp(0.0, 100.0) as f32
            }
            _ => 0.0,
        };

        next_ticks.insert(sample.pid, (sample.starttime, sample.total_ticks));
        metrics.push(ProcessMetrics {
            pid: sample.pid,
            name: sample.name,
            cpu_percent,
            rss_bytes: sample.rss_bytes,
        });
    }

    *prev_ticks = next_ticks;

    metrics.sort_by(|a, b| {
        b.cpu_percent
            .total_cmp(&a.cpu_percent)
            .then_with(|| b.rss_bytes.cmp(&a.rss_bytes))
            .then_with(|| a.pid.cmp(&b.pid))
    });
    metrics.truncate(TOP_PROCESS_LIMIT);
    metrics
}
