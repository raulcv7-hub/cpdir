//! Single-line clickable footer action buttons and hit-box recording.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::tui::input::layout::{FooterButtonAction, TuiViewportAreas};
use crate::tui::state::TuiAppState;
use crate::tui::view::tree_chrome::{push_sep, span_width};

struct FooterHint {
    key: &'static str,
    label: &'static str,
    fg: Color,
    action: FooterButtonAction,
}

pub(super) fn render_footer(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &TuiAppState,
    layout: &mut TuiViewportAreas,
) {
    let inner_w = usize::from(area.width.saturating_sub(2));
    let wide = inner_w >= 110;
    let medium = inner_w >= 86;
    let compact = inner_w >= 68;
    let sep = if wide { "  " } else { " " };
    let mut x = area.x.saturating_add(1);
    let y = area.y.saturating_add(1);

    let hints = build_footer_hints(state, wide, medium, compact);
    let mut spans = vec![Span::raw(" ")];
    x = x.saturating_add(1);

    for (idx, hint) in hints.into_iter().enumerate() {
        if idx > 0 {
            push_sep(&mut spans, &mut x, sep);
        }
        let btn_w = span_width(hint.key).saturating_add(span_width(hint.label));
        layout
            .footer_buttons
            .push((Rect::new(x, y, btn_w, 1), hint.action));
        x = x.saturating_add(btn_w);
        spans.push(Span::styled(
            hint.key,
            Style::new().fg(hint.fg).add_modifier(Modifier::BOLD),
        ));
        if !hint.label.is_empty() {
            spans.push(Span::styled(
                hint.label,
                Style::new().fg(Color::Rgb(195, 202, 214)),
            ));
        }
    }

    let footer = Paragraph::new(Line::from(spans))
        .block(Block::default().borders(Borders::ALL).title(" Keys "));
    frame.render_widget(footer, area);
}

fn build_footer_hints(
    state: &TuiAppState,
    wide: bool,
    medium: bool,
    compact: bool,
) -> Vec<FooterHint> {
    let undo_fg = if state.can_undo() {
        Color::Rgb(110, 210, 255)
    } else {
        Color::Rgb(105, 110, 120)
    };
    let mut hints = vec![
        FooterHint {
            key: "[c]",
            label: if compact { " Copy" } else { "" },
            fg: Color::Rgb(85, 220, 125),
            action: FooterButtonAction::Copy,
        },
        FooterHint {
            key: "[Space]",
            label: if wide {
                " Toggle"
            } else if medium {
                " Sel"
            } else {
                ""
            },
            fg: Color::Rgb(110, 210, 255),
            action: FooterButtonAction::ToggleSel,
        },
        FooterHint {
            key: if wide { "[Ctrl+Z]" } else { "[^Z]" },
            label: if medium { " Undo" } else { "" },
            fg: undo_fg,
            action: FooterButtonAction::Undo,
        },
        FooterHint {
            key: "[f/F]",
            label: if medium { " Fold" } else { "" },
            fg: Color::Rgb(245, 210, 75),
            action: FooterButtonAction::Fold,
        },
        FooterHint {
            key: "[a]",
            label: if medium { " All" } else { "" },
            fg: Color::Rgb(245, 210, 75),
            action: FooterButtonAction::ToggleAll,
        },
        FooterHint {
            key: "[2]",
            label: if wide {
                " Excluded"
            } else if medium {
                " Excl"
            } else {
                ""
            },
            fg: Color::Rgb(140, 185, 255),
            action: FooterButtonAction::OpenExcluded,
        },
    ];
    if state.has_git_context() {
        hints.push(FooterHint {
            key: "[5]",
            label: if compact { " Git" } else { "" },
            fg: toggle_hint_color(state.include_git_context()),
            action: FooterButtonAction::CycleGit,
        });
    }
    hints.push(FooterHint {
        key: "[?]",
        label: if wide { " Help" } else { "" },
        fg: Color::Rgb(205, 130, 255),
        action: FooterButtonAction::Help,
    });
    hints.push(FooterHint {
        key: "[Esc]",
        label: if compact { " Quit" } else { "" },
        fg: Color::Rgb(255, 115, 115),
        action: FooterButtonAction::Quit,
    });
    hints
}

const fn toggle_hint_color(enabled: bool) -> Color {
    if enabled {
        Color::Rgb(85, 220, 125)
    } else {
        Color::Rgb(130, 135, 145)
    }
}
