//! Pure TUI state machines decoupled from `ratatui` rendering and `crossterm` events.

pub mod app_state;
mod context_tokens;
mod git_actions;
pub mod inspector;
mod inspector_actions;
mod modal_actions;
pub mod modes;
mod tree_actions;
pub mod tree_nav;
mod workspace_focus;

pub use app_state::TuiAppState;
pub use context_tokens::{GitContextSummary, GitUnavailableReason};
pub use inspector::InspectorState;
pub use modes::{
    AppExitAction, CopyReport, LoadingPhase, LoadingProgress, MemoryProvenance, MemorySaveStatus,
    PendingLazyDir, UiMode, WorkspacePane,
};
pub use tree_nav::TreeNavigator;
