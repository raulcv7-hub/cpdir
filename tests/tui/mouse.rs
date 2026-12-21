//! Mouse-only operation across tree, header chips, footer commands, panes, Git, and dialogs.

use cpdir::domain::{
    DirectoryTree, GitHistoryMode, InspectorTab, NaturalExclusion, NaturalSelection, NodeKind,
    TextFileData, TextFileState,
};
use cpdir::tui::{
    AppExitAction, GitContextSummary, TuiAppState, TuiViewportAreas, UiMode, WorkspacePane,
    handle_mouse_event,
};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyModifiers, MouseEvent, MouseEventKind};

use crate::common::scan_helpers::scan_and_analyze;
use crate::common::tui_harness::{
    buffer_to_string, click_left, draw_screen_with_layout, press_key,
};
use crate::common::workspace::WorkspaceBuilder;

fn find_label_pos(terminal: &Terminal<TestBackend>, needle: &str) -> (u16, u16) {
    let dump = buffer_to_string(terminal);
    for (row_idx, line) in dump.lines().enumerate() {
        if let Some(byte_idx) = line.find(needle) {
            let col = u16::try_from(line[..byte_idx].chars().count()).expect("col fits u16");
            let row = u16::try_from(row_idx).expect("row fits u16");
            return (col + 1, row);
        }
    }
    panic!("label {needle:?} not found in buffer:\n{dump}");
}

#[test]
fn tui_mouse_wheel_and_tree_click_navigation() {
    let ws = WorkspaceBuilder::new();
    ws.write_text("src/main.rs", "fn main() {}\n");
    ws.write_text("src/lib.rs", "pub fn lib() {}\n");
    ws.write_text("docs/readme.md", "# readme\n");

    let scan = scan_and_analyze(&ws);
    let mut state = TuiAppState::new(scan.tree, false);
    let mut layout = TuiViewportAreas::default();
    let mut terminal = Terminal::new(TestBackend::new(100, 24)).expect("test terminal");

    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    assert_eq!(state.cursor(), 0);
    assert_eq!(state.metrics().counts.read_files, 3);

    let changed = handle_mouse_event(
        &mut state,
        &layout,
        MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: 10,
            row: 5,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert!(changed);
    assert_eq!(state.cursor(), 2);

    let target_row_y = layout.tree_body.y + 2;
    assert!(click_left(&mut state, &layout, 15, target_row_y));
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    assert_eq!(state.cursor(), 1);
    assert_eq!(state.metrics().counts.read_files, 2);

    let fold_col = layout.tree_body.x + 5;
    let dir_row_y = layout.tree_body.y + 2;
    assert!(click_left(&mut state, &layout, fold_col, dir_row_y));
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    assert_eq!(state.visible_rows().len(), 5);

    assert!(click_left(&mut state, &layout, fold_col, dir_row_y));
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    assert_eq!(state.visible_rows().len(), 6);
}

#[test]
fn tui_mouse_split_pane_and_row_clicks() {
    let ws = WorkspaceBuilder::new();
    ws.write_text("src/main.rs", "fn main() {}\n");
    ws.write_text("src/lib.rs", "pub fn lib() {}\n");
    ws.write_text("docs/readme.md", "# readme\n");

    let scan = scan_and_analyze(&ws);
    let mut state = TuiAppState::new(scan.tree, false);
    let mut layout = TuiViewportAreas::default();
    let mut terminal = Terminal::new(TestBackend::new(100, 24)).expect("test terminal");

    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    assert!(layout.is_split);

    let docs_row_y = layout.tree_body.y + 2;
    assert!(click_left(&mut state, &layout, 15, docs_row_y));
    assert_eq!(state.metrics().counts.read_files, 2);

    press_key(&mut state, KeyCode::Char('2'));
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    assert_eq!(
        state.mode(),
        UiMode::Workspace {
            focused: WorkspacePane::Excluded,
        }
    );

    let disc_rect = layout.inspector_tab_rect(InspectorTab::Discarded);
    assert!(click_left(
        &mut state,
        &layout,
        disc_rect.x + 1,
        disc_rect.y
    ));
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    assert_eq!(
        state.mode(),
        UiMode::Workspace {
            focused: WorkspacePane::Discarded,
        }
    );

    // Clicking the read-only Summary card below [5] Git keeps focus unchanged.
    assert!(!click_left(&mut state, &layout, 90, 20));
    assert_eq!(
        state.mode(),
        UiMode::Workspace {
            focused: WorkspacePane::Discarded,
        }
    );

    let unread_rect = layout.inspector_tab_rect(InspectorTab::Unread);
    assert!(click_left(
        &mut state,
        &layout,
        unread_rect.x + 1,
        unread_rect.y
    ));
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);

    let body = layout.panel_bodies[0];
    assert!(click_left(&mut state, &layout, body.x + 2, body.y));
    assert_eq!(state.metrics().counts.read_files, 3);
}

#[test]
fn tui_mouse_only_drives_header_chips_git_pills_footer_undo_and_confirm_dialog() {
    let mut tree = DirectoryTree::new("mouse_repo");
    tree.add_text_file(
        DirectoryTree::ROOT,
        "main.rs",
        TextFileData::counted(20, 10, 0, TextFileState::new(NaturalSelection::Included)),
    )
    .expect("main.rs");

    let mut state = TuiAppState::new(tree, true);
    state.attach_git_summary(
        GitContextSummary {
            branch: "main".to_owned(),
            head_sha: Some("abc1234".to_owned()),
            commit_count: 80,
            history_truncated: false,
            tokens_full: 2_000,
            tokens_recent_50: 1_200,
        },
        None,
    );

    let mut layout = TuiViewportAreas::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 24)).expect("wide terminal");
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);

    // Click Git header chip to focus [5] Git and switch mode pills with mouse.
    let (gx, gy) = find_label_pos(&terminal, "Git: ON");
    assert!(click_left(&mut state, &layout, gx, gy));
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    assert_eq!(
        state.mode(),
        UiMode::Workspace {
            focused: WorkspacePane::Git,
        }
    );

    let (pill_col, pill_row) = find_label_pos(&terminal, "50 (+1.2k)");
    assert!(click_left(&mut state, &layout, pill_col, pill_row));
    assert_eq!(state.git_history_mode(), GitHistoryMode::Recent50);
    assert_eq!(state.git_context_tokens(), 1_200);
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);

    // Click `[1] Tree` pane title, toggle All off via keybar, then Undo via `[Ctrl+Z] Undo`.
    let (tx, ty) = find_label_pos(&terminal, "[1] Tree");
    assert!(click_left(&mut state, &layout, tx, ty));
    assert_eq!(
        state.mode(),
        UiMode::Workspace {
            focused: WorkspacePane::Tree,
        }
    );
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);

    let (ax, ay) = find_label_pos(&terminal, "[a] All");
    assert!(click_left(&mut state, &layout, ax, ay));
    assert_eq!(state.metrics().counts.read_files, 0);
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);

    // Clicking `[c] Copy` with 0 selected opens Empty Selection dialog; click Cancel, then Undo.
    let (cx, cy) = find_label_pos(&terminal, "[c] Copy");
    assert!(click_left(&mut state, &layout, cx, cy));
    assert_eq!(state.mode(), UiMode::ConfirmEmptyCopy);
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);

    let (nx, ny) = find_label_pos(&terminal, "Return to tree");
    assert!(click_left(&mut state, &layout, nx, ny));
    assert_eq!(
        state.mode(),
        UiMode::Workspace {
            focused: WorkspacePane::Tree,
        }
    );
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);

    let (ux, uy) = find_label_pos(&terminal, "[Ctrl+Z] Undo");
    assert!(click_left(&mut state, &layout, ux, uy));
    assert_eq!(state.metrics().counts.read_files, 1);
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);

    assert!(click_left(&mut state, &layout, cx, cy));
    assert_eq!(state.exit_action(), Some(AppExitAction::CopyToClipboard));
}

#[test]
fn tui_mouse_inspector_tall_viewport_scroll_click_targets_exact_row() {
    let mut tree = DirectoryTree::new("tall_ws");
    for idx in 0..35 {
        tree.add_text_file(
            DirectoryTree::ROOT,
            format!("ign_{idx:02}.log"),
            TextFileData::counted(
                30,
                10,
                0,
                TextFileState::new(NaturalSelection::Excluded(NaturalExclusion::GitIgnore)),
            ),
        )
        .expect("add ignored file");
    }

    let mut state = TuiAppState::new(tree, false);
    let mut layout = TuiViewportAreas::default();
    let mut terminal = Terminal::new(TestBackend::new(100, 36)).expect("tall test terminal");

    press_key(&mut state, KeyCode::Char('2'));
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    press_key(&mut state, KeyCode::End);
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);

    let body = layout.inspector_body;
    assert!(usize::from(body.height) > 14);

    let expected_top_idx = state
        .panel_state(InspectorTab::Unread)
        .expect("unread panel")
        .scroll();
    assert!(expected_top_idx > 0);

    assert!(click_left(&mut state, &layout, body.x + 2, body.y));

    let expected_name = format!("ign_{expected_top_idx:02}.log");
    let selected_names: Vec<&str> = state
        .tree()
        .nodes()
        .iter()
        .filter_map(|n| match &n.kind {
            NodeKind::TextFile(f) if f.state.is_selected() => Some(n.rel_path.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(selected_names, vec![expected_name.as_str()]);
}
