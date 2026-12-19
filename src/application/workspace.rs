//! Injectable workspace session coordinating scan, git, memory persistence, hydration, and copy.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::application::analyze::{
    analyze_tree_contents, build_git_context_summary, build_initial_tui_state,
    compute_xml_overhead_tokens, saved_git_mode_from_state,
};
use crate::application::error::{AppError, RunOutcome};
use crate::application::export::{ExportRequest, export_tree_to_clipboard};
use crate::application::ingest::{StreamingIngestOutput, scan_and_ingest_streaming};
use crate::application::reingest::{
    apply_reingested_contents, auto_load_saved_lazy_dirs, auto_reingest_saved_pruned_dirs,
    ingest_selected_uncounted,
};
use crate::config::limits::INLINE_CONTENT_CACHE_BYTES;
use crate::domain::{GitContextSnapshot, GitHistoryMode, NodeId};
use crate::git::{GitAvailability, GitContextConfig, extract_git_context_status};
use crate::output::ClipboardWriter;
use crate::scanner::{
    ScanConfig, ScanError, release_large_unselected_contents, rescan_pruned_dir,
    scan_lazy_ignored_dir,
};
use crate::state::{MemoryStore, resolve_display_abs_path};
use crate::tokens::TokenCounter;
use crate::tui::{AppExitAction, CopyReport, GitUnavailableReason, LoadingProgress, TuiAppState};

/// Imperative session owning loaded file buffers, Git metadata, and persistence adapters.
#[derive(Debug)]
pub struct WorkspaceSession {
    target_dir: PathBuf,
    display_abs_path: String,
    contents: HashMap<NodeId, String>,
    xml_file_deltas: HashMap<NodeId, isize>,
    git_snapshot: Option<GitContextSnapshot>,
    saved_git_mode: Option<GitHistoryMode>,
    scan_config: ScanConfig,
    store: MemoryStore,
}

impl WorkspaceSession {
    /// Scans `target_dir`, extracts scoped Git context concurrently, and initializes [`TuiAppState`].
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Scan`] if `target_dir` is unreadable or [`AppError::Tokens`] if
    /// offline tokenization fails.
    pub fn open(
        target_dir: &Path,
        store: MemoryStore,
        scan_config: ScanConfig,
        git_config: GitContextConfig,
    ) -> Result<(Self, TuiAppState), AppError> {
        if !target_dir.is_dir() {
            return Err(AppError::Scan(ScanError::NotADirectory(
                target_dir.to_path_buf(),
            )));
        }

        let mut dummy_progress = LoadingProgress::new("");
        let (ingest_res, git_avail) = std::thread::scope(|scope| {
            let git_handle = scope.spawn(|| extract_git_context_status(target_dir, &git_config));
            let ingest_res = scan_and_ingest_streaming(
                target_dir,
                &scan_config,
                None,
                &mut dummy_progress,
                &mut |_| {},
            );
            let git_avail = git_handle.join().unwrap_or(GitAvailability::NotARepository);
            (ingest_res, git_avail)
        });
        let loaded = ingest_res?;
        Ok(Self::from_loaded_avail(
            target_dir,
            store,
            scan_config,
            loaded,
            git_avail,
        ))
    }

    pub(super) fn from_loaded_avail(
        target_dir: &Path,
        store: MemoryStore,
        scan_config: ScanConfig,
        mut loaded: StreamingIngestOutput,
        git_avail: GitAvailability<GitContextSnapshot>,
    ) -> (Self, TuiAppState) {
        let saved = store.load_lenient(target_dir);
        if let Some(prev) = &saved {
            auto_reingest_saved_pruned_dirs(
                target_dir,
                &scan_config,
                &prev.overrides,
                &mut loaded.tree,
                &mut loaded.contents,
                &mut loaded.xml_file_deltas,
            );
            auto_load_saved_lazy_dirs(target_dir, &scan_config, &prev.overrides, &mut loaded.tree);
            loaded.tree.apply_overrides(&prev.overrides);
            let _ = ingest_selected_uncounted(
                target_dir,
                scan_config.max_file_bytes,
                &mut loaded.tree,
                &mut loaded.contents,
                &mut loaded.xml_file_deltas,
            );
            let _ = release_large_unselected_contents(
                &loaded.tree,
                &mut loaded.contents,
                INLINE_CONTENT_CACHE_BYTES,
            );
        }

        let git_ref = match &git_avail {
            GitAvailability::Available(snap) => GitAvailability::Available(snap),
            GitAvailability::NotInstalled => GitAvailability::NotInstalled,
            GitAvailability::NotARepository => GitAvailability::NotARepository,
            GitAvailability::Unavailable { reason } => GitAvailability::Unavailable {
                reason: reason.clone(),
            },
        };
        let mut state = build_initial_tui_state(loaded.tree, git_ref, saved.as_ref());
        let saved_git_mode = saved_git_mode_from_state(saved.as_ref());
        let session = Self {
            target_dir: target_dir.to_path_buf(),
            display_abs_path: resolve_display_abs_path(target_dir),
            contents: loaded.contents,
            xml_file_deltas: loaded.xml_file_deltas,
            git_snapshot: git_avail.into_option(),
            saved_git_mode,
            scan_config,
            store,
        };
        session.refresh_xml_overhead(&mut state);
        (session, state)
    }

    /// Attaches background-resolved Git availability diagnostics or metadata onto `state`.
    pub fn attach_git_availability(
        &mut self,
        state: &mut TuiAppState,
        git_avail: GitAvailability<GitContextSnapshot>,
    ) {
        match git_avail {
            GitAvailability::Available(snap) => {
                let summary = build_git_context_summary(&snap);
                state.attach_git_snapshot_data(snap.clone(), summary, self.saved_git_mode);
                self.git_snapshot = Some(snap);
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
    }

    /// Attaches background-resolved Git metadata onto an active session and [`TuiAppState`].
    pub fn attach_git_snapshot(
        &mut self,
        state: &mut TuiAppState,
        git_snapshot: Option<GitContextSnapshot>,
    ) {
        let avail = match git_snapshot {
            Some(snap) => GitAvailability::Available(snap),
            None => GitAvailability::NotARepository,
        };
        self.attach_git_availability(state, avail);
    }

    /// Recomputes XML summary, directory structure, and file-tag token overhead for `state`.
    pub fn refresh_xml_overhead(&self, state: &mut TuiAppState) {
        if let Ok(tokens) = compute_xml_overhead_tokens(
            state.tree(),
            Some(self.display_abs_path.as_str()),
            &self.xml_file_deltas,
        ) {
            state.set_xml_overhead_tokens(tokens);
        }
    }

    /// Returns the normalized absolute workspace path emitted in `<context_summary>`.
    #[must_use]
    pub fn display_abs_path(&self) -> &str {
        &self.display_abs_path
    }

    /// Returns an immutable reference to currently cached file contents.
    #[must_use]
    pub const fn contents(&self) -> &HashMap<NodeId, String> {
        &self.contents
    }

    /// Returns the extracted Git context snapshot if the directory is inside a repository.
    #[must_use]
    pub const fn git_snapshot(&self) -> Option<&GitContextSnapshot> {
        self.git_snapshot.as_ref()
    }

    /// Executes any pending pruned-directory re-scan, lazy folder load, or on-demand file
    /// ingestion requested by the UI, returning `true` when any work ran.
    pub fn process_pending_work(&mut self, state: &mut TuiAppState, max_entries: usize) -> bool {
        let mut did_work = self.reingest_pending(state, max_entries);

        if let Some(req) = state.take_pending_lazy_dir() {
            did_work = true;
            match scan_lazy_ignored_dir(
                &self.target_dir,
                &req.rel_path,
                &self.scan_config,
                max_entries,
                false,
            ) {
                Ok(sub) => {
                    let _ = state.apply_lazy_dir_children(
                        req.node_id,
                        &req.rel_path,
                        sub.tree,
                        sub.truncated,
                        req.select_after_load,
                    );
                }
                Err(err) => {
                    state.set_inspector_status(format!("Failed to scan {}/: {err}", req.rel_path));
                }
            }
        }

        if state.has_uncounted_selected_files() {
            did_work = true;
            let warn = ingest_selected_uncounted(
                &self.target_dir,
                self.scan_config.max_file_bytes,
                state.tree_mut(),
                &mut self.contents,
                &mut self.xml_file_deltas,
            );
            state.sync_after_tree_hydration();
            if let Some(msg) = warn {
                state.set_inspector_status(msg);
            }
            self.refresh_xml_overhead(state);
        }

        did_work
    }

    /// Executes any pending pruned-directory re-scan requested by the panel view.
    pub fn reingest_pending(&mut self, state: &mut TuiAppState, max_entries: usize) -> bool {
        let Some(rel_path) = state.take_pending_reingest() else {
            return false;
        };

        let mut sub =
            match rescan_pruned_dir(&self.target_dir, &rel_path, &self.scan_config, max_entries) {
                Ok(res) => res,
                Err(err) => {
                    state.set_inspector_status(format!("Failed to load {rel_path}/: {err}"));
                    return true;
                }
            };

        if let Err(err) = analyze_tree_contents(&mut sub.tree, &sub.contents) {
            state.set_inspector_status(format!("Failed to analyze {rel_path}/: {err}"));
            return true;
        }

        let counter = TokenCounter::o200k().ok();
        if let Some(outcome) = state.apply_reingested_dir(&rel_path, sub.tree, sub.truncated) {
            apply_reingested_contents(
                state.tree(),
                &outcome,
                &mut sub.contents,
                &mut self.contents,
                &mut self.xml_file_deltas,
                counter,
            );
            let _ = release_large_unselected_contents(
                state.tree(),
                &mut self.contents,
                INLINE_CONTENT_CACHE_BYTES,
            );
            self.refresh_xml_overhead(state);
        }
        true
    }

    /// Hydrates selected files, copies strict XML to `clipboard`, persists deltas, and returns
    /// both the CLI outcome and detailed post-copy statistics report.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::ContentHydration`], [`AppError::Xml`], or [`AppError::Clipboard`] if
    /// hydration, serialization, or clipboard access fails.
    pub fn export_clipboard_with_report(
        &mut self,
        state: &TuiAppState,
        clipboard: &dyn ClipboardWriter,
    ) -> Result<(RunOutcome, CopyReport), AppError> {
        let git_label = state
            .git_summary()
            .map(|summary| match state.git_history_mode() {
                GitHistoryMode::Full => format!("{} (Full)", summary.branch),
                GitHistoryMode::Recent50 => format!("{} (50)", summary.branch),
                GitHistoryMode::Off => "OFF".to_owned(),
            });
        let req = ExportRequest {
            target_dir: &self.target_dir,
            max_file_bytes: self.scan_config.max_file_bytes,
            git_snapshot: self.git_snapshot.as_ref(),
            git_mode: state.git_history_mode(),
            git_tokens: state.git_context_tokens(),
            git_label,
            has_git: state.has_git_context(),
            abs_root_path: Some(self.display_abs_path.as_str()),
            fallback_tokens: state.total_effective_tokens(),
        };
        export_tree_to_clipboard(
            &req,
            state.tree(),
            &mut self.contents,
            &self.store,
            clipboard,
        )
    }

    /// Hydrates selected files, renders strict XML, copies to `clipboard`, and persists deltas.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::ContentHydration`], [`AppError::Xml`], or [`AppError::Clipboard`] if
    /// hydration, serialization, or clipboard access fails.
    pub fn export_clipboard(
        &mut self,
        state: &TuiAppState,
        clipboard: &dyn ClipboardWriter,
    ) -> Result<RunOutcome, AppError> {
        if !matches!(state.exit_action(), Some(AppExitAction::CopyToClipboard)) {
            return Ok(RunOutcome::Cancelled);
        }
        self.export_clipboard_with_report(state, clipboard)
            .map(|(outcome, _)| outcome)
    }
}
