use kpm_core::{
    CockpitSnapshot, ContainerSummary, DaemonResponse, DockerTelemetry, FakeHostAdapters,
    GpuTelemetry, HostAdapters, ProcessMetrics, TelemetrySnapshot,
};

#[test]
fn telemetry_snapshot_round_trips_and_defaults_when_omitted_in_cockpit_snapshot() {
    let legacy_json = r#"{"revision":3,"active_workspace_id":null,"workspaces":[],"folder_suggestions":[]}"#;
    let parsed_legacy: CockpitSnapshot =
        serde_json::from_str(legacy_json).expect("deserialize legacy snapshot without telemetry");
    assert_eq!(parsed_legacy.revision, 3);
    assert!(parsed_legacy.telemetry.is_none());

    let telemetry = TelemetrySnapshot {
        cpu_percent: Some(37.5),
        ram_used_bytes: 8_589_934_592,
        ram_total_bytes: 34_359_738_368,
        gpu: GpuTelemetry::Available {
            name: "NVIDIA GeForce RTX 4060 Laptop GPU".into(),
            util_percent: Some(24.0),
            vram_used_mb: Some(1024),
            vram_total_mb: Some(8188),
            temp_c: Some(42.0),
            power_watts: Some(15.5),
        },
        net_rx_bytes_per_sec: 1_250_000,
        net_tx_bytes_per_sec: 340_000,
        docker: DockerTelemetry::Running {
            running_count: 2,
            total_count: 3,
            containers: vec![ContainerSummary {
                id: "e7d3769b7853".into(),
                name: "wp_nginx".into(),
                image: "nginx:alpine".into(),
                state: "running".into(),
                status: "Up 2 hours".into(),
            }],
        },
        top_processes: vec![ProcessMetrics {
            pid: 4242,
            name: "rustc".into(),
            cpu_percent: 48.2,
            rss_bytes: 512 * 1024 * 1024,
        }],
    };

    let snap = CockpitSnapshot {
        revision: 4,
        telemetry: Some(telemetry.clone()),
        ..CockpitSnapshot::default()
    };
    let line = serde_json::to_string(&DaemonResponse::Snapshot(snap)).expect("serialize snapshot");
    assert!(!line.contains('\n'));
    let parsed: DaemonResponse = serde_json::from_str(&line).expect("deserialize snapshot");
    match parsed {
        DaemonResponse::Snapshot(decoded) => {
            assert_eq!(decoded.telemetry, Some(telemetry));
        }
        other => panic!("expected Snapshot, got {other:?}"),
    }
}

#[test]
fn fake_host_adapters_returns_and_updates_telemetry_deterministically() {
    let initial = TelemetrySnapshot {
        cpu_percent: Some(12.0),
        ram_used_bytes: 4 * 1024 * 1024 * 1024,
        ram_total_bytes: 16 * 1024 * 1024 * 1024,
        gpu: GpuTelemetry::Unavailable,
        net_rx_bytes_per_sec: 512,
        net_tx_bytes_per_sec: 256,
        docker: DockerTelemetry::Off,
        top_processes: vec![],
    };
    let fake = FakeHostAdapters::new(initial.clone());
    assert_eq!(fake.sample_telemetry(), initial);

    let updated = TelemetrySnapshot {
        cpu_percent: Some(88.5),
        docker: DockerTelemetry::Running {
            running_count: 3,
            total_count: 3,
            containers: vec![],
        },
        ..initial
    };
    fake.set_telemetry(updated.clone());
    assert_eq!(fake.sample_telemetry(), updated);
}
