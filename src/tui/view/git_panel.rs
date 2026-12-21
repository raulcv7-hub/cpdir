//! Always-visible `[5] Git` box with O(viewport) windowed preview and availability diagnostics.

use ratatui::Frame;
use ratatui::layout::{Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};

use crate::config::limits::DEFAULT_GIT_RECENT_COMMIT_PRESET;
use crate::domain::{GitContextSnapshot, GitDiffStat, GitHistoryMode};
use crate::tui::input::layout::TuiViewportAreas;
use crate::tui::input::split_layout::git_preview_line_count;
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
        frame.render_widget(Paragraph::new(unavailable_git_lines(state)), inner);
        return;
    }

    let fallback_summary = GitContextSummary::default();
    let summary = state.git_summary().unwrap_or(&fallback_summary);
    let active_mode = state.git_history_mode();
    let inner = area.inner(Margin {
        vertical: 1,
        horizontal: 1,
    });
    let total = git_preview_line_count(state);
    let view_h = usize::from(inner.height);
    let max_start = total.saturating_sub(view_h);
    let start = state.git_scroll().min(max_start);
    let end = start.saturating_add(view_h).min(total);

    let (pill_line, pill_rects) = build_git_pill_line(inner, summary, active_mode);
    if start == 0 && view_h >= 1 {
        layout.git_mode_rects = pill_rects;
    }
    if is_focused {
        layout.inspector_body = inner;
        layout.inspector_scroll_top = start;
    }

    // Format and sanitize only the rows inside the active viewport window.
    let mut visible = Vec::with_capacity(end.saturating_sub(start));
    let mut pill_opt = Some(pill_line);
    for idx in start..end {
        if idx == 0
            && let Some(line) = pill_opt.take()
        {
            visible.push(line);
        } else {
            visible.push(render_git_row(idx, state, summary, active_mode));
        }
    }

    let counter = format!(" {} of {total} ", start + 1);
    block = block.title_bottom(
        Line::styled(counter, Style::new().fg(Color::Rgb(140, 145, 155))).right_aligned(),
    );
    frame.render_widget(block, area);
    frame.render_widget(Paragraph::new(visible), inner);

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

fn render_git_row(
    idx: usize,
    state: &TuiAppState,
    summary: &GitContextSummary,
    active_mode: GitHistoryMode,
) -> Line<'static> {
    if idx == 1 {
        return Line::raw("");
    }
    if idx == 2 {
        let head = summary.head_sha.as_deref().unwrap_or("unborn");
        return Line::styled(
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
        );
    }
    let Some(snap) = state.git_snapshot() else {
        return Line::raw("  (Git snapshot preview unavailable)");
    };
    if active_mode == GitHistoryMode::Off {
        return Line::styled(
            "  <git_context> omitted on copy",
            Style::new()
                .fg(Color::Rgb(140, 145, 155))
                .add_modifier(Modifier::DIM),
        );
    }
    resolve_snapshot_row(idx - 3, snap, active_mode)
}

fn resolve_snapshot_row(
    mut offset: usize,
    snap: &GitContextSnapshot,
    active_mode: GitHistoryMode,
) -> Line<'static> {
    if !snap.branches.is_empty() {
        let len = 2 + snap.branches.len();
        if offset < len {
            return format_branch_section(offset, snap);
        }
        offset -= len;
    }

    let wt_rows = snap.working_tree_lines.len().max(1);
    let wt_section_len = 2 + wt_rows + snap.working_diff_numstat.len();
    if offset < wt_section_len {
        return format_working_tree_section(offset, snap, wt_rows);
    }
    offset -= wt_section_len;

    format_commit_section(offset, snap, active_mode)
}

fn format_branch_section(offset: usize, snap: &GitContextSnapshot) -> Line<'static> {
    match offset {
        0 => Line::raw(""),
        1 => section_title("Branches"),
        i => {
            let b = &snap.branches[i - 2];
            let mark = if b.is_current { '*' } else { ' ' };
            let name = sanitize_tui_label(&b.name);
            let up = b
                .upstream
                .as_deref()
                .map_or_else(String::new, |u| format!(" -> {}", sanitize_tui_label(u)));
            Line::raw(format!("    {mark} {name} ({}){up}", b.short_sha))
        }
    }
}

fn format_working_tree_section(
    offset: usize,
    snap: &GitContextSnapshot,
    wt_rows: usize,
) -> Line<'static> {
    match offset {
        0 => Line::raw(""),
        1 => section_title("Working Tree"),
        i if i < 2 + wt_rows => {
            if snap.working_tree_lines.is_empty() {
                Line::styled("    clean", Style::new().fg(Color::Rgb(140, 145, 155)))
            } else {
                Line::raw(format!(
                    "    {}",
                    sanitize_tui_label(&snap.working_tree_lines[i - 2])
                ))
            }
        }
        i => {
            let entry = &snap.working_diff_numstat[i - 2 - wt_rows];
            let stat = match entry.stat {
                GitDiffStat::Text { added, deleted } => format!("+{added} -{deleted}"),
                GitDiffStat::Binary => "binary".to_owned(),
            };
            Line::styled(
                format!("    {stat}  {}", sanitize_tui_label(&entry.rel_path)),
                Style::new().fg(Color::Rgb(245, 210, 75)),
            )
        }
    }
}

fn format_commit_section(
    offset: usize,
    snap: &GitContextSnapshot,
    active_mode: GitHistoryMode,
) -> Line<'static> {
    let cap = match active_mode {
        GitHistoryMode::Full => snap.recent_commits.len(),
        GitHistoryMode::Recent50 => snap
            .recent_commits
            .len()
            .min(DEFAULT_GIT_RECENT_COMMIT_PRESET),
        GitHistoryMode::Off => 0,
    };
    match offset {
        0 => Line::raw(""),
        1 => section_title("Commits"),
        _ if cap == 0 => Line::styled(
            "    (no commits yet)",
            Style::new().fg(Color::Rgb(140, 145, 155)),
        ),
        i => {
            let commit = &snap.recent_commits[i - 2];
            Line::raw(format!(
                "    {} | {}",
                sanitize_tui_label(&commit.short_hash),
                sanitize_tui_label(&commit.subject)
            ))
        }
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

fn section_title(label: &'static str) -> Line<'static> {
    Line::styled(
        format!("  {label}"),
        Style::new()
            .fg(Color::Rgb(85, 220, 125))
            .add_modifier(Modifier::BOLD),
    )
}
