use std::collections::VecDeque;
use std::fs;
use std::io;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use kpm_core::{
    CommandOutput, ContainerProvider, DockerTelemetry, GpuTelemetry, HostAdapters, ProcessRunner,
};
use kpm_daemon::adapters::{
    DockerCliAdapter, GpuProbe, LinuxGpuProbe, LinuxHostAdapters, ProcTelemetryProvider,
};
use tempfile::TempDir;

struct ScriptedRunner {
    responses: Mutex<VecDeque<Result<CommandOutput, io::Error>>>,
}

impl ScriptedRunner {
    fn from_results(items: Vec<Result<CommandOutput, io::Error>>) -> Self {
        Self {
            responses: Mutex::new(VecDeque::from(items)),
        }
    }
}

impl ProcessRunner for ScriptedRunner {
    fn run(&self, _program: &str, _args: &[String]) -> Result<CommandOutput, io::Error> {
        self.responses
            .lock()
            .expect("runner mutex")
            .pop_front()
            .expect("scripted response available")
    }
}

#[test]
fn proc_telemetry_provider_computes_cpu_delta_meminfo_and_filtered_net_rates() {
    let temp = TempDir::new().expect("tempdir");
    let proc_dir = temp.path();

    fs::write(
        proc_dir.join("stat"),
        "cpu  100 0 50 850 0 0 0 0 0 0\ncpu0 50 0 25 425 0 0 0 0 0 0\n",
    )
    .expect("write stat 1");
    fs::write(
        proc_dir.join("meminfo"),
        "MemTotal:       32636808 kB\nMemFree:        19688240 kB\nMemAvailable:   27830936 kB\nBuffers:          639192 kB\nCached:          7351976 kB\n",
    )
    .expect("write meminfo 1");
    fs::write(
        proc_dir.join("net_dev"),
        "Inter-|   Receive                                                |  Transmit\n face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed\n",
    )
    .ok();
    fs::create_dir_all(proc_dir.join("net")).expect("mkdir net");
    fs::write(
        proc_dir.join("net/dev"),
        concat!(
            "Inter-|   Receive                                                |  Transmit\n",
            " face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed\n",
            "    lo: 100000 100 0 0 0 0 0 0 100000 100 0 0 0 0 0 0\n",
            "enp8s0:      0   0 0 0 0 0 0 0      0   0 0 0 0 0 0 0\n",
            " wlan0:   1000  10 0 0 0 0 0 0    500   5 0 0 0 0 0 0\n",
            "docker0:   500   5 0 0 0 0 0 0    500   5 0 0 0 0 0 0\n",
            "br-7f4538ebf5a1: 200 2 0 0 0 0 0 0 200 2 0 0 0 0 0 0\n",
            "veth2b22090: 300 3 0 0 0 0 0 0 300 3 0 0 0 0 0 0\n",
        ),
    )
    .expect("write net/dev 1");

    let no_gpu = LinuxGpuProbe::with_sources(
        "missing-nvidia-smi",
        temp.path().join("no_drm"),
        ScriptedRunner::from_results(vec![
            Err(io::Error::new(io::ErrorKind::NotFound, "missing")),
            Err(io::Error::new(io::ErrorKind::NotFound, "missing")),
        ]),
    );

    let provider = ProcTelemetryProvider::with_sources(proc_dir.to_path_buf(), Box::new(no_gpu));
    let t0 = Instant::now();
    let first = provider.sample_host_at(t0);

    // First sample has no prior CPU/net baseline yet.
    assert_eq!(first.cpu_percent, None);
    assert_eq!(first.ram_total_bytes, 32_636_808 * 1024);
    assert_eq!(first.ram_used_bytes, (32_636_808 - 27_830_936) * 1024);
    assert_eq!(first.net_rx_bytes_per_sec, 0);
    assert_eq!(first.net_tx_bytes_per_sec, 0);
    assert_eq!(first.gpu, GpuTelemetry::Unavailable);

    // Update /proc fixtures for second sample +2s later.
    // CPU: +50 user, +25 system, +175 idle -> busy 75 / total 250 = 30.0%.
    fs::write(
        proc_dir.join("stat"),
        "cpu  150 0 75 1025 0 0 0 0 0 0\n",
    )
    .expect("write stat 2");
    // Meminfo fallback without MemAvailable.
    fs::write(
        proc_dir.join("meminfo"),
        "MemTotal:       10000 kB\nMemFree:         2000 kB\nBuffers:          500 kB\nCached:          1500 kB\n",
    )
    .expect("write meminfo 2");
    // Net: lo/docker0/br-*/veth* jump heavily and must be ignored; wlan0 +2000 rx / +1000 tx over 2s -> 1000 / 500 B/s.
    fs::write(
        proc_dir.join("net/dev"),
        concat!(
            "Inter-|   Receive                                                |  Transmit\n",
            " face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed\n",
            "    lo: 999999 100 0 0 0 0 0 0 999999 100 0 0 0 0 0 0\n",
            "enp8s0:      0   0 0 0 0 0 0 0      0   0 0 0 0 0 0 0\n",
            " wlan0:   3000  20 0 0 0 0 0 0   1500  15 0 0 0 0 0 0\n",
            "docker0: 88888  50 0 0 0 0 0 0  88888  50 0 0 0 0 0 0\n",
            "br-7f4538ebf5a1: 77777 20 0 0 0 0 0 0 77777 20 0 0 0 0 0 0\n",
            "veth2b22090: 66666 30 0 0 0 0 0 0 66666 30 0 0 0 0 0 0\n",
        ),
    )
    .expect("write net/dev 2");

    let second = provider.sample_host_at(t0 + Duration::from_secs(2));
    let cpu = second.cpu_percent.expect("cpu delta on second sample");
    assert!((cpu - 30.0).abs() < 0.01, "expected 30.0%, got {cpu}");
    assert_eq!(second.ram_total_bytes, 10_000 * 1024);
    assert_eq!(second.ram_used_bytes, 6_000 * 1024);
    assert_eq!(second.net_rx_bytes_per_sec, 1_000);
    assert_eq!(second.net_tx_bytes_per_sec, 500);
}

#[test]
fn gpu_probe_uses_nvidia_smi_then_falls_back_to_drm_sysfs_and_degrades_quietly() {
    let temp = TempDir::new().expect("tempdir");
    let drm_root = temp.path().join("drm");
    let card0_dev = drm_root.join("card0/device");
    fs::create_dir_all(&card0_dev).expect("mkdir card0/device");
    fs::write(card0_dev.join("vendor"), "0x1002\n").expect("write vendor");
    fs::write(card0_dev.join("gpu_busy_percent"), "42\n").expect("write busy");
    fs::write(
        card0_dev.join("mem_info_vram_used"),
        format!("{}\n", 2048u64 * 1024 * 1024),
    )
    .expect("write vram used");
    fs::write(
        card0_dev.join("mem_info_vram_total"),
        format!("{}\n", 8192u64 * 1024 * 1024),
    )
    .expect("write vram total");

    // 1. nvidia-smi available and succeeds.
    let nvidia_probe = LinuxGpuProbe::with_sources(
        "nvidia-smi",
        &drm_root,
        ScriptedRunner::from_results(vec![Ok(CommandOutput {
            status_code: Some(0),
            stdout: "NVIDIA GeForce RTX 4060 Laptop GPU, 25, 30, 620, 8188, 36.72, 3.82\n".into(),
            stderr: String::new(),
        })]),
    );
    assert_eq!(
        nvidia_probe.probe_gpu(),
        GpuTelemetry::Available {
            name: "NVIDIA GeForce RTX 4060 Laptop GPU".into(),
            util_percent: Some(25.0),
            vram_used_mb: Some(620),
            vram_total_mb: Some(8188),
            temp_c: Some(36.72),
            power_watts: Some(3.82),
        }
    );

    // 2. nvidia-smi fails/missing -> falls back to AMD DRM/sysfs.
    let drm_probe = LinuxGpuProbe::with_sources(
        "nvidia-smi",
        &drm_root,
        ScriptedRunner::from_results(vec![Err(io::Error::new(
            io::ErrorKind::NotFound,
            "not found",
        ))]),
    );
    assert_eq!(
        drm_probe.probe_gpu(),
        GpuTelemetry::Available {
            name: "AMD GPU".into(),
            util_percent: Some(42.0),
            vram_used_mb: Some(2048),
            vram_total_mb: Some(8192),
            temp_c: None,
            power_watts: None,
        }
    );

    // 3. nvidia-smi fails AND no DRM metrics exist -> degrades quietly to Unavailable.
    let empty_drm = temp.path().join("empty_drm");
    fs::create_dir_all(empty_drm.join("card1/device")).expect("mkdir card1/device");
    fs::write(empty_drm.join("card1/device/vendor"), "0x10de\n").expect("write vendor");
    let unavailable_probe = LinuxGpuProbe::with_sources(
        "nvidia-smi",
        &empty_drm,
        ScriptedRunner::from_results(vec![Ok(CommandOutput {
            status_code: Some(1),
            stdout: String::new(),
            stderr: "NVIDIA-SMI has failed".into(),
        })]),
    );
    assert_eq!(unavailable_probe.probe_gpu(), GpuTelemetry::Unavailable);
}

#[test]
fn docker_adapter_counts_running_containers_and_degrades_to_off_when_stopped_or_missing() {
    let running_adapter = DockerCliAdapter::with_runner(
        "docker",
        ScriptedRunner::from_results(vec![Ok(CommandOutput {
            status_code: Some(0),
            stdout: concat!(
                "e7d3769b7853\twp_nginx\tnginx:alpine\trunning\tUp 2 hours\n",
                "956a66a69034\twp_php\twordpress:php8.3-fpm\trunning\tUp 2 hours\n",
                "1234567890ab\tredis_cache\tredis:7\texited\tExited (0) 3 days ago\n",
            )
            .into(),
            stderr: String::new(),
        })]),
    );

    match running_adapter.sample_containers() {
        DockerTelemetry::Running {
            running_count,
            total_count,
            containers,
        } => {
            assert_eq!(running_count, 2);
            assert_eq!(total_count, 3);
            assert_eq!(containers.len(), 3);
            assert_eq!(containers[0].name, "wp_nginx");
            assert_eq!(containers[2].state, "exited");
        }
        DockerTelemetry::Off => panic!("expected DockerTelemetry::Running"),
    }

    let stopped_adapter = DockerCliAdapter::with_runner(
        "docker",
        ScriptedRunner::from_results(vec![Ok(CommandOutput {
            status_code: Some(1),
            stdout: String::new(),
            stderr: "Cannot connect to the Docker daemon".into(),
        })]),
    );
    assert_eq!(stopped_adapter.sample_containers(), DockerTelemetry::Off);

    let missing_adapter = DockerCliAdapter::with_runner(
        "docker",
        ScriptedRunner::from_results(vec![Err(io::Error::new(
            io::ErrorKind::NotFound,
            "docker not found",
        ))]),
    );
    assert_eq!(missing_adapter.sample_containers(), DockerTelemetry::Off);
}

#[test]
fn linux_host_adapters_samples_real_proc_meminfo_without_panicking() {
    let adapters = LinuxHostAdapters::new();
    let snap = adapters.sample_telemetry();
    assert!(snap.ram_total_bytes > 0, "expected nonzero host RAM total");
    assert!(snap.ram_used_bytes <= snap.ram_total_bytes);
}
