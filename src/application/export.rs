//! Borrowed clipboard export, report assembly, and workspace delta persistence.

use std::collections::HashMap;
use std::path::Path;

use crate::application::error::{AppError, RunOutcome};
use crate::domain::{DirectoryTree, GitContextSnapshot, GitHistoryMode, NodeId, NodeKind};
use crate::output::{ClipboardWriter, XmlRenderOptions, render_strict_xml_with_options};
use crate::scanner::hydrate_selected_contents;
use crate::state::{MemoryStore, SavedGitMode, SavedWorkspaceState, normalize_dir_for_hash};
use crate::tokens::TokenCounter;
use crate::tui::{CopyReport, MemorySaveStatus};

const MAX_REPORT_TOP_FILES: usize = 3;

pub(super) struct ExportRequest<'a> {
    pub(super) target_dir: &'a Path,
    pub(super) max_file_bytes: u64,
    pub(super) git_snapshot: Option<&'a GitContextSnapshot>,
    pub(super) git_mode: GitHistoryMode,
    pub(super) git_tokens: usize,
    pub(super) git_label: Option<String>,
    pub(super) has_git: bool,
    pub(super) abs_root_path: Option<&'a str>,
    pub(super) fallback_tokens: usize,
}

pub(super) fn export_tree_to_clipboard(
    req: &ExportRequest<'_>,
    tree: &DirectoryTree,
    contents: &mut HashMap<NodeId, String>,
    store: &MemoryStore,
    clipboard: &dyn ClipboardWriter,
) -> Result<(RunOutcome, CopyReport), AppError> {
    hydrate_selected_contents(req.target_dir, tree, contents, req.max_file_bytes)
        .map_err(AppError::ContentHydration)?;

    let active_git = if req.git_mode == GitHistoryMode::Off {
        None
    } else {
        req.git_snapshot
    };
    let counts = tree.compute_metrics().counts;
    let xml = render_strict_xml_with_options(
        tree,
        contents,
        XmlRenderOptions {
            git_context: active_git,
            git_mode: req.git_mode,
            abs_root_path: req.abs_root_path,
        },
    )
    .map_err(AppError::Xml)?;
    clipboard.copy_text(&xml).map_err(AppError::Clipboard)?;

    let exact_tokens = TokenCounter::o200k().map_or(req.fallback_tokens, |c| c.count(&xml));
    let (git_enabled, saved_mode) = if req.has_git {
        match req.git_mode {
            GitHistoryMode::Full => (None, None),
            GitHistoryMode::Recent50 => (None, Some(SavedGitMode::Recent50)),
            GitHistoryMode::Off => (Some(false), Some(SavedGitMode::Off)),
        }
    } else {
        (None, None)
    };
    let to_save = SavedWorkspaceState::new(
        normalize_dir_for_hash(req.target_dir),
        tree.collect_overrides(),
        git_enabled,
    )
    .with_git_history_mode(saved_mode);

    // Best-effort persistence: never fail clipboard confirmation over AppData I/O.
    let memory_status = match store.save(req.target_dir, &to_save) {
        Ok(()) if to_save.is_default_empty() => MemorySaveStatus::DefaultClean,
        Ok(()) => MemorySaveStatus::Saved,
        Err(err) => MemorySaveStatus::Failed(err.to_string()),
    };

    let active_git_tokens = if req.git_mode == GitHistoryMode::Off {
        0
    } else {
        req.git_tokens
    };
    let xml_tokens = exact_tokens
        .saturating_sub(counts.selected_tokens)
        .saturating_sub(active_git_tokens);

    let report = CopyReport {
        files: counts.read_files,
        excluded_files: counts.unread_files,
        discarded_items: counts.discarded_items,
        total_tokens: exact_tokens,
        file_tokens: counts.selected_tokens,
        git_tokens: active_git_tokens,
        xml_tokens,
        xml_bytes: xml.len(),
        git_label: req.git_label.clone(),
        active_secret_files: counts.active_secret_files,
        top_files: collect_top_selected_files(tree),
        memory_status,
    };

    Ok((
        RunOutcome::Copied {
            files: counts.read_files,
            tokens: exact_tokens,
            xml_bytes: xml.len(),
        },
        report,
    ))
}

fn collect_top_selected_files(tree: &DirectoryTree) -> Vec<(String, usize)> {
    let mut files: Vec<(String, usize)> = tree
        .nodes()
        .iter()
        .filter_map(|node| match &node.kind {
            NodeKind::TextFile(f) if f.state.is_selected() => {
                let tok = f.tokens.get_or_zero();
                (tok > 0).then(|| (node.rel_path.clone(), tok))
            }
            _ => None,
        })
        .collect();
    files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    files.truncate(MAX_REPORT_TOP_FILES);
    files
}
