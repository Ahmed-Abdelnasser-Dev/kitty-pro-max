use kpm_core::{FolderSuggestion, PaneTarget};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use unicode_width::UnicodeWidthStr;

use crate::layout_util::{
    render_two_button_row, sanitize_display, scroll_window, tail_cells, truncate_cells,
};
use crate::rail::{
    ConfirmFocus, ConfirmPrompt, ContextMenuKind, FormFocus, HitRegion, InlineEditForm,
    InlineEditKind, InlineFocus, NewWorkspaceForm, RailApp, RailMode, RailRowItem,
    derive_preview_name,
};

impl RailApp {
    pub(super) fn paint_surface(&self, frame: &mut Frame<'_>, area: Rect) {
        // Paint inherited terminal surface without overriding background color.
        let bg_fill = Paragraph::new("").style(self.theme.surface_style());
        frame.render_widget(bg_fill, area);
    }

    pub(super) fn render_header(&self, frame: &mut Frame<'_>, area: Rect) {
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
        frame.render_widget(
            Paragraph::new(lines).style(self.theme.surface_style()),
            area,
        );
    }

    pub(super) fn render_workspace_list(&mut self, frame: &mut Frame<'_>, area: Rect) {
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
                RailRowItem::Pane { target } => {
                    if let Some(pane) = self
                        .snapshot
                        .workspaces
                        .iter()
                        .find(|w| w.id == target.workspace_id)
                        .and_then(|w| w.panes.iter().find(|p| p.id == target.pane_id))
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
                            target: PaneTarget::new(&target.workspace_id, &pane.id),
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

    pub(super) fn render_new_workspace_form(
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
                tail_cells(
                    &sanitize_display(&form.folder_input),
                    width.saturating_sub(9),
                )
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
            let (create_rect, cancel_rect) = render_two_button_row(
                frame,
                area,
                y,
                "[Create]",
                create_style,
                "[Cancel]",
                cancel_style,
            );
            if let Some(rect) = create_rect {
                self.hit_regions.push(HitRegion::CreateButton { rect });
            }
            if let Some(rect) = cancel_rect {
                self.hit_regions.push(HitRegion::CancelButton { rect });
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

    pub(super) fn render_inline_edit_form(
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
            let (save_rect, cancel_rect) = render_two_button_row(
                frame,
                area,
                y,
                "[Save]",
                save_style,
                "[Cancel]",
                cancel_style,
            );
            if let Some(rect) = save_rect {
                self.hit_regions.push(HitRegion::InlineSaveButton { rect });
            }
            if let Some(rect) = cancel_rect {
                self.hit_regions.push(HitRegion::CancelButton { rect });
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
            let label =
                truncate_cells(&sanitize_display(&suggestion.name), width.saturating_sub(3));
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

    pub(super) fn render_context_menu(&mut self, frame: &mut Frame<'_>, rail_area: Rect) {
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

    pub(super) fn render_confirm_prompt(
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
            let (confirm_rect, cancel_rect) = render_two_button_row(
                frame,
                area,
                y,
                "[Confirm]",
                confirm_style,
                "[Cancel]",
                cancel_style,
            );
            if let Some(rect) = confirm_rect {
                self.hit_regions.push(HitRegion::ConfirmButton { rect });
            }
            if let Some(rect) = cancel_rect {
                self.hit_regions.push(HitRegion::CancelButton { rect });
            }
        }
    }

    pub(super) fn render_footer(&self, frame: &mut Frame<'_>, area: Rect) {
        if area.height == 0 {
            return;
        }
        let width = area.width as usize;
        let hint = if self.context_menu.is_some() {
            " ↑↓ ⏎ pick  Esc close"
        } else {
            match self.mode {
                RailMode::Normal => " ↑↓ ⏎  m menu  n new",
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
}
