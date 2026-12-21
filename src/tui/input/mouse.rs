//! Mouse event dispatcher for wheel scrolling, chrome buttons, tabs, rows, and dialogs.

use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use crate::domain::{InspectorTab, NodeKind};
use crate::tui::input::layout::{
    DialogButtonAction, FooterButtonAction, HeaderChipAction, TuiViewportAreas, rect_contains,
};
use crate::tui::state::{TuiAppState, UiMode};

/// Applies a mouse event to [`TuiAppState`] using `layout`, returning `true` when redraw is needed.
#[must_use]
pub fn handle_mouse_event(
    state: &mut TuiAppState,
    layout: &TuiViewportAreas,
    mouse: MouseEvent,
) -> bool {
    match mouse.kind {
        MouseEventKind::ScrollDown => handle_mouse_scroll(state, 2),
        MouseEventKind::ScrollUp => handle_mouse_scroll(state, -2),
        MouseEventKind::Down(MouseButton::Left) => {
            handle_mouse_left_click(state, layout, mouse.column, mouse.row)
        }
        _ => false,
    }
}

fn handle_mouse_scroll(state: &mut TuiAppState, delta: isize) -> bool {
    match state.mode() {
        UiMode::Tree => {
            if delta.is_negative() {
                state.nav_mut().page_up(delta.unsigned_abs());
            } else {
                state.nav_mut().page_down(delta.cast_unsigned());
            }
            true
        }
        UiMode::Inspector { .. } => {
            state.scroll_inspector(delta);
            true
        }
        UiMode::Help
        | UiMode::ConfirmEmptyCopy
        | UiMode::ConfirmMassive { .. }
        | UiMode::ConfirmSecrets { .. }
        | UiMode::CopySuccess
        | UiMode::CopyError => false,
    }
}

fn handle_mouse_left_click(
    state: &mut TuiAppState,
    layout: &TuiViewportAreas,
    col: u16,
    row: u16,
) -> bool {
    match state.mode() {
        UiMode::Tree => {
            handle_header_click(state, layout, col, row)
                || handle_footer_click(state, layout, col, row)
                || handle_tree_click(state, layout, col, row)
        }
        UiMode::Inspector { .. } => {
            handle_header_click(state, layout, col, row)
                || handle_footer_click(state, layout, col, row)
                || handle_inspector_click(state, layout, col, row)
        }
        UiMode::Help => {
            state.close_modal();
            true
        }
        UiMode::CopySuccess => {
            state.dismiss_after_copy();
            true
        }
        UiMode::ConfirmEmptyCopy
        | UiMode::ConfirmMassive { .. }
        | UiMode::ConfirmSecrets { .. }
        | UiMode::CopyError => handle_dialog_click(state, layout, col, row),
    }
}

fn handle_header_click(
    state: &mut TuiAppState,
    layout: &TuiViewportAreas,
    col: u16,
    row: u16,
) -> bool {
    for &(rect, action) in &layout.header_chips {
        if rect_contains(rect, col, row) {
            match action {
                HeaderChipAction::Excluded => state.open_inspector_tab(InspectorTab::Unread),
                HeaderChipAction::Discarded => state.open_inspector_tab(InspectorTab::Discarded),
                HeaderChipAction::Secrets => state.open_inspector_tab(InspectorTab::Secrets),
                HeaderChipAction::Git => state.open_inspector_tab(InspectorTab::Git),
            }
            return true;
        }
    }
    false
}

fn handle_footer_click(
    state: &mut TuiAppState,
    layout: &TuiViewportAreas,
    col: u16,
    row: u16,
) -> bool {
    for &(rect, action) in &layout.footer_buttons {
        if rect_contains(rect, col, row) {
            match action {
                FooterButtonAction::Copy => state.request_copy(),
                FooterButtonAction::ToggleSel => {
                    if state.inspector().is_some() {
                        state.toggle_inspector_selection();
                    } else {
                        state.toggle_selection_at_cursor();
                    }
                }
                FooterButtonAction::Undo => {
                    let _ = state.undo_selection();
                }
                FooterButtonAction::Fold => {
                    if state.inspector().is_some() {
                        state.cycle_inspector_tab(true);
                    } else {
                        state.toggle_expand_at_cursor();
                    }
                }
                FooterButtonAction::ToggleAll => state.toggle_all_selection(),
                FooterButtonAction::OpenExcluded => state.open_inspector_tab(InspectorTab::Unread),
                FooterButtonAction::CycleGit => state.open_inspector_tab(InspectorTab::Git),
                FooterButtonAction::Help => state.toggle_help(),
                FooterButtonAction::Quit => {
                    if state.inspector().is_some() {
                        state.close_modal();
                    } else {
                        state.cancel_exit();
                    }
                }
            }
            return true;
        }
    }
    false
}

fn handle_dialog_click(
    state: &mut TuiAppState,
    layout: &TuiViewportAreas,
    col: u16,
    row: u16,
) -> bool {
    for &(rect, action) in &layout.dialog_buttons {
        if rect_contains(rect, col, row) {
            match action {
                DialogButtonAction::ConfirmCopy | DialogButtonAction::RetryCopy => {
                    state.confirm_copy_anyway();
                }
                DialogButtonAction::ExcludeSecrets => state.exclude_active_secret_files(),
                DialogButtonAction::Cancel => state.close_modal(),
            }
            return true;
        }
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

fn handle_inspector_click(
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
