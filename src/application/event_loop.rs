//! Interactive `crossterm` event loop with coalescing, deferred Git, and post-copy feedback.

use std::sync::mpsc::TryRecvError;
use std::time::Duration;

use ratatui::crossterm::event::{self, Event, KeyEventKind};

use crate::application::error::{AppError, RunOutcome};
use crate::application::loader::BackgroundGit;
use crate::application::terminal::TerminalGuard;
use crate::application::workspace::WorkspaceSession;
use crate::config::limits::DEFAULT_RESCAN_MAX_ENTRIES;
use crate::git::GitAvailability;
use crate::output::ClipboardWriter;
use crate::tui::{
    AppExitAction, TuiAppState, TuiViewportAreas, UiMode, handle_key_event, handle_mouse_event,
    render_active_modal_with_layout, render_tree_view_with_layout,
};

const BG_GIT_POLL_INTERVAL: Duration = Duration::from_millis(40);

pub(super) fn run_tui_event_loop(
    guard: &mut TerminalGuard,
    session: &mut WorkspaceSession,
    state: &mut TuiAppState,
    mut bg_git: Option<BackgroundGit>,
    clipboard: &dyn ClipboardWriter,
) -> Result<RunOutcome, AppError> {
    let mut layout = TuiViewportAreas::default();
    let mut needs_draw = true;
    let mut last_fp = state.overhead_fingerprint();
    let mut copied_outcome: Option<RunOutcome> = None;

    while state.exit_action().is_none() {
        if let Some(bg) = &bg_git
            && state.mode() != UiMode::CopySuccess
        {
            match bg.try_recv() {
                Ok(avail) => {
                    session.attach_git_availability(state, avail);
                    bg_git = None;
                    needs_draw = true;
                }
                Err(TryRecvError::Disconnected) => {
                    session.attach_git_availability(state, GitAvailability::NotARepository);
                    bg_git = None;
                    needs_draw = true;
                }
                Err(TryRecvError::Empty) => {}
            }
        }

        if needs_draw {
            guard
                .terminal_mut()
                .draw(|frame| {
                    let area = frame.area();
                    TuiViewportAreas::sync_scroll(area, state);
                    render_tree_view_with_layout(frame, area, state, &mut layout);
                    render_active_modal_with_layout(frame, area, state, &mut layout);
                })
                .map_err(|err| AppError::TerminalIo(err.to_string()))?;
            needs_draw = false;
        }

        let has_event = if bg_git.is_some() && state.mode() != UiMode::CopySuccess {
            event::poll(BG_GIT_POLL_INTERVAL)
                .map_err(|err| AppError::TerminalIo(err.to_string()))?
        } else {
            true
        };

        let mut pending_work = false;
        if has_event {
            let first = event::read().map_err(|err| AppError::TerminalIo(err.to_string()))?;
            pending_work = dispatch_app_event(state, &layout, &first, &mut needs_draw);

            while state.exit_action().is_none()
                && !matches!(state.mode(), UiMode::CopySuccess | UiMode::CopyError)
                && event::poll(Duration::ZERO)
                    .map_err(|err| AppError::TerminalIo(err.to_string()))?
            {
                let next = event::read().map_err(|err| AppError::TerminalIo(err.to_string()))?;
                if dispatch_app_event(state, &layout, &next, &mut needs_draw) {
                    pending_work = true;
                }
            }
        }

        if matches!(state.exit_action(), Some(AppExitAction::CopyToClipboard)) {
            match session.export_clipboard_with_report(state, clipboard) {
                Ok((outcome, report)) => {
                    copied_outcome = Some(outcome);
                    state.show_copy_success(report);
                }
                Err(err) => {
                    state.show_copy_error(err.to_string());
                }
            }
            needs_draw = true;
            continue;
        }

        if state.exit_action().is_none()
            && state.mode() != UiMode::CopySuccess
            && pending_work
            && session.process_pending_work(state, DEFAULT_RESCAN_MAX_ENTRIES)
        {
            last_fp = state.overhead_fingerprint();
            needs_draw = true;
        }

        if state.exit_action().is_none() && state.mode() != UiMode::CopySuccess {
            let next_fp = state.overhead_fingerprint();
            if next_fp != last_fp {
                session.refresh_xml_overhead(state);
                last_fp = next_fp;
            }
        }
    }

    Ok(copied_outcome.unwrap_or(RunOutcome::Cancelled))
}

fn dispatch_app_event(
    state: &mut TuiAppState,
    layout: &TuiViewportAreas,
    ev: &Event,
    needs_draw: &mut bool,
) -> bool {
    match ev {
        Event::Key(key) => {
            if key.kind != KeyEventKind::Release || state.mode() == UiMode::CopySuccess {
                handle_key_event(state, *key);
                *needs_draw = true;
            }
        }
        Event::Mouse(mouse) => {
            if handle_mouse_event(state, layout, *mouse) {
                *needs_draw = true;
            }
        }
        Event::Resize(_, _) => {
            *needs_draw = true;
        }
        _ => {}
    }
    state.has_pending_work()
}
