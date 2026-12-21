//! Mouse event dispatcher for wheel scrolling, chrome buttons, panes, and dialogs.

use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use crate::domain::InspectorTab;
use crate::tui::input::layout::{
    DialogButtonAction, FooterButtonAction, HeaderChipAction, TuiViewportAreas, rect_contains,
};
use crate::tui::input::mouse_panes::handle_workspace_click;
use crate::tui::state::{TuiAppState, UiMode, WorkspacePane};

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
        UiMode::Workspace {
            focused: WorkspacePane::Tree,
        } => {
            if delta.is_negative() {
                state.nav_mut().page_up(delta.unsigned_abs());
            } else {
                state.nav_mut().page_down(delta.cast_unsigned());
            }
            true
        }
        UiMode::Workspace { .. } => {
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
        UiMode::Workspace { focused } => {
            handle_header_click(state, layout, col, row)
                || handle_footer_click(state, layout, col, row)
                || handle_workspace_click(state, layout, focused, col, row)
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
                    if state.focused_pane() == WorkspacePane::Tree {
                        state.toggle_selection_at_cursor();
                    } else {
                        state.toggle_inspector_selection();
                    }
                }
                FooterButtonAction::Undo => {
                    let _ = state.undo_selection();
                }
                FooterButtonAction::Fold => state.toggle_expand_at_cursor(),
                FooterButtonAction::ToggleAll => state.toggle_all_selection(),
                FooterButtonAction::RevealEntry => state.jump_to_inspector_entry(),
                FooterButtonAction::NextPane => state.cycle_inspector_tab(true),
                FooterButtonAction::Help => state.toggle_help(),
                FooterButtonAction::Quit => {
                    if state.focused_pane() == WorkspacePane::Tree {
                        state.cancel_exit();
                    } else {
                        state.close_modal();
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
