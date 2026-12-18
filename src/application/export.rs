//! Borrowed clipboard export and workspace delta persistence independent of TUI teardown.

use std::collections::HashMap;
use std::path::Path;

use crate::application::error::{AppError, RunOutcome};
use crate::domain::{DirectoryTree, GitContextSnapshot, GitHistoryMode, NodeId};
use crate::output::{ClipboardWriter, XmlRenderOptions, render_strict_xml_with_options};
use crate::scanner::hydrate_selected_contents;
use crate::state::{MemoryStore, SavedGitMode, SavedWorkspaceState, normalize_dir_for_hash};
use crate::tokens::TokenCounter;

pub(super) struct ExportRequest<'a> {
    pub(super) target_dir: &'a Path,
    pub(super) max_file_bytes: u64,
    pub(super) git_snapshot: Option<&'a GitContextSnapshot>,
    pub(super) git_mode: GitHistoryMode,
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
) -> Result<RunOutcome, AppError> {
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
    let _ = store.save(req.target_dir, &to_save);

    Ok(RunOutcome::Copied {
        files: counts.read_files,
        tokens: exact_tokens,
        xml_bytes: xml.len(),
    })
}
