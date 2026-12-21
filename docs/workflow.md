# How to Use cpdir

The whole point of `cpdir` is staying in charge of what an AI chat actually sees from your codebase. Instead of pasting a giant repo and burning tokens on build output, logs, or secrets, you pick the exact files and Git history you want, check the real `o200k_base` token count live, and paste clean XML into any model.

## Step 1A: Open from Windows Explorer

If you browse folders in Explorer, you can add an optional right-click entry. It installs strictly under your user account (`HKCU\Software\Classes`), needs no admin rights, and appears in Windows 11 under Show more options.

![Opening cpdir from the Windows 11 Explorer context menu](assets/workflow-1-explorer-context-menu.svg)

To register the menu entry, or export a `.reg` file to inspect before touching the Registry, run one of these commands:

```powershell
cpdir install
cpdir install --export-reg cpdir-menu.reg
```

You can remove just the Explorer menu entry anytime with `cpdir uninstall`, adding `--yes` in scripts to skip the confirmation prompt. Explorer also wraps drive roots like `C:\` in awkward quotes when launching shell tools, and `cpdir` normalizes those automatically.

## Step 1B: Open straight from any terminal

You do not need any Registry keys to use `cpdir`. Run it directly from PowerShell, `cmd`, or Windows Terminal:

```powershell
cpdir
cpdir C:\work\my-project
cpdir -- install
```

Passing `--` lets you open a folder literally named `install` or `uninstall` instead of running the Registry subcommands.

![Running cpdir from a terminal through live progress to clipboard copy](assets/workflow-2-terminal-launch.svg)

Startup stays fast even in huge repositories because ignored files are never opened or tokenized on launch. Build caches and dependencies such as `.git`, `node_modules`, `target`, and `.venv` are pruned up front, while large ignored directories like `outputs/` stay collapsed right inside `[1] Tree` so you can expand them and pull in a single file whenever you need it.

Ignore rules follow `.ignore` first, then `.repomixignore`, then `.gitignore`. A `!` rule inside `.ignore` or `.repomixignore` rescues files matched by `.gitignore`, and opening `cpdir` inside a subfolder of a Git repo automatically inherits ignore rules from parent folders up to the repo root.

## Updating and uninstalling

Keep using whichever install method you chose originally (`install-windows.ps1` or `cargo install cpdir-cli --locked`) so two copies do not shadow each other in your `PATH`. The installer automatically refreshes an existing Explorer context-menu entry if one is already registered and warns if a duplicate `cpdir.exe` exists elsewhere.

From a cloned repo, you can remove both the installed binary and Explorer Registry keys cleanly in one step:

```powershell
.\scripts\install-windows.ps1 -Uninstall
```

Then run `.\scripts\install-windows.ps1` (add `-WithContextMenu` to register Explorer integration, or `-UseCargoInstall` to install into `.cargo\bin`) for a clean reinstall.

## Reviewing and tweaking before copying

Once the interface opens, `[1] Tree` sits on the left while `[2] Excluded`, `[3] Discarded`, `[4] Secrets`, and `[5] Git` stay visible on the right. Jump across boxes with `1`–`5`, `Tab`, or a mouse click, and press `Space` anywhere to toggle files, expand deferred folders, or switch Git history depth.

Several guardrails run automatically while you work:
- Files above 50,000 tokens start unchecked so oversized generated dumps do not eat your prompt budget.
- Heuristic secret scanning marks credentials with `[!]` while ignoring `.env.example`, templates, and lockfiles, and warns before copying any active flagged file.
- Each pruned folder in `[3] Discarded` stays a single toggleable row; pressing `Space` mounts it collapsed into `[1] Tree` without dumping internal binary files into Discarded, and pressing `Space` again detaches it and clears any selections inside.
- Trying to copy more than 500,000 tokens pops a confirmation listing the heaviest entries, and `Ctrl+Z` reverts accidental selection changes right away.
- Pressing `c` copies the XML inside the active TUI and leaves the summary report on screen until you press a key or click to exit.

Inside `[5] Git`, you can switch between `Full` history, the newest `50` commits, or `OFF`, watching the header token counter update immediately. Outside a Git repository or on a machine without `git` on `PATH`, the box stays visible to report that status and `<git_context>` is simply omitted on copy.

## Step 2: Paste into any LLM

When `cpdir` copies your selection, your clipboard holds a self-contained `<cpdir_context>` XML 1.0 document while `stdout` remains empty. File bodies live inside `CDATA` blocks with Windows `CRLF` line endings normalized to `LF`, so JSX, SVGs, shell scripts, and config files arrive verbatim without double-escaped `&lt;` or `&#xD;` token noise.

![Pasting the copied XML context into a neutral LLM chat composer](assets/workflow-3-clipboard-to-llm.svg)

Press `Ctrl+V` into any web chat, API playground, IDE assistant, or local model and write your question below it.

## Where to go next

- Read [the TUI and XML reference](tui-and-xml.md) for all panel states, keyboard shortcuts, mouse actions, colors, and the XML schema.
- Check [the architecture guide](architecture.md) to see how the arena tree, lazy scanner, and terminal guards work together.