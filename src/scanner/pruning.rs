//! File discard pre-checks and large-ignored-directory threshold probing.

use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::config::rules::is_known_binary_extension;
use crate::domain::FileDiscardReason;
use crate::scanner::dir_entries::SortedEntry;

pub(super) fn precheck_file_discard(
    entry: &SortedEntry,
    max_file_bytes: u64,
) -> Option<FileDiscardReason> {
    if is_known_binary_extension(&entry.abs_path) {
        return Some(FileDiscardReason::Binary);
    }
    if entry.is_cloud_placeholder {
        return Some(FileDiscardReason::Unreadable);
    }
    if entry.byte_len > max_file_bytes {
        return Some(FileDiscardReason::ExceedsHardCap {
            byte_len: entry.byte_len,
        });
    }
    None
}

pub(super) fn should_prune_large_ignored_dir(
    abs_dir: &Path,
    threshold: usize,
    cancel: Option<&AtomicBool>,
) -> bool {
    if abs_dir.join(".ignore").is_file() || abs_dir.join(".repomixignore").is_file() {
        return false;
    }
    let mut count = 0usize;
    let mut stack = vec![abs_dir.to_path_buf()];

    while let Some(dir) = stack.pop() {
        if cancel.is_some_and(|flag| flag.load(Ordering::Acquire)) {
            return false;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for item_res in entries {
            let Ok(item) = item_res else {
                continue;
            };
            let Ok(ft) = item.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_file() && is_rescue_ignore_file(&item.file_name()) {
                return false;
            }
            count += 1;
            if count > threshold {
                return true;
            }
            if ft.is_dir() {
                stack.push(item.path());
            }
        }
    }
    false
}

fn is_rescue_ignore_file(name: &OsStr) -> bool {
    name.to_str().is_some_and(|s| {
        s.eq_ignore_ascii_case(".ignore") || s.eq_ignore_ascii_case(".repomixignore")
    })
}
