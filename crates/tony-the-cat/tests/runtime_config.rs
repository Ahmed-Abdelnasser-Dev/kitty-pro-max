use std::fs;
use std::path::Path;
use std::process::Command;

use tempfile::TempDir;
use tony_the_cat::config::{
    RuntimePaths, prepare_runtime_session, render_runtime_kitty_conf,
    render_runtime_kitty_conf_with_ctl,
};

#[test]
fn layered_config_includes_user_conf_first_and_layers_cockpit_settings() {
    let temp = TempDir::new().expect("tempdir");
    let user_kitty_dir = temp.path().join("xdg_config").join("kitty");
    fs::create_dir_all(&user_kitty_dir).expect("create user kitty dir");
    let user_conf = user_kitty_dir.join("kitty.conf");
    let original_user_conf = "font_family JetBrainsMono Nerd Font\nfont_size 12.5\n";
    fs::write(&user_conf, original_user_conf).expect("write user conf");

    let runtime_dir = temp.path().join("xdg_runtime");
    let session = prepare_runtime_session(&RuntimePaths {
        user_config_dir: temp.path().join("xdg_config"),
        runtime_base_dir: runtime_dir.clone(),
        session_id: "test-session".into(),
    })
    .expect("prepare runtime session");

    assert!(session.config_path.starts_with(&runtime_dir));
    assert!(session.socket_path.starts_with(&runtime_dir));
    assert!(session.config_path.exists());

    let generated = fs::read_to_string(&session.config_path).expect("read generated config");
    let include_line = format!("include {}", user_conf.display());
    let include_pos = generated
        .find(&include_line)
        .expect("includes user kitty.conf");
    let rc_pos = generated
        .find("allow_remote_control ")
        .expect("layers allow_remote_control");
    assert!(include_pos < rc_pos, "user config must be included first");

    assert!(generated.contains(&format!("listen_on unix:{}", session.socket_path.display())));
    assert!(generated.contains("enabled_layouts splits,stack"));
    assert!(generated.contains("tab_bar_style hidden"));
    assert!(generated.contains("window_title_bar top"));
    assert!(generated.contains("window_title_bar_min_windows 2"));
    assert!(generated.contains("draw_minimal_borders yes"));

    // User config remains untouched.
    assert_eq!(
        fs::read_to_string(&user_conf).expect("re-read user conf"),
        original_user_conf
    );
}

#[test]
fn layered_config_omits_include_when_user_conf_does_not_exist() {
    let temp = TempDir::new().expect("tempdir");
    let runtime_dir = temp.path().join("xdg_runtime");
    let session = prepare_runtime_session(&RuntimePaths {
        user_config_dir: temp.path().join("missing_xdg_config"),
        runtime_base_dir: runtime_dir,
        session_id: "no-user-conf".into(),
    })
    .expect("prepare runtime session without user conf");

    let generated = fs::read_to_string(&session.config_path).expect("read generated config");
    assert!(!generated.contains("include "));
    assert!(generated.contains("enabled_layouts splits,stack"));

    let rendered = render_runtime_kitty_conf(None, &session.socket_path);
    assert!(!rendered.contains("include "));
}

#[test]
fn layered_config_emits_global_cockpit_keybindings_parsable_by_kitty_0_51() {
    let temp = TempDir::new().expect("tempdir");
    let kitty_sock = temp.path().join("kitty.sock");
    let daemon_sock = temp.path().join("daemon with spaces.sock");
    let ctl_bin = Path::new("/tmp/bin dir/tony-the-cat");

    let rendered = render_runtime_kitty_conf_with_ctl(None, &kitty_sock, &daemon_sock, ctl_bin);
    assert!(rendered.contains("map ctrl+alt+1 remote_control focus-window --match title:^rail$"));
    assert!(rendered.contains("map ctrl+alt+2 remote_control focus-window --match title:^topbar$"));
    assert!(rendered.contains("map ctrl+alt+3 remote_control focus-window --match title:^dock$"));
    assert!(rendered.contains("map ctrl+alt+r launch --type=background"));
    assert!(rendered.contains("toggle-resources"));
    assert!(rendered.contains("layout 70/30"));
    assert!(rendered.contains("layout 50/50"));
    assert!(rendered.contains("layout focus"));
    assert!(rendered.contains("next-workspace"));
    assert!(rendered.contains("prev-workspace"));

    // Verify rendered config also includes bindings via 2-arg helper.
    let basic = render_runtime_kitty_conf(None, &kitty_sock);
    assert!(basic.contains("map ctrl+alt+1 remote_control focus-window --match title:^rail$"));
    assert!(basic.contains("toggle-resources"));

    // If real Kitty is installed, verify Kitty 0.51 parses the exact generated config without error.
    if Command::new("kitty")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        let conf_path = temp.path().join("cockpit.conf");
        fs::write(&conf_path, &rendered).expect("write conf");
        let output = Command::new("kitty")
            .args([
                "+runpy",
                "import sys; from kitty.config import load_config; load_config(sys.argv[1])",
                conf_path.to_str().expect("utf8 path"),
            ])
            .output()
            .expect("run kitty +runpy");
        assert!(
            output.status.success(),
            "kitty +runpy failed to parse generated config: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
