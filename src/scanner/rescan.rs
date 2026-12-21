//! Bounded on-demand re-scanning of previously pruned and lazy-ignored directories.

use std::collections::HashMap;
use std::path::Path;

use crate::config::limits::DEFAULT_IGNORED_DIR_PRUNE_THRESHOLD;
pub use crate::config::limits::DEFAULT_RESCAN_MAX_ENTRIES;
use crate::domain::{DirectoryTree, NodeId};
use crate::scanner::dir_entries::resolve_rel_path;
use crate::scanner::ignore_rules::IgnoreRuleStack;
use crate::scanner::traversal::{IgnoredDirPolicy, WalkPolicy, WalkRequest, discover_tree};
use crate::scanner::walker::{ScanConfig, ScanError, read_discovered_files};

/// Result produced by re-scanning a single pruned or lazy-ignored directory subtree.
#[derive(Debug)]
pub struct RescanOutcome {
    /// Standalone tree rooted at the re-scanned directory name.
    pub tree: DirectoryTree,
    /// Loaded `UTF-8` payloads keyed by subtree [`NodeId`].
    pub contents: HashMap<NodeId, String>,
    /// Whether traversal stopped early after hitting `max_entries`.
    pub truncated: bool,
}

/// Re-scans `pruned_rel_path` under `root`, inheriting ancestor ignore rules up to `max_entries`.
///
/// # Errors
///
/// Returns [`ScanError`] if the target directory no longer exists or root enumeration fails.
pub fn rescan_pruned_dir(
    root: &Path,
    pruned_rel_path: &str,
    config: &ScanConfig,
    max_entries: usize,
) -> Result<RescanOutcome, ScanError> {
    rescan_subtree_with_policy(
        root,
        pruned_rel_path,
        config,
        WalkPolicy {
            max_entries: Some(max_entries),
            ignored_dirs: IgnoredDirPolicy::TraverseAll,
            rel_prefix: pruned_rel_path,
            mark_pruned: true,
            expand_included_dirs: false,
            expand_ignored_dirs: false,
        },
        true,
    )
}

/// Scans `pruned_rel_path` metadata without reading or tokenizing files until user selection.
///
/// # Errors
///
/// Returns [`ScanError`] if the target directory no longer exists or root enumeration fails.
pub fn scan_pruned_dir_lazy(
    root: &Path,
    pruned_rel_path: &str,
    config: &ScanConfig,
    max_entries: usize,
) -> Result<RescanOutcome, ScanError> {
    rescan_subtree_with_policy(
        root,
        pruned_rel_path,
        config,
        WalkPolicy {
            max_entries: Some(max_entries),
            ignored_dirs: IgnoredDirPolicy::DeferVisibleAbove(DEFAULT_IGNORED_DIR_PRUNE_THRESHOLD),
            rel_prefix: pruned_rel_path,
            mark_pruned: true,
            expand_included_dirs: false,
            expand_ignored_dirs: false,
        },
        false,
    )
}

/// Enumerates a previously deferred [`crate::domain::DirLoadState::LazyIgnored`] directory up to
/// `max_entries` while keeping ignored files unselected and deferring nested huge subdirectories.
///
/// # Errors
///
/// Returns [`ScanError`] if the target directory no longer exists or enumeration fails.
pub fn scan_lazy_ignored_dir(
    root: &Path,
    dir_rel_path: &str,
    config: &ScanConfig,
    max_entries: usize,
    read_files: bool,
) -> Result<RescanOutcome, ScanError> {
    rescan_subtree_with_policy(
        root,
        dir_rel_path,
        config,
        WalkPolicy {
            max_entries: Some(max_entries),
            ignored_dirs: IgnoredDirPolicy::DeferVisibleAbove(DEFAULT_IGNORED_DIR_PRUNE_THRESHOLD),
            rel_prefix: dir_rel_path,
            mark_pruned: false,
            expand_included_dirs: false,
            expand_ignored_dirs: false,
        },
        read_files,
    )
}

fn rescan_subtree_with_policy(
    root: &Path,
    rel_path: &str,
    config: &ScanConfig,
    policy: WalkPolicy<'_>,
    read_files: bool,
) -> Result<RescanOutcome, ScanError> {
    let abs_root = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
    let target_abs = resolve_rel_path(&abs_root, rel_path);
    if !target_abs.is_dir() {
        return Err(ScanError::NotADirectory(target_abs));
    }

    let dir_name = rel_path
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("dir");

    let mut out = discover_tree(
        WalkRequest {
            root_abs: &target_abs,
            root_name: dir_name,
            ignore_stack: build_ancestor_ignore_stack(&abs_root, rel_path, config),
            config,
            policy,
            cancel: None,
        },
        &mut |_| {},
    )?;

    let contents = if read_files {
        read_discovered_files(&mut out.tree, &out.files, config.max_file_bytes)
    } else {
        HashMap::new()
    };

    Ok(RescanOutcome {
        tree: out.tree,
        contents,
        truncated: out.truncated,
    })
}

fn build_ancestor_ignore_stack(
    abs_root: &Path,
    rel_path: &str,
    config: &ScanConfig,
) -> IgnoreRuleStack {
    let mut stack = IgnoreRuleStack::for_workspace_root(abs_root, config.case_insensitive_ignores);
    let mut curr = abs_root.to_path_buf();
    stack.push_dir(&curr);

    let parent_rel = rel_path.rsplit_once('/').map_or("", |(p, _)| p);
    for seg in parent_rel.split('/').filter(|s| !s.is_empty()) {
        curr = curr.join(seg);
        stack.push_dir(&curr);
    }
    stack
}
