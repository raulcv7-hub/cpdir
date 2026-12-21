//! Always-visible `[5] Git` box showing history pills, snapshot preview, and diagnostics.

use ratatui::Frame;
use ratatui::layout::{Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};

use crate::config::limits::DEFAULT_GIT_RECENT_COMMIT_PRESET;
use crate::domain::{GitDiffStat, GitHistoryMode};
use crate::tui::input::layout::TuiViewportAreas;
use crate::tui::state::{GitContextSummary, GitUnavailableReason, TuiAppState};
use crate::tui::view::theme::{format_token_count, sanitize_tui_label};
use crate::tui::view::tree_chrome::span_width;

pub(super) fn render_git_box(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &TuiAppState,
    is_focused: bool,
    layout: &mut TuiViewportAreas,
) {
    let has_git = state.has_git_context();
    let border_fg = match (is_focused, has_git) {
        (true, true) => Color::Rgb(85, 220, 125),
        (true, false) => Color::Rgb(110, 210, 255),
        (false, true) => Color::Rgb(60, 120, 82),
        (false, false) => Color::Rgb(90, 96, 110),
    };
    let title_style = if is_focused {
        Style::new().fg(border_fg).add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(if has_git {
            Color::Rgb(85, 220, 125)
        } else {
            Color::Rgb(160, 168, 180)
        })
    };

    let mut block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(border_fg))
        .title(Line::styled(" [5] Git ", title_style));

    if !has_git {
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let lines = unavailable_git_lines(state);
        frame.render_widget(Paragraph::new(lines), inner);
        return;
    }

    let summary = state.git_summary().cloned().unwrap_or_default();
    let active_mode = state.git_history_mode();
    let inner = area.inner(Margin {
        vertical: 1,
        horizontal: 1,
    });
    let (pill_line, pill_rects) = build_git_pill_line(inner, &summary, active_mode);

    let mut lines = vec![pill_line, Line::raw("")];
    append_snapshot_lines(&mut lines, state, &summary, active_mode);

    let total = lines.len();
    let view_h = usize::from(inner.height);
    let max_start = total.saturating_sub(view_h);
    let start = state.git_scroll().min(max_start);
    let end = start.saturating_add(view_h).min(total);

    if start == 0 && view_h >= 1 {
        layout.git_mode_rects = pill_rects;
    }
    if is_focused {
        layout.inspector_body = inner;
        layout.inspector_scroll_top = start;
    }

    let counter = format!(" {} of {total} ", start + 1);
    block = block.title_bottom(
        Line::styled(counter, Style::new().fg(Color::Rgb(140, 145, 155))).right_aligned(),
    );
    frame.render_widget(block, area);
    frame.render_widget(Paragraph::new(lines[start..end].to_vec()), inner);

    if total > view_h && view_h >= 2 && area.height >= 5 {
        let mut sb_state = ScrollbarState::new(max_start + 1).position(start);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .thumb_style(Style::new().fg(Color::Rgb(85, 220, 125)));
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

fn unavailable_git_lines(state: &TuiAppState) -> Vec<Line<'static>> {
    if state.is_git_pending() {
        return vec![Line::styled(
            " Loading Git metadata...",
            Style::new().fg(Color::Rgb(245, 210, 75)),
        )];
    }
    let (primary, detail) = match state.git_unavailable_reason() {
        Some(GitUnavailableReason::NotInstalled) => (
            " git not installed (check PATH)".to_owned(),
            " Git pills disabled · <git_context> omitted".to_owned(),
        ),
        Some(GitUnavailableReason::Unavailable(reason)) => (
            " Git unavailable".to_owned(),
            format!(" {}", sanitize_tui_label(reason)),
        ),
        Some(GitUnavailableReason::NotARepository) | None => (
            " Not a Git repository".to_owned(),
            " Git pills disabled · <git_context> omitted".to_owned(),
        ),
    };
    vec![
        Line::styled(primary, Style::new().fg(Color::Rgb(160, 168, 180))),
        Line::styled(
            detail,
            Style::new()
                .fg(Color::Rgb(120, 125, 135))
                .add_modifier(Modifier::DIM),
        ),
    ]
}

fn build_git_pill_line(
    inner: Rect,
    summary: &GitContextSummary,
    active_mode: GitHistoryMode,
) -> (Line<'static>, [(Rect, GitHistoryMode); 3]) {
    let prefix = " History: ";
    let max_x = inner.x.saturating_add(inner.width);
    let mut x = inner.x.saturating_add(span_width(prefix));
    let mut spans = vec![Span::styled(
        prefix,
        Style::new()
            .fg(Color::Rgb(195, 202, 214))
            .add_modifier(Modifier::BOLD),
    )];

    let pills = [
        (
            GitHistoryMode::Full,
            format!(" Full (+{}) ", format_token_count(summary.tokens_full)),
            Color::Rgb(85, 220, 125),
        ),
        (
            GitHistoryMode::Recent50,
            format!(" 50 (+{}) ", format_token_count(summary.tokens_recent_50)),
            Color::Rgb(245, 210, 75),
        ),
        (
            GitHistoryMode::Off,
            " OFF (0) ".to_owned(),
            Color::Rgb(255, 115, 115),
        ),
    ];
    let mut rects = [
        (Rect::default(), GitHistoryMode::Full),
        (Rect::default(), GitHistoryMode::Recent50),
        (Rect::default(), GitHistoryMode::Off),
    ];

    for (idx, (mode, label, color)) in pills.into_iter().enumerate() {
        if idx > 0 {
            spans.push(Span::raw("  "));
            x = x.saturating_add(2);
        }
        let w = span_width(label.as_str());
        let clipped = w.min(max_x.saturating_sub(x));
        rects[idx] = (Rect::new(x, inner.y, clipped, 1), mode);
        x = x.saturating_add(w);
        let style = if mode == active_mode {
            Style::new()
                .fg(Color::Rgb(20, 24, 32))
                .bg(color)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(color)
        };
        spans.push(Span::styled(label, style));
    }

    (Line::from(spans), rects)
}

fn append_snapshot_lines(
    lines: &mut Vec<Line<'static>>,
    state: &TuiAppState,
    summary: &GitContextSummary,
    active_mode: GitHistoryMode,
) {
    let head = summary.head_sha.as_deref().unwrap_or("unborn");
    lines.push(Line::styled(
        format!(
            "  HEAD: {} @ {head}  ({} commit(s){})",
            sanitize_tui_label(&summary.branch),
            summary.commit_count,
            if summary.history_truncated {
                ", fallback to 50"
            } else {
                ""
            }
        ),
        Style::new()
            .fg(Color::Rgb(115, 200, 255))
            .add_modifier(Modifier::BOLD),
    ));

    let Some(snap) = state.git_snapshot() else {
        lines.push(Line::raw("  (Git snapshot preview unavailable)"));
        return;
    };
    if active_mode == GitHistoryMode::Off {
        lines.push(Line::styled(
            "  <git_context> omitted on copy",
            Style::new()
                .fg(Color::Rgb(140, 145, 155))
                .add_modifier(Modifier::DIM),
        ));
        return;
    }

    if !snap.branches.is_empty() {
        lines.push(Line::raw(""));
        lines.push(section_title("Branches"));
        for b in &snap.branches {
            let mark = if b.is_current { '*' } else { ' ' };
            let name = sanitize_tui_label(&b.name);
            let up = b
                .upstream
                .as_deref()
                .map_or_else(String::new, |u| format!(" -> {}", sanitize_tui_label(u)));
            lines.push(Line::raw(format!(
                "    {mark} {name} ({}){up}",
                b.short_sha
            )));
        }
    }

    lines.push(Line::raw(""));
    lines.push(section_title("Working Tree"));
    if snap.working_tree_lines.is_empty() {
        lines.push(Line::styled(
            "    clean",
            Style::new().fg(Color::Rgb(140, 145, 155)),
        ));
    } else {
        for item in &snap.working_tree_lines {
            lines.push(Line::raw(format!("    {}", sanitize_tui_label(item))));
        }
    }
    for entry in &snap.working_diff_numstat {
        let stat = match entry.stat {
            GitDiffStat::Text { added, deleted } => format!("+{added} -{deleted}"),
            GitDiffStat::Binary => "binary".to_owned(),
        };
        lines.push(Line::styled(
            format!("    {stat}  {}", sanitize_tui_label(&entry.rel_path)),
            Style::new().fg(Color::Rgb(245, 210, 75)),
        ));
    }

    lines.push(Line::raw(""));
    lines.push(section_title("Commits"));
    let shown_commits = match active_mode {
        GitHistoryMode::Full => &snap.recent_commits[..],
        GitHistoryMode::Recent50 => {
            let cap = snap
                .recent_commits
                .len()
                .min(DEFAULT_GIT_RECENT_COMMIT_PRESET);
            &snap.recent_commits[..cap]
        }
        GitHistoryMode::Off => &[],
    };
    if shown_commits.is_empty() {
        lines.push(Line::styled(
            "    (no commits yet)",
            Style::new().fg(Color::Rgb(140, 145, 155)),
        ));
    } else {
        for commit in shown_commits {
            lines.push(Line::raw(format!(
                "    {} | {}",
                sanitize_tui_label(&commit.short_hash),
                sanitize_tui_label(&commit.subject)
            )));
        }
    }
}

fn section_title(label: &'static str) -> Line<'static> {
    Line::styled(
        format!("  {label}"),
        Style::new()
            .fg(Color::Rgb(85, 220, 125))
            .add_modifier(Modifier::BOLD),
    )
}
