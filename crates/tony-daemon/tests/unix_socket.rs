#![cfg(unix)]

use std::sync::Arc;

use tony_core::{DaemonCommand, DaemonResponse, FakeKittyPort};
use tony_daemon::daemon::{DaemonConfig, DaemonEngine};
use tony_daemon::server::DaemonServer;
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
    let n = reader.read_line(&mut line).await.expect("read response");
    assert!(n > 0, "unexpected EOF from daemon socket");
    serde_json::from_str(line.trim_end()).expect("parse response json")
}

#[tokio::test]
async fn unix_socket_server_serves_snapshots_commands_and_broadcasts_updates() {
    let temp = TempDir::new().expect("tempdir");
    let config_path = temp.path().join("workspaces.toml");
    let socket_path = temp.path().join("tony-daemon.sock");
    let seed_proj = temp.path().join("Projects");
    let project_a = seed_proj.join("project-a");
    let project_b = seed_proj.join("project-b");
    std::fs::create_dir_all(&project_a).expect("create project-a");
    std::fs::create_dir_all(&project_b).expect("create project-b");

    let fake_kitty = FakeKittyPort::with_initial_workspace("project-a", &project_a);
    let engine = DaemonEngine::bootstrap(
        fake_kitty,
        DaemonConfig {
            workspaces_config_path: config_path,
            seed_roots: vec![seed_proj],
            home_dir: Some(temp.path().to_path_buf()),
            default_workspace_dir: Some(project_a.clone()),
            chrome_window_ids: vec![],
            ..DaemonConfig::default()
        },
    )
    .expect("bootstrap daemon");

    let server = DaemonServer::bind(&socket_path, Arc::new(std::sync::Mutex::new(engine)))
        .expect("bind unix socket");
    let server_handle = tokio::spawn(async move {
        let _ = server.serve().await;
    });

    // Client 1: subscriber (e.g. tony-ui rail).
    let stream1 = UnixStream::connect(&socket_path).await.expect("connect sub");
    let (r1, mut w1) = stream1.into_split();
    let mut r1 = BufReader::new(r1);
    send_cmd(&mut w1, &DaemonCommand::Subscribe).await;

    let initial_snap = match read_resp(&mut r1).await {
        DaemonResponse::Snapshot(snap) => snap,
        other => panic!("expected initial snapshot, got {other:?}"),
    };
    assert_eq!(initial_snap.workspaces.len(), 1);
    assert_eq!(initial_snap.workspaces[0].name, "project-a");

    // Client 2: sends CreateWorkspace command.
    let stream2 = UnixStream::connect(&socket_path).await.expect("connect cmd");
    let (r2, mut w2) = stream2.into_split();
    let mut r2 = BufReader::new(r2);
    send_cmd(
        &mut w2,
        &DaemonCommand::CreateWorkspace {
            root_dir: project_b.clone(),
            name: None,
        },
    )
    .await;
    assert_eq!(read_resp(&mut r2).await, DaemonResponse::Ok);

    // Subscriber immediately receives the broadcast snapshot with the new workspace.
    let broadcast_snap = match read_resp(&mut r1).await {
        DaemonResponse::Snapshot(snap) => snap,
        other => panic!("expected broadcast snapshot, got {other:?}"),
    };
    assert_eq!(broadcast_snap.workspaces.len(), 2);
    assert_eq!(broadcast_snap.workspaces[1].name, "project-b");
    assert!(broadcast_snap.workspaces[1].is_active);

    // Subscriber sends SwitchWorkspace directly on its subscribed connection.
    let first_id = broadcast_snap.workspaces[0].id.clone();
    send_cmd(
        &mut w1,
        &DaemonCommand::SwitchWorkspace {
            workspace_id: first_id.clone(),
        },
    )
    .await;

    // Subscriber receives both Ok and updated Snapshot (in either order depending on task select, collect both).
    let m1 = read_resp(&mut r1).await;
    let m2 = read_resp(&mut r1).await;
    let msgs = [m1, m2];
    assert!(msgs.iter().any(|m| matches!(m, DaemonResponse::Ok)));
    let switched_snap = msgs
        .iter()
        .find_map(|m| match m {
            DaemonResponse::Snapshot(s) => Some(s),
            _ => None,
        })
        .expect("snapshot after switch");
    assert_eq!(switched_snap.active_workspace_id.as_deref(), Some(first_id.as_str()));

    server_handle.abort();
}
