use std::path::PathBuf;

use tempfile::TempDir;
use tony_the_cat::config::RuntimePaths;
use tony_the_cat::launcher::{LaunchOptions, build_daemon_args, build_launch_plan};

#[test]
fn launcher_builds_dedicated_kitty_os_window_command_with_layered_config_and_socket() {
    let temp = TempDir::new().expect("tempdir");
    let paths = RuntimePaths {
        user_config_dir: temp.path().join("xdg_config"),
        runtime_base_dir: temp.path().join("xdg_runtime"),
        session_id: "sess-1".into(),
    };
    let opts = LaunchOptions {
        directory: Some(PathBuf::from("/tmp/project")),
        headless: true,
        kitty_bin: "kitty".into(),
        socket_override: None,
    };

    let plan = build_launch_plan(&paths, &opts).expect("build launch plan");

    assert_eq!(plan.program, "kitty");
    assert!(plan.args.contains(&"--app-id=tony-the-cat".to_string()));
    assert!(plan.args.contains(&"--title=Tony The Cat".to_string()));
    assert!(plan.args.contains(&"--start-as=hidden".to_string()));
    assert!(plan.args.contains(&"--directory=/tmp/project".to_string()));
    assert!(plan.args.contains(&format!(
        "--listen-on=unix:{}",
        plan.session.socket_path.display()
    )));
    assert!(
        plan.session
            .daemon_socket_path
            .starts_with(temp.path().join("xdg_runtime"))
    );

    let c_idx = plan
        .args
        .iter()
        .position(|a| a == "-c")
        .expect("-c flag present");
    assert_eq!(
        plan.args[c_idx + 1],
        plan.session.config_path.display().to_string()
    );

    let daemon_args = build_daemon_args(
        &plan,
        Some(&temp.path().join("workspaces.toml")),
        Some(&PathBuf::from("/usr/local/bin/kpm-ui")),
        Some(&PathBuf::from("/tmp/project")),
    );
    assert!(daemon_args.contains(&"--socket".to_string()));
    assert!(daemon_args.contains(&plan.session.daemon_socket_path.display().to_string()));
    assert!(daemon_args.contains(&"--kitty-socket".to_string()));
    assert!(daemon_args.contains(&plan.session.socket_path.display().to_string()));
    assert!(daemon_args.contains(&"--ui-bin".to_string()));
    assert!(daemon_args.contains(&"/usr/local/bin/kpm-ui".to_string()));
    assert!(daemon_args.contains(&"--config".to_string()));
    assert!(daemon_args.contains(&"--default-dir".to_string()));
}
