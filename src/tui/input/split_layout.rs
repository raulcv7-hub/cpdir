//! Shared geometry and line-count helpers for split dashboard and narrow tabbed layouts.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::Span;

use crate::config::limits::DEFAULT_GIT_RECENT_COMMIT_PRESET;
use crate::domain::GitHistoryMode;
use crate::tui::state::{TuiAppState, WorkspacePane};

/// Minimum terminal columns required to activate the two-column split dashboard.
pub const SPLIT_MIN_WIDTH: u16 = 95;
/// Minimum terminal rows required to activate the two-column split dashboard.
pub const SPLIT_MIN_HEIGHT: u16 = 24;

const SUMMARY_BOX_HEIGHT: u16 = 5;
const NARROW_SUMMARY_HEIGHT: u16 = 4;

/// Computed pane rectangles for the wide split dashboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SplitAreas {
    pub(crate) tree: Rect,
    pub(crate) excluded: Rect,
    pub(crate) discarded: Rect,
    pub(crate) secrets: Rect,
    pub(crate) git: Rect,
    pub(crate) summary: Rect,
}

impl SplitAreas {
    pub(crate) const fn pane_rects(self) -> [Rect; 5] {
        [
            self.tree,
            self.excluded,
            self.discarded,
            self.secrets,
            self.git,
        ]
    }
}

/// Computed rectangles for the narrow single-pane tabbed fallback layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NarrowAreas {
    pub(crate) tabs: Rect,
    pub(crate) main: Rect,
    pub(crate) summary: Rect,
}

/// Returns `true` when `area` is large enough for the two-column split dashboard.
#[must_use]
pub const fn is_split_viewport(area: Rect) -> bool {
    area.width >= SPLIT_MIN_WIDTH && area.height >= SPLIT_MIN_HEIGHT
}

pub(crate) fn compute_split_areas(body: Rect, focused: WorkspacePane) -> SplitAreas {
    let right_w = (body.width.saturating_mul(45) / 100)
        .clamp(42, 62)
        .min(body.width.saturating_sub(44));
    let left_w = body.width.saturating_sub(right_w);
    let cols =
        Layout::horizontal([Constraint::Length(left_w), Constraint::Length(right_w)]).split(body);

    let heights = right_box_heights(cols[1].height, focused);
    let rows = Layout::vertical(heights.map(Constraint::Length)).split(cols[1]);

    SplitAreas {
        tree: cols[0],
        excluded: rows[0],
        discarded: rows[1],
        secrets: rows[2],
        git: rows[3],
        summary: rows[4],
    }
}

pub(crate) fn compute_narrow_areas(body: Rect) -> NarrowAreas {
    // Keep narrow summary hidden below 16 body rows so the active list stays usable.
    if body.height >= 16 {
        let rows = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(5),
            Constraint::Length(NARROW_SUMMARY_HEIGHT),
        ])
        .split(body);
        NarrowAreas {
            tabs: rows[0],
            main: rows[1],
            summary: rows[2],
        }
    } else {
        let rows = Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).split(body);
        NarrowAreas {
            tabs: rows[0],
            main: rows[1],
            summary: Rect::default(),
        }
    }
}

/// Returns wrapped row count (`0..=2`) reserved for a panel status note.
pub(crate) fn status_note_rows(note: Option<&str>, inner_w: usize) -> u16 {
    let Some(text) = note else {
        return 0;
    };
    if inner_w == 0 {
        return 1;
    }
    let cells = Span::raw(text).width().saturating_add(1);
    u16::try_from(cells.div_ceil(inner_w).clamp(1, 2)).unwrap_or(2)
}

pub(crate) fn inner_panel_height(box_rect: Rect, note: Option<&str>) -> usize {
    let inner_w = usize::from(box_rect.width.saturating_sub(2));
    let status_h = status_note_rows(note, inner_w);
    usize::from(box_rect.height.saturating_sub(2).saturating_sub(status_h))
}

/// Computes the exact preview line count rendered inside `[5] Git` for scroll clamping.
pub(crate) fn git_preview_line_count(state: &TuiAppState) -> usize {
    if !state.has_git_context() {
        return if state.is_git_pending() { 1 } else { 2 };
    }
    let Some(snap) = state.git_snapshot() else {
        return 4;
    };
    let mode = state.git_history_mode();
    if mode == GitHistoryMode::Off {
        return 4;
    }

    // Pills row, blank line, and HEAD header line.
    let mut lines = 3usize;
    if !snap.branches.is_empty() {
        lines += 2 + snap.branches.len();
    }
    lines += 2 + snap.working_tree_lines.len().max(1) + snap.working_diff_numstat.len();
    let shown_commits = match mode {
        GitHistoryMode::Full => snap.recent_commits.len(),
        GitHistoryMode::Recent50 => snap
            .recent_commits
            .len()
            .min(DEFAULT_GIT_RECENT_COMMIT_PRESET),
        GitHistoryMode::Off => 0,
    };
    lines += 2 + shown_commits.max(1);
    lines
}

fn right_box_heights(total: u16, focused: WorkspacePane) -> [u16; 5] {
    let summary = SUMMARY_BOX_HEIGHT.min(total);
    let avail = total.saturating_sub(summary);
    match focused {
        WorkspacePane::Tree => {
            let base = (avail / 5).max(3);
            let top_sum = base.saturating_mul(3);
            [base, base, base, avail.saturating_sub(top_sum), summary]
        }
        WorkspacePane::Excluded => [avail.saturating_sub(9), 3, 3, 3, summary],
        WorkspacePane::Discarded => [3, avail.saturating_sub(9), 3, 3, summary],
        WorkspacePane::Secrets => [3, 3, avail.saturating_sub(9), 3, summary],
        WorkspacePane::Git => [3, 3, 3, avail.saturating_sub(9), summary],
    }
}
