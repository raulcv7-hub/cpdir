//! Tab bar rendering, dynamic hit-box computation, and window slicing for panel views.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::domain::InspectorTab;
use crate::tui::view::theme::sanitize_tui_label;

pub(super) struct TabBarRects {
    pub(super) tree_rect: Rect,
    pub(super) panel_rects: [Rect; 3],
    pub(super) git_rect: Rect,
}

pub(super) fn render_tab_header(
    frame: &mut Frame<'_>,
    area: Rect,
    active: InspectorTab,
    unread: usize,
    discarded: usize,
    secrets: usize,
    git_branch: Option<&str>,
) -> TabBarRects {
    let max_x = area.x.saturating_add(area.width);
    let mut x = area.x.saturating_add(1);
    let mut spans = vec![Span::raw(" ")];

    let tree_lbl = " Tree ";
    let tree_w = u16::try_from(Span::raw(tree_lbl).width()).unwrap_or(u16::MAX);
    let tree_rect = Rect::new(x, area.y, tree_w.min(max_x.saturating_sub(x)), 1);
    x = x.saturating_add(tree_w);
    spans.push(Span::styled(
        tree_lbl,
        Style::new().fg(Color::Rgb(115, 200, 255)),
    ));

    let tabs = [
        (
            InspectorTab::Unread,
            format!(" Excluded ({unread}) "),
            Color::Rgb(245, 210, 75),
        ),
        (
            InspectorTab::Discarded,
            format!(" Discarded ({discarded}) "),
            Color::Rgb(150, 165, 185),
        ),
        (
            InspectorTab::Secrets,
            format!(" Secrets ({secrets}) "),
            Color::Rgb(205, 130, 255),
        ),
    ];

    let mut panel_rects = [Rect::default(); 3];
    for (idx, (tab, label, color)) in tabs.into_iter().enumerate() {
        spans.push(Span::styled(" | ", Style::new().fg(Color::Rgb(75, 82, 98))));
        x = x.saturating_add(3);
        let label_w = u16::try_from(Span::raw(label.as_str()).width()).unwrap_or(u16::MAX);
        panel_rects[idx] = Rect::new(x, area.y, label_w.min(max_x.saturating_sub(x)), 1);
        x = x.saturating_add(label_w);
        spans.push(Span::styled(label, tab_style(tab == active, color)));
    }

    let mut git_rect = Rect::default();
    if let Some(branch) = git_branch {
        spans.push(Span::styled(" | ", Style::new().fg(Color::Rgb(75, 82, 98))));
        x = x.saturating_add(3);
        let git_label = if branch.is_empty() {
            " Git ".to_owned()
        } else {
            format!(" Git ({}) ", sanitize_tui_label(branch))
        };
        let label_w = u16::try_from(Span::raw(git_label.as_str()).width()).unwrap_or(u16::MAX);
        git_rect = Rect::new(x, area.y, label_w.min(max_x.saturating_sub(x)), 1);
        spans.push(Span::styled(
            git_label,
            tab_style(active == InspectorTab::Git, Color::Rgb(85, 220, 125)),
        ));
    }

    let sep = "─".repeat(usize::from(area.width));
    let widget = Paragraph::new(vec![
        Line::from(spans),
        Line::styled(sep, Style::new().fg(Color::Rgb(75, 82, 98))),
    ]);
    frame.render_widget(widget, area);

    TabBarRects {
        tree_rect,
        panel_rects,
        git_rect,
    }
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

pub(super) const fn tab_name(tab: InspectorTab) -> &'static str {
    match tab {
        InspectorTab::Unread => "Excluded",
        InspectorTab::Discarded => "Discarded",
        InspectorTab::Secrets => "Secrets",
        InspectorTab::Git => "Git",
    }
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
