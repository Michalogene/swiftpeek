# Handoff — Stage 8b: agent setup, doctor, budgets and manual checklist

## Summary
Stage 8 is complete. `swiftpeek setup claude|cursor|codex` registers SwiftPeek as an MCP server
in each agent's own configuration file — idempotently, showing a unified diff, never replacing
a different entry without `--force`, and without disturbing a single other byte of the file.
`swiftpeek doctor` checks the version, the engine (an in-memory render), the running app
(without launching it) and every agent configuration it finds. The MCP Inspector CLI drives
both `swiftpeek mcp --headless` and the bridge. On a release build, the first preview frame is
on screen 187–225 ms after the app process starts (budget 300 ms) and the idle app uses 0 % CPU;
reaching that budget took two fixes on the startup path (ADR-0013 §6). The window's manual
checklist (`docs/manual-checklist.md`) was written and run; it found three bugs, all fixed with
tests.

## Delivered
- **`swiftpeek setup <claude|cursor|codex> [--project] [--dry-run] [--force]`**
  (`crates/swiftpeek/src/setup.rs`, ADR-0013): entry `{"command": "<abs path of
  swiftpeek.exe>", "args": ["mcp"]}`.
  - Claude Code: `~/.claude.json` (`$CLAUDE_CONFIG_DIR`), or `.mcp.json` with `--project`.
  - Cursor: `~/.cursor/mcp.json`, or `.cursor/mcp.json` with `--project`.
  - Codex: `~/.codex/config.toml` (`$CODEX_HOME`), table `[mcp_servers.swiftpeek]`.
  - Format-preserving JSON / TOML splicing (indent unit, CRLF, BOM, key order, comments in
    TOML kept), atomic write (temp file + rename), re-parse check before writing.
  - Exit codes: unchanged / written 0, a different entry without `--force` 1, a file that
    cannot be edited safely 2 (the entry to add by hand is printed).
- **`swiftpeek doctor [--json] [file.swift]`** (`crates/swiftpeek/src/doctor.rs`): `version`,
  `platform`, `engine` self-test (text + SF Symbol pixels), `app` (pipe connect with zero
  timeout, `hello` within 3 s, version / wire mismatch → warning), Claude Code user / local /
  project, Cursor user / project, Codex user, optional `file` check. Exit 1 on failures.
- **Startup timings** (`SWIFTPEEK_TIMING=1` → stderr, `=<path>` → appended to a file):
  milestones from process creation (`GetProcessTimes`), `swiftpeek_shell_win::timing`.
- **Startup path** (ADR-0013 §6): engine sessions no longer rasterize
  (`Session::set_rasterize(false)`; changes detected on the view tree + `DisplayList:
  PartialEq`); the window placement (monitor, work area, DPI, fit zoom) is computed before
  `CreateWindowExW`, so the engine renders while the window is being created.
- **Fixes found by the checklist**:
  - a pushed screen now resigns the focused text field (`Session::push` → `focus(None)`, like
    UIKit): before, the first Esc after opening a detail went to the hidden field instead of
    going back;
  - Ctrl+wheel zoom reads `MK_CONTROL` from the message (the thread's key state can lag behind
    remote / injected input);
  - Ctrl+− / Ctrl+= / Ctrl+0 follow the keyboard layout (`zoom_shortcut`: the character the key
    types, or the key itself): on AZERTY `-` is the `6` key, so Ctrl+− did nothing except on the
    numeric keypad;
  - dropping a folder (or several items) did nothing, silently: `dropped_file` now takes the
    first Swift file, or the first Swift file with a preview inside a dropped folder.
- **MCP Inspector check** (Stage 7 + 8 gate), `@modelcontextprotocol/inspector@2.19.0`, run with
  the maintainer's OK:
  - `--cli <exe> mcp --headless --method tools/list` → the 12 tools; `tools/call open_preview`
    → generation 1, `isError: false`;
  - bridge (`-e SWIFTPEEK_INSTANCE=inspector-8b -e SWIFTPEEK_HIDDEN=1`, no `--headless`):
    `tools/list` (12), `open_preview`, then `screenshot` with `frame: true` from a second
    bridge process → same app, same generation; `doctor` saw the app; `quit` closed it.
- **Docs**: ADR-0013, `docs/manual-checklist.md`, `docs/mcp.md` (setup / doctor, manual JSON and
  TOML entries, Inspector commands), ARCHITECTURE §4.9 / §7, README.
- **Tests**: `setup.rs` 18 unit tests (JSON/TOML insert / replace / refuse, CRLF, BOM, tabs,
  inline tables, multi-line arrays, diff), `doctor.rs` 5, `tests/setup_doctor.rs` 5 e2e (temp
  home: idempotence, refusal, `--dry-run`, `--force`, project scopes, Codex + `CODEX_HOME`,
  invalid JSON, `doctor --json` without launching the app, `doctor` seeing a hidden running
  app), runtime 2 (rasterization off, push resigns focus), shell-win 2 (zoom shortcuts, dropped
  folders).

## Manual checklist results (2026-12-13, debug build, Windows 11, two monitors)
| # | Result |
|---|---|
| W1 Launch | pass — top-right of the monitor under the mouse, inside the work area |
| W2 Single instance | pass — second `swiftpeek <file>` handed over (generation 2), window focused |
| W3 Toolbar hover | pass |
| W4 Toolbar buttons | pass — previews menu, device (iPhone SE ↔ 16 Pro), appearance, reset, pin, zoom −/+, close |
| W5 Context menu | pass — all entries shown; device, always on top, actual size tried |
| W6 Shortcuts | pass — Ctrl+D, Ctrl+R, Ctrl+T, Ctrl+C, Ctrl+=, Ctrl+− (after the AZERTY fix), Ctrl+0 (maintainer, AZERTY) |
| W7 Drag | pass (maintainer) |
| W8 Tap | pass |
| W9 Scroll | n/a by hand — the fixture's list does not scroll; wheel / drag scrolling covered by engine and interaction tests |
| W10 Ctrl+wheel | pass after fix — verified with a real `WM_MOUSEWHEEL` + `MK_CONTROL` (363×751 → 324×670 and back) |
| W11 Text | pass — accents, Backspace, Home, insertion |
| W12 IME | n/a — no IME installed on the test machine; still open for a later pass |
| W13 Clipboard | pass — Ctrl+C gives a 1206×2622 image; Ctrl+V typed "Pain doré" into the field |
| W14 Drop | pass after fix (maintainer) — a dropped folder did nothing; now opens its first Swift file with a preview |
| W15 Navigation + Esc | pass after fix |
| W16 DPI | pass (maintainer) — dragged from the small to the large monitor: resized, same proportions, sharp |
| W17 Hot reload | pass — title edit reloaded, tasks kept |
| W18 Reload reset | pass — only the changed `@State` reset |
| W19 Broken save | pass — banner "Showing the last good render", removed after the fix, state kept |
| W20 Two agents | pass — two Inspector bridge processes drove the same app |
| W21 Idle | pass — 0.000 s CPU over 15 s (release) |
| W22 Quit | pass — `swiftpeek quit` / toolbar close; `doctor` then reports "not running" |

## Decisions and ADRs
- **ADR-0013** (new): setup writes the agents' files itself (no `claude mcp add`), never
  silent / idempotent, format-preserving textual edits without a new dependency, `doctor` reads
  and never acts, opt-in startup timings, and the startup path changes (§6).
- `serde_json` moved from dev-dependencies to dependencies of `crates/swiftpeek` (already in the
  tree through `crates/mcp`; no new crate).

## Deviations from the plan
- The 8a pointer suggested delegating Claude Code to `claude mcp add`; setup edits
  `~/.claude.json` directly (ADR-0013 §1).
- The startup budget was not met as delivered by 8a (first preview frame 305–346 ms); the two
  startup fixes are architectural and are recorded in ADR-0013 §6 rather than a new ADR.
- Drag, drop, DPI across monitors and Ctrl+0 on a physical keyboard cannot be driven by the
  automation tool used for the checklist (the desktop under the pointer is off limits); the
  maintainer ran them. IME (W12) is not applicable on this machine (no IME installed).

## Known issues / debt
- "Actual size" (Ctrl+0, zoom 1.0) can be taller than the work area on a small or scaled
  monitor (the top-left corner stays visible); a "fit" zoom entry could replace it.
- Sheets do not resign the focused field (only `push` does); a hidden field under a sheet can
  still take Esc.
- The IME candidate window may show away from the caret (unchanged from 8a); IME input was
  not checked by hand in 8b (no IME on the test machine).
- A debug build feels laggy when typing in the window (unoptimized rasterization, ~1–2 s for
  13 keys); the release build is fluid (maintainer). Always judge responsiveness on release.
- A drop with nothing Swift in it is only logged; the window shows no message.
- The launcher round trip (`swiftpeek <file>` until it returns, PowerShell-measured) is
  256–355 ms; the app itself is within budget. Process creation of a 14 MB executable dominates.
- Claude Code may rewrite `~/.claude.json` from a stale copy while it runs; the reload hint says
  to restart it and `doctor` shows whether the entry is there.
- Scoop / winget installs may want `setup --exe <shim>` so the entry survives upgrades (Stage 9).
- `doctor <file>` counts syntax errors over the whole project, not only the given file.

## Metrics (Windows 11, Rust 1.100.0)
- Tests: **714 passed**, 2 ignored, 0 failed (`cargo test --workspace`, debug); new this
  stage: 32. `setup_doctor` e2e 15 s (it starts a hidden app).
- fmt, clippy `-D warnings`: clean.
- Release build: `swiftpeek.exe` 14 610 432 bytes (13.93 MiB, budget 15 MiB).
- Startup (release, launcher `swiftpeek <file>`, 6 runs, times from app process creation):
  main 23–30 ms, pipe 25–33 ms, window created 93–115 ms, first frame rendered 183–221 ms,
  **first preview frame presented 187–225 ms** (before the fixes: 305–346 ms).
- Idle: **0 % CPU** (0.000 s over 15 s), working set 26.0 MB (38 MB before the rasterization
  fix), private 8.3 MB, 10 threads.
- Headless MCP (release): `initialize` 13.7 ms, cold `open_preview` 71.4 ms, warm 5–7 ms,
  `tap` 0.1 ms, `screenshot` 12.6 ms. `doctor` engine self-test ~85 ms (release).
- Code: +3.3 k lines (`setup.rs` ~1.5 k with tests, `doctor.rs` ~0.6 k).

## Pointers for Stage 9
1. Live acceptance with Claude Code: `swiftpeek setup claude` from the installed binary, then
   both acceptance scenarios (`fixtures/acceptance/`) driven by the agent through the bridge;
   fix what breaks. `swiftpeek doctor` is the first thing to ask users for in issues.
2. CI gates: size (`cargo xtask size-report … --budget-mb 15`), startup (`SWIFTPEEK_TIMING=<file>`
   on a release build, first preview frame < 300 ms) and idle CPU; the scratchpad scripts used
   here are summarized in this handoff's metrics (launcher + timing file, `Get-Process` CPU delta).
3. Packaging: zip, winget, Scoop (consider `setup --exe` for shims), signing; README GIF and
   60-second quickstart (`swiftpeek setup claude`, `swiftpeek <file>`).
4. Fuzz campaign and corpus extension (`target/release/xtask fuzz`); add the setup JSON / TOML
   scanners as fuzz targets (`setup::plan` must never panic on any input).
5. Known issues above (sheet focus, "actual size" taller than the work area, IME caret).
