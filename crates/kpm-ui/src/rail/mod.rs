mod input;
mod render;

use std::path::PathBuf;

use crossterm::event::{Event, MouseButton, MouseEventKind};
use kpm_core::{
    CockpitSnapshot, ConfirmTarget, DaemonCommand, DaemonResponse, FolderSuggestion, LayoutPreset,
    PaneRole, PaneTarget,
};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};

use crate::layout_util::sanitize_display;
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
        target: PaneTarget,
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
    RenameWorkspace { workspace_id: String },
    ChangeWorkspaceFolder { workspace_id: String },
    RenamePane { target: PaneTarget },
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
    Workspace { workspace_id: String },
    Pane { target: PaneTarget },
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
        target: PaneTarget,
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

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(2), // Header + hairline
                Constraint::Min(1),    // Body (workspace list or inline creation)
                Constraint::Length(1), // Footer hints
            ])
            .split(area);

        self.paint_surface(frame, area);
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
            Some(RailRowItem::Pane { target }) => {
                let is_magnified = self.is_workspace_magnified(&target.workspace_id);
                self.context_menu = Some(ContextMenuState {
                    kind: ContextMenuKind::Pane {
                        target,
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
            Some(RailRowItem::Workspace { workspace_id }) => Some(workspace_id),
            Some(RailRowItem::Pane { target }) => Some(target.workspace_id),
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
            Some(RailRowItem::Pane { target }) => {
                self.open_rename_pane_edit(&target);
            }
            _ => {}
        }
    }

    fn start_change_folder_for_selection(&mut self) {
        let workspace_id = match self.selected_item() {
            Some(RailRowItem::Workspace { workspace_id }) => Some(workspace_id),
            Some(RailRowItem::Pane { target }) => Some(target.workspace_id),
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

    fn open_rename_pane_edit(&mut self, target: &PaneTarget) {
        let initial = self
            .snapshot
            .workspaces
            .iter()
            .find(|w| w.id == target.workspace_id)
            .and_then(|w| w.panes.iter().find(|p| p.id == target.pane_id))
            .map(|p| p.title.clone())
            .unwrap_or_default();
        self.error_banner = None;
        self.mode = RailMode::InlineEdit(InlineEditForm {
            kind: InlineEditKind::RenamePane {
                target: target.clone(),
            },
            input: initial,
            filter_query: String::new(),
            focus: InlineFocus::Input,
            suggestion_cursor: None,
        });
    }

    fn request_delete_for_selection(&self) -> RailAction {
        match self.selected_item() {
            Some(RailRowItem::Workspace { workspace_id }) => {
                Self::request_remove_workspace(&workspace_id)
            }
            Some(RailRowItem::Pane { target }) => Self::request_close_pane(target),
            _ => RailAction::None,
        }
    }

    fn request_remove_workspace(workspace_id: &str) -> RailAction {
        RailAction::SendCommand(DaemonCommand::RemoveWorkspace {
            workspace_id: workspace_id.to_string(),
            force: false,
        })
    }

    fn request_close_pane(target: PaneTarget) -> RailAction {
        RailAction::SendCommand(DaemonCommand::ClosePane {
            target,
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

    fn submit_confirm(&self) -> RailAction {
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
                target: PaneTarget::new(workspace_id, pane_id),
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
            InlineEditKind::RenamePane { target } => {
                RailAction::SendCommand(DaemonCommand::RenamePane {
                    target: target.clone(),
                    title: trimmed.to_string(),
                })
            }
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
                        target: PaneTarget::new(&ws.id, &pane.id),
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

fn step_cursor(current: Option<usize>, len: usize, delta: isize) -> usize {
    match (current, delta) {
        (None, d) if d >= 0 => 0,
        (None, _) => len - 1,
        (Some(cur), d) if d >= 0 => (cur + d as usize).min(len - 1),
        (Some(cur), d) => cur.saturating_sub(d.unsigned_abs()),
    }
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
