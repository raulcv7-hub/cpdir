//! Purple secret cues, Git token accounting, loading view, help, copy summary, and copy errors.

use cpdir::domain::{
    DirectoryTree, NaturalExclusion, NaturalSelection, SecretFinding, SecretRuleKind, TextFileData,
    TextFileState,
};
use cpdir::tui::{
    AppExitAction, CopyReport, LoadingPhase, LoadingProgress, MemorySaveStatus, TuiAppState,
    TuiViewportAreas, UiMode, WorkspacePane, handle_key_event, render_loading_view,
};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers, ModifierKeyCode};
use ratatui::style::Color;

use crate::common::tui_harness::{
    buffer_to_string, click_left, draw_and_dump, draw_screen_with_layout,
    find_substring_fg_in_rect, move_cursor_to, press_key,
};

#[test]
fn tui_secret_warnings_inspector_tab_git_tokens_and_exclude_action() {
    let mut tree = DirectoryTree::new("sec_repo");
    tree.add_text_file(
        DirectoryTree::ROOT,
        "main.rs",
        TextFileData::counted(800, 400, 0, TextFileState::new(NaturalSelection::Included)),
    )
    .expect("main.rs");
    let env_id = tree
        .add_text_file(
            DirectoryTree::ROOT,
            ".env",
            TextFileData::counted(
                120,
                50,
                1,
                TextFileState::new(NaturalSelection::Excluded(NaturalExclusion::GitIgnore)),
            ),
        )
        .expect(".env");
    tree.set_secret_findings(
        env_id,
        vec![SecretFinding {
            line: 4,
            rule: SecretRuleKind::AwsAccessKey,
        }],
    );

    let mut state = TuiAppState::new(tree.clone(), true);
    state.set_git_context_tokens(1_400);
    let mut layout = TuiViewportAreas::default();
    let mut terminal = Terminal::new(TestBackend::new(115, 24)).expect("test terminal");

    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    let initial = buffer_to_string(&terminal);
    assert!(initial.contains("Tokens: 1.8k"));
    assert!(initial.contains("Git: ON (+1.4k)"));
    assert!(initial.contains("[5] Git"));
    assert!(initial.contains("[!]"));
    assert!(!initial.contains("! Secrets:"));
    assert_eq!(
        find_substring_fg_in_rect(&terminal, ".env", layout.tree_body),
        Some(Color::Rgb(115, 72, 145))
    );

    press_key(&mut state, KeyCode::Char('5'));
    press_key(&mut state, KeyCode::Char(' '));
    let after_git_off = draw_and_dump(&mut terminal, &mut state);
    assert!(!state.include_git_context());
    assert!(after_git_off.contains("Tokens: 400"));
    assert!(after_git_off.contains("Git: OFF"));

    press_key(&mut state, KeyCode::Char('4'));
    let sec_tab = draw_and_dump(&mut terminal, &mut state);
    assert!(sec_tab.contains("Secrets (1)"));
    assert!(sec_tab.contains("[AwsAccessKey] .env:4"));

    press_key(&mut state, KeyCode::Char(' '));
    assert_eq!(state.metrics().counts.active_secret_files, 1);
    press_key(&mut state, KeyCode::Esc);

    press_key(&mut state, KeyCode::Char('c'));
    assert_eq!(
        state.mode(),
        UiMode::ConfirmSecrets {
            active_secret_files: 1
        }
    );
    let modal = draw_and_dump(&mut terminal, &mut state);
    assert!(modal.contains("- .env (1 hit(s)) - line 4 [AwsAccessKey]"));
    assert!(modal.contains("[x] Exclude flagged"));

    // Unbound keys inside ConfirmSecrets must NOT silently confirm copy.
    press_key(&mut state, KeyCode::Char('y'));
    assert_eq!(state.exit_action(), None);
    assert_eq!(
        state.mode(),
        UiMode::ConfirmSecrets {
            active_secret_files: 1
        }
    );

    press_key(&mut state, KeyCode::Char('x'));
    assert_eq!(
        state.mode(),
        UiMode::Workspace {
            focused: WorkspacePane::Tree,
        }
    );
    assert_eq!(state.metrics().counts.active_secret_files, 0);

    let mut guarded = TuiAppState::new(tree, true);
    move_cursor_to(&mut guarded, ".env");
    press_key(&mut guarded, KeyCode::Char(' '));
    draw_screen_with_layout(&mut terminal, &mut guarded, &mut layout);
    assert_eq!(
        find_substring_fg_in_rect(&terminal, ".env", layout.tree_body),
        Some(Color::Rgb(205, 130, 255))
    );
    press_key(&mut guarded, KeyCode::Char('c'));
    press_key(&mut guarded, KeyCode::Enter);
    assert_eq!(guarded.exit_action(), Some(AppExitAction::CopyToClipboard));
}

#[test]
fn tui_copy_success_ignores_release_repeat_modifiers_and_copy_error_preserves_state() {
    let mut tree = DirectoryTree::new("workspace");
    tree.add_text_file(
        DirectoryTree::ROOT,
        "main.rs",
        TextFileData::counted(200, 100, 0, TextFileState::new(NaturalSelection::Included)),
    )
    .expect("main.rs");

    let mut state = TuiAppState::new(tree, true);
    let mut terminal = Terminal::new(TestBackend::new(100, 24)).expect("test terminal");
    let mut layout = TuiViewportAreas::default();

    state.show_copy_success(CopyReport {
        files: 4,
        excluded_files: 2,
        discarded_items: 1,
        total_tokens: 12_500,
        file_tokens: 10_000,
        git_tokens: 1_500,
        xml_tokens: 1_000,
        xml_bytes: 51_200,
        git_label: Some("main (Full)".to_owned()),
        active_secret_files: 1,
        top_files: vec![("src/parser.rs".to_owned(), 6_200)],
        memory_status: MemorySaveStatus::Saved,
    });
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    let screen = buffer_to_string(&terminal);
    assert!(screen.contains("Copied to Clipboard"));
    assert!(screen.contains("4 copied  (2 excluded, 1 discarded)"));
    assert!(screen.contains("12.5k total  (files 10.0k | xml 1.0k | git 1.5k)"));
    assert!(screen.contains("50.0 KB"));
    assert!(screen.contains("main (Full)"));
    assert!(screen.contains("src/parser.rs (6.2k)"));
    assert!(screen.contains("Press any key or click anywhere to exit."));

    let mut release = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
    release.kind = KeyEventKind::Release;
    handle_key_event(&mut state, release);
    let mut repeat = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
    repeat.kind = KeyEventKind::Repeat;
    handle_key_event(&mut state, repeat);
    handle_key_event(
        &mut state,
        KeyEvent::new(
            KeyCode::Modifier(ModifierKeyCode::LeftShift),
            KeyModifiers::SHIFT,
        ),
    );
    assert_eq!(state.exit_action(), None);
    assert_eq!(state.mode(), UiMode::CopySuccess);

    press_key(&mut state, KeyCode::Char('a'));
    assert_eq!(state.exit_action(), Some(AppExitAction::Dismissed));

    // Left click also dismisses CopySuccess, while CopyError preserves selection on retry/return.
    let mut err_state = TuiAppState::new(state.clone().into_tree(), true);
    err_state.show_copy_success(state.copy_report().expect("report").clone());
    assert!(click_left(&mut err_state, &layout, 10, 10));
    assert_eq!(err_state.exit_action(), Some(AppExitAction::Dismissed));

    err_state.show_copy_error("clipboard locked");
    let err_screen = draw_and_dump(&mut terminal, &mut err_state);
    assert!(err_screen.contains("Copy Failed"));
    assert!(err_screen.contains("clipboard locked"));
    assert!(err_screen.contains("Your selection was preserved."));
    press_key(&mut err_state, KeyCode::Enter);
    assert_eq!(
        err_state.exit_action(),
        Some(AppExitAction::CopyToClipboard)
    );
    assert_eq!(err_state.metrics().counts.read_files, 1);

    err_state.show_copy_error("clipboard locked");
    press_key(&mut err_state, KeyCode::Esc);
    assert_eq!(
        err_state.mode(),
        UiMode::Workspace {
            focused: WorkspacePane::Tree,
        }
    );
    assert_eq!(err_state.metrics().counts.read_files, 1);
}

#[test]
fn tui_help_modal_fold_toggle_loading_view_and_empty_copy_guard() {
    let mut tree = DirectoryTree::new("workspace");
    let sub = tree.add_dir(DirectoryTree::ROOT, "sub", true).expect("sub");
    tree.add_text_file(
        sub,
        "lib.rs",
        TextFileData::counted(100, 40, 0, TextFileState::new(NaturalSelection::Included)),
    )
    .expect("lib.rs");

    let mut state = TuiAppState::new(tree, false);
    let mut terminal = Terminal::new(TestBackend::new(100, 24)).expect("test terminal");

    press_key(&mut state, KeyCode::Char('?'));
    assert_eq!(state.mode(), UiMode::Help);
    let help = draw_and_dump(&mut terminal, &mut state);
    assert!(help.contains("Help - Press Esc, ?, or click to close"));
    assert!(help.contains("f / F"));
    assert!(help.contains("Secret[!]"));

    press_key(&mut state, KeyCode::Esc);
    assert_eq!(
        state.mode(),
        UiMode::Workspace {
            focused: WorkspacePane::Tree,
        }
    );

    press_key(&mut state, KeyCode::Char('F'));
    assert_eq!(state.visible_rows().len(), 2);
    press_key(&mut state, KeyCode::Char('F'));
    assert_eq!(state.visible_rows().len(), 3);
    press_key(&mut state, KeyCode::End);
    assert_eq!(state.cursor(), 2);
    press_key(&mut state, KeyCode::Home);
    assert_eq!(state.cursor(), 0);

    press_key(&mut state, KeyCode::Char('a'));
    assert_eq!(state.metrics().counts.read_files, 0);
    press_key(&mut state, KeyCode::Char('c'));
    assert_eq!(state.mode(), UiMode::ConfirmEmptyCopy);
    assert!(draw_and_dump(&mut terminal, &mut state).contains("0 files are selected"));

    press_key(&mut state, KeyCode::Esc);
    assert_eq!(
        state.mode(),
        UiMode::Workspace {
            focused: WorkspacePane::Tree,
        }
    );
    assert_eq!(state.exit_action(), None);

    press_key(&mut state, KeyCode::Char('c'));
    press_key(&mut state, KeyCode::Enter);
    assert_eq!(state.exit_action(), Some(AppExitAction::CopyToClipboard));

    let mut prog = LoadingProgress::new("vulkan_engine");
    prog.phase = LoadingPhase::Analyzing;
    prog.dirs_scanned = 120;
    prog.pruned_dirs = 8;
    prog.candidate_files = 450;
    prog.analyzed_files = 225;
    prog.discarded_files = 90;
    prog.selected_tokens = 38_400;
    terminal
        .draw(|frame| render_loading_view(frame, frame.area(), &prog))
        .expect("draw loading view");
    let loading_screen = buffer_to_string(&terminal);
    assert!(loading_screen.contains("vulkan_engine"));
    assert!(loading_screen.contains("225/450 analyzed"));
    assert!(loading_screen.contains("38.4k selected"));
    assert!(loading_screen.contains("Cancel startup"));
}
