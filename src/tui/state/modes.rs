//! Workspace panes, view modes, loading progress, copy reports, and modal overlays.

use crate::domain::{InspectorTab, NodeId};

/// Focusable panes inside the workspace dashboard and narrow tabbed view.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WorkspacePane {
    /// Interactive directory tree (`[1] Tree`).
    #[default]
    Tree,
    /// Readable text files and deferred folders excluded from output (`[2] Excluded`).
    Excluded,
    /// Pruned directories and binary/corrupt/oversized files (`[3] Discarded`).
    Discarded,
    /// Heuristic secret findings (`[4] Secrets`).
    Secrets,
    /// Git status, history depth controls, commits, and availability diagnostics (`[5] Git`).
    Git,
}

impl WorkspacePane {
    /// Zero-based pane index aligned with `[Tree, Excluded, Discarded, Secrets, Git]`.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Tree => 0,
            Self::Excluded => 1,
            Self::Discarded => 2,
            Self::Secrets => 3,
            Self::Git => 4,
        }
    }

    /// Advances focus forward across all five panes, wrapping from `Git` to `Tree`.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Tree => Self::Excluded,
            Self::Excluded => Self::Discarded,
            Self::Discarded => Self::Secrets,
            Self::Secrets => Self::Git,
            Self::Git => Self::Tree,
        }
    }

    /// Moves focus backward across all five panes, wrapping from `Tree` to `Git`.
    #[must_use]
    pub const fn prev(self) -> Self {
        match self {
            Self::Tree => Self::Git,
            Self::Excluded => Self::Tree,
            Self::Discarded => Self::Excluded,
            Self::Secrets => Self::Discarded,
            Self::Git => Self::Secrets,
        }
    }

    /// Maps right-side panes onto their corresponding [`InspectorTab`].
    #[must_use]
    pub const fn to_inspector_tab(self) -> Option<InspectorTab> {
        match self {
            Self::Tree => None,
            Self::Excluded => Some(InspectorTab::Unread),
            Self::Discarded => Some(InspectorTab::Discarded),
            Self::Secrets => Some(InspectorTab::Secrets),
            Self::Git => Some(InspectorTab::Git),
        }
    }

    /// Maps an [`InspectorTab`] onto its corresponding [`WorkspacePane`].
    #[must_use]
    pub const fn from_inspector_tab(tab: InspectorTab) -> Self {
        match tab {
            InspectorTab::Unread => Self::Excluded,
            InspectorTab::Discarded => Self::Discarded,
            InspectorTab::Secrets => Self::Secrets,
            InspectorTab::Git => Self::Git,
        }
    }
}

/// Provenance of initial selection state when opening a workspace.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MemoryProvenance {
    /// Started from natural defaults with no stored overrides.
    #[default]
    FreshDefaults,
    /// Restored persisted overrides or Git preference from `%LOCALAPPDATA%`.
    Restored {
        /// Number of explicit path overrides restored from saved state.
        overrides: usize,
        /// Whether a non-default Git history depth was restored.
        git_mode_restored: bool,
    },
}

/// Status describing whether per-directory selection deltas persisted cleanly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemorySaveStatus {
    /// Non-default overrides or Git mode saved to `%LOCALAPPDATA%`.
    Saved,
    /// Workspace matches clean defaults; any previous state file was removed.
    DefaultClean,
    /// Persistence failed without aborting the clipboard copy.
    Failed(String),
}

/// Detailed statistics shown inside the post-copy summary dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyReport {
    /// Selected files included inside `<files>`.
    pub files: usize,
    /// Readable text files excluded from output.
    pub excluded_files: usize,
    /// Non-text files and pruned dependency dirs excluded from content.
    pub discarded_items: usize,
    /// Exact `o200k_base` token count of the full copied XML payload.
    pub total_tokens: usize,
    /// Token sum contributed by included text files.
    pub file_tokens: usize,
    /// Token count contributed by active `<git_context>`.
    pub git_tokens: usize,
    /// Token count contributed by XML summary, structure, and file wrappers.
    pub xml_tokens: usize,
    /// Final UTF-8 XML payload size in bytes.
    pub xml_bytes: usize,
    /// Active Git summary label (for example `main (Full)` or `OFF`), if inside a repo.
    pub git_label: Option<String>,
    /// Active secret-bearing files included in this copy.
    pub active_secret_files: usize,
    /// Top heaviest included files ordered descending by token count.
    pub top_files: Vec<(String, usize)>,
    /// Outcome of best-effort delta persistence.
    pub memory_status: MemorySaveStatus,
}

/// Queued request to enumerate a deferred [`crate::domain::DirLoadState::LazyIgnored`] folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingLazyDir {
    /// Existing directory node handle inside [`crate::domain::DirectoryTree`].
    pub node_id: NodeId,
    /// Forward-slash relative path inside the workspace.
    pub rel_path: String,
    /// Whether to select discovered text files immediately after enumeration.
    pub select_after_load: bool,
}

/// Active pipeline stage displayed while initializing a workspace without blocking the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadingPhase {
    /// Walking filesystem directories and applying ignore/pruning filters.
    Discovering,
    /// Reading `UTF-8` files, scanning secrets, and counting BPE tokens in parallel.
    Analyzing,
    /// Restoring persisted overrides and computing initial XML overhead.
    Finalizing,
}

/// Live progress snapshot rendered during non-blocking workspace loading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadingProgress {
    /// Display name of the target workspace directory.
    pub root_name: String,
    /// Current pipeline stage.
    pub phase: LoadingPhase,
    /// Directories visited so far.
    pub dirs_scanned: usize,
    /// Dependency/cache/ignored subtrees pruned or deferred so far.
    pub pruned_dirs: usize,
    /// Candidate text files queued during discovery.
    pub candidate_files: usize,
    /// Candidate files processed so far during parallel ingestion.
    pub analyzed_files: usize,
    /// Binary, invalid UTF-8, or oversized files discarded so far.
    pub discarded_files: usize,
    /// Selected tokens counted so far.
    pub selected_tokens: usize,
    /// Whether background Git metadata extraction is still running.
    pub git_pending: bool,
}

impl LoadingProgress {
    /// Creates an initial loading progress state for `root_name`.
    #[must_use]
    pub fn new(root_name: impl Into<String>) -> Self {
        Self {
            root_name: root_name.into(),
            phase: LoadingPhase::Discovering,
            dirs_scanned: 0,
            pruned_dirs: 0,
            candidate_files: 0,
            analyzed_files: 0,
            discarded_files: 0,
            selected_tokens: 0,
            git_pending: true,
        }
    }
}

/// Active view layer controlling key handling and modal overlays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiMode {
    /// Primary split dashboard or narrow tabbed workspace with `focused` pane active.
    Workspace {
        /// Currently focused workspace pane.
        focused: WorkspacePane,
    },
    /// Quick-reference keybindings and color-legend modal overlay.
    Help,
    /// Confirmation prompt when copying with zero selected files.
    ConfirmEmptyCopy,
    /// Confirmation prompt displayed when selected files exceed the massive threshold.
    ConfirmMassive {
        /// Total selected file tokens triggering the warning.
        selected_tokens: usize,
        /// Number of selected files to copy.
        read_files: usize,
    },
    /// Confirmation prompt displayed when selected files contain potential secrets.
    ConfirmSecrets {
        /// Number of selected files carrying `[!]` warnings.
        active_secret_files: usize,
    },
    /// Post-copy confirmation summary held open until the user presses a key or clicks.
    CopySuccess,
    /// Recoverable copy error modal preserving all selections.
    CopyError,
}

/// Terminal outcome emitted when the interactive event loop terminates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppExitAction {
    /// Render strict XML and copy it to the Windows clipboard.
    CopyToClipboard,
    /// Exit cleanly after the user acknowledged the post-copy summary modal.
    Dismissed,
    /// Exit cleanly without modifying the clipboard.
    Cancelled,
}

#[derive(Debug, Clone)]
pub(super) enum ActiveModal {
    None,
    Help,
    ConfirmEmptyCopy,
    ConfirmMassive {
        selected_tokens: usize,
        read_files: usize,
    },
    ConfirmSecrets {
        active_secret_files: usize,
    },
    CopySuccess(Box<CopyReport>),
    CopyError(String),
}

impl ActiveModal {
    pub(super) const fn to_ui_mode(&self, focused: WorkspacePane) -> UiMode {
        match self {
            Self::None => UiMode::Workspace { focused },
            Self::Help => UiMode::Help,
            Self::ConfirmEmptyCopy => UiMode::ConfirmEmptyCopy,
            Self::ConfirmMassive {
                selected_tokens,
                read_files,
            } => UiMode::ConfirmMassive {
                selected_tokens: *selected_tokens,
                read_files: *read_files,
            },
            Self::ConfirmSecrets {
                active_secret_files,
            } => UiMode::ConfirmSecrets {
                active_secret_files: *active_secret_files,
            },
            Self::CopySuccess(_) => UiMode::CopySuccess,
            Self::CopyError(_) => UiMode::CopyError,
        }
    }
}
