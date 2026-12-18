//! Individual hardened `git` CLI queries scoped to `prefix` inside the repository.

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crate::config::limits::{GIT_COMMAND_TIMEOUT_MS, GIT_FULL_HISTORY_TIMEOUT_MS};
use crate::domain::{
    GitBranchEntry, GitCommitEntry, GitDiffNumstatEntry, GitHotspotEntry, GitTagEntry,
};
use crate::git::context::GitContextConfig;
use crate::git::history_parser::{
    parse_branches, parse_hotspots, parse_recent_commits, parse_recent_tags,
};
use crate::git::runner::{GitRunError, run_git_hardened, run_git_hardened_with_timeout};
use crate::git::status_parser::{parse_branch_and_status, parse_diff_numstat};

pub(super) fn query_branch_and_status(
    git_bin: &Path,
    repo_dir: &Path,
    config: &GitContextConfig,
    prefix: &str,
    cancel: Option<&AtomicBool>,
) -> (String, Vec<String>) {
    let mut args = vec!["status", "--porcelain=v1", "-b"];
    if !prefix.is_empty() {
        args.extend(["--", "."]);
    }
    let Some(raw) = run_git_hardened(git_bin, repo_dir, &args, cancel) else {
        return ("unknown".to_owned(), Vec::new());
    };
    parse_branch_and_status(&raw, prefix, config.max_working_tree_lines)
}

pub(super) fn query_head_sha(
    git_bin: &Path,
    repo_dir: &Path,
    cancel: Option<&AtomicBool>,
) -> Option<String> {
    let raw = run_git_hardened(git_bin, repo_dir, &["rev-parse", "--short", "HEAD"], cancel)?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

pub(super) fn query_branches(
    git_bin: &Path,
    repo_dir: &Path,
    config: &GitContextConfig,
    cancel: Option<&AtomicBool>,
) -> Vec<GitBranchEntry> {
    if config.max_branches == 0 {
        return Vec::new();
    }
    let count_arg = format!("--count={}", config.max_branches);
    let fmt = concat!(
        "--format=%(HEAD)%1f%(refname:short)%1f%(objectname:short)",
        "%1f%(upstream:short)%1f%(upstream:trackshort)%00",
    );
    let Some(raw) = run_git_hardened(
        git_bin,
        repo_dir,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            &count_arg,
            fmt,
            "refs/heads",
        ],
        cancel,
    ) else {
        return Vec::new();
    };
    parse_branches(&raw, config.max_branches)
}

pub(super) fn query_diff_numstat(
    git_bin: &Path,
    repo_dir: &Path,
    config: &GitContextConfig,
    prefix: &str,
    cancel: Option<&AtomicBool>,
) -> Vec<GitDiffNumstatEntry> {
    if config.max_diff_numstat_lines == 0 {
        return Vec::new();
    }
    let mut head_args = vec!["diff", "HEAD", "--numstat", "--no-ext-diff", "--no-color"];
    if !prefix.is_empty() {
        head_args.extend(["--relative", "--", "."]);
    }
    if let Some(raw) = run_git_hardened(git_bin, repo_dir, &head_args, cancel) {
        return parse_diff_numstat(&raw, config.max_diff_numstat_lines);
    }

    // Fallback for unborn repositories that have no HEAD commit yet.
    let mut cached_args = vec![
        "diff",
        "--cached",
        "--numstat",
        "--no-ext-diff",
        "--no-color",
    ];
    if !prefix.is_empty() {
        cached_args.extend(["--relative", "--", "."]);
    }
    let Some(raw) = run_git_hardened(git_bin, repo_dir, &cached_args, cancel) else {
        return Vec::new();
    };
    parse_diff_numstat(&raw, config.max_diff_numstat_lines)
}

pub(super) fn query_recent_commits(
    git_bin: &Path,
    repo_dir: &Path,
    config: &GitContextConfig,
    prefix: &str,
    cancel: Option<&AtomicBool>,
) -> (Vec<GitCommitEntry>, bool) {
    if config.max_commits == Some(0) {
        return (Vec::new(), false);
    }
    let limit_arg = config.max_commits.map(|n| format!("-{n}"));
    let mut args = vec!["log"];
    if let Some(lim) = &limit_arg {
        args.push(lim.as_str());
    }
    args.extend(["--no-show-signature", "--format=%h%x1f%s%x1f%b%x00"]);
    if !prefix.is_empty() {
        args.extend(["--", "."]);
    }

    let timeout = if config.max_commits.is_none() {
        Duration::from_millis(GIT_FULL_HISTORY_TIMEOUT_MS)
    } else {
        Duration::from_millis(GIT_COMMAND_TIMEOUT_MS)
    };

    match run_git_hardened_with_timeout(git_bin, repo_dir, &args, timeout, cancel) {
        Ok(raw) => (
            parse_recent_commits(&raw, config.max_commit_body_chars, config.max_body_commits),
            false,
        ),
        Err(GitRunError::TimedOut) if config.max_commits.is_none() => {
            // Fall back to the 50 newest commits if full history exceeds the safety timeout.
            let mut fallback = vec![
                "log",
                "-50",
                "--no-show-signature",
                "--format=%h%x1f%s%x1f%b%x00",
            ];
            if !prefix.is_empty() {
                fallback.extend(["--", "."]);
            }
            let commits = run_git_hardened(git_bin, repo_dir, &fallback, cancel).map_or_else(
                Vec::new,
                |raw| {
                    parse_recent_commits(
                        &raw,
                        config.max_commit_body_chars,
                        config.max_body_commits,
                    )
                },
            );
            (commits, true)
        }
        Err(_) => (Vec::new(), false),
    }
}

pub(super) fn query_recent_tags(
    git_bin: &Path,
    repo_dir: &Path,
    config: &GitContextConfig,
    cancel: Option<&AtomicBool>,
) -> Vec<GitTagEntry> {
    if config.max_tags == 0 {
        return Vec::new();
    }
    let count_arg = format!("--count={}", config.max_tags);
    let Some(raw) = run_git_hardened(
        git_bin,
        repo_dir,
        &[
            "for-each-ref",
            "--sort=-creatordate",
            &count_arg,
            "--format=%(refname:short)%1f%(contents:subject)%1f%(contents:body)%00",
            "refs/tags",
        ],
        cancel,
    ) else {
        return Vec::new();
    };
    parse_recent_tags(&raw, config.max_tag_summary_chars)
}

pub(super) fn query_hotspots(
    git_bin: &Path,
    repo_dir: &Path,
    config: &GitContextConfig,
    prefix: &str,
    cancel: Option<&AtomicBool>,
) -> Vec<GitHotspotEntry> {
    if config.max_hotspots == 0 || config.hotspot_commit_window == 0 {
        return Vec::new();
    }
    let limit = format!("-{}", config.hotspot_commit_window);
    let mut args = vec![
        "log",
        limit.as_str(),
        "--no-show-signature",
        "--name-only",
        "--format=",
    ];
    if !prefix.is_empty() {
        // Scope hotspot commit history and emitted file paths strictly to the opened subfolder.
        args.extend(["--relative", "--", "."]);
    }
    let Some(raw) = run_git_hardened(git_bin, repo_dir, &args, cancel) else {
        return Vec::new();
    };
    parse_hotspots(&raw, config.max_hotspots)
}
