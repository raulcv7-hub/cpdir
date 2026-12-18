//! Shared subtree re-ingestion and XML token-delta caching for pruned directories.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use crate::application::analyze::{analyze_tree_contents, compute_selected_xml_delta};
use crate::config::limits::DEFAULT_RESCAN_MAX_ENTRIES;
use crate::domain::{DirectoryTree, MergeSubtreeOutcome, NodeId, NodeKind};
use crate::scanner::{ScanConfig, rescan_pruned_dir};
use crate::tokens::TokenCounter;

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
