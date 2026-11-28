use std::path::PathBuf;

use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use kpm_core::{
    CockpitSnapshot, ConfirmTarget, DaemonCommand, DaemonResponse, FolderSuggestion, LayoutPreset,
    PaneRole, PaneState, PaneTarget, WorkspaceState,
};
use kpm_ui::rail::{RailAction, RailApp};
use kpm_ui::theme::Theme;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;

fn sample_snapshot() -> CockpitSnapshot {
    CockpitSnapshot {
        revision: 1,
        active_workspace_id: Some("ws-1".into()),
        workspaces: vec![
            WorkspaceState {
                id: "ws-1".into(),
                name: "portfolio".into(),
                root_dir: PathBuf::from("/home/user/Programming/portfolio"),
                kitty_tab_id: Some(1),
                layout: LayoutPreset::Split70_30,
                is_active: true,
                panes: vec![PaneState {
                    id: "pane-1".into(),
                    title: "Shell".into(),
                    role: PaneRole::Shell,
                    kitty_window_id: Some(2),
                    cwd: Some(PathBuf::from("/home/user/Programming/portfolio")),
                    is_active: true,
                    is_focused: true,
                    has_active_child: false,
                }],
            },
            WorkspaceState {
                id: "ws-2".into(),
                name: "Fake MC Studio".into(),
                root_dir: PathBuf::from("/home/user/Projects/Fake MC Studio"),
                kitty_tab_id: Some(2),
                layout: LayoutPreset::Split50_50,
                is_active: false,
                panes: vec![],
            },
        ],
        folder_suggestions: vec![
            FolderSuggestion {
                name: "Fake MC Studio".into(),
                path: PathBuf::from("/home/user/Projects/Fake MC Studio"),
                source_root: "Projects".into(),
            },
            FolderSuggestion {
                name: "side projects".into(),
                path: PathBuf::from("/home/user/Programming/side projects"),
                source_root: "Programming".into(),
            },
            FolderSuggestion {
                name: "terminal".into(),
                path: PathBuf::from("/home/user/Programming/terminal"),
                source_root: "Programming".into(),
            },
        ],
        telemetry: None,
    }
}

fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
    let buf = terminal.backend().buffer();
    let mut lines = Vec::new();
    for y in 0..buf.area.height {
        let mut row = String::new();
        for x in 0..buf.area.width {
            row.push_str(buf[(x, y)].symbol());
        }
        lines.push(row);
    }
    lines.join("\n")
}

fn find_text_coords(terminal: &Terminal<TestBackend>, needle: &str) -> (u16, u16) {
    let buf = terminal.backend().buffer();
    for y in 0..buf.area.height {
        let mut row = String::new();
        for x in 0..buf.area.width {
            row.push_str(buf[(x, y)].symbol());
        }
        if let Some(byte_idx) = row.find(needle) {
            let col = row[..byte_idx].chars().count() as u16;
            return (col, y);
        }
    }
    panic!(
        "could not find {needle:?} in rendered frame:\n{}",
        buffer_text(terminal)
    );
}

fn left_click(x: u16, y: u16) -> Event {
    Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    })
}

fn right_click(x: u16, y: u16) -> Event {
    Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Right),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    })
}

fn key(code: KeyCode) -> Event {
    Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn render(terminal: &mut Terminal<TestBackend>, app: &mut RailApp) {
    terminal
        .draw(|frame| app.render(frame, frame.area()))
        .expect("draw rail");
}

#[test]
fn renders_monochrome_rail_and_switches_workspace_on_left_click() {
    let mut terminal = Terminal::new(TestBackend::new(26, 20)).expect("test terminal");
    let mut app = RailApp::new(Theme::default_with_color(true));
    app.apply_response(DaemonResponse::Snapshot(sample_snapshot()));

    render(&mut terminal, &mut app);
    let frame_text = buffer_text(&terminal);
    assert!(frame_text.contains("WORKSPACES"));
    assert!(frame_text.contains("portfolio"));
    assert!(frame_text.contains("Fake MC Studio"));
    assert!(frame_text.contains("+ New workspace"));

    // Chrome surface uses terminal-inherited Reset background.
    let bg = terminal.backend().buffer()[(0, 0)].bg;
    assert_eq!(bg, ratatui::style::Color::Reset);

    // Left-click the second workspace row -> emits SwitchWorkspace("ws-2").
    let (x, y) = find_text_coords(&terminal, "Fake MC Studio");
    let action = app.handle_event(left_click(x, y));
    assert_eq!(
        action,
        RailAction::SendCommand(DaemonCommand::SwitchWorkspace {
            workspace_id: "ws-2".into()
        })
    );
}

#[test]
fn new_workspace_button_opens_seeded_form_and_creates_with_basename_or_custom_name() {
    let mut terminal = Terminal::new(TestBackend::new(26, 24)).expect("test terminal");
    let mut app = RailApp::new(Theme::default_with_color(true));
    app.apply_response(DaemonResponse::Snapshot(sample_snapshot()));
    render(&mut terminal, &mut app);

    // Click "+ New workspace" button.
    let (x, y) = find_text_coords(&terminal, "+ New workspace");
    assert_eq!(app.handle_event(left_click(x, y)), RailAction::None);

    render(&mut terminal, &mut app);
    let form_text = buffer_text(&terminal);
    assert!(form_text.contains("Folder"));
    assert!(form_text.contains("Name"));
    assert!(form_text.contains("side projects"));
    assert!(form_text.contains("terminal"));

    // Case A: Type arbitrary path directly, leave Name blank -> Create emits name: None.
    for ch in "/tmp/my-custom-app".chars() {
        app.handle_event(key(KeyCode::Char(ch)));
    }
    let action = app.handle_event(key(KeyCode::Enter));
    assert_eq!(
        action,
        RailAction::SendCommand(DaemonCommand::CreateWorkspace {
            root_dir: PathBuf::from("/tmp/my-custom-app"),
            name: None,
        })
    );
    app.apply_response(DaemonResponse::Ok);

    // Case B: Open again via 'n', click seeded folder "side projects", Tab to Name, enter custom name.
    app.handle_event(key(KeyCode::Char('n')));
    render(&mut terminal, &mut app);
    let (sx, sy) = find_text_coords(&terminal, "side projects");
    app.handle_event(left_click(sx, sy));

    // Switch to Name field with Tab and type custom name (including 'n' and 'q' to ensure no global shortcut hijacks typing).
    app.handle_event(key(KeyCode::Tab));
    for ch in "notes-qt".chars() {
        assert_eq!(app.handle_event(key(KeyCode::Char(ch))), RailAction::None);
    }
    let action = app.handle_event(key(KeyCode::Enter));
    assert_eq!(
        action,
        RailAction::SendCommand(DaemonCommand::CreateWorkspace {
            root_dir: PathBuf::from("/home/user/Programming/side projects"),
            name: Some("notes-qt".into()),
        })
    );
}

#[test]
fn keyboard_navigation_duplicates_switching_and_creation_and_handles_zero_area() {
    let mut terminal = Terminal::new(TestBackend::new(26, 22)).expect("test terminal");
    let mut app = RailApp::new(Theme::no_color());
    app.apply_response(DaemonResponse::Snapshot(sample_snapshot()));

    // Zero-sized render area never panics.
    terminal
        .draw(|frame| app.render(frame, Rect::new(0, 0, 0, 0)))
        .expect("zero area draw");

    render(&mut terminal, &mut app);

    // Down -> selects pane-1 ("Shell") inside active ws-1, Enter -> focuses pane-1.
    app.handle_event(key(KeyCode::Down));
    assert_eq!(
        app.handle_event(key(KeyCode::Enter)),
        RailAction::SendCommand(DaemonCommand::FocusPane {
            pane_id: "pane-1".into()
        })
    );

    // Down -> selects ws-2 ("Fake MC Studio"), Enter -> switches to ws-2.
    app.handle_event(key(KeyCode::Down));
    assert_eq!(
        app.handle_event(key(KeyCode::Enter)),
        RailAction::SendCommand(DaemonCommand::SwitchWorkspace {
            workspace_id: "ws-2".into()
        })
    );

    // Down again -> selects "+ New workspace", Enter -> opens inline creation form.
    app.handle_event(key(KeyCode::Down));
    assert_eq!(app.handle_event(key(KeyCode::Enter)), RailAction::None);
    render(&mut terminal, &mut app);
    assert!(buffer_text(&terminal).contains("Folder"));

    // Down twice inside form -> picks 2nd suggestion ("side projects"), Enter -> creates with blank name.
    app.handle_event(key(KeyCode::Down));
    app.handle_event(key(KeyCode::Down));
    assert_eq!(
        app.handle_event(key(KeyCode::Enter)),
        RailAction::SendCommand(DaemonCommand::CreateWorkspace {
            root_dir: PathBuf::from("/home/user/Programming/side projects"),
            name: None,
        })
    );

    // Esc cancels inline form cleanly.
    app.handle_event(key(KeyCode::Esc));
    render(&mut terminal, &mut app);
    assert!(!buffer_text(&terminal).contains("Create"));
}

#[test]
fn keeps_selected_item_visible_on_short_viewport_and_preserves_form_on_error() {
    let mut terminal = Terminal::new(TestBackend::new(22, 8)).expect("short terminal");
    let mut app = RailApp::new(Theme::default_with_color(true));
    let mut snap = sample_snapshot();
    snap.workspaces = (1..=6)
        .map(|i| WorkspaceState {
            id: format!("ws-{i}"),
            name: format!("project-{i}"),
            root_dir: PathBuf::from(format!("/tmp/project-{i}")),
            kitty_tab_id: Some(i as u64),
            layout: LayoutPreset::Split70_30,
            is_active: i == 1,
            panes: vec![],
        })
        .collect();
    app.apply_response(DaemonResponse::Snapshot(snap));

    // Move Down to project-6 and "+ New workspace" in a 8-row terminal (body has only 5 rows).
    for _ in 0..5 {
        app.handle_event(key(KeyCode::Down));
    }
    render(&mut terminal, &mut app);
    assert!(buffer_text(&terminal).contains("project-6"));

    app.handle_event(key(KeyCode::Down));
    render(&mut terminal, &mut app);
    assert!(buffer_text(&terminal).contains("New workspace"));

    // Open form, submit empty -> inline error shown and form remains open.
    app.handle_event(key(KeyCode::Enter));
    app.handle_event(key(KeyCode::Enter));
    render(&mut terminal, &mut app);
    let text = buffer_text(&terminal);
    assert!(text.contains("Folder"));
    assert!(text.contains("!"));

    // Daemon error also preserves form input.
    for ch in "/tmp/bad".chars() {
        app.handle_event(key(KeyCode::Char(ch)));
    }
    app.apply_response(DaemonResponse::Error {
        message: "bad path".into(),
    });
    render(&mut terminal, &mut app);
    let text = buffer_text(&terminal);
    assert!(text.contains("bad path"));
    assert!(text.contains("/tmp/bad"));
}

fn multi_pane_snapshot() -> CockpitSnapshot {
    let mut snap = sample_snapshot();
    snap.workspaces[0].panes = vec![
        PaneState {
            id: "pane-1".into(),
            title: "Shell".into(),
            role: PaneRole::Shell,
            kitty_window_id: Some(2),
            cwd: Some(PathBuf::from("/home/user/Programming/portfolio")),
            is_active: true,
            is_focused: true,
            has_active_child: false,
        },
        PaneState {
            id: "pane-2".into(),
            title: "Claude".into(),
            role: PaneRole::Claude,
            kitty_window_id: Some(3),
            cwd: Some(PathBuf::from("/home/user/Programming/portfolio")),
            is_active: false,
            is_focused: false,
            has_active_child: true,
        },
        PaneState {
            id: "pane-3".into(),
            title: "Gemini".into(),
            role: PaneRole::Gemini,
            kitty_window_id: Some(4),
            cwd: Some(PathBuf::from("/home/user/Programming/portfolio")),
            is_active: false,
            is_focused: false,
            has_active_child: false,
        },
        PaneState {
            id: "pane-4".into(),
            title: "Codex".into(),
            role: PaneRole::Codex,
            kitty_window_id: Some(5),
            cwd: Some(PathBuf::from("/home/user/Programming/portfolio")),
            is_active: false,
            is_focused: false,
            has_active_child: false,
        },
    ];
    snap.workspaces[1].panes = vec![PaneState {
        id: "pane-9".into(),
        title: "Hidden Pane".into(),
        role: PaneRole::Shell,
        kitty_window_id: Some(9),
        cwd: None,
        is_active: false,
        is_focused: false,
        has_active_child: false,
    }];
    snap
}

#[test]
fn active_workspace_expands_panes_with_role_icons_ascii_fallback_and_left_click_focus() {
    let mut terminal = Terminal::new(TestBackend::new(26, 20)).expect("test terminal");
    let mut app = RailApp::new(Theme::default_with_color(true));
    app.apply_response(DaemonResponse::Snapshot(multi_pane_snapshot()));

    render(&mut terminal, &mut app);
    let unicode_frame = buffer_text(&terminal);
    assert!(unicode_frame.contains("Shell"));
    assert!(unicode_frame.contains("Claude"));
    assert!(unicode_frame.contains("Gemini"));
    assert!(unicode_frame.contains("Codex"));
    assert!(!unicode_frame.contains("Hidden Pane"));

    let shell_icon = Theme::default_with_color(true).pane_role_icon(&PaneRole::Shell);
    let claude_icon = Theme::default_with_color(true).pane_role_icon(&PaneRole::Claude);
    assert!(unicode_frame.contains(shell_icon));
    assert!(unicode_frame.contains(claude_icon));

    // Role icons have distinct foreground colors on Reset surface.
    let (ix, iy) = find_text_coords(&terminal, claude_icon);
    let cell = &terminal.backend().buffer()[(ix, iy)];
    assert_ne!(cell.fg, ratatui::style::Color::Reset);
    assert_eq!(cell.bg, ratatui::style::Color::Reset);

    // Left-clicking Claude pane emits FocusPane("pane-2").
    let (cx, cy) = find_text_coords(&terminal, "Claude");
    assert_eq!(
        app.handle_event(left_click(cx, cy)),
        RailAction::SendCommand(DaemonCommand::FocusPane {
            pane_id: "pane-2".into()
        })
    );

    // ASCII fallback mode renders ASCII role icons and markers.
    let mut ascii_app = RailApp::new(Theme::default_with_color(true).with_ascii(true));
    ascii_app.apply_response(DaemonResponse::Snapshot(multi_pane_snapshot()));
    render(&mut terminal, &mut ascii_app);
    let ascii_frame = buffer_text(&terminal);
    assert!(ascii_frame.contains("> Shell"));
    assert!(ascii_frame.contains("C Claude"));
    assert!(ascii_frame.contains("G Gemini"));
    assert!(ascii_frame.contains("X Codex"));
}

#[test]
fn right_click_workspace_context_menu_handles_new_rename_folder_and_add_pane() {
    let mut terminal = Terminal::new(TestBackend::new(26, 24)).expect("test terminal");
    let mut app = RailApp::new(Theme::default_with_color(true));
    app.apply_response(DaemonResponse::Snapshot(sample_snapshot()));
    render(&mut terminal, &mut app);

    // Right-click ws-2 ("Fake MC Studio") -> positioned Workspace context menu.
    let (wx, wy) = find_text_coords(&terminal, "Fake MC Studio");
    assert_eq!(app.handle_event(right_click(wx, wy)), RailAction::None);
    render(&mut terminal, &mut app);
    let menu_text = buffer_text(&terminal);
    assert!(menu_text.contains("New Workspace"));
    assert!(menu_text.contains("Rename"));
    assert!(menu_text.contains("Change Folder"));
    assert!(menu_text.contains("Add Pane"));
    assert!(menu_text.contains("Remove"));

    // Click "Add Pane" -> shows Shell, Claude, Gemini, Codex choices.
    let (ax, ay) = find_text_coords(&terminal, "Add Pane");
    assert_eq!(app.handle_event(left_click(ax, ay)), RailAction::None);
    render(&mut terminal, &mut app);
    let sub_text = buffer_text(&terminal);
    assert!(sub_text.contains("Shell"));
    assert!(sub_text.contains("Claude"));
    assert!(sub_text.contains("Gemini"));
    assert!(sub_text.contains("Codex"));

    // Click "Claude" -> emits AddPane for ws-2.
    let (cx, cy) = find_text_coords(&terminal, "Claude");
    assert_eq!(
        app.handle_event(left_click(cx, cy)),
        RailAction::SendCommand(DaemonCommand::AddPane {
            workspace_id: "ws-2".into(),
            role: PaneRole::Claude,
        })
    );
    render(&mut terminal, &mut app);
    assert!(!buffer_text(&terminal).contains("Gemini"));

    // Right-click ws-1 ("portfolio") -> click Rename -> inline edit with 'q' typing safely.
    let (px, py) = find_text_coords(&terminal, "portfolio");
    app.handle_event(right_click(px, py));
    render(&mut terminal, &mut app);
    let (rx, ry) = find_text_coords(&terminal, "Rename");
    app.handle_event(left_click(rx, ry));
    render(&mut terminal, &mut app);
    assert!(buffer_text(&terminal).contains("Rename"));

    for _ in 0.."portfolio".len() {
        app.handle_event(key(KeyCode::Backspace));
    }
    for ch in "q-app".chars() {
        assert_eq!(app.handle_event(key(KeyCode::Char(ch))), RailAction::None);
    }
    assert_eq!(
        app.handle_event(key(KeyCode::Enter)),
        RailAction::SendCommand(DaemonCommand::RenameWorkspace {
            workspace_id: "ws-1".into(),
            name: "q-app".into(),
        })
    );
    app.apply_response(DaemonResponse::Ok);

    // Right-click ws-1 -> Change Folder -> pick suggestion "terminal" -> Save.
    render(&mut terminal, &mut app);
    let (px, py) = find_text_coords(&terminal, "portfolio");
    app.handle_event(right_click(px, py));
    render(&mut terminal, &mut app);
    let (fx, fy) = find_text_coords(&terminal, "Change Folder");
    app.handle_event(left_click(fx, fy));
    render(&mut terminal, &mut app);
    assert!(buffer_text(&terminal).contains("terminal"));
    let (tx, ty) = find_text_coords(&terminal, "terminal");
    app.handle_event(left_click(tx, ty));
    assert_eq!(
        app.handle_event(key(KeyCode::Enter)),
        RailAction::SendCommand(DaemonCommand::ChangeWorkspaceFolder {
            workspace_id: "ws-1".into(),
            root_dir: PathBuf::from("/home/user/Programming/terminal"),
        })
    );
    app.apply_response(DaemonResponse::Ok);

    // Right-click ws-2 -> New Workspace opens NewWorkspace form.
    render(&mut terminal, &mut app);
    let (wx, wy) = find_text_coords(&terminal, "Fake MC Studio");
    app.handle_event(right_click(wx, wy));
    render(&mut terminal, &mut app);
    let (nx, ny) = find_text_coords(&terminal, "New Workspace");
    app.handle_event(left_click(nx, ny));
    render(&mut terminal, &mut app);
    assert!(buffer_text(&terminal).contains("Create"));
}

#[test]
fn right_click_pane_context_menu_handles_focus_rename_swap_main_and_magnify_restore() {
    let mut terminal = Terminal::new(TestBackend::new(26, 24)).expect("test terminal");
    let mut app = RailApp::new(Theme::default_with_color(true));
    let mut snap = multi_pane_snapshot();
    app.apply_response(DaemonResponse::Snapshot(snap.clone()));
    render(&mut terminal, &mut app);

    // Right-click "Claude" pane -> opens Pane context menu.
    let (cx, cy) = find_text_coords(&terminal, "Claude");
    assert_eq!(app.handle_event(right_click(cx, cy)), RailAction::None);
    render(&mut terminal, &mut app);
    let menu = buffer_text(&terminal);
    assert!(menu.contains("Focus"));
    assert!(menu.contains("Rename"));
    assert!(menu.contains("Swap Main"));
    assert!(menu.contains("Magnify"));
    assert!(menu.contains("Close"));

    // Left-click outside the menu (top header row 0,0) dismisses it.
    assert_eq!(app.handle_event(left_click(0, 0)), RailAction::None);
    render(&mut terminal, &mut app);
    assert!(!buffer_text(&terminal).contains("Swap Main"));

    // Right-click Claude -> Swap Main.
    let (cx, cy) = find_text_coords(&terminal, "Claude");
    app.handle_event(right_click(cx, cy));
    render(&mut terminal, &mut app);
    let (sx, sy) = find_text_coords(&terminal, "Swap Main");
    assert_eq!(
        app.handle_event(left_click(sx, sy)),
        RailAction::SendCommand(DaemonCommand::SwapMainPane {
            target: PaneTarget::new("ws-1", "pane-2"),
        })
    );

    // Right-click Claude -> Magnify.
    render(&mut terminal, &mut app);
    let (cx, cy) = find_text_coords(&terminal, "Claude");
    app.handle_event(right_click(cx, cy));
    render(&mut terminal, &mut app);
    let (mx, my) = find_text_coords(&terminal, "Magnify");
    assert_eq!(
        app.handle_event(left_click(mx, my)),
        RailAction::SendCommand(DaemonCommand::ToggleMagnifyPane {
            target: PaneTarget::new("ws-1", "pane-2"),
        })
    );

    // When layout becomes Focus, context menu label flips to "Restore".
    snap.workspaces[0].layout = LayoutPreset::Focus;
    app.apply_response(DaemonResponse::Snapshot(snap));
    render(&mut terminal, &mut app);
    let (cx, cy) = find_text_coords(&terminal, "Claude");
    app.handle_event(right_click(cx, cy));
    render(&mut terminal, &mut app);
    assert!(buffer_text(&terminal).contains("Restore"));
    let (rx, ry) = find_text_coords(&terminal, "Restore");
    assert_eq!(
        app.handle_event(left_click(rx, ry)),
        RailAction::SendCommand(DaemonCommand::ToggleMagnifyPane {
            target: PaneTarget::new("ws-1", "pane-2"),
        })
    );

    // Right-click Claude -> Focus.
    render(&mut terminal, &mut app);
    let (cx, cy) = find_text_coords(&terminal, "Claude");
    app.handle_event(right_click(cx, cy));
    render(&mut terminal, &mut app);
    let (fx, fy) = find_text_coords(&terminal, "Focus");
    assert_eq!(
        app.handle_event(left_click(fx, fy)),
        RailAction::SendCommand(DaemonCommand::FocusPane {
            pane_id: "pane-2".into(),
        })
    );

    // Right-click Claude -> Rename -> inline rename emits RenamePane.
    render(&mut terminal, &mut app);
    let (cx, cy) = find_text_coords(&terminal, "Claude");
    app.handle_event(right_click(cx, cy));
    render(&mut terminal, &mut app);
    let (nx, ny) = find_text_coords(&terminal, "Rename");
    app.handle_event(left_click(nx, ny));
    render(&mut terminal, &mut app);
    for _ in 0.."Claude".len() {
        app.handle_event(key(KeyCode::Backspace));
    }
    for ch in "Claude Pair".chars() {
        app.handle_event(key(KeyCode::Char(ch)));
    }
    assert_eq!(
        app.handle_event(key(KeyCode::Enter)),
        RailAction::SendCommand(DaemonCommand::RenamePane {
            target: PaneTarget::new("ws-1", "pane-2"),
            title: "Claude Pair".into(),
        })
    );
}

#[test]
fn confirmation_prompts_via_daemon_confirm_required_and_q_does_not_quit_rail() {
    let mut terminal = Terminal::new(TestBackend::new(26, 22)).expect("test terminal");
    let mut app = RailApp::new(Theme::default_with_color(true));
    app.apply_response(DaemonResponse::Snapshot(multi_pane_snapshot()));
    render(&mut terminal, &mut app);

    // Persistent chrome rail must ignore 'q' and only quit on Ctrl+C.
    assert_eq!(app.handle_event(key(KeyCode::Char('q'))), RailAction::None);
    assert_eq!(
        app.handle_event(Event::Key(KeyEvent::new(
            KeyCode::Char('c'),
            KeyModifiers::CONTROL
        ))),
        RailAction::Quit
    );

    // 1. Idle pane ("Shell") dispatches ClosePane with force=false directly to daemon.
    let (sx, sy) = find_text_coords(&terminal, "Shell");
    app.handle_event(right_click(sx, sy));
    render(&mut terminal, &mut app);
    let (cx, cy) = find_text_coords(&terminal, "Close");
    assert_eq!(
        app.handle_event(left_click(cx, cy)),
        RailAction::SendCommand(DaemonCommand::ClosePane {
            target: PaneTarget::new("ws-1", "pane-1"),
            force: false,
        })
    );
    render(&mut terminal, &mut app);
    assert!(!buffer_text(&terminal).contains("Confirm"));

    // 2. Active-child pane ("Claude") ALSO dispatches ClosePane { force: false } to daemon (no local has_active_child check).
    let (clx, cly) = find_text_coords(&terminal, "Claude");
    app.handle_event(right_click(clx, cly));
    render(&mut terminal, &mut app);
    let (cx, cy) = find_text_coords(&terminal, "Close");
    assert_eq!(
        app.handle_event(left_click(cx, cy)),
        RailAction::SendCommand(DaemonCommand::ClosePane {
            target: PaneTarget::new("ws-1", "pane-2"),
            force: false,
        })
    );
    // Daemon responds with ConfirmRequired -> opens confirmation modal.
    app.apply_response(DaemonResponse::ConfirmRequired {
        target: ConfirmTarget::Pane {
            workspace_id: "ws-1".into(),
            pane_id: "pane-2".into(),
        },
        reason: "Pane 'Claude' has an active running process".into(),
    });
    render(&mut terminal, &mut app);
    let modal = buffer_text(&terminal);
    assert!(modal.contains("Claude"));
    assert!(modal.contains("[Confirm]"));
    assert!(modal.contains("[Cancel]"));

    // Cancel aborts cleanly.
    let (can_x, can_y) = find_text_coords(&terminal, "[Cancel]");
    assert_eq!(app.handle_event(left_click(can_x, can_y)), RailAction::None);
    render(&mut terminal, &mut app);
    assert!(!buffer_text(&terminal).contains("[Confirm]"));

    // 3. Removing workspace ws-1 dispatches RemoveWorkspace { force: false }; ConfirmRequired -> modal -> Confirm emits force=true.
    let (wx, wy) = find_text_coords(&terminal, "portfolio");
    app.handle_event(right_click(wx, wy));
    render(&mut terminal, &mut app);
    let (rx, ry) = find_text_coords(&terminal, "Remove");
    assert_eq!(
        app.handle_event(left_click(rx, ry)),
        RailAction::SendCommand(DaemonCommand::RemoveWorkspace {
            workspace_id: "ws-1".into(),
            force: false,
        })
    );
    app.apply_response(DaemonResponse::ConfirmRequired {
        target: ConfirmTarget::Workspace {
            workspace_id: "ws-1".into(),
        },
        reason: "Workspace 'portfolio' has active running processes".into(),
    });
    render(&mut terminal, &mut app);
    assert!(buffer_text(&terminal).contains("[Confirm]"));

    let (ok_x, ok_y) = find_text_coords(&terminal, "[Confirm]");
    assert_eq!(
        app.handle_event(left_click(ok_x, ok_y)),
        RailAction::SendCommand(DaemonCommand::RemoveWorkspace {
            workspace_id: "ws-1".into(),
            force: true,
        })
    );
    app.apply_response(DaemonResponse::Ok);

    // 4. Removing idle workspace ws-2 dispatches force=false.
    render(&mut terminal, &mut app);
    let (w2x, w2y) = find_text_coords(&terminal, "Fake MC Studio");
    app.handle_event(right_click(w2x, w2y));
    render(&mut terminal, &mut app);
    let (rx, ry) = find_text_coords(&terminal, "Remove");
    assert_eq!(
        app.handle_event(left_click(rx, ry)),
        RailAction::SendCommand(DaemonCommand::RemoveWorkspace {
            workspace_id: "ws-2".into(),
            force: false,
        })
    );

    // 5. Daemon-originated ConfirmRequired opens confirmation modal; 'y' confirms with force=true.
    app.apply_response(DaemonResponse::ConfirmRequired {
        target: ConfirmTarget::Pane {
            workspace_id: "ws-1".into(),
            pane_id: "pane-3".into(),
        },
        reason: "Pane 'Gemini' has an active running process".into(),
    });
    render(&mut terminal, &mut app);
    assert!(buffer_text(&terminal).contains("[Confirm]"));
    assert_eq!(
        app.handle_event(key(KeyCode::Char('y'))),
        RailAction::SendCommand(DaemonCommand::ClosePane {
            target: PaneTarget::new("ws-1", "pane-3"),
            force: true,
        })
    );
    app.apply_response(DaemonResponse::Ok);

    // 6. Keyboard equivalents: 'm' opens context menu, 'a' opens Add Pane, 'r' renames, 's' swaps main, 'z' magnifies, 'd' deletes.
    for _ in 0..5 {
        app.handle_event(key(KeyCode::Up));
    }
    app.handle_event(key(KeyCode::Char('m')));
    render(&mut terminal, &mut app);
    assert!(buffer_text(&terminal).contains("Change Folder"));
    app.handle_event(key(KeyCode::Esc));

    // 'a' opens Add Pane menu -> Down -> Enter spawns Claude.
    app.handle_event(key(KeyCode::Char('a')));
    render(&mut terminal, &mut app);
    assert!(buffer_text(&terminal).contains("Codex"));
    app.handle_event(key(KeyCode::Down));
    assert_eq!(
        app.handle_event(key(KeyCode::Enter)),
        RailAction::SendCommand(DaemonCommand::AddPane {
            workspace_id: "ws-1".into(),
            role: PaneRole::Claude,
        })
    );

    // Move Down twice to pane-2 ("Claude") -> 's' Swap Main, 'z' Magnify, 'r' Rename, 'd' Close -> ConfirmRequired -> 'n' cancels.
    app.handle_event(key(KeyCode::Down));
    app.handle_event(key(KeyCode::Down));
    assert_eq!(
        app.handle_event(key(KeyCode::Char('s'))),
        RailAction::SendCommand(DaemonCommand::SwapMainPane {
            target: PaneTarget::new("ws-1", "pane-2"),
        })
    );
    assert_eq!(
        app.handle_event(key(KeyCode::Char('z'))),
        RailAction::SendCommand(DaemonCommand::ToggleMagnifyPane {
            target: PaneTarget::new("ws-1", "pane-2"),
        })
    );
    app.handle_event(key(KeyCode::Char('r')));
    render(&mut terminal, &mut app);
    assert!(buffer_text(&terminal).contains("Rename pane"));
    app.handle_event(key(KeyCode::Esc));

    assert_eq!(
        app.handle_event(key(KeyCode::Char('d'))),
        RailAction::SendCommand(DaemonCommand::ClosePane {
            target: PaneTarget::new("ws-1", "pane-2"),
            force: false,
        })
    );
    app.apply_response(DaemonResponse::ConfirmRequired {
        target: ConfirmTarget::Pane {
            workspace_id: "ws-1".into(),
            pane_id: "pane-2".into(),
        },
        reason: "Pane 'Claude' has an active running process".into(),
    });
    render(&mut terminal, &mut app);
    assert!(buffer_text(&terminal).contains("[Confirm]"));
    app.handle_event(key(KeyCode::Char('n')));
    render(&mut terminal, &mut app);
    assert!(!buffer_text(&terminal).contains("[Confirm]"));
}
