//! Core TUI state coordinating directory metrics, navigation, focus, undo, and revisions.

use std::collections::VecDeque;

use crate::domain::{
    DirectoryTree, InspectorTab, NodeKind, SelectionSnapshot, TreeMetrics, VisibleRow,
};
use crate::tui::state::context_tokens::ContextTokenState;
use crate::tui::state::inspector::InspectorState;
use crate::tui::state::modes::{
    ActiveModal, AppExitAction, MemoryProvenance, PendingLazyDir, WorkspacePane,
};
use crate::tui::state::tree_nav::TreeNavigator;
use crate::tui::state::workspace_focus::WorkspaceFocus;

const MAX_UNDO_STEPS: usize = 50;

/// Pure UI state holding the directory tree, cached metrics, focus panels, and overlay state.
#[derive(Debug, Clone)]
pub struct TuiAppState {
    pub(super) tree: DirectoryTree,
    pub(super) metrics: TreeMetrics,
    pub(super) nav: TreeNavigator,
    pub(super) context: ContextTokenState,
    pub(super) focus: WorkspaceFocus,
    memory_provenance: MemoryProvenance,
    undo_stack: VecDeque<SelectionSnapshot>,
    pub(super) pending_reingest: Option<String>,
    pub(super) pending_lazy_dir: Option<PendingLazyDir>,
    pub(super) modal: ActiveModal,
    pub(super) exit_action: Option<AppExitAction>,
    selection_revision: u64,
}

impl TuiAppState {
    /// Initializes TUI state from a scanned and tokenized [`DirectoryTree`].
    #[must_use]
    pub fn new(tree: DirectoryTree, has_git_context: bool) -> Self {
        let metrics = tree.compute_metrics();
        let nav = TreeNavigator::new(&tree);
        let focus = WorkspaceFocus::new(&tree, &metrics);
        Self {
            tree,
            metrics,
            nav,
            context: ContextTokenState::new(has_git_context),
            focus,
            memory_provenance: MemoryProvenance::FreshDefaults,
            undo_stack: VecDeque::new(),
            pending_reingest: None,
            pending_lazy_dir: None,
            modal: ActiveModal::None,
            exit_action: None,
            selection_revision: 0,
        }
    }

    /// Returns an immutable reference to the underlying directory tree.
    #[must_use]
    pub const fn tree(&self) -> &DirectoryTree {
        &self.tree
    }

    /// Returns a mutable reference to the underlying tree for application-layer hydration.
    pub const fn tree_mut(&mut self) -> &mut DirectoryTree {
        &mut self.tree
    }

    /// Consumes the UI state and yields the updated [`DirectoryTree`] (for persistence/XML).
    #[must_use]
    pub fn into_tree(self) -> DirectoryTree {
        self.tree
    }

    /// Returns cached bottom-up metrics and global counters.
    #[must_use]
    pub const fn metrics(&self) -> &TreeMetrics {
        &self.metrics
    }

    /// Returns an immutable reference to the tree cursor/scroll navigator.
    #[must_use]
    pub const fn nav(&self) -> &TreeNavigator {
        &self.nav
    }

    /// Returns a mutable reference to the tree cursor/scroll navigator.
    pub const fn nav_mut(&mut self) -> &mut TreeNavigator {
        &mut self.nav
    }

    /// Returns flattened visible rows matching currently expanded directories.
    #[must_use]
    pub fn visible_rows(&self) -> &[VisibleRow] {
        self.nav.visible_rows()
    }

    /// Returns the zero-based cursor row inside [`Self::visible_rows`].
    #[must_use]
    pub const fn cursor(&self) -> usize {
        self.nav.cursor()
    }

    /// Returns the top visible row index of the tree viewport.
    #[must_use]
    pub const fn scroll_offset(&self) -> usize {
        self.nav.scroll_offset()
    }

    /// Returns the currently focused workspace pane.
    #[must_use]
    pub const fn focused_pane(&self) -> WorkspacePane {
        self.focus.focused()
    }

    /// Sets the active workspace pane focus, flushing pending panel updates when needed.
    pub fn set_focused_pane(&mut self, pane: WorkspacePane) {
        self.focus
            .set_focused_and_refresh(pane, &self.tree, &self.metrics);
    }

    /// Returns cached list state for `Excluded`, `Discarded`, or `Secrets`.
    #[must_use]
    pub const fn panel_state(&self, tab: InspectorTab) -> Option<&InspectorState> {
        self.focus.panel(tab)
    }

    /// Returns the active [`InspectorState`] when focus is on `Excluded`, `Discarded`, or `Secrets`.
    #[must_use]
    pub const fn inspector(&self) -> Option<&InspectorState> {
        self.focus.active_panel()
    }

    /// Returns the current vertical scroll offset inside the `[5] Git` panel.
    #[must_use]
    pub const fn git_scroll(&self) -> usize {
        self.focus.git_scroll()
    }

    /// Updates total preview lines for `[5] Git` and clamps scroll offset accordingly.
    pub fn set_git_total_lines(&mut self, total: usize) {
        self.focus.set_git_total_lines(total);
    }

    /// Returns whether the workspace started from fresh defaults or restored saved state.
    #[must_use]
    pub const fn memory_provenance(&self) -> MemoryProvenance {
        self.memory_provenance
    }

    /// Records the workspace selection provenance resolved during startup.
    pub const fn set_memory_provenance(&mut self, provenance: MemoryProvenance) {
        self.memory_provenance = provenance;
    }

    /// Returns `true` when at least one selection change can be undone via `Ctrl+Z`.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Reverts the most recent selection mutation, returning `true` when history was popped.
    pub fn undo_selection(&mut self) -> bool {
        let Some(snapshot) = self.undo_stack.pop_back() else {
            return false;
        };
        self.tree.restore_selection(&snapshot);
        self.refresh_metrics();
        true
    }

    /// Returns a monotonic revision identifying when XML overhead needs refresh.
    #[must_use]
    pub const fn overhead_fingerprint(&self) -> u64 {
        self.selection_revision
    }

    /// Returns `true` if an on-demand pruned directory re-ingest has been requested.
    #[must_use]
    pub const fn has_pending_reingest(&self) -> bool {
        self.pending_reingest.is_some()
    }

    /// Returns `true` if any reachable selected text file still awaits on-demand reading.
    #[must_use]
    pub fn has_uncounted_selected_files(&self) -> bool {
        let reachable = self.tree.reachable_mask(false);
        self.tree.nodes().iter().enumerate().any(|(idx, node)| {
            reachable[idx]
                && matches!(
                    &node.kind,
                    NodeKind::TextFile(file) if file.state.is_selected() && !file.tokens.is_counted()
                )
        })
    }

    /// Returns `true` when any on-demand directory discovery or file hydration is queued.
    #[must_use]
    pub fn has_pending_work(&self) -> bool {
        self.pending_reingest.is_some()
            || self.pending_lazy_dir.is_some()
            || self.has_uncounted_selected_files()
    }

    /// Returns and clears any pending lazy-ignored directory enumeration request.
    pub fn take_pending_lazy_dir(&mut self) -> Option<PendingLazyDir> {
        self.pending_lazy_dir.take()
    }

    /// Recomputes metrics, right-side panels, and visible rows after external tree hydration.
    pub fn sync_after_tree_hydration(&mut self) {
        self.refresh_metrics();
        self.nav.refresh(&self.tree);
    }

    pub(super) fn push_undo_snapshot(&mut self) {
        if self.undo_stack.len() >= MAX_UNDO_STEPS {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(self.tree.capture_selection());
    }

    pub(super) fn refresh_metrics(&mut self) {
        self.metrics = self.tree.compute_metrics();
        self.selection_revision = self.selection_revision.saturating_add(1);
        self.focus.refresh_panels(&self.tree, &self.metrics);
    }

    pub(super) fn refresh_metrics_keep_active_panel(&mut self) {
        self.metrics = self.tree.compute_metrics();
        self.selection_revision = self.selection_revision.saturating_add(1);
        self.focus
            .refresh_other_panels(self.focus.focused(), &self.tree, &self.metrics);
    }
}
