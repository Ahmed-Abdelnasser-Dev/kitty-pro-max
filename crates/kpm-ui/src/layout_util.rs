use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Returns `true` when `(col, row)` falls inside `rect`.
#[must_use]
pub const fn rect_contains(rect: Rect, col: u16, row: u16) -> bool {
    col >= rect.x
        && col < rect.x.saturating_add(rect.width)
        && row >= rect.y
        && row < rect.y.saturating_add(rect.height)
}

/// Replaces control characters with spaces so terminal control sequences cannot corrupt UI layout.
#[must_use]
pub fn sanitize_display(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Truncates `text` to at most `max_width` terminal cells, appending `…` when clipped.
#[must_use]
pub fn truncate_cells(text: &str, max_width: usize) -> String {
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

/// Clips `text` to at most `max_width` terminal cells without adding an ellipsis.
#[must_use]
pub fn truncate_hard(text: &str, max_width: usize) -> String {
    let mut out = String::new();
    let mut used = 0usize;
    for ch in text.chars() {
        let w = ch.width().unwrap_or(0);
        if used + w > max_width {
            break;
        }
        used += w;
        out.push(ch);
    }
    out
}

/// Clips or right-pads `text` with spaces to occupy `width` terminal cells.
#[must_use]
pub fn pad_or_truncate(text: &str, width: usize) -> String {
    let truncated = truncate_hard(text, width);
    let pad = width.saturating_sub(truncated.width());
    if pad > 0 {
        format!("{truncated}{}", " ".repeat(pad))
    } else {
        truncated
    }
}

/// Keeps the trailing portion of `text` fitting inside `max_width` cells, prefixed with `…` when clipped.
#[must_use]
pub fn tail_cells(text: &str, max_width: usize) -> String {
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

/// Clips styled `spans` so total terminal cell width does not exceed `max_width`.
#[must_use]
pub fn clip_spans_to_width(spans: Vec<Span<'static>>, max_width: usize) -> Vec<Span<'static>> {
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

/// Computes `(start, end)` slice bounds keeping `selected` visible inside `visible_rows`.
#[must_use]
pub fn scroll_window(selected: usize, total: usize, visible_rows: usize) -> (usize, usize) {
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

/// Renders a two-button row (`" <primary> <cancel>"`) at row `y` and returns `(primary_rect, cancel_rect)`.
pub fn render_two_button_row(
    frame: &mut Frame<'_>,
    area: Rect,
    y: u16,
    primary_label: &str,
    primary_style: Style,
    cancel_label: &str,
    cancel_style: Style,
) -> (Option<Rect>, Option<Rect>) {
    let rect = Rect::new(area.x, y, area.width, 1);
    let line = Line::from(vec![
        Span::raw(" "),
        Span::styled(primary_label.to_string(), primary_style),
        Span::raw(" "),
        Span::styled(cancel_label.to_string(), cancel_style),
    ]);
    frame.render_widget(Paragraph::new(line), rect);

    let area_right = area.x.saturating_add(area.width);
    let primary_w = primary_label.width() as u16;
    let cancel_w = cancel_label.width() as u16;
    let primary_x = area.x.saturating_add(1);
    let cancel_x = primary_x.saturating_add(primary_w).saturating_add(1);

    let primary_rect = (primary_x < area_right && primary_w > 0)
        .then(|| Rect::new(primary_x, y, primary_w.min(area_right - primary_x), 1));
    let cancel_rect = (cancel_x < area_right && cancel_w > 0)
        .then(|| Rect::new(cancel_x, y, cancel_w.min(area_right - cancel_x), 1));

    (primary_rect, cancel_rect)
}
