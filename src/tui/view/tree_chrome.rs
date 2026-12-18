//! Single-line clickable header counters and footer action buttons for the lazygit-style TUI.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::domain::{CategoryCounts, GitHistoryMode};
use crate::tui::input::layout::{FooterButtonAction, HeaderChipAction, TuiViewportAreas};
use crate::tui::state::TuiAppState;
use crate::tui::view::theme::{
    format_token_count, sanitize_tui_label, secret_marker_style, total_tokens_style,
};

struct FooterHint {
    key: &'static str,
    label: &'static str,
    fg: Color,
    action: FooterButtonAction,
}

pub(super) fn render_header(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &TuiAppState,
    layout: &mut TuiViewportAreas,
) {
    let counts = state.metrics().counts;
    let inner_w = usize::from(area.width.saturating_sub(2));
    let wide = inner_w >= 86;
    let compact = inner_w < 68;
    let sep = if compact { " | " } else { "  |  " };
    let mut x = area.x.saturating_add(1);
    let y = area.y.saturating_add(1);

    let tok_label = if compact { " Tok: " } else { " Tokens: " };
    let total_str = format_token_count(state.total_effective_tokens());
    let mut spans = vec![
        Span::raw(tok_label),
        Span::styled(total_str.clone(), total_tokens_style()),
    ];
    x = x.saturating_add(span_width(tok_label) + span_width(&total_str));

    push_sep(&mut spans, &mut x, sep);
    let (read_lbl, excl_lbl, disc_lbl, gap) = header_count_labels(counts, wide, compact);
    spans.push(Span::styled(
        read_lbl.clone(),
        Style::new().fg(Color::Rgb(85, 220, 125)),
    ));
    x = x.saturating_add(span_width(&read_lbl));

    push_sep(&mut spans, &mut x, gap);
    push_header_chip(
        &mut spans,
        &mut x,
        y,
        excl_lbl,
        Style::new().fg(Color::Rgb(245, 210, 75)),
        HeaderChipAction::Excluded,
        &mut layout.header_chips,
    );
    push_sep(&mut spans, &mut x, gap);
    push_header_chip(
        &mut spans,
        &mut x,
        y,
        disc_lbl,
        Style::new().fg(Color::Rgb(140, 145, 155)),
        HeaderChipAction::Discarded,
        &mut layout.header_chips,
    );

    if counts.active_secret_files > 0 {
        push_sep(&mut spans, &mut x, sep);
        let lbl = if compact {
            format!("!Sec:{}", counts.active_secret_files)
        } else {
            format!("! Secrets: {}", counts.active_secret_files)
        };
        push_header_chip(
            &mut spans,
            &mut x,
            y,
            lbl,
            secret_marker_style(),
            HeaderChipAction::Secrets,
            &mut layout.header_chips,
        );
    }

    if state.has_git_context() || state.is_git_pending() {
        push_sep(&mut spans, &mut x, sep);
        let (lbl, style) = git_status_chip(state, compact);
        if state.has_git_context() {
            push_header_chip(
                &mut spans,
                &mut x,
                y,
                lbl,
                style,
                HeaderChipAction::Git,
                &mut layout.header_chips,
            );
        } else {
            spans.push(Span::styled(lbl, style));
        }
    }

    let root_name = sanitize_tui_label(&state.tree().nodes()[0].name);
    let header = Paragraph::new(Line::from(spans)).block(
        Block::default()
            .borders(Borders::ALL)
            .title(format!(" cpdir - {root_name} ")),
    );
    frame.render_widget(header, area);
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

fn header_count_labels(
    counts: CategoryCounts,
    wide: bool,
    compact: bool,
) -> (String, String, String, &'static str) {
    if wide {
        (
            format!("Read: {}", counts.read_files),
            format!("Excluded: {}", counts.unread_files),
            format!("Discarded: {}", counts.discarded_items),
            "  ",
        )
    } else if compact {
        (
            format!("R:{}", counts.read_files),
            format!("E:{}", counts.unread_files),
            format!("D:{}", counts.discarded_items),
            " ",
        )
    } else {
        (
            format!("R: {}", counts.read_files),
            format!("E: {}", counts.unread_files),
            format!("D: {}", counts.discarded_items),
            " ",
        )
    }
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
            key: "[Enter]",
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
            key: "[Tab]",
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
            key: "[o]",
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
            key: "[g]",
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

fn push_sep(spans: &mut Vec<Span<'static>>, x: &mut u16, sep: &'static str) {
    spans.push(Span::raw(sep));
    *x = x.saturating_add(span_width(sep));
}

fn push_header_chip(
    spans: &mut Vec<Span<'static>>,
    x: &mut u16,
    y: u16,
    label: String,
    style: Style,
    action: HeaderChipAction,
    out: &mut Vec<(Rect, HeaderChipAction)>,
) {
    let w = span_width(&label);
    out.push((Rect::new(*x, y, w, 1), action));
    *x = x.saturating_add(w);
    spans.push(Span::styled(label, style));
}

fn git_status_chip(state: &TuiAppState, compact: bool) -> (String, Style) {
    if state.is_git_pending() && !state.has_git_context() {
        return (
            if compact { "G:..." } else { "Git: ..." }.to_owned(),
            Style::new().fg(Color::Rgb(245, 210, 75)),
        );
    }
    let mode = state.git_history_mode();
    if mode == GitHistoryMode::Off {
        return (
            if compact { "G:OFF" } else { "Git: OFF" }.to_owned(),
            Style::new()
                .fg(Color::Rgb(120, 125, 135))
                .add_modifier(Modifier::DIM),
        );
    }
    let git_tokens = state.git_context_tokens();
    let mode_tag = match mode {
        GitHistoryMode::Full => "Full",
        GitHistoryMode::Recent50 => "50",
        GitHistoryMode::Off => "OFF",
    };
    let branch = state
        .git_summary()
        .map_or_default(|s| sanitize_tui_label(&s.branch));

    let label = match (compact, branch.is_empty(), git_tokens > 0) {
        (true, _, true) => format!("G:+{}", format_token_count(git_tokens)),
        (true, _, false) => "G:ON".to_owned(),
        (false, true, true) => format!("Git: ON (+{})", format_token_count(git_tokens)),
        (false, true, false) => "Git: ON".to_owned(),
        (false, false, true) => format!(
            "Git: ON ({branch}, {mode_tag} +{})",
            format_token_count(git_tokens)
        ),
        (false, false, false) => format!("Git: ON ({branch}, {mode_tag})"),
    };
    (label, Style::new().fg(Color::Rgb(85, 220, 125)))
}

fn span_width(text: &str) -> u16 {
    u16::try_from(Span::raw(text).width()).unwrap_or(u16::MAX)
}

const fn toggle_hint_color(enabled: bool) -> Color {
    if enabled {
        Color::Rgb(85, 220, 125)
    } else {
        Color::Rgb(130, 135, 145)
    }
}
