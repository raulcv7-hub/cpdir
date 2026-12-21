# Changelog

All notable user-facing changes to `cpdir` are documented in this file.

## [2.0.0] - 2026-12-21

### Breaking Changes

- Removed the `--abs-path` CLI flag and the `[p]` TUI toggle; normalized `root_path` is now always emitted on `<context_summary>`.
- Removed Vim navigation aliases (`j`, `k`, `h`, `l`, `q`, `u`, `i`, `n`, `d`, `s`, `g`) in favor of unified arrow, number (`1`–`5`), `Tab`, `Space`, `f`/`F`, and `c` controls.
- Rebound `Enter` in `[1] Tree` to fold/unfold directories and `c` to copy XML to the clipboard.

### Added

- Split dashboard layout at `>= 95x24` showing `[1] Tree` on the left alongside persistent `[2] Excluded`, `[3] Discarded`, `[4] Secrets`, and `[5] Git` boxes with dynamic focus expansion, plus a single-pane tabbed fallback on smaller terminals and a one-line borderless keybar.
- Multi-step selection undo (`Ctrl+Z`, up to 50 steps) and a confirmation guard before copying more than 500,000 tokens.
- Post-copy summary dialog (`Copied to Clipboard`) with token breakdown, payload size, heaviest files, and memory status, plus a recoverable `Copy Failed` dialog that preserves manual selections.
- `.repomixignore` evaluation at `.ignore` priority and automatic inheritance of parent Git repo ignore rules when launching inside a subfolder.
- Live Git history depth selector (`Full`, `50`, `OFF`) with local branches, `HEAD` SHA, commit-history timeout fallback, persistence per folder, and explicit `Not a Git repository` / `git not installed` diagnostics.

### Changed

- Startup skips reading and tokenizing ignored files until selected, and keeps ignored directories over 250 entries visible and deferred inside `[1] Tree`.
- `[3] Discarded` keeps pruned directories as single toggleable `[x]`/`[ ]` rows without flooding the list with internal binary blobs; unchecking detaches the subtree and clears its selections.
- Pruned directory mounting and Git panel preview render lazily without eager full-repository reads or off-screen commit formatting.

### Fixed

- Added a panic hook in `TerminalGuard` so raw mode and alternate screen restore before printing unexpected panic traces to `stderr`.
- Preserved detached subtree isolation across `Ctrl+Z` undo and pre-copy file hydration.
