//! Property-based fuzzing of `TuiAppState`, `Ctrl+Z`, pruned mounts, mouse, and rendering.

use std::collections::HashMap;

use cpdir::domain::{
    DirectoryTree, FileDiscardReason, GitCommitEntry, GitContextSnapshot, NaturalExclusion,
    NaturalSelection, NodeId, PrunedDirReason, SecretFinding, SecretRuleKind, TextFileData,
    TextFileState,
};
use cpdir::output::render_strict_xml;
use cpdir::tui::{
    AppExitAction, GitContextSummary, TuiAppState, TuiViewportAreas, handle_key_event,
    handle_mouse_event,
};
use proptest::prelude::*;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};

use crate::common::tui_harness::draw_screen_with_layout;
use crate::common::xml_validator::parse_strict_xml;

#[derive(Debug, Clone)]
enum FuzzNode {
    Dir(bool),
    Text(NaturalSelection, usize, bool),
    Discarded,
}

#[derive(Debug, Clone, Copy)]
enum FuzzEvent {
    Key(KeyCode),
    CtrlZ,
    Wheel(bool),
    Click(u16, u16),
}

fn node_strategy() -> impl Strategy<Value = (usize, FuzzNode)> {
    let nat = prop_oneof![
        3 => Just(NaturalSelection::Included),
        1 => Just(NaturalSelection::Excluded(NaturalExclusion::DotIgnore)),
        1 => Just(NaturalSelection::Excluded(NaturalExclusion::GitIgnore)),
        1 => Just(NaturalSelection::Excluded(NaturalExclusion::ExceedsTokenThreshold)),
        1 => Just(NaturalSelection::Excluded(NaturalExclusion::Pruned)),
    ];
    let node = prop_oneof![
        2 => any::<bool>().prop_map(FuzzNode::Dir),
        5 => (nat, 10usize..=60_000usize, any::<bool>())
            .prop_map(|(n, t, sec)| FuzzNode::Text(n, t, sec)),
        1 => Just(FuzzNode::Discarded),
    ];
    (any::<usize>(), node)
}

fn ui_event_strategy() -> impl Strategy<Value = FuzzEvent> {
    let key = prop_oneof![
        Just(KeyCode::Up),
        Just(KeyCode::Down),
        Just(KeyCode::Left),
        Just(KeyCode::Right),
        Just(KeyCode::Home),
        Just(KeyCode::End),
        Just(KeyCode::PageUp),
        Just(KeyCode::PageDown),
        Just(KeyCode::Tab),
        Just(KeyCode::BackTab),
        Just(KeyCode::Char(' ')),
        Just(KeyCode::Char('a')),
        Just(KeyCode::Char('c')),
        Just(KeyCode::Char('f')),
        Just(KeyCode::Char('F')),
        Just(KeyCode::Char('1')),
        Just(KeyCode::Char('2')),
        Just(KeyCode::Char('3')),
        Just(KeyCode::Char('4')),
        Just(KeyCode::Char('5')),
        Just(KeyCode::Char('?')),
        Just(KeyCode::Char('x')),
        Just(KeyCode::Enter),
        Just(KeyCode::Esc),
    ];
    prop_oneof![
        6 => key.prop_map(FuzzEvent::Key),
        2 => Just(FuzzEvent::CtrlZ),
        2 => any::<bool>().prop_map(FuzzEvent::Wheel),
        3 => (0u16..180u16, 0u16..50u16).prop_map(|(c, r)| FuzzEvent::Click(c, r)),
    ]
}

fn build_tree_and_contents(
    specs: &[(usize, FuzzNode)],
    pruned_count: usize,
) -> (DirectoryTree, HashMap<NodeId, String>) {
    let mut tree = DirectoryTree::new("fuzz_repo");
    let mut dir_ids = vec![DirectoryTree::ROOT];
    let mut contents = HashMap::new();

    for (idx, (parent_slot, kind)) in specs.iter().enumerate() {
        let parent = dir_ids[parent_slot % dir_ids.len()];
        match *kind {
            FuzzNode::Dir(expanded) => {
                let d = tree
                    .add_dir(parent, format!("dir_{idx}"), expanded)
                    .expect("dir");
                dir_ids.push(d);
            }
            FuzzNode::Text(nat, tokens, has_sec) => {
                let id = tree
                    .add_text_file(
                        parent,
                        format!("f_{idx}.rs"),
                        TextFileData::counted(
                            16,
                            tokens,
                            usize::from(has_sec),
                            TextFileState::new(nat),
                        ),
                    )
                    .expect("text");
                if has_sec {
                    tree.set_secret_findings(
                        id,
                        vec![SecretFinding {
                            line: 1,
                            rule: SecretRuleKind::AwsAccessKey,
                        }],
                    );
                }
                contents.insert(id, format!("// file {idx} <ok>\r\n"));
            }
            FuzzNode::Discarded => {
                tree.add_discarded_file(
                    parent,
                    format!("bin_{idx}.png"),
                    FileDiscardReason::Binary,
                )
                .expect("discarded");
            }
        }
    }
    for idx in 0..pruned_count {
        let name = if idx == 0 {
            ".git".to_owned()
        } else {
            format!("vendor_{idx}")
        };
        tree.record_pruned_dir(name, PrunedDirReason::DependencyOrVcs);
    }
    (tree, contents)
}

fn attach_synthetic_git(state: &mut TuiAppState) {
    let commits: Vec<GitCommitEntry> = (0..65)
        .map(|i| GitCommitEntry {
            short_hash: format!("a{i:05}"),
            subject: format!("commit {i}"),
            body: None,
        })
        .collect();
    let snap = GitContextSnapshot {
        branch: "main".to_owned(),
        head_sha: Some("a00000".to_owned()),
        branches: Vec::new(),
        working_tree_lines: vec![" M src/lib.rs".to_owned()],
        working_diff_numstat: Vec::new(),
        recent_commits: commits,
        history_truncated: false,
        recent_tags: Vec::new(),
        hotspots: Vec::new(),
    };
    let summary = GitContextSummary {
        branch: "main".to_owned(),
        head_sha: Some("a00000".to_owned()),
        commit_count: 65,
        history_truncated: false,
        tokens_full: 1_900,
        tokens_recent_50: 1_400,
    };
    state.attach_git_snapshot_data(snap, summary, None);
}

fn fulfill_pending_pruned_mount(state: &mut TuiAppState, contents: &mut HashMap<NodeId, String>) {
    let Some(rel_path) = state.take_pending_reingest() else {
        return;
    };
    let mut sub = DirectoryTree::new(&rel_path);
    let fid = sub
        .add_text_file(
            DirectoryTree::ROOT,
            "config",
            TextFileData::counted(
                10,
                4,
                0,
                TextFileState::new(NaturalSelection::Excluded(NaturalExclusion::Pruned)),
            ),
        )
        .expect("sub text");
    sub.add_discarded_file(DirectoryTree::ROOT, "blob.bin", FileDiscardReason::Binary)
        .expect("sub bin");
    if let Some(outcome) = state.apply_reingested_dir(&rel_path, sub, false)
        && let Some(&(_, mapped_id)) = outcome.id_map.iter().find(|&&(old, _)| old == fid)
    {
        contents.insert(mapped_id, "[core]\n".to_owned());
    }
}

fn assert_tui_invariants(state: &TuiAppState) -> Result<(), TestCaseError> {
    prop_assert!(!state.visible_rows().is_empty());
    prop_assert!(state.cursor() < state.visible_rows().len());
    prop_assert!(state.scroll_offset() <= state.cursor());
    prop_assert_eq!(state.metrics(), &state.tree().compute_metrics());
    prop_assert!(
        state.metrics().counts.active_secret_files <= state.metrics().counts.total_secret_files
    );
    Ok(())
}

fn run_fuzz_sequence(
    specs: &[(usize, FuzzNode)],
    pruned_count: usize,
    has_git: bool,
    viewport: (u16, u16),
    events: &[FuzzEvent],
) -> Result<(), TestCaseError> {
    let (tree, mut contents) = build_tree_and_contents(specs, pruned_count);
    let mut state = TuiAppState::new(tree, has_git);
    if has_git {
        attach_synthetic_git(&mut state);
    }
    let mut layout = TuiViewportAreas::default();
    let mut terminal =
        Terminal::new(TestBackend::new(viewport.0, viewport.1)).expect("test backend");

    draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
    assert_tui_invariants(&state)?;

    for &ev in events {
        match ev {
            FuzzEvent::Key(code) => {
                handle_key_event(&mut state, KeyEvent::new(code, KeyModifiers::NONE));
            }
            FuzzEvent::CtrlZ => {
                handle_key_event(
                    &mut state,
                    KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
                );
            }
            FuzzEvent::Wheel(down) => {
                let kind = if down {
                    MouseEventKind::ScrollDown
                } else {
                    MouseEventKind::ScrollUp
                };
                let _ = handle_mouse_event(
                    &mut state,
                    &layout,
                    MouseEvent {
                        kind,
                        column: 4,
                        row: 4,
                        modifiers: KeyModifiers::NONE,
                    },
                );
            }
            FuzzEvent::Click(c, r) => {
                let _ = handle_mouse_event(
                    &mut state,
                    &layout,
                    MouseEvent {
                        kind: MouseEventKind::Down(MouseButton::Left),
                        column: c % viewport.0,
                        row: r % viewport.1,
                        modifiers: KeyModifiers::NONE,
                    },
                );
            }
        }
        fulfill_pending_pruned_mount(&mut state, &mut contents);
        draw_screen_with_layout(&mut terminal, &mut state, &mut layout);
        assert_tui_invariants(&state)?;

        if let Some(exit) = state.exit_action() {
            if exit == AppExitAction::CopyToClipboard {
                let expected = state.metrics().counts.read_files;
                let xml = render_strict_xml(state.tree(), &contents, None).expect("xml");
                let parsed = parse_strict_xml(&xml).map_err(TestCaseError::fail)?;
                prop_assert_eq!(parsed.files.len(), expected);
            }
            break;
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn random_key_and_mouse_sequences_across_viewports_never_panic_or_corrupt_invariants(
        specs in prop::collection::vec(node_strategy(), 0..30),
        pruned_count in 0usize..4,
        has_git in any::<bool>(),
        viewport in prop_oneof![
            Just((30u16, 10u16)),
            Just((65u16, 16u16)),
            Just((94u16, 24u16)),
            Just((95u16, 24u16)),
            Just((120u16, 32u16)),
            Just((160u16, 40u16)),
        ],
        events in prop::collection::vec(ui_event_strategy(), 150..200),
    ) {
        run_fuzz_sequence(&specs, pruned_count, has_git, viewport, &events)?;
    }
}
