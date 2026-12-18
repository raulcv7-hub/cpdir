//! Hardened Git metadata extraction for `<git_context>`.

pub mod context;
mod history_parser;
mod queries;
mod runner;
mod status_parser;

pub use context::{
    GitContextConfig, extract_git_context, extract_git_context_cancelable,
    extract_git_context_cancelable_status, extract_git_context_status,
    extract_git_context_status_with_bin,
};
pub use runner::GitAvailability;
