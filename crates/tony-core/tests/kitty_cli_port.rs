use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;

use tony_core::{
    CommandOutput, DockEdge, DockSize, KittyCliPort, KittyError, KittyPort, LaunchDockRequest,
    LaunchPaneRequest, LaunchWorkspaceRequest, LayoutPreset, ProcessRunner, SplitLocation,
};

struct StubRunner {
    calls: Mutex<Vec<(String, Vec<String>)>>,
    responses: Mutex<VecDeque<Result<CommandOutput, std::io::Error>>>,
}

impl StubRunner {
    fn with_responses(responses: Vec<Result<CommandOutput, std::io::Error>>) -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            responses: Mutex::new(responses.into()),
        }
    }

    fn calls(&self) -> Vec<(String, Vec<String>)> {
        self.calls.lock().expect("calls mutex").clone()
    }
}

impl ProcessRunner for StubRunner {
    fn run(&self, program: &str, args: &[String]) -> Result<CommandOutput, std::io::Error> {
        self.calls
            .lock()
            .expect("calls mutex")
            .push((program.to_string(), args.to_vec()));
        self.responses
            .lock()
            .expect("responses mutex")
            .pop_front()
            .expect("stubbed response available")
    }
}

fn ok(stdout: &str) -> Result<CommandOutput, std::io::Error> {
    Ok(CommandOutput {
        status_code: Some(0),
        stdout: stdout.to_string(),
        stderr: String::new(),
    })
}

#[test]
fn kitty_cli_port_parses_ls_json_from_kitty_0_51() {
    let sample_ls = r#"
[
  {
    "id": 1,
    "is_active": true,
    "is_focused": true,
    "wm_class": "tony-the-cat",
    "wm_name": "Tony The Cat",
    "tabs": [
      {
        "id": 10,
        "title": "tony-the-cat",
        "title_overridden": true,
        "is_active": true,
        "is_focused": true,
        "layout": "splits",
        "enabled_layouts": ["splits", "stack"],
        "windows": [
          {
            "id": 42,
            "title": "Shell",
            "title_overridden": true,
            "is_active": true,
            "is_focused": true,
            "is_self": false,
            "pid": 12345,
            "cwd": "/home/fakemc/work",
            "cmdline": ["zsh"],
            "foreground_processes": [
              {
                "pid": 12345,
                "cwd": "/home/fakemc/work",
                "cmdline": ["zsh"]
              }
            ],
            "at_prompt": true,
            "in_alternate_screen": false
          },
          {
            "id": 43,
            "title": "btop",
            "title_overridden": false,
            "is_active": false,
            "is_focused": false,
            "is_self": false,
            "pid": 12346,
            "cwd": "/home/fakemc/work",
            "cmdline": ["zsh"],
            "foreground_processes": [
              {
                "pid": 12999,
                "cwd": "/home/fakemc/work",
                "cmdline": ["btop"]
              }
            ],
            "at_prompt": false,
            "in_alternate_screen": true
          }
        ]
      }
    ]
  }
]
"#;

    let runner = StubRunner::with_responses(vec![ok(sample_ls)]);
    let port = KittyCliPort::with_runner("/run/user/1000/tony.sock", "kitty", runner);

    let os_windows = port.ls().expect("ls parses cleanly");
    assert_eq!(os_windows.len(), 1);
    assert_eq!(os_windows[0].wm_class, "tony-the-cat");
    assert_eq!(os_windows[0].workspaces.len(), 1);
    let ws = &os_windows[0].workspaces[0];
    assert_eq!(ws.id, 10);
    assert_eq!(ws.layout, "splits");
    assert_eq!(ws.panes.len(), 2);
    assert!(!ws.panes[0].has_active_child_process());
    assert!(ws.panes[1].has_active_child_process());

    let calls = port.runner().calls();
    assert_eq!(
        calls[0],
        (
            "kitty".into(),
            vec![
                "@".into(),
                "--to".into(),
                "unix:/run/user/1000/tony.sock".into(),
                "ls".into()
            ]
        )
    );
}

#[test]
fn kitty_cli_port_builds_remote_control_commands_and_handles_errors() {
    let runner = StubRunner::with_responses(vec![
        ok("55\n"), // launch_workspace
        ok("56\n"), // launch_pane
        ok("57\n"), // launch_dock
        ok(""),     // focus_workspace
        ok(""),     // focus_pane
        ok(""),     // rename_workspace
        ok(""),     // rename_pane
        ok(""),     // set_split_bias -> focus_pane
        ok(""),     // set_split_bias -> action
        ok(""),     // toggle_stack
        ok(""),     // swap_main -> focus_pane
        ok(""),     // swap_main -> move_window_to_top
        ok(""),     // set_layout_preset -> goto-layout
        ok(""),     // set_layout_preset -> focus_pane
        ok(""),     // set_layout_preset -> action bias
        ok(""),     // close_pane
        ok(""),     // close_workspace
        Ok(CommandOutput {
            status_code: Some(1),
            stdout: String::new(),
            stderr: "No matching window".into(),
        }),
    ]);

    let port = KittyCliPort::with_runner("/tmp/tony.sock", "kitty", runner);

    let ws_win = port
        .launch_workspace(&LaunchWorkspaceRequest {
            title: "mobile".into(),
            cwd: Some(PathBuf::from("/tmp/mobile")),
            pane_title: Some("Shell".into()),
            command: vec!["zsh".into()],
            env: vec![("TONY_ROLE".into(), "shell".into())],
            keep_focus: true,
        })
        .expect("launch_workspace");
    assert_eq!(ws_win, 55);

    let pane_win = port
        .launch_pane(&LaunchPaneRequest {
            tab_id: 10,
            title: Some("Claude".into()),
            cwd: Some(PathBuf::from("/tmp/mobile")),
            location: SplitLocation::VSplit,
            bias_percent: Some(30),
            command: vec!["claude".into()],
            env: vec![],
            keep_focus: false,
        })
        .expect("launch_pane");
    assert_eq!(pane_win, 56);

    let dock_win = port
        .launch_dock(&LaunchDockRequest {
            edge: DockEdge::Bottom,
            size: DockSize::Cells(1),
            skip_focus: true,
            title: Some("dock".into()),
            cwd: None,
            command: vec!["tony-ui".into()],
            env: vec![],
        })
        .expect("launch_dock");
    assert_eq!(dock_win, 57);

    port.focus_workspace(10).expect("focus_workspace");
    port.focus_pane(56).expect("focus_pane");
    port.rename_workspace(10, "app").expect("rename_workspace");
    port.rename_pane(56, "Claude 1").expect("rename_pane");
    port.set_split_bias(55, 70).expect("set_split_bias");
    port.toggle_stack(55).expect("toggle_stack");
    port.swap_main(56).expect("swap_main");
    port.set_layout_preset(10, 56, LayoutPreset::Split70_30)
        .expect("set_layout_preset");
    port.close_pane(56).expect("close_pane");
    port.close_workspace(10).expect("close_workspace");

    let err = port
        .close_pane(999)
        .expect_err("non-zero exit returns error");
    assert!(
        matches!(err, KittyError::NotFound { kind: "pane", id: 999 }),
        "expected NotFound(pane, 999), got {err:?}"
    );

    let calls = port.runner().calls();
    assert_eq!(
        calls[0].1,
        vec![
            "@",
            "--to",
            "unix:/tmp/tony.sock",
            "launch",
            "--type=tab",
            "--tab-title=mobile",
            "--window-title=Shell",
            "--cwd=/tmp/mobile",
            "--env",
            "TONY_ROLE=shell",
            "--keep-focus",
            "zsh",
        ]
    );
    assert_eq!(
        calls[1].1,
        vec![
            "@",
            "--to",
            "unix:/tmp/tony.sock",
            "launch",
            "--type=window",
            "-m",
            "id:10",
            "--location=vsplit",
            "--bias=30",
            "--window-title=Claude",
            "--cwd=/tmp/mobile",
            "claude",
        ]
    );
    assert_eq!(
        calls[2].1,
        vec![
            "@",
            "--to",
            "unix:/tmp/tony.sock",
            "launch",
            "--type=os-window-dock",
            "--dock-edge=bottom",
            "--dock-size=1",
            "--dock-skip-focus",
            "--window-title=dock",
            "tony-ui",
        ]
    );
    assert_eq!(
        calls[12].1,
        vec![
            "@",
            "--to",
            "unix:/tmp/tony.sock",
            "goto-layout",
            "-m",
            "id:10",
            "splits",
        ]
    );
    assert_eq!(
        calls[14].1,
        vec![
            "@",
            "--to",
            "unix:/tmp/tony.sock",
            "action",
            "-m",
            "id:56",
            "layout_action",
            "bias",
            "70",
        ]
    );
}

fn err_out(stderr: &str) -> Result<CommandOutput, std::io::Error> {
    Ok(CommandOutput {
        status_code: Some(1),
        stdout: String::new(),
        stderr: stderr.to_string(),
    })
}

#[test]
fn kitty_cli_port_maps_not_found_stderr_to_kitty_error_not_found() {
    let runner = StubRunner::with_responses(vec![
        err_out("No matching tab for expression: id:101"),
        err_out("No matching window for expression: id:202"),
        err_out("No matching window"),
        err_out("No matching tab"),
        err_out("Tab not found"),
        err_out("Window not found"),
        err_out("No matching window for expression: id:206"), // set_split_bias -> focus_pane
        ok(""),                                               // set_split_bias (second call) -> focus_pane succeeds
        err_out("No matching window for expression: id:207"), // set_split_bias (second call) -> action fails
        err_out("No matching window for expression: id:208"), // toggle_stack
        err_out("No matching window for expression: id:209"), // swap_main -> focus_pane
        ok(""),                                               // swap_main (second call) -> focus_pane succeeds
        err_out("No matching window for expression: id:210"), // swap_main (second call) -> action fails
        err_out("remote control disabled"),                   // unrelated error stays CommandFailed
    ]);
    let port = KittyCliPort::with_runner("/tmp/tony.sock", "kitty", runner);

    assert!(matches!(
        port.focus_workspace(101),
        Err(KittyError::NotFound {
            kind: "workspace",
            id: 101
        })
    ));
    assert!(matches!(
        port.focus_pane(202),
        Err(KittyError::NotFound {
            kind: "pane",
            id: 202
        })
    ));
    assert!(matches!(
        port.close_pane(203),
        Err(KittyError::NotFound {
            kind: "pane",
            id: 203
        })
    ));
    assert!(matches!(
        port.close_workspace(104),
        Err(KittyError::NotFound {
            kind: "workspace",
            id: 104
        })
    ));
    assert!(matches!(
        port.rename_workspace(105, "new"),
        Err(KittyError::NotFound {
            kind: "workspace",
            id: 105
        })
    ));
    assert!(matches!(
        port.rename_pane(205, "new"),
        Err(KittyError::NotFound {
            kind: "pane",
            id: 205
        })
    ));
    assert!(matches!(
        port.set_split_bias(206, 70),
        Err(KittyError::NotFound {
            kind: "pane",
            id: 206
        })
    ));
    assert!(matches!(
        port.set_split_bias(207, 70),
        Err(KittyError::NotFound {
            kind: "pane",
            id: 207
        })
    ));
    assert!(matches!(
        port.toggle_stack(208),
        Err(KittyError::NotFound {
            kind: "pane",
            id: 208
        })
    ));
    assert!(matches!(
        port.swap_main(209),
        Err(KittyError::NotFound {
            kind: "pane",
            id: 209
        })
    ));
    assert!(matches!(
        port.swap_main(210),
        Err(KittyError::NotFound {
            kind: "pane",
            id: 210
        })
    ));
    assert!(matches!(
        port.focus_pane(999),
        Err(KittyError::CommandFailed { .. })
    ));
}
