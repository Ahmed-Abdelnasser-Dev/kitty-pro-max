use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use kpm_core::{
    CockpitSnapshot, DaemonCommand, DaemonResponse, LayoutPreset, PaneRole, WorkspaceState,
};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::theme::Theme;

/// High-level outcome produced by handling an input event in the Top Quick-Action Strip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TopbarAction {
    None,
    SendCommand(DaemonCommand),
    Quit,
}

const ACTION_ROLES: [(&str, &str, PaneRole); 4] = [
    ("Claude", "C", PaneRole::Claude),
    ("Gemini", "G", PaneRole::Gemini),
    ("Codex", "X", PaneRole::Codex),
    ("Shell", "S", PaneRole::Shell),
];

const LAYOUT_PRESETS: [(&str, LayoutPreset); 3] = [
    ("70/30", LayoutPreset::Split70_30),
    ("50/50", LayoutPreset::Split50_50),
    ("Focus", LayoutPreset::Focus),
];

/// Pure state + Ratatui renderer + hitbox router for the single-line Top Quick-Action Strip.
#[derive(Debug, Clone)]
pub struct TopbarApp {
    theme: Theme,
    snapshot: CockpitSnapshot,
    action_hitboxes: Vec<(Rect, PaneRole)>,
    preset_hitboxes: Vec<(Rect, LayoutPreset)>,
}

impl TopbarApp {
    #[must_use]
    pub fn new(theme: Theme) -> Self {
        Self {
            theme,
            snapshot: CockpitSnapshot::default(),
            action_hitboxes: Vec::new(),
            preset_hitboxes: Vec::new(),
        }
    }

    /// Applies an authoritative `DaemonResponse` received from `kpm-daemon`.
    pub fn apply_response(&mut self, response: DaemonResponse) {
        if let DaemonResponse::Snapshot(snap) = response {
            self.snapshot = snap;
        }
    }

    /// Handles a keyboard or mouse event inside the Top Quick-Action Strip.
    pub fn handle_event(&mut self, ev: Event) -> TopbarAction {
        match ev {
            Event::Key(key_ev) => self.handle_key_event(key_ev),
            Event::Mouse(mouse) => {
                if !matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
                    return TopbarAction::None;
                }
                for (rect, role) in &self.action_hitboxes {
                    if rect_contains(*rect, mouse.column, mouse.row) {
                        let force_new = *role == PaneRole::Shell
                            || mouse.modifiers.contains(KeyModifiers::SHIFT);
                        return TopbarAction::SendCommand(DaemonCommand::QuickAction {
                            role: role.clone(),
                            force_new,
                        });
                    }
                }
                for (rect, preset) in &self.preset_hitboxes {
                    if rect_contains(*rect, mouse.column, mouse.row) {
                        return self.preset_action(*preset);
                    }
                }
                TopbarAction::None
            }
            _ => TopbarAction::None,
        }
    }

    fn handle_key_event(&self, key: KeyEvent) -> TopbarAction {
        if !matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
            return TopbarAction::None;
        }
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Char('q') => TopbarAction::Quit,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                TopbarAction::Quit
            }
            KeyCode::Char('c') => Self::quick_action(PaneRole::Claude, shift),
            KeyCode::Char('C') | KeyCode::Char('!') => Self::quick_action(PaneRole::Claude, true),
            KeyCode::Char('1') => Self::quick_action(PaneRole::Claude, shift),
            KeyCode::Char('g') => Self::quick_action(PaneRole::Gemini, shift),
            KeyCode::Char('G') | KeyCode::Char('@') => Self::quick_action(PaneRole::Gemini, true),
            KeyCode::Char('2') => Self::quick_action(PaneRole::Gemini, shift),
            KeyCode::Char('x') => Self::quick_action(PaneRole::Codex, shift),
            KeyCode::Char('X') | KeyCode::Char('#') => Self::quick_action(PaneRole::Codex, true),
            KeyCode::Char('3') => Self::quick_action(PaneRole::Codex, shift),
            KeyCode::Char('s') | KeyCode::Char('S') | KeyCode::Char('4') | KeyCode::Char('$') => {
                Self::quick_action(PaneRole::Shell, true)
            }
            KeyCode::Char('7') => self.preset_action(LayoutPreset::Split70_30),
            KeyCode::Char('5') => self.preset_action(LayoutPreset::Split50_50),
            KeyCode::Char('f') => self.preset_action(LayoutPreset::Focus),
            _ => TopbarAction::None,
        }
    }

    fn quick_action(role: PaneRole, force_new: bool) -> TopbarAction {
        TopbarAction::SendCommand(DaemonCommand::QuickAction { role, force_new })
    }

    fn preset_action(&self, preset: LayoutPreset) -> TopbarAction {
        let Some(ws) = self.active_workspace() else {
            return TopbarAction::None;
        };
        TopbarAction::SendCommand(DaemonCommand::SetLayoutPreset {
            workspace_id: ws.id.clone(),
            preset,
        })
    }

    fn active_workspace(&self) -> Option<&WorkspaceState> {
        self.snapshot
            .active_workspace_id
            .as_deref()
            .and_then(|id| self.snapshot.workspaces.iter().find(|ws| ws.id == id))
            .or_else(|| self.snapshot.workspaces.iter().find(|ws| ws.is_active))
    }

    /// Renders the single-line Top Quick-Action Strip adapted to `area.width`.
    pub fn render(&mut self, frame: &mut Frame<'_>, area: Rect) {
        self.action_hitboxes.clear();
        self.preset_hitboxes.clear();
        if area.width == 0 || area.height == 0 {
            return;
        }

        let line_rect = Rect::new(area.x, area.y, area.width, 1);
        let max_width = area.width as usize;
        let outer_pad = usize::from(max_width >= 20);
        let action_sep = if max_width >= 72 { "  " } else { " " };
        let divider = " │ ";

        let full_actions_w = self.actions_width(false, action_sep.width());
        let compact_actions_w = self.actions_width(true, 1);
        let presets_w = presets_total_width();

        let (compact_actions, show_ws, ws_budget) =
            if max_width >= outer_pad * 2 + divider.width() + full_actions_w + 1 + presets_w + 6 {
                let budget = max_width
                    - outer_pad * 2
                    - divider.width()
                    - full_actions_w
                    - 1
                    - presets_w;
                (false, true, budget)
            } else if max_width >= outer_pad * 2 + full_actions_w + 1 + presets_w {
                (false, false, 0)
            } else if max_width >= outer_pad * 2 + divider.width() + compact_actions_w + 1 + presets_w + 6
            {
                let budget = max_width
                    - outer_pad * 2
                    - divider.width()
                    - compact_actions_w
                    - 1
                    - presets_w;
                (true, true, budget)
            } else {
                (true, false, 0)
            };

        let mut spans: Vec<Span<'static>> = Vec::new();
        let mut cursor_x = area.x;

        if outer_pad > 0 {
            push_span(&mut spans, &mut cursor_x, " ".into(), self.theme.surface_style());
        }

        if show_ws {
            for (text, style) in self.workspace_context_spans(ws_budget) {
                push_span(&mut spans, &mut cursor_x, text, style);
            }
            push_span(
                &mut spans,
                &mut cursor_x,
                divider.into(),
                self.theme.muted_style(),
            );
        }

        let sep = if compact_actions { " " } else { action_sep };
        let focused_role = self
            .active_workspace()
            .and_then(|ws| ws.panes.iter().find(|p| p.is_focused))
            .map(|p| p.role.clone());

        for (idx, (label, short_label, role)) in ACTION_ROLES.iter().enumerate() {
            if idx > 0 {
                push_span(
                    &mut spans,
                    &mut cursor_x,
                    sep.into(),
                    self.theme.surface_style(),
                );
            }
            let icon = self.theme.pane_role_icon(role);
            let icon_style = self.theme.pane_role_style(role);
            let label_style = if focused_role.as_ref() == Some(role) {
                self.theme.header_style()
            } else {
                self.theme.surface_style()
            };

            let start_x = cursor_x;
            if compact_actions {
                push_span(&mut spans, &mut cursor_x, icon.into(), icon_style);
                push_span(
                    &mut spans,
                    &mut cursor_x,
                    (*short_label).into(),
                    label_style,
                );
            } else {
                push_span(&mut spans, &mut cursor_x, format!("{icon} "), icon_style);
                push_span(&mut spans, &mut cursor_x, (*label).into(), label_style);
            }
            let btn_w = cursor_x.saturating_sub(start_x);
            if btn_w > 0 && (cursor_x as usize) <= (area.x as usize + max_width) {
                self.action_hitboxes
                    .push((Rect::new(start_x, area.y, btn_w, 1), role.clone()));
            }
        }

        let used_width = (cursor_x - area.x) as usize;
        let needed_right = presets_w + outer_pad;
        let gap = max_width.saturating_sub(used_width).saturating_sub(needed_right);
        if gap > 0 {
            push_span(
                &mut spans,
                &mut cursor_x,
                " ".repeat(gap),
                self.theme.surface_style(),
            );
        } else if used_width < max_width && max_width.saturating_sub(used_width) > presets_w {
            let small_gap = max_width - used_width - presets_w;
            push_span(
                &mut spans,
                &mut cursor_x,
                " ".repeat(small_gap),
                self.theme.surface_style(),
            );
        }

        let active_layout = self.active_workspace().map(|ws| ws.layout);
        for (idx, (label, preset)) in LAYOUT_PRESETS.iter().enumerate() {
            if idx > 0 {
                push_span(
                    &mut spans,
                    &mut cursor_x,
                    " ".into(),
                    self.theme.surface_style(),
                );
            }
            let style = if active_layout == Some(*preset) {
                self.theme.selected_row_style()
            } else {
                self.theme.muted_style()
            };
            let start_x = cursor_x;
            push_span(&mut spans, &mut cursor_x, (*label).into(), style);
            let w = cursor_x.saturating_sub(start_x);
            if w > 0 && (cursor_x as usize) <= (area.x as usize + max_width) {
                self.preset_hitboxes
                    .push((Rect::new(start_x, area.y, w, 1), *preset));
            }
        }

        if outer_pad > 0 && ((cursor_x - area.x) as usize) < max_width {
            push_span(&mut spans, &mut cursor_x, " ".into(), self.theme.surface_style());
        }

        let clipped = clip_spans_to_width(spans, max_width);
        frame.render_widget(
            Paragraph::new(Line::from(clipped)).style(self.theme.surface_style()),
            line_rect,
        );
    }

    fn actions_width(&self, compact: bool, sep_width: usize) -> usize {
        let items_w: usize = ACTION_ROLES
            .iter()
            .map(|(label, short, role)| {
                let icon_w = self.theme.pane_role_icon(role).width();
                if compact {
                    icon_w + short.width()
                } else {
                    icon_w + 1 + label.width()
                }
            })
            .sum();
        items_w + ACTION_ROLES.len().saturating_sub(1) * sep_width
    }

    fn workspace_context_spans(&self, max_budget: usize) -> Vec<(String, Style)> {
        let Some(ws) = self.active_workspace() else {
            return vec![(
                truncate_cells("No workspace", max_budget),
                self.theme.muted_style(),
            )];
        };

        let name = sanitize_display(&ws.name);
        let dir = sanitize_display(&ws.root_dir.to_string_lossy());
        let name_w = name.width();
        let dir_w = dir.width();

        if name_w + 1 + dir_w <= max_budget {
            let pad = max_budget - (name_w + 1 + dir_w);
            let mut out = vec![
                (name, self.theme.header_style()),
                (format!(" {dir}"), self.theme.muted_style()),
            ];
            if pad > 0 {
                out.push((" ".repeat(pad), self.theme.surface_style()));
            }
            out
        } else if name_w + 6 <= max_budget {
            let dir_budget = max_budget - name_w - 1;
            let short_dir = tail_cells(&dir, dir_budget);
            let used = name_w + 1 + short_dir.width();
            let mut out = vec![
                (name, self.theme.header_style()),
                (format!(" {short_dir}"), self.theme.muted_style()),
            ];
            if used < max_budget {
                out.push((" ".repeat(max_budget - used), self.theme.surface_style()));
            }
            out
        } else {
            let short_name = truncate_cells(&name, max_budget);
            let used = short_name.width();
            let mut out = vec![(short_name, self.theme.header_style())];
            if used < max_budget {
                out.push((" ".repeat(max_budget - used), self.theme.surface_style()));
            }
            out
        }
    }
}

fn presets_total_width() -> usize {
    let labels_w: usize = LAYOUT_PRESETS.iter().map(|(label, _)| label.width()).sum();
    labels_w + LAYOUT_PRESETS.len().saturating_sub(1)
}

fn push_span(spans: &mut Vec<Span<'static>>, cursor_x: &mut u16, text: String, style: Style) {
    let w = text.width() as u16;
    spans.push(Span::styled(text, style));
    *cursor_x = cursor_x.saturating_add(w);
}

fn rect_contains(rect: Rect, x: u16, y: u16) -> bool {
    x >= rect.x
        && x < rect.x.saturating_add(rect.width)
        && y >= rect.y
        && y < rect.y.saturating_add(rect.height)
}

fn sanitize_display(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

fn truncate_cells(text: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    if text.width() <= max_width {
        return text.to_string();
    }
    let mut out = String::new();
    let mut used = 0usize;
    let limit = max_width.saturating_sub(1);
    for ch in text.chars() {
        let w = ch.width().unwrap_or(0);
        if used + w > limit {
            break;
        }
        out.push(ch);
        used += w;
    }
    out.push('…');
    out
}

fn tail_cells(text: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    if text.width() <= max_width {
        return text.to_string();
    }
    let limit = max_width.saturating_sub(1);
    let mut rev_chars = Vec::new();
    let mut used = 0usize;
    for ch in text.chars().rev() {
        let w = ch.width().unwrap_or(0);
        if used + w > limit {
            break;
        }
        rev_chars.push(ch);
        used += w;
    }
    rev_chars.reverse();
    let mut out = String::from("…");
    for ch in rev_chars {
        out.push(ch);
    }
    out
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
