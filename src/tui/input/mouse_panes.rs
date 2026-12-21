//! Mouse hit-testing for split panes, narrow tabs, tree rows, fold chevrons, and Git pills.

use ratatui::layout::Rect;

use crate::domain::{InspectorTab, NodeKind};
use crate::tui::input::layout::{TuiViewportAreas, rect_contains};
use crate::tui::state::{TuiAppState, WorkspacePane};

pub(super) fn handle_workspace_click(
    state: &mut TuiAppState,
    layout: &TuiViewportAreas,
    focused: WorkspacePane,
    col: u16,
    row: u16,
) -> bool {
    if !layout.is_split && handle_narrow_tabs_click(state, layout, col, row) {
        return true;
    }
    if handle_git_pill_click(state, layout, col, row) {
        return true;
    }
    if layout.is_split {
        return handle_split_pane_click(state, layout, col, row);
    }
    match focused {
        WorkspacePane::Tree => handle_tree_click(state, layout, col, row),
        WorkspacePane::Excluded | WorkspacePane::Discarded | WorkspacePane::Secrets => {
            if let Some(tab) = focused.to_inspector_tab() {
                handle_panel_body_click(
                    state,
                    tab,
                    layout.inspector_body,
                    layout.inspector_scroll_top,
                    col,
                    row,
                )
            } else {
                false
            }
        }
        WorkspacePane::Git => false,
    }
}

fn handle_narrow_tabs_click(
    state: &mut TuiAppState,
    layout: &TuiViewportAreas,
    col: u16,
    row: u16,
) -> bool {
    if rect_contains(layout.inspector_tree_tab_rect, col, row) {
        state.set_focused_pane(WorkspacePane::Tree);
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
    false
}

fn handle_git_pill_click(
    state: &mut TuiAppState,
    layout: &TuiViewportAreas,
    col: u16,
    row: u16,
) -> bool {
    for &(rect, mode) in &layout.git_mode_rects {
        if rect_contains(rect, col, row) {
            state.set_focused_pane(WorkspacePane::Git);
            state.set_git_history_mode(mode);
            return true;
        }
    }
    false
}

fn handle_split_pane_click(
    state: &mut TuiAppState,
    layout: &TuiViewportAreas,
    col: u16,
    row: u16,
) -> bool {
    if rect_contains(layout.pane_rects[0], col, row) {
        state.set_focused_pane(WorkspacePane::Tree);
        let _ = handle_tree_click(state, layout, col, row);
        return true;
    }
    let right_tabs = [
        (1usize, InspectorTab::Unread),
        (2usize, InspectorTab::Discarded),
        (3usize, InspectorTab::Secrets),
    ];
    for (pane_idx, tab) in right_tabs {
        if rect_contains(layout.pane_rects[pane_idx], col, row) {
            state.set_focused_pane(WorkspacePane::from_inspector_tab(tab));
            let body_idx = pane_idx - 1;
            let _ = handle_panel_body_click(
                state,
                tab,
                layout.panel_bodies[body_idx],
                layout.panel_scroll_tops[body_idx],
                col,
                row,
            );
            return true;
        }
    }
    if rect_contains(layout.pane_rects[4], col, row) {
        state.set_focused_pane(WorkspacePane::Git);
        return true;
    }
    false
}

fn handle_tree_click(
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

fn handle_panel_body_click(
    state: &mut TuiAppState,
    tab: InspectorTab,
    body: Rect,
    scroll_top: usize,
    col: u16,
    row: u16,
) -> bool {
    if !rect_contains(body, col, row) {
        return false;
    }
    let offset = usize::from(row - body.y);
    let target_idx = scroll_top.saturating_add(offset);
    let entry_count = state.panel_state(tab).map_or(0, |p| p.entries().len());
    if target_idx < entry_count {
        state.set_inspector_cursor(target_idx);
        state.toggle_inspector_selection();
        return true;
    }
    false
}
