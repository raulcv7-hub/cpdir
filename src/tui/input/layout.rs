//! Viewport geometry, hit-test rectangles, and scroll synchronization across split and narrow modes.

use ratatui::layout::{Constraint, Layout, Rect};

use crate::domain::{GitHistoryMode, InspectorTab};
use crate::tui::input::split_layout::{
    compute_narrow_areas, compute_split_areas, git_preview_line_count, inner_panel_height,
    is_split_viewport,
};
use crate::tui::state::{InspectorState, TuiAppState};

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
    RevealEntry,
    NextPane,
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

/// Bounding boxes of interactive viewports and controls stored during render for mouse clicks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TuiViewportAreas {
    /// Whether the last rendered frame used the two-column split dashboard.
    pub is_split: bool,
    /// Bounding rectangle of the main directory tree panel (including borders).
    pub tree_body: Rect,
    /// Outer rectangles for `[Tree, Excluded, Discarded, Secrets, Git]` in split mode.
    pub pane_rects: [Rect; 5],
    /// Inner entry-list viewports for `[Excluded, Discarded, Secrets]` in split mode.
    pub panel_bodies: [Rect; 3],
    /// First visible entry index rendered in each `[Excluded, Discarded, Secrets]` panel.
    pub panel_scroll_tops: [usize; 3],
    /// Bounding rectangle of the narrow-mode tab header strip.
    pub inspector_tabs: Rect,
    /// Inner entry-list viewport of the focused list panel.
    pub inspector_body: Rect,
    /// Rendered hit-test rectangles for `[Excluded, Discarded, Secrets]` tabs in narrow mode.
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
        if self.is_split {
            return match tab {
                InspectorTab::Unread => self.pane_rects[1],
                InspectorTab::Discarded => self.pane_rects[2],
                InspectorTab::Secrets => self.pane_rects[3],
                InspectorTab::Git => self.pane_rects[4],
            };
        }
        match tab {
            InspectorTab::Unread => self.inspector_tab_rects[0],
            InspectorTab::Discarded => self.inspector_tab_rects[1],
            InspectorTab::Secrets => self.inspector_tab_rects[2],
            InspectorTab::Git => self.inspector_git_tab_rect,
        }
    }

    /// Synchronizes `state` tree and panel scroll offsets to `area` before immutable render.
    pub fn sync_scroll(area: Rect, state: &mut TuiAppState) {
        state.set_git_total_lines(git_preview_line_count(state));
        let body = tree_screen_chunks(area)[1];
        let notes = [
            state
                .panel_state(InspectorTab::Unread)
                .and_then(InspectorState::status_note),
            state
                .panel_state(InspectorTab::Discarded)
                .and_then(InspectorState::status_note),
            state
                .panel_state(InspectorTab::Secrets)
                .and_then(InspectorState::status_note),
        ];

        if is_split_viewport(area) {
            let split = compute_split_areas(body, state.focused_pane());
            let tree_h = usize::from(split.tree.height.saturating_sub(2));
            let panel_heights = [
                inner_panel_height(split.excluded, notes[0]),
                inner_panel_height(split.discarded, notes[1]),
                inner_panel_height(split.secrets, notes[2]),
            ];
            let git_h = usize::from(split.git.height.saturating_sub(2));
            state.prepare_split_viewports(tree_h, panel_heights, git_h);
        } else {
            let narrow = compute_narrow_areas(body);
            let tree_h = usize::from(narrow.main.height.saturating_sub(2));
            let panel_heights = [
                inner_panel_height(narrow.main, notes[0]),
                inner_panel_height(narrow.main, notes[1]),
                inner_panel_height(narrow.main, notes[2]),
            ];
            let git_h = usize::from(narrow.main.height.saturating_sub(2));
            state.prepare_split_viewports(tree_h, panel_heights, git_h);
        }
    }

    pub(crate) fn clear_frame_controls(&mut self) {
        self.is_split = false;
        self.tree_body = Rect::default();
        self.pane_rects = [Rect::default(); 5];
        self.panel_bodies = [Rect::default(); 3];
        self.panel_scroll_tops = [0; 3];
        self.inspector_tabs = Rect::default();
        self.inspector_body = Rect::default();
        self.inspector_tree_tab_rect = Rect::default();
        self.inspector_git_tab_rect = Rect::default();
        self.inspector_tab_rects = [Rect::default(); 3];
        self.inspector_scroll_top = 0;
        self.header_chips.clear();
        self.footer_buttons.clear();
        self.dialog_buttons.clear();
        self.git_mode_rects = [
            (Rect::default(), GitHistoryMode::Full),
            (Rect::default(), GitHistoryMode::Recent50),
            (Rect::default(), GitHistoryMode::Off),
        ];
    }
}

/// Splits the root terminal `area` into `[bordered 1-line header, body, borderless 1-line keybar]`.
#[must_use]
pub fn tree_screen_chunks(area: Rect) -> [Rect; 3] {
    let chunks = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(3),
        Constraint::Length(1),
    ])
    .split(area);
    [chunks[0], chunks[1], chunks[2]]
}

pub(crate) const fn rect_contains(rect: Rect, col: u16, row: u16) -> bool {
    rect.width > 0
        && rect.height > 0
        && col >= rect.x
        && col < rect.x.saturating_add(rect.width)
        && row >= rect.y
        && row < rect.y.saturating_add(rect.height)
}
