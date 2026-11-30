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
