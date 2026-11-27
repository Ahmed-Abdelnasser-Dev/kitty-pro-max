use std::path::PathBuf;

use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use kpm_core::{
    CockpitSnapshot, DaemonCommand, DaemonResponse, FolderSuggestion, LayoutPreset, PaneRole,
    PaneState, WorkspaceState,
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
