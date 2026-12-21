//! Narrow-mode clickable tab strip and shared list viewport window calculation.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::tui::input::layout::TuiViewportAreas;
use crate::tui::state::{TuiAppState, WorkspacePane};
use crate::tui::view::tree_chrome::span_width;

pub(super) fn render_narrow_tab_bar(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &TuiAppState,
    layout: &mut TuiViewportAreas,
) {
    let counts = state.metrics().counts;
    let wide = area.width >= 82;
    let active = state.focused_pane();
    let max_x = area.x.saturating_add(area.width);
    let mut x = area.x.saturating_add(1);
    let mut spans = vec![Span::raw(" ")];

    let tree_lbl = " [1] Tree ";
    let tree_w = span_width(tree_lbl);
    layout.inspector_tree_tab_rect = Rect::new(x, area.y, tree_w.min(max_x.saturating_sub(x)), 1);
    x = x.saturating_add(tree_w);
    spans.push(Span::styled(
        tree_lbl,
        tab_style(active == WorkspacePane::Tree, Color::Rgb(115, 200, 255)),
    ));

    let items = if wide {
        [
            (
                WorkspacePane::Excluded,
                format!(" [2] Excluded ({}) ", counts.unread_files),
                Color::Rgb(245, 210, 75),
            ),
            (
                WorkspacePane::Discarded,
                format!(" [3] Discarded ({}) ", counts.discarded_items),
                Color::Rgb(150, 165, 185),
            ),
            (
                WorkspacePane::Secrets,
                format!(" [4] Secrets ({}) ", counts.total_secret_files),
                Color::Rgb(205, 130, 255),
            ),
        ]
    } else {
        [
            (
                WorkspacePane::Excluded,
                " [2] Excl ".to_owned(),
                Color::Rgb(245, 210, 75),
            ),
            (
                WorkspacePane::Discarded,
                " [3] Disc ".to_owned(),
                Color::Rgb(150, 165, 185),
            ),
            (
                WorkspacePane::Secrets,
                " [4] Sec ".to_owned(),
                Color::Rgb(205, 130, 255),
            ),
        ]
    };

    for (idx, (pane, label, color)) in items.into_iter().enumerate() {
        spans.push(Span::styled("|", Style::new().fg(Color::Rgb(75, 82, 98))));
        x = x.saturating_add(1);
        let w = span_width(label.as_str());
        layout.inspector_tab_rects[idx] = Rect::new(x, area.y, w.min(max_x.saturating_sub(x)), 1);
        x = x.saturating_add(w);
        spans.push(Span::styled(label, tab_style(active == pane, color)));
    }

    spans.push(Span::styled("|", Style::new().fg(Color::Rgb(75, 82, 98))));
    x = x.saturating_add(1);
    let git_lbl = " [5] Git ";
    let git_w = span_width(git_lbl);
    layout.inspector_git_tab_rect = Rect::new(x, area.y, git_w.min(max_x.saturating_sub(x)), 1);
    spans.push(Span::styled(
        git_lbl,
        tab_style(active == WorkspacePane::Git, Color::Rgb(85, 220, 125)),
    ));

    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

pub(super) fn compute_visible_window(
    cursor: usize,
    scroll: usize,
    total: usize,
    height: usize,
) -> (usize, usize) {
    if total == 0 || height == 0 {
        return (0, 0);
    }
    let max_start = total.saturating_sub(height);
    let mut start = scroll.min(max_start);
    if cursor < start {
        start = cursor;
    } else if cursor >= start + height {
        start = cursor + 1 - height;
    }
    (start, start.saturating_add(height).min(total))
}

const fn tab_style(is_active: bool, color: Color) -> Style {
    if is_active {
        Style::new()
            .fg(Color::Rgb(20, 24, 32))
            .bg(color)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(color)
    }
}
