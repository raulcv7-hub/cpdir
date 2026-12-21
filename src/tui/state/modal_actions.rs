//! Modal overlay, clipboard confirmation, and exit transitions on [`TuiAppState`].

use crate::config::limits::MASSIVE_CONTEXT_WARN_THRESHOLD;
use crate::tui::state::app_state::TuiAppState;
use crate::tui::state::modes::{ActiveModal, AppExitAction, CopyReport, UiMode, WorkspacePane};

impl TuiAppState {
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

    /// Returns the current UI mode (workspace with focused pane, or active modal overlay).
    #[must_use]
    pub const fn mode(&self) -> UiMode {
        self.modal.to_ui_mode(self.focus.focused())
    }

    /// Returns the exit decision once the user confirms or cancels.
    #[must_use]
    pub const fn exit_action(&self) -> Option<AppExitAction> {
        self.exit_action
    }

    /// Toggles the `?` quick-reference help modal overlay.
    pub fn toggle_help(&mut self) {
        self.modal = match self.modal {
            ActiveModal::Help => ActiveModal::None,
            _ => ActiveModal::Help,
        };
    }

    /// Closes an active modal overlay, or returns focus to `[1] Tree` when no overlay is open.
    pub fn close_modal(&mut self) {
        if matches!(self.modal, ActiveModal::None) {
            self.focus
                .set_focused_and_refresh(WorkspacePane::Tree, &self.tree, &self.metrics);
        } else {
            self.modal = ActiveModal::None;
        }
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
}
