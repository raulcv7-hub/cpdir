//! Persistent focus, cached list panels, and Git scroll state for the split dashboard.

use crate::domain::{DirectoryTree, InspectorTab, TreeMetrics};
use crate::tui::state::inspector::InspectorState;
use crate::tui::state::modes::WorkspacePane;

/// Holds the active pane focus alongside live state for all right-column panels.
#[derive(Debug, Clone)]
pub(super) struct WorkspaceFocus {
    focused: WorkspacePane,
    panels: [InspectorState; 3],
    git_scroll: usize,
    git_viewport_height: usize,
    git_total_lines: usize,
}

impl WorkspaceFocus {
    pub(super) fn new(tree: &DirectoryTree, metrics: &TreeMetrics) -> Self {
        Self {
            focused: WorkspacePane::Tree,
            panels: [
                InspectorState::new(tree, metrics, InspectorTab::Unread),
                InspectorState::new(tree, metrics, InspectorTab::Discarded),
                InspectorState::new(tree, metrics, InspectorTab::Secrets),
            ],
            git_scroll: 0,
            git_viewport_height: 10,
            git_total_lines: 0,
        }
    }

    pub(super) const fn focused(&self) -> WorkspacePane {
        self.focused
    }

    pub(super) fn set_focused_and_refresh(
        &mut self,
        pane: WorkspacePane,
        tree: &DirectoryTree,
        metrics: &TreeMetrics,
    ) {
        let prev = self.focused;
        self.focused = pane;
        // Flush rows toggled in place inside Excluded once focus leaves that panel.
        if prev == WorkspacePane::Excluded && pane != WorkspacePane::Excluded {
            self.refresh_panels(tree, metrics);
        }
    }

    pub(super) const fn panel(&self, tab: InspectorTab) -> Option<&InspectorState> {
        match tab {
            InspectorTab::Unread => Some(&self.panels[0]),
            InspectorTab::Discarded => Some(&self.panels[1]),
            InspectorTab::Secrets => Some(&self.panels[2]),
            InspectorTab::Git => None,
        }
    }

    pub(super) const fn panel_mut(&mut self, tab: InspectorTab) -> Option<&mut InspectorState> {
        match tab {
            InspectorTab::Unread => Some(&mut self.panels[0]),
            InspectorTab::Discarded => Some(&mut self.panels[1]),
            InspectorTab::Secrets => Some(&mut self.panels[2]),
            InspectorTab::Git => None,
        }
    }

    pub(super) const fn active_panel(&self) -> Option<&InspectorState> {
        match self.focused {
            WorkspacePane::Excluded => Some(&self.panels[0]),
            WorkspacePane::Discarded => Some(&self.panels[1]),
            WorkspacePane::Secrets => Some(&self.panels[2]),
            WorkspacePane::Tree | WorkspacePane::Git => None,
        }
    }

    pub(super) const fn active_panel_mut(&mut self) -> Option<&mut InspectorState> {
        match self.focused {
            WorkspacePane::Excluded => Some(&mut self.panels[0]),
            WorkspacePane::Discarded => Some(&mut self.panels[1]),
            WorkspacePane::Secrets => Some(&mut self.panels[2]),
            WorkspacePane::Tree | WorkspacePane::Git => None,
        }
    }

    pub(super) fn refresh_panels(&mut self, tree: &DirectoryTree, metrics: &TreeMetrics) {
        let tabs = [
            InspectorTab::Unread,
            InspectorTab::Discarded,
            InspectorTab::Secrets,
        ];
        for (slot, tab) in self.panels.iter_mut().zip(tabs) {
            let note = slot.status_note().map(str::to_owned);
            rebuild_panel_slot(slot, tree, metrics, tab, note);
        }
    }

    pub(super) fn refresh_other_panels(
        &mut self,
        keep: WorkspacePane,
        tree: &DirectoryTree,
        metrics: &TreeMetrics,
    ) {
        let tabs = [
            (WorkspacePane::Excluded, InspectorTab::Unread),
            (WorkspacePane::Discarded, InspectorTab::Discarded),
            (WorkspacePane::Secrets, InspectorTab::Secrets),
        ];
        for (slot, (pane, tab)) in self.panels.iter_mut().zip(tabs) {
            if pane == keep {
                continue;
            }
            let note = slot.status_note().map(str::to_owned);
            rebuild_panel_slot(slot, tree, metrics, tab, note);
        }
    }

    pub(super) fn refresh_panel_with_note(
        &mut self,
        tab: InspectorTab,
        tree: &DirectoryTree,
        metrics: &TreeMetrics,
        note: String,
    ) {
        if let Some(slot) = self.panel_mut(tab) {
            rebuild_panel_slot(slot, tree, metrics, tab, Some(note));
        }
    }

    pub(super) fn set_panel_viewports(&mut self, panel_heights: [usize; 3], git_height: usize) {
        for (slot, vh) in self.panels.iter_mut().zip(panel_heights) {
            slot.ensure_visible(vh);
        }
        self.git_viewport_height = git_height;
        self.clamp_git_scroll();
    }

    pub(super) const fn git_scroll(&self) -> usize {
        self.git_scroll
    }

    pub(super) fn set_git_total_lines(&mut self, total: usize) {
        self.git_total_lines = total;
        self.clamp_git_scroll();
    }

    pub(super) fn scroll_git(&mut self, delta: isize) {
        self.git_scroll = if delta.is_negative() {
            self.git_scroll.saturating_sub(delta.unsigned_abs())
        } else {
            self.git_scroll.saturating_add(delta.cast_unsigned())
        };
        self.clamp_git_scroll();
    }

    pub(super) const fn git_home(&mut self) {
        self.git_scroll = 0;
    }

    pub(super) fn git_end(&mut self) {
        let max_start = self
            .git_total_lines
            .saturating_sub(self.git_viewport_height.max(1));
        self.git_scroll = max_start;
    }

    fn clamp_git_scroll(&mut self) {
        let max_start = self
            .git_total_lines
            .saturating_sub(self.git_viewport_height.max(1));
        self.git_scroll = self.git_scroll.min(max_start);
    }
}

fn rebuild_panel_slot(
    slot: &mut InspectorState,
    tree: &DirectoryTree,
    metrics: &TreeMetrics,
    tab: InspectorTab,
    note: Option<String>,
) {
    let vh = slot.viewport_height();
    let cursor = slot.cursor();
    let mut next = InspectorState::new(tree, metrics, tab);
    next.set_viewport_height(vh);
    next.set_cursor(cursor);
    if let Some(msg) = note {
        next.set_status_note(msg);
    }
    *slot = next;
}
