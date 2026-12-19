//! Core TUI state coordinating directory metrics, navigation, undo history, and modals.

use std::collections::VecDeque;

use crate::config::limits::MASSIVE_CONTEXT_WARN_THRESHOLD;
use crate::domain::{
    DirectoryTree, GitContextSnapshot, GitHistoryMode, NodeKind, SelectionSnapshot, TreeMetrics,
    VisibleRow,
};
use crate::tui::state::context_tokens::{ContextTokenState, GitContextSummary};
use crate::tui::state::inspector::InspectorState;
use crate::tui::state::modes::{ActiveModal, AppExitAction, CopyReport, PendingLazyDir, UiMode};
use crate::tui::state::tree_nav::TreeNavigator;

const MAX_UNDO_STEPS: usize = 50;

/// Pure UI state holding the directory tree, cached metrics, tree navigator, and modal state.
#[derive(Debug, Clone)]
pub struct TuiAppState {
    pub(super) tree: DirectoryTree,
    metrics: TreeMetrics,
    pub(super) nav: TreeNavigator,
    context: ContextTokenState,
    undo_stack: VecDeque<SelectionSnapshot>,
    pub(super) pending_reingest: Option<String>,
    pub(super) pending_lazy_dir: Option<PendingLazyDir>,
    pub(super) modal: ActiveModal,
    exit_action: Option<AppExitAction>,
    selection_revision: u64,
}

impl TuiAppState {
    /// Initializes TUI state from a scanned and tokenized [`DirectoryTree`].
    #[must_use]
    pub fn new(tree: DirectoryTree, has_git_context: bool) -> Self {
        let metrics = tree.compute_metrics();
        let nav = TreeNavigator::new(&tree);
        Self {
            tree,
            metrics,
            nav,
            context: ContextTokenState::new(has_git_context),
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

    /// Returns the active [`InspectorState`] if a panel view is open.
    #[must_use]
    pub const fn inspector(&self) -> Option<&InspectorState> {
        match &self.modal {
            ActiveModal::Inspector(ins) => Some(ins),
            _ => None,
        }
    }

    /// Returns the post-copy statistics report while [`UiMode::CopySuccess`] is active.
    #[must_use]
    pub fn copy_report(&self) -> Option<&CopyReport> {
        match &self.modal {
            ActiveModal::CopySuccess(report) => Some(report.as_ref()),
            _ => None,
        }
    }

    /// Returns the error message while [`UiMode::CopyError`] is active.
    #[must_use]
    pub fn copy_error(&self) -> Option<&str> {
        match &self.modal {
            ActiveModal::CopyError(msg) => Some(msg.as_str()),
            _ => None,
        }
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
        self.refresh_open_inspector();
        true
    }

    /// Returns `true` when the workspace is inside a valid Git repository.
    #[must_use]
    pub const fn has_git_context(&self) -> bool {
        self.context.has_git_context()
    }

    /// Returns `true` while background Git metadata extraction is still in flight.
    #[must_use]
    pub const fn is_git_pending(&self) -> bool {
        self.context.is_git_pending()
    }

    /// Marks background Git extraction pending or finished.
    pub fn set_git_pending(&mut self, pending: bool) {
        self.context.set_git_pending(pending);
    }

    /// Attaches resolved Git summary tokens and optional persisted mode.
    pub fn attach_git_summary(
        &mut self,
        summary: GitContextSummary,
        saved_mode: Option<GitHistoryMode>,
    ) {
        self.context.attach_git_summary(summary, saved_mode);
    }

    /// Attaches full Git snapshot preview data alongside precomputed token summary.
    pub fn attach_git_snapshot_data(
        &mut self,
        snapshot: GitContextSnapshot,
        summary: GitContextSummary,
        saved_mode: Option<GitHistoryMode>,
    ) {
        self.context
            .attach_git_snapshot_data(snapshot, summary, saved_mode);
    }

    /// Returns the active Git history depth profile (`Off` outside Git repositories).
    #[must_use]
    pub const fn git_history_mode(&self) -> GitHistoryMode {
        self.context.git_history_mode()
    }

    /// Returns the compact Git summary metadata when inside a Git repository.
    #[must_use]
    pub const fn git_summary(&self) -> Option<&GitContextSummary> {
        self.context.git_summary()
    }

    /// Returns the attached Git snapshot preview when available.
    #[must_use]
    pub fn git_snapshot(&self) -> Option<&GitContextSnapshot> {
        self.context.git_snapshot()
    }

    /// Returns `true` when `<git_context>` will be included in the copied XML.
    #[must_use]
    pub fn include_git_context(&self) -> bool {
        self.context.include_git_context()
    }

    /// Stores the `o200k_base` token count of `<git_context>` for live header updates.
    pub fn set_git_context_tokens(&mut self, tokens: usize) {
        self.context.set_git_context_tokens(tokens);
    }

    /// Returns the `o200k_base` token count contributed by the active Git mode.
    #[must_use]
    pub const fn git_context_tokens(&self) -> usize {
        self.context.git_context_tokens()
    }

    /// Stores XML summary, directory structure, envelope, and file-tag token overhead.
    pub const fn set_xml_overhead_tokens(&mut self, tokens: usize) {
        self.context.set_xml_overhead_tokens(tokens);
    }

    /// Returns the non-Git XML metadata and wrapper token overhead included in the live total.
    #[must_use]
    pub const fn xml_overhead_tokens(&self) -> usize {
        self.context.xml_overhead_tokens()
    }

    /// Returns total selected file tokens plus active XML and `<git_context>` tokens.
    #[must_use]
    pub const fn total_effective_tokens(&self) -> usize {
        self.context
            .total_effective_tokens(self.metrics.counts.selected_tokens)
    }

    /// Returns a monotonic revision identifying when XML overhead needs refresh.
    #[must_use]
    pub const fn overhead_fingerprint(&self) -> u64 {
        self.selection_revision
    }

    /// Overrides the active Git inclusion state (defaulting enabled state to `Full`).
    pub fn set_include_git_context(&mut self, enabled: bool) {
        self.context.set_include_git_context(enabled);
    }

    /// Sets a specific Git history mode when inside a Git repository.
    pub fn set_git_history_mode(&mut self, mode: GitHistoryMode) {
        self.context.set_git_history_mode(mode);
    }

    /// Toggles inclusion of `<git_context>` between `Full` and `Off`.
    pub fn toggle_git_context(&mut self) {
        self.context.toggle_git_context();
    }

    /// Cycles Git history mode (`Full -> Recent50 -> Off -> Full`, skipping `Recent50` at <=50).
    pub fn cycle_git_history_mode(&mut self) {
        self.context.cycle_git_history_mode();
    }

    /// Returns the current UI mode (main tree or active overlay/modal).
    #[must_use]
    pub const fn mode(&self) -> UiMode {
        self.modal.to_ui_mode()
    }

    /// Returns the exit decision once the user confirms or cancels.
    #[must_use]
    pub const fn exit_action(&self) -> Option<AppExitAction> {
        self.exit_action
    }

    /// Returns `true` if an on-demand pruned directory re-ingest has been requested.
    #[must_use]
    pub const fn has_pending_reingest(&self) -> bool {
        self.pending_reingest.is_some()
    }

    /// Returns `true` if any selected text file still awaits on-demand reading and tokenization.
    #[must_use]
    pub fn has_uncounted_selected_files(&self) -> bool {
        self.tree.nodes().iter().any(|node| {
            matches!(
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

    /// Toggles the `?` quick-reference help modal overlay.
    pub fn toggle_help(&mut self) {
        self.modal = match self.modal {
            ActiveModal::Help => ActiveModal::None,
            _ => ActiveModal::Help,
        };
    }

    /// Returns from any modal dialog or panel view back to the main tree view.
    pub fn close_modal(&mut self) {
        self.modal = ActiveModal::None;
    }

    /// Initiates clipboard copy, gating on empty selection, secrets, or massive payloads.
    pub fn request_copy(&mut self) {
        let counts = self.metrics.counts;
        if counts.read_files == 0 {
            self.modal = ActiveModal::ConfirmEmptyCopy;
        } else if counts.active_secret_files > 0 {
            self.modal = ActiveModal::ConfirmSecrets {
                active_secret_files: counts.active_secret_files,
            };
        } else if counts.selected_tokens > MASSIVE_CONTEXT_WARN_THRESHOLD {
            self.modal = ActiveModal::ConfirmMassive {
                selected_tokens: counts.selected_tokens,
                read_files: counts.read_files,
            };
        } else {
            self.exit_action = Some(AppExitAction::CopyToClipboard);
        }
    }

    /// Confirms copying to clipboard from any confirmation or retry modal.
    pub const fn confirm_copy_anyway(&mut self) {
        self.exit_action = Some(AppExitAction::CopyToClipboard);
    }

    /// Transitions into the persistent post-copy summary modal after a successful clipboard write.
    pub fn show_copy_success(&mut self, report: CopyReport) {
        self.exit_action = None;
        self.modal = ActiveModal::CopySuccess(Box::new(report));
    }

    /// Transitions into a recoverable copy error dialog without discarding user selections.
    pub fn show_copy_error(&mut self, message: impl Into<String>) {
        self.exit_action = None;
        self.modal = ActiveModal::CopyError(message.into());
    }

    /// Dismisses the post-copy summary modal and signals clean exit.
    pub const fn dismiss_after_copy(&mut self) {
        self.exit_action = Some(AppExitAction::Dismissed);
    }

    /// Cancels and exits the TUI without touching the clipboard.
    pub const fn cancel_exit(&mut self) {
        self.exit_action = Some(AppExitAction::Cancelled);
    }

    /// Recomputes metrics and visible rows after external tree hydration or node discards.
    pub fn sync_after_tree_hydration(&mut self) {
        self.refresh_metrics();
        self.nav.refresh(&self.tree);
        self.refresh_open_inspector();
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
    }

    pub(super) fn refresh_open_inspector(&mut self) {
        if let ActiveModal::Inspector(ins) = &self.modal {
            let (tab, vh, cursor, note) = (
                ins.tab(),
                ins.viewport_height(),
                ins.cursor(),
                ins.status_note().map(str::to_owned),
            );
            let mut next = InspectorState::new(&self.tree, &self.metrics, tab);
            next.set_viewport_height(vh);
            next.set_cursor(cursor);
            if let Some(msg) = note {
                next.set_status_note(msg);
            }
            self.modal = ActiveModal::Inspector(next);
        }
    }
}
