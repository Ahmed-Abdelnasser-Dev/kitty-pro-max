use std::path::PathBuf;

use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use kpm_core::{
    CockpitSnapshot, DaemonCommand, DaemonResponse, LayoutPreset, PaneRole, PaneState,
    WorkspaceState,
};
use kpm_ui::theme::Theme;
use kpm_ui::topbar::{TopbarAction, TopbarApp};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};

fn sample_snapshot(layout: LayoutPreset) -> CockpitSnapshot {
    CockpitSnapshot {
        revision: 3,
        active_workspace_id: Some("ws-1".into()),
        workspaces: vec![
            WorkspaceState {
                id: "ws-1".into(),
                name: "portfolio".into(),
                root_dir: PathBuf::from("/home/user/Programming/portfolio"),
                kitty_tab_id: Some(1),
                layout,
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
                name: "other".into(),
                root_dir: PathBuf::from("/home/user/Projects/other"),
                kitty_tab_id: Some(2),
                layout: LayoutPreset::Split50_50,
                is_active: false,
                panes: vec![],
            },
        ],
        folder_suggestions: vec![],
        telemetry: None,
    }
}

fn render_topbar(width: u16, height: u16, app: &mut TopbarApp) -> Terminal<TestBackend> {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("create TestBackend terminal");
    terminal
        .draw(|frame| app.render(frame, frame.area()))
        .expect("draw topbar");
    terminal
}

fn row_text(terminal: &Terminal<TestBackend>, y: u16) -> String {
    let buf = terminal.backend().buffer();
    let mut row = String::new();
    for x in 0..buf.area.width {
        row.push_str(buf[(x, y)].symbol());
    }
    row
}

fn find_col(terminal: &Terminal<TestBackend>, needle: &str) -> u16 {
    let line = row_text(terminal, 0);
    let byte_idx = line
        .find(needle)
        .unwrap_or_else(|| panic!("missing {needle:?} in {line:?}"));
    line[..byte_idx].chars().count() as u16
}

fn cell_at_needle(terminal: &Terminal<TestBackend>, needle: &str) -> ratatui::buffer::Cell {
    let col = find_col(terminal, needle);
    terminal.backend().buffer()[(col, 0)].clone()
}

fn click(x: u16, modifiers: KeyModifiers) -> Event {
    Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: 0,
        modifiers,
    })
}

fn key(code: KeyCode, modifiers: KeyModifiers) -> Event {
    Event::Key(KeyEvent::new(code, modifiers))
}

#[test]
fn topbar_displays_active_workspace_context_quiet_color_coded_buttons_and_highlighted_preset() {
    let mut app = TopbarApp::new(Theme::default_with_color(true));
    app.apply_response(DaemonResponse::Snapshot(sample_snapshot(
        LayoutPreset::Split70_30,
    )));

    let term = render_topbar(120, 1, &mut app);
    let line = row_text(&term, 0);

    assert!(line.contains("portfolio"), "line: {line}");
    assert!(
        line.contains("/home/user/Programming/portfolio"),
        "line: {line}"
    );
    assert!(line.contains("✦ Claude"), "line: {line}");
    assert!(line.contains("✧ Gemini"), "line: {line}");
    assert!(line.contains("◈ Codex"), "line: {line}");
    assert!(line.contains("❯ Shell"), "line: {line}");
    assert!(line.contains("70/30"), "line: {line}");
    assert!(line.contains("50/50"), "line: {line}");
    assert!(line.contains("Focus"), "line: {line}");

    // Quiet color-coded icons only; labels stay restrained monochrome.
    assert_eq!(cell_at_needle(&term, "✦").fg, Color::Yellow);
    assert_eq!(cell_at_needle(&term, "✧").fg, Color::Blue);
    assert_eq!(cell_at_needle(&term, "◈").fg, Color::Magenta);
    assert_eq!(cell_at_needle(&term, "❯").fg, Color::Green);
    assert_eq!(cell_at_needle(&term, "Claude").fg, Color::Reset);

    // Active preset (70/30) highlighted; inactive presets muted.
    let active_cell = cell_at_needle(&term, "70/30");
    assert_eq!(active_cell.fg, Color::Cyan);
    assert!(active_cell.modifier.contains(Modifier::BOLD));
    assert_eq!(cell_at_needle(&term, "50/50").fg, Color::DarkGray);
    assert_eq!(cell_at_needle(&term, "Focus").fg, Color::DarkGray);

    // ASCII fallback mode and NO_COLOR active highlighting.
    let mut ascii_mono = TopbarApp::new(Theme::no_color().with_ascii(true));
    ascii_mono.apply_response(DaemonResponse::Snapshot(sample_snapshot(
        LayoutPreset::Focus,
    )));
    let mono_term = render_topbar(120, 1, &mut ascii_mono);
    let mono_line = row_text(&mono_term, 0);
    assert!(mono_line.contains("C Claude"), "mono_line: {mono_line}");
    assert!(mono_line.contains("G Gemini"), "mono_line: {mono_line}");
    assert!(mono_line.contains("X Codex"), "mono_line: {mono_line}");
    assert!(mono_line.contains("> Shell"), "mono_line: {mono_line}");
    assert_eq!(cell_at_needle(&mono_term, "C Claude").fg, Color::Reset);
    assert!(
        cell_at_needle(&mono_term, "Focus")
            .modifier
            .contains(Modifier::REVERSED)
    );
}

#[test]
fn topbar_left_click_shift_click_and_preset_click_emit_expected_commands() {
    let mut app = TopbarApp::new(Theme::default_with_color(true));
    app.apply_response(DaemonResponse::Snapshot(sample_snapshot(
        LayoutPreset::Split70_30,
    )));
    let term = render_topbar(120, 1, &mut app);

    // AI tool left-clicks -> force_new: false
    for (label, role) in [
        ("Claude", PaneRole::Claude),
        ("Gemini", PaneRole::Gemini),
        ("Codex", PaneRole::Codex),
    ] {
        let x = find_col(&term, label);
        assert_eq!(
            app.handle_event(click(x, KeyModifiers::NONE)),
            TopbarAction::SendCommand(DaemonCommand::QuickAction {
                role: role.clone(),
                force_new: false,
            })
        );
        assert_eq!(
            app.handle_event(click(x, KeyModifiers::SHIFT)),
            TopbarAction::SendCommand(DaemonCommand::QuickAction {
                role,
                force_new: true,
            })
        );
    }

    // Shell left-click -> always spawns new (force_new: true)
    let shell_x = find_col(&term, "Shell");
    assert_eq!(
        app.handle_event(click(shell_x, KeyModifiers::NONE)),
        TopbarAction::SendCommand(DaemonCommand::QuickAction {
            role: PaneRole::Shell,
            force_new: true,
        })
    );

    // Preset clicks -> SetLayoutPreset for active workspace
    for (label, preset) in [
        ("70/30", LayoutPreset::Split70_30),
        ("50/50", LayoutPreset::Split50_50),
        ("Focus", LayoutPreset::Focus),
    ] {
        let x = find_col(&term, label);
        assert_eq!(
            app.handle_event(click(x, KeyModifiers::NONE)),
            TopbarAction::SendCommand(DaemonCommand::SetLayoutPreset {
                workspace_id: "ws-1".into(),
                preset,
            })
        );
    }
}

#[test]
fn topbar_keyboard_shortcuts_drive_all_actions_and_presets() {
    let mut app = TopbarApp::new(Theme::default_with_color(true));
    app.apply_response(DaemonResponse::Snapshot(sample_snapshot(
        LayoutPreset::Split70_30,
    )));

    assert_eq!(
        app.handle_event(key(KeyCode::Char('c'), KeyModifiers::NONE)),
        TopbarAction::SendCommand(DaemonCommand::QuickAction {
            role: PaneRole::Claude,
            force_new: false,
        })
    );
    assert_eq!(
        app.handle_event(key(KeyCode::Char('C'), KeyModifiers::SHIFT)),
        TopbarAction::SendCommand(DaemonCommand::QuickAction {
            role: PaneRole::Claude,
            force_new: true,
        })
    );
    assert_eq!(
        app.handle_event(key(KeyCode::Char('1'), KeyModifiers::NONE)),
        TopbarAction::SendCommand(DaemonCommand::QuickAction {
            role: PaneRole::Claude,
            force_new: false,
        })
    );
    assert_eq!(
        app.handle_event(key(KeyCode::Char('g'), KeyModifiers::NONE)),
        TopbarAction::SendCommand(DaemonCommand::QuickAction {
            role: PaneRole::Gemini,
            force_new: false,
        })
    );
    assert_eq!(
        app.handle_event(key(KeyCode::Char('G'), KeyModifiers::SHIFT)),
        TopbarAction::SendCommand(DaemonCommand::QuickAction {
            role: PaneRole::Gemini,
            force_new: true,
        })
    );
    assert_eq!(
        app.handle_event(key(KeyCode::Char('x'), KeyModifiers::NONE)),
        TopbarAction::SendCommand(DaemonCommand::QuickAction {
            role: PaneRole::Codex,
            force_new: false,
        })
    );
    assert_eq!(
        app.handle_event(key(KeyCode::Char('X'), KeyModifiers::SHIFT)),
        TopbarAction::SendCommand(DaemonCommand::QuickAction {
            role: PaneRole::Codex,
            force_new: true,
        })
    );
    assert_eq!(
        app.handle_event(key(KeyCode::Char('s'), KeyModifiers::NONE)),
        TopbarAction::SendCommand(DaemonCommand::QuickAction {
            role: PaneRole::Shell,
            force_new: true,
        })
    );

    assert_eq!(
        app.handle_event(key(KeyCode::Char('7'), KeyModifiers::NONE)),
        TopbarAction::SendCommand(DaemonCommand::SetLayoutPreset {
            workspace_id: "ws-1".into(),
            preset: LayoutPreset::Split70_30,
        })
    );
    assert_eq!(
        app.handle_event(key(KeyCode::Char('5'), KeyModifiers::NONE)),
        TopbarAction::SendCommand(DaemonCommand::SetLayoutPreset {
            workspace_id: "ws-1".into(),
            preset: LayoutPreset::Split50_50,
        })
    );
    assert_eq!(
        app.handle_event(key(KeyCode::Char('f'), KeyModifiers::NONE)),
        TopbarAction::SendCommand(DaemonCommand::SetLayoutPreset {
            workspace_id: "ws-1".into(),
            preset: LayoutPreset::Focus,
        })
    );
    assert_eq!(
        app.handle_event(key(KeyCode::Char('q'), KeyModifiers::NONE)),
        TopbarAction::None
    );
    assert_eq!(
        app.handle_event(key(KeyCode::Char('c'), KeyModifiers::CONTROL)),
        TopbarAction::Quit
    );
    assert_eq!(
        app.handle_event(key(KeyCode::Char('!'), KeyModifiers::SHIFT)),
        TopbarAction::SendCommand(DaemonCommand::QuickAction {
            role: PaneRole::Claude,
            force_new: true,
        })
    );
    assert_eq!(
        app.handle_event(key(KeyCode::Char('@'), KeyModifiers::SHIFT)),
        TopbarAction::SendCommand(DaemonCommand::QuickAction {
            role: PaneRole::Gemini,
            force_new: true,
        })
    );
    assert_eq!(
        app.handle_event(key(KeyCode::Char('#'), KeyModifiers::SHIFT)),
        TopbarAction::SendCommand(DaemonCommand::QuickAction {
            role: PaneRole::Codex,
            force_new: true,
        })
    );
    assert_eq!(
        app.handle_event(key(KeyCode::Char('$'), KeyModifiers::SHIFT)),
        TopbarAction::SendCommand(DaemonCommand::QuickAction {
            role: PaneRole::Shell,
            force_new: true,
        })
    );
}

#[test]
fn topbar_truncates_cleanly_on_narrow_widths_and_handles_zero_area() {
    let mut app = TopbarApp::new(Theme::default_with_color(true));
    let mut snap = sample_snapshot(LayoutPreset::Split50_50);
    snap.workspaces[0].name = "very-long-workspace-project-name".into();
    snap.workspaces[0].root_dir =
        PathBuf::from("/home/developer/Programming/monorepos/very-long-workspace-project-name");
    app.apply_response(DaemonResponse::Snapshot(snap));
    app.apply_response(DaemonResponse::Error {
        message: "ignored error".into(),
    });

    // At 80 columns: truncated workspace context, all 4 quick-action buttons & 3 presets stay visible and clickable.
    let term80 = render_topbar(80, 1, &mut app);
    let line80 = row_text(&term80, 0);
    assert!(line80.contains("Claude"), "80-col line: {line80}");
    assert!(line80.contains("Gemini"), "80-col line: {line80}");
    assert!(line80.contains("Codex"), "80-col line: {line80}");
    assert!(line80.contains("Shell"), "80-col line: {line80}");
    assert!(line80.contains("70/30"), "80-col line: {line80}");
    assert!(line80.contains("50/50"), "80-col line: {line80}");
    assert!(line80.contains("Focus"), "80-col line: {line80}");
    assert!(!line80.contains("ignored error"), "80-col line: {line80}");

    let codex_x = find_col(&term80, "Codex");
    assert_eq!(
        app.handle_event(click(codex_x, KeyModifiers::NONE)),
        TopbarAction::SendCommand(DaemonCommand::QuickAction {
            role: PaneRole::Codex,
            force_new: false,
        })
    );

    // At 45 columns: still shows quick actions & presets cleanly without panicking.
    let term45 = render_topbar(45, 1, &mut app);
    let line45 = row_text(&term45, 0);
    assert!(line45.contains("70/30"), "45-col line: {line45}");
    assert!(line45.contains("Focus"), "45-col line: {line45}");

    // At 0x0: does not panic.
    let backend_zero = TestBackend::new(0, 0);
    let mut term_zero = Terminal::new(backend_zero).expect("zero terminal");
    term_zero
        .draw(|frame| app.render(frame, Rect::new(0, 0, 0, 0)))
        .expect("zero render should not panic");
}

#[test]
fn topbar_highlights_split_50_50_and_handles_missing_workspace_gracefully() {
    let mut app = TopbarApp::new(Theme::default_with_color(true));
    let empty_term = render_topbar(100, 1, &mut app);
    let empty_line = row_text(&empty_term, 0);
    assert!(empty_line.contains("No workspace"), "line: {empty_line}");

    let preset_x = find_col(&empty_term, "50/50");
    assert_eq!(
        app.handle_event(click(preset_x, KeyModifiers::NONE)),
        TopbarAction::None
    );

    app.apply_response(DaemonResponse::Snapshot(sample_snapshot(
        LayoutPreset::Split50_50,
    )));
    let active_term = render_topbar(100, 1, &mut app);
    let active_50 = cell_at_needle(&active_term, "50/50");
    assert_eq!(active_50.fg, Color::Cyan);
    assert!(active_50.modifier.contains(Modifier::BOLD));
    assert_eq!(cell_at_needle(&active_term, "70/30").fg, Color::DarkGray);
    assert_eq!(cell_at_needle(&active_term, "Focus").fg, Color::DarkGray);
}
