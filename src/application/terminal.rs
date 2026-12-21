//! RAII guard and panic hook restoring terminal mode, alternate screen, and mouse capture.

use std::io::{self, BufWriter, Write as _};
use std::panic;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};

use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::cursor::Show;
use ratatui::crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};

use crate::application::error::AppError;

static PANIC_HOOK_ONCE: Once = Once::new();
static TUI_ACTIVE: AtomicBool = AtomicBool::new(false);

pub(super) struct TerminalGuard {
    terminal: Terminal<CrosstermBackend<BufWriter<io::Stderr>>>,
}

impl TerminalGuard {
    pub(super) fn enter() -> Result<Self, AppError> {
        install_tui_panic_hook();
        enable_raw_mode().map_err(|err| AppError::TerminalIo(err.to_string()))?;
        let mut stderr = io::stderr();
        if let Err(err) = execute!(stderr, EnterAlternateScreen, EnableMouseCapture) {
            let _ = disable_raw_mode();
            return Err(AppError::TerminalIo(err.to_string()));
        }
        let buffered = BufWriter::with_capacity(32 * 1024, stderr);
        let backend = CrosstermBackend::new(buffered);
        match Terminal::new(backend) {
            Ok(terminal) => {
                TUI_ACTIVE.store(true, Ordering::Release);
                Ok(Self { terminal })
            }
            Err(err) => {
                let _ = execute!(io::stderr(), DisableMouseCapture, LeaveAlternateScreen);
                let _ = disable_raw_mode();
                Err(AppError::TerminalIo(err.to_string()))
            }
        }
    }

    pub(super) fn terminal_mut(
        &mut self,
    ) -> &mut Terminal<CrosstermBackend<BufWriter<io::Stderr>>> {
        &mut self.terminal
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        if !TUI_ACTIVE.swap(false, Ordering::AcqRel) {
            return;
        }
        let _ = self.terminal.show_cursor();
        let _ = execute!(
            self.terminal.backend_mut(),
            DisableMouseCapture,
            LeaveAlternateScreen
        );
        let _ = self.terminal.backend_mut().flush();
        let _ = disable_raw_mode();
    }
}

fn install_tui_panic_hook() {
    PANIC_HOOK_ONCE.call_once(|| {
        let prev = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            // Leave the alternate screen before printing so panic details remain visible.
            if TUI_ACTIVE.swap(false, Ordering::AcqRel) {
                let mut stderr = io::stderr();
                let _ = execute!(stderr, Show, DisableMouseCapture, LeaveAlternateScreen);
                let _ = stderr.flush();
                let _ = disable_raw_mode();
            }
            prev(info);
        }));
    });
}
