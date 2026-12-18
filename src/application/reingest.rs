//! Shared subtree re-ingestion, lazy directory loading, and on-demand file hydration.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use crate::application::analyze::{analyze_tree_contents, compute_selected_xml_delta};
use crate::config::limits::{DEFAULT_RESCAN_MAX_ENTRIES, MAX_SELECTED_INLINE_CACHE_BYTES};
use crate::domain::{
    DirectoryTree, FileDiscardReason, FileTokens, MergeSubtreeOutcome, NodeId, NodeKind,
    SecretFinding,
};
use crate::scanner::{
    ReadFileOutcome, ScanConfig, read_bounded_utf8, rescan_pruned_dir, resolve_rel_path,
    scan_lazy_ignored_dir,
};
use crate::security::SecretScanner;
use crate::tokens::TokenCounter;

struct UncountedTarget {
    id: NodeId,
    abs_path: PathBuf,
    rel_path: String,
}

enum HydrateEval {
    Discarded {
        id: NodeId,
        rel_path: String,
        reason: FileDiscardReason,
    },
    Counted {
        id: NodeId,
        byte_len: u64,
        tokens: usize,
        findings: Vec<SecretFinding>,
        content: String,
        xml_delta: isize,
    },
}

pub(super) fn apply_reingested_contents(
    tree: &DirectoryTree,
    outcome: &MergeSubtreeOutcome,
    sub_contents: &mut HashMap<NodeId, String>,
    contents: &mut HashMap<NodeId, String>,
    xml_deltas: &mut HashMap<NodeId, isize>,
    counter: Option<TokenCounter>,
) {
    for &(old_id, new_id) in &outcome.id_map {
        if let Some(text) = sub_contents.remove(&old_id) {
            if let Some(c) = counter
                && let Some(node) = tree.get(new_id)
                && let NodeKind::TextFile(file) = &node.kind
            {
                let delta =
                    compute_selected_xml_delta(c, &node.rel_path, &text, file.tokens.get_or_zero());
                xml_deltas.insert(new_id, delta);
            }
            contents.insert(new_id, text);
        }
    }
}

pub(super) fn auto_reingest_saved_pruned_dirs(
    target_dir: &Path,
    scan_config: &ScanConfig,
    overrides: &BTreeMap<String, bool>,
    tree: &mut DirectoryTree,
    contents: &mut HashMap<NodeId, String>,
    xml_deltas: &mut HashMap<NodeId, isize>,
) {
    let candidates: Vec<String> = tree
        .pruned_dirs()
        .iter()
        .filter(|pruned| {
            let prefix = format!("{}/", pruned.rel_path);
            overrides.iter().any(|(path, &enabled)| {
                enabled && (path == &pruned.rel_path || path.starts_with(&prefix))
            })
        })
        .map(|pruned| pruned.rel_path.clone())
        .collect();

    let counter = TokenCounter::o200k().ok();
    for rel_path in candidates {
        let Ok(mut sub) = rescan_pruned_dir(
            target_dir,
            &rel_path,
            scan_config,
            DEFAULT_RESCAN_MAX_ENTRIES,
        ) else {
            continue;
        };
        if analyze_tree_contents(&mut sub.tree, &sub.contents).is_err() {
            continue;
        }
        if let Some(outcome) = tree.merge_pruned_subtree(&rel_path, sub.tree) {
            apply_reingested_contents(
                tree,
                &outcome,
                &mut sub.contents,
                contents,
                xml_deltas,
                counter,
            );
        }
    }
}

pub(super) fn auto_load_saved_lazy_dirs(
    target_dir: &Path,
    scan_config: &ScanConfig,
    overrides: &BTreeMap<String, bool>,
    tree: &mut DirectoryTree,
) {
    loop {
        let candidates: Vec<(NodeId, String)> = tree
            .nodes()
            .iter()
            .enumerate()
            .filter_map(|(idx, node)| match &node.kind {
                NodeKind::Directory(dir) if dir.is_lazy_ignored() => {
                    let prefix = format!("{}/", node.rel_path);
                    let needed = overrides.iter().any(|(path, &enabled)| {
                        enabled && (path == &node.rel_path || path.starts_with(&prefix))
                    });
                    needed.then(|| (NodeId(idx), node.rel_path.clone()))
                }
                _ => None,
            })
            .collect();

        if candidates.is_empty() {
            break;
        }

        let mut progressed = false;
        for (dir_id, rel_path) in candidates {
            let Ok(sub) = scan_lazy_ignored_dir(
                target_dir,
                &rel_path,
                scan_config,
                DEFAULT_RESCAN_MAX_ENTRIES,
                false,
            ) else {
                continue;
            };
            if tree.populate_lazy_dir(dir_id, sub.tree).is_some() {
                progressed = true;
            }
        }
        if !progressed {
            break;
        }
    }
}

pub(super) fn ingest_selected_uncounted(
    target_dir: &Path,
    max_file_bytes: u64,
    tree: &mut DirectoryTree,
    contents: &mut HashMap<NodeId, String>,
    xml_deltas: &mut HashMap<NodeId, isize>,
) -> Option<String> {
    let targets: Vec<UncountedTarget> = tree
        .nodes()
        .iter()
        .enumerate()
        .filter_map(|(idx, node)| match &node.kind {
            NodeKind::TextFile(file) if file.state.is_selected() && !file.tokens.is_counted() => {
                Some(UncountedTarget {
                    id: NodeId(idx),
                    abs_path: resolve_rel_path(target_dir, &node.rel_path),
                    rel_path: node.rel_path.clone(),
                })
            }
            _ => None,
        })
        .collect();

    if targets.is_empty() {
        return None;
    }

    let Ok(counter) = TokenCounter::o200k() else {
        return Some("Failed to initialize tokenizer for selected files.".to_owned());
    };
    let scanner = SecretScanner::global();

    let evals: Vec<HydrateEval> = targets
        .par_iter()
        .map(|target| evaluate_uncounted(target, max_file_bytes, counter, scanner))
        .collect();

    let mut cached_bytes: u64 = contents
        .values()
        .map(|s| u64::try_from(s.len()).unwrap_or(0))
        .sum();
    let mut first_warning = None;

    for eval in evals {
        match eval {
            HydrateEval::Discarded {
                id,
                rel_path,
                reason,
            } => {
                if let Some(node) = tree.get_mut(id) {
                    node.kind = NodeKind::DiscardedFile(reason);
                }
                if first_warning.is_none() {
                    first_warning = Some(format!("Skipped {rel_path}: {reason:?}"));
                }
            }
            HydrateEval::Counted {
                id,
                byte_len,
                tokens,
                findings,
                content,
                xml_delta,
            } => {
                if let Some(node) = tree.get_mut(id)
                    && let NodeKind::TextFile(file) = &mut node.kind
                {
                    file.byte_len = byte_len;
                    file.tokens = FileTokens::Counted(tokens);
                }
                tree.set_secret_findings(id, findings);
                xml_deltas.insert(id, xml_delta);
                if cached_bytes.saturating_add(byte_len) <= MAX_SELECTED_INLINE_CACHE_BYTES {
                    cached_bytes = cached_bytes.saturating_add(byte_len);
                    contents.insert(id, content);
                }
            }
        }
    }

    first_warning
}

fn evaluate_uncounted(
    target: &UncountedTarget,
    max_file_bytes: u64,
    counter: TokenCounter,
    scanner: &SecretScanner,
) -> HydrateEval {
    let (byte_len, content) = match read_bounded_utf8(&target.abs_path, max_file_bytes) {
        ReadFileOutcome::Text { byte_len, content } => (byte_len, content),
        ReadFileOutcome::Discarded(reason) => {
            return HydrateEval::Discarded {
                id: target.id,
                rel_path: target.rel_path.clone(),
                reason,
            };
        }
    };

    let findings = scanner.scan_text(&target.rel_path, &content);
    let tokens = counter.count(&content);
    let xml_delta = compute_selected_xml_delta(counter, &target.rel_path, &content, tokens);
    HydrateEval::Counted {
        id: target.id,
        byte_len,
        tokens,
        findings,
        content,
        xml_delta,
    }
}
