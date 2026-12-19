//! Single source of truth for viewport geometry, hit-test rectangles, and scroll sync.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::widgets::{Block, Borders};

use crate::domain::{GitHistoryMode, InspectorTab};
use crate::tui::state::TuiAppState;

/// Panel destination opened by clicking a header status chip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeaderChipAction {
    Excluded,
    Discarded,
    Secrets,
    Git,
}

/// Action triggered by clicking a footer shortcut pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FooterButtonAction {
    Copy,
    ToggleSel,
    Undo,
    Fold,
    ToggleAll,
    OpenExcluded,
    CycleGit,
    Help,
    Quit,
}

/// Action triggered by clicking a button inside a confirmation or error dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DialogButtonAction {
    ConfirmCopy,
    ExcludeSecrets,
    RetryCopy,
    Cancel,
}

/// Layout rectangles computed for the full-body overlay view relative to the screen area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InspectorSections {
    /// Outer panel rectangle replacing the tree body.
    pub popup: Rect,
    /// Two-row tab header + separator rectangle.
    pub tabs: Rect,
    /// Entry list viewport rectangle.
    pub body: Rect,
    /// Bottom status-note row rectangle (`height == 0` when absent).
    pub status: Rect,
}

/// Bounding boxes of interactive viewports and controls stored during render for mouse clicks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TuiViewportAreas {
    /// Bounding rectangle of the main directory tree panel (including borders).
    pub tree_body: Rect,
    /// Bounding rectangle of the panel view tab header bar.
    pub inspector_tabs: Rect,
    /// Bounding rectangle of the panel view entry list viewport.
    pub inspector_body: Rect,
    /// Exact rendered hit-test rectangles for `[Excluded, Discarded, Secrets]` tabs.
    pub inspector_tab_rects: [Rect; 3],
    pub(crate) inspector_tree_tab_rect: Rect,
    pub(crate) inspector_git_tab_rect: Rect,
    pub(crate) header_chips: Vec<(Rect, HeaderChipAction)>,
    pub(crate) footer_buttons: Vec<(Rect, FooterButtonAction)>,
    pub(crate) dialog_buttons: Vec<(Rect, DialogButtonAction)>,
    pub(crate) git_mode_rects: [(Rect, GitHistoryMode); 3],
    pub(crate) inspector_scroll_top: usize,
}

impl TuiViewportAreas {
    /// Returns the rendered hit-test rectangle for the requested panel `tab`.
    #[must_use]
    pub const fn inspector_tab_rect(&self, tab: InspectorTab) -> Rect {
        match tab {
            InspectorTab::Unread => self.inspector_tab_rects[0],
            InspectorTab::Discarded => self.inspector_tab_rects[1],
            InspectorTab::Secrets => self.inspector_tab_rects[2],
            InspectorTab::Git => self.inspector_git_tab_rect,
        }
    }

    /// Synchronizes `state` tree and panel scroll offsets to `area` before immutable render.
    pub fn sync_scroll(area: Rect, state: &mut TuiAppState) {
        let tree_chunks = tree_screen_chunks(area);
        let tree_h = usize::from(tree_chunks[1].height.saturating_sub(2));
        let has_status = state.inspector().and_then(|i| i.status_note()).is_some();
        let insp_h =
            inspector_sections(area, has_status).map_or(0, |sec| usize::from(sec.body.height));
        state.prepare_viewports(tree_h, insp_h);
    }

    pub(crate) fn clear_frame_controls(&mut self) {
        self.header_chips.clear();
        self.footer_buttons.clear();
        self.dialog_buttons.clear();
        self.inspector_tree_tab_rect = Rect::default();
        self.inspector_git_tab_rect = Rect::default();
        self.inspector_tab_rects = [Rect::default(); 3];
        self.git_mode_rects = [
            (Rect::default(), GitHistoryMode::Full),
            (Rect::default(), GitHistoryMode::Recent50),
            (Rect::default(), GitHistoryMode::Off),
        ];
    }
}

/// Splits the root terminal `area` into `[1-line header, body, 1-line footer]`.
#[must_use]
pub fn tree_screen_chunks(area: Rect) -> [Rect; 3] {
    let chunks = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(3),
        Constraint::Length(3),
    ])
    .split(area);
    [chunks[0], chunks[1], chunks[2]]
}

/// Computes full-body section rectangles replacing the tree panel (lazygit-style overlay).
#[must_use]
pub fn inspector_sections(area: Rect, has_status: bool) -> Option<InspectorSections> {
    let popup = tree_screen_chunks(area)[1];
    let inner = Block::default().borders(Borders::ALL).inner(popup);
    if inner.height < 3 || inner.width < 10 {
        return None;
    }
    let status_h = u16::from(has_status);
    let sections = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(1),
        Constraint::Length(status_h),
    ])
    .split(inner);

    Some(InspectorSections {
        popup,
        tabs: sections[0],
        body: sections[1],
        status: sections[2],
    })
}

pub(crate) const fn rect_contains(rect: Rect, col: u16, row: u16) -> bool {
    rect.width > 0
        && rect.height > 0
        && col >= rect.x
        && col < rect.x.saturating_add(rect.width)
        && row >= rect.y
        && row < rect.y.saturating_add(rect.height)
}
