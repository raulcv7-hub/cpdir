//! Mouse hit-testing for directory tree rows, fold chevrons, panel tabs, and Git mode pills.

use crate::domain::{InspectorTab, NodeKind};
use crate::tui::input::layout::{TuiViewportAreas, rect_contains};
use crate::tui::state::TuiAppState;

pub(super) fn handle_tree_click(
    state: &mut TuiAppState,
    layout: &TuiViewportAreas,
    col: u16,
    row: u16,
) -> bool {
    let area = layout.tree_body;
    let min_x = area.x.saturating_add(1);
    let max_x = area.x.saturating_add(area.width.saturating_sub(1));
    let min_y = area.y.saturating_add(1);
    let max_y = area.y.saturating_add(area.height.saturating_sub(1));

    if col < min_x || col >= max_x || row < min_y || row >= max_y {
        return false;
    }

    let row_offset = usize::from(row - min_y);
    let target_idx = state.scroll_offset() + row_offset;
    let Some(row_meta) = state.visible_rows().get(target_idx).copied() else {
        return false;
    };

    let col_offset = usize::from(col - min_x);
    let fold_glyph_start = 2 + row_meta.depth * 2;
    let is_dir = matches!(
        state.tree().nodes()[row_meta.node_id.index()].kind,
        NodeKind::Directory(_)
    );

    state.nav_mut().set_cursor(target_idx);
    if is_dir && col_offset >= fold_glyph_start && col_offset < fold_glyph_start + 2 {
        state.toggle_expand_at_index(target_idx);
        return true;
    }

    state.toggle_selection_at_cursor();
    true
}

pub(super) fn handle_inspector_click(
    state: &mut TuiAppState,
    layout: &TuiViewportAreas,
    col: u16,
    row: u16,
) -> bool {
    if rect_contains(layout.inspector_tree_tab_rect, col, row) {
        state.close_modal();
        return true;
    }
    let tabs = [
        InspectorTab::Unread,
        InspectorTab::Discarded,
        InspectorTab::Secrets,
    ];
    for (rect, tab) in layout.inspector_tab_rects.into_iter().zip(tabs) {
        if rect_contains(rect, col, row) {
            state.open_inspector_tab(tab);
            return true;
        }
    }
    if rect_contains(layout.inspector_git_tab_rect, col, row) {
        state.open_inspector_tab(InspectorTab::Git);
        return true;
    }

    if state
        .inspector()
        .is_some_and(|ins| ins.tab() == InspectorTab::Git)
    {
        for &(rect, mode) in &layout.git_mode_rects {
            if rect_contains(rect, col, row) {
                state.set_git_history_mode(mode);
                return true;
            }
        }
        return false;
    }

    if rect_contains(layout.inspector_body, col, row) {
        let offset = usize::from(row - layout.inspector_body.y);
        let Some(ins) = state.inspector() else {
            return false;
        };
        let target_idx = layout.inspector_scroll_top.saturating_add(offset);
        if target_idx < ins.entries().len() {
            state.set_inspector_cursor(target_idx);
            state.toggle_inspector_selection();
            return true;
        }
    }
    false
}
