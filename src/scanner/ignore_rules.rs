//! Hierarchical `.ignore` and `.repomixignore` over `.gitignore` rule evaluation across depths.

use std::path::{Path, PathBuf};

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};

use crate::domain::{NaturalExclusion, NaturalSelection};

/// Result of evaluating `.ignore`, `.repomixignore`, and `.gitignore` stacks for a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoreDecision {
    /// Entry is included by default (either unmatched or whitelisted via `!` rule).
    Included,
    /// Excluded by a `.ignore` rule at current or ancestor directory level.
    ExcludedByDotIgnore,
    /// Excluded by a `.repomixignore` rule at current or ancestor directory level.
    ExcludedByRepomixIgnore,
    /// Excluded by a `.gitignore` rule without an overriding `.ignore`/`.repomixignore` whitelist.
    ExcludedByGitIgnore,
}

impl IgnoreDecision {
    /// Converts the ignore decision into the domain's [`NaturalSelection`] baseline.
    #[must_use]
    pub const fn to_natural_selection(self) -> NaturalSelection {
        match self {
            Self::Included => NaturalSelection::Included,
            Self::ExcludedByDotIgnore => NaturalSelection::Excluded(NaturalExclusion::DotIgnore),
            Self::ExcludedByRepomixIgnore => {
                NaturalSelection::Excluded(NaturalExclusion::RepomixIgnore)
            }
            Self::ExcludedByGitIgnore => NaturalSelection::Excluded(NaturalExclusion::GitIgnore),
        }
    }
}

#[derive(Debug)]
struct IgnoreLayer {
    dot: Option<Gitignore>,
    repomix: Option<Gitignore>,
    git: Option<Gitignore>,
}

/// Depth-aligned stack of nested `.ignore`, `.repomixignore`, and `.gitignore` matchers.
#[derive(Debug)]
pub struct IgnoreRuleStack {
    layers: Vec<IgnoreLayer>,
    case_insensitive: bool,
}

impl Default for IgnoreRuleStack {
    fn default() -> Self {
        Self::new()
    }
}

impl IgnoreRuleStack {
    /// Creates an empty stack defaulting to platform path case sensitivity (`true` on Windows).
    #[must_use]
    pub fn new() -> Self {
        Self::with_case_sensitivity(cfg!(windows))
    }

    /// Creates an empty stack with explicit case-sensitivity control for deterministic tests.
    #[must_use]
    pub fn with_case_sensitivity(case_insensitive: bool) -> Self {
        Self {
            layers: Vec::new(),
            case_insensitive,
        }
    }

    /// Preloads ancestor ignore layers from an enclosing Git repository root down to `abs_root`'s
    /// parent so opening a monorepo subdirectory inherits root ignore rules without leaking
    /// unrelated folders outside `.git`.
    #[must_use]
    pub fn for_workspace_root(abs_root: &Path, case_insensitive: bool) -> Self {
        let mut stack = Self::with_case_sensitivity(case_insensitive);
        if abs_root.join(".git").exists() {
            return stack;
        }
        let Some(repo_root) = find_enclosing_git_root(abs_root) else {
            return stack;
        };

        let mut ancestors = Vec::new();
        let mut curr = abs_root.parent();
        while let Some(dir) = curr {
            ancestors.push(dir);
            if dir == repo_root {
                break;
            }
            curr = dir.parent();
        }
        for dir in ancestors.into_iter().rev() {
            stack.push_dir(dir);
        }
        stack
    }

    /// Returns the number of directory levels currently pushed onto the stack.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.layers.len()
    }

    /// Returns `true` when any active `.ignore` or `.repomixignore` layer contains a `!` whitelist.
    #[must_use]
    pub fn has_dot_ignore_whitelist(&self) -> bool {
        self.layers.iter().any(layer_has_whitelist)
    }

    /// Loads optional `.ignore`, `.repomixignore`, and `.gitignore` files inside `dir_path`.
    pub fn push_dir(&mut self, dir_path: &Path) {
        let dot = compile_ignore_file(dir_path, &dir_path.join(".ignore"), self.case_insensitive);
        let repomix = compile_ignore_file(
            dir_path,
            &dir_path.join(".repomixignore"),
            self.case_insensitive,
        );
        let git = compile_ignore_file(
            dir_path,
            &dir_path.join(".gitignore"),
            self.case_insensitive,
        );
        self.layers.push(IgnoreLayer { dot, repomix, git });
    }

    /// Pops the deepest directory layer upon leaving a directory subtree.
    pub fn pop_dir(&mut self) {
        self.layers.pop();
    }

    /// Evaluates `abs_path` prioritizing `.ignore` > `.repomixignore` > `.gitignore`.
    #[must_use]
    pub fn evaluate(&self, abs_path: &Path, is_dir: bool) -> IgnoreDecision {
        for layer in self.layers.iter().rev() {
            if let Some(matcher) = &layer.dot {
                match matcher.matched_path_or_any_parents(abs_path, is_dir) {
                    Match::Ignore(_) => return IgnoreDecision::ExcludedByDotIgnore,
                    Match::Whitelist(_) => return IgnoreDecision::Included,
                    Match::None => {}
                }
            }
            if let Some(matcher) = &layer.repomix {
                match matcher.matched_path_or_any_parents(abs_path, is_dir) {
                    Match::Ignore(_) => return IgnoreDecision::ExcludedByRepomixIgnore,
                    Match::Whitelist(_) => return IgnoreDecision::Included,
                    Match::None => {}
                }
            }
        }

        for layer in self.layers.iter().rev() {
            if let Some(matcher) = &layer.git {
                match matcher.matched_path_or_any_parents(abs_path, is_dir) {
                    Match::Ignore(_) => return IgnoreDecision::ExcludedByGitIgnore,
                    Match::Whitelist(_) => return IgnoreDecision::Included,
                    Match::None => {}
                }
            }
        }

        IgnoreDecision::Included
    }
}

fn find_enclosing_git_root(abs_root: &Path) -> Option<PathBuf> {
    for anc in abs_root.ancestors().skip(1) {
        if anc.join(".git").exists() {
            return Some(anc.to_path_buf());
        }
    }
    None
}

fn layer_has_whitelist(layer: &IgnoreLayer) -> bool {
    let dot_has = layer.dot.as_ref().is_some_and(|gi| gi.num_whitelists() > 0);
    let repomix_has = layer
        .repomix
        .as_ref()
        .is_some_and(|gi| gi.num_whitelists() > 0);
    dot_has || repomix_has
}

fn compile_ignore_file(
    dir_path: &Path,
    file_path: &Path,
    case_insensitive: bool,
) -> Option<Gitignore> {
    if !file_path.is_file() {
        return None;
    }
    let mut builder = GitignoreBuilder::new(dir_path);
    // Continue gracefully if an ignore file contains malformed pattern lines or unreadable globs.
    let _ = builder.case_insensitive(case_insensitive);
    let _ = builder.add(file_path);
    builder.build().ok()
}
