//! Panel tab and entry models shared across domain queries and UI rendering.

use crate::domain::findings::SecretRuleKind;
use crate::domain::node::{FileTokens, NodeId};
use crate::domain::selection::{
    FileDiscardReason, NaturalExclusion, PrunedDirReason, UnselectedReason,
};

/// Active tab inside the right-column panel stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    /// Readable text files and folders currently excluded from output.
    Unread,
    /// Pruned dependency/VCS directories and discarded binary/corrupt/oversized files.
    Discarded,
    /// Files and lines flagged by the local heuristic secret scanner.
    Secrets,
    /// Repository branch, working tree, commits, tags, and history depth controls.
    Git,
}

impl InspectorTab {
    /// Cycles to the next tab in display order, optionally including `Git`.
    #[must_use]
    pub const fn next_for(self, has_git: bool) -> Self {
        match (self, has_git) {
            (Self::Unread, _) => Self::Discarded,
            (Self::Discarded, _) => Self::Secrets,
            (Self::Secrets, true) => Self::Git,
            (Self::Secrets, false) | (Self::Git, _) => Self::Unread,
        }
    }

    /// Cycles to the previous tab in display order, optionally including `Git`.
    #[must_use]
    pub const fn prev_for(self, has_git: bool) -> Self {
        match (self, has_git) {
            (Self::Unread, true) => Self::Git,
            (Self::Unread, false) | (Self::Git, _) => Self::Secrets,
            (Self::Discarded, _) => Self::Unread,
            (Self::Secrets, _) => Self::Discarded,
        }
    }

    /// Cycles to the next non-Git tab in display order.
    #[must_use]
    pub const fn next(self) -> Self {
        self.next_for(false)
    }

    /// Cycles to the previous non-Git tab in display order.
    #[must_use]
    pub const fn prev(self) -> Self {
        self.prev_for(false)
    }
}

/// Classification and metadata attached to a single row inside [`InspectorTab`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InspectorEntryKind {
    /// Directory containing only unselected readable files.
    UnreadDir {
        /// Directory node handle inside [`crate::domain::DirectoryTree`].
        node_id: NodeId,
        /// Number of unselected readable text files inside this subtree.
        unread_count: usize,
        /// Total counted tokens across unselected files inside this subtree.
        tokens: usize,
    },
    /// Ignored directory whose children were deferred on startup and can load on demand.
    LazyIgnoredDir {
        /// Directory node handle inside [`crate::domain::DirectoryTree`].
        node_id: NodeId,
        /// Ignore rule family that deferred traversal.
        reason: NaturalExclusion,
    },
    /// Readable text file omitted from `<files>` for `reason`.
    UnreadFile {
        /// File node handle inside [`crate::domain::DirectoryTree`].
        node_id: NodeId,
        /// Active reason the file is currently unselected.
        reason: UnselectedReason,
        /// Tokenization state assigned to this file.
        tokens: FileTokens,
        /// On-disk byte size for displaying uncounted lazy files.
        byte_len: u64,
    },
    /// Dependency or VCS directory pruned before tree ingestion.
    DiscardedPrunedDir {
        /// Reason the directory was pruned during scan.
        reason: PrunedDirReason,
        /// Tree node handle when currently mounted inside `[1] Tree`.
        mounted_node: Option<NodeId>,
    },
    /// Non-text, corrupt, or oversized file omitted from `<files>`.
    DiscardedFile {
        /// File node handle inside [`crate::domain::DirectoryTree`].
        node_id: NodeId,
        /// Reason the file could not be ingested as `UTF-8` text.
        reason: FileDiscardReason,
    },
    /// Secret alert row referencing a flagged text file and optional line/rule detail.
    SecretItem {
        /// File node handle inside [`crate::domain::DirectoryTree`].
        node_id: NodeId,
        /// One-based source line number when detailed findings exist.
        line: Option<usize>,
        /// Secret rule classification when detailed findings exist.
        rule: Option<SecretRuleKind>,
        /// Total findings recorded in the file.
        hits: usize,
    },
}

/// Unified entry emitted for panel rendering and domain assertions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectorEntry {
    /// Normalized forward-slash relative path inside the workspace.
    pub rel_path: String,
    /// Tab-specific variant and metadata.
    pub kind: InspectorEntryKind,
}

impl InspectorEntry {
    /// Returns the underlying tree node handle if this entry maps to a mounted node in the tree.
    #[must_use]
    pub const fn node_id(&self) -> Option<NodeId> {
        match self.kind {
            InspectorEntryKind::UnreadDir { node_id, .. }
            | InspectorEntryKind::LazyIgnoredDir { node_id, .. }
            | InspectorEntryKind::UnreadFile { node_id, .. }
            | InspectorEntryKind::DiscardedFile { node_id, .. }
            | InspectorEntryKind::SecretItem { node_id, .. } => Some(node_id),
            InspectorEntryKind::DiscardedPrunedDir { mounted_node, .. } => mounted_node,
        }
    }
}
