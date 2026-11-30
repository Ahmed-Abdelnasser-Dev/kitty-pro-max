#![cfg(windows)]

use std::time::Duration;

use tokio::sync::mpsc;
use tony_pty::{PtyEvent, PtyRegistry, PtySpawnConfig};
use tony_the_cat_desktop::cockpit::{SpawnPlatform, agent_spawn_command};

/// ConPTY holds back output until the terminal answers its `ESC [ 6 n` cursor query.
fn answer_cursor_position_request(registry: &PtyRegistry, pane_id: &str, data: &[u8]) {
    if data.windows(4).any(|w| w == b"\x1b[6n") {
        let _ = registry.write(pane_id, b"\x1b[1;1R");
    }
}

#[tokio::test]
async fn spawns_cmd_shim_from_path_with_spaces_through_cmd_exe() {
    let tmp = tempfile::tempdir().unwrap();
    let shim_dir = tmp.path().join("Jane Doe").join("npm");
    std::fs::create_dir_all(&shim_dir).unwrap();
    let shim = shim_dir.join("fake-agent.cmd");
    std::fs::write(&shim, "@echo agent-ok\r\n").unwrap();

    let (program, args) = agent_spawn_command(Some(&shim), None, "Fake", SpawnPlatform::Windows);
    assert_eq!(program, "cmd.exe");

    let (tx, mut rx) = mpsc::unbounded_channel();
    let registry = PtyRegistry::new(tx);
    registry
        .spawn(PtySpawnConfig {
            pane_id: "agent-1".into(),
            cwd: None,
            program,
            args,
            env: vec![],
            cols: 80,
            rows: 24,
        })
        .expect("spawn agent pane");

    let mut collected = String::new();
    let mut saw_exit = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(Duration::from_millis(250), rx.recv()).await {
            Ok(Some(PtyEvent::Output { pane_id, data })) => {
                answer_cursor_position_request(&registry, &pane_id, &data);
                collected.push_str(&String::from_utf8_lossy(&data));
            }
            Ok(Some(PtyEvent::Exited { .. })) => saw_exit = true,
            Ok(None) => break,
            Err(_) => {}
        }
        if saw_exit && collected.contains("agent-ok") {
            break;
        }
    }

    assert!(collected.contains("agent-ok"), "expected agent-ok in {collected:?}");
    assert!(saw_exit, "expected Exited event");
}
