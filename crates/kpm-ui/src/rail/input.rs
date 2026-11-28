use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use kpm_core::DaemonCommand;

use crate::layout_util::rect_contains;
use crate::rail::{
    ConfirmFocus, ContextMenuAction, ContextMenuKind, ContextMenuState, FormFocus, HitRegion,
    InlineEditKind, InlineFocus, RailAction, RailApp, RailMode, RailRowItem,
};

impl RailApp {
    pub(super) fn handle_key(&mut self, key: KeyEvent) -> RailAction {
        if key.kind == KeyEventKind::Release {
            return RailAction::None;
        }
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return RailAction::Quit;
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
                    Some(RailRowItem::Pane { target }) => {
                        RailAction::SendCommand(DaemonCommand::FocusPane {
                            pane_id: target.pane_id,
                        })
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
                    if let Some(RailRowItem::Pane { target }) = self.selected_item() {
                        RailAction::SendCommand(DaemonCommand::SwapMainPane { target })
                    } else {
                        RailAction::None
                    }
                }
                KeyCode::Char('z') if !is_repeat => {
                    if let Some(RailRowItem::Pane { target }) = self.selected_item() {
                        RailAction::SendCommand(DaemonCommand::ToggleMagnifyPane { target })
                    } else {
                        RailAction::None
                    }
                }
                KeyCode::Char('d') | KeyCode::Char('x') | KeyCode::Delete if !is_repeat => {
                    self.request_delete_for_selection()
                }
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

    pub(super) fn handle_left_click(&mut self, col: u16, row: u16) -> RailAction {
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
            HitRegion::PaneRow { target, index, .. } => {
                self.selected_row = index;
                RailAction::SendCommand(DaemonCommand::FocusPane {
                    pane_id: target.pane_id,
                })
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

    pub(super) fn handle_right_click(&mut self, col: u16, row: u16) -> RailAction {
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
            Some(HitRegion::PaneRow { target, index, .. }) => {
                self.selected_row = index;
                let is_magnified = self.is_workspace_magnified(&target.workspace_id);
                self.context_menu = Some(ContextMenuState {
                    kind: ContextMenuKind::Pane {
                        target,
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
                Self::request_remove_workspace(&workspace_id)
            }
            (
                ContextMenuKind::AddPane { workspace_id, .. },
                ContextMenuAction::AddPaneRole(role),
            ) => {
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
            (ContextMenuKind::Pane { target, .. }, ContextMenuAction::FocusPane) => {
                self.context_menu = None;
                RailAction::SendCommand(DaemonCommand::FocusPane {
                    pane_id: target.pane_id,
                })
            }
            (ContextMenuKind::Pane { target, .. }, ContextMenuAction::RenamePane) => {
                self.context_menu = None;
                self.open_rename_pane_edit(&target);
                RailAction::None
            }
            (ContextMenuKind::Pane { target, .. }, ContextMenuAction::SwapMainPane) => {
                self.context_menu = None;
                RailAction::SendCommand(DaemonCommand::SwapMainPane { target })
            }
            (ContextMenuKind::Pane { target, .. }, ContextMenuAction::ToggleMagnifyPane) => {
                self.context_menu = None;
                RailAction::SendCommand(DaemonCommand::ToggleMagnifyPane { target })
            }
            (ContextMenuKind::Pane { target, .. }, ContextMenuAction::ClosePane) => {
                self.context_menu = None;
                Self::request_close_pane(target)
            }
            _ => {
                self.context_menu = None;
                RailAction::None
            }
        }
    }
}
