use std::path::PathBuf;

use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, MouseButton, MouseEventKind};
use kpm_core::{
    CockpitSnapshot, ConfirmTarget, DaemonCommand, DaemonResponse, FolderSuggestion, LayoutPreset,
    PaneRole,
};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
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
enum ContextMenuKind {
    Workspace {
        workspace_id: String,
    },
    AddPane {
        workspace_id: String,
        from_workspace_menu: bool,
    },
    Pane {
        workspace_id: String,
        pane_id: String,
        is_magnified: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ContextMenuAction {
    NewWorkspace,
    RenameWorkspace,
    ChangeFolder,
    OpenAddPane,
    RemoveWorkspace,
    AddPaneRole(PaneRole),
    BackToWorkspaceMenu,
    FocusPane,
    RenamePane,
    SwapMainPane,
    ToggleMagnifyPane,
    ClosePane,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ContextMenuState {
    kind: ContextMenuKind,
    anchor: (u16, u16),
    cursor: usize,
    popup_rect: Option<Rect>,
}

impl ContextMenuState {
    fn items(&self) -> Vec<(&'static str, ContextMenuAction)> {
        match &self.kind {
            ContextMenuKind::Workspace { .. } => vec![
                ("New Workspace", ContextMenuAction::NewWorkspace),
                ("Rename", ContextMenuAction::RenameWorkspace),
                ("Change Folder", ContextMenuAction::ChangeFolder),
                ("Add Pane", ContextMenuAction::OpenAddPane),
                ("Remove", ContextMenuAction::RemoveWorkspace),
            ],
            ContextMenuKind::AddPane {
                from_workspace_menu,
                ..
            } => {
                let mut items = vec![
                    ("Shell", ContextMenuAction::AddPaneRole(PaneRole::Shell)),
                    ("Claude", ContextMenuAction::AddPaneRole(PaneRole::Claude)),
                    ("Gemini", ContextMenuAction::AddPaneRole(PaneRole::Gemini)),
                    ("Codex", ContextMenuAction::AddPaneRole(PaneRole::Codex)),
                ];
                if *from_workspace_menu {
                    items.push(("Back", ContextMenuAction::BackToWorkspaceMenu));
                }
                items
            }
            ContextMenuKind::Pane { is_magnified, .. } => vec![
                ("Focus", ContextMenuAction::FocusPane),
                ("Rename", ContextMenuAction::RenamePane),
                ("Swap Main", ContextMenuAction::SwapMainPane),
                (
                    if *is_magnified { "Restore" } else { "Magnify" },
                    ContextMenuAction::ToggleMagnifyPane,
                ),
                ("Close", ContextMenuAction::ClosePane),
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum InlineEditKind {
    RenameWorkspace {
        workspace_id: String,
    },
    ChangeWorkspaceFolder {
        workspace_id: String,
    },
    RenamePane {
        workspace_id: String,
        pane_id: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InlineFocus {
    Input,
    Save,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InlineEditForm {
    kind: InlineEditKind,
    input: String,
    filter_query: String,
    focus: InlineFocus,
    suggestion_cursor: Option<usize>,
}

impl InlineEditForm {
    fn cycle_forward(&mut self) {
        self.focus = match self.focus {
            InlineFocus::Input => InlineFocus::Save,
            InlineFocus::Save => InlineFocus::Cancel,
            InlineFocus::Cancel => InlineFocus::Input,
        };
    }

    fn cycle_backward(&mut self) {
        self.focus = match self.focus {
            InlineFocus::Input => InlineFocus::Cancel,
            InlineFocus::Save => InlineFocus::Input,
            InlineFocus::Cancel => InlineFocus::Save,
        };
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConfirmFocus {
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ConfirmPrompt {
    target: ConfirmTarget,
    title: String,
    reason: String,
    focus: ConfirmFocus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RailMode {
    Normal,
    NewWorkspace(NewWorkspaceForm),
    InlineEdit(InlineEditForm),
    Confirm(ConfirmPrompt),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RailRowItem {
    Workspace {
        workspace_id: String,
    },
    Pane {
        workspace_id: String,
        pane_id: String,
    },
    NewWorkspace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum HitRegion {
    WorkspaceRow {
        workspace_id: String,
        index: usize,
        rect: Rect,
    },
    PaneRow {
        workspace_id: String,
        pane_id: String,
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
    InlineInputField {
        rect: Rect,
    },
    InlineSaveButton {
        rect: Rect,
    },
    ConfirmButton {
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
    ContextMenuItem {
        index: usize,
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
    context_menu: Option<ContextMenuState>,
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
            context_menu: None,
            error_banner: None,
            hit_regions: Vec::new(),
        }
    }

    /// Applies an authoritative `DaemonResponse` received from `kpm-daemon`.
    pub fn apply_response(&mut self, response: DaemonResponse) {
        match response {
            DaemonResponse::Snapshot(snap) => {
                let was_empty = self.snapshot.workspaces.is_empty();
                let prev_active_ws = self.snapshot.active_workspace_id.clone();
                let prev_item = self.selected_item();
                self.snapshot = snap;
                if matches!(self.mode, RailMode::Normal) {
                    let rows = self.visible_rows();
                    if was_empty || prev_active_ws != self.snapshot.active_workspace_id {
                        if let Some(active_id) = &self.snapshot.active_workspace_id
                            && let Some(idx) = rows.iter().position(|r| {
                                matches!(r, RailRowItem::Workspace { workspace_id } if workspace_id == active_id)
                            })
                        {
                            self.selected_row = idx;
                        } else {
                            self.clamp_selected_row();
                        }
                    } else if let Some(item) = prev_item
                        && let Some(idx) = rows.iter().position(|r| r == &item)
                    {
                        self.selected_row = idx;
                    } else {
                        self.clamp_selected_row();
                    }
                }
                self.error_banner = None;
            }
            DaemonResponse::Ok => {
                if matches!(
                    self.mode,
                    RailMode::NewWorkspace(_) | RailMode::InlineEdit(_) | RailMode::Confirm(_)
                ) {
                    self.mode = RailMode::Normal;
                    self.clamp_selected_row();
                }
                self.error_banner = None;
            }
            DaemonResponse::ConfirmRequired { target, reason } => {
                let title = self.confirm_title_for(&target);
                self.context_menu = None;
                self.error_banner = None;
                self.mode = RailMode::Confirm(ConfirmPrompt {
                    target,
                    title,
                    reason,
                    focus: ConfirmFocus::Confirm,
                });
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
            Event::Mouse(mouse_event) => match mouse_event.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    self.handle_left_click(mouse_event.column, mouse_event.row)
                }
                MouseEventKind::Down(MouseButton::Right) => {
                    self.handle_right_click(mouse_event.column, mouse_event.row)
                }
                _ => RailAction::None,
            },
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
            RailMode::Normal => {
                self.render_workspace_list(frame, chunks[1]);
                if self.context_menu.is_some() {
                    self.render_context_menu(frame, area);
                }
            }
            RailMode::NewWorkspace(form) => self.render_new_workspace_form(frame, chunks[1], &form),
            RailMode::InlineEdit(form) => self.render_inline_edit_form(frame, chunks[1], &form),
            RailMode::Confirm(prompt) => self.render_confirm_prompt(frame, chunks[1], &prompt),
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

        let rows = self.visible_rows();
        let visible_rows = max_y.saturating_sub(y) as usize;
        let total_rows = rows.len();
        let (start_row, end_row) = scroll_window(self.selected_row, total_rows, visible_rows);

        for (idx, item) in rows.iter().enumerate().take(end_row).skip(start_row) {
            if y >= max_y {
                break;
            }
            let row_rect = Rect::new(area.x, y, area.width, 1);
            let is_selected = self.selected_row == idx;

            match item {
                RailRowItem::Workspace { workspace_id } => {
                    if let Some(ws) = self
                        .snapshot
                        .workspaces
                        .iter()
                        .find(|w| &w.id == workspace_id)
                    {
                        let marker = if ws.is_active {
                            self.theme.active_workspace_marker()
                        } else {
                            self.theme.inactive_workspace_marker()
                        };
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
                    }
                }
                RailRowItem::Pane {
                    workspace_id,
                    pane_id,
                } => {
                    if let Some(pane) = self
                        .snapshot
                        .workspaces
                        .iter()
                        .find(|w| &w.id == workspace_id)
                        .and_then(|w| w.panes.iter().find(|p| &p.id == pane_id))
                    {
                        let focus_marker = if pane.is_focused {
                            self.theme.focused_pane_marker()
                        } else {
                            " "
                        };
                        let focus_style = if pane.is_focused {
                            self.theme.active_marker_style()
                        } else {
                            self.theme.muted_style()
                        };
                        let icon = self.theme.pane_role_icon(&pane.role);
                        let icon_style = self.theme.pane_role_style(&pane.role);
                        let title_style = if is_selected {
                            self.theme.selected_row_style()
                        } else if pane.is_focused {
                            self.theme.header_style()
                        } else {
                            self.theme.surface_style()
                        };

                        let reserve_badge = usize::from(pane.has_active_child && width > 8) * 2;
                        let available_title = width.saturating_sub(6 + reserve_badge);
                        let title = truncate_cells(&sanitize_display(&pane.title), available_title);

                        let mut spans = vec![
                            Span::raw("  "),
                            Span::styled(focus_marker, focus_style),
                            Span::raw(" "),
                            Span::styled(icon, icon_style),
                            Span::raw(" "),
                            Span::styled(title, title_style),
                        ];
                        if reserve_badge > 0 {
                            spans.push(Span::raw(" "));
                            spans.push(Span::styled(
                                self.theme.active_child_badge(),
                                self.theme.warning_style(),
                            ));
                        }

                        frame.render_widget(
                            Paragraph::new(Line::from(spans)).style(self.theme.surface_style()),
                            row_rect,
                        );
                        self.hit_regions.push(HitRegion::PaneRow {
                            workspace_id: workspace_id.clone(),
                            pane_id: pane.id.clone(),
                            index: idx,
                            rect: row_rect,
                        });
                    }
                }
                RailRowItem::NewWorkspace => {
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

        let visible = self.filter_suggestions_by_query(&form.filter_query);
        self.render_suggestion_rows(frame, area, y, max_y, &visible, form.suggestion_cursor);
    }

    fn render_inline_edit_form(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        form: &InlineEditForm,
    ) {
        let mut y = area.y;
        let max_y = area.y.saturating_add(area.height);
        let width = area.width as usize;

        let title = match &form.kind {
            InlineEditKind::RenameWorkspace { .. } => " Rename workspace:",
            InlineEditKind::ChangeWorkspaceFolder { .. } => " Change folder:",
            InlineEditKind::RenamePane { .. } => " Rename pane:",
        };
        if y < max_y {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    truncate_cells(title, width),
                    self.theme.header_style(),
                ))),
                Rect::new(area.x, y, area.width, 1),
            );
            y += 1;
        }

        if y < max_y {
            let rect = Rect::new(area.x, y, area.width, 1);
            let label_style = if form.focus == InlineFocus::Input {
                self.theme.focus_field_style()
            } else {
                self.theme.muted_style()
            };
            let display_val = if form.input.is_empty() {
                "type value".to_string()
            } else {
                tail_cells(&sanitize_display(&form.input), width.saturating_sub(3))
            };
            let val_style = if form.input.is_empty() {
                self.theme.muted_style()
            } else {
                self.theme.surface_style()
            };
            let line = Line::from(vec![
                Span::styled(" > ", label_style),
                Span::styled(display_val, val_style),
            ]);
            frame.render_widget(Paragraph::new(line), rect);
            self.hit_regions.push(HitRegion::InlineInputField { rect });
            y += 1;
        }

        if y < max_y {
            let rect = Rect::new(area.x, y, area.width, 1);
            let save_style = if form.focus == InlineFocus::Save {
                self.theme.selected_row_style()
            } else {
                self.theme.plus_accent_style()
            };
            let cancel_style = if form.focus == InlineFocus::Cancel {
                self.theme.selected_row_style()
            } else {
                self.theme.muted_style()
            };

            let save_text = "[Save]";
            let cancel_text = "[Cancel]";
            let save_w = save_text.len() as u16;
            let cancel_w = cancel_text.len() as u16;
            let line = Line::from(vec![
                Span::raw(" "),
                Span::styled(save_text, save_style),
                Span::raw(" "),
                Span::styled(cancel_text, cancel_style),
            ]);
            frame.render_widget(Paragraph::new(line), rect);

            let save_x = area.x.saturating_add(1);
            let cancel_x = save_x.saturating_add(save_w).saturating_add(1);
            if save_x < area.x.saturating_add(area.width) {
                self.hit_regions.push(HitRegion::InlineSaveButton {
                    rect: Rect::new(
                        save_x,
                        y,
                        save_w.min(area.x.saturating_add(area.width) - save_x),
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

        if matches!(form.kind, InlineEditKind::ChangeWorkspaceFolder { .. }) {
            if y < max_y {
                frame.render_widget(
                    Paragraph::new(Line::from(Span::styled(
                        truncate_cells(" Folders:", width),
                        self.theme.muted_style(),
                    ))),
                    Rect::new(area.x, y, area.width, 1),
                );
                y += 1;
            }
            let visible = self.filter_suggestions_by_query(&form.filter_query);
            self.render_suggestion_rows(frame, area, y, max_y, &visible, form.suggestion_cursor);
        }
    }

    fn render_suggestion_rows(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        mut y: u16,
        max_y: u16,
        visible: &[FolderSuggestion],
        suggestion_cursor: Option<usize>,
    ) {
        let width = area.width as usize;
        let visible_rows = max_y.saturating_sub(y) as usize;
        let cursor = suggestion_cursor.unwrap_or(0);
        let (start_idx, end_idx) = scroll_window(cursor, visible.len(), visible_rows);

        for (idx, suggestion) in visible.iter().enumerate().take(end_idx).skip(start_idx) {
            if y >= max_y {
                break;
            }
            let rect = Rect::new(area.x, y, area.width, 1);
            let is_highlighted = suggestion_cursor == Some(idx);
            let marker = if is_highlighted {
                self.theme.focused_pane_marker()
            } else {
                " "
            };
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
                path: suggestion.path.clone(),
                rect,
            });
            y += 1;
        }
    }

    fn render_context_menu(&mut self, frame: &mut Frame<'_>, rail_area: Rect) {
        let Some(menu) = &mut self.context_menu else {
            return;
        };
        let items = menu.items();
        if items.is_empty() || rail_area.width < 4 || rail_area.height < 3 {
            menu.popup_rect = None;
            return;
        }

        let max_item_w = items
            .iter()
            .map(|(label, _)| label.width() + 2)
            .max()
            .unwrap_or(8);
        let popup_w = ((max_item_w + 2) as u16)
            .min(rail_area.width)
            .max(8.min(rail_area.width));
        let popup_h = ((items.len() + 2) as u16).min(rail_area.height);

        let max_x = rail_area.x + rail_area.width.saturating_sub(popup_w);
        let max_y = rail_area.y + rail_area.height.saturating_sub(popup_h);
        let popup_x = menu.anchor.0.clamp(rail_area.x, max_x);
        let popup_y = menu.anchor.1.clamp(rail_area.y, max_y);
        let popup_rect = Rect::new(popup_x, popup_y, popup_w, popup_h);
        menu.popup_rect = Some(popup_rect);

        let title = match &menu.kind {
            ContextMenuKind::Workspace { .. } => " Workspace ",
            ContextMenuKind::AddPane { .. } => " Add Pane ",
            ContextMenuKind::Pane { .. } => " Pane ",
        };

        frame.render_widget(Clear, popup_rect);
        let block = Block::default()
            .title(truncate_cells(title, popup_w.saturating_sub(2) as usize))
            .borders(Borders::ALL)
            .border_style(self.theme.muted_style())
            .style(self.theme.surface_style());
        let inner = block.inner(popup_rect);
        frame.render_widget(block, popup_rect);

        let cursor = menu.cursor.min(items.len().saturating_sub(1));
        let inner_w = inner.width as usize;
        for (idx, (label, _)) in items.iter().enumerate() {
            if idx as u16 >= inner.height {
                break;
            }
            let item_rect = Rect::new(inner.x, inner.y + idx as u16, inner.width, 1);
            let is_selected = idx == cursor;
            let row_style = if is_selected {
                self.theme.selected_row_style()
            } else {
                self.theme.surface_style()
            };
            let prefix = if is_selected {
                self.theme.focused_pane_marker()
            } else {
                " "
            };
            let text = truncate_cells(&format!("{prefix} {label}"), inner_w);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(text, row_style)))
                    .style(self.theme.surface_style()),
                item_rect,
            );
            self.hit_regions.push(HitRegion::ContextMenuItem {
                index: idx,
                rect: item_rect,
            });
        }
    }

    fn render_confirm_prompt(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        prompt: &ConfirmPrompt,
    ) {
        let mut y = area.y;
        let max_y = area.y.saturating_add(area.height);
        let width = area.width as usize;

        if y < max_y {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    truncate_cells(&format!(" {}", sanitize_display(&prompt.title)), width),
                    self.theme.warning_style(),
                ))),
                Rect::new(area.x, y, area.width, 1),
            );
            y += 1;
        }

        if y < max_y {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    truncate_cells(&format!(" {}", sanitize_display(&prompt.reason)), width),
                    self.theme.muted_style(),
                ))),
                Rect::new(area.x, y, area.width, 1),
            );
            y += 1;
        }

        if y < max_y {
            let rect = Rect::new(area.x, y, area.width, 1);
            let confirm_style = if prompt.focus == ConfirmFocus::Confirm {
                self.theme.selected_row_style()
            } else {
                self.theme.error_style()
            };
            let cancel_style = if prompt.focus == ConfirmFocus::Cancel {
                self.theme.selected_row_style()
            } else {
                self.theme.muted_style()
            };

            let confirm_text = "[Confirm]";
            let cancel_text = "[Cancel]";
            let confirm_w = confirm_text.len() as u16;
            let cancel_w = cancel_text.len() as u16;

            let line = Line::from(vec![
                Span::raw(" "),
                Span::styled(confirm_text, confirm_style),
                Span::raw(" "),
                Span::styled(cancel_text, cancel_style),
            ]);
            frame.render_widget(Paragraph::new(line), rect);

            let confirm_x = area.x.saturating_add(1);
            let cancel_x = confirm_x.saturating_add(confirm_w).saturating_add(1);
            if confirm_x < area.x.saturating_add(area.width) {
                self.hit_regions.push(HitRegion::ConfirmButton {
                    rect: Rect::new(
                        confirm_x,
                        y,
                        confirm_w.min(area.x.saturating_add(area.width) - confirm_x),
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
        }
    }

    fn render_footer(&self, frame: &mut Frame<'_>, area: Rect) {
        if area.height == 0 {
            return;
        }
        let width = area.width as usize;
        let hint = if self.context_menu.is_some() {
            " ↑↓ ⏎ pick  Esc close"
        } else {
            match self.mode {
                RailMode::Normal => " ↑↓ ⏎  m menu  n new  q",
                RailMode::NewWorkspace(_) => " ↑↓ pick  Tab ⏎  Esc",
                RailMode::InlineEdit(_) => " Type  Tab ⏎  Esc",
                RailMode::Confirm(_) => " y confirm  n/Esc cancel",
            }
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

        if self.context_menu.is_some() {
            return self.handle_context_menu_key(key, is_repeat);
        }

        match &mut self.mode {
            RailMode::Normal => match key.code {
                KeyCode::Up | KeyCode::Char('k') => {
                    self.selected_row = self.selected_row.saturating_sub(1);
                    RailAction::None
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    let max_row = self.visible_rows().len().saturating_sub(1);
                    if self.selected_row < max_row {
                        self.selected_row += 1;
                    }
                    RailAction::None
                }
                KeyCode::Enter if !is_repeat => match self.selected_item() {
                    Some(RailRowItem::Workspace { workspace_id }) => {
                        RailAction::SendCommand(DaemonCommand::SwitchWorkspace { workspace_id })
                    }
                    Some(RailRowItem::Pane { pane_id, .. }) => {
                        RailAction::SendCommand(DaemonCommand::FocusPane { pane_id })
                    }
                    Some(RailRowItem::NewWorkspace) | None => {
                        self.open_new_workspace_form();
                        RailAction::None
                    }
                },
                KeyCode::Char('n') if !is_repeat => {
                    self.open_new_workspace_form();
                    RailAction::None
                }
                KeyCode::Char('m') | KeyCode::Menu | KeyCode::F(10) if !is_repeat => {
                    self.open_context_menu_for_selection();
                    RailAction::None
                }
                KeyCode::Char('r') if !is_repeat => {
                    self.start_rename_for_selection();
                    RailAction::None
                }
                KeyCode::Char('f') if !is_repeat => {
                    self.start_change_folder_for_selection();
                    RailAction::None
                }
                KeyCode::Char('a') if !is_repeat => {
                    self.open_add_pane_menu_for_selection();
                    RailAction::None
                }
                KeyCode::Char('s') if !is_repeat => {
                    if let Some(RailRowItem::Pane {
                        workspace_id,
                        pane_id,
                    }) = self.selected_item()
                    {
                        RailAction::SendCommand(DaemonCommand::SwapMainPane {
                            workspace_id,
                            pane_id,
                        })
                    } else {
                        RailAction::None
                    }
                }
                KeyCode::Char('z') if !is_repeat => {
                    if let Some(RailRowItem::Pane {
                        workspace_id,
                        pane_id,
                    }) = self.selected_item()
                    {
                        RailAction::SendCommand(DaemonCommand::ToggleMagnifyPane {
                            workspace_id,
                            pane_id,
                        })
                    } else {
                        RailAction::None
                    }
                }
                KeyCode::Char('d') | KeyCode::Char('x') | KeyCode::Delete if !is_repeat => {
                    self.request_delete_for_selection()
                }
                KeyCode::Char('q') if !is_repeat => RailAction::Quit,
                _ => RailAction::None,
            },
            RailMode::NewWorkspace(_) => self.handle_form_key(key, is_repeat),
            RailMode::InlineEdit(_) => self.handle_inline_edit_key(key, is_repeat),
            RailMode::Confirm(_) => self.handle_confirm_key(key, is_repeat),
        }
    }

    fn handle_confirm_key(&mut self, key: KeyEvent, is_repeat: bool) -> RailAction {
        match key.code {
            KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') if !is_repeat => {
                self.mode = RailMode::Normal;
                self.error_banner = None;
                self.clamp_selected_row();
                RailAction::None
            }
            KeyCode::Char('y') | KeyCode::Char('Y') if !is_repeat => self.submit_confirm(),
            KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right => {
                if let RailMode::Confirm(prompt) = &mut self.mode {
                    prompt.focus = match prompt.focus {
                        ConfirmFocus::Confirm => ConfirmFocus::Cancel,
                        ConfirmFocus::Cancel => ConfirmFocus::Confirm,
                    };
                }
                RailAction::None
            }
            KeyCode::Enter if !is_repeat => {
                if let RailMode::Confirm(prompt) = &self.mode
                    && prompt.focus == ConfirmFocus::Cancel
                {
                    self.mode = RailMode::Normal;
                    self.error_banner = None;
                    self.clamp_selected_row();
                    return RailAction::None;
                }
                self.submit_confirm()
            }
            _ => RailAction::None,
        }
    }

    fn handle_context_menu_key(&mut self, key: KeyEvent, is_repeat: bool) -> RailAction {
        let Some(menu) = &mut self.context_menu else {
            return RailAction::None;
        };
        let item_count = menu.items().len();
        match key.code {
            KeyCode::Esc | KeyCode::Char('m') if !is_repeat => {
                if let ContextMenuKind::AddPane {
                    workspace_id,
                    from_workspace_menu: true,
                } = &menu.kind
                    && key.code == KeyCode::Esc
                {
                    menu.kind = ContextMenuKind::Workspace {
                        workspace_id: workspace_id.clone(),
                    };
                    menu.cursor = 0;
                    return RailAction::None;
                }
                self.context_menu = None;
                RailAction::None
            }
            KeyCode::Left | KeyCode::Backspace if !is_repeat => {
                if let ContextMenuKind::AddPane {
                    workspace_id,
                    from_workspace_menu: true,
                } = &menu.kind
                {
                    menu.kind = ContextMenuKind::Workspace {
                        workspace_id: workspace_id.clone(),
                    };
                    menu.cursor = 0;
                }
                RailAction::None
            }
            KeyCode::Up | KeyCode::Char('k') => {
                menu.cursor = menu.cursor.saturating_sub(1);
                RailAction::None
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if menu.cursor + 1 < item_count {
                    menu.cursor += 1;
                }
                RailAction::None
            }
            KeyCode::Right | KeyCode::Enter | KeyCode::Char(' ') if !is_repeat => {
                let idx = menu.cursor;
                if key.code == KeyCode::Right {
                    if let Some((_, ContextMenuAction::OpenAddPane)) = menu.items().get(idx) {
                        return self.execute_context_menu_action(idx);
                    }
                    return RailAction::None;
                }
                self.execute_context_menu_action(idx)
            }
            _ => RailAction::None,
        }
    }

    fn handle_inline_edit_key(&mut self, key: KeyEvent, is_repeat: bool) -> RailAction {
        match key.code {
            KeyCode::Esc if !is_repeat => {
                self.mode = RailMode::Normal;
                self.error_banner = None;
                self.clamp_selected_row();
                RailAction::None
            }
            KeyCode::Tab => {
                if let RailMode::InlineEdit(form) = &mut self.mode {
                    form.cycle_forward();
                }
                RailAction::None
            }
            KeyCode::BackTab => {
                if let RailMode::InlineEdit(form) = &mut self.mode {
                    form.cycle_backward();
                }
                RailAction::None
            }
            KeyCode::Up => {
                self.move_inline_suggestion_cursor(-1);
                RailAction::None
            }
            KeyCode::Down => {
                self.move_inline_suggestion_cursor(1);
                RailAction::None
            }
            KeyCode::Enter if !is_repeat => {
                if let RailMode::InlineEdit(form) = &self.mode
                    && form.focus == InlineFocus::Cancel
                {
                    self.mode = RailMode::Normal;
                    self.error_banner = None;
                    self.clamp_selected_row();
                    return RailAction::None;
                }
                self.submit_inline_edit()
            }
            KeyCode::Backspace => {
                if let RailMode::InlineEdit(form) = &mut self.mode
                    && form.focus == InlineFocus::Input
                {
                    form.input.pop();
                    form.filter_query = form.input.clone();
                    form.suggestion_cursor = None;
                }
                RailAction::None
            }
            KeyCode::Char(c) => {
                if let RailMode::InlineEdit(form) = &mut self.mode
                    && form.focus == InlineFocus::Input
                {
                    form.input.push(c);
                    form.filter_query = form.input.clone();
                    form.suggestion_cursor = None;
                }
                RailAction::None
            }
            _ => RailAction::None,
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
        if let Some(menu) = &self.context_menu {
            let popup_hit = self
                .hit_regions
                .iter()
                .rev()
                .find(|region| {
                    matches!(region, HitRegion::ContextMenuItem { .. })
                        && rect_contains(region.rect(), col, row)
                })
                .cloned();
            if let Some(HitRegion::ContextMenuItem { index, .. }) = popup_hit {
                return self.execute_context_menu_action(index);
            }
            if menu
                .popup_rect
                .is_none_or(|rect| !rect_contains(rect, col, row))
            {
                self.context_menu = None;
            }
            return RailAction::None;
        }

        let hit = self
            .hit_regions
            .iter()
            .rev()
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
            HitRegion::PaneRow {
                pane_id, index, ..
            } => {
                self.selected_row = index;
                RailAction::SendCommand(DaemonCommand::FocusPane { pane_id })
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
            HitRegion::InlineInputField { .. } => {
                if let RailMode::InlineEdit(form) = &mut self.mode {
                    form.focus = InlineFocus::Input;
                }
                RailAction::None
            }
            HitRegion::InlineSaveButton { .. } => self.submit_inline_edit(),
            HitRegion::ConfirmButton { .. } => self.submit_confirm(),
            HitRegion::SuggestionRow { index, path, .. } => {
                match &mut self.mode {
                    RailMode::NewWorkspace(form) => {
                        form.suggestion_cursor = Some(index);
                        form.folder_input = path.display().to_string();
                    }
                    RailMode::InlineEdit(form)
                        if matches!(form.kind, InlineEditKind::ChangeWorkspaceFolder { .. }) =>
                    {
                        form.suggestion_cursor = Some(index);
                        form.input = path.display().to_string();
                    }
                    _ => {}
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
            HitRegion::ContextMenuItem { .. } => RailAction::None,
        }
    }

    fn handle_right_click(&mut self, col: u16, row: u16) -> RailAction {
        if !matches!(self.mode, RailMode::Normal) {
            return RailAction::None;
        }

        let hit = self
            .hit_regions
            .iter()
            .find(|region| {
                matches!(
                    region,
                    HitRegion::WorkspaceRow { .. } | HitRegion::PaneRow { .. }
                ) && rect_contains(region.rect(), col, row)
            })
            .cloned();

        match hit {
            Some(HitRegion::WorkspaceRow {
                workspace_id,
                index,
                ..
            }) => {
                self.selected_row = index;
                self.context_menu = Some(ContextMenuState {
                    kind: ContextMenuKind::Workspace { workspace_id },
                    anchor: (col, row),
                    cursor: 0,
                    popup_rect: None,
                });
            }
            Some(HitRegion::PaneRow {
                workspace_id,
                pane_id,
                index,
                ..
            }) => {
                self.selected_row = index;
                let is_magnified = self.is_workspace_magnified(&workspace_id);
                self.context_menu = Some(ContextMenuState {
                    kind: ContextMenuKind::Pane {
                        workspace_id,
                        pane_id,
                        is_magnified,
                    },
                    anchor: (col, row),
                    cursor: 0,
                    popup_rect: None,
                });
            }
            _ => {
                self.context_menu = None;
            }
        }
        RailAction::None
    }

    fn execute_context_menu_action(&mut self, index: usize) -> RailAction {
        let Some(menu) = self.context_menu.clone() else {
            return RailAction::None;
        };
        let items = menu.items();
        let Some((_, action)) = items.get(index).cloned() else {
            self.context_menu = None;
            return RailAction::None;
        };

        match (menu.kind, action) {
            (ContextMenuKind::Workspace { .. }, ContextMenuAction::NewWorkspace) => {
                self.context_menu = None;
                self.open_new_workspace_form();
                RailAction::None
            }
            (ContextMenuKind::Workspace { workspace_id }, ContextMenuAction::RenameWorkspace) => {
                self.context_menu = None;
                self.open_rename_workspace_edit(&workspace_id);
                RailAction::None
            }
            (ContextMenuKind::Workspace { workspace_id }, ContextMenuAction::ChangeFolder) => {
                self.context_menu = None;
                self.open_change_folder_edit(&workspace_id);
                RailAction::None
            }
            (ContextMenuKind::Workspace { workspace_id }, ContextMenuAction::OpenAddPane) => {
                if let Some(active_menu) = &mut self.context_menu {
                    active_menu.kind = ContextMenuKind::AddPane {
                        workspace_id,
                        from_workspace_menu: true,
                    };
                    active_menu.cursor = 0;
                }
                RailAction::None
            }
            (ContextMenuKind::Workspace { workspace_id }, ContextMenuAction::RemoveWorkspace) => {
                self.context_menu = None;
                self.request_remove_workspace(&workspace_id)
            }
            (ContextMenuKind::AddPane { workspace_id, .. }, ContextMenuAction::AddPaneRole(role)) => {
                self.context_menu = None;
                RailAction::SendCommand(DaemonCommand::AddPane { workspace_id, role })
            }
            (
                ContextMenuKind::AddPane { workspace_id, .. },
                ContextMenuAction::BackToWorkspaceMenu,
            ) => {
                if let Some(active_menu) = &mut self.context_menu {
                    active_menu.kind = ContextMenuKind::Workspace { workspace_id };
                    active_menu.cursor = 0;
                }
                RailAction::None
            }
            (ContextMenuKind::Pane { pane_id, .. }, ContextMenuAction::FocusPane) => {
                self.context_menu = None;
                RailAction::SendCommand(DaemonCommand::FocusPane { pane_id })
            }
            (
                ContextMenuKind::Pane {
                    workspace_id,
                    pane_id,
                    ..
                },
                ContextMenuAction::RenamePane,
            ) => {
                self.context_menu = None;
                self.open_rename_pane_edit(&workspace_id, &pane_id);
                RailAction::None
            }
            (
                ContextMenuKind::Pane {
                    workspace_id,
                    pane_id,
                    ..
                },
                ContextMenuAction::SwapMainPane,
            ) => {
                self.context_menu = None;
                RailAction::SendCommand(DaemonCommand::SwapMainPane {
                    workspace_id,
                    pane_id,
                })
            }
            (
                ContextMenuKind::Pane {
                    workspace_id,
                    pane_id,
                    ..
                },
                ContextMenuAction::ToggleMagnifyPane,
            ) => {
                self.context_menu = None;
                RailAction::SendCommand(DaemonCommand::ToggleMagnifyPane {
                    workspace_id,
                    pane_id,
                })
            }
            (
                ContextMenuKind::Pane {
                    workspace_id,
                    pane_id,
                    ..
                },
                ContextMenuAction::ClosePane,
            ) => {
                self.context_menu = None;
                self.request_close_pane(&workspace_id, &pane_id)
            }
            _ => {
                self.context_menu = None;
                RailAction::None
            }
        }
    }

    fn open_new_workspace_form(&mut self) {
        self.context_menu = None;
        self.error_banner = None;
        self.mode = RailMode::NewWorkspace(NewWorkspaceForm::new());
    }

    fn open_context_menu_for_selection(&mut self) {
        let row = self.selected_row;
        let anchor = (4, (row as u16).saturating_add(3));
        match self.selected_item() {
            Some(RailRowItem::Workspace { workspace_id }) => {
                self.context_menu = Some(ContextMenuState {
                    kind: ContextMenuKind::Workspace { workspace_id },
                    anchor,
                    cursor: 0,
                    popup_rect: None,
                });
            }
            Some(RailRowItem::Pane {
                workspace_id,
                pane_id,
            }) => {
                let is_magnified = self.is_workspace_magnified(&workspace_id);
                self.context_menu = Some(ContextMenuState {
                    kind: ContextMenuKind::Pane {
                        workspace_id,
                        pane_id,
                        is_magnified,
                    },
                    anchor,
                    cursor: 0,
                    popup_rect: None,
                });
            }
            Some(RailRowItem::NewWorkspace) | None => {}
        }
    }

    fn open_add_pane_menu_for_selection(&mut self) {
        let row = self.selected_row;
        let anchor = (4, (row as u16).saturating_add(3));
        let workspace_id = match self.selected_item() {
            Some(RailRowItem::Workspace { workspace_id })
            | Some(RailRowItem::Pane { workspace_id, .. }) => Some(workspace_id),
            _ => self.snapshot.active_workspace_id.clone(),
        };
        if let Some(workspace_id) = workspace_id {
            self.context_menu = Some(ContextMenuState {
                kind: ContextMenuKind::AddPane {
                    workspace_id,
                    from_workspace_menu: false,
                },
                anchor,
                cursor: 0,
                popup_rect: None,
            });
        }
    }

    fn start_rename_for_selection(&mut self) {
        match self.selected_item() {
            Some(RailRowItem::Workspace { workspace_id }) => {
                self.open_rename_workspace_edit(&workspace_id);
            }
            Some(RailRowItem::Pane {
                workspace_id,
                pane_id,
            }) => {
                self.open_rename_pane_edit(&workspace_id, &pane_id);
            }
            _ => {}
        }
    }

    fn start_change_folder_for_selection(&mut self) {
        let workspace_id = match self.selected_item() {
            Some(RailRowItem::Workspace { workspace_id })
            | Some(RailRowItem::Pane { workspace_id, .. }) => Some(workspace_id),
            _ => None,
        };
        if let Some(workspace_id) = workspace_id {
            self.open_change_folder_edit(&workspace_id);
        }
    }

    fn open_rename_workspace_edit(&mut self, workspace_id: &str) {
        let initial = self
            .snapshot
            .workspaces
            .iter()
            .find(|w| w.id == workspace_id)
            .map(|w| w.name.clone())
            .unwrap_or_default();
        self.error_banner = None;
        self.mode = RailMode::InlineEdit(InlineEditForm {
            kind: InlineEditKind::RenameWorkspace {
                workspace_id: workspace_id.to_string(),
            },
            input: initial,
            filter_query: String::new(),
            focus: InlineFocus::Input,
            suggestion_cursor: None,
        });
    }

    fn open_change_folder_edit(&mut self, workspace_id: &str) {
        let initial = self
            .snapshot
            .workspaces
            .iter()
            .find(|w| w.id == workspace_id)
            .map(|w| w.root_dir.display().to_string())
            .unwrap_or_default();
        self.error_banner = None;
        self.mode = RailMode::InlineEdit(InlineEditForm {
            kind: InlineEditKind::ChangeWorkspaceFolder {
                workspace_id: workspace_id.to_string(),
            },
            input: initial,
            filter_query: String::new(),
            focus: InlineFocus::Input,
            suggestion_cursor: None,
        });
    }

    fn open_rename_pane_edit(&mut self, workspace_id: &str, pane_id: &str) {
        let initial = self
            .snapshot
            .workspaces
            .iter()
            .find(|w| w.id == workspace_id)
            .and_then(|w| w.panes.iter().find(|p| p.id == pane_id))
            .map(|p| p.title.clone())
            .unwrap_or_default();
        self.error_banner = None;
        self.mode = RailMode::InlineEdit(InlineEditForm {
            kind: InlineEditKind::RenamePane {
                workspace_id: workspace_id.to_string(),
                pane_id: pane_id.to_string(),
            },
            input: initial,
            filter_query: String::new(),
            focus: InlineFocus::Input,
            suggestion_cursor: None,
        });
    }

    fn request_delete_for_selection(&mut self) -> RailAction {
        match self.selected_item() {
            Some(RailRowItem::Workspace { workspace_id }) => {
                self.request_remove_workspace(&workspace_id)
            }
            Some(RailRowItem::Pane {
                workspace_id,
                pane_id,
            }) => self.request_close_pane(&workspace_id, &pane_id),
            _ => RailAction::None,
        }
    }

    fn request_remove_workspace(&mut self, workspace_id: &str) -> RailAction {
        let ws = self
            .snapshot
            .workspaces
            .iter()
            .find(|w| w.id == workspace_id);
        let active_count = ws
            .map(|w| w.panes.iter().filter(|p| p.has_active_child).count())
            .unwrap_or(0);
        if active_count > 0 {
            let target = ConfirmTarget::Workspace {
                workspace_id: workspace_id.to_string(),
            };
            let title = self.confirm_title_for(&target);
            self.mode = RailMode::Confirm(ConfirmPrompt {
                target,
                title,
                reason: format!("{active_count} active process(es) running"),
                focus: ConfirmFocus::Confirm,
            });
            return RailAction::None;
        }
        RailAction::SendCommand(DaemonCommand::RemoveWorkspace {
            workspace_id: workspace_id.to_string(),
            force: false,
        })
    }

    fn request_close_pane(&mut self, workspace_id: &str, pane_id: &str) -> RailAction {
        let pane = self
            .snapshot
            .workspaces
            .iter()
            .find(|w| w.id == workspace_id)
            .and_then(|w| w.panes.iter().find(|p| p.id == pane_id));
        if pane.is_some_and(|p| p.has_active_child) {
            let target = ConfirmTarget::Pane {
                workspace_id: workspace_id.to_string(),
                pane_id: pane_id.to_string(),
            };
            let title = self.confirm_title_for(&target);
            self.mode = RailMode::Confirm(ConfirmPrompt {
                target,
                title,
                reason: "Active child process running".into(),
                focus: ConfirmFocus::Confirm,
            });
            return RailAction::None;
        }
        RailAction::SendCommand(DaemonCommand::ClosePane {
            workspace_id: workspace_id.to_string(),
            pane_id: pane_id.to_string(),
            force: false,
        })
    }

    fn confirm_title_for(&self, target: &ConfirmTarget) -> String {
        match target {
            ConfirmTarget::Workspace { workspace_id } => {
                let name = self
                    .snapshot
                    .workspaces
                    .iter()
                    .find(|w| &w.id == workspace_id)
                    .map(|w| w.name.as_str())
                    .unwrap_or(workspace_id.as_str());
                format!("Remove '{name}'?")
            }
            ConfirmTarget::Pane {
                workspace_id,
                pane_id,
            } => {
                let title = self
                    .snapshot
                    .workspaces
                    .iter()
                    .find(|w| &w.id == workspace_id)
                    .and_then(|w| w.panes.iter().find(|p| &p.id == pane_id))
                    .map(|p| p.title.as_str())
                    .unwrap_or(pane_id.as_str());
                format!("Close '{title}'?")
            }
        }
    }

    fn submit_confirm(&mut self) -> RailAction {
        let RailMode::Confirm(prompt) = &self.mode else {
            return RailAction::None;
        };
        match &prompt.target {
            ConfirmTarget::Workspace { workspace_id } => {
                RailAction::SendCommand(DaemonCommand::RemoveWorkspace {
                    workspace_id: workspace_id.clone(),
                    force: true,
                })
            }
            ConfirmTarget::Pane {
                workspace_id,
                pane_id,
            } => RailAction::SendCommand(DaemonCommand::ClosePane {
                workspace_id: workspace_id.clone(),
                pane_id: pane_id.clone(),
                force: true,
            }),
        }
    }

    fn is_workspace_magnified(&self, workspace_id: &str) -> bool {
        self.snapshot
            .workspaces
            .iter()
            .find(|w| w.id == workspace_id)
            .is_some_and(|w| w.layout == LayoutPreset::Focus)
    }

    fn move_inline_suggestion_cursor(&mut self, delta: isize) {
        let RailMode::InlineEdit(form) = &self.mode else {
            return;
        };
        if !matches!(form.kind, InlineEditKind::ChangeWorkspaceFolder { .. }) {
            return;
        }
        let visible = self.filter_suggestions_by_query(&form.filter_query);
        if visible.is_empty() {
            return;
        }
        let next_idx = step_cursor(form.suggestion_cursor, visible.len(), delta);
        let chosen_path = visible[next_idx].path.display().to_string();
        if let RailMode::InlineEdit(form) = &mut self.mode {
            form.suggestion_cursor = Some(next_idx);
            form.input = chosen_path;
        }
    }

    fn submit_inline_edit(&mut self) -> RailAction {
        let RailMode::InlineEdit(form) = &self.mode else {
            return RailAction::None;
        };
        let trimmed = form.input.trim();
        if trimmed.is_empty() {
            self.error_banner = Some("Value cannot be empty".into());
            return RailAction::None;
        }
        match &form.kind {
            InlineEditKind::RenameWorkspace { workspace_id } => {
                RailAction::SendCommand(DaemonCommand::RenameWorkspace {
                    workspace_id: workspace_id.clone(),
                    name: trimmed.to_string(),
                })
            }
            InlineEditKind::ChangeWorkspaceFolder { workspace_id } => {
                RailAction::SendCommand(DaemonCommand::ChangeWorkspaceFolder {
                    workspace_id: workspace_id.clone(),
                    root_dir: PathBuf::from(trimmed),
                })
            }
            InlineEditKind::RenamePane {
                workspace_id,
                pane_id,
            } => RailAction::SendCommand(DaemonCommand::RenamePane {
                workspace_id: workspace_id.clone(),
                pane_id: pane_id.clone(),
                title: trimmed.to_string(),
            }),
        }
    }

    fn move_suggestion_cursor(&mut self, delta: isize) {
        let RailMode::NewWorkspace(form) = &self.mode else {
            return;
        };
        let visible = self.filter_suggestions_by_query(&form.filter_query);
        if visible.is_empty() {
            return;
        }

        let next_idx = step_cursor(form.suggestion_cursor, visible.len(), delta);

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
        let visible = self.filter_suggestions_by_query(&form.filter_query);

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

    fn filter_suggestions_by_query(&self, query: &str) -> Vec<FolderSuggestion> {
        let query = query.trim().to_lowercase();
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

    fn visible_rows(&self) -> Vec<RailRowItem> {
        let mut rows = Vec::new();
        for ws in &self.snapshot.workspaces {
            rows.push(RailRowItem::Workspace {
                workspace_id: ws.id.clone(),
            });
            if ws.is_active {
                for pane in &ws.panes {
                    rows.push(RailRowItem::Pane {
                        workspace_id: ws.id.clone(),
                        pane_id: pane.id.clone(),
                    });
                }
            }
        }
        rows.push(RailRowItem::NewWorkspace);
        rows
    }

    fn selected_item(&self) -> Option<RailRowItem> {
        self.visible_rows().get(self.selected_row).cloned()
    }

    fn clamp_selected_row(&mut self) {
        let max_row = self.visible_rows().len().saturating_sub(1);
        if self.selected_row > max_row {
            self.selected_row = max_row;
        }
    }
}

impl HitRegion {
    const fn rect(&self) -> Rect {
        match self {
            Self::WorkspaceRow { rect, .. }
            | Self::PaneRow { rect, .. }
            | Self::NewWorkspaceButton { rect }
            | Self::FolderField { rect }
            | Self::NameField { rect }
            | Self::CreateButton { rect }
            | Self::InlineInputField { rect }
            | Self::InlineSaveButton { rect }
            | Self::ConfirmButton { rect }
            | Self::CancelButton { rect }
            | Self::SuggestionRow { rect, .. }
            | Self::ContextMenuItem { rect, .. } => *rect,
        }
    }
}

fn step_cursor(current: Option<usize>, len: usize, delta: isize) -> usize {
    match (current, delta) {
        (None, d) if d >= 0 => 0,
        (None, _) => len - 1,
        (Some(cur), d) if d >= 0 => (cur + d as usize).min(len - 1),
        (Some(cur), d) => cur.saturating_sub(d.unsigned_abs()),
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
