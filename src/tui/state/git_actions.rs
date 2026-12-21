//! Git status, mode switching, and token accounting accessors on [`TuiAppState`].

use crate::domain::{GitContextSnapshot, GitHistoryMode};
use crate::tui::state::app_state::TuiAppState;
use crate::tui::state::context_tokens::{GitContextSummary, GitUnavailableReason};

impl TuiAppState {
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

    /// Returns diagnostic unavailability details when Git is absent or inaccessible.
    #[must_use]
    pub const fn git_unavailable_reason(&self) -> Option<&GitUnavailableReason> {
        self.context.git_unavailable_reason()
    }

    /// Marks background Git extraction pending or finished.
    pub fn set_git_pending(&mut self, pending: bool) {
        self.context.set_git_pending(pending);
    }

    /// Records why Git metadata is unavailable (non-repo, missing `git`, or access failure).
    pub fn set_git_unavailable(&mut self, reason: GitUnavailableReason) {
        self.context.set_git_unavailable(reason);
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

    /// Steps Git history mode right toward `Off` (`forward = true`) or left toward `Full`.
    pub fn step_git_history_mode(&mut self, forward: bool) {
        self.context.step_git_history_mode(forward);
    }
}
