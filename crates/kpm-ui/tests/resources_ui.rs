use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use kpm_core::{
    CockpitSnapshot, ContainerState, ContainerSummary, DaemonCommand, DaemonResponse,
    DockerTelemetry, GpuTelemetry, ProcessMetrics, TelemetrySnapshot,
};
use kpm_ui::client::dock_action_to_command;
use kpm_ui::dock::DockAction;
use kpm_ui::resources::{ResourcesAction, ResourcesApp};
use kpm_ui::theme::Theme;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;

fn render_resources(width: u16, height: u16, app: &mut ResourcesApp) -> Terminal<TestBackend> {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("create TestBackend terminal");
    terminal
        .draw(|frame| app.render(frame, frame.area()))
        .expect("draw resources");
    terminal
}

fn all_text(terminal: &Terminal<TestBackend>) -> String {
    let buf = terminal.backend().buffer();
    let mut lines = Vec::with_capacity(buf.area.height as usize);
    for y in 0..buf.area.height {
        let mut row = String::new();
        for x in 0..buf.area.width {
            row.push_str(buf[(x, y)].symbol());
        }
        lines.push(row);
    }
    lines.join("\n")
}

fn find_coords(terminal: &Terminal<TestBackend>, needle: &str) -> (u16, u16) {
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
    panic!("missing {needle:?} in buffer:\n{}", all_text(terminal));
}

fn sample_snapshot() -> CockpitSnapshot {
    CockpitSnapshot {
        revision: 10,
        telemetry: Some(TelemetrySnapshot {
            cpu_percent: Some(34.2),
            ram_used_bytes: 8 * 1024 * 1024 * 1024,
            ram_total_bytes: 32 * 1024 * 1024 * 1024,
            gpu: GpuTelemetry::Unavailable,
            net_rx_bytes_per_sec: 120_000,
            net_tx_bytes_per_sec: 45_000,
            docker: DockerTelemetry::Running {
                running_count: 1,
                total_count: 2,
                containers: vec![
                    ContainerSummary {
                        id: "c1".into(),
                        name: "wp_nginx".into(),
                        image: "nginx:alpine".into(),
                        state: ContainerState::Running,
                        status: "Up 2 hours".into(),
                    },
                    ContainerSummary {
                        id: "c2".into(),
                        name: "redis_cache".into(),
                        image: "redis:7".into(),
                        state: ContainerState::Exited,
                        status: "Exited (0) 3 days ago".into(),
                    },
                ],
            },
            top_processes: vec![
                ProcessMetrics {
                    pid: 4242,
                    name: "rustc".into(),
                    cpu_percent: 48.2,
                    rss_bytes: 512 * 1024 * 1024,
                },
                ProcessMetrics {
                    pid: 1001,
                    name: "kitty".into(),
                    cpu_percent: 6.5,
                    rss_bytes: 128 * 1024 * 1024,
                },
            ],
        }),
        ..CockpitSnapshot::default()
    }
}

#[test]
fn resources_pane_renders_top_processes_and_docker_containers_and_handles_click_start_stop() {
    let mut app = ResourcesApp::new(Theme::default_with_color(true));
    app.apply_response(DaemonResponse::Snapshot(sample_snapshot()));

    let term = render_resources(80, 20, &mut app);
    let screen = all_text(&term);

    assert!(screen.contains("rustc"), "screen:\n{screen}");
    assert!(screen.contains("48.2%"), "screen:\n{screen}");
    assert!(screen.contains("512M"), "screen:\n{screen}");
    assert!(screen.contains("kitty"), "screen:\n{screen}");
    assert!(screen.contains("wp_nginx"), "screen:\n{screen}");
    assert!(screen.contains("running"), "screen:\n{screen}");
    assert!(screen.contains("redis_cache"), "screen:\n{screen}");
    assert!(screen.contains("exited"), "screen:\n{screen}");

    let (stop_x, stop_y) = find_coords(&term, "[Stop]");
    assert_eq!(
        app.handle_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: stop_x,
            row: stop_y,
            modifiers: KeyModifiers::NONE,
        })),
        ResourcesAction::SendCommand(DaemonCommand::StopContainer {
            container: "wp_nginx".into(),
        })
    );

    let (start_x, start_y) = find_coords(&term, "[Start]");
    assert_eq!(
        app.handle_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: start_x,
            row: start_y,
            modifiers: KeyModifiers::NONE,
        })),
        ResourcesAction::SendCommand(DaemonCommand::StartContainer {
            container: "redis_cache".into(),
        })
    );
}

#[test]
fn resources_pane_keyboard_navigation_toggles_containers_and_handles_errors_and_docker_off() {
    let mut app = ResourcesApp::new(Theme::no_color());
    app.apply_response(DaemonResponse::Snapshot(sample_snapshot()));
    let _ = render_resources(80, 20, &mut app);

    // Move selection down to redis_cache and press Enter -> StartContainer.
    assert_eq!(
        app.handle_event(Event::Key(KeyEvent::new(
            KeyCode::Down,
            KeyModifiers::NONE
        ))),
        ResourcesAction::None
    );
    assert_eq!(
        app.handle_event(Event::Key(KeyEvent::new(
            KeyCode::Enter,
            KeyModifiers::NONE
        ))),
        ResourcesAction::SendCommand(DaemonCommand::StartContainer {
            container: "redis_cache".into(),
        })
    );

    // Tab switches to Processes; Enter there should be a no-op.
    assert_eq!(
        app.handle_event(Event::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE))),
        ResourcesAction::None
    );
    assert_eq!(
        app.handle_event(Event::Key(KeyEvent::new(
            KeyCode::Enter,
            KeyModifiers::NONE
        ))),
        ResourcesAction::None
    );

    // Durable error message appears and clears on Ok.
    app.apply_response(DaemonResponse::Error {
        message: "docker daemon unreachable".into(),
    });
    let err_term = render_resources(80, 20, &mut app);
    assert!(all_text(&err_term).contains("docker daemon unreachable"));

    app.apply_response(DaemonResponse::Ok);
    let ok_term = render_resources(80, 20, &mut app);
    assert!(!all_text(&ok_term).contains("docker daemon unreachable"));

    // Docker off degrades gracefully.
    let mut off_snap = sample_snapshot();
    off_snap.telemetry.as_mut().unwrap().docker = DockerTelemetry::Off;
    app.apply_response(DaemonResponse::Snapshot(off_snap));
    let off_term = render_resources(80, 20, &mut app);
    assert!(all_text(&off_term).contains("Docker off"));
}

#[test]
fn resources_pane_degrades_gracefully_on_narrow_and_zero_viewports_preserving_quit_and_nav() {
    let mut app = ResourcesApp::new(Theme::default_with_color(true).with_ascii(true));
    app.apply_response(DaemonResponse::Snapshot(sample_snapshot()));

    let narrow_term = render_resources(34, 12, &mut app);
    let narrow_screen = all_text(&narrow_term);
    assert!(narrow_screen.contains("wp_nginx"), "narrow:\n{narrow_screen}");
    assert!(narrow_screen.contains("rustc"), "narrow:\n{narrow_screen}");

    // Quit and navigation still work on narrow viewports.
    assert_eq!(
        app.handle_event(Event::Key(KeyEvent::new(
            KeyCode::Down,
            KeyModifiers::NONE
        ))),
        ResourcesAction::None
    );
    assert_eq!(
        app.handle_event(Event::Key(KeyEvent::new(
            KeyCode::Enter,
            KeyModifiers::NONE
        ))),
        ResourcesAction::SendCommand(DaemonCommand::StartContainer {
            container: "redis_cache".into(),
        })
    );
    assert_eq!(
        app.handle_event(Event::Key(KeyEvent::new(
            KeyCode::Char('q'),
            KeyModifiers::NONE
        ))),
        ResourcesAction::Quit
    );
    assert_eq!(
        app.handle_event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))),
        ResourcesAction::Quit
    );

    // Tiny and zero-sized viewports do not panic.
    let _ = render_resources(20, 5, &mut app);
    let backend_zero = TestBackend::new(0, 0);
    let mut term_zero = Terminal::new(backend_zero).expect("zero terminal");
    term_zero
        .draw(|frame| app.render(frame, Rect::new(0, 0, 0, 0)))
        .expect("zero render should not panic");
}

#[test]
fn dock_toggle_resources_maps_to_toggle_resources_pane_command() {
    assert_eq!(
        dock_action_to_command(DockAction::ToggleResources),
        Some(DaemonCommand::ToggleResourcesPane)
    );
    assert_eq!(dock_action_to_command(DockAction::None), None);
    assert_eq!(dock_action_to_command(DockAction::Quit), None);
}
