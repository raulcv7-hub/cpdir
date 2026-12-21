//! Pure non-Vim keyboard dispatcher with Space toggle, f/F fold, Tab/1..5 panes, and c copy.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::domain::InspectorTab;
use crate::tui::state::{TuiAppState, UiMode, WorkspacePane};

/// Applies a single keyboard event to [`TuiAppState`], ignoring Win32 `Release` events.
pub fn handle_key_event(state: &mut TuiAppState, key: KeyEvent) {
    // Only an intentional key press (excluding bare modifiers/repeats) dismisses the summary.
    if state.mode() == UiMode::CopySuccess {
        if key.kind == KeyEventKind::Press && !is_non_dismiss_key(key.code) {
            state.dismiss_after_copy();
        }
        return;
    }

    // Windows console emits Press + Release per keystroke; ignoring Release avoids double toggles.
    if key.kind == KeyEventKind::Release {
        return;
    }

    if matches!(key.code, KeyCode::Char('c' | 'C')) && key.modifiers.contains(KeyModifiers::CONTROL)
    {
        state.cancel_exit();
        return;
    }
    if matches!(key.code, KeyCode::Char('z' | 'Z'))
        && key.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(state.mode(), UiMode::Workspace { .. })
    {
        let _ = state.undo_selection();
        return;
    }

    match state.mode() {
        UiMode::Workspace {
            focused: WorkspacePane::Tree,
        } => handle_tree_key(state, key.code),
        UiMode::Workspace { focused } => handle_panel_key(state, focused, key.code),
        UiMode::Help => handle_help_key(state, key.code),
        UiMode::ConfirmEmptyCopy | UiMode::ConfirmMassive { .. } | UiMode::CopyError => {
            handle_confirm_key(state, key.code, false);
        }
        UiMode::ConfirmSecrets { .. } => handle_confirm_key(state, key.code, true),
        UiMode::CopySuccess => {}
    }
}

fn handle_tree_key(state: &mut TuiAppState, code: KeyCode) {
    match code {
        KeyCode::Up => state.nav_mut().move_up(),
        KeyCode::Down => state.nav_mut().move_down(),
        KeyCode::Home => state.nav_mut().move_home(),
        KeyCode::End => state.nav_mut().move_end(),
        KeyCode::PageUp => state.nav_mut().page_up(15),
        KeyCode::PageDown => state.nav_mut().page_down(15),
        KeyCode::Right => state.expand_or_enter_at_cursor(),
        KeyCode::Left => state.collapse_or_jump_parent(),
        KeyCode::Tab => state.cycle_inspector_tab(true),
        KeyCode::BackTab => state.cycle_inspector_tab(false),
        KeyCode::Char('f') | KeyCode::Enter => state.toggle_expand_at_cursor(),
        KeyCode::Char('F') => state.toggle_fold_all(),
        KeyCode::Char(' ') => state.toggle_selection_at_cursor(),
        KeyCode::Char('a' | 'A') => state.toggle_all_selection(),
        KeyCode::Char('c' | 'C') => state.request_copy(),
        KeyCode::Char('2') => state.open_inspector_tab(InspectorTab::Unread),
        KeyCode::Char('3') => state.open_inspector_tab(InspectorTab::Discarded),
        KeyCode::Char('4') => state.open_inspector_tab(InspectorTab::Secrets),
        KeyCode::Char('5') => state.open_inspector_tab(InspectorTab::Git),
        KeyCode::Char('?') => state.toggle_help(),
        KeyCode::Esc => state.cancel_exit(),
        _ => {}
    }
}

fn handle_panel_key(state: &mut TuiAppState, pane: WorkspacePane, code: KeyCode) {
    match code {
        KeyCode::Up => state.scroll_inspector(-1),
        KeyCode::Down => state.scroll_inspector(1),
        KeyCode::Home => state.inspector_home(),
        KeyCode::End => state.inspector_end(),
        KeyCode::PageUp => state.scroll_inspector(-15),
        KeyCode::PageDown => state.scroll_inspector(15),
        KeyCode::Left if pane == WorkspacePane::Git => state.step_git_history_mode(false),
        KeyCode::Right if pane == WorkspacePane::Git => state.step_git_history_mode(true),
        KeyCode::Tab => state.cycle_inspector_tab(true),
        KeyCode::BackTab => state.cycle_inspector_tab(false),
        KeyCode::Char('1') | KeyCode::Esc => state.close_modal(),
        KeyCode::Char('2') => state.open_inspector_tab(InspectorTab::Unread),
        KeyCode::Char('3') => state.open_inspector_tab(InspectorTab::Discarded),
        KeyCode::Char('4') => state.open_inspector_tab(InspectorTab::Secrets),
        KeyCode::Char('5') => state.open_inspector_tab(InspectorTab::Git),
        KeyCode::Char(' ') => state.toggle_inspector_selection(),
        KeyCode::Char('a' | 'A') => state.toggle_all_selection(),
        KeyCode::Char('c' | 'C') => state.request_copy(),
        KeyCode::Enter => state.jump_to_inspector_entry(),
        KeyCode::Char('?') => state.toggle_help(),
        _ => {}
    }
}

fn handle_help_key(state: &mut TuiAppState, code: KeyCode) {
    if matches!(code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('?')) {
        state.close_modal();
    }
}

fn handle_confirm_key(state: &mut TuiAppState, code: KeyCode, allow_exclude_secrets: bool) {
    match code {
        KeyCode::Enter => state.confirm_copy_anyway(),
        KeyCode::Char('x' | 'X') if allow_exclude_secrets => state.exclude_active_secret_files(),
        KeyCode::Esc => state.close_modal(),
        _ => {}
    }
}

const fn is_non_dismiss_key(code: KeyCode) -> bool {
    matches!(
        code,
        KeyCode::Modifier(_)
            | KeyCode::Null
            | KeyCode::CapsLock
            | KeyCode::NumLock
            | KeyCode::ScrollLock
    )
}
