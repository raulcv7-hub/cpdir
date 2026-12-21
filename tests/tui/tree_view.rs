//! Main tree rendering, color weight tiers, undo, folding, release guard, and narrow viewports.

use std::collections::HashMap;

use cpdir::application::{RunOutcome, WorkspaceSession};
use cpdir::domain::{
    DirectoryTree, GitHistoryMode, NaturalExclusion, NaturalSelection, TextFileData, TextFileState,
    format_token_count,
};
use cpdir::git::GitContextConfig;
use cpdir::output::{XmlRenderOptions, render_strict_xml, render_strict_xml_with_options};
use cpdir::scanner::ScanConfig;
use cpdir::state::MemoryStore;
use cpdir::tokens::TokenCounter;
use cpdir::tui::{AppExitAction, TuiAppState, TuiViewportAreas, handle_key_event};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Color, Modifier};

use crate::common::scan_helpers::{RecordingClipboard, scan_and_analyze};
use crate::common::tui_harness::{
    buffer_to_string, draw_and_dump, draw_screen_with_layout, find_substring_fg_in_rect,
    move_cursor_to, press_key, rect_to_string, release_key,
};
use crate::common::workspace::{WorkspaceBuilder, sample_png_bytes};
use crate::common::xml_validator::parse_strict_xml;

#[test]
fn tui_tree_workflow_verifies_colors_undo_folding_release_guard_and_final_xml() {
    let ws = WorkspaceBuilder::new();
    let row = "{\"id\":123,\"name\":\"alpha_beta\",\"active\":true},\n";
    ws.write_text(".gitignore", "ignored/\n");
    ws.write_text("src/main.rs", "fn main() { let ok = 1 < 2; }\r\n");
    ws.write_text("src/utils/helper.rs", "pub fn help() {}\n");
    ws.write_text("data/big_53k.json", &row.repeat(3_800));
    ws.write_text("ignored/secret.log", "ignored line\n");
    ws.write_bytes("assets/logo.png", &sample_png_bytes());
    ws.create_dir("empty_dir");
    ws.populate_files("node_modules/pkg", 15, "dep");

    let scan = scan_and_analyze(&ws);
    let mut state = TuiAppState::new(scan.tree, false);
    let mut layout = TuiViewportAreas::default();
    let mut terminal = Terminal::new(TestBackend::new(115, 28)).expect("test terminal");

    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    let initial = buffer_to_string(&terminal);
    assert!(initial.contains("Tokens:"));
    assert!(!initial.contains("700.0k"));
    assert!(!initial.contains("Git:"));
    assert!(initial.contains("[5] Git"));
    assert!(initial.contains("Not a Git repository"));
    assert!(!initial.contains("Path:"));
    assert!(initial.contains("Read: 3"));
    assert!(initial.contains("Excluded: 2"));
    assert!(initial.contains("Discarded: 2"));
    assert!(!rect_to_string(&terminal, layout.tree_body).contains("secret.log"));
    assert_eq!(
        find_substring_fg_in_rect(&terminal, "src/", layout.tree_body),
        Some(Color::Rgb(115, 200, 255))
    );
    assert_eq!(
        find_substring_fg_in_rect(&terminal, "main.rs", layout.tree_body),
        Some(Color::Rgb(85, 220, 125))
    );
    assert_eq!(
        find_substring_fg_in_rect(&terminal, "big_53k.json", layout.tree_body),
        Some(Color::Rgb(130, 46, 46))
    );
    assert_eq!(
        find_substring_fg_in_rect(&terminal, "logo.png", layout.tree_body),
        Some(Color::Rgb(110, 115, 125))
    );

    release_key(&mut state, KeyCode::Char(' '));
    assert_eq!(state.metrics().counts.read_files, 3);

    // Ctrl+Z reverses both mass toggles and folder toggles cleanly.
    press_key(&mut state, KeyCode::Char('a'));
    assert_eq!(state.metrics().counts.read_files, 0);
    handle_key_event(
        &mut state,
        KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
    );
    assert_eq!(state.metrics().counts.read_files, 3);

    move_cursor_to(&mut state, "src");
    press_key(&mut state, KeyCode::Char(' '));
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    let after_toggle = buffer_to_string(&terminal);
    assert!(after_toggle.contains("Read: 1"));
    assert_eq!(
        find_substring_fg_in_rect(&terminal, "main.rs", layout.tree_body),
        Some(Color::Rgb(42, 102, 60))
    );
    assert_eq!(
        find_substring_fg_in_rect(&terminal, "src/", layout.tree_body),
        Some(Color::Rgb(85, 125, 165))
    );

    press_key(&mut state, KeyCode::Char('f'));
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    assert!(!rect_to_string(&terminal, layout.tree_body).contains("helper.rs"));

    press_key(&mut state, KeyCode::Char('c'));
    assert_eq!(state.exit_action(), Some(AppExitAction::CopyToClipboard));

    let xml = render_strict_xml(&state.into_tree(), &scan.contents, None).expect("xml");
    let parsed = parse_strict_xml(&xml).expect("valid xml");
    let summary = parsed.context_summary.expect("context_summary");
    assert_eq!(summary.included_files, 1);
    assert_eq!(summary.unselected_files, 4);
    assert_eq!(summary.discarded_files, 1);
    assert_eq!(summary.pruned_dirs.as_deref(), Some("node_modules"));

    let dir_tree = parsed.directory_structure.expect("directory_structure");
    assert!(dir_tree.contains("src/utils/helper.rs [unselected: off]"));
    assert!(dir_tree.contains("assets/logo.png [binary]"));
    assert!(dir_tree.contains("data/big_53k.json [unselected: >50k]"));
    assert!(dir_tree.contains("empty_dir/"));
    assert!(dir_tree.contains("ignored/secret.log [unselected: .gitignore]"));
    let emitted: Vec<String> = parsed.files.into_iter().map(|f| f.path).collect();
    assert_eq!(emitted, vec![".gitignore"]);
}

#[test]
fn tui_cursor_row_removes_dim_and_toggle_fold_all_cycles_cleanly() {
    let ws = WorkspaceBuilder::new();
    ws.write_text("src/main.rs", "fn main() {}\n");
    ws.write_text("src/utils/helper.rs", "pub fn help() {}\n");

    let scan = scan_and_analyze(&ws);
    let mut state = TuiAppState::new(scan.tree, false);
    let mut layout = TuiViewportAreas::default();
    let mut terminal = Terminal::new(TestBackend::new(100, 22)).expect("test terminal");

    move_cursor_to(&mut state, "src");
    press_key(&mut state, KeyCode::Char(' '));
    move_cursor_to(&mut state, "src/main.rs");
    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);

    let cursor_row_y = u16::try_from(state.cursor() - state.scroll_offset()).expect("offset fits")
        + layout.tree_body.y
        + 1;
    let cursor_cell = terminal
        .backend()
        .buffer()
        .cell((20, cursor_row_y))
        .expect("cursor cell");
    assert!(!cursor_cell.modifier.contains(Modifier::DIM));

    handle_key_event(
        &mut state,
        KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
    );
    assert_eq!(state.metrics().counts.read_files, 2);
    assert!(!state.can_undo());

    press_key(&mut state, KeyCode::Char('F'));
    assert!(!state.tree().has_expanded_subdir());
    press_key(&mut state, KeyCode::Char('F'));
    assert!(state.tree().has_expanded_subdir());
}

#[test]
fn tui_xml_emits_escaped_root_path_without_path_toggle_chrome() {
    let mut tree = DirectoryTree::new("A&B");
    let main_id = tree
        .add_text_file(
            DirectoryTree::ROOT,
            "main.rs",
            TextFileData::counted(12, 4, 0, TextFileState::new(NaturalSelection::Included)),
        )
        .expect("main.rs");
    let contents = HashMap::from([(main_id, "fn main() {}\n".to_owned())]);

    let xml = render_strict_xml_with_options(
        &tree,
        &contents,
        XmlRenderOptions {
            git_context: None,
            git_mode: GitHistoryMode::Off,
            abs_root_path: Some(r"C:\Work\R&D <proj>\A&B"),
        },
    )
    .expect("xml");
    let parsed = parse_strict_xml(&xml).expect("valid xml");
    assert_eq!(
        parsed.context_summary.expect("summary").root_path,
        Some(r"C:\Work\R&D <proj>\A&B".to_owned())
    );
}

#[test]
fn tui_header_live_tokens_track_summary_structure_root_path_and_clipboard_payload() {
    let ws = WorkspaceBuilder::new();
    let state_ws = WorkspaceBuilder::new();
    ws.write_text(".gitignore", "logs/\n");
    ws.write_text("src/main.rs", "fn main() {\r\n    let ok = 1 < 2;\r\n}\r\n");
    ws.write_text("logs/ignored.log", "ignored log entry\n");
    ws.write_bytes("assets/logo.png", &sample_png_bytes());
    ws.create_dir("empty_dir");
    ws.populate_files("node_modules/pkg", 5, "dep");

    let store = MemoryStore::in_dir(state_ws.root());
    let (mut session, mut state) = WorkspaceSession::open(
        ws.root(),
        store,
        ScanConfig::default(),
        GitContextConfig::default(),
    )
    .expect("open workspace");

    let counter = TokenCounter::o200k().expect("o200k");
    let mut terminal = Terminal::new(TestBackend::new(115, 24)).expect("test terminal");
    let initial_tokens = state.total_effective_tokens();
    assert!(initial_tokens > state.metrics().counts.selected_tokens);
    assert!(
        draw_and_dump(&mut terminal, &mut state)
            .contains(&format!("Tokens: {}", format_token_count(initial_tokens)))
    );

    // Unselect all files: header must match the exact XML summary (with root_path) + envelope tokens.
    press_key(&mut state, KeyCode::Char('a'));
    session.refresh_xml_overhead(&mut state);
    assert_eq!(state.metrics().counts.read_files, 0);
    let empty_live = state.total_effective_tokens();
    let empty_xml = render_strict_xml_with_options(
        state.tree(),
        session.contents(),
        XmlRenderOptions {
            git_context: None,
            git_mode: GitHistoryMode::Off,
            abs_root_path: Some(session.display_abs_path()),
        },
    )
    .expect("empty xml");
    assert_eq!(empty_live, counter.count(&empty_xml));

    // Restore files and copy to clipboard.
    press_key(&mut state, KeyCode::Char('a'));
    session.refresh_xml_overhead(&mut state);
    let read_files = state.metrics().counts.read_files;
    let raw_selected = state.metrics().counts.selected_tokens;
    let pre_copy_live = state.total_effective_tokens();
    assert!(pre_copy_live > raw_selected);
    let header_screen = draw_and_dump(&mut terminal, &mut state);
    assert!(header_screen.contains(&format!("Tokens: {}", format_token_count(pre_copy_live))));

    state.request_copy();
    let clip = RecordingClipboard::default();
    let outcome = session.export_clipboard(&state, &clip).expect("export");
    let copied_xml = &clip.copied.borrow()[0];
    let actual_xml_tokens = counter.count(copied_xml);

    assert!(matches!(
        outcome,
        RunOutcome::Copied { tokens, .. } if tokens == actual_xml_tokens
    ));
    assert!(pre_copy_live.abs_diff(actual_xml_tokens) <= read_files + 2);
}

#[test]
fn tui_responsive_layout_pins_badges_on_narrow_terminals_and_scrolls() {
    let mut tree = DirectoryTree::new("monorepo");
    let mut parent = DirectoryTree::ROOT;
    for level in ["apps", "web", "src", "features", "billing", "adapters"] {
        parent = tree.add_dir(parent, level, true).expect("nested dir");
    }
    tree.add_text_file(
        parent,
        "extremely_long_enterprise_controller_café_🚀.tsx",
        TextFileData::counted(
            1_200,
            420,
            1,
            TextFileState::new(NaturalSelection::Excluded(NaturalExclusion::GitIgnore)),
        ),
    )
    .expect("long nested file");

    for idx in 0..16 {
        tree.add_text_file(
            DirectoryTree::ROOT,
            format!("item_{idx:02}.rs"),
            TextFileData::counted(
                200,
                50,
                usize::from(idx == 0),
                TextFileState::new(NaturalSelection::Included),
            ),
        )
        .expect("extra item");
    }

    let mut state = TuiAppState::new(tree, true);
    let mut terminal = Terminal::new(TestBackend::new(76, 18)).expect("narrow terminal");

    let screen = draw_and_dump(&mut terminal, &mut state);
    assert!(screen.contains("! Secrets: 1"));
    assert!(screen.contains("Git: ON"));
    assert!(screen.contains("[5] Git"));
    assert!(screen.contains("[Esc] Quit"));
    assert!(screen.contains("… (420) [.gitignore] [!]"));
    assert!(screen.contains("├─") || screen.contains("└─"));

    for _ in 0..10 {
        press_key(&mut state, KeyCode::Down);
        let _ = draw_and_dump(&mut terminal, &mut state);
    }
    assert!(state.scroll_offset() > 0);
    assert!(state.cursor() < state.visible_rows().len());

    // Ultra-narrow terminal (58 cols) triggers compact header badges without clipping status.
    let mut ultra_narrow = Terminal::new(TestBackend::new(58, 18)).expect("ultra narrow");
    let compact_screen = draw_and_dump(&mut ultra_narrow, &mut state);
    assert!(compact_screen.contains("Tok:"));
    assert!(compact_screen.contains("!Sec:1"));
    assert!(compact_screen.contains("G:ON"));
}
