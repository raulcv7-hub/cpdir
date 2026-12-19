//! Post-copy summary statistics modal and recoverable copy-error dialog.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use crate::domain::{format_byte_size, format_token_count};
use crate::tui::input::layout::{DialogButtonAction, TuiViewportAreas};
use crate::tui::state::{CopyReport, MemorySaveStatus, TuiAppState};
use crate::tui::view::confirm_modals::{build_dialog_buttons, centered_fixed_rect};
use crate::tui::view::theme::{sanitize_tui_label, secret_marker_style};

pub(super) fn render_copy_success_modal(frame: &mut Frame<'_>, area: Rect, state: &TuiAppState) {
    let Some(report) = state.copy_report() else {
        return;
    };
    let extra_top = u16::try_from(report.top_files.len()).unwrap_or(0);
    let extra_sec = u16::from(report.active_secret_files > 0);
    let extra_git = u16::from(report.git_label.is_some());
    let popup_h = 10 + extra_top + extra_sec + extra_git;
    let popup = centered_fixed_rect(76, 56, popup_h, area);
    frame.render_widget(Clear, popup);

    let mut lines = vec![
        Line::raw(""),
        Line::styled(
            format!(
                "  Files:   {} copied  ({} excluded, {} discarded)",
                report.files, report.excluded_files, report.discarded_items
            ),
            Style::new()
                .fg(Color::Rgb(85, 220, 125))
                .add_modifier(Modifier::BOLD),
        ),
        Line::styled(
            format!(
                "  Tokens:  {} total  (files {} | xml {} | git {})",
                format_token_count(report.total_tokens),
                format_token_count(report.file_tokens),
                format_token_count(report.xml_tokens),
                format_token_count(report.git_tokens),
            ),
            Style::new().fg(Color::Rgb(115, 200, 255)),
        ),
        Line::raw(format!(
            "  Size:    {}  ({} bytes UTF-8 XML)",
            format_byte_size(u64::try_from(report.xml_bytes).unwrap_or(u64::MAX)),
            report.xml_bytes
        )),
    ];

    if let Some(git_lbl) = &report.git_label {
        lines.push(Line::raw(format!(
            "  Git:     {}",
            sanitize_tui_label(git_lbl)
        )));
    }
    if report.active_secret_files > 0 {
        lines.push(Line::styled(
            format!(
                "  Warning: {} secret-flagged file(s) [!] included",
                report.active_secret_files
            ),
            secret_marker_style(),
        ));
    }
    if !report.top_files.is_empty() {
        lines.push(Line::styled(
            "  Largest:",
            Style::new().fg(Color::Rgb(245, 210, 75)),
        ));
        for (path, tokens) in &report.top_files {
            lines.push(Line::raw(format!(
                "    - {} ({})",
                sanitize_tui_label(path),
                format_token_count(*tokens)
            )));
        }
    }

    lines.push(Line::styled(
        format!("  Memory:  {}", format_memory_status(report)),
        Style::new().fg(Color::Rgb(160, 168, 180)),
    ));
    lines.push(Line::raw(""));
    lines.push(Line::styled(
        "  Press any key or click anywhere to exit.",
        Style::new()
            .fg(Color::Rgb(195, 202, 214))
            .add_modifier(Modifier::BOLD),
    ));

    let dialog = Paragraph::new(lines).wrap(Wrap { trim: false }).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Rgb(85, 220, 125)))
            .title(" Copied to Clipboard ")
            .style(Style::new().bg(Color::Rgb(20, 30, 26))),
    );
    frame.render_widget(dialog, popup);
}

pub(super) fn render_copy_error_modal(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &TuiAppState,
    layout: &mut TuiViewportAreas,
) {
    let message = sanitize_tui_label(state.copy_error().unwrap_or("clipboard copy failed"));
    let popup = centered_fixed_rect(76, 56, 9, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Rgb(255, 95, 95)))
        .title(" Copy Failed ")
        .style(Style::new().bg(Color::Rgb(34, 22, 24)));
    let inner = block.inner(popup);
    frame.render_widget(Clear, popup);

    let mut lines = vec![
        Line::raw(""),
        Line::styled(
            format!("  {message}"),
            Style::new()
                .fg(Color::Rgb(255, 115, 115))
                .add_modifier(Modifier::BOLD),
        ),
        Line::raw("  Your selection was preserved."),
        Line::raw(""),
    ];
    let btn_y = inner.y.saturating_add(4);
    lines.push(build_dialog_buttons(
        inner.x,
        btn_y,
        &[
            (
                "[r / Enter]",
                " Retry",
                Color::Rgb(255, 145, 55),
                DialogButtonAction::RetryCopy,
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

fn format_memory_status(report: &CopyReport) -> String {
    match &report.memory_status {
        MemorySaveStatus::Saved => "selection deltas saved to %LOCALAPPDATA%".to_owned(),
        MemorySaveStatus::DefaultClean => "clean defaults (no overrides stored)".to_owned(),
        MemorySaveStatus::Failed(err) => {
            format!("could not save deltas ({})", sanitize_tui_label(err))
        }
    }
}
