//! Shared token-counting, secret-scanning, XML delta sizing, and initial TUI state assembly.

use std::collections::HashMap;
use std::hash::BuildHasher;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::application::error::AppError;
use crate::config::limits::{
    DEFAULT_GIT_RECENT_COMMIT_PRESET, DEFAULT_TOKEN_AUTO_DESELECT_THRESHOLD,
    INLINE_XML_DELTA_BODY_CAP_BYTES,
};
use crate::domain::{DirectoryTree, GitContextSnapshot, GitHistoryMode, NodeId, NodeKind};
use crate::git::GitAvailability;
use crate::output::{
    file_xml_wrapper_fragments, render_git_context_xml_for_mode, render_selected_file_xml,
    render_xml_structure_envelope,
};
use crate::security::{SecretScanner, populate_secret_hits};
use crate::state::{SavedGitMode, SavedWorkspaceState};
use crate::tokens::{TokenCounter, populate_token_counts};
use crate::tui::{GitContextSummary, GitUnavailableReason, MemoryProvenance, TuiAppState};

/// Populates `o200k_base` token counts and heuristic secret hits across `tree`.
///
/// # Errors
///
/// Returns [`AppError::Tokens`] if the embedded `o200k_base` tokenizer fails to initialize.
pub fn analyze_tree_contents<S: BuildHasher>(
    tree: &mut DirectoryTree,
    contents: &HashMap<NodeId, String, S>,
) -> Result<(), AppError> {
    populate_secret_hits(tree, contents, SecretScanner::global());
    let counter = TokenCounter::o200k().map_err(AppError::Tokens)?;
    populate_token_counts(
        tree,
        contents,
        DEFAULT_TOKEN_AUTO_DESELECT_THRESHOLD,
        counter,
    );
    Ok(())
}

pub(super) fn is_cancelled_flag(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::Acquire))
}

pub(super) fn compute_selected_xml_delta(
    counter: TokenCounter,
    rel_path: &str,
    body: &str,
    raw_tokens: usize,
) -> isize {
    if body.len() <= INLINE_XML_DELTA_BODY_CAP_BYTES {
        let mut buf = String::with_capacity(body.len().saturating_add(64));
        buf.push('\n');
        render_selected_file_xml(rel_path, body, &mut buf);
        if buf.ends_with('\n') {
            buf.pop();
        }
        let xml_tok = counter.count(&buf);
        return signed_diff(xml_tok, raw_tokens);
    }

    // Avoid re-tokenizing multi-megabyte bodies just to account for XML file tags.
    let wrapper_tok = count_wrapper_only_tokens(counter, rel_path);
    isize::try_from(wrapper_tok).unwrap_or(isize::MAX)
}

pub(super) fn count_xml_envelope_tokens(
    tree: &DirectoryTree,
    abs_root_path: Option<&str>,
) -> Result<usize, AppError> {
    let counter = TokenCounter::o200k().map_err(AppError::Tokens)?;
    let envelope = render_xml_structure_envelope(tree, abs_root_path);
    Ok(counter.count(&envelope))
}

pub(super) fn combine_xml_overhead_tokens(
    tree: &DirectoryTree,
    envelope_tokens: usize,
    xml_file_deltas: &HashMap<NodeId, isize>,
) -> Result<usize, AppError> {
    let counter = TokenCounter::o200k().map_err(AppError::Tokens)?;
    let mut net_delta: isize = 0;
    for (idx, node) in tree.nodes().iter().enumerate() {
        if let NodeKind::TextFile(file) = &node.kind
            && file.state.is_selected()
        {
            let delta = xml_file_deltas
                .get(&NodeId(idx))
                .copied()
                .unwrap_or_else(|| {
                    let w = if file.byte_len == 0 {
                        count_empty_tag_tokens(counter, &node.rel_path)
                    } else {
                        count_wrapper_only_tokens(counter, &node.rel_path)
                    };
                    isize::try_from(w).unwrap_or(0)
                });
            net_delta = net_delta.saturating_add(delta);
        }
    }

    let base = isize::try_from(envelope_tokens).unwrap_or(isize::MAX);
    Ok(usize::try_from(base.saturating_add(net_delta).max(0)).unwrap_or(0))
}

pub(super) fn build_git_context_summary(snap: &GitContextSnapshot) -> GitContextSummary {
    let (tokens_full, tokens_recent_50) = TokenCounter::o200k().map_or((0, 0), |counter| {
        let full_xml = render_git_context_xml_for_mode(snap, GitHistoryMode::Full);
        let full_tok = counter.count(&full_xml);
        let recent_tok = if snap.recent_commits.len() > DEFAULT_GIT_RECENT_COMMIT_PRESET {
            let recent_xml = render_git_context_xml_for_mode(snap, GitHistoryMode::Recent50);
            counter.count(&recent_xml)
        } else {
            full_tok
        };
        (full_tok, recent_tok)
    });

    GitContextSummary {
        branch: short_branch_name(&snap.branch),
        head_sha: snap.head_sha.clone(),
        commit_count: snap.recent_commits.len(),
        history_truncated: snap.history_truncated,
        tokens_full,
        tokens_recent_50,
    }
}

pub(super) fn saved_git_mode_from_state(
    saved: Option<&SavedWorkspaceState>,
) -> Option<GitHistoryMode> {
    saved
        .and_then(SavedWorkspaceState::effective_git_mode)
        .map(|m| match m {
            SavedGitMode::Recent50 => GitHistoryMode::Recent50,
            SavedGitMode::Off => GitHistoryMode::Off,
        })
}

pub(super) fn build_initial_tui_state(
    tree: DirectoryTree,
    git_avail: GitAvailability<&GitContextSnapshot>,
    saved: Option<&SavedWorkspaceState>,
) -> TuiAppState {
    let mut state = TuiAppState::new(tree, false);
    match git_avail {
        GitAvailability::Available(snap) => {
            let summary = build_git_context_summary(snap);
            state.attach_git_snapshot_data(snap.clone(), summary, saved_git_mode_from_state(saved));
        }
        GitAvailability::NotInstalled => {
            state.set_git_unavailable(GitUnavailableReason::NotInstalled);
        }
        GitAvailability::NotARepository => {
            state.set_git_unavailable(GitUnavailableReason::NotARepository);
        }
        GitAvailability::Unavailable { reason } => {
            state.set_git_unavailable(GitUnavailableReason::Unavailable(reason));
        }
    }

    let provenance = saved
        .filter(|prev| !prev.overrides.is_empty() || prev.effective_git_mode().is_some())
        .map_or(MemoryProvenance::FreshDefaults, |prev| {
            MemoryProvenance::Restored {
                overrides: prev.overrides.len(),
                git_mode_restored: prev.effective_git_mode().is_some(),
            }
        });
    state.set_memory_provenance(provenance);
    state
}

fn short_branch_name(raw_branch: &str) -> String {
    let no_prefix = raw_branch
        .strip_prefix("No commits yet on ")
        .unwrap_or(raw_branch);
    let base = no_prefix
        .split("...")
        .next()
        .unwrap_or(no_prefix)
        .split(" [")
        .next()
        .unwrap_or(no_prefix)
        .trim();
    if base.is_empty() {
        "HEAD".to_owned()
    } else {
        base.to_owned()
    }
}

fn count_empty_tag_tokens(counter: TokenCounter, rel_path: &str) -> usize {
    let mut buf = String::with_capacity(rel_path.len() + 32);
    buf.push('\n');
    render_selected_file_xml(rel_path, "", &mut buf);
    if buf.ends_with('\n') {
        buf.pop();
    }
    counter.count(&buf)
}

fn count_wrapper_only_tokens(counter: TokenCounter, rel_path: &str) -> usize {
    let (open, close) = file_xml_wrapper_fragments(rel_path);
    counter.count(&open) + counter.count(&close)
}

fn signed_diff(lhs: usize, rhs: usize) -> isize {
    if lhs >= rhs {
        isize::try_from(lhs - rhs).unwrap_or(isize::MAX)
    } else {
        -isize::try_from(rhs - lhs).unwrap_or(isize::MAX)
    }
}
