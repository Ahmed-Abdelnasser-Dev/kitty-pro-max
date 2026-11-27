use std::path::PathBuf;

use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, MouseButton, MouseEventKind};
use kpm_core::{CockpitSnapshot, DaemonCommand, DaemonResponse, FolderSuggestion};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::theme::Theme;

/// High-level outcome produced by handling a terminal input event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RailAction {
    None,
    SendCommand(DaemonCommand),
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FormFocus {
    Folder,
    Name,
    Create,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct NewWorkspaceForm {
    folder_input: String,
    name_input: String,
    filter_query: String,
    focus: FormFocus,
    suggestion_cursor: Option<usize>,
}

impl NewWorkspaceForm {
    fn new() -> Self {
        Self {
            folder_input: String::new(),
            name_input: String::new(),
            filter_query: String::new(),
            focus: FormFocus::Folder,
            suggestion_cursor: None,
        }
    }

    fn cycle_forward(&mut self) {
        self.focus = match self.focus {
            FormFocus::Folder => FormFocus::Name,
            FormFocus::Name => FormFocus::Create,
            FormFocus::Create => FormFocus::Cancel,
            FormFocus::Cancel => FormFocus::Folder,
        };
    }

    fn cycle_backward(&mut self) {
        self.focus = match self.focus {
            FormFocus::Folder => FormFocus::Cancel,
            FormFocus::Name => FormFocus::Folder,
            FormFocus::Create => FormFocus::Name,
            FormFocus::Cancel => FormFocus::Create,
        };
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RailMode {
    Normal,
    NewWorkspace(NewWorkspaceForm),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum HitRegion {
    WorkspaceRow {
        workspace_id: String,
        index: usize,
        rect: Rect,
    },
    NewWorkspaceButton {
        rect: Rect,
    },
    FolderField {
        rect: Rect,
    },
    NameField {
        rect: Rect,
    },
    CreateButton {
        rect: Rect,
    },
    CancelButton {
        rect: Rect,
    },
    SuggestionRow {
        index: usize,
        path: PathBuf,
        rect: Rect,
    },
}

/// Pure state + Ratatui renderer + hitbox router for the vertical **Workspace** rail.
#[derive(Debug, Clone)]
pub struct RailApp {
    theme: Theme,
    snapshot: CockpitSnapshot,
    selected_row: usize,
    mode: RailMode,
    error_banner: Option<String>,
    hit_regions: Vec<HitRegion>,
}

impl RailApp {
    /// Creates a new `RailApp` with an empty snapshot and the provided `Theme`.
    #[must_use]
    pub fn new(theme: Theme) -> Self {
        Self {
            theme,
            snapshot: CockpitSnapshot::default(),
            selected_row: 0,
            mode: RailMode::Normal,
            error_banner: None,
            hit_regions: Vec::new(),
        }
    }

    /// Applies an authoritative `DaemonResponse` received from `kpm-daemon`.
    pub fn apply_response(&mut self, response: DaemonResponse) {
        match response {
            DaemonResponse::Snapshot(snap) => {
                let active_idx = snap.workspaces.iter().position(|w| w.is_active);
                self.snapshot = snap;
                if matches!(self.mode, RailMode::Normal) {
                    if let Some(idx) = active_idx {
                        self.selected_row = idx;
                    } else {
                        self.clamp_selected_row();
                    }
                }
                self.error_banner = None;
            }
            DaemonResponse::Ok => {
                if matches!(self.mode, RailMode::NewWorkspace(_)) {
                    self.mode = RailMode::Normal;
                    self.clamp_selected_row();
                }
                self.error_banner = None;
            }
            DaemonResponse::Error { message } => {
                self.error_banner = Some(message);
            }
        }
    }

    /// Handles a Crossterm input event (mouse click or keyboard key) and returns any `RailAction`.
    pub fn handle_event(&mut self, event: Event) -> RailAction {
        match event {
            Event::Key(key_event) => self.handle_key(key_event),
            Event::Mouse(mouse_event) => {
                if matches!(mouse_event.kind, MouseEventKind::Down(MouseButton::Left)) {
                    self.handle_left_click(mouse_event.column, mouse_event.row)
                } else {
                    RailAction::None
                }
            }
            _ => RailAction::None,
        }
    }

    /// Renders the vertical **Workspace** rail into `area` and refreshes click hitboxes.
    pub fn render(&mut self, frame: &mut Frame<'_>, area: Rect) {
        self.hit_regions.clear();
        if area.width == 0 || area.height == 0 {
            return;
        }

        // Paint inherited terminal surface without overriding background color.
        let bg_fill = Paragraph::new("").style(self.theme.surface_style());
        frame.render_widget(bg_fill, area);

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(2), // Header + hairline
                Constraint::Min(1),    // Body (workspace list or inline creation)
                Constraint::Length(1), // Footer hints
            ])
            .split(area);

        self.render_header(frame, chunks[0]);
        match self.mode.clone() {
            RailMode::Normal => self.render_workspace_list(frame, chunks[1]),
            RailMode::NewWorkspace(form) => self.render_new_workspace_form(frame, chunks[1], &form),
        }
        self.render_footer(frame, chunks[2]);
    }

    fn render_header(&self, frame: &mut Frame<'_>, area: Rect) {
        if area.height == 0 {
            return;
        }
        let width = area.width as usize;
        let title = truncate_cells(" WORKSPACES", width);
        let divider = "─".repeat(width);
        let lines = vec![
            Line::from(Span::styled(title, self.theme.header_style())),
            Line::from(Span::styled(divider, self.theme.muted_style())),
        ];
        frame.render_widget(Paragraph::new(lines).style(self.theme.surface_style()), area);
    }

    fn render_workspace_list(&mut self, frame: &mut Frame<'_>, area: Rect) {
        let mut y = area.y;
        let max_y = area.y.saturating_add(area.height);
        let width = area.width as usize;

        if let Some(err) = &self.error_banner
            && y < max_y
        {
            let msg = truncate_cells(&format!("! {}", sanitize_display(err)), width);
            let row_rect = Rect::new(area.x, y, area.width, 1);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(msg, self.theme.error_style()))),
                row_rect,
            );
            y += 1;
        }

        let visible_rows = max_y.saturating_sub(y) as usize;
        let total_rows = self.snapshot.workspaces.len() + 1;
        let (start_row, end_row) = scroll_window(self.selected_row, total_rows, visible_rows);

        for idx in start_row..end_row {
            if y >= max_y {
                break;
            }
            let row_rect = Rect::new(area.x, y, area.width, 1);
            let is_selected = self.selected_row == idx;

            if let Some(ws) = self.snapshot.workspaces.get(idx) {
                let marker = if ws.is_active { "▸" } else { "·" };
                let marker_style = if ws.is_active {
                    self.theme.active_marker_style()
                } else {
                    self.theme.muted_style()
                };
                let label = sanitize_display(&ws.name);
                let available_label = width.saturating_sub(3);
                let text_style = if is_selected {
                    self.theme.selected_row_style()
                } else if ws.is_active {
                    self.theme.header_style()
                } else {
                    self.theme.surface_style()
                };

                let line = Line::from(vec![
                    Span::raw(" "),
                    Span::styled(marker, marker_style),
                    Span::raw(" "),
                    Span::styled(truncate_cells(&label, available_label), text_style),
                ]);
                frame.render_widget(
                    Paragraph::new(line).style(self.theme.surface_style()),
                    row_rect,
                );
                self.hit_regions.push(HitRegion::WorkspaceRow {
                    workspace_id: ws.id.clone(),
                    index: idx,
                    rect: row_rect,
                });
            } else {
                let text_style = if is_selected {
                    self.theme.selected_row_style()
                } else {
                    self.theme.surface_style()
                };
                let label = truncate_cells("New workspace", width.saturating_sub(3));
                let line = Line::from(vec![
                    Span::raw(" "),
                    Span::styled("+", self.theme.plus_accent_style()),
                    Span::raw(" "),
                    Span::styled(label, text_style),
                ]);
                frame.render_widget(
                    Paragraph::new(line).style(self.theme.surface_style()),
                    row_rect,
                );
                self.hit_regions
                    .push(HitRegion::NewWorkspaceButton { rect: row_rect });
            }
            y += 1;
        }
    }

    fn render_new_workspace_form(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        form: &NewWorkspaceForm,
    ) {
        let mut y = area.y;
        let max_y = area.y.saturating_add(area.height);
        let width = area.width as usize;

        if y < max_y {
            let rect = Rect::new(area.x, y, area.width, 1);
            let label_style = if form.focus == FormFocus::Folder {
                self.theme.focus_field_style()
            } else {
                self.theme.muted_style()
            };
            let val = if form.folder_input.is_empty() {
                "type path or pick".to_string()
            } else {
                tail_cells(&sanitize_display(&form.folder_input), width.saturating_sub(9))
            };
            let val_style = if form.folder_input.is_empty() {
                self.theme.muted_style()
            } else {
                self.theme.surface_style()
            };
            let line = Line::from(vec![
                Span::styled(" Folder: ", label_style),
                Span::styled(val, val_style),
            ]);
            frame.render_widget(Paragraph::new(line), rect);
            self.hit_regions.push(HitRegion::FolderField { rect });
            y += 1;
        }

        if y < max_y {
            let rect = Rect::new(area.x, y, area.width, 1);
            let label_style = if form.focus == FormFocus::Name {
                self.theme.focus_field_style()
            } else {
                self.theme.muted_style()
            };
            let default_hint = derive_preview_name(&form.folder_input);
            let (val, val_style) = if form.name_input.is_empty() {
                (
                    truncate_cells(&format!("({default_hint})"), width.saturating_sub(7)),
                    self.theme.muted_style(),
                )
            } else {
                (
                    tail_cells(&sanitize_display(&form.name_input), width.saturating_sub(7)),
                    self.theme.surface_style(),
                )
            };
            let line = Line::from(vec![
                Span::styled(" Name: ", label_style),
                Span::styled(val, val_style),
            ]);
            frame.render_widget(Paragraph::new(line), rect);
            self.hit_regions.push(HitRegion::NameField { rect });
            y += 1;
        }

        if y < max_y {
            let rect = Rect::new(area.x, y, area.width, 1);
            let create_style = if form.focus == FormFocus::Create {
                self.theme.selected_row_style()
            } else {
                self.theme.plus_accent_style()
            };
            let cancel_style = if form.focus == FormFocus::Cancel {
                self.theme.selected_row_style()
            } else {
                self.theme.muted_style()
            };

            let create_text = "[Create]";
            let cancel_text = "[Cancel]";
            let create_w = create_text.len() as u16;
            let cancel_w = cancel_text.len() as u16;
            let line = Line::from(vec![
                Span::raw(" "),
                Span::styled(create_text, create_style),
                Span::raw(" "),
                Span::styled(cancel_text, cancel_style),
            ]);
            frame.render_widget(Paragraph::new(line), rect);

            let create_x = area.x.saturating_add(1);
            let cancel_x = create_x.saturating_add(create_w).saturating_add(1);
            if create_x < area.x.saturating_add(area.width) {
                self.hit_regions.push(HitRegion::CreateButton {
                    rect: Rect::new(
                        create_x,
                        y,
                        create_w.min(area.x.saturating_add(area.width) - create_x),
                        1,
                    ),
                });
            }
            if cancel_x < area.x.saturating_add(area.width) {
                self.hit_regions.push(HitRegion::CancelButton {
                    rect: Rect::new(
                        cancel_x,
                        y,
                        cancel_w.min(area.x.saturating_add(area.width) - cancel_x),
                        1,
                    ),
                });
            }
            y += 1;
        }

        if let Some(err) = &self.error_banner
            && y < max_y
        {
            let msg = truncate_cells(&format!("! {}", sanitize_display(err)), width);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(msg, self.theme.error_style()))),
                Rect::new(area.x, y, area.width, 1),
            );
            y += 1;
        }

        if y < max_y {
            let header = truncate_cells(" Folders:", width);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(header, self.theme.muted_style()))),
                Rect::new(area.x, y, area.width, 1),
            );
            y += 1;
        }

        let visible = self.filtered_suggestions(form);
        let visible_rows = max_y.saturating_sub(y) as usize;
        let cursor = form.suggestion_cursor.unwrap_or(0);
        let (start_idx, end_idx) = scroll_window(cursor, visible.len(), visible_rows);

        for (idx, suggestion) in visible.into_iter().enumerate().take(end_idx).skip(start_idx) {
            if y >= max_y {
                break;
            }
            let rect = Rect::new(area.x, y, area.width, 1);
            let is_highlighted = form.suggestion_cursor == Some(idx);
            let marker = if is_highlighted { "▸" } else { " " };
            let marker_style = if is_highlighted {
                self.theme.active_marker_style()
            } else {
                self.theme.muted_style()
            };
            let label_style = if is_highlighted {
                self.theme.selected_row_style()
            } else {
                self.theme.surface_style()
            };
            let label = truncate_cells(&sanitize_display(&suggestion.name), width.saturating_sub(3));
            let line = Line::from(vec![
                Span::raw(" "),
                Span::styled(marker, marker_style),
                Span::raw(" "),
                Span::styled(label, label_style),
            ]);
            frame.render_widget(Paragraph::new(line), rect);
            self.hit_regions.push(HitRegion::SuggestionRow {
                index: idx,
                path: suggestion.path,
                rect,
            });
            y += 1;
        }
    }

    fn render_footer(&self, frame: &mut Frame<'_>, area: Rect) {
        if area.height == 0 {
            return;
        }
        let width = area.width as usize;
        let hint = match self.mode {
            RailMode::Normal => " ↑↓ ⏎ switch  n new  q",
            RailMode::NewWorkspace(_) => " ↑↓ pick  Tab ⏎  Esc",
        };
        let line = Line::from(Span::styled(
            truncate_cells(hint, width),
            self.theme.muted_style(),
        ));
        frame.render_widget(Paragraph::new(line).style(self.theme.surface_style()), area);
    }

    fn handle_key(&mut self, key: KeyEvent) -> RailAction {
        if key.kind == KeyEventKind::Release {
            return RailAction::None;
        }
        let is_repeat = key.kind == KeyEventKind::Repeat;

        match &mut self.mode {
            RailMode::Normal => match key.code {
                KeyCode::Up | KeyCode::Char('k') => {
                    self.selected_row = self.selected_row.saturating_sub(1);
                    RailAction::None
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    let max_row = self.snapshot.workspaces.len();
                    if self.selected_row < max_row {
                        self.selected_row += 1;
                    }
                    RailAction::None
                }
                KeyCode::Enter if !is_repeat => {
                    if let Some(ws) = self.snapshot.workspaces.get(self.selected_row) {
                        RailAction::SendCommand(DaemonCommand::SwitchWorkspace {
                            workspace_id: ws.id.clone(),
                        })
                    } else {
                        self.open_new_workspace_form();
                        RailAction::None
                    }
                }
                KeyCode::Char('n') if !is_repeat => {
                    self.open_new_workspace_form();
                    RailAction::None
                }
                KeyCode::Char('q') if !is_repeat => RailAction::Quit,
                _ => RailAction::None,
            },
            RailMode::NewWorkspace(_) => self.handle_form_key(key, is_repeat),
        }
    }

    fn handle_form_key(&mut self, key: KeyEvent, is_repeat: bool) -> RailAction {
        match key.code {
            KeyCode::Esc if !is_repeat => {
                self.mode = RailMode::Normal;
                self.error_banner = None;
                self.clamp_selected_row();
                RailAction::None
            }
            KeyCode::Tab => {
                if let RailMode::NewWorkspace(form) = &mut self.mode {
                    form.cycle_forward();
                }
                RailAction::None
            }
            KeyCode::BackTab => {
                if let RailMode::NewWorkspace(form) = &mut self.mode {
                    form.cycle_backward();
                }
                RailAction::None
            }
            KeyCode::Up => {
                self.move_suggestion_cursor(-1);
                RailAction::None
            }
            KeyCode::Down => {
                self.move_suggestion_cursor(1);
                RailAction::None
            }
            KeyCode::Enter if !is_repeat => self.submit_form_or_cancel(),
            KeyCode::Backspace => {
                if let RailMode::NewWorkspace(form) = &mut self.mode {
                    match form.focus {
                        FormFocus::Folder => {
                            form.folder_input.pop();
                            form.filter_query = form.folder_input.clone();
                            form.suggestion_cursor = None;
                        }
                        FormFocus::Name => {
                            form.name_input.pop();
                        }
                        FormFocus::Create | FormFocus::Cancel => {}
                    }
                }
                RailAction::None
            }
            KeyCode::Char(c) => {
                if let RailMode::NewWorkspace(form) = &mut self.mode {
                    match form.focus {
                        FormFocus::Folder => {
                            form.folder_input.push(c);
                            form.filter_query = form.folder_input.clone();
                            form.suggestion_cursor = None;
                        }
                        FormFocus::Name => {
                            form.name_input.push(c);
                        }
                        FormFocus::Create | FormFocus::Cancel => {}
                    }
                }
                RailAction::None
            }
            _ => RailAction::None,
        }
    }

    fn handle_left_click(&mut self, col: u16, row: u16) -> RailAction {
        let hit = self
            .hit_regions
            .iter()
            .find(|region| rect_contains(region.rect(), col, row))
            .cloned();

        let Some(region) = hit else {
            return RailAction::None;
        };

        match region {
            HitRegion::WorkspaceRow {
                workspace_id,
                index,
                ..
            } => {
                self.selected_row = index;
                RailAction::SendCommand(DaemonCommand::SwitchWorkspace { workspace_id })
            }
            HitRegion::NewWorkspaceButton { .. } => {
                self.open_new_workspace_form();
                RailAction::None
            }
            HitRegion::FolderField { .. } => {
                if let RailMode::NewWorkspace(form) = &mut self.mode {
                    form.focus = FormFocus::Folder;
                }
                RailAction::None
            }
            HitRegion::NameField { .. } => {
                if let RailMode::NewWorkspace(form) = &mut self.mode {
                    form.focus = FormFocus::Name;
                }
                RailAction::None
            }
            HitRegion::SuggestionRow { index, path, .. } => {
                if let RailMode::NewWorkspace(form) = &mut self.mode {
                    form.suggestion_cursor = Some(index);
                    form.folder_input = path.display().to_string();
                }
                RailAction::None
            }
            HitRegion::CreateButton { .. } => self.submit_form(),
            HitRegion::CancelButton { .. } => {
                self.mode = RailMode::Normal;
                self.error_banner = None;
                self.clamp_selected_row();
                RailAction::None
            }
        }
    }

    fn open_new_workspace_form(&mut self) {
        self.error_banner = None;
        self.mode = RailMode::NewWorkspace(NewWorkspaceForm::new());
    }

    fn move_suggestion_cursor(&mut self, delta: isize) {
        let RailMode::NewWorkspace(form) = &self.mode else {
            return;
        };
        let visible = self.filtered_suggestions(form);
        if visible.is_empty() {
            return;
        }

        let next_idx = match (form.suggestion_cursor, delta) {
            (None, d) if d >= 0 => 0,
            (None, _) => visible.len() - 1,
            (Some(cur), d) if d >= 0 => (cur + d as usize).min(visible.len() - 1),
            (Some(cur), d) => cur.saturating_sub(d.unsigned_abs()),
        };

        let chosen_path = visible[next_idx].path.display().to_string();
        if let RailMode::NewWorkspace(form) = &mut self.mode {
            form.suggestion_cursor = Some(next_idx);
            form.folder_input = chosen_path;
        }
    }

    fn submit_form_or_cancel(&mut self) -> RailAction {
        if let RailMode::NewWorkspace(form) = &self.mode
            && form.focus == FormFocus::Cancel
        {
            self.mode = RailMode::Normal;
            self.error_banner = None;
            self.clamp_selected_row();
            return RailAction::None;
        }
        self.submit_form()
    }

    fn submit_form(&mut self) -> RailAction {
        let RailMode::NewWorkspace(form) = &self.mode else {
            return RailAction::None;
        };
        let visible = self.filtered_suggestions(form);

        let folder_trimmed = form.folder_input.trim();
        let chosen_path = if !folder_trimmed.is_empty() {
            Some(PathBuf::from(folder_trimmed))
        } else {
            form.suggestion_cursor
                .and_then(|idx| visible.get(idx))
                .map(|s| s.path.clone())
        };

        let Some(root_dir) = chosen_path else {
            self.error_banner = Some("Enter or pick a folder".into());
            return RailAction::None;
        };

        let name = {
            let trimmed = form.name_input.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        };

        RailAction::SendCommand(DaemonCommand::CreateWorkspace { root_dir, name })
    }

    fn filtered_suggestions(&self, form: &NewWorkspaceForm) -> Vec<FolderSuggestion> {
        let query = form.filter_query.trim().to_lowercase();
        if query.is_empty() {
            return self.snapshot.folder_suggestions.clone();
        }
        self.snapshot
            .folder_suggestions
            .iter()
            .filter(|s| {
                s.name.to_lowercase().contains(&query)
                    || s.path.to_string_lossy().to_lowercase().contains(&query)
            })
            .cloned()
            .collect()
    }

    fn clamp_selected_row(&mut self) {
        let max_row = self.snapshot.workspaces.len();
        if self.selected_row > max_row {
            self.selected_row = max_row;
        }
    }
}

impl HitRegion {
    const fn rect(&self) -> Rect {
        match self {
            Self::WorkspaceRow { rect, .. }
            | Self::NewWorkspaceButton { rect }
            | Self::FolderField { rect }
            | Self::NameField { rect }
            | Self::CreateButton { rect }
            | Self::CancelButton { rect }
            | Self::SuggestionRow { rect, .. } => *rect,
        }
    }
}

const fn rect_contains(rect: Rect, col: u16, row: u16) -> bool {
    col >= rect.x
        && col < rect.x.saturating_add(rect.width)
        && row >= rect.y
        && row < rect.y.saturating_add(rect.height)
}

fn scroll_window(selected: usize, total: usize, visible_rows: usize) -> (usize, usize) {
    if total == 0 || visible_rows == 0 {
        return (0, 0);
    }
    if total <= visible_rows {
        return (0, total);
    }
    let clamped = selected.min(total - 1);
    let start = if clamped >= visible_rows {
        (clamped + 1 - visible_rows).min(total - visible_rows)
    } else {
        0
    };
    (start, (start + visible_rows).min(total))
}

fn derive_preview_name(folder_input: &str) -> String {
    let trimmed = folder_input.trim();
    if trimmed.is_empty() {
        return "folder name".into();
    }
    PathBuf::from(trimmed)
        .file_name()
        .and_then(|s| s.to_str())
        .map(sanitize_display)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "workspace".into())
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
