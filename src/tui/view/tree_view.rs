//! Workspace shell renderer and `[1] Tree` scrollable panel component.

use ratatui::Frame;
use ratatui::layout::{Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{
    Block, Borders, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};

use crate::tui::input::layout::{TuiViewportAreas, tree_screen_chunks};
use crate::tui::state::TuiAppState;
use crate::tui::view::footer_bar::render_footer;
use crate::tui::view::split_dashboard::render_workspace_body;
use crate::tui::view::tree_chrome::render_header;
use crate::tui::view::tree_row::build_tree_row_line;

/// Renders header, split or narrow workspace, and borderless keybar without retaining hit-boxes.
pub fn render_tree_view(frame: &mut Frame<'_>, area: Rect, state: &TuiAppState) {
    render_tree_view_with_layout(frame, area, state, &mut TuiViewportAreas::default());
}

/// Renders header, split or narrow workspace, and borderless keybar, recording `layout`.
pub fn render_tree_view_with_layout(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &TuiAppState,
    layout: &mut TuiViewportAreas,
) {
    layout.clear_frame_controls();
    let chunks = tree_screen_chunks(area);

    render_header(frame, chunks[0], state, layout);
    render_workspace_body(frame, area, chunks[1], state, layout);
    render_footer(frame, chunks[2], state, layout);
}

pub(super) fn render_tree_panel(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &TuiAppState,
    is_focused: bool,
) {
    let viewport_height = usize::from(area.height.saturating_sub(2));
    let inner_width = usize::from(area.width.saturating_sub(2));
    let total_rows = state.visible_rows().len();
    let max_scroll = total_rows.saturating_sub(viewport_height);
    let scroll = state.scroll_offset().min(max_scroll);
    let end = scroll.saturating_add(viewport_height).min(total_rows);

    let lines: Vec<Line<'static>> = state.visible_rows()[scroll..end]
        .iter()
        .enumerate()
        .map(|(offset, &row)| {
            build_tree_row_line(state, row, scroll + offset == state.cursor(), inner_width)
        })
        .collect();

    let border_fg = if is_focused {
        Color::Rgb(110, 210, 255)
    } else {
        Color::Rgb(90, 96, 110)
    };
    let title_style = if is_focused {
        Style::new().fg(border_fg).add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(Color::Rgb(160, 168, 180))
    };
    let counter = if total_rows == 0 {
        " 0 of 0 ".to_owned()
    } else {
        format!(" {} of {total_rows} ", state.cursor() + 1)
    };

    let tree_widget = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(border_fg))
            .title(Line::styled(" [1] Tree ", title_style))
            .title_bottom(
                Line::styled(counter, Style::new().fg(Color::Rgb(140, 145, 155))).right_aligned(),
            ),
    );
    frame.render_widget(tree_widget, area);

    if total_rows > viewport_height && viewport_height > 0 {
        let mut sb_state = ScrollbarState::new(max_scroll + 1).position(scroll);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .thumb_style(Style::new().fg(Color::Rgb(110, 210, 255)));
        frame.render_stateful_widget(
            scrollbar,
            area.inner(Margin {
                vertical: 1,
                horizontal: 0,
            }),
            &mut sb_state,
        );
    }
}
