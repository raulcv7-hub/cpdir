//! Workspace summary card and shared top-entry aggregation for confirmation dialogs.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::domain::{DirectoryTree, NodeKind, format_token_count};
use crate::tui::state::{MemoryProvenance, TuiAppState};
use crate::tui::view::text_fit::truncate_to_display_width;
use crate::tui::view::theme::sanitize_tui_label;

const SUMMARY_TOP_ITEMS: usize = 3;

/// Collects up to `max_items` heaviest selected root children sorted descending by tokens.
pub(super) fn collect_top_heavy_entries(
    state: &TuiAppState,
    max_items: usize,
) -> Vec<(String, usize)> {
    let NodeKind::Directory(root) = &state.tree().nodes()[DirectoryTree::ROOT.index()].kind else {
        return Vec::new();
    };
    let mut items: Vec<(String, usize)> = root
        .children
        .iter()
        .filter_map(|&cid| {
            let tokens = state.metrics().rollups[cid.index()].selected_tokens;
            if tokens == 0 {
                return None;
            }
            let node = &state.tree().nodes()[cid.index()];
            let clean = sanitize_tui_label(&node.name);
            let label = if matches!(node.kind, NodeKind::Directory(_)) {
                format!("{clean}/")
            } else {
                clean
            };
            Some((label, tokens))
        })
        .collect();
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    items.truncate(max_items);
    items
}

pub(super) fn render_summary_box(frame: &mut Frame<'_>, area: Rect, state: &TuiAppState) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Rgb(90, 96, 110)))
        .title(Line::styled(
            " Summary ",
            Style::new()
                .fg(Color::Rgb(195, 202, 214))
                .add_modifier(Modifier::BOLD),
        ));
    let inner = block.inner(area);
    let max_w = usize::from(inner.width);

    let top_summary = format_top_summary(state, SUMMARY_TOP_ITEMS);
    let token_breakdown = format!(
        "files {} | xml {} | git {}",
        format_token_count(state.metrics().counts.selected_tokens),
        format_token_count(state.xml_overhead_tokens()),
        format_token_count(state.git_context_tokens()),
    );
    let memory_label = format_memory_provenance(state);

    let lines = vec![
        summary_line(" Top:    ", &top_summary, Color::Rgb(195, 202, 214), max_w),
        summary_line(
            " Tokens: ",
            &token_breakdown,
            Color::Rgb(115, 200, 255),
            max_w,
        ),
        summary_line(" Memory: ", &memory_label, memory_color(state), max_w),
    ];

    frame.render_widget(Paragraph::new(lines).block(block), area);
}

pub(super) fn render_compact_summary(frame: &mut Frame<'_>, area: Rect, state: &TuiAppState) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Rgb(90, 96, 110)))
        .title(" Summary ");
    let inner = block.inner(area);
    let max_w = usize::from(inner.width);

    let top_summary = format_top_summary(state, 2);
    let memory_label = format_memory_provenance(state);
    let lines = vec![
        summary_line(" Top: ", &top_summary, Color::Rgb(195, 202, 214), max_w),
        summary_line(" Memory: ", &memory_label, memory_color(state), max_w),
    ];

    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn summary_line(prefix: &'static str, value: &str, value_fg: Color, max_w: usize) -> Line<'static> {
    let avail = max_w.saturating_sub(Span::raw(prefix).width());
    let fitted = truncate_to_display_width(value, avail);
    Line::from(vec![
        Span::styled(prefix, Style::new().fg(Color::Rgb(140, 145, 155))),
        Span::styled(fitted, Style::new().fg(value_fg)),
    ])
}

fn format_top_summary(state: &TuiAppState, max_items: usize) -> String {
    let items = collect_top_heavy_entries(state, max_items);
    if items.is_empty() {
        return "none selected".to_owned();
    }
    items
        .into_iter()
        .map(|(label, tok)| format!("{label} {}", format_token_count(tok)))
        .collect::<Vec<_>>()
        .join(" · ")
}

fn format_memory_provenance(state: &TuiAppState) -> String {
    match state.memory_provenance() {
        MemoryProvenance::FreshDefaults => "clean defaults (0 overrides saved)".to_owned(),
        MemoryProvenance::Restored {
            overrides: 0,
            git_mode_restored: true,
        } => "restored (Git mode)".to_owned(),
        MemoryProvenance::Restored {
            overrides,
            git_mode_restored: true,
        } => format!("restored ({overrides} saved override(s), Git mode)"),
        MemoryProvenance::Restored { overrides, .. } => {
            format!("restored ({overrides} saved override(s))")
        }
    }
}

const fn memory_color(state: &TuiAppState) -> Color {
    match state.memory_provenance() {
        MemoryProvenance::FreshDefaults => Color::Rgb(140, 145, 155),
        MemoryProvenance::Restored { .. } => Color::Rgb(85, 220, 125),
    }
}
