use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use kpm_core::{
    CockpitSnapshot, ContainerSummary, DaemonCommand, DaemonResponse, DockerTelemetry,
    ProcessMetrics, TelemetrySnapshot,
};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::theme::Theme;

/// High-level outcome produced by handling a terminal input event in the Resources detail **Pane**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourcesAction {
    None,
    SendCommand(DaemonCommand),
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FocusSection {
    Containers,
    Processes,
}

/// Pure state + Ratatui renderer + hitbox router for the Resources detail **Pane**.
#[derive(Debug, Clone)]
pub struct ResourcesApp {
    theme: Theme,
    snapshot: CockpitSnapshot,
    focus: FocusSection,
    selected_container_name: Option<String>,
    selected_process_pid: Option<u32>,
    status_error: Option<String>,
    button_hitboxes: Vec<(Rect, DaemonCommand, String)>,
    container_row_hitboxes: Vec<(Rect, String)>,
    process_row_hitboxes: Vec<(Rect, u32)>,
    processes_area: Option<Rect>,
    containers_area: Option<Rect>,
}

impl ResourcesApp {
    #[must_use]
    pub fn new(theme: Theme) -> Self {
        Self {
            theme,
            snapshot: CockpitSnapshot::default(),
            focus: FocusSection::Containers,
            selected_container_name: None,
            selected_process_pid: None,
            status_error: None,
            button_hitboxes: Vec::new(),
            container_row_hitboxes: Vec::new(),
            process_row_hitboxes: Vec::new(),
            processes_area: None,
            containers_area: None,
        }
    }

    /// Applies an authoritative `DaemonResponse` received from `kpm-daemon`.
    pub fn apply_response(&mut self, response: DaemonResponse) {
        match response {
            DaemonResponse::Snapshot(snap) => {
                self.snapshot = snap;
                self.reconcile_selection();
            }
            DaemonResponse::Ok => {
                self.status_error = None;
            }
            DaemonResponse::Error { message } => {
                self.status_error = Some(message);
            }
            DaemonResponse::ConfirmRequired { reason, .. } => {
                self.status_error = Some(reason);
            }
        }
    }

    /// Handles a keyboard or mouse event inside the Resources detail **Pane**.
    pub fn handle_event(&mut self, ev: Event) -> ResourcesAction {
        match ev {
            Event::Key(KeyEvent {
                code,
                modifiers,
                kind: KeyEventKind::Press | KeyEventKind::Repeat,
                ..
            }) => self.handle_key(code, modifiers),
            Event::Mouse(mouse) => {
                if matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
                    return self.handle_left_click(mouse.column, mouse.row);
                }
                ResourcesAction::None
            }
            _ => ResourcesAction::None,
        }
    }

    /// Renders top processes and Docker container controls adapted to `area`.
    pub fn render(&mut self, frame: &mut Frame<'_>, area: Rect) {
        self.button_hitboxes.clear();
        self.container_row_hitboxes.clear();
        self.process_row_hitboxes.clear();
        self.processes_area = None;
        self.containers_area = None;

        if area.width == 0 || area.height == 0 {
            return;
        }

        self.reconcile_selection();

        let show_header = area.height >= 4;
        let show_footer = area.height >= 3;

        let mut constraints = Vec::new();
        if show_header {
            constraints.push(Constraint::Length(1));
        }
        constraints.push(Constraint::Min(1));
        if show_footer {
            constraints.push(Constraint::Length(1));
        }

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints(constraints)
            .split(area);

        let mut idx = 0usize;
        if show_header {
            self.render_header(frame, chunks[idx]);
            idx += 1;
        }
        let body_area = chunks[idx];
        idx += 1;
        if show_footer {
            self.render_footer(frame, chunks[idx]);
        }

        if body_area.width == 0 || body_area.height == 0 {
            return;
        }

        if body_area.width >= 56 && body_area.height >= 6 {
            let cols = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(48), Constraint::Percentage(52)])
                .split(body_area);
            self.render_processes_panel(frame, cols[0]);
            self.render_containers_panel(frame, cols[1]);
        } else if body_area.height >= 8 {
            let rows = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
                .split(body_area);
            self.render_processes_panel(frame, rows[0]);
            self.render_containers_panel(frame, rows[1]);
        } else {
            // Tiny vertical viewport: show whichever section is currently focused.
            match self.focus {
                FocusSection::Containers => self.render_containers_panel(frame, body_area),
                FocusSection::Processes => self.render_processes_panel(frame, body_area),
            }
        }
    }

    fn handle_key(&mut self, code: KeyCode, modifiers: KeyModifiers) -> ResourcesAction {
        match code {
            KeyCode::Char('q') | KeyCode::Esc => ResourcesAction::Quit,
            KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => ResourcesAction::Quit,
            KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right => {
                self.focus = match self.focus {
                    FocusSection::Containers => FocusSection::Processes,
                    FocusSection::Processes => FocusSection::Containers,
                };
                ResourcesAction::None
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.move_selection(-1);
                ResourcesAction::None
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.move_selection(1);
                ResourcesAction::None
            }
            KeyCode::Enter | KeyCode::Char(' ') => self.activate_selected_container(),
            _ => ResourcesAction::None,
        }
    }

    fn handle_left_click(&mut self, x: u16, y: u16) -> ResourcesAction {
        for (rect, cmd, name) in &self.button_hitboxes {
            if rect_contains(*rect, x, y) {
                self.focus = FocusSection::Containers;
                self.selected_container_name = Some(name.clone());
                return ResourcesAction::SendCommand(cmd.clone());
            }
        }

        for (rect, name) in &self.container_row_hitboxes {
            if rect_contains(*rect, x, y) {
                self.focus = FocusSection::Containers;
                self.selected_container_name = Some(name.clone());
                return ResourcesAction::None;
            }
        }

        for (rect, pid) in &self.process_row_hitboxes {
            if rect_contains(*rect, x, y) {
                self.focus = FocusSection::Processes;
                self.selected_process_pid = Some(*pid);
                return ResourcesAction::None;
            }
        }

        if self
            .containers_area
            .is_some_and(|r| rect_contains(r, x, y))
        {
            self.focus = FocusSection::Containers;
        } else if self
            .processes_area
            .is_some_and(|r| rect_contains(r, x, y))
        {
            self.focus = FocusSection::Processes;
        }
        ResourcesAction::None
    }

    fn activate_selected_container(&self) -> ResourcesAction {
        if self.focus != FocusSection::Containers {
            return ResourcesAction::None;
        }
        let containers = self.containers();
        if containers.is_empty() {
            return ResourcesAction::None;
        }
        let selected = self
            .selected_container_name
            .as_deref()
            .and_then(|name| containers.iter().find(|c| c.name == name))
            .unwrap_or(&containers[0]);
        ResourcesAction::SendCommand(container_toggle_command(selected))
    }

    fn move_selection(&mut self, delta: isize) {
        match self.focus {
            FocusSection::Containers => {
                let containers = self.containers();
                if containers.is_empty() {
                    self.selected_container_name = None;
                    return;
                }
                let cur = self
                    .selected_container_name
                    .as_deref()
                    .and_then(|name| containers.iter().position(|c| c.name == name))
                    .unwrap_or(0);
                let next = step_index(cur, delta, containers.len());
                self.selected_container_name = Some(containers[next].name.clone());
            }
            FocusSection::Processes => {
                let procs = self.processes();
                if procs.is_empty() {
                    self.selected_process_pid = None;
                    return;
                }
                let cur = self
                    .selected_process_pid
                    .and_then(|pid| procs.iter().position(|p| p.pid == pid))
                    .unwrap_or(0);
                let next = step_index(cur, delta, procs.len());
                self.selected_process_pid = Some(procs[next].pid);
            }
        }
    }

    fn reconcile_selection(&mut self) {
        let containers = self.containers();
        if containers.is_empty() {
            self.selected_container_name = None;
        } else if self
            .selected_container_name
            .as_deref()
            .is_none_or(|name| !containers.iter().any(|c| c.name == name))
        {
            self.selected_container_name = Some(containers[0].name.clone());
        }

        let procs = self.processes();
        if procs.is_empty() {
            self.selected_process_pid = None;
        } else if self
            .selected_process_pid
            .is_none_or(|pid| !procs.iter().any(|p| p.pid == pid))
        {
            self.selected_process_pid = Some(procs[0].pid);
        }
    }

    fn telemetry(&self) -> Option<&TelemetrySnapshot> {
        self.snapshot.telemetry.as_ref()
    }

    fn processes(&self) -> &[ProcessMetrics] {
        self.telemetry()
            .map(|t| t.top_processes.as_slice())
            .unwrap_or(&[])
    }

    fn containers(&self) -> &[ContainerSummary] {
        match self.telemetry().map(|t| &t.docker) {
            Some(DockerTelemetry::Running { containers, .. }) => containers.as_slice(),
            _ => &[],
        }
    }

    fn render_header(&self, frame: &mut Frame<'_>, area: Rect) {
        let max_w = area.width as usize;
        let summary = match self.telemetry() {
            Some(t) => {
                let cpu = t
                    .cpu_percent
                    .map_or_else(|| "CPU --%".into(), |p| format!("CPU {:.0}%", p.clamp(0.0, 100.0)));
                let ram = if t.ram_total_bytes == 0 {
                    "RAM --".into()
                } else {
                    let used = t.ram_used_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
                    let total = t.ram_total_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
                    format!("RAM {used:.1}/{total:.1}G")
                };
                format!("Resources  {cpu}  {ram}")
            }
            None => "Resources".to_string(),
        };

        let text = truncate_to_width(&summary, max_w);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(text, self.theme.header_style())))
                .style(self.theme.surface_style()),
            area,
        );
    }

    fn render_footer(&self, frame: &mut Frame<'_>, area: Rect) {
        let max_w = area.width as usize;
        let (text, style) = if let Some(err) = &self.status_error {
            (format!("Error: {err}"), self.theme.error_style())
        } else if max_w >= 54 {
            (
                "Tab:Switch  Up/Down:Nav  Enter:Start/Stop  q/Esc:Close".to_string(),
                self.theme.muted_style(),
            )
        } else if max_w >= 26 {
            (
                "Tab Nav  Enter Act  q:Close".to_string(),
                self.theme.muted_style(),
            )
        } else {
            ("q/Esc:Close".to_string(), self.theme.muted_style())
        };

        let clipped = truncate_to_width(&text, max_w);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(clipped, style)))
                .style(self.theme.surface_style()),
            area,
        );
    }

    fn render_processes_panel(&mut self, frame: &mut Frame<'_>, area: Rect) {
        self.processes_area = Some(area);
        let is_focused = self.focus == FocusSection::Processes;
        let block = panel_block("Processes", is_focused, self.theme);
        let inner = block.inner(area);
        frame.render_widget(block, area);

        if inner.width == 0 || inner.height == 0 {
            return;
        }

        if self.telemetry().is_none() {
            render_placeholder(frame, inner, "Waiting for telemetry...", self.theme);
            return;
        }

        let procs = self.processes().to_vec();
        if procs.is_empty() {
            render_placeholder(frame, inner, "No process samples", self.theme);
            return;
        }

        let visible_rows = inner.height as usize;
        let selected_idx = self
            .selected_process_pid
            .and_then(|pid| procs.iter().position(|p| p.pid == pid))
            .unwrap_or(0);
        let start = scroll_offset(selected_idx, visible_rows, procs.len());
        let width = inner.width as usize;

        for (row_idx, proc_info) in procs.iter().skip(start).take(visible_rows).enumerate() {
            let y = inner.y + row_idx as u16;
            let row_rect = Rect::new(inner.x, y, inner.width, 1);
            self.process_row_hitboxes.push((row_rect, proc_info.pid));

            let is_selected = is_focused && self.selected_process_pid == Some(proc_info.pid);
            let marker = if is_selected {
                self.theme.focused_pane_marker()
            } else {
                " "
            };
            let cpu_str = format!("{:>5.1}%", proc_info.cpu_percent.clamp(0.0, 100.0));
            let rss_str = format!("{:>5}", format_rss(proc_info.rss_bytes));
            let stats = format!(" {cpu_str} {rss_str}");
            let stats_w = stats.width();
            let prefix = format!("{marker} ");
            let name_budget = width.saturating_sub(prefix.width() + stats_w);
            let name_text = pad_or_truncate(&proc_info.name, name_budget);

            let row_style = if is_selected {
                self.theme.selected_row_style()
            } else {
                self.theme.surface_style()
            };
            let marker_style = if is_selected {
                self.theme.active_marker_style()
            } else {
                self.theme.muted_style()
            };
            let stats_style = if proc_info.cpu_percent >= 50.0 {
                self.theme.warning_style()
            } else {
                self.theme.muted_style()
            };

            let spans = clip_spans_to_width(
                vec![
                    Span::styled(prefix, marker_style),
                    Span::styled(name_text, row_style),
                    Span::styled(stats, stats_style),
                ],
                width,
            );
            frame.render_widget(
                Paragraph::new(Line::from(spans)).style(self.theme.surface_style()),
                row_rect,
            );
        }
    }

    fn render_containers_panel(&mut self, frame: &mut Frame<'_>, area: Rect) {
        self.containers_area = Some(area);
        let is_focused = self.focus == FocusSection::Containers;
        let block = panel_block("Docker", is_focused, self.theme);
        let inner = block.inner(area);
        frame.render_widget(block, area);

        if inner.width == 0 || inner.height == 0 {
            return;
        }

        let Some(telemetry) = self.telemetry().cloned() else {
            render_placeholder(frame, inner, "Waiting for telemetry...", self.theme);
            return;
        };

        let containers = match telemetry.docker {
            DockerTelemetry::Off => {
                render_placeholder(frame, inner, "Docker off", self.theme);
                return;
            }
            DockerTelemetry::Running { containers, .. } if containers.is_empty() => {
                render_placeholder(frame, inner, "No containers", self.theme);
                return;
            }
            DockerTelemetry::Running { containers, .. } => containers,
        };

        let visible_rows = inner.height as usize;
        let selected_idx = self
            .selected_container_name
            .as_deref()
            .and_then(|name| containers.iter().position(|c| c.name == name))
            .unwrap_or(0);
        let start = scroll_offset(selected_idx, visible_rows, containers.len());
        let width = inner.width as usize;

        for (row_idx, container) in containers.iter().skip(start).take(visible_rows).enumerate() {
            let y = inner.y + row_idx as u16;
            let row_rect = Rect::new(inner.x, y, inner.width, 1);
            self.container_row_hitboxes
                .push((row_rect, container.name.clone()));

            let is_running = container.state.eq_ignore_ascii_case("running");
            let is_selected = is_focused
                && self.selected_container_name.as_deref() == Some(container.name.as_str());

            let marker = if is_selected {
                self.theme.focused_pane_marker()
            } else {
                " "
            };
            let dot = if is_running {
                if self.theme.use_ascii { "*" } else { "●" }
            } else if self.theme.use_ascii {
                "."
            } else {
                "○"
            };
            let btn_label = if is_running { "[Stop]" } else { "[Start]" };
            let btn_w = btn_label.width();

            let prefix = format!("{marker}{dot} ");
            let prefix_w = prefix.width();
            let state_text = if width >= 34 {
                format!(" ({})", container.state)
            } else {
                String::new()
            };

            let name_and_state_budget = width.saturating_sub(prefix_w + btn_w + 1);
            let combined = format!("{}{}", container.name, state_text);
            let body_text = truncate_to_width(&combined, name_and_state_budget);
            let body_w = body_text.width();
            let gap = width.saturating_sub(prefix_w + body_w + btn_w);

            let marker_style = if is_selected {
                self.theme.active_marker_style()
            } else {
                self.theme.muted_style()
            };
            let dot_style = if is_running {
                self.theme.ok_accent_style()
            } else {
                self.theme.muted_style()
            };
            let name_style = if is_selected {
                self.theme.selected_row_style()
            } else {
                self.theme.surface_style()
            };
            let btn_style = if is_running {
                self.theme.warning_style()
            } else {
                self.theme.ok_accent_style()
            };

            let mut spans = vec![
                Span::styled(marker.to_string(), marker_style),
                Span::styled(format!("{dot} "), dot_style),
                Span::styled(body_text, name_style),
            ];
            if gap > 0 && prefix_w + body_w + gap + btn_w <= width {
                spans.push(Span::styled(" ".repeat(gap), self.theme.surface_style()));
                let btn_x = inner.x + (prefix_w + body_w + gap) as u16;
                let btn_rect = Rect::new(btn_x, y, btn_w as u16, 1);
                self.button_hitboxes.push((
                    btn_rect,
                    container_toggle_command(container),
                    container.name.clone(),
                ));
                spans.push(Span::styled(btn_label, btn_style));
            }

            let clipped = clip_spans_to_width(spans, width);
            frame.render_widget(
                Paragraph::new(Line::from(clipped)).style(self.theme.surface_style()),
                row_rect,
            );
        }
    }
}

fn container_toggle_command(container: &ContainerSummary) -> DaemonCommand {
    if container.state.eq_ignore_ascii_case("running") {
        DaemonCommand::StopContainer {
            container: container.name.clone(),
        }
    } else {
        DaemonCommand::StartContainer {
            container: container.name.clone(),
        }
    }
}

fn panel_block<'a>(title: &'a str, focused: bool, theme: Theme) -> Block<'a> {
    let border_style = if focused {
        theme.active_marker_style()
    } else {
        theme.muted_style()
    };
    let title_style = if focused {
        theme.header_style()
    } else {
        theme.muted_style()
    };
    Block::default()
        .borders(Borders::ALL)
        .border_style(border_style)
        .title(Span::styled(format!(" {title} "), title_style))
        .style(theme.surface_style())
}

fn render_placeholder(frame: &mut Frame<'_>, area: Rect, msg: &str, theme: Theme) {
    let text = truncate_to_width(msg, area.width as usize);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(text, theme.muted_style())))
            .style(theme.surface_style()),
        Rect::new(area.x, area.y, area.width, 1),
    );
}

fn step_index(cur: usize, delta: isize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let next = (cur as isize + delta).clamp(0, (len - 1) as isize);
    next as usize
}

fn scroll_offset(selected: usize, visible: usize, total: usize) -> usize {
    if visible == 0 || total <= visible {
        return 0;
    }
    if selected < visible {
        0
    } else {
        (selected + 1 - visible).min(total.saturating_sub(visible))
    }
}

fn format_rss(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

    let b = bytes as f64;
    if b < MIB {
        format!("{:.0}K", b / KIB)
    } else if b < GIB {
        format!("{:.0}M", b / MIB)
    } else {
        format!("{:.1}G", b / GIB)
    }
}

fn rect_contains(rect: Rect, x: u16, y: u16) -> bool {
    x >= rect.x
        && x < rect.x.saturating_add(rect.width)
        && y >= rect.y
        && y < rect.y.saturating_add(rect.height)
}

fn truncate_to_width(s: &str, max_width: usize) -> String {
    let mut out = String::new();
    let mut used = 0usize;
    for ch in s.chars() {
        let w = ch.width().unwrap_or(0);
        if used + w > max_width {
            break;
        }
        used += w;
        out.push(ch);
    }
    out
}

fn pad_or_truncate(s: &str, width: usize) -> String {
    let truncated = truncate_to_width(s, width);
    let pad = width.saturating_sub(truncated.width());
    if pad > 0 {
        format!("{truncated}{}", " ".repeat(pad))
    } else {
        truncated
    }
}

fn clip_spans_to_width(spans: Vec<Span<'static>>, max_width: usize) -> Vec<Span<'static>> {
    let mut remaining = max_width;
    let mut out = Vec::new();
    for span in spans {
        if remaining == 0 {
            break;
        }
        let mut kept = String::new();
        for ch in span.content.chars() {
            let w = ch.width().unwrap_or(0);
            if w > remaining {
                break;
            }
            remaining -= w;
            kept.push(ch);
        }
        if !kept.is_empty() {
            out.push(Span::styled(kept, span.style));
        }
    }
    out
}
