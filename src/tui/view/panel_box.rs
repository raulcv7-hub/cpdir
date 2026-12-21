//! Bordered panel renderer for `[2] Excluded`, `[3] Discarded`, and `[4] Secrets` boxes.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{
    Block, Borders, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, Wrap,
};

use crate::domain::InspectorTab;
use crate::tui::input::layout::TuiViewportAreas;
use crate::tui::input::split_layout::status_note_rows;
use crate::tui::state::TuiAppState;
use crate::tui::view::inspector_row::build_inspector_entry_line;
use crate::tui::view::inspector_tabs::compute_visible_window;
use crate::tui::view::theme::sanitize_tui_label;

#[derive(Debug, Clone, Copy)]
pub(super) struct PanelBoxSpec {
    pub(super) area: Rect,
    pub(super) tab: InspectorTab,
    pub(super) is_focused: bool,
    pub(super) split_slot: Option<usize>,
}

pub(super) fn render_panel_box(
    frame: &mut Frame<'_>,
    spec: PanelBoxSpec,
    state: &TuiAppState,
    layout: &mut TuiViewportAreas,
) {
    let Some(ins) = state.panel_state(spec.tab) else {
        return;
    };
    let counts = state.metrics().counts;
    let total = ins.entries().len();
    let (title, border_style, title_style) = panel_chrome(
        spec.tab,
        panel_badge_count(spec.tab, counts),
        spec.is_focused,
    );
    let counter = if total == 0 {
        " 0 of 0 ".to_owned()
    } else {
        format!(" {} of {total} ", ins.cursor() + 1)
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(border_style)
        .title(Line::styled(title, title_style))
        .title_bottom(
            Line::styled(counter, Style::new().fg(Color::Rgb(140, 145, 155))).right_aligned(),
        );
    let inner = block.inner(spec.area);
    frame.render_widget(block, spec.area);

    let status_h = status_note_rows(ins.status_note(), usize::from(inner.width));
    let sections =
        Layout::vertical([Constraint::Min(0), Constraint::Length(status_h)]).split(inner);
    let body = sections[0];
    let status_area = sections[1];

    let view_h = usize::from(body.height);
    let (start, end) = compute_visible_window(ins.cursor(), ins.scroll(), total, view_h);

    if let Some(slot) = spec.split_slot {
        layout.panel_bodies[slot] = body;
        layout.panel_scroll_tops[slot] = start;
    }
    if spec.is_focused {
        layout.inspector_body = body;
        layout.inspector_scroll_top = start;
    }

    if body.height > 0 {
        let lines = if ins.entries().is_empty() {
            vec![empty_panel_line(spec.tab)]
        } else {
            ins.entries()[start..end]
                .iter()
                .enumerate()
                .map(|(offset, entry)| {
                    build_inspector_entry_line(
                        state,
                        entry,
                        spec.is_focused && start + offset == ins.cursor(),
                    )
                })
                .collect()
        };
        frame.render_widget(Paragraph::new(lines), body);
    }

    if let Some(note) = ins.status_note()
        && status_area.height > 0
    {
        let clean = sanitize_tui_label(note);
        let msg = Line::styled(
            format!(" {clean}"),
            Style::new()
                .fg(Color::Rgb(110, 210, 255))
                .add_modifier(Modifier::BOLD),
        );
        frame.render_widget(Paragraph::new(msg).wrap(Wrap { trim: false }), status_area);
    }

    if total > view_h && view_h >= 2 && spec.area.height >= 5 {
        let max_scroll = total.saturating_sub(view_h);
        let mut sb_state = ScrollbarState::new(max_scroll + 1).position(start);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .thumb_style(Style::new().fg(Color::Rgb(110, 210, 255)));
        frame.render_stateful_widget(
            scrollbar,
            spec.area.inner(Margin {
                vertical: 1,
                horizontal: 0,
            }),
            &mut sb_state,
        );
    }
}

const fn panel_badge_count(tab: InspectorTab, counts: crate::domain::CategoryCounts) -> usize {
    match tab {
        InspectorTab::Unread => counts.unread_files,
        InspectorTab::Discarded => counts.discarded_items,
        InspectorTab::Secrets => counts.total_secret_files,
        InspectorTab::Git => 0,
    }
}

fn panel_chrome(tab: InspectorTab, count: usize, is_focused: bool) -> (String, Style, Style) {
    let (title, active_fg, idle_fg) = match tab {
        InspectorTab::Unread => (
            format!(" [2] Excluded ({count}) "),
            Color::Rgb(245, 210, 75),
            if count > 0 {
                Color::Rgb(155, 135, 70)
            } else {
                Color::Rgb(90, 96, 110)
            },
        ),
        InspectorTab::Discarded => (
            format!(" [3] Discarded ({count}) "),
            Color::Rgb(110, 210, 255),
            Color::Rgb(90, 96, 110),
        ),
        InspectorTab::Secrets => {
            if count > 0 {
                (
                    format!(" [4] Secrets ({count}) "),
                    Color::Rgb(255, 90, 130),
                    Color::Rgb(165, 85, 150),
                )
            } else {
                (
                    format!(" [4] Secrets ({count}) "),
                    Color::Rgb(85, 220, 125),
                    Color::Rgb(60, 120, 82),
                )
            }
        }
        InspectorTab::Git => (
            " [5] Git ".to_owned(),
            Color::Rgb(85, 220, 125),
            Color::Rgb(90, 96, 110),
        ),
    };

    let border_style = Style::new().fg(if is_focused { active_fg } else { idle_fg });
    let title_style = if is_focused {
        Style::new().fg(active_fg).add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(if count > 0 || tab == InspectorTab::Secrets {
            idle_fg
        } else {
            Color::Rgb(160, 168, 180)
        })
    };
    (title, border_style, title_style)
}

fn empty_panel_line(tab: InspectorTab) -> Line<'static> {
    match tab {
        InspectorTab::Unread => Line::styled(
            " No excluded files",
            Style::new().fg(Color::Rgb(140, 145, 155)),
        ),
        InspectorTab::Discarded => Line::styled(
            " No discarded files",
            Style::new().fg(Color::Rgb(140, 145, 155)),
        ),
        InspectorTab::Secrets => Line::styled(
            " ✓ No secrets detected",
            Style::new().fg(Color::Rgb(85, 220, 125)),
        ),
        InspectorTab::Git => Line::raw(""),
    }
}
