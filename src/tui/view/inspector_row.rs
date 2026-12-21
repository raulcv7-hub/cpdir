//! Row formatting helpers for the unified Unread / Discarded / Secrets inspector modal.

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use crate::domain::{
    FileDiscardReason, FileTokens, InspectorEntry, InspectorEntryKind, NaturalExclusion, NodeId,
    NodeKind, PrunedDirReason, SecretRuleKind, UnselectedReason, format_byte_size,
};
use crate::tui::state::TuiAppState;
use crate::tui::view::badges::{
    checkbox_span, discard_badge_style, discard_tag, exclusion_tag, unselected_badge_style,
    unselected_tag,
};
use crate::tui::view::theme::{
    cursor_glyph_style, cursor_row_style, format_token_count, sanitize_tui_label,
    secret_marker_style, secret_rule_label,
};

pub(super) fn build_inspector_entry_line(
    state: &TuiAppState,
    entry: &InspectorEntry,
    is_cursor: bool,
) -> Line<'static> {
    let mut spans = vec![if is_cursor {
        Span::styled("▶ ", cursor_glyph_style())
    } else {
        Span::raw("  ")
    }];

    let clean_path = sanitize_tui_label(&entry.rel_path);
    match entry.kind {
        InspectorEntryKind::UnreadDir {
            node_id,
            unread_count,
            tokens,
        } => push_unread_dir_spans(
            &mut spans,
            state,
            node_id,
            &clean_path,
            unread_count,
            tokens,
        ),
        InspectorEntryKind::LazyIgnoredDir { reason, .. } => {
            push_lazy_ignored_dir_spans(&mut spans, &clean_path, reason);
        }
        InspectorEntryKind::UnreadFile {
            node_id,
            reason,
            tokens,
            byte_len,
        } => push_unread_file_spans(
            &mut spans,
            state,
            node_id,
            &clean_path,
            reason,
            tokens,
            byte_len,
        ),
        InspectorEntryKind::DiscardedPrunedDir {
            reason,
            mounted_node,
        } => push_pruned_dir_spans(&mut spans, &clean_path, reason, mounted_node.is_some()),
        InspectorEntryKind::DiscardedFile { reason, .. } => {
            push_discarded_file_spans(&mut spans, &clean_path, reason);
        }
        InspectorEntryKind::SecretItem {
            node_id,
            line,
            rule,
            hits,
        } => push_secret_spans(&mut spans, state, node_id, &clean_path, line, rule, hits),
    }

    let mut row = Line::from(spans);
    if is_cursor {
        row = row.style(cursor_row_style());
    }
    row
}

fn push_unread_dir_spans(
    spans: &mut Vec<Span<'static>>,
    state: &TuiAppState,
    node_id: NodeId,
    clean_path: &str,
    unread_count: usize,
    tokens: usize,
) {
    let active = state.metrics().rollups[node_id.index()].selected_files > 0;
    spans.push(checkbox_span(active));
    spans.push(Span::styled(
        "[DIR]",
        Style::new()
            .fg(Color::Rgb(110, 210, 255))
            .add_modifier(Modifier::BOLD),
    ));
    spans.push(Span::raw(format!(
        " {clean_path}/ ({unread_count} files, {})",
        format_token_count(tokens)
    )));
}

fn push_lazy_ignored_dir_spans(
    spans: &mut Vec<Span<'static>>,
    clean_path: &str,
    reason: NaturalExclusion,
) {
    spans.push(checkbox_span(false));
    spans.push(Span::styled(
        format!("[{}]", exclusion_tag(reason)),
        Style::new()
            .fg(Color::Rgb(185, 165, 90))
            .add_modifier(Modifier::BOLD),
    ));
    spans.push(Span::raw(format!(" {clean_path}/ (deferred)")));
}

fn push_unread_file_spans(
    spans: &mut Vec<Span<'static>>,
    state: &TuiAppState,
    node_id: NodeId,
    clean_path: &str,
    reason: UnselectedReason,
    tokens: FileTokens,
    byte_len: u64,
) {
    let active = is_node_selected(state, node_id);
    spans.push(checkbox_span(active));
    spans.push(Span::styled(
        format!("[{}]", unselected_tag(reason)),
        unselected_badge_style(reason),
    ));
    spans.push(Span::raw(format!(" {clean_path}")));
    let badge = match tokens {
        FileTokens::Counted(n) if n > 0 => Some(format_token_count(n)),
        FileTokens::Counted(_) => None,
        FileTokens::Uncounted => Some(format_byte_size(byte_len)),
    };
    if let Some(label) = badge {
        spans.push(Span::styled(
            format!(" ({label})"),
            Style::new()
                .fg(Color::Rgb(140, 145, 155))
                .add_modifier(Modifier::DIM),
        ));
    }
}

fn push_pruned_dir_spans(
    spans: &mut Vec<Span<'static>>,
    clean_path: &str,
    reason: PrunedDirReason,
    is_mounted: bool,
) {
    let tag = match reason {
        PrunedDirReason::DependencyOrVcs => "[PRUNED]",
        PrunedDirReason::IgnoredSubtree => "[IGNORED]",
    };
    if is_mounted {
        spans.push(checkbox_span(true));
    } else {
        spans.push(Span::styled(
            "[ ] ",
            Style::new().fg(Color::Rgb(110, 210, 255)),
        ));
    }
    spans.push(Span::styled(
        tag,
        Style::new().fg(Color::Rgb(150, 155, 165)),
    ));
    spans.push(Span::raw(format!(" {clean_path}/")));
    if !is_mounted {
        spans.push(Span::styled(
            " [Space: load]",
            Style::new()
                .fg(Color::Rgb(110, 210, 255))
                .add_modifier(Modifier::DIM),
        ));
    }
}

fn push_discarded_file_spans(
    spans: &mut Vec<Span<'static>>,
    clean_path: &str,
    reason: FileDiscardReason,
) {
    spans.push(Span::raw("    "));
    spans.push(Span::styled(
        format!("[{}]", discard_tag(reason)),
        discard_badge_style(reason),
    ));
    spans.push(Span::raw(format!(" {clean_path}")));
    spans.push(Span::styled(
        " (non-text)",
        Style::new()
            .fg(Color::Rgb(120, 125, 135))
            .add_modifier(Modifier::DIM),
    ));
}

fn push_secret_spans(
    spans: &mut Vec<Span<'static>>,
    state: &TuiAppState,
    node_id: NodeId,
    clean_path: &str,
    line: Option<usize>,
    rule: Option<SecretRuleKind>,
    hits: usize,
) {
    let active = is_node_selected(state, node_id);
    spans.push(checkbox_span(active));
    let badge = rule.map_or("SECRET", secret_rule_label);
    spans.push(Span::styled(format!("[{badge}]"), secret_marker_style()));
    let loc = match line {
        Some(ln) => format!(" {clean_path}:{ln}"),
        None => format!(" {clean_path} ({hits} hit(s))"),
    };
    spans.push(Span::styled(
        loc,
        Style::new().fg(if active {
            Color::Rgb(205, 130, 255)
        } else {
            Color::Rgb(140, 110, 165)
        }),
    ));
}

fn is_node_selected(state: &TuiAppState, id: NodeId) -> bool {
    matches!(
        state.tree().get(id).map(|n| &n.kind),
        Some(NodeKind::TextFile(f)) if f.state.is_selected()
    )
}
