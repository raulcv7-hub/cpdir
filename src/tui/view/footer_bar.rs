//! Borderless single-line contextual keybar with clickable hit-boxes.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::tui::input::layout::{FooterButtonAction, TuiViewportAreas};
use crate::tui::state::{TuiAppState, WorkspacePane};
use crate::tui::view::tree_chrome::{push_sep, span_width};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeybarDensity {
    Wide,
    Medium,
    Compact,
    Minimal,
}

impl KeybarDensity {
    const fn from_width(width: usize) -> Self {
        if width >= 110 {
            Self::Wide
        } else if width >= 92 {
            Self::Medium
        } else if width >= 68 {
            Self::Compact
        } else {
            Self::Minimal
        }
    }

    const fn is_wide(self) -> bool {
        matches!(self, Self::Wide)
    }

    const fn show_medium(self) -> bool {
        matches!(self, Self::Wide | Self::Medium)
    }

    const fn show_compact(self) -> bool {
        !matches!(self, Self::Minimal)
    }
}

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
    let density = KeybarDensity::from_width(usize::from(area.width));
    let sep = if density.is_wide() { "  " } else { " " };
    let mut x = area.x;
    let y = area.y;

    let hints = build_footer_hints(state, density);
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

    if density.is_wide() {
        let extra = if state.focused_pane() == WorkspacePane::Git {
            "  1-5 Pane  ←→ Mode  ↑↓ Scroll"
        } else {
            "  1-5 Pane"
        };
        spans.push(Span::styled(
            extra,
            Style::new().fg(Color::Rgb(140, 145, 155)),
        ));
    }

    let footer = Paragraph::new(Line::from(spans)).style(Style::new().bg(Color::Rgb(28, 33, 44)));
    frame.render_widget(footer, area);
}

fn build_footer_hints(state: &TuiAppState, density: KeybarDensity) -> Vec<FooterHint> {
    let undo_fg = if state.can_undo() {
        Color::Rgb(110, 210, 255)
    } else {
        Color::Rgb(105, 110, 120)
    };
    let focused = state.focused_pane();
    let mut hints = vec![FooterHint {
        key: "[c]",
        label: if density.show_compact() { " Copy" } else { "" },
        fg: Color::Rgb(85, 220, 125),
        action: FooterButtonAction::Copy,
    }];

    push_pane_hints(&mut hints, focused, density, undo_fg);

    hints.push(FooterHint {
        key: "[?]",
        label: if density.is_wide() { " Help" } else { "" },
        fg: Color::Rgb(205, 130, 255),
        action: FooterButtonAction::Help,
    });
    let esc_label = match (focused == WorkspacePane::Tree, density.show_compact()) {
        (true, true) => " Quit",
        (false, true) => " Tree",
        (_, false) => "",
    };
    hints.push(FooterHint {
        key: "[Esc]",
        label: esc_label,
        fg: Color::Rgb(255, 115, 115),
        action: FooterButtonAction::Quit,
    });
    hints
}

fn push_pane_hints(
    hints: &mut Vec<FooterHint>,
    focused: WorkspacePane,
    density: KeybarDensity,
    undo_fg: Color,
) {
    match focused {
        WorkspacePane::Tree => {
            let toggle_label = match density {
                KeybarDensity::Wide => " Toggle",
                KeybarDensity::Medium => " Sel",
                KeybarDensity::Compact | KeybarDensity::Minimal => "",
            };
            hints.push(FooterHint {
                key: "[Space]",
                label: toggle_label,
                fg: Color::Rgb(110, 210, 255),
                action: FooterButtonAction::ToggleSel,
            });
            hints.push(FooterHint {
                key: if density.is_wide() {
                    "[Tab/f]"
                } else {
                    "[Tab]"
                },
                label: if density.show_medium() { " Fold" } else { "" },
                fg: Color::Rgb(245, 210, 75),
                action: FooterButtonAction::Fold,
            });
            push_selection_hints(hints, density, undo_fg);
        }
        WorkspacePane::Excluded | WorkspacePane::Discarded | WorkspacePane::Secrets => {
            hints.push(FooterHint {
                key: "[Space]",
                label: if density.is_wide() { " Toggle" } else { "" },
                fg: Color::Rgb(110, 210, 255),
                action: FooterButtonAction::ToggleSel,
            });
            hints.push(FooterHint {
                key: "[Enter]",
                label: if density.is_wide() { " Reveal" } else { "" },
                fg: Color::Rgb(115, 200, 255),
                action: FooterButtonAction::RevealEntry,
            });
            push_selection_hints(hints, density, undo_fg);
        }
        WorkspacePane::Git => {
            hints.push(FooterHint {
                key: "[Space]",
                label: if density.is_wide() { " Mode" } else { "" },
                fg: Color::Rgb(110, 210, 255),
                action: FooterButtonAction::ToggleSel,
            });
        }
    }
}

fn push_selection_hints(hints: &mut Vec<FooterHint>, density: KeybarDensity, undo_fg: Color) {
    hints.push(FooterHint {
        key: "[a]",
        label: if density.show_medium() { " All" } else { "" },
        fg: Color::Rgb(245, 210, 75),
        action: FooterButtonAction::ToggleAll,
    });
    hints.push(FooterHint {
        key: if density.is_wide() {
            "[Ctrl+Z]"
        } else {
            "[^Z]"
        },
        label: if density.show_medium() { " Undo" } else { "" },
        fg: undo_fg,
        action: FooterButtonAction::Undo,
    });
}
