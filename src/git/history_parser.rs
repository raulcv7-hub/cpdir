//! Pure parsers for Git branches, commit logs, tag annotations, and hotspot counts.

use std::collections::HashMap;

use crate::domain::{GitBranchEntry, GitCommitEntry, GitHotspotEntry, GitTagEntry};

/// Parses NUL-delimited `git for-each-ref` branch records into [`GitBranchEntry`] items.
#[must_use]
pub(crate) fn parse_branches(raw: &str, max_branches: usize) -> Vec<GitBranchEntry> {
    if max_branches == 0 {
        return Vec::new();
    }
    let mut branches = Vec::new();
    for record in raw.split('\0') {
        let trimmed_rec = record.trim_matches(['\r', '\n']);
        if trimmed_rec.is_empty() {
            continue;
        }
        let mut parts = trimmed_rec.splitn(5, '\x1f');
        let is_current = parts.next().is_some_and(|mark| mark.trim() == "*");
        let name = parts.next().unwrap_or_default().trim();
        if name.is_empty() {
            continue;
        }
        let short_sha = parts.next().unwrap_or_default().trim().to_owned();
        let upstream = optional_trimmed(parts.next());
        let track = optional_trimmed(parts.next());
        branches.push(GitBranchEntry {
            name: name.to_owned(),
            short_sha,
            is_current,
            upstream,
            track,
        });
        if branches.len() >= max_branches {
            break;
        }
    }
    branches
}

/// Parses NUL-delimited `git log` records, retaining bodies only for the newest `max_body_commits`.
#[must_use]
pub(crate) fn parse_recent_commits(
    raw: &str,
    max_body_chars: usize,
    max_body_commits: usize,
) -> Vec<GitCommitEntry> {
    let mut commits = Vec::new();
    for record in raw.split('\0') {
        let trimmed_rec = record.trim_matches(['\r', '\n']);
        if trimmed_rec.is_empty() {
            continue;
        }
        let mut parts = trimmed_rec.splitn(3, '\x1f');
        let Some(short_hash) = parts.next() else {
            continue;
        };
        let subject = parts.next().unwrap_or_default().trim().to_owned();
        let raw_body = parts.next();
        let body = if commits.len() < max_body_commits {
            raw_body.and_then(|text| format_optional_summary(text, max_body_chars))
        } else {
            None
        };

        commits.push(GitCommitEntry {
            short_hash: short_hash.trim().to_owned(),
            subject,
            body,
        });
    }
    commits
}

/// Parses NUL-delimited `git for-each-ref` tag records into [`GitTagEntry`] items.
#[must_use]
pub(crate) fn parse_recent_tags(raw: &str, max_summary_chars: usize) -> Vec<GitTagEntry> {
    let mut tags = Vec::new();
    for record in raw.split('\0') {
        let trimmed_rec = record.trim_matches(['\r', '\n']);
        if trimmed_rec.is_empty() {
            continue;
        }
        let mut parts = trimmed_rec.splitn(3, '\x1f');
        let Some(name) = parts.next() else {
            continue;
        };
        let subject = parts.next().unwrap_or_default().trim();
        let body = parts.next().unwrap_or_default().trim();
        let combined = match (subject.is_empty(), body.is_empty()) {
            (true, true) => None,
            (false, true) => format_optional_summary(subject, max_summary_chars),
            (true, false) => format_optional_summary(body, max_summary_chars),
            (false, false) => {
                format_optional_summary(&format!("{subject} - {body}"), max_summary_chars)
            }
        };
        tags.push(GitTagEntry {
            name: name.trim().to_owned(),
            summary: combined,
        });
    }
    tags
}

/// Aggregates `git log --name-only` output into sorted file hotspot counts.
#[must_use]
pub(crate) fn parse_hotspots(raw: &str, max_hotspots: usize) -> Vec<GitHotspotEntry> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            *counts.entry(trimmed.to_owned()).or_insert(0) += 1;
        }
    }

    let mut spots: Vec<GitHotspotEntry> = counts
        .into_iter()
        .map(|(rel_path, commits)| GitHotspotEntry { rel_path, commits })
        .collect();
    spots.sort_by(|a, b| {
        b.commits
            .cmp(&a.commits)
            .then_with(|| a.rel_path.cmp(&b.rel_path))
    });
    spots.truncate(max_hotspots);
    spots
}

fn optional_trimmed(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn format_optional_summary(raw: &str, max_chars: usize) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || max_chars == 0 {
        return None;
    }
    if trimmed.chars().count() <= max_chars {
        return Some(trimmed.to_owned());
    }
    let mut clipped: String = trimmed.chars().take(max_chars).collect();
    clipped.push_str("...");
    Some(clipped)
}
