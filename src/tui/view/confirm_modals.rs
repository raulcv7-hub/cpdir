//! Confirmation dialogs guarding empty, massive, and active secret-bearing clipboard copies.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use crate::domain::{DirectoryTree, NodeId, NodeKind, format_token_count};
use crate::tui::input::layout::{DialogButtonAction, TuiViewportAreas};
use crate::tui::state::TuiAppState;
use crate::tui::view::theme::{sanitize_tui_label, secret_marker_style, secret_rule_label};

const MAX_MODAL_SECRET_PATHS: usize = 5;
const MAX_MODAL_HEAVY_ENTRIES: usize = 3;

struct FlaggedSecretRow {
    rel_path: String,
    first_finding: Option<(usize, &'static str)>,
    total_hits: usize,
}

pub(super) fn render_confirm_secrets_modal(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &TuiAppState,
    active_secret_files: usize,
    layout: &mut TuiViewportAreas,
) {
    let flagged: Vec<FlaggedSecretRow> = state
        .tree()
        .nodes()
        .iter()
        .enumerate()
        .filter_map(|(idx, n)| match &n.kind {
            NodeKind::TextFile(f) if f.secret_hits > 0 && f.state.is_selected() => {
                let first_finding = state
                    .tree()
                    .secret_findings(NodeId(idx))
                    .first()
                    .map(|finding| (finding.line, secret_rule_label(finding.rule)));
                Some(FlaggedSecretRow {
                    rel_path: sanitize_tui_label(&n.rel_path),
                    first_finding,
                    total_hits: f.secret_hits,
                })
            }
            _ => None,
        })
        .collect();

    let shown = flagged.len().min(MAX_MODAL_SECRET_PATHS);
    let has_more = flagged.len() > MAX_MODAL_SECRET_PATHS;
    let extra_rows = u16::try_from(shown + usize::from(has_more)).unwrap_or(6);
    let popup = centered_fixed_rect(76, 58, 8 + extra_rows, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(secret_marker_style())
        .title(" ! Potential Secrets Selected ")
        .style(Style::new().bg(Color::Rgb(30, 22, 28)));
    let inner = block.inner(popup);
    frame.render_widget(Clear, popup);

    let mut lines = vec![
        Line::raw(""),
        Line::styled(
            format!("  {active_secret_files} selected file(s) contain potential secrets [!]."),
            secret_marker_style(),
        ),
    ];
    for row in flagged.iter().take(MAX_MODAL_SECRET_PATHS) {
        let detail = match row.first_finding {
            Some((line, rule)) => format!(
                "    - {} ({} hit(s)) - line {line} [{rule}]",
                row.rel_path, row.total_hits
            ),
            None => format!("    - {} ({} hit(s))", row.rel_path, row.total_hits),
        };
        lines.push(Line::styled(
            detail,
            Style::new().fg(Color::Rgb(245, 210, 75)),
        ));
    }
    if has_more {
        let rest = flagged.len() - MAX_MODAL_SECRET_PATHS;
        lines.push(Line::raw(format!("    ... (+{rest} more flagged file(s))")));
    }
    lines.push(Line::raw(""));
    let btn_y = inner.y.saturating_add(3).saturating_add(extra_rows);
    lines.push(build_dialog_buttons(
        inner.x,
        btn_y,
        &[
            (
                "[y/Enter]",
                " Copy anyway",
                Color::Rgb(255, 145, 55),
                DialogButtonAction::ConfirmCopy,
            ),
            (
                "[x]",
                " Exclude flagged",
                Color::Rgb(205, 130, 255),
                DialogButtonAction::ExcludeSecrets,
            ),
            (
                "[n/Esc]",
                " Return",
                Color::Rgb(85, 220, 125),
                DialogButtonAction::Cancel,
            ),
        ],
        &mut layout.dialog_buttons,
    ));

    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(block),
        popup,
    );
}

pub(super) fn render_confirm_massive_modal(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &TuiAppState,
    selected_tokens: usize,
    read_files: usize,
    layout: &mut TuiViewportAreas,
) {
    let heavy = collect_top_heavy_entries(state);
    let extra_rows = u16::try_from(heavy.len()).unwrap_or(3);
    let popup = centered_fixed_rect(72, 54, 8 + extra_rows, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Rgb(255, 145, 55)))
        .title(" Large Selection ")
        .style(Style::new().bg(Color::Rgb(30, 26, 22)));
    let inner = block.inner(popup);
    frame.render_widget(Clear, popup);

    let mut lines = vec![
        Line::raw(""),
        Line::styled(
            format!(
                "  Large context: {} tokens across {read_files} file(s).",
                format_token_count(selected_tokens)
            ),
            Style::new()
                .fg(Color::Rgb(255, 145, 55))
                .add_modifier(Modifier::BOLD),
        ),
    ];
    for (label, tokens) in heavy {
        lines.push(Line::styled(
            format!("    - {label} ({})", format_token_count(tokens)),
            Style::new().fg(Color::Rgb(245, 210, 75)),
        ));
    }
    lines.push(Line::raw(""));
    let btn_y = inner.y.saturating_add(3).saturating_add(extra_rows);
    lines.push(build_dialog_buttons(
        inner.x,
        btn_y,
        &[
            (
                "[y / Enter]",
                " Copy anyway",
                Color::Rgb(255, 145, 55),
                DialogButtonAction::ConfirmCopy,
            ),
            (
                "[n / Esc]",
                " Return to tree",
                Color::Rgb(85, 220, 125),
                DialogButtonAction::Cancel,
            ),
        ],
        &mut layout.dialog_buttons,
    ));

    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(block),
        popup,
    );
}

pub(super) fn render_confirm_empty_modal(
    frame: &mut Frame<'_>,
    area: Rect,
    layout: &mut TuiViewportAreas,
) {
    let popup = centered_fixed_rect(62, 46, 8, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Rgb(245, 210, 75)))
        .title(" Empty Selection ")
        .style(Style::new().bg(Color::Rgb(26, 30, 40)));
    let inner = block.inner(popup);
    frame.render_widget(Clear, popup);

    let mut lines = vec![
        Line::raw(""),
        Line::styled(
            "  0 files are selected. Copy tree structure / git context only?",
            Style::new()
                .fg(Color::Rgb(245, 210, 75))
                .add_modifier(Modifier::BOLD),
        ),
        Line::raw(""),
    ];
    let btn_y = inner.y.saturating_add(3);
    lines.push(build_dialog_buttons(
        inner.x,
        btn_y,
        &[
            (
                "[y / Enter]",
                " Copy anyway",
                Color::Rgb(255, 145, 55),
                DialogButtonAction::ConfirmCopy,
            ),
            (
                "[n / Esc]",
                " Return to tree",
                Color::Rgb(85, 220, 125),
                DialogButtonAction::Cancel,
            ),
        ],
        &mut layout.dialog_buttons,
    ));

    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(block),
        popup,
    );
}

pub(super) fn centered_fixed_rect(pct_w: u16, min_w: u16, height: u16, area: Rect) -> Rect {
    let popup_w = (area.width.saturating_mul(pct_w) / 100)
        .max(min_w)
        .min(area.width);
    let popup_h = height.min(area.height);
    Rect {
        x: area.x + area.width.saturating_sub(popup_w) / 2,
        y: area.y + area.height.saturating_sub(popup_h) / 2,
        width: popup_w,
        height: popup_h,
    }
}

pub(super) fn build_dialog_buttons(
    start_x: u16,
    y: u16,
    buttons: &[(&str, &str, Color, DialogButtonAction)],
    out: &mut Vec<(Rect, DialogButtonAction)>,
) -> Line<'static> {
    let mut spans = vec![Span::raw("  ")];
    let mut x = start_x.saturating_add(2);
    for (idx, &(key, label, fg, action)) in buttons.iter().enumerate() {
        if idx > 0 {
            spans.push(Span::raw("   "));
            x = x.saturating_add(3);
        }
        let key_w = u16::try_from(Span::raw(key).width()).unwrap_or(0);
        let lbl_w = u16::try_from(Span::raw(label).width()).unwrap_or(0);
        out.push((Rect::new(x, y, key_w.saturating_add(lbl_w), 1), action));
        x = x.saturating_add(key_w).saturating_add(lbl_w);
        spans.push(Span::styled(
            key.to_owned(),
            Style::new().fg(fg).add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::raw(label.to_owned()));
    }
    Line::from(spans)
}

fn collect_top_heavy_entries(state: &TuiAppState) -> Vec<(String, usize)> {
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
    items.truncate(MAX_MODAL_HEAVY_ENTRIES);
    items
}
