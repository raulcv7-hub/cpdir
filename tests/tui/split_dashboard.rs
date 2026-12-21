//! Split dashboard layout, empty states, dynamic expansion, summary card, and narrow fallback.

use cpdir::domain::{
    DirectoryTree, GitCommitEntry, GitContextSnapshot, GitHistoryMode, NaturalSelection,
    TextFileData, TextFileState,
};
use cpdir::tui::{
    AppExitAction, GitContextSummary, GitUnavailableReason, MemoryProvenance, TuiAppState,
    TuiViewportAreas, UiMode, WorkspacePane,
};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode;

use crate::common::tui_harness::{buffer_to_string, draw_screen_with_layout, press_key};

fn sample_clean_tree() -> DirectoryTree {
    let mut tree = DirectoryTree::new("demo");
    let src = tree.add_dir(DirectoryTree::ROOT, "src", true).expect("src");
    tree.add_text_file(
        src,
        "lib.rs",
        TextFileData::counted(
            400,
            1_500,
            0,
            TextFileState::new(NaturalSelection::Included),
        ),
    )
    .expect("lib.rs");
    tree.add_text_file(
        DirectoryTree::ROOT,
        "Cargo.toml",
        TextFileData::counted(120, 300, 0, TextFileState::new(NaturalSelection::Included)),
    )
    .expect("Cargo.toml");
    tree
}

#[test]
fn split_dashboard_renders_all_five_panels_empty_states_summary_and_memory_provenance() {
    let mut state = TuiAppState::new(sample_clean_tree(), false);
    state.set_xml_overhead_tokens(400);
    let mut layout = TuiViewportAreas::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 30)).expect("terminal");

    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    let screen = buffer_to_string(&terminal);
    assert!(layout.is_split);
    assert!(screen.contains("[1] Tree"));
    assert!(screen.contains("[2] Excluded (0)"));
    assert!(screen.contains("No excluded files"));
    assert!(screen.contains("[3] Discarded (0)"));
    assert!(screen.contains("No discarded files"));
    assert!(screen.contains("[4] Secrets (0)"));
    assert!(screen.contains("✓ No secrets detected"));
    assert!(screen.contains("[5] Git"));
    assert!(screen.contains("Not a Git repository"));
    assert!(screen.contains("Summary"));
    assert!(screen.contains("Top:    src/ 1.5k · Cargo.toml 300"));
    assert!(screen.contains("Tokens: files 1.8k | xml 400 | git 0"));
    assert!(screen.contains("Memory: clean defaults (0 overrides saved)"));

    state.set_memory_provenance(MemoryProvenance::Restored {
        overrides: 2,
        git_mode_restored: false,
    });
    state.set_git_unavailable(GitUnavailableReason::NotInstalled);
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    let updated = buffer_to_string(&terminal);
    assert!(updated.contains("restored (2 saved override(s))"));
    assert!(updated.contains("git not installed (check PATH)"));
}

#[test]
fn split_dashboard_expands_focused_right_pane_steps_back_esc_and_slices_git_recent50() {
    let mut state = TuiAppState::new(sample_clean_tree(), true);
    let commits: Vec<GitCommitEntry> = (0..60)
        .map(|i| GitCommitEntry {
            short_hash: format!("c{i:05}"),
            subject: format!("commit_{i:02}"),
            body: None,
        })
        .collect();
    let snap = GitContextSnapshot {
        branch: "main".to_owned(),
        head_sha: Some("c00000".to_owned()),
        branches: Vec::new(),
        working_tree_lines: Vec::new(),
        working_diff_numstat: Vec::new(),
        recent_commits: commits,
        history_truncated: false,
        recent_tags: Vec::new(),
        hotspots: Vec::new(),
    };
    let summary = GitContextSummary {
        branch: "main".to_owned(),
        head_sha: Some("c00000".to_owned()),
        commit_count: 60,
        history_truncated: false,
        tokens_full: 3_000,
        tokens_recent_50: 2_100,
    };
    state.attach_git_snapshot_data(snap, summary, None);

    let mut layout = TuiViewportAreas::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 90)).expect("tall terminal");

    press_key(&mut state, KeyCode::Char('2'));
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    assert!(layout.pane_rects[1].height > layout.pane_rects[2].height);

    press_key(&mut state, KeyCode::Char('3'));
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    assert!(layout.pane_rects[2].height > layout.pane_rects[1].height);

    press_key(&mut state, KeyCode::Char('4'));
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    assert!(layout.pane_rects[3].height > layout.pane_rects[1].height);

    press_key(&mut state, KeyCode::Char('5'));
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    assert!(layout.pane_rects[4].height > layout.pane_rects[1].height);
    let full_screen = buffer_to_string(&terminal);
    assert!(full_screen.contains("commit_00"));
    assert!(full_screen.contains("commit_59"));

    // Recent50 slices the displayed commit list to 50 entries.
    press_key(&mut state, KeyCode::Right);
    assert_eq!(state.git_history_mode(), GitHistoryMode::Recent50);
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    let recent_screen = buffer_to_string(&terminal);
    assert!(recent_screen.contains("commit_00"));
    assert!(recent_screen.contains("commit_49"));
    assert!(!recent_screen.contains("commit_50"));

    // Off hides commit preview and shows omission notice.
    press_key(&mut state, KeyCode::Right);
    assert_eq!(state.git_history_mode(), GitHistoryMode::Off);
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    let off_screen = buffer_to_string(&terminal);
    assert!(off_screen.contains("<git_context> omitted on copy"));
    assert!(!off_screen.contains("commit_00"));

    // Esc steps back cleanly: Help overlay -> Git pane -> Tree pane -> exit.
    press_key(&mut state, KeyCode::Char('?'));
    assert_eq!(state.mode(), UiMode::Help);
    press_key(&mut state, KeyCode::Esc);
    assert_eq!(
        state.mode(),
        UiMode::Workspace {
            focused: WorkspacePane::Git,
        }
    );
    press_key(&mut state, KeyCode::Esc);
    assert_eq!(
        state.mode(),
        UiMode::Workspace {
            focused: WorkspacePane::Tree,
        }
    );
    assert_eq!(state.exit_action(), None);
    press_key(&mut state, KeyCode::Esc);
    assert_eq!(state.exit_action(), Some(AppExitAction::Cancelled));
}

#[test]
fn layout_switches_between_split_and_narrow_at_exact_95x24_boundary() {
    let mut state = TuiAppState::new(sample_clean_tree(), false);
    let mut layout = TuiViewportAreas::default();

    let mut at_split = Terminal::new(TestBackend::new(95, 24)).expect("95x24");
    draw_screen_with_layout(&mut at_split, &mut state, &mut layout);
    assert!(layout.is_split);

    let mut narrow_w = Terminal::new(TestBackend::new(94, 24)).expect("94x24");
    draw_screen_with_layout(&mut narrow_w, &mut state, &mut layout);
    assert!(!layout.is_split);
    assert!(buffer_to_string(&narrow_w).contains("[1] Tree | [2]"));

    let mut narrow_h = Terminal::new(TestBackend::new(95, 23)).expect("95x23");
    draw_screen_with_layout(&mut narrow_h, &mut state, &mut layout);
    assert!(!layout.is_split);
    assert!(buffer_to_string(&narrow_h).contains("[1] Tree | [2]"));

    let mut tiny = Terminal::new(TestBackend::new(30, 10)).expect("30x10");
    draw_screen_with_layout(&mut tiny, &mut state, &mut layout);
    assert!(!layout.is_split);
}
