use tony_core::{
    AdapterError, CockpitSnapshot, ContainerAction, ContainerState, ContainerSummary,
    DaemonResponse, DockerTelemetry, FakeHostAdapters, GpuTelemetry, HostAdapters, ProcessMetrics,
    TelemetrySnapshot,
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
                state: ContainerState::Running,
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

#[test]
fn fake_host_adapters_starts_stops_and_records_container_actions() {
    let off_fake = FakeHostAdapters::new(TelemetrySnapshot {
        docker: DockerTelemetry::Off,
        ..TelemetrySnapshot::default()
    });
    assert!(matches!(
        off_fake.start_container("wp_nginx"),
        Err(AdapterError::Unavailable(_))
    ));

    let fake = FakeHostAdapters::new(TelemetrySnapshot {
        docker: DockerTelemetry::Running {
            running_count: 1,
            total_count: 2,
            containers: vec![
                ContainerSummary {
                    id: "c1".into(),
                    name: "wp_nginx".into(),
                    image: "nginx:alpine".into(),
                    state: ContainerState::Running,
                    status: "Up 2 hours".into(),
                },
                ContainerSummary {
                    id: "c2".into(),
                    name: "redis_cache".into(),
                    image: "redis:7".into(),
                    state: ContainerState::Exited,
                    status: "Exited (0) 3 days ago".into(),
                },
            ],
        },
        ..TelemetrySnapshot::default()
    });

    fake.start_container("redis_cache")
        .expect("start exited container by name");
    fake.stop_container("c1")
        .expect("stop running container by id");
    assert!(matches!(
        fake.start_container("missing_box"),
        Err(AdapterError::NotFound(_))
    ));

    assert_eq!(
        fake.recorded_container_actions(),
        vec![
            (ContainerAction::Start, "redis_cache".to_string()),
            (ContainerAction::Stop, "c1".to_string()),
        ]
    );

    let snap = fake.sample_telemetry();
    match snap.docker {
        DockerTelemetry::Running {
            running_count,
            total_count,
            containers,
        } => {
            assert_eq!(running_count, 1);
            assert_eq!(total_count, 2);
            assert_eq!(containers[0].state, ContainerState::Exited);
            assert_eq!(containers[1].state, ContainerState::Running);
        }
        DockerTelemetry::Off => panic!("expected DockerTelemetry::Running"),
    }
}

#[test]
fn container_state_supports_known_and_other_variants_with_serde() {
    assert!(ContainerState::Running.is_running());
    assert!(!ContainerState::Exited.is_running());
    assert!(!ContainerState::Paused.is_running());
    assert!(!ContainerState::Created.is_running());
    assert!(!ContainerState::Dead.is_running());
    assert!(!ContainerState::Other("restarting".into()).is_running());

    assert_eq!(ContainerState::Running.as_str(), "running");
    assert_eq!(ContainerState::Exited.as_str(), "exited");
    assert_eq!(ContainerState::Paused.as_str(), "paused");
    assert_eq!(ContainerState::Created.as_str(), "created");
    assert_eq!(ContainerState::Dead.as_str(), "dead");
    assert_eq!(
        ContainerState::Other("restarting".into()).as_str(),
        "restarting"
    );

    assert_eq!(ContainerState::from_raw("Running"), ContainerState::Running);
    assert_eq!(
        ContainerState::from_raw("restarting"),
        ContainerState::Other("restarting".into())
    );

    let json = serde_json::to_string(&ContainerState::Running).expect("serialize running");
    assert_eq!(json, "\"running\"");
    assert_eq!(
        serde_json::from_str::<ContainerState>("\"restarting\"").expect("deserialize other"),
        ContainerState::Other("restarting".into())
    );
}
