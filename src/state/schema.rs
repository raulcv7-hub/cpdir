//! Versioned JSON state schema and error types for per-workspace delta persistence.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// Current on-disk JSON schema version for Expand/Contract evolution safety.
pub const STATE_SCHEMA_VERSION: u32 = 1;

/// Persisted `<git_context>` history depth preference when different from default `Full`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SavedGitMode {
    /// Emit only the 50 most recent commits in `<git_context>`.
    Recent50,
    /// Omit `<git_context>` completely.
    Off,
}

/// Persisted selection deltas and optional toggles for a single workspace directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWorkspaceState {
    /// Schema revision identifier (`1`).
    pub schema_version: u32,
    /// Human-readable normalized workspace path for diagnostics.
    #[serde(default)]
    pub workspace_path: String,
    /// Minimal delta map of explicit user overrides (`false` = excluded, `true` = included).
    #[serde(default)]
    pub overrides: BTreeMap<String, bool>,
    /// Legacy persisted `<git_context>` toggle when explicitly disabled (`Some(false)`).
    #[serde(default)]
    pub git_context_enabled: Option<bool>,
    /// Persisted `<git_context>` history mode when changed from default `Full`.
    #[serde(default)]
    pub git_history_mode: Option<SavedGitMode>,
}

impl SavedWorkspaceState {
    /// Creates a state payload ready to persist for `workspace_path`.
    #[must_use]
    pub fn new(
        workspace_path: impl Into<String>,
        overrides: BTreeMap<String, bool>,
        git_context_enabled: Option<bool>,
    ) -> Self {
        Self {
            schema_version: STATE_SCHEMA_VERSION,
            workspace_path: workspace_path.into(),
            overrides,
            git_context_enabled,
            git_history_mode: None,
        }
    }

    /// Attaches an explicit non-default Git history depth preference.
    #[must_use]
    pub const fn with_git_history_mode(mut self, mode: Option<SavedGitMode>) -> Self {
        self.git_history_mode = mode;
        self
    }

    /// Resolves the saved Git history preference while honoring legacy v1 `git_context_enabled`.
    #[must_use]
    pub fn effective_git_mode(&self) -> Option<SavedGitMode> {
        self.git_history_mode
            .or_else(|| (self.git_context_enabled == Some(false)).then_some(SavedGitMode::Off))
    }

    /// Returns `true` when there are no non-default overrides or toggles left to store.
    #[must_use]
    pub fn is_default_empty(&self) -> bool {
        self.overrides.is_empty()
            && self.git_context_enabled.is_none()
            && self.git_history_mode.is_none()
    }
}

/// Errors returned by strict [`crate::state::MemoryStore`] read or write operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateError {
    /// Filesystem I/O failure creating directories or writing/reading state files.
    Io(String),
    /// Saved JSON payload is corrupted or unparseable.
    CorruptJson(String),
    /// Saved JSON carries an incompatible `schema_version`.
    UnsupportedSchema(u32),
}

impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(msg) => write!(f, "state I/O error: {msg}"),
            Self::CorruptJson(msg) => write!(f, "corrupt state JSON: {msg}"),
            Self::UnsupportedSchema(ver) => write!(f, "unsupported state schema version: {ver}"),
        }
    }
}

impl std::error::Error for StateError {}
