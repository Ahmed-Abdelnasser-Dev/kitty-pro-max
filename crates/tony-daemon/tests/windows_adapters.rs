#![cfg(windows)]

use std::thread::sleep;
use std::time::Duration;

use tony_core::{GpuTelemetry, SystemProcessRunner, TelemetryProvider};
use tony_daemon::adapters::{LinuxGpuProbe, SysinfoTelemetryProvider};

fn provider_without_gpu() -> SysinfoTelemetryProvider {
    SysinfoTelemetryProvider::with_gpu_probe(Box::new(LinuxGpuProbe::with_sources(
        "definitely-not-nvidia-smi",
        "C:\\nonexistent",
        SystemProcessRunner,
    )))
}

#[test]
fn sample_host_reports_ram() {
    let provider = provider_without_gpu();
    let host = provider.sample_host();
    assert!(host.ram_total_bytes > 0, "expected nonzero host RAM total");
    assert!(host.ram_used_bytes <= host.ram_total_bytes);
}

#[test]
fn second_sample_reports_cpu() {
    let provider = provider_without_gpu();
    let _first = provider.sample_host();
    sleep(Duration::from_millis(300));
    let second = provider.sample_host();
    let cpu = second.cpu_percent.expect("cpu percent on second sample");
    assert!((0.0..=100.0).contains(&cpu), "cpu out of range: {cpu}");
}

#[test]
fn top_processes_nonempty_and_sorted() {
    let provider = provider_without_gpu();
    let _first = provider.sample_host();
    sleep(Duration::from_millis(300));
    let host = provider.sample_host();
    assert!(!host.top_processes.is_empty(), "expected live top processes");
    assert!(
        host.top_processes
            .windows(2)
            .all(|pair| pair[0].cpu_percent >= pair[1].cpu_percent),
        "processes must be sorted by CPU descending"
    );
}

#[test]
fn gpu_unavailable_without_nvidia_smi() {
    let provider = provider_without_gpu();
    assert_eq!(provider.sample_host().gpu, GpuTelemetry::Unavailable);
}
