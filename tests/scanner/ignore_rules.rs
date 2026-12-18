//! Multi-level `.ignore` / `.repomixignore` > `.gitignore` precedence, source-context pruning, and large-ignore caps.

use std::collections::BTreeMap;
use std::path::Path;

use cpdir::domain::{
    DirLoadState, InspectorEntryKind, InspectorTab, NaturalExclusion, NodeKind, PrunedDirReason,
    UnselectedReason,
};
use cpdir::output::render_strict_xml;
use cpdir::scanner::walker::resolve_root_name;
use cpdir::scanner::{
    DEFAULT_RESCAN_MAX_ENTRIES, ScanConfig, rescan_pruned_dir, scan_directory,
    scan_lazy_ignored_dir,
};

use crate::common::workspace::{WorkspaceBuilder, mid_stream_corrupt_utf8_bytes, sample_png_bytes};
use crate::common::xml_validator::{ParsedXmlFile, parse_strict_xml};

fn build_precedence_workspace() -> WorkspaceBuilder {
    let ws = WorkspaceBuilder::new();
    ws.write_text(".gitignore", "*.log\nlogs/\n");
    ws.write_text(".ignore", "!logs/important.log\ndocs/drafts/\nprivate/\n");

    ws.write_text("docs/guide.md", "# Guide\n");
    ws.write_text("docs/drafts/wip.md", "# Draft hidden by root .ignore\n");
    ws.create_dir("empty_top");

    ws.write_text("logs/drop.log", "ignored by root .gitignore\n");
    ws.write_text("logs/important.log", "rescued by root .ignore!\n");
    ws.write_text("logs/.ignore", "!sub/rescue.log\n");
    ws.write_text("logs/sub/rescue.log", "rescued by nested logs/.ignore!\n");

    ws.write_text("private/.gitignore", "!try_leak.txt\n");
    ws.write_text("private/try_leak.txt", "must stay hidden by root .ignore\n");

    ws.write_text("services/.gitignore", "*.tmp\n!keep.tmp\n");
    ws.write_text("services/.ignore", "keep.tmp\n!override.log\n");
    ws.write_text("services/keep.tmp", "re-excluded by services/.ignore\n");
    ws.write_text("services/override.log", "rescued by services/.ignore\n");

    ws.write_text("src/main.rs", "fn main() {}\n");
    ws.write_text("src/bin/cli.rs", "fn cli() {}\n");
    ws.create_dir("src/empty_nested");
    ws.write_bytes("assets/logo.png", &sample_png_bytes());
    ws.write_bytes("src/bad.txt", &mid_stream_corrupt_utf8_bytes());

    ws.populate_files("node_modules/pkg", 250, "dep");
    ws.populate_files("services/rust_svc/target/debug", 80, "art");
    ws.populate_files(".git/objects/pack", 10, "obj");
    ws
}

#[test]
fn golden_multilevel_ignore_precedence_pruning_and_xml_emission() {
    let ws = build_precedence_workspace();
    let scan = scan_directory(ws.root(), &ScanConfig::default()).expect("scan succeeds");

    let pruned: Vec<(&str, PrunedDirReason)> = scan
        .tree
        .pruned_dirs()
        .iter()
        .map(|p| (p.rel_path.as_str(), p.reason))
        .collect();
    assert_eq!(
        pruned,
        vec![
            (".git", PrunedDirReason::DependencyOrVcs),
            ("node_modules", PrunedDirReason::DependencyOrVcs),
            ("services/rust_svc/target", PrunedDirReason::DependencyOrVcs),
        ]
    );

    let metrics = scan.tree.compute_metrics();
    let unread_map: BTreeMap<String, UnselectedReason> = scan
        .tree
        .inspector_entries(&metrics, InspectorTab::Unread)
        .into_iter()
        .filter_map(|item| match item.kind {
            InspectorEntryKind::UnreadFile { reason, .. } => Some((item.rel_path, reason)),
            _ => None,
        })
        .collect();
    assert_eq!(
        unread_map,
        BTreeMap::from([
            ("docs/drafts/wip.md".to_owned(), UnselectedReason::DotIgnore),
            ("logs/.ignore".to_owned(), UnselectedReason::GitIgnore),
            ("logs/drop.log".to_owned(), UnselectedReason::GitIgnore),
            ("private/.gitignore".to_owned(), UnselectedReason::DotIgnore),
            (
                "private/try_leak.txt".to_owned(),
                UnselectedReason::DotIgnore
            ),
            ("services/keep.tmp".to_owned(), UnselectedReason::DotIgnore),
        ])
    );

    let logs_node = scan
        .tree
        .nodes()
        .iter()
        .find(|n| n.rel_path == "logs")
        .expect("logs dir present");
    assert!(matches!(
        &logs_node.kind,
        NodeKind::Directory(d) if !d.is_expanded
    ));

    assert_eq!(metrics.counts.read_files, 10);
    assert_eq!(metrics.counts.unread_files, 6);
    assert_eq!(metrics.counts.discarded_items, 5);

    let xml = render_strict_xml(&scan.tree, &scan.contents, None).expect("xml write");
    let parsed = parse_strict_xml(&xml).expect("strict xml must parse");
    let summary = parsed.context_summary.expect("context_summary");
    assert_eq!(summary.included_files, 10);
    assert_eq!(summary.unselected_files, 6);
    assert_eq!(summary.discarded_files, 2);
    assert_eq!(
        summary.pruned_dirs.as_deref(),
        Some(".git, node_modules, services/rust_svc/target")
    );

    let dir_tree = parsed.directory_structure.expect("directory_structure");
    for expected_entry in [
        "empty_top/",
        "src/empty_nested/",
        "assets/logo.png [binary]",
        "src/bad.txt [UTF8]",
        "logs/drop.log [unselected: .gitignore]",
    ] {
        assert!(
            dir_tree.contains(expected_entry),
            "missing {expected_entry} in directory_structure"
        );
    }
    assert!(!dir_tree.contains("node_modules"));
    assert!(!dir_tree.contains("services/rust_svc/target"));

    let emitted_paths: Vec<String> = parsed.files.iter().map(|f| f.path.clone()).collect();
    assert_eq!(
        emitted_paths,
        vec![
            "docs/guide.md",
            "logs/sub/rescue.log",
            "logs/important.log",
            "services/.gitignore",
            "services/.ignore",
            "services/override.log",
            "src/bin/cli.rs",
            "src/main.rs",
            ".gitignore",
            ".ignore",
        ]
    );
    assert!(parsed.files.contains(&ParsedXmlFile {
        path: "logs/sub/rescue.log".to_owned(),
        content: "rescued by nested logs/.ignore!\n".to_owned(),
    }));
}

#[test]
fn repomixignore_matches_dotignore_priority_and_inherits_repo_ancestors() {
    let ws = WorkspaceBuilder::new();
    ws.create_dir(".git");
    ws.write_text(".gitignore", "*.log\noutputs/\n");
    ws.write_text(".repomixignore", ".work/\n!outputs/keep.log\n");
    ws.write_text(".ignore", "same_level.txt\n!only_dotignore.log\n");
    ws.write_text("packages/api/.repomixignore", "generated/\n");
    ws.write_text("packages/api/.gitignore", "!generated/leak.rs\n");

    ws.write_text("packages/api/src/lib.rs", "pub fn ok() {}\n");
    ws.write_text("packages/api/trace.log", "ignored by ancestor .gitignore\n");
    ws.write_text(
        "packages/api/generated/leak.rs",
        "excluded by .repomixignore\n",
    );
    ws.write_text(
        "packages/api/only_dotignore.log",
        "rescued by ancestor .ignore\n",
    );

    ws.write_text(".work/scratch.md", "excluded by .repomixignore\n");
    ws.write_text("outputs/keep.log", "rescued by .repomixignore\n");
    ws.write_text("outputs/drop.log", "excluded by .gitignore\n");
    ws.write_text("same_level.txt", "excluded by .ignore\n");

    let root_scan = scan_directory(ws.root(), &ScanConfig::default()).expect("root scan");
    let root_metrics = root_scan.tree.compute_metrics();
    let root_unread: BTreeMap<String, UnselectedReason> = root_scan
        .tree
        .inspector_entries(&root_metrics, InspectorTab::Unread)
        .into_iter()
        .filter_map(|item| match item.kind {
            InspectorEntryKind::UnreadFile { reason, .. } => Some((item.rel_path, reason)),
            _ => None,
        })
        .collect();
    assert_eq!(
        root_unread.get(".work/scratch.md"),
        Some(&UnselectedReason::RepomixIgnore)
    );
    assert_eq!(
        root_unread.get("outputs/drop.log"),
        Some(&UnselectedReason::GitIgnore)
    );
    assert_eq!(root_unread.get("outputs/keep.log"), None);

    let root_xml = render_strict_xml(&root_scan.tree, &root_scan.contents, None).expect("xml");
    assert!(root_xml.contains(".work/scratch.md [unselected: .repomixignore]"));
    let root_parsed = parse_strict_xml(&root_xml).expect("valid xml");
    let root_paths: Vec<String> = root_parsed.files.into_iter().map(|f| f.path).collect();
    assert!(root_paths.contains(&"outputs/keep.log".to_owned()));
    assert!(!root_paths.contains(&".work/scratch.md".to_owned()));

    // Opening a nested monorepo folder inherits root `.gitignore`, `.repomixignore`, and `.ignore`.
    let api_dir = ws.root().join("packages/api");
    let sub_scan = scan_directory(&api_dir, &ScanConfig::default()).expect("sub scan");
    let sub_metrics = sub_scan.tree.compute_metrics();
    let sub_unread: BTreeMap<String, UnselectedReason> = sub_scan
        .tree
        .inspector_entries(&sub_metrics, InspectorTab::Unread)
        .into_iter()
        .filter_map(|item| match item.kind {
            InspectorEntryKind::UnreadFile { reason, .. } => Some((item.rel_path, reason)),
            _ => None,
        })
        .collect();
    assert_eq!(
        sub_unread,
        BTreeMap::from([
            (
                "generated/leak.rs".to_owned(),
                UnselectedReason::RepomixIgnore
            ),
            ("trace.log".to_owned(), UnselectedReason::GitIgnore),
        ])
    );

    let sub_xml = render_strict_xml(&sub_scan.tree, &sub_scan.contents, None).expect("sub xml");
    let sub_parsed = parse_strict_xml(&sub_xml).expect("valid sub xml");
    let sub_paths: Vec<String> = sub_parsed.files.into_iter().map(|f| f.path).collect();
    assert!(sub_paths.contains(&"src/lib.rs".to_owned()));
    assert!(sub_paths.contains(&"only_dotignore.log".to_owned()));
    assert!(!sub_paths.contains(&"trace.log".to_owned()));
    assert!(!sub_paths.contains(&"generated/leak.rs".to_owned()));

    // Non-git parent directory ignore rules must NOT leak into an unrelated standalone folder.
    let outer_ws = WorkspaceBuilder::new();
    outer_ws.write_text(".gitignore", "*.rs\n");
    outer_ws.write_text("standalone/main.rs", "fn main() {}\n");
    let standalone_scan =
        scan_directory(&outer_ws.root().join("standalone"), &ScanConfig::default())
            .expect("standalone scan");
    assert_eq!(standalone_scan.tree.compute_metrics().counts.read_files, 1);
}

#[test]
fn preserves_source_nested_build_and_vendor_while_pruning_package_outputs() {
    let ws = WorkspaceBuilder::new();
    ws.write_text("src/build/gen.rs", "pub fn gen() {}\n");
    ws.write_text("internal/vendor/helper.go", "package vendor\n");
    ws.populate_files("apps/web/dist", 15, "bundle");
    ws.populate_files("infra/.terraform/providers", 10, "tf");

    let scan = scan_directory(ws.root(), &ScanConfig::default()).expect("scan");
    let xml = render_strict_xml(&scan.tree, &scan.contents, None).expect("xml");
    let parsed = parse_strict_xml(&xml).expect("valid xml");

    let emitted: Vec<String> = parsed.files.into_iter().map(|f| f.path).collect();
    assert_eq!(
        emitted,
        vec!["internal/vendor/helper.go", "src/build/gen.rs"]
    );
    let dir_tree = parsed.directory_structure.as_deref().expect("dir tree");
    let summary = parsed.context_summary.expect("context_summary");
    assert!(!dir_tree.contains("apps/web/dist"));
    assert!(!dir_tree.contains("infra/.terraform"));
    assert!(dir_tree.contains("apps/web/"));
    assert!(dir_tree.contains("infra/"));
    assert_eq!(
        summary.pruned_dirs.as_deref(),
        Some("apps/web/dist, infra/.terraform")
    );

    if cfg!(windows) {
        assert_eq!(resolve_root_name(Path::new(r"C:\")), "C:");
    }
}

#[test]
fn defers_massive_gitignored_subtree_visible_in_tree_without_losing_dotignore_rescues() {
    let ws = WorkspaceBuilder::new();
    ws.write_text(".gitignore", "renders/\nrescued_big/\n");
    ws.write_text("src/main.rs", "fn main() {}\n");
    ws.populate_files("renders", 1_050, "frame");

    ws.write_text("rescued_big/.ignore", "!keep.txt\n");
    ws.write_text("rescued_big/keep.txt", "rescued inside big folder\n");
    ws.populate_files("rescued_big/extra", 1_050, "tmp");

    let mut scan = scan_directory(ws.root(), &ScanConfig::default()).expect("scan");
    assert_eq!(scan.tree.pruned_dirs(), &[]);

    let (renders_idx, renders_node) = scan
        .tree
        .nodes()
        .iter()
        .enumerate()
        .find(|(_, n)| n.rel_path == "renders")
        .expect("renders stays visible in tree");
    assert!(matches!(
        &renders_node.kind,
        NodeKind::Directory(d) if d.load_state == DirLoadState::LazyIgnored(NaturalExclusion::GitIgnore)
    ));

    let xml = render_strict_xml(&scan.tree, &scan.contents, None).expect("xml");
    assert!(xml.contains("renders/ [unselected: .gitignore, deferred]"));
    let parsed = parse_strict_xml(&xml).expect("valid xml");
    let paths: Vec<String> = parsed.files.into_iter().map(|f| f.path).collect();
    assert!(paths.contains(&"rescued_big/keep.txt".to_owned()));

    let renders_id = scan
        .tree
        .visible_rows()
        .into_iter()
        .find(|r| r.node_id.index() == renders_idx)
        .expect("renders visible row")
        .node_id;
    let lazy_sub = scan_lazy_ignored_dir(
        ws.root(),
        "renders",
        &ScanConfig::default(),
        DEFAULT_RESCAN_MAX_ENTRIES,
        false,
    )
    .expect("lazy scan renders");
    assert!(lazy_sub.contents.is_empty());
    let outcome = scan
        .tree
        .populate_lazy_dir(renders_id, lazy_sub.tree)
        .expect("populate lazy renders");
    assert_eq!(outcome.id_map.len(), 1_050);
    assert_eq!(scan.tree.compute_metrics().counts.read_files, 3);
}

#[test]
fn rescan_evaluates_source_context_relative_to_workspace_root() {
    let ws = WorkspaceBuilder::new();
    ws.write_text("src/custom_deps/pkg/build/gen.rs", "pub fn gen() {}\n");
    ws.write_text("vendor/pkg/build/out.rs", "pub fn out() {}\n");

    let res_in_src = rescan_pruned_dir(
        ws.root(),
        "src/custom_deps",
        &ScanConfig::default(),
        DEFAULT_RESCAN_MAX_ENTRIES,
    )
    .expect("rescan inside src");
    assert!(
        res_in_src
            .tree
            .nodes()
            .iter()
            .any(|n| n.rel_path == "pkg/build/gen.rs")
    );
    assert_eq!(res_in_src.tree.pruned_dirs(), []);

    let res_in_vendor = rescan_pruned_dir(
        ws.root(),
        "vendor",
        &ScanConfig::default(),
        DEFAULT_RESCAN_MAX_ENTRIES,
    )
    .expect("rescan inside vendor");
    assert_eq!(
        res_in_vendor
            .tree
            .pruned_dirs()
            .iter()
            .map(|p| p.rel_path.as_str())
            .collect::<Vec<_>>(),
        vec!["pkg/build"]
    );
}

#[test]
fn case_sensitivity_config_controls_ignore_matching() {
    let ws = WorkspaceBuilder::new();
    ws.write_text(".gitignore", "Secret.TXT\n");
    ws.write_text(".ignore", "Drafts/\n");
    ws.write_text("secret.txt", "hidden on windows\n");
    ws.write_text("DRAFTS/note.md", "hidden on windows\n");

    let insens = scan_directory(
        ws.root(),
        &ScanConfig {
            case_insensitive_ignores: true,
            ..ScanConfig::default()
        },
    )
    .expect("case-insensitive scan");
    assert_eq!(insens.tree.compute_metrics().counts.read_files, 2);
    assert_eq!(insens.tree.compute_metrics().counts.unread_files, 2);

    let sens = scan_directory(
        ws.root(),
        &ScanConfig {
            case_insensitive_ignores: false,
            ..ScanConfig::default()
        },
    )
    .expect("case-sensitive scan");
    assert_eq!(sens.tree.compute_metrics().counts.read_files, 4);
    assert_eq!(sens.tree.compute_metrics().counts.unread_files, 0);
}
