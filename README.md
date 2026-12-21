# cpdir

Pick the files and Git history you want from a Windows folder, see the real `o200k_base` token count live, and copy clean XML directly to your clipboard for any LLM.

![Four-step cpdir workflow from opening a folder to pasting XML into an LLM](docs/assets/overview-workflow.svg)

Open `cpdir` from a terminal or Windows Explorer, trim what should stay out, and hit `c` to copy a single `<cpdir_context>` payload straight into your prompt.

## What it looks like

![cpdir split dashboard showing the directory tree on the left and Excluded, Discarded, Secrets, and Git panels on the right](docs/assets/tui-split-tree-focus.svg)

The tree sits on the left while Excluded, Discarded, Secrets, and Git stay visible on the right. Every toggle updates the live token count, `Ctrl+Z` undoes mistakes, and copying keeps the final stats on screen until you press a key or click.

## Quickstart

Download the latest Windows release into `%LOCALAPPDATA%\Programs\cpdir` and add it to your user `PATH`:

```powershell
irm https://raw.githubusercontent.com/raulcv7-hub/cpdir/main/scripts/install-windows.ps1 | iex
```

Or install from crates.io with Rust:

```powershell
cargo install cpdir-cli --locked
```

Stick to one install method so the two binary paths do not shadow each other when updating. Run `cpdir` inside any project folder, or pass a path like `cpdir C:\work\api`. For Explorer integration, updates, and clean removal, see [the workflow guide](docs/workflow.md).

## Why cpdir stays fast and safe

Startup opens the terminal right away and walks the folder in the background. Files matched by `.ignore`, `.repomixignore`, or `.gitignore` are never read or tokenized at launch, and large ignored folders stay collapsed in the tree so you can still expand one and rescue a file on demand.

Common build and dependency folders like `.git`, `node_modules`, and `target` are pruned up front. If you ever need something inside one, toggle it from Discarded to mount it into the tree as a collapsed folder without flooding the Discarded list with internal binary blobs, and uncheck it again to hide it cleanly.

Files over 50,000 tokens start deselected so a giant JSON dump never blows your budget. Potential credentials are flagged locally with `[!]`, copies over 500,000 tokens ask for confirmation, and only your manual overrides and Git mode preference are saved per folder under `%LOCALAPPDATA%\cpdir\state`.

## Documentation

- [How to use cpdir](docs/workflow.md) — Launching from Explorer or a terminal, reviewing what goes in, updating, and pasting into any chat.
- [TUI and XML reference](docs/tui-and-xml.md) — Panel layouts, keyboard and mouse controls, color cues, limits, and the XML schema.
- [Architecture](docs/architecture.md) — Arena tree design, lazy scanning, terminal guards, and Git process isolation.

## Development and license

Run the full check suite (formatting, Clippy pedantic lints, and all unit, TUI, and end-to-end tests) or build the release binary:

```powershell
task check
task build
```

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).