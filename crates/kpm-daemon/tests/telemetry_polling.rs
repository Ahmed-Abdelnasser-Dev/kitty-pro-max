use std::sync::{Arc, Mutex};
use std::time::Duration;

use kpm_core::{
    DaemonCommand, DaemonResponse, DockerTelemetry, FakeHostAdapters, FakeKittyPort, GpuTelemetry,
    TelemetrySnapshot,
};
use kpm_daemon::daemon::{DaemonConfig, DaemonEngine};
use kpm_daemon::server::DaemonServer;
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

async fn send_cmd(writer: &mut tokio::net::unix::OwnedWriteHalf, cmd: &DaemonCommand) {
    let mut line = serde_json::to_string(cmd).expect("serialize cmd");
    line.push('\n');
    writer.write_all(line.as_bytes()).await.expect("write cmd");
    writer.flush().await.expect("flush cmd");
}

async fn read_resp(reader: &mut BufReader<tokio::net::unix::OwnedReadHalf>) -> DaemonResponse {
    let mut line = String::new();
    let n = tokio::time::timeout(Duration::from_secs(3), reader.read_line(&mut line))
        .await
        .expect("timed out waiting for daemon response")
        .expect("read response");
    assert!(n > 0, "unexpected EOF from daemon socket");
    serde_json::from_str(line.trim_end()).expect("parse response json")
}

#[tokio::test]
async fn daemon_polls_host_adapters_at_interval_and_broadcasts_telemetry_snapshots() {
    let temp = TempDir::new().expect("tempdir");
    let config_path = temp.path().join("workspaces.toml");
    let socket_path = temp.path().join("kpm-daemon.sock");
    let proj_dir = temp.path().join("project");
    std::fs::create_dir_all(&proj_dir).expect("mkdir proj");

    let initial_telemetry = TelemetrySnapshot {
        cpu_percent: Some(15.0),
        ram_used_bytes: 4 * 1024 * 1024 * 1024,
        ram_total_bytes: 16 * 1024 * 1024 * 1024,
        gpu: GpuTelemetry::Unavailable,
        net_rx_bytes_per_sec: 1024,
        net_tx_bytes_per_sec: 512,
        docker: DockerTelemetry::Off,
        top_processes: vec![],
    };
    let adapters = Arc::new(FakeHostAdapters::new(initial_telemetry.clone()));

    let fake_kitty = FakeKittyPort::with_initial_workspace("project", &proj_dir);
    let mut engine = DaemonEngine::bootstrap(
        fake_kitty,
        DaemonConfig {
            workspaces_config_path: config_path,
            seed_roots: vec![],
            home_dir: Some(temp.path().to_path_buf()),
            default_workspace_dir: Some(proj_dir),
            chrome_window_ids: vec![],
        },
    )
    .expect("bootstrap daemon");

    // Pre-poll once so initial Subscribe snapshot includes telemetry immediately.
    let sampled = engine.poll_telemetry(adapters.as_ref());
    assert_eq!(sampled, initial_telemetry);

    let server = DaemonServer::bind(&socket_path, Arc::new(Mutex::new(engine)))
        .expect("bind socket")
        .with_telemetry(adapters.clone(), Duration::from_millis(30));

    let server_handle = tokio::spawn(async move {
        let _ = server.serve().await;
    });

    let stream = UnixStream::connect(&socket_path).await.expect("connect sub");
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    send_cmd(&mut write_half, &DaemonCommand::Subscribe).await;

    let initial_snap = match read_resp(&mut reader).await {
        DaemonResponse::Snapshot(snap) => snap,
        other => panic!("expected initial snapshot, got {other:?}"),
    };
    assert_eq!(initial_snap.telemetry, Some(initial_telemetry));

    // Mutate fake adapters and wait for periodic poll broadcast without sending any command.
    let updated_telemetry = TelemetrySnapshot {
        cpu_percent: Some(72.5),
        ram_used_bytes: 12 * 1024 * 1024 * 1024,
        ram_total_bytes: 16 * 1024 * 1024 * 1024,
        gpu: GpuTelemetry::Available {
            name: "RTX 4060".into(),
            util_percent: Some(55.0),
            vram_used_mb: Some(2048),
            vram_total_mb: Some(8188),
            temp_c: Some(60.0),
            power_watts: Some(40.0),
        },
        net_rx_bytes_per_sec: 2_500_000,
        net_tx_bytes_per_sec: 800_000,
        docker: DockerTelemetry::Running {
            running_count: 3,
            total_count: 4,
            containers: vec![],
        },
        top_processes: vec![],
    };
    adapters.set_telemetry(updated_telemetry.clone());

    let mut observed_updated = false;
    for _ in 0..10 {
        if let DaemonResponse::Snapshot(snap) = read_resp(&mut reader).await
            && snap.telemetry.as_ref() == Some(&updated_telemetry)
        {
            observed_updated = true;
            break;
        }
    }
    assert!(
        observed_updated,
        "subscriber did not receive broadcast with updated telemetry"
    );

    server_handle.abort();
}
