use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kpm_core::{
    CockpitSnapshot, DaemonCommand, DaemonResponse, DockEdge, DockSize, KittyCliPort,
    LaunchDockRequest, LayoutPreset, PaneRole, SystemProcessRunner,
};
use kpm_daemon::adapters::LinuxHostAdapters;
use kpm_daemon::daemon::{DaemonConfig, DaemonEngine};
use kpm_daemon::persistence::WorkspaceConfigStore;
use kpm_daemon::server::DaemonServer;
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tony_the_cat::config::RuntimePaths;
use tony_the_cat::launcher::{LaunchOptions, build_launch_plan};

struct ChildGuard(Option<Child>);

impl ChildGuard {
    fn new(child: Child) -> Self {
        Self(Some(child))
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn has_display_server() -> bool {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let x11 = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());
    wayland || x11
}

fn has_kitty_binary() -> bool {
    Command::new("kitty")
        .arg("--version")
        .output()
        .is_ok_and(|out| out.status.success())
}

async fn send_cmd(writer: &mut tokio::net::unix::OwnedWriteHalf, cmd: &DaemonCommand) {
    let mut line = serde_json::to_string(cmd).expect("serialize cmd");
    line.push('\n');
    writer.write_all(line.as_bytes()).await.expect("write cmd");
    writer.flush().await.expect("flush cmd");
}

async fn read_resp(reader: &mut BufReader<tokio::net::unix::OwnedReadHalf>) -> DaemonResponse {
    let mut line = String::new();
    let n = tokio::time::timeout(Duration::from_secs(5), reader.read_line(&mut line))
        .await
        .expect("timed out waiting for daemon response")
        .expect("read response");
    assert!(n > 0, "unexpected EOF from daemon socket");
    serde_json::from_str(line.trim_end()).expect("parse response json")
}

async fn read_until_snapshot<F>(
    reader: &mut BufReader<tokio::net::unix::OwnedReadHalf>,
    mut predicate: F,
) -> CockpitSnapshot
where
    F: FnMut(&CockpitSnapshot) -> bool,
{
    for _ in 0..16 {
        if let DaemonResponse::Snapshot(snap) = read_resp(reader).await
            && predicate(&snap)
        {
            return snap;
        }
    }
    panic!("did not observe matching CockpitSnapshot broadcast");
}

#[tokio::test]
async fn milestone_1_cockpit_end_to_end_with_real_kitty_daemon_and_telemetry() {
    if !has_display_server() || !has_kitty_binary() {
        eprintln!("skipping cockpit_e2e: display server or kitty binary unavailable");
        return;
    }

    let real_user_kitty_conf = dirs::config_dir().map(|d| d.join("kitty/kitty.conf"));
    let real_mtime_before = real_user_kitty_conf
        .as_ref()
        .and_then(|p| fs::metadata(p).ok())
        .and_then(|m| m.modified().ok());

    let temp = TempDir::new().expect("tempdir");
    let xdg_config = temp.path().join("xdg_config");
    let user_kitty_dir = xdg_config.join("kitty");
    fs::create_dir_all(&user_kitty_dir).expect("create temp user kitty dir");
    fs::write(user_kitty_dir.join("kitty.conf"), "background #101010\n").expect("write user conf");

    let projects_root = temp.path().join("Projects");
    let alpha_dir = projects_root.join("alpha");
    let beta_dir = projects_root.join("beta");
    fs::create_dir_all(&alpha_dir).expect("mkdir alpha");
    fs::create_dir_all(&beta_dir).expect("mkdir beta");

    // Helper script standing in for kpm-ui so ToggleResourcesPane spawns a long-lived child pane
    // and records exact CLI arguments (`--role resources --socket ...`).
    let args_log = temp.path().join("ui_args.txt");
    let fake_ui = temp.path().join("fake-kpm-ui");
    fs::write(
        &fake_ui,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" > \"{}\"\nsleep 30\n",
            args_log.display()
        ),
    )
    .expect("write fake-kpm-ui");
    let mut perms = fs::metadata(&fake_ui).expect("stat fake-kpm-ui").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&fake_ui, perms).expect("chmod fake-kpm-ui");

    let paths = RuntimePaths {
        user_config_dir: xdg_config,
        runtime_base_dir: temp.path().join("xdg_runtime"),
        session_id: format!("e2e-{}", std::process::id()),
    };
    let plan = build_launch_plan(
        &paths,
        &LaunchOptions {
            directory: Some(alpha_dir.clone()),
            headless: true,
            kitty_bin: "kitty".into(),
            socket_override: None,
        },
    )
    .expect("build launch plan");

    let kitty_child = Command::new(&plan.program)
        .args(&plan.args)
        .env("XDG_CONFIG_HOME", &paths.user_config_dir)
        .env("KITTY_CONFIG_DIRECTORY", &user_kitty_dir)
        .spawn()
        .expect("spawn real kitty");
    let _kitty_guard = ChildGuard::new(kitty_child);

    let _port = plan
        .wait_for_socket(Duration::from_secs(10))
        .expect("wait for kitty socket");

    let workspaces_path = temp.path().join("workspaces.toml");
    let kitty_port =
        KittyCliPort::with_runner(&plan.session.socket_path, "kitty", SystemProcessRunner);
    let mut engine = DaemonEngine::bootstrap(
        kitty_port,
        DaemonConfig {
            workspaces_config_path: workspaces_path.clone(),
            seed_roots: vec![projects_root.clone()],
            home_dir: Some(temp.path().to_path_buf()),
            default_workspace_dir: Some(alpha_dir.clone()),
            chrome_window_ids: vec![],
            ui_bin: Some(fake_ui),
            daemon_socket: Some(plan.session.daemon_socket_path.clone()),
        },
    )
    .expect("bootstrap daemon engine");

    // Launch a real Kitty os-window-dock (with skip_focus: false) and refocus the main content pane.
    let dock_wid = engine
        .launch_dock(&LaunchDockRequest {
            edge: DockEdge::Bottom,
            size: DockSize::Cells(1),
            skip_focus: false,
            title: Some("dock".into()),
            cwd: None,
            command: vec!["sh".into(), "-c".into(), "sleep 30".into()],
            env: vec![],
        })
        .expect("launch real kitty os-window-dock");
    assert!(dock_wid > 0);
    engine
        .focus_active_content_pane()
        .expect("refocus main content pane");

    let adapters = Arc::new(LinuxHostAdapters::new());
    engine.poll_telemetry(adapters.as_ref());

    let server = DaemonServer::bind(
        &plan.session.daemon_socket_path,
        Arc::new(Mutex::new(engine)),
    )
    .expect("bind daemon socket")
    .with_telemetry(adapters, Duration::from_millis(80));
    let server_handle = tokio::spawn(async move {
        let _ = server.serve().await;
    });

    let stream = UnixStream::connect(&plan.session.daemon_socket_path)
        .await
        .expect("connect to daemon socket");
    let (r, mut w) = stream.into_split();
    let mut reader = BufReader::new(r);

    // 1. Subscribe and verify initial snapshot + real Linux telemetry + dock exclusion.
    send_cmd(&mut w, &DaemonCommand::Subscribe).await;
    let initial = match read_resp(&mut reader).await {
        DaemonResponse::Snapshot(snap) => snap,
        other => panic!("expected initial snapshot, got {other:?}"),
    };
    assert_eq!(initial.workspaces.len(), 1);
    assert_eq!(initial.workspaces[0].name, "alpha");
    assert_eq!(initial.workspaces[0].panes.len(), 1);
    assert!(
        initial.workspaces[0].panes[0].is_focused,
        "main content pane must remain focused after dock launch"
    );
    assert!(
        initial.workspaces[0]
            .panes
            .iter()
            .all(|p| p.kitty_window_id != Some(dock_wid))
    );
    let telem = initial.telemetry.as_ref().expect("initial telemetry");
    assert!(telem.ram_total_bytes > 0);
    assert!(!telem.top_processes.is_empty());

    // 2. Create second workspace, add a pane, and switch back to alpha.
    send_cmd(
        &mut w,
        &DaemonCommand::CreateWorkspace {
            root_dir: beta_dir,
            name: None,
        },
    )
    .await;
    let created = read_until_snapshot(&mut reader, |s| s.workspaces.len() == 2).await;
    assert_eq!(created.workspaces[1].name, "beta");
    assert_eq!(created.active_workspace_id.as_deref(), Some("ws-2"));

    send_cmd(
        &mut w,
        &DaemonCommand::AddPane {
            workspace_id: "ws-2".into(),
            role: PaneRole::Shell,
        },
    )
    .await;
    let with_pane = read_until_snapshot(&mut reader, |s| {
        s.workspaces
            .iter()
            .find(|ws| ws.id == "ws-2")
            .is_some_and(|ws| ws.panes.len() == 2)
    })
    .await;
    assert_eq!(with_pane.workspaces[1].panes.len(), 2);

    send_cmd(
        &mut w,
        &DaemonCommand::SwitchWorkspace {
            workspace_id: "ws-1".into(),
        },
    )
    .await;
    let switched =
        read_until_snapshot(&mut reader, |s| s.active_workspace_id.as_deref() == Some("ws-1"))
            .await;
    assert!(switched.workspaces[0].is_active);

    // 3. Toggle Resources pane open in real Kitty, verify CLI args, then toggle closed.
    send_cmd(&mut w, &DaemonCommand::ToggleResourcesPane).await;
    let opened_res = read_until_snapshot(&mut reader, |s| {
        s.workspaces[0]
            .panes
            .iter()
            .any(|p| p.role == PaneRole::Resources)
    })
    .await;
    assert_eq!(opened_res.workspaces[0].panes.len(), 2);

    // Wait briefly for fake-kpm-ui to record argv.
    for _ in 0..40 {
        if args_log.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let recorded_args = fs::read_to_string(&args_log).expect("read fake-kpm-ui argv");
    assert!(
        recorded_args.contains("--role resources --socket"),
        "unexpected fake-kpm-ui args: {recorded_args:?}"
    );

    send_cmd(&mut w, &DaemonCommand::ToggleResourcesPane).await;
    let closed_res = read_until_snapshot(&mut reader, |s| {
        !s.workspaces[0]
            .panes
            .iter()
            .any(|p| p.role == PaneRole::Resources)
    })
    .await;
    assert_eq!(closed_res.workspaces[0].panes.len(), 1);

    // 3b. Exercise Top Strip QuickAction (Shell) and Layout Presets (50/50, Focus, 70/30) against real Kitty.
    send_cmd(
        &mut w,
        &DaemonCommand::QuickAction {
            role: PaneRole::Shell,
            force_new: false,
        },
    )
    .await;
    let shell_spawned =
        read_until_snapshot(&mut reader, |s| s.workspaces[0].panes.len() == 2).await;
    assert_eq!(shell_spawned.workspaces[0].panes[1].role, PaneRole::Shell);

    for preset in [
        LayoutPreset::Split50_50,
        LayoutPreset::Focus,
        LayoutPreset::Split70_30,
    ] {
        send_cmd(
            &mut w,
            &DaemonCommand::SetLayoutPreset {
                workspace_id: "ws-1".into(),
                preset,
            },
        )
        .await;
        let updated =
            read_until_snapshot(&mut reader, |s| s.workspaces[0].layout == preset).await;
        assert_eq!(updated.workspaces[0].layout, preset);
    }

    // 4. Verify periodic telemetry polling broadcasts CPU% (second sample has CPU delta).
    let polled = read_until_snapshot(&mut reader, |s| {
        s.telemetry.as_ref().is_some_and(|t| t.cpu_percent.is_some())
    })
    .await;
    assert!(polled.telemetry.expect("polled telemetry").cpu_percent.is_some());

    // 5. Clean shutdown + verify workspaces.toml persisted and ~/.config/kitty untouched.
    server_handle.abort();
    drop(_kitty_guard);

    let persisted = WorkspaceConfigStore::new(&workspaces_path)
        .load()
        .expect("load persisted workspaces.toml");
    assert_eq!(persisted.workspaces.len(), 2);
    assert_eq!(persisted.active_workspace_id.as_deref(), Some("ws-1"));

    let real_mtime_after = real_user_kitty_conf
        .as_ref()
        .and_then(|p| fs::metadata(p).ok())
        .and_then(|m| m.modified().ok());
    assert_eq!(real_mtime_before, real_mtime_after);
}
