//! Encapsulated Git context modes, diagnostics, snapshot preview, and token accounting.

use crate::config::limits::DEFAULT_GIT_RECENT_COMMIT_PRESET;
use crate::domain::{GitContextSnapshot, GitHistoryMode};

/// Diagnostic classification explaining why Git context is unavailable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitUnavailableReason {
    /// No `git` executable was found on `PATH`.
    NotInstalled,
    /// Target directory is outside any Git working tree.
    NotARepository,
    /// Git refused access (for example `safe.directory`) or timed out.
    Unavailable(String),
}

/// Compact Git metadata and precomputed token weights used by the TUI without touching `git`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitContextSummary {
    /// Short active branch label (empty when created via synthetic unit-test constructors).
    pub branch: String,
    /// Abbreviated `HEAD` commit hash when available.
    pub head_sha: Option<String>,
    /// Total commits extracted for full history mode.
    pub commit_count: usize,
    /// Whether full history fell back to the 50 newest commits after timing out.
    pub history_truncated: bool,
    /// Exact `o200k_base` token count for `GitHistoryMode::Full`.
    pub tokens_full: usize,
    /// Exact `o200k_base` token count for `GitHistoryMode::Recent50`.
    pub tokens_recent_50: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum GitContextStatus {
    Unavailable(GitUnavailableReason),
    Pending,
    Ready {
        mode: GitHistoryMode,
        summary: GitContextSummary,
        snapshot: Option<Box<GitContextSnapshot>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ContextTokenState {
    git: GitContextStatus,
    xml_overhead_tokens: usize,
}

impl ContextTokenState {
    pub(super) fn new(has_git_context: bool) -> Self {
        let git = if has_git_context {
            GitContextStatus::Ready {
                mode: GitHistoryMode::Full,
                summary: GitContextSummary::default(),
                snapshot: None,
            }
        } else {
            GitContextStatus::Unavailable(GitUnavailableReason::NotARepository)
        };
        Self {
            git,
            xml_overhead_tokens: 0,
        }
    }

    pub(super) const fn has_git_context(&self) -> bool {
        matches!(self.git, GitContextStatus::Ready { .. })
    }

    pub(super) const fn is_git_pending(&self) -> bool {
        matches!(self.git, GitContextStatus::Pending)
    }

    pub(super) const fn git_unavailable_reason(&self) -> Option<&GitUnavailableReason> {
        match &self.git {
            GitContextStatus::Unavailable(reason) => Some(reason),
            GitContextStatus::Pending | GitContextStatus::Ready { .. } => None,
        }
    }

    pub(super) fn set_git_pending(&mut self, pending: bool) {
        if pending && !matches!(self.git, GitContextStatus::Ready { .. }) {
            self.git = GitContextStatus::Pending;
        } else if !pending && matches!(self.git, GitContextStatus::Pending) {
            self.git = GitContextStatus::Unavailable(GitUnavailableReason::NotARepository);
        }
    }

    pub(super) fn set_git_unavailable(&mut self, reason: GitUnavailableReason) {
        if !matches!(self.git, GitContextStatus::Ready { .. }) {
            self.git = GitContextStatus::Unavailable(reason);
        }
    }

    pub(super) fn attach_git_summary(
        &mut self,
        summary: GitContextSummary,
        saved_mode: Option<GitHistoryMode>,
    ) {
        self.git = GitContextStatus::Ready {
            mode: saved_mode.unwrap_or(GitHistoryMode::Full),
            summary,
            snapshot: None,
        };
    }

    pub(super) fn attach_git_snapshot_data(
        &mut self,
        snapshot: GitContextSnapshot,
        summary: GitContextSummary,
        saved_mode: Option<GitHistoryMode>,
    ) {
        self.git = GitContextStatus::Ready {
            mode: saved_mode.unwrap_or(GitHistoryMode::Full),
            summary,
            snapshot: Some(Box::new(snapshot)),
        };
    }

    pub(super) const fn git_history_mode(&self) -> GitHistoryMode {
        match self.git {
            GitContextStatus::Ready { mode, .. } => mode,
            GitContextStatus::Unavailable(_) | GitContextStatus::Pending => GitHistoryMode::Off,
        }
    }

    pub(super) const fn git_summary(&self) -> Option<&GitContextSummary> {
        match &self.git {
            GitContextStatus::Ready { summary, .. } => Some(summary),
            GitContextStatus::Unavailable(_) | GitContextStatus::Pending => None,
        }
    }

    pub(super) fn git_snapshot(&self) -> Option<&GitContextSnapshot> {
        match &self.git {
            GitContextStatus::Ready {
                snapshot: Some(snap),
                ..
            } => Some(snap.as_ref()),
            _ => None,
        }
    }

    pub(super) fn include_git_context(&self) -> bool {
        matches!(
            self.git,
            GitContextStatus::Ready { mode, .. } if mode != GitHistoryMode::Off
        )
    }

    pub(super) fn set_git_context_tokens(&mut self, tokens: usize) {
        if let GitContextStatus::Ready { summary, .. } = &mut self.git {
            summary.tokens_full = tokens;
            summary.tokens_recent_50 = tokens;
        }
    }

    pub(super) const fn git_context_tokens(&self) -> usize {
        match &self.git {
            GitContextStatus::Ready {
                mode: GitHistoryMode::Full,
                summary,
                ..
            } => summary.tokens_full,
            GitContextStatus::Ready {
                mode: GitHistoryMode::Recent50,
                summary,
                ..
            } => summary.tokens_recent_50,
            GitContextStatus::Ready {
                mode: GitHistoryMode::Off,
                ..
            }
            | GitContextStatus::Unavailable(_)
            | GitContextStatus::Pending => 0,
        }
    }

    pub(super) const fn set_xml_overhead_tokens(&mut self, tokens: usize) {
        self.xml_overhead_tokens = tokens;
    }

    pub(super) const fn xml_overhead_tokens(&self) -> usize {
        self.xml_overhead_tokens
    }

    pub(super) const fn total_effective_tokens(&self, selected_file_tokens: usize) -> usize {
        selected_file_tokens
            .saturating_add(self.xml_overhead_tokens)
            .saturating_add(self.git_context_tokens())
    }

    pub(super) fn set_include_git_context(&mut self, enabled: bool) {
        if let GitContextStatus::Ready { mode, .. } = &mut self.git {
            *mode = if enabled {
                if *mode == GitHistoryMode::Off {
                    GitHistoryMode::Full
                } else {
                    *mode
                }
            } else {
                GitHistoryMode::Off
            };
        }
    }

    pub(super) fn set_git_history_mode(&mut self, next: GitHistoryMode) {
        if let GitContextStatus::Ready { mode, .. } = &mut self.git {
            *mode = next;
        }
    }

    pub(super) fn toggle_git_context(&mut self) {
        if let GitContextStatus::Ready { mode, .. } = &mut self.git {
            *mode = if *mode == GitHistoryMode::Off {
                GitHistoryMode::Full
            } else {
                GitHistoryMode::Off
            };
        }
    }

    pub(super) fn cycle_git_history_mode(&mut self) {
        if let GitContextStatus::Ready { mode, summary, .. } = &mut self.git {
            let has_over_50 = summary.commit_count > DEFAULT_GIT_RECENT_COMMIT_PRESET;
            *mode = match (*mode, has_over_50) {
                (GitHistoryMode::Full, true) => GitHistoryMode::Recent50,
                (GitHistoryMode::Full, false) | (GitHistoryMode::Recent50, _) => {
                    GitHistoryMode::Off
                }
                (GitHistoryMode::Off, _) => GitHistoryMode::Full,
            };
        }
    }

    pub(super) fn step_git_history_mode(&mut self, forward: bool) {
        if let GitContextStatus::Ready { mode, summary, .. } = &mut self.git {
            let has_over_50 = summary.commit_count > DEFAULT_GIT_RECENT_COMMIT_PRESET;
            *mode = match (*mode, forward, has_over_50) {
                (GitHistoryMode::Full, true, true) | (GitHistoryMode::Off, false, true) => {
                    GitHistoryMode::Recent50
                }
                (GitHistoryMode::Full, true, false)
                | (GitHistoryMode::Recent50 | GitHistoryMode::Off, true, _) => GitHistoryMode::Off,
                (GitHistoryMode::Off, false, false)
                | (GitHistoryMode::Recent50 | GitHistoryMode::Full, false, _) => {
                    GitHistoryMode::Full
                }
            };
        }
    }
}
