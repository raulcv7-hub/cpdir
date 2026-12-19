//! End-to-end orchestration tests for `WorkspaceSession` without requiring a physical TTY.

use std::fs;

use cpdir::application::{AppError, RunOutcome, WorkspaceSession};
use cpdir::config::limits::DEFAULT_RESCAN_MAX_ENTRIES;
use cpdir::domain::{FileDiscardReason, GitHistoryMode, InspectorTab};
use cpdir::git::GitContextConfig;
use cpdir::output::ClipboardError;
use cpdir::scanner::{ContentHydrationError, ScanConfig, ScanError};
use cpdir::state::MemoryStore;
use cpdir::tokens::TokenCounter;
use cpdir::tui::{GitUnavailableReason, MemoryProvenance};

use crate::common::git_repo::GitRepoHarness;
use crate::common::scan_helpers::RecordingClipboard;
use crate::common::workspace::WorkspaceBuilder;
use crate::common::xml_validator::parse_strict_xml;

#[test]
fn workspace_session_open_reingest_export_and_memory_roundtrip() {
    let ws = WorkspaceBuilder::new();
    let state_ws = WorkspaceBuilder::new();
    ws.write_text(".gitignore", "ignored.log\n");
    ws.write_text("src/main.rs", "fn main() {}\n");
    ws.write_text("ignored.log", "ignored line\n");
    ws.write_text("vendor/dep.rs", "pub fn dep() {}\n");

    let git = GitRepoHarness::init(ws.root());
    git.commit_all("chore: initial", None);

    let store = MemoryStore::in_dir(state_ws.root());
    let (mut session, mut state) = WorkspaceSession::open(
        ws.root(),
        store.clone(),
        ScanConfig::default(),
        GitContextConfig::default(),
    )
    .expect("open workspace");

    assert_eq!(state.memory_provenance(), MemoryProvenance::FreshDefaults);
    assert!(state.has_git_context());
    assert!(state.git_context_tokens() > 0);
    assert!(state.xml_overhead_tokens() > 0);
    assert_eq!(state.metrics().counts.read_files, 2);

    state.open_inspector_tab(InspectorTab::Discarded);
    state.scroll_inspector(1);
    state.toggle_inspector_selection();
    assert!(session.reingest_pending(&mut state, DEFAULT_RESCAN_MAX_ENTRIES));
    assert!(
        state
            .tree()
            .nodes()
            .iter()
            .any(|n| n.rel_path == "vendor/dep.rs")
    );

    // Enable `ignored.log` (index 0) and `vendor/dep.rs` (index 2) inside Excluded.
    state.open_inspector_tab(InspectorTab::Unread);
    state.toggle_inspector_selection();
    state.scroll_inspector(2);
    state.toggle_inspector_selection();
    state.close_modal();

    state.toggle_git_context();
    state.request_copy();

    let clipboard = RecordingClipboard::default();
    let outcome = session
        .export_clipboard(&state, &clipboard)
        .expect("export succeeds");
    assert!(matches!(outcome, RunOutcome::Copied { files: 4, .. }));

    let copied = clipboard.copied.borrow();
    assert_eq!(copied.len(), 1);
    let parsed = parse_strict_xml(&copied[0]).expect("valid strict xml");
    assert!(!parsed.has_git_context);
    let expected_abs = session.display_abs_path().to_owned();
    assert!(!expected_abs.starts_with(r"\\?\"));
    assert_eq!(
        parsed.context_summary.expect("summary").root_path,
        Some(expected_abs.clone()),
        "root_path must always describe the workspace root location"
    );
    let paths: Vec<String> = parsed.files.into_iter().map(|f| f.path).collect();
    assert_eq!(
        paths,
        vec!["src/main.rs", "vendor/dep.rs", ".gitignore", "ignored.log"]
    );

    ws.write_text("src/added.rs", "pub fn added() {}\n");
    let (mut session2, mut state2) = WorkspaceSession::open(
        ws.root(),
        store,
        ScanConfig::default(),
        GitContextConfig::default(),
    )
    .expect("reopen workspace");
    assert_eq!(
        state2.memory_provenance(),
        MemoryProvenance::Restored {
            overrides: 2,
            git_mode_restored: true,
        }
    );
    assert!(!state2.include_git_context());
    assert!(
        state2
            .tree()
            .nodes()
            .iter()
            .any(|n| n.rel_path == "vendor/dep.rs"),
        "saved override inside pruned dir must trigger bounded auto-reingest"
    );
    assert_eq!(state2.metrics().counts.read_files, 5);

    state2.request_copy();
    let clip2 = RecordingClipboard::default();
    session2
        .export_clipboard(&state2, &clip2)
        .expect("export 2");
    let parsed2 = parse_strict_xml(&clip2.copied.borrow()[0]).expect("valid xml 2");
    assert_eq!(
        parsed2.context_summary.expect("summary 2").root_path,
        Some(expected_abs)
    );
}

#[test]
fn workspace_session_switches_git_history_full_50_off_with_live_tokens_and_persistence() {
    let ws = WorkspaceBuilder::new();
    let state_ws = WorkspaceBuilder::new();
    let git = GitRepoHarness::init(ws.root());
    ws.write_text("counter.txt", "0\n");

    for idx in 0..55 {
        ws.write_text("counter.txt", &format!("{idx}\n"));
        git.commit_all(&format!("chore: step {idx}"), None);
    }

    let store = MemoryStore::in_dir(state_ws.root());
    let (mut session, mut state) = WorkspaceSession::open(
        ws.root(),
        store.clone(),
        ScanConfig::default(),
        GitContextConfig::default(),
    )
    .expect("open workspace with 55 commits");

    assert_eq!(state.git_history_mode(), GitHistoryMode::Full);
    assert_eq!(state.git_summary().map(|s| s.commit_count), Some(55));
    let tok_full = state.total_effective_tokens();

    state.cycle_git_history_mode();
    assert_eq!(state.git_history_mode(), GitHistoryMode::Recent50);
    let tok_50 = state.total_effective_tokens();
    assert!(tok_50 < tok_full);

    state.request_copy();
    let clip50 = RecordingClipboard::default();
    session
        .export_clipboard(&state, &clip50)
        .expect("export 50");
    assert!(clip50.copied.borrow()[0].contains("<recent_commits count=\"50\">"));

    let (mut session2, mut state2) = WorkspaceSession::open(
        ws.root(),
        store.clone(),
        ScanConfig::default(),
        GitContextConfig::default(),
    )
    .expect("reopen with Recent50");
    assert_eq!(state2.git_history_mode(), GitHistoryMode::Recent50);
    assert_eq!(state2.total_effective_tokens(), tok_50);
    assert_eq!(
        state2.memory_provenance(),
        MemoryProvenance::Restored {
            overrides: 0,
            git_mode_restored: true,
        }
    );

    state2.cycle_git_history_mode();
    assert_eq!(state2.git_history_mode(), GitHistoryMode::Off);
    let tok_off = state2.total_effective_tokens();
    assert!(tok_off < tok_50);

    state2.request_copy();
    let clip_off = RecordingClipboard::default();
    session2
        .export_clipboard(&state2, &clip_off)
        .expect("export off");
    assert!(
        !parse_strict_xml(&clip_off.copied.borrow()[0])
            .expect("xml")
            .has_git_context
    );

    let (_session3, state3) = WorkspaceSession::open(
        ws.root(),
        store,
        ScanConfig::default(),
        GitContextConfig::default(),
    )
    .expect("reopen with Off");
    assert_eq!(state3.git_history_mode(), GitHistoryMode::Off);
}

#[test]
fn workspace_session_empty_selection_overhead_matches_clipboard_xml_exactly() {
    let ws = WorkspaceBuilder::new();
    let state_ws = WorkspaceBuilder::new();
    ws.write_text("src/main.rs", "fn main() {}\n");
    ws.create_dir("empty_dir");

    let store = MemoryStore::in_dir(state_ws.root());
    let (mut session, mut state) = WorkspaceSession::open(
        ws.root(),
        store,
        ScanConfig::default(),
        GitContextConfig::default(),
    )
    .expect("open workspace");

    assert_eq!(
        state.git_unavailable_reason(),
        Some(&GitUnavailableReason::NotARepository)
    );
    state.unselect_all();
    session.refresh_xml_overhead(&mut state);
    let live_empty = state.total_effective_tokens();

    state.request_copy();
    state.confirm_copy_anyway();
    let clip = RecordingClipboard::default();
    let outcome = session
        .export_clipboard(&state, &clip)
        .expect("export empty");
    let xml = &clip.copied.borrow()[0];
    let exact = TokenCounter::o200k().expect("o200k").count(xml);

    assert_eq!(live_empty, exact);
    assert_eq!(
        outcome,
        RunOutcome::Copied {
            files: 0,
            tokens: exact,
            xml_bytes: xml.len(),
        }
    );
}

#[test]
fn workspace_session_cancel_and_hydration_failure_leave_clipboard_untouched() {
    let ws = WorkspaceBuilder::new();
    let state_ws = WorkspaceBuilder::new();
    let large_ignored = "ignored line payload\n".repeat(4_000);
    ws.write_text(".gitignore", "logs/\n");
    ws.write_text("src/main.rs", "fn main() {}\n");
    ws.write_text("logs/big.log", &large_ignored);

    let store = MemoryStore::in_dir(state_ws.root());
    let (mut session, mut state) = WorkspaceSession::open(
        ws.root(),
        store.clone(),
        ScanConfig::default(),
        GitContextConfig::default(),
    )
    .expect("open workspace");

    state.cancel_exit();
    let clipboard = RecordingClipboard::default();
    assert_eq!(
        session
            .export_clipboard(&state, &clipboard)
            .expect("cancel ok"),
        RunOutcome::Cancelled
    );
    assert_eq!(clipboard.copied.borrow().len(), 0);
    assert!(!store.state_file_path(ws.root()).exists());

    let (mut session2, mut state2) = WorkspaceSession::open(
        ws.root(),
        store,
        ScanConfig::default(),
        GitContextConfig::default(),
    )
    .expect("reopen workspace");
    assert_eq!(session2.contents().len(), 2);

    fs::remove_file(ws.root().join("logs/big.log")).expect("remove big.log");
    state2.open_inspector_tab(InspectorTab::Unread);
    state2.toggle_inspector_selection();
    state2.close_modal();
    state2.request_copy();

    let err = session2
        .export_clipboard(&state2, &clipboard)
        .expect_err("missing released file must fail hydration");
    assert_eq!(
        err,
        AppError::ContentHydration(ContentHydrationError::FileUnavailable {
            rel_path: "logs/big.log".to_owned(),
            reason: FileDiscardReason::Unreadable,
        })
    );
    assert_eq!(clipboard.copied.borrow().len(), 0);
}

#[test]
fn workspace_session_surfaces_non_directory_deleted_reingest_and_clipboard_errors() {
    let ws = WorkspaceBuilder::new();
    let state_ws = WorkspaceBuilder::new();
    let plain = ws.write_text("not_a_dir.txt", "hello");
    let store = MemoryStore::in_dir(state_ws.root());

    let err = WorkspaceSession::open(
        &plain,
        store.clone(),
        ScanConfig::default(),
        GitContextConfig::default(),
    )
    .expect_err("must reject file target");
    assert!(matches!(err, AppError::Scan(ScanError::NotADirectory(_))));

    ws.write_text("app.rs", "fn app() {}\n");
    ws.write_text("vendor/dep.rs", "pub fn dep() {}\n");
    let (mut session, mut state) = WorkspaceSession::open(
        ws.root(),
        store.clone(),
        ScanConfig::default(),
        GitContextConfig::default(),
    )
    .expect("open ws");

    state.open_inspector_tab(InspectorTab::Discarded);
    state.toggle_inspector_selection();
    fs::remove_dir_all(ws.root().join("vendor")).expect("delete vendor before reingest");
    assert!(session.reingest_pending(&mut state, DEFAULT_RESCAN_MAX_ENTRIES));
    let note = state
        .inspector()
        .and_then(|ins| ins.status_note())
        .expect("status note on deleted pruned dir");
    assert!(note.starts_with("Failed to load vendor/:"));

    state.close_modal();
    state.request_copy();

    let failing_clip = RecordingClipboard {
        fail_with: Some(ClipboardError::WriteFailed("locked".to_owned())),
        ..RecordingClipboard::default()
    };
    let clip_err = session
        .export_clipboard(&state, &failing_clip)
        .expect_err("clipboard error surfaces");
    assert_eq!(
        clip_err,
        AppError::Clipboard(ClipboardError::WriteFailed("locked".to_owned()))
    );
    assert!(!store.state_file_path(ws.root()).exists());
}
