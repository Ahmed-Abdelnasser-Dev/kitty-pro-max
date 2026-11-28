use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use kpm_core::{
    CockpitSnapshot, DaemonResponse, DockerTelemetry, GpuTelemetry, TelemetrySnapshot,
};
use kpm_ui::dock::{DockAction, DockApp};
use kpm_ui::theme::Theme;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;
use ratatui::style::Color;

fn render_dock(width: u16, height: u16, app: &mut DockApp) -> Terminal<TestBackend> {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("create TestBackend terminal");
    terminal
        .draw(|frame| app.render(frame, frame.area()))
        .expect("draw dock");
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

fn find_fg_near(terminal: &Terminal<TestBackend>, needle: &str) -> Color {
    let line = row_text(terminal, 0);
    let byte_idx = line
        .find(needle)
        .unwrap_or_else(|| panic!("missing {needle:?} in {line:?}"));
    let col = line[..byte_idx].chars().count() as u16;
    terminal.backend().buffer()[(col, 0)].fg
}

fn find_col(terminal: &Terminal<TestBackend>, needle: &str) -> u16 {
    let line = row_text(terminal, 0);
    let byte_idx = line
        .find(needle)
        .unwrap_or_else(|| panic!("missing {needle:?} in {line:?}"));
    line[..byte_idx].chars().count() as u16
}

#[test]
fn dock_renders_single_line_telemetry_and_right_aligned_resources() {
    let mut app = DockApp::new(Theme::default_with_color(true));
    let snap = CockpitSnapshot {
        revision: 2,
        telemetry: Some(TelemetrySnapshot {
            cpu_percent: Some(23.4),
            ram_used_bytes: 9_019_431_321,   // ~8.4 GiB
            ram_total_bytes: 33_393_371_136, // ~31.1 GiB
            gpu: GpuTelemetry::Available {
                name: "RTX 4060".into(),
                util_percent: Some(18.0),
                vram_used_mb: Some(1024),
                vram_total_mb: Some(8192),
                temp_c: Some(40.0),
                power_watts: Some(12.0),
            },
            net_rx_bytes_per_sec: 1_258_291, // ~1.2 MB/s
            net_tx_bytes_per_sec: 348_160,   // ~340 KB/s
            docker: DockerTelemetry::Running {
                running_count: 3,
                total_count: 4,
                containers: vec![],
            },
            top_processes: vec![],
        }),
        ..CockpitSnapshot::default()
    };
    app.apply_response(DaemonResponse::Snapshot(snap));

    let term = render_dock(120, 1, &mut app);
    let line = row_text(&term, 0);

    assert!(line.contains("CPU 23%"), "line: {line}");
    assert!(line.contains("RAM 8.4/31.1G"), "line: {line}");
    assert!(line.contains("GPU 18% 1.0/8.0G"), "line: {line}");
    assert!(line.contains("↓1.2MB/s ↑340KB/s"), "line: {line}");
    assert!(line.contains("Docker 3"), "line: {line}");
    assert!(line.trim_end().ends_with("Resources"), "line: {line}");

    // Left-clicking Resources triggers ToggleResources; q is ignored on persistent dock; Ctrl+C quits.
    let res_x = find_col(&term, "Resources");
    assert_eq!(
        app.handle_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: res_x,
            row: 0,
            modifiers: KeyModifiers::NONE,
        })),
        DockAction::ToggleResources
    );
    assert_eq!(
        app.handle_event(Event::Key(KeyEvent::new(
            KeyCode::Char('q'),
            KeyModifiers::NONE
        ))),
        DockAction::None
    );
    assert_eq!(
        app.handle_event(Event::Key(KeyEvent::new(
            KeyCode::Char('c'),
            KeyModifiers::CONTROL
        ))),
        DockAction::Quit
    );
}

#[test]
fn dock_degrades_quietly_for_missing_gpu_stopped_docker_and_formats_bytes_per_sec() {
    let mut app = DockApp::new(Theme::default_with_color(true));
    let snap = CockpitSnapshot {
        revision: 3,
        telemetry: Some(TelemetrySnapshot {
            cpu_percent: None,
            ram_used_bytes: 0,
            ram_total_bytes: 0,
            gpu: GpuTelemetry::Unavailable,
            net_rx_bytes_per_sec: 512,
            net_tx_bytes_per_sec: 0,
            docker: DockerTelemetry::Off,
            top_processes: vec![],
        }),
        ..CockpitSnapshot::default()
    };
    app.apply_response(DaemonResponse::Snapshot(snap));
    // Daemon errors must not replace the telemetry dock with error popups.
    app.apply_response(DaemonResponse::Error {
        message: "transient error".into(),
    });

    let term = render_dock(110, 1, &mut app);
    let line = row_text(&term, 0);

    assert!(line.contains("CPU --%"), "line: {line}");
    assert!(line.contains("RAM --"), "line: {line}");
    assert!(line.contains("GPU n/a"), "line: {line}");
    assert!(line.contains("↓512B/s ↑0B/s"), "line: {line}");
    assert!(line.contains("Docker off"), "line: {line}");
    assert!(!line.contains("transient error"), "line: {line}");
}

#[test]
fn dock_uses_semantic_threshold_colors_and_respects_no_color() {
    let high_snap = CockpitSnapshot {
        revision: 4,
        telemetry: Some(TelemetrySnapshot {
            cpu_percent: Some(92.0), // critical -> Red
            ram_used_bytes: 12_884_901_888, // 75% of 16G -> warning Yellow
            ram_total_bytes: 17_179_869_184,
            gpu: GpuTelemetry::Available {
                name: "GPU".into(),
                util_percent: Some(72.0), // warning -> Yellow
                vram_used_mb: Some(4096),
                vram_total_mb: Some(8192),
                temp_c: None,
                power_watts: None,
            },
            net_rx_bytes_per_sec: 100,
            net_tx_bytes_per_sec: 50,
            docker: DockerTelemetry::Running {
                running_count: 2,
                total_count: 2,
                containers: vec![],
            },
            top_processes: vec![],
        }),
        ..CockpitSnapshot::default()
    };

    let mut color_app = DockApp::new(Theme::default_with_color(true));
    color_app.apply_response(DaemonResponse::Snapshot(high_snap.clone()));
    let color_term = render_dock(120, 1, &mut color_app);

    assert_eq!(find_fg_near(&color_term, "CPU 92%"), Color::Red);
    assert_eq!(find_fg_near(&color_term, "RAM"), Color::Yellow);
    assert_eq!(find_fg_near(&color_term, "GPU 72%"), Color::Yellow);
    assert_eq!(find_fg_near(&color_term, "●"), Color::Green);

    let mut mono_app = DockApp::new(Theme::no_color());
    mono_app.apply_response(DaemonResponse::Snapshot(high_snap));
    let mono_term = render_dock(120, 1, &mut mono_app);
    assert_eq!(find_fg_near(&mono_term, "CPU 92%"), Color::Reset);
    assert_eq!(find_fg_near(&mono_term, "RAM"), Color::Reset);
    assert_eq!(find_fg_near(&mono_term, "GPU 72%"), Color::Reset);
}

#[test]
fn dock_adapts_to_narrow_and_zero_widths_without_panicking() {
    let mut app = DockApp::new(Theme::default_with_color(true));
    let snap = CockpitSnapshot {
        revision: 5,
        telemetry: Some(TelemetrySnapshot {
            cpu_percent: Some(41.0),
            ram_used_bytes: 8 * 1024 * 1024 * 1024,
            ram_total_bytes: 32 * 1024 * 1024 * 1024,
            gpu: GpuTelemetry::Available {
                name: "RTX 4060".into(),
                util_percent: Some(33.0),
                vram_used_mb: Some(2048),
                vram_total_mb: Some(8192),
                temp_c: None,
                power_watts: None,
            },
            net_rx_bytes_per_sec: 2_000_000,
            net_tx_bytes_per_sec: 500_000,
            docker: DockerTelemetry::Running {
                running_count: 3,
                total_count: 3,
                containers: vec![],
            },
            top_processes: vec![],
        }),
        ..CockpitSnapshot::default()
    };
    app.apply_response(DaemonResponse::Snapshot(snap));

    // 80 columns: still shows primary CPU, RAM, Docker, and Resources cleanly.
    let term80 = render_dock(80, 1, &mut app);
    let line80 = row_text(&term80, 0);
    assert!(line80.contains("CPU 41%"), "80-col line: {line80}");
    assert!(line80.contains("RAM 8.0/32.0G"), "80-col line: {line80}");
    assert!(line80.contains("Docker 3"), "80-col line: {line80}");
    assert!(line80.contains("Resources"), "80-col line: {line80}");

    // 45 columns: collapses secondary segments cleanly, keeping CPU + RAM.
    let term45 = render_dock(45, 1, &mut app);
    let line45 = row_text(&term45, 0);
    assert!(line45.contains("CPU 41%"), "45-col line: {line45}");
    assert!(line45.contains("RAM 8.0/32.0G"), "45-col line: {line45}");

    // 12 columns and 0x0 area: never panics or wraps.
    let term12 = render_dock(12, 1, &mut app);
    let line12 = row_text(&term12, 0);
    assert!(line12.contains("CPU 41%"), "12-col line: {line12}");

    let backend_zero = TestBackend::new(0, 0);
    let mut term_zero = Terminal::new(backend_zero).expect("zero terminal");
    term_zero
        .draw(|frame| app.render(frame, Rect::new(0, 0, 0, 0)))
        .expect("zero render should not panic");
}
