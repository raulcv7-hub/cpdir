//! Scale and pathology tests ensuring ignored subtrees do zero eager file reads or BPE work.

use cpdir::application::{RunOutcome, WorkspaceSession};
use cpdir::config::limits::DEFAULT_RESCAN_MAX_ENTRIES;
use cpdir::domain::{DirLoadState, NaturalExclusion, NodeKind};
use cpdir::git::GitContextConfig;
use cpdir::scanner::ScanConfig;
use cpdir::state::MemoryStore;
use ratatui::crossterm::event::KeyCode;

use crate::common::scan_helpers::RecordingClipboard;
use crate::common::tui_harness::{move_cursor_to, press_key};
use crate::common::workspace::WorkspaceBuilder;
use crate::common::xml_validator::parse_strict_xml;

#[test]
fn massive_ignored_workspace_skips_eager_reads_and_expands_outputs_lazily() {
    let ws = WorkspaceBuilder::new();
    let state_ws = WorkspaceBuilder::new();
    ws.write_text(".gitignore", "outputs/\nsmall_ign/\n");
    ws.write_text(".repomixignore", ".work/\n");
    ws.write_text("src/main.rs", "pub fn main() {}\n");

    // Populate invalid UTF-8 / secret-like payloads inside ignored dirs; none may be scanned eagerly.
    ws.write_bytes("small_ign/corrupt.log", &[0xFF, 0xFE, 0x80]);
    ws.populate_files("small_ign", 40, "log");
    for batch in 0..8 {
        ws.populate_files(&format!("outputs/batch_{batch}"), 260, "artifact");
    }
    ws.populate_files(".work/cache", 400, "tmp");

    let store = MemoryStore::in_dir(state_ws.root());
    let (mut session, mut state) = WorkspaceSession::open(
        ws.root(),
        store.clone(),
        ScanConfig::default(),
        GitContextConfig::default(),
    )
    .expect("open massive ignored workspace");

    // Only `.gitignore`, `.repomixignore`, and `src/main.rs` were read and tokenized on startup.
    assert_eq!(state.metrics().counts.read_files, 3);
    assert_eq!(session.contents().len(), 3);
    assert!(
        state
            .tree()
            .nodes()
            .iter()
            .filter_map(|n| match &n.kind {
                NodeKind::TextFile(f) if !f.state.is_selected() => Some(f),
                _ => None,
            })
            .all(|f| !f.tokens.is_counted() && f.secret_hits == 0)
    );

    let outputs_dir = state
        .tree()
        .nodes()
        .iter()
        .find(|n| n.rel_path == "outputs")
        .expect("outputs stays visible in tree");
    assert!(matches!(
        &outputs_dir.kind,
        NodeKind::Directory(d) if d.load_state == DirLoadState::LazyIgnored(NaturalExclusion::GitIgnore)
    ));
    let work_dir = state
        .tree()
        .nodes()
        .iter()
        .find(|n| n.rel_path == ".work")
        .expect(".work stays visible in tree");
    assert!(matches!(
        &work_dir.kind,
        NodeKind::Directory(d)
            if d.load_state == DirLoadState::LazyIgnored(NaturalExclusion::RepomixIgnore)
    ));

    // Expanding `outputs/` with `f` loads immediate children without reading or selecting files.
    move_cursor_to(&mut state, "outputs");
    press_key(&mut state, KeyCode::Char('f'));
    assert!(session.process_pending_work(&mut state, DEFAULT_RESCAN_MAX_ENTRIES));
    assert_eq!(state.metrics().counts.read_files, 3);
    assert_eq!(session.contents().len(), 3);

    // Expanding one batch and selecting one single artifact hydrates ONLY that artifact.
    move_cursor_to(&mut state, "outputs/batch_0");
    press_key(&mut state, KeyCode::Char('f'));
    assert!(session.process_pending_work(&mut state, DEFAULT_RESCAN_MAX_ENTRIES));
    assert_eq!(session.contents().len(), 3);

    let tokens_before = state.total_effective_tokens();
    move_cursor_to(&mut state, "outputs/batch_0/artifact_0.js");
    press_key(&mut state, KeyCode::Char(' '));
    assert!(session.process_pending_work(&mut state, DEFAULT_RESCAN_MAX_ENTRIES));
    assert_eq!(state.metrics().counts.read_files, 4);
    assert_eq!(session.contents().len(), 4);
    assert!(state.total_effective_tokens() > tokens_before);

    state.request_copy();
    let clip = RecordingClipboard::default();
    let outcome = session
        .export_clipboard(&state, &clip)
        .expect("export with lazy file");
    assert!(matches!(outcome, RunOutcome::Copied { files: 4, .. }));
    let parsed = parse_strict_xml(&clip.copied.borrow()[0]).expect("valid xml");
    assert!(
        parsed
            .files
            .iter()
            .any(|f| f.path == "outputs/batch_0/artifact_0.js")
    );

    // Reopening from memory auto-expands saved lazy ancestors and counts only saved selection.
    let (session2, state2) = WorkspaceSession::open(
        ws.root(),
        store,
        ScanConfig::default(),
        GitContextConfig::default(),
    )
    .expect("reopen with saved lazy override");
    assert_eq!(state2.metrics().counts.read_files, 4);
    assert_eq!(session2.contents().len(), 4);
}
