//! Full-body Git context panel showing mode pills, branches, working tree, and commit history.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::domain::{GitDiffStat, GitHistoryMode};
use crate::tui::input::layout::TuiViewportAreas;
use crate::tui::state::{GitContextSummary, InspectorState, TuiAppState};
use crate::tui::view::theme::{format_token_count, sanitize_tui_label};

pub(super) fn render_git_panel(
    frame: &mut Frame<'_>,
    body: Rect,
    state: &TuiAppState,
    layout: &mut TuiViewportAreas,
) {
    let Some(summary) = state.git_summary() else {
        return;
    };
    let active_mode = state.git_history_mode();
    let max_x = body.x.saturating_add(body.width);
    let mut x = body.x.saturating_add(1);
    let mut pill_spans = vec![Span::styled(
        " History: ",
        Style::new()
            .fg(Color::Rgb(195, 202, 214))
            .add_modifier(Modifier::BOLD),
    )];
    x = x.saturating_add(9);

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

    for (idx, (mode, label, color)) in pills.into_iter().enumerate() {
        if idx > 0 {
            pill_spans.push(Span::raw("  "));
            x = x.saturating_add(2);
        }
        let w = u16::try_from(Span::raw(label.as_str()).width()).unwrap_or(0);
        let clipped = w.min(max_x.saturating_sub(x));
        layout.git_mode_rects[idx] = (Rect::new(x, body.y, clipped, 1), mode);
        x = x.saturating_add(w);
        let style = if mode == active_mode {
            Style::new()
                .fg(Color::Rgb(20, 24, 32))
                .bg(color)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(color)
        };
        pill_spans.push(Span::styled(label, style));
    }

    let mut lines = vec![Line::from(pill_spans), Line::raw("")];
    append_snapshot_lines(&mut lines, state, summary);

    let scroll_top = state.inspector().map_or(0, InspectorState::scroll);
    let view_h = usize::from(body.height);
    let max_start = lines.len().saturating_sub(view_h);
    let start = scroll_top.min(max_start);
    let end = start.saturating_add(view_h).min(lines.len());
    layout.inspector_scroll_top = start;

    let widget = Paragraph::new(lines[start..end].to_vec());
    frame.render_widget(widget, body);
}

fn append_snapshot_lines(
    lines: &mut Vec<Line<'static>>,
    state: &TuiAppState,
    summary: &GitContextSummary,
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
    if snap.recent_commits.is_empty() {
        lines.push(Line::styled(
            "    (no commits yet)",
            Style::new().fg(Color::Rgb(140, 145, 155)),
        ));
    } else {
        for commit in &snap.recent_commits {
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
