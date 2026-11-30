use std::time::Duration;

use tony_core::FakeToolResolver;
use tony_pty::{PtyEvent, PtyRegistry, PtySpawnConfig, detect_available_shells};
use tokio::sync::mpsc;

/// Windows ConPTY asks the terminal for its cursor position (`ESC [ 6 n`) and holds back all
/// output until it gets an answer. xterm.js answers in the real app, so tests answer here.
fn answer_cursor_position_request(registry: &PtyRegistry, pane_id: &str, data: &[u8]) {
    if data.windows(4).any(|w| w == b"\x1b[6n") {
        let _ = registry.write(pane_id, b"\x1b[1;1R");
    }
}

#[test]
fn detects_shells_from_resolver_with_default() {
    let resolver = FakeToolResolver::new()
        .with_env("SHELL", "/usr/bin/zsh")
        .with_binary("/usr/bin/zsh", "/usr/bin/zsh")
        .with_binary("zsh", "/usr/bin/zsh")
        .with_binary("bash", "/usr/bin/bash");

    let shells = detect_available_shells(&resolver);
    assert!(shells.iter().any(|s| s.id == "zsh" && s.is_default));
    assert!(shells.iter().any(|s| s.id == "bash" && !s.is_default));
}

#[tokio::test]
async fn spawns_pty_reads_output_resizes_and_closes() {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let registry = PtyRegistry::new(tx);

    #[cfg(unix)]
    let (program, args) = ("/bin/sh".to_string(), vec!["-c".into(), "echo pty-ok; sleep 0.2".into()]);
    #[cfg(windows)]
    let (program, args) = ("cmd.exe".to_string(), vec!["/C".into(), "echo pty-ok".into()]);

    registry
        .spawn(PtySpawnConfig {
            pane_id: "pane-1".into(),
            cwd: None,
            program,
            args,
            env: vec![],
            cols: 80,
            rows: 24,
        })
        .expect("spawn pty");

    assert!(registry.is_running("pane-1"));
    registry.resize("pane-1", 100, 32).expect("resize pty");

    let mut collected = String::new();
    let mut saw_exit = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(Duration::from_millis(250), rx.recv()).await {
            Ok(Some(PtyEvent::Output { pane_id, data })) => {
                assert_eq!(pane_id, "pane-1");
                answer_cursor_position_request(&registry, "pane-1", &data);
                collected.push_str(&String::from_utf8_lossy(&data));
                if collected.contains("pty-ok") && saw_exit {
                    break;
                }
            }
            Ok(Some(PtyEvent::Exited { pane_id, .. })) => {
                assert_eq!(pane_id, "pane-1");
                saw_exit = true;
                if collected.contains("pty-ok") {
                    break;
                }
            }
            Ok(None) => break,
            Err(_) => {
                if collected.contains("pty-ok") && saw_exit {
                    break;
                }
            }
        }
    }

    assert!(collected.contains("pty-ok"), "expected pty-ok in {collected:?}");
    assert!(saw_exit, "expected Exited event");
    assert!(!registry.is_running("pane-1"));
}

#[tokio::test]
async fn writes_stdin_to_interactive_pty_and_closes() {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let registry = PtyRegistry::new(tx);

    #[cfg(unix)]
    let (program, args) = ("/bin/cat".to_string(), vec![]);
    #[cfg(windows)]
    let (program, args) = ("cmd.exe".to_string(), vec![]);

    registry
        .spawn(PtySpawnConfig {
            pane_id: "pane-io".into(),
            cwd: None,
            program,
            args,
            env: vec![],
            cols: 80,
            rows: 24,
        })
        .expect("spawn interactive pty");

    registry
        .write("pane-io", b"hello-cockpit\n")
        .expect("write input");

    let mut collected = String::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(PtyEvent::Output { data, .. })) =
            tokio::time::timeout(Duration::from_millis(200), rx.recv()).await
        {
            answer_cursor_position_request(&registry, "pane-io", &data);
            collected.push_str(&String::from_utf8_lossy(&data));
            if collected.contains("hello-cockpit") {
                break;
            }
        }
    }

    assert!(collected.contains("hello-cockpit"), "got: {collected:?}");
    let backlog = String::from_utf8_lossy(&registry.backlog("pane-io")).into_owned();
    assert!(backlog.contains("hello-cockpit"), "expected backlog to retain output, got: {backlog:?}");

    assert!(registry.close("pane-io"));
    assert!(!registry.is_running("pane-io"));
    assert!(registry.backlog("pane-io").is_empty());
}

/// Drains output (answering ConPTY cursor requests) until `done` is true or the deadline passes.
#[cfg(windows)]
async fn pump_until(
    registry: &PtyRegistry,
    pane_id: &str,
    rx: &mut mpsc::UnboundedReceiver<PtyEvent>,
    secs: u64,
    mut done: impl FnMut(&PtyRegistry) -> bool,
) -> bool {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(PtyEvent::Output { data, .. })) =
            tokio::time::timeout(Duration::from_millis(200), rx.recv()).await
        {
            answer_cursor_position_request(registry, pane_id, &data);
        }
        if done(registry) {
            return true;
        }
    }
    false
}

#[cfg(windows)]
fn spawn_cmd(registry: &PtyRegistry, pane_id: &str) {
    registry
        .spawn(PtySpawnConfig {
            pane_id: pane_id.into(),
            cwd: None,
            program: "cmd.exe".into(),
            args: vec![],
            env: vec![],
            cols: 80,
            rows: 24,
        })
        .expect("spawn cmd.exe");
}

#[cfg(windows)]
#[tokio::test]
async fn idle_cmd_pane_has_no_active_child_on_windows() {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let registry = PtyRegistry::new(tx);
    spawn_cmd(&registry, "pane-idle");
    // Let the prompt appear and ConPTY helpers settle.
    pump_until(&registry, "pane-idle", &mut rx, 3, |_| false).await;
    assert!(registry.is_running("pane-idle"));
    assert!(!registry.has_active_child("pane-idle"), "idle shell must not count as busy");
    registry.close("pane-idle");
}

#[cfg(windows)]
#[tokio::test]
async fn cmd_pane_running_ping_has_active_child_on_windows() {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let registry = PtyRegistry::new(tx);
    spawn_cmd(&registry, "pane-busy");
    pump_until(&registry, "pane-busy", &mut rx, 2, |_| false).await;
    registry
        .write("pane-busy", b"ping -n 30 127.0.0.1\r\n")
        .expect("write ping");
    let busy = pump_until(&registry, "pane-busy", &mut rx, 10, |r| r.has_active_child("pane-busy")).await;
    assert!(busy, "running ping must count as an active child");
    registry.close("pane-busy");
}
