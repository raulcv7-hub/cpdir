//! Shared top-entry aggregation for confirmation dialogs and the workspace summary card.

use crate::domain::{DirectoryTree, NodeKind};
use crate::tui::state::TuiAppState;
use crate::tui::view::theme::sanitize_tui_label;

/// Collects up to `max_items` heaviest selected root children sorted descending by tokens.
pub(super) fn collect_top_heavy_entries(
    state: &TuiAppState,
    max_items: usize,
) -> Vec<(String, usize)> {
    let NodeKind::Directory(root) = &state.tree().nodes()[DirectoryTree::ROOT.index()].kind else {
        return Vec::new();
    };
    let mut items: Vec<(String, usize)> = root
        .children
        .iter()
        .filter_map(|&cid| {
            let tokens = state.metrics().rollups[cid.index()].selected_tokens;
            if tokens == 0 {
                return None;
            }
            let node = &state.tree().nodes()[cid.index()];
            let clean = sanitize_tui_label(&node.name);
            let label = if matches!(node.kind, NodeKind::Directory(_)) {
                format!("{clean}/")
            } else {
                clean
            };
            Some((label, tokens))
        })
        .collect();
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    items.truncate(max_items);
    items
}
