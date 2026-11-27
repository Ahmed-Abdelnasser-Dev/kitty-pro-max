use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::Duration;

use kpm_core::{
    KittyPort, LaunchPaneRequest, LaunchWorkspaceRequest, LayoutPreset, SplitLocation,
};
use tempfile::TempDir;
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

#[test]
fn real_kitty_smoke_test_layered_config_socket_and_kitty_port() {
    if !has_display_server() || !has_kitty_binary() {
        eprintln!("skipping real_kitty_smoke_test: display server or kitty binary unavailable");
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

    // Verify both direct user settings and relative `include` inheritance.
    fs::write(user_kitty_dir.join("override.conf"), "cursor #ff00aa\n")
        .expect("write relative include");
    fs::write(
        user_kitty_dir.join("kitty.conf"),
        "background #112233\nforeground #abcdef\ninclude override.conf\n",
    )
    .expect("write user kitty.conf");

    let paths = RuntimePaths {
        user_config_dir: xdg_config,
        runtime_base_dir: temp.path().join("xdg_runtime"),
        session_id: format!("smoke-{}", std::process::id()),
    };
    let plan = build_launch_plan(
        &paths,
        &LaunchOptions {
            directory: Some(temp.path().to_path_buf()),
            headless: true,
            kitty_bin: "kitty".into(),
            socket_override: None,
        },
    )
    .expect("build launch plan");

    let child = Command::new(&plan.program)
        .args(&plan.args)
        .env("XDG_CONFIG_HOME", &paths.user_config_dir)
        .env("KITTY_CONFIG_DIRECTORY", &user_kitty_dir)
        .spawn()
        .expect("spawn real kitty");
    let _guard = ChildGuard::new(child);

    let port = plan
        .wait_for_socket(Duration::from_secs(10))
        .expect("wait for kitty unix socket");

    // 1. Verify user theme/colors inherited through layered config.
    let colors_out = Command::new("kitty")
        .args([
            "@",
            "--to",
            &format!("unix:{}", plan.session.socket_path.display()),
            "get-colors",
        ])
        .output()
        .expect("run kitty @ get-colors");
    assert!(
        colors_out.status.success(),
        "get-colors failed: {}",
        String::from_utf8_lossy(&colors_out.stderr)
    );
    let colors_text = String::from_utf8_lossy(&colors_out.stdout);
    assert!(
        colors_text.contains("#112233"),
        "expected inherited background #112233, got:\n{colors_text}"
    );
    assert!(
        colors_text.contains("#abcdef"),
        "expected inherited foreground #abcdef, got:\n{colors_text}"
    );
    assert!(
        colors_text.contains("#ff00aa"),
        "expected inherited cursor #ff00aa from relative include, got:\n{colors_text}"
    );

    // 2. Verify initial ls snapshot and layered enabled_layouts.
    let initial = port.ls().expect("initial ls");
    assert_eq!(initial.len(), 1);
    assert_eq!(initial[0].workspaces.len(), 1);
    let initial_tab_id = initial[0].workspaces[0].id;
    assert_eq!(initial[0].workspaces[0].layout, "splits");
    assert_eq!(
        initial[0].workspaces[0].enabled_layouts,
        vec!["splits".to_string(), "stack".to_string()]
    );

    // 3. Launch workspace tab + second pane, rename, focus, swap, bias, stack toggle, close.
    let ws_pane_1 = port
        .launch_workspace(&LaunchWorkspaceRequest {
            title: "backend".into(),
            cwd: Some(PathBuf::from(temp.path())),
            pane_title: Some("Primary".into()),
            command: vec!["sh".into(), "-c".into(), "sleep 30".into()],
            env: vec![],
            keep_focus: false,
        })
        .expect("launch backend workspace");

    let after_ws = port.ls().expect("ls after launch_workspace");
    let backend_ws = after_ws[0]
        .workspaces
        .iter()
        .find(|w| w.title == "backend")
        .expect("backend workspace visible in ls");
    let backend_tab_id = backend_ws.id;
    assert_eq!(backend_ws.panes.len(), 1);
    assert_eq!(backend_ws.panes[0].id, ws_pane_1);

    let ws_pane_2 = port
        .launch_pane(&LaunchPaneRequest {
            tab_id: backend_tab_id,
            title: Some("Secondary".into()),
            cwd: Some(PathBuf::from(temp.path())),
            location: SplitLocation::VSplit,
            bias_percent: Some(30),
            command: vec!["sh".into(), "-c".into(), "sleep 30".into()],
            env: vec![],
            keep_focus: false,
        })
        .expect("launch second pane");

    port.rename_workspace(backend_tab_id, "api-v2")
        .expect("rename workspace");
    port.rename_pane(ws_pane_2, "Worker").expect("rename pane");
    port.focus_pane(ws_pane_1).expect("focus pane 1");
    port.swap_main(ws_pane_2).expect("swap main");
    port.set_layout_preset(backend_tab_id, ws_pane_2, LayoutPreset::Split70_30)
        .expect("apply 70/30 layout");
    port.toggle_stack(ws_pane_2).expect("toggle stack on");

    let stacked = port.ls().expect("ls in stack layout");
    let stacked_ws = stacked[0]
        .workspaces
        .iter()
        .find(|w| w.id == backend_tab_id)
        .expect("api-v2 workspace");
    assert_eq!(stacked_ws.title, "api-v2");
    assert_eq!(stacked_ws.layout, "stack");
    assert_eq!(stacked_ws.panes[0].id, ws_pane_2);
    assert_eq!(stacked_ws.panes[0].title, "Worker");

    port.toggle_stack(ws_pane_2).expect("toggle stack off");
    let unstacked = port.ls().expect("ls restored from stack");
    let unstacked_ws = unstacked[0]
        .workspaces
        .iter()
        .find(|w| w.id == backend_tab_id)
        .expect("api-v2 workspace");
    assert_eq!(unstacked_ws.layout, "splits");

    port.close_pane(ws_pane_2).expect("close pane 2");
    port.focus_workspace(initial_tab_id)
        .expect("focus initial workspace");
    port.close_workspace(backend_tab_id)
        .expect("close api-v2 workspace");

    let final_ls = port.ls().expect("final ls");
    assert_eq!(final_ls[0].workspaces.len(), 1);
    assert_eq!(final_ls[0].workspaces[0].id, initial_tab_id);

    // 4. Verify real ~/.config/kitty/kitty.conf was never touched.
    let real_mtime_after = real_user_kitty_conf
        .as_ref()
        .and_then(|p| fs::metadata(p).ok())
        .and_then(|m| m.modified().ok());
    assert_eq!(real_mtime_before, real_mtime_after);
}
