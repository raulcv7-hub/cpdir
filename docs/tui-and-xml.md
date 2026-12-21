# TUI and XML Reference

Technical lookup for the interactive panels, keyboard and mouse controls, visual weight palette, CLI behavior, and `<cpdir_context>` XML 1.0 format. See the [workflow guide](workflow.md) for a step-by-step walkthrough.

## UI Scenes and States

On terminals of at least 95 columns and 24 rows, `cpdir` splits the workspace into `[1] Tree` on the left and four always-visible boxes on the right: `[2] Excluded`, `[3] Discarded`, `[4] Secrets`, and `[5] Git`. Focusing any right-side box expands its height dynamically while keeping the remaining boxes visible.

![Split dashboard focused on the directory tree with all four right panels visible](assets/tui-split-tree-focus.svg)

Empty panels stay visible on purpose so you can tell at a glance that zero files were discarded, zero secrets matched, or that a folder is not a Git repository. When `[5] Git` is focused inside a repo, its history depth pills (`Full`, `50`, `OFF`) sit at the top of the panel above branch status, working-tree changes, and commit subjects.

![Split dashboard focused on Git alongside empty right-side panels and non-Git variants](assets/tui-split-git-and-empty.svg)

On terminals narrower than 95 columns or shorter than 24 rows, `cpdir` switches to a single-pane tabbed view (`[1] Tree`, `[2] Excluded`, `[3] Discarded`, `[4] Secrets`, `[5] Git`) above a one-line borderless keybar. Copying runs hydration and clipboard export inside the TUI, opening either `Copied to Clipboard` or a recoverable `Copy Failed` dialog that keeps every manual selection intact.

![Post-copy summary dialog, narrow single-pane tab fallback, and recoverable error dialog](assets/tui-copy-and-narrow.svg)

## Controls

### Keyboard

| Keys | Scope | Action |
| --- | --- | --- |
| `1` – `5` | Any pane | Focus `[1] Tree`, `[2] Excluded`, `[3] Discarded`, `[4] Secrets`, or `[5] Git` |
| `Tab` / `Shift+Tab` | Any pane | Cycle focus forward or backward across panes `1`–`5` |
| `Up` / `Down`, `PgUp` / `PgDn`, `Home` / `End` | Any pane | Move cursor or scroll the active list |
| `Left` / `Right` | `[1] Tree` / `[5] Git` | Collapse or jump to parent / expand folder; switch `Full`, `50`, or `OFF` in Git |
| `Space` | Any pane | Toggle selection, load deferred or pruned dir, unmount pruned dir, or cycle Git mode |
| `f` / `F` | `[1] Tree` | Toggle fold on current folder (`f`) or fold/unfold all loaded subfolders (`F`) |
| `a` | Any pane | Toggle all files between safe defaults and unselected |
| `Ctrl+Z` | Any pane | Undo last selection change (up to 50 steps) |
| `c` | Any pane | Copy strict XML 1.0 to the system clipboard |
| `Enter` | `[2]`–`[4]` / `[1]` / Dialogs | Reveal item in `[1] Tree`, fold/unfold folder in `[1]`, or confirm/retry dialog |
| `?` | Global | Toggle Help overlay |
| `Esc` | Global | Step back cleanly: close dialog -> return focus to `[1] Tree` -> quit |
| `Ctrl+C` | Global | Exit immediately without copying |

Confirmation dialogs also accept `x` on the secret guard to deselect every active `[!]` file in one shot. The `Copied to Clipboard` modal stays open until an intentional key press or left mouse click.

### Mouse

- Wheel Up / Down scrolls the currently focused pane (`[1]`–`[5]`).
- Left-clicking any pane focuses it (`[1]`–`[5]`).
- Clicking a row or fold chevron (`▸` / `▾`) in `[1] Tree` toggles selection or expands/loads the directory.
- Clicking a row in `[2]`–`[4]` toggles selection or mounts/unmounts a pruned folder.
- Clicking header counters (`Excluded`, `Discarded`, `Secrets`, `Git`) jumps straight to that box.
- Clicking Git pills (`Full`, `50`, `OFF`), keybar items, or dialog buttons runs that action right away.

## Colors and Guardrails

Directories render in bold sky blue when at least one descendant file is selected and muted slate blue when none are selected. Readable text files use green below 2,000 tokens, yellow below 15,000, orange below 50,000, and red at 50,000 or more (auto-deselected on startup). Uncounted ignored or lazy files display their disk size (`B`, `KB`, `MB`) instead of `(0)`.

Secret-flagged files render in purple with `[!]` whether active or dimmed, and highlighted cursor rows strip `DIM` styling so unselected filenames stay sharp. Discarded items render in slate gray with `[BIN]`, `[UTF8]`, `[>5MB]`, or `[ERR]`.

| Guardrail | Limit | Purpose |
| --- | --- | --- |
| Binary / encoding probe | 8 KiB | Reject binary or corrupt files before buffering full payloads |
| Hard file read cap | 5 MiB | Prevent out-of-memory stalls on giant assets or minified bundles |
| Lazy ignored dir threshold | 250 entries | Keep huge ignored dirs collapsed in `[1] Tree` without startup stalls |
| On-demand dir scan cap | 2,000 entries | Bound manual loading of `[PRUNED]` and deferred folders |
| Inline memory cache | 64 KiB / 64 MiB | Evict unselected buffers above 64 KiB; cap selected inline RAM at 64 MiB |
| Massive copy prompt | 500,000 tokens | Warn with top heavy entries before copying huge contexts |
| Git query timeout | 4,000 ms / 8,000 ms | Abort stalled `git` calls; full history falls back to newest 50 on timeout |

## CLI and Exit Codes

Run `cpdir --help` for the built-in usage summary:

```text
cpdir [DIRECTORY]
cpdir install [--yes] [--export-reg <PATH>]
cpdir uninstall [--yes]
cpdir [-h | --help]
cpdir [-V | --version]
```

`stdout` stays empty across every command and error path; diagnostics and final summaries go strictly to `stderr`. Exit code `0` means XML was copied, the user cancelled cleanly, `--help`/`-V` printed, or `install`/`uninstall` succeeded. Exit code `1` indicates invalid flags, a non-directory path, non-interactive `stdin`/`stderr`, a fatal scan or clipboard failure, or running `install`/`uninstall` non-interactively without `--yes`.

## Output XML 1.0 Schema

```xml
<cpdir_context>
  <context_summary root="my-project" root_path="C:\dev\my-project" included_files="12" unselected_files="3" discarded_files="2" pruned_dirs=".git, node_modules, target" />
  <directory_structure>
    assets/logo.png [binary]
    empty_dir/
    logs/app.log [unselected: .gitignore] (4.2 KB)
    outputs/ [unselected: .gitignore, deferred]
    src/.env [unselected: .gitignore] (128 B) [!]
    src/main.rs
  </directory_structure>
  <git_context>
    <branch>main...origin/main [ahead 2] @ 66c3c09</branch>
    <branches count="2">
      * main (66c3c09) -> origin/main >
        feat/ui (a1b2c3d)
    </branches>
    <working_tree>
       M src/lib.rs
      ?? notes.md
    </working_tree>
    <working_diff_numstat count="1">
      +14 -3 src/lib.rs
    </working_diff_numstat>
    <recent_commits count="2">
      66c3c09 | feat: lazy ignore traversal
      a1b2c3d | fix: preserve empty directories
    </recent_commits>
    <recent_tags count="1">
      v1.0.0 | Initial release
    </recent_tags>
    <hotspots>
      src/lib.rs (9 commits)
    </hotspots>
  </git_context>
  <files>
    <file path="empty.txt"/>
    <file path="src/main.rs"><![CDATA[fn main() {}
]]]]><![CDATA[></file>
  </files>
</cpdir_context>
```

Non-empty `<file>` bodies are wrapped in `CDATA` with any literal closing token split safely across adjacent `CDATA` blocks. `CRLF` and lone `CR` line endings normalize to `LF`, illegal XML 1.0 control characters become `U+FFFD`, mounted `[PRUNED]` folders move from `pruned_dirs` into `<directory_structure>`, and `<git_context>` is omitted completely outside Git repositories, when `git` is missing, or when set to `OFF`.