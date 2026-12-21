//! Core arena node handles, errors, and payload classifications for [`crate::domain::DirectoryTree`].

use std::fmt;

use crate::domain::selection::{
    FileDiscardReason, NaturalExclusion, PrunedDirReason, TextFileState,
};

/// Typed handle referencing a node inside [`crate::domain::DirectoryTree`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeId(pub(crate) usize);

impl NodeId {
    /// Returns the zero-based arena index for array-backed lookups.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0
    }
}

/// Structural errors prevented when building a [`crate::domain::DirectoryTree`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeError {
    /// Attempted to attach a child under a non-existent or non-directory parent.
    InvalidParent(NodeId),
    /// Attempted to add an entry with an empty name.
    EmptyName,
}

impl fmt::Display for TreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidParent(id) => {
                write!(f, "node {} is not a valid parent directory", id.index())
            }
            Self::EmptyName => write!(f, "tree entry name cannot be empty"),
        }
    }
}

impl std::error::Error for TreeError {}

/// Tokenization lifecycle state for a discovered text file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileTokens {
    /// File was skipped during initial scan (ignored or inside a lazy folder) and not tokenized.
    Uncounted,
    /// File was read, scanned for secrets, and counted with `o200k_base`.
    Counted(usize),
}

impl FileTokens {
    /// Returns the counted token total if already analyzed.
    #[must_use]
    pub const fn get(self) -> Option<usize> {
        match self {
            Self::Uncounted => None,
            Self::Counted(n) => Some(n),
        }
    }

    /// Returns counted tokens or `0` when still uncounted.
    #[must_use]
    pub const fn get_or_zero(self) -> usize {
        match self {
            Self::Uncounted => 0,
            Self::Counted(n) => n,
        }
    }

    /// Returns `true` if this file has already been read and tokenized.
    #[must_use]
    pub const fn is_counted(self) -> bool {
        matches!(self, Self::Counted(_))
    }
}

/// Discovery lifecycle state for a directory node inside [`crate::domain::DirectoryTree`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirLoadState {
    /// Direct children have been enumerated from disk.
    Loaded,
    /// Ignored subtree whose enumeration was deferred to keep startup non-blocking.
    LazyIgnored(NaturalExclusion),
}

/// Metadata specific to directory entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryData {
    /// Direct child node handles in deterministic display order.
    pub children: Vec<NodeId>,
    /// Whether this directory is currently expanded in the TUI tree.
    pub is_expanded: bool,
    /// Explicit folder-level exclusion override (`Some(false)`) propagated to new files.
    pub folder_override: Option<bool>,
    /// Whether children were enumerated or deferred as an ignored subtree.
    pub load_state: DirLoadState,
}

impl DirectoryData {
    /// Returns `true` when this directory's children have not been walked yet.
    #[must_use]
    pub const fn is_lazy_ignored(&self) -> bool {
        matches!(self.load_state, DirLoadState::LazyIgnored(_))
    }
}

/// Metadata specific to readable `UTF-8` text files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextFileData {
    /// File byte size on disk.
    pub byte_len: u64,
    /// Tokenization state (`Uncounted` for lazy ignored files or `Counted(n)`).
    pub tokens: FileTokens,
    /// Number of potential secret findings detected inside the file.
    pub secret_hits: usize,
    /// Algebraic inclusion state combining natural defaults and user overrides.
    pub state: TextFileState,
}

impl TextFileData {
    /// Creates metadata for a readable text file whose tokens have already been counted.
    #[must_use]
    pub const fn counted(
        byte_len: u64,
        tokens: usize,
        secret_hits: usize,
        state: TextFileState,
    ) -> Self {
        Self {
            byte_len,
            tokens: FileTokens::Counted(tokens),
            secret_hits,
            state,
        }
    }

    /// Creates metadata for an ignored or lazy text file whose body has not been read yet.
    #[must_use]
    pub const fn uncounted(byte_len: u64, state: TextFileState) -> Self {
        Self {
            byte_len,
            tokens: FileTokens::Uncounted,
            secret_hits: 0,
            state,
        }
    }

    /// Returns the counted `o200k_base` tokens if this file has been analyzed.
    #[must_use]
    pub const fn token_count(&self) -> Option<usize> {
        self.tokens.get()
    }
}

/// Classification separating directories, discarded files, and readable text files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeKind {
    /// Directory node containing child handles.
    Directory(DirectoryData),
    /// Non-text, oversized, or corrupt file included in `<directory_structure>` only.
    DiscardedFile(FileDiscardReason),
    /// Readable `UTF-8` file eligible for selection and `<files>` output.
    TextFile(TextFileData),
}

/// Single entry inside the arena-backed [`crate::domain::DirectoryTree`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNode {
    /// Parent node handle (`None` strictly for the root directory).
    pub parent: Option<NodeId>,
    /// File or directory basename.
    pub name: String,
    /// Normalized forward-slash path relative to workspace root (`""` for root).
    pub rel_path: String,
    /// Node variant and domain payload.
    pub kind: NodeKind,
}

/// Mount lifecycle state for a pruned directory listed in `[3] Discarded`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PrunedMountState {
    /// Hidden from `[1] Tree` and not yet scanned from disk.
    #[default]
    Unmounted,
    /// Previously scanned at the given node handle, currently hidden from `[1] Tree`.
    Detached(NodeId),
    /// Currently attached inside `[1] Tree` (collapsed and unselected by default).
    Mounted(NodeId),
}

impl PrunedMountState {
    /// Returns `true` when this pruned directory is currently visible inside `[1] Tree`.
    #[must_use]
    pub const fn is_mounted(self) -> bool {
        matches!(self, Self::Mounted(_))
    }

    /// Returns the attached [`NodeId`] only when currently mounted inside `[1] Tree`.
    #[must_use]
    pub const fn mounted_id(self) -> Option<NodeId> {
        match self {
            Self::Mounted(id) => Some(id),
            Self::Unmounted | Self::Detached(_) => None,
        }
    }
}

/// Dependency or VCS directory pruned before populating the interactive tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrunedDir {
    /// Normalized forward-slash relative path of the pruned directory.
    pub rel_path: String,
    /// Reason the subtree was pruned.
    pub reason: PrunedDirReason,
    /// Mount lifecycle state governing visibility inside `[1] Tree`.
    pub mount_state: PrunedMountState,
}
