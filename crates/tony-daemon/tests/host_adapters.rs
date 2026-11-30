use std::collections::VecDeque;
use std::fs;
use std::io;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use std::sync::Arc;

use tony_core::{
    AdapterError, CommandOutput, ContainerProvider, ContainerState, DockerTelemetry,
    FakeToolResolver, GpuTelemetry, ProcessRunner,
};
#[cfg(target_os = "linux")]
use tony_core::HostAdapters;
use tony_daemon::adapters::{
    DockerCliAdapter, GpuProbe, LinuxGpuProbe, ProcTelemetryProvider,
};
#[cfg(target_os = "linux")]
use tony_daemon::adapters::LinuxHostAdapters;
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
            assert_eq!(containers[2].state, ContainerState::Exited);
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
fn docker_adapter_starts_and_stops_containers_and_handles_errors_gracefully() {
    use std::sync::Arc;

    type RecordedCalls = Arc<Mutex<Vec<(String, Vec<String>)>>>;

    struct RecordingRunner {
        calls: RecordedCalls,
        responses: Mutex<VecDeque<Result<CommandOutput, io::Error>>>,
    }

    impl ProcessRunner for RecordingRunner {
        fn run(&self, program: &str, args: &[String]) -> Result<CommandOutput, io::Error> {
            self.calls
                .lock()
                .expect("calls")
                .push((program.to_string(), args.to_vec()));
            self.responses
                .lock()
                .expect("responses")
                .pop_front()
                .expect("response")
        }
    }

    let calls = Arc::new(Mutex::new(Vec::new()));
    let runner = RecordingRunner {
        calls: Arc::clone(&calls),
        responses: Mutex::new(VecDeque::from(vec![
            Ok(CommandOutput {
                status_code: Some(0),
                stdout: "wp_nginx\n".into(),
                stderr: String::new(),
            }),
            Ok(CommandOutput {
                status_code: Some(0),
                stdout: "wp_nginx\n".into(),
                stderr: String::new(),
            }),
            Ok(CommandOutput {
                status_code: Some(1),
                stdout: String::new(),
                stderr: "No such container: ghost".into(),
            }),
            Err(io::Error::new(io::ErrorKind::NotFound, "docker missing")),
        ])),
    };

    let adapter = DockerCliAdapter::with_runner("docker", runner);
    adapter.start_container("wp_nginx").expect("start container");
    adapter.stop_container("wp_nginx").expect("stop container");

    let failed = adapter.start_container("ghost").unwrap_err();
    assert!(
        matches!(failed, AdapterError::CommandFailed { code: Some(1), .. }),
        "expected CommandFailed, got {failed:?}"
    );
    let unavailable = adapter.stop_container("wp_nginx").unwrap_err();
    assert!(
        matches!(unavailable, AdapterError::Unavailable(_)),
        "expected Unavailable, got {unavailable:?}"
    );
    assert!(matches!(
        adapter.start_container("   "),
        Err(AdapterError::InvalidInput(_))
    ));

    let recorded = calls.lock().expect("calls").clone();
    assert_eq!(
        recorded[0],
        ("docker".to_string(), vec!["start".into(), "wp_nginx".into()])
    );
    assert_eq!(
        recorded[1],
        ("docker".to_string(), vec!["stop".into(), "wp_nginx".into()])
    );
}

#[test]
fn proc_telemetry_provider_samples_top_processes_with_tricky_names_and_vanished_pids() {
    let temp = TempDir::new().expect("tempdir");
    let proc_dir = temp.path();

    fs::write(proc_dir.join("stat"), "cpu  1000 0 500 8500 0 0 0 0 0 0\n").expect("stat 1");

    // Helper closure to create a /proc/<pid> entry with stat, statm, comm.
    let write_proc = |pid: u32, stat_comm: &str, comm_file: &str, ticks: u64, rss_pages: u64| {
        let dir = proc_dir.join(pid.to_string());
        fs::create_dir_all(&dir).expect("mkdir pid");
        // Fields after (comm): state(0) .. utime(11) stime(12) .. starttime(19) .. rss(21)
        let mut tail = vec!["0"; 22];
        tail[0] = "S";
        let utime_str = ticks.to_string();
        tail[11] = &utime_str;
        tail[12] = "0";
        tail[19] = "42";
        let rss_str = rss_pages.to_string();
        tail[21] = &rss_str;
        fs::write(
            dir.join("stat"),
            format!("{pid} ({stat_comm}) {}\n", tail.join(" ")),
        )
        .expect("write proc stat");
        fs::write(dir.join("statm"), format!("4000 {rss_pages} 100 10 0 50 0\n"))
            .expect("write proc statm");
        fs::write(dir.join("comm"), format!("{comm_file}\n")).expect("write proc comm");
    };

    write_proc(101, "Web Content) worker", "Web Content) w", 100, 1000);
    write_proc(102, "rustc", "rustc", 200, 4000);
    write_proc(103, "sleepy", "sleepy", 50, 2000);
    // Vanished / malformed pids and non-pid dirs must be ignored without panicking.
    fs::create_dir_all(proc_dir.join("9999")).expect("mkdir vanished");
    fs::create_dir_all(proc_dir.join("9998")).expect("mkdir malformed");
    fs::write(proc_dir.join("9998/stat"), "9998 (broken\n").expect("write malformed stat");
    fs::create_dir_all(proc_dir.join("self")).expect("mkdir self");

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
    assert_eq!(first.top_processes.len(), 3);
    // On first sample cpu_percent is 0.0 for all, so sorted descending by rss_bytes.
    assert_eq!(first.top_processes[0].pid, 102);
    assert_eq!(first.top_processes[0].rss_bytes, 4000 * 4096);
    assert_eq!(first.top_processes[1].pid, 103);
    assert_eq!(first.top_processes[2].pid, 101);
    assert_eq!(first.top_processes[2].name, "Web Content) w");

    // Second sample: total system cpu delta = 1000 ticks.
    // pid 101 gains 250 ticks (25.0%), pid 102 gains 100 ticks (10.0%), pid 103 vanishes.
    fs::write(proc_dir.join("stat"), "cpu  1200 0 650 9150 0 0 0 0 0 0\n").expect("stat 2");
    write_proc(101, "Web Content) worker", "Web Content) w", 350, 1000);
    write_proc(102, "rustc", "rustc", 300, 4000);
    fs::remove_dir_all(proc_dir.join("103")).expect("remove pid 103");

    let second = provider.sample_host_at(t0 + Duration::from_secs(2));
    assert_eq!(second.top_processes.len(), 2);
    assert_eq!(second.top_processes[0].pid, 101);
    assert!((second.top_processes[0].cpu_percent - 25.0).abs() < 0.01);
    assert_eq!(second.top_processes[1].pid, 102);
    assert!((second.top_processes[1].cpu_percent - 10.0).abs() < 0.01);
}

#[test]
#[cfg(target_os = "linux")]
fn linux_host_adapters_samples_real_proc_meminfo_without_panicking() {
    let adapters = LinuxHostAdapters::new();
    let snap = adapters.sample_telemetry();
    assert!(snap.ram_total_bytes > 0, "expected nonzero host RAM total");
    assert!(snap.ram_used_bytes <= snap.ram_total_bytes);
    assert!(!snap.top_processes.is_empty(), "expected live top processes");
}

#[test]
fn docker_adapter_discovers_podman_via_tool_resolver_and_degrades_when_none_installed() {
    let podman_tools = Arc::new(FakeToolResolver::new().with_binary("podman", "/usr/bin/podman"));
    let podman_adapter = DockerCliAdapter::with_tools(
        podman_tools,
        ScriptedRunner::from_results(vec![Ok(CommandOutput {
            status_code: Some(0),
            stdout: "abc123\tdev_db\tpostgres:16\trunning\tUp 5m\n".into(),
            stderr: String::new(),
        })]),
    );

    match podman_adapter.sample_containers() {
        DockerTelemetry::Running {
            running_count,
            containers,
            ..
        } => {
            assert_eq!(running_count, 1);
            assert_eq!(containers[0].name, "dev_db");
            assert_eq!(containers[0].state, ContainerState::Running);
        }
        DockerTelemetry::Off => panic!("expected podman discovery to report Running"),
    }

    let empty_tools = Arc::new(FakeToolResolver::new());
    let missing_adapter = DockerCliAdapter::with_tools(empty_tools, ScriptedRunner::from_results(vec![]));
    assert_eq!(missing_adapter.sample_containers(), DockerTelemetry::Off);
    assert!(matches!(
        missing_adapter.start_container("dev_db"),
        Err(AdapterError::Unavailable(_))
    ));
}
