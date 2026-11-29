use std::fs;
use std::path::{Path, PathBuf};

use tony_core::{GpuTelemetry, ProcessRunner, SystemProcessRunner};

/// Swappable GPU probe seam allowing vendor-neutral fallbacks and mocked tests.
pub trait GpuProbe: Send + Sync {
    fn probe_gpu(&self) -> GpuTelemetry;
}

/// Probes `nvidia-smi` first, falling back to `/sys/class/drm/card*/device/` and finally `Unavailable`.
#[derive(Debug)]
pub struct LinuxGpuProbe<R: ProcessRunner = SystemProcessRunner> {
    nvidia_smi_bin: String,
    drm_root: PathBuf,
    runner: R,
}

impl LinuxGpuProbe<SystemProcessRunner> {
    #[must_use]
    pub fn new() -> Self {
        Self::with_sources("nvidia-smi", "/sys/class/drm", SystemProcessRunner)
    }
}

impl Default for LinuxGpuProbe<SystemProcessRunner> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: ProcessRunner> LinuxGpuProbe<R> {
    #[must_use]
    pub fn with_sources(
        nvidia_smi_bin: impl Into<String>,
        drm_root: impl Into<PathBuf>,
        runner: R,
    ) -> Self {
        Self {
            nvidia_smi_bin: nvidia_smi_bin.into(),
            drm_root: drm_root.into(),
            runner,
        }
    }
}

impl<R: ProcessRunner> GpuProbe for LinuxGpuProbe<R> {
    fn probe_gpu(&self) -> GpuTelemetry {
        let args = vec![
            "--query-gpu=name,utilization.gpu,utilization.memory,memory.used,memory.total,temperature.gpu,power.draw".to_string(),
            "--format=csv,noheader,nounits".to_string(),
        ];
        if let Ok(output) = self.runner.run(&self.nvidia_smi_bin, &args)
            && output.status_code == Some(0)
            && let Some(gpu) = parse_nvidia_smi_csv(&output.stdout)
        {
            return gpu;
        }

        if let Some(gpu) = probe_drm_sysfs(&self.drm_root) {
            return gpu;
        }

        GpuTelemetry::Unavailable
    }
}

fn parse_optional_f32(raw: &str) -> Option<f32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('[') {
        return None;
    }
    trimmed.parse::<f32>().ok()
}

fn parse_optional_u64(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('[') {
        return None;
    }
    trimmed.parse::<u64>().ok()
}

fn parse_nvidia_smi_csv(stdout: &str) -> Option<GpuTelemetry> {
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let cols: Vec<&str> = trimmed.split(',').collect();
        if cols.len() < 7 {
            continue;
        }
        let name = cols[0].trim();
        if name.is_empty() {
            continue;
        }
        let util_percent = parse_optional_f32(cols[1]);
        let vram_used_mb = parse_optional_u64(cols[3]);
        let vram_total_mb = parse_optional_u64(cols[4]);
        let temp_c = parse_optional_f32(cols[5]);
        let power_watts = parse_optional_f32(cols[6]);

        return Some(GpuTelemetry::Available {
            name: name.to_string(),
            util_percent,
            vram_used_mb,
            vram_total_mb,
            temp_c,
            power_watts,
        });
    }
    None
}

fn read_trimmed_u64(path: &Path) -> Option<u64> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
}

fn vendor_label(device_dir: &Path) -> String {
    match fs::read_to_string(device_dir.join("vendor"))
        .ok()
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("0x1002") => "AMD GPU".to_string(),
        Some("0x8086") => "Intel GPU".to_string(),
        Some("0x10de") => "NVIDIA GPU".to_string(),
        _ => "DRM GPU".to_string(),
    }
}

fn is_drm_card_dir(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("card") else {
        return false;
    };
    !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit())
}

fn probe_drm_sysfs(drm_root: &Path) -> Option<GpuTelemetry> {
    let entries = fs::read_dir(drm_root).ok()?;
    let mut card_dirs: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let file_name = entry.file_name();
            let name = file_name.to_str()?;
            if is_drm_card_dir(name) {
                Some(entry.path().join("device"))
            } else {
                None
            }
        })
        .filter(|dev_dir| dev_dir.is_dir())
        .collect();
    card_dirs.sort();

    for device_dir in card_dirs {
        let util_percent = read_trimmed_u64(&device_dir.join("gpu_busy_percent"))
            .map(|pct| (pct as f32).clamp(0.0, 100.0));
        let vram_used_mb =
            read_trimmed_u64(&device_dir.join("mem_info_vram_used")).map(|b| b / (1024 * 1024));
        let vram_total_mb =
            read_trimmed_u64(&device_dir.join("mem_info_vram_total")).map(|b| b / (1024 * 1024));

        if util_percent.is_some() || vram_total_mb.is_some() {
            return Some(GpuTelemetry::Available {
                name: vendor_label(&device_dir),
                util_percent,
                vram_used_mb,
                vram_total_mb,
                temp_c: None,
                power_watts: None,
            });
        }
    }

    None
}
