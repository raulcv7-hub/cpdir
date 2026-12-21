# Architecture

How `cpdir` is organized internally so contributors can navigate the codebase without reading every module. For day-to-day usage and controls, see the [workflow guide](workflow.md) and the [TUI and XML reference](tui-and-xml.md).

## Pure Core, Thin Adapters

Pure domain logic stays cleanly separated from OS I/O, terminal drawing, Git subprocesses, and clipboard APIs. The arena tree, metric rollups, ignore precedence, BPE token counting, heuristic secret rules, XML escaping, and TUI state transitions run without side effects, while `application/` wires those pieces together at runtime.

```mermaid
flowchart TB
    BIN["main.rs (CLI entry)"] --> APP["application/ (Session, Loader, Loop, Export)"]
    APP --> TUI["tui/ (Input, State, View)"]
    APP --> SCAN["scanner/ (Walk, Probe, Lazy Rescan)"]
    APP --> GIT["git/ (Hardened Subprocesses)"]
    APP --> STATE["state/ (MemoryStore in %LOCALAPPDATA%)"]
    APP --> OUT["output/ (XML Writer, Clipboard)"]
    APP --> SEC["security/ (SecretScanner)"]
    APP --> TOK["tokens/ (o200k_base Counter)"]
    TUI --> DOM["domain/ (Arena Tree, Metrics, Undo, Git Models)"]
    SCAN --> DOM
    GIT --> DOM
    OUT --> DOM
    SEC --> DOM
    TOK --> DOM
    DOM --> CFG["config/ (Limits & Static Tables)"]
    BIN --> PLAT["platform/ (Optional HKCU Registry & .reg)"]
```

Notice in particular that `scanner/` never imports `tokens/`, `security/`, or `output/`. Inside `tui/`, dependencies flow strictly one way (`state/` <- `input/` <- `view/`), keeping hit-box layout math and state transitions testable in memory without touching a real terminal.

## Lazy Discovery and On-Demand Hydration

Walking a large repository used to stall when every ignored file was opened and tokenized upfront. Now startup skips ignored reads almost completely and loads file contents only when a file is selected for output.

```mermaid
flowchart LR
    WALK["Read DirEntry + Metadata"] --> PRUNE{"Unconditional build/VCS?"}
    PRUNE -- "Yes (.git, target, node_modules)" --> PDIR["Record PrunedDir (0 reads inside)"]
    PRUNE -- "No" --> IGN["IgnoreRuleStack (.ignore > .repomixignore > .gitignore)"]
    IGN -- "Ignored dir > 250 entries" --> LAZY["Add collapsed LazyIgnored dir in Tree"]
    IGN -- "Ignored file" --> UNCOUNT["Store byte_len + Uncounted (0 opens, 0 BPE)"]
    IGN -- "Included file" --> PROBE["8 KiB Probe + rayon o200k + SecretScanner"]
    LAZY -- "Expand / Space" --> ONDEMAND["Scan subtree up to 2,000 entries"]
    UNCOUNT -- "User selects" --> HYDRATE["Read, scan secrets, count tokens live"]
```

On Windows NTFS, directory enumeration reuses file sizes and OneDrive cloud-placeholder attributes straight from directory entries instead of issuing separate stat calls per file. Large unselected buffers over 64 KiB are evicted right after tokenization and hydrated again only on copy.

Mounting a `[PRUNED]` directory from `[3] Discarded` runs `scan_pruned_dir_lazy` (structure only, zero file reads) and tracks `PrunedMountState` (`Unmounted | Detached | Mounted`). Unmounting detaches the subtree from its parent and resets its internal selections in `O(1)` without shifting arena `NodeId` handles, while internal binary blobs stay hidden from `[3] Discarded`.

## TUI Lifecycle and Terminal Guards

Startup enters the alternate screen immediately and spawns filesystem discovery alongside background Git extraction, so `Esc` or `Ctrl+C` cancels cleanly mid-scan. Inside the event loop, rendering reads `&TuiAppState` immutably while recording hit-boxes in `&mut TuiViewportAreas`, and `[5] Git` formats only the commit and status lines visible inside its current viewport (`O(viewport)` instead of allocating the full history each frame).

```mermaid
stateDiagram-v2
    [*] --> Loading
    Loading --> Workspace: Discovery ready (Git attaches async)
    Loading --> [*]: Esc / Ctrl+C
    Workspace --> Workspace: 1-5 / Tab / Space / f / F / Ctrl+Z
    Workspace --> ConfirmEmpty: c with 0 files
    Workspace --> ConfirmSecrets: c with active [!]
    Workspace --> ConfirmMassive: c with > 500k tokens
    ConfirmEmpty --> Exporting: Enter / click Confirm
    ConfirmSecrets --> Exporting: Enter / click Confirm
    ConfirmSecrets --> Workspace: x excludes flagged / Esc
    ConfirmMassive --> Exporting: Enter / click Confirm
    Workspace --> Exporting: c with no warnings
    Exporting --> CopySuccess: Clipboard OK
    Exporting --> CopyError: Hydration or OpenClipboard error
    CopyError --> Workspace: Esc preserves selection
    CopyError --> Exporting: Enter / click Retry
    CopySuccess --> [*]: KeyPress or Click
```

Running export inside the event loop preserves manual selections if a selected file vanishes or `OpenClipboard` is temporarily locked. On large trees above 800 nodes, live XML structure envelope tokens are cached between toggles while `export_clipboard` always computes the exact `o200k_base` count on copy.

## Key Invariants

- Arena ordering without recursion: `DirectoryTree` stores nodes flat in a `Vec` where every parent precedes its children; rollups, overrides, and reachability masks walk iteratively so 3,000-level nested Windows trees never overflow the stack.
- Custom iterative walker: `scanner/` avoids `ignore::WalkBuilder` because excluded files and deferred folders (`outputs/`) must stay visible in the tree and rescuable via `.ignore` or `.repomixignore` `!` rules.
- Hardened Git execution: every `git` subprocess neutralizes hooks, external diffs, GPG signing, `fsmonitor`, interactive prompts, and LFS filters, drains `stdout` and `stderr` concurrently to avoid pipe deadlocks, and falls back from full history to 50 commits on timeout.
- Deterministic terminal recovery: both Cargo profiles enforce `panic = "unwind"`, and `TerminalGuard` installs a panic hook that disables mouse capture, leaves the alternate screen, and exits raw mode before printing any panic trace to `stderr`.
- Crate-wide safety lints: `unsafe_code` and `print_stdout` are forbidden so `stdout` stays empty across every command and error path.