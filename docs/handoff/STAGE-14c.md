# Handoff — Stage 14c: several sessions and windows

## Summary
Third and last part of Stage 14 (Real projects at scale). The engine now holds **several
preview sessions** (`s1`, `s2`…), each with its own preview, state, refs, generation and
environment, while the index and resources of a target are shared between the sessions that
preview it. Agents address sessions by id (the session opened last is the default, so clients
that ignore sessions behave as before), and the window app shows **one window per session**:
`swiftpeek <file>` opens or reuses the window of a file, Ctrl+N duplicates a preview, Ctrl+W
closes a window, and a save reloads only the windows whose target contains the changed file.
Decisions are in **ADR-0027**. Stage 14 is done.

## Delivered
- **Session ids** (`crates/protocol/src/lib.rs`): `SessionId` (`s<n>`, n > 0, at most 9
  digits), `Request { command, screenshot, session }` (`Request::new`, `.in_session`);
  `parse_request` reads `session` on every tool but `capabilities` / `list_sessions`;
  `open_preview` takes `new_session: true` (not with `session`); `close_session` requires
  `session`. Tool list (`tools.rs`): **15 tools** with `list_sessions` and `close_session`; the
  `session` schema is added to every addressed tool in one place.
- **Engine sessions** (`crates/engine/src/engine.rs`): `Engine` holds a `BTreeMap` of `Slot`s
  (one per session: active preview, refs, generation, device / scheme / Dynamic Type / locale /
  RTL / OS, reported diagnostics) plus the shared `Caches` (scopes by file, one
  `Arc<ProjectIndex>` and one `Assets` per scope, at most 32 scopes, pruned to those in use,
  and a reload `Batch` so sessions of one target refresh it once). API: `new_session`,
  `close_session`, `sessions`, `default_session`, `list_sessions`, `execute` (dispatch by
  `Request::session`, `session.not-found`; a failed open in a new session removes it and gives
  its id back), `input_to`, `view_of`, `hig_findings_of`, `accessibility_items_of`,
  `reload_session`, `sessions_affected_by`, `reload_changed(paths)`, `open_for_person(path)`.
  `View` carries its `session`; the open summary names the session; `get_ui_tree` / status JSON
  start with `session`.
- **Targeted reloads** (`crates/index/src/scope.rs`): `Scope::covers(path)` (manifests, a new
  `Package.swift` under the root, the scope's sources and resources; folder scopes cover their
  root; excluded paths never), ignoring `\\?\` prefixes.
- **Wire format v2** (`crates/protocol/src/wire.rs`): `ClientMsg::Open { path }` — the
  hand-over of `swiftpeek <file>` to the running app (`crates/swiftpeek/src/main.rs`).
- **Window app** (`crates/shell-win`): a message-only controller window
  (`WM_APP_SYNC` / `WM_APP_SHOW_ALL`) creates and destroys one layered window per session
  after each engine job (`publish` hook → `Shared.sessions`); per-window `WinShared` (frame,
  scale, overlay, inspector, drag queue); input and menu requests routed with `input_to` /
  `in_session`; titles `SwiftPeek — <file> [s1]`; new windows placed beside the others
  (`free_spot`); menu items "New window with this preview" (Ctrl+N), "Close window" (Ctrl+W),
  "Quit SwiftPeek (all windows)"; closing a window closes its session, closing the last one
  quits; MCP closing the last session leaves one empty window. One watcher per outermost
  project root (`outermost`), posting `reload_changed` with the changed paths.
- **MCP** (`crates/mcp`): instructions mention sessions; `docs/mcp.md` has a Sessions section,
  the new tools and `session.not-found`.
- **Bench** (`xtask/src/bench_project.rs`): "hot reload of two sessions of the target after an
  edit" (through `reload_changed`), a check that the second session reads nothing from disk,
  and the `--budget` rule p95 ≤ 1.6 × one-session p95 + 10 ms.
- **Docs**: ADR-0027; ARCHITECTURE §3 (sessions), §4.9, §4.10; `docs/mcp.md`;
  `docs/manual-checklist.md` (W2, W4/W5, W22 updated; W23–W26 multi-window); README
  (Ctrl+N / Ctrl+W); CHANGELOG.

## Decisions and ADRs
- **ADR-0027** — sessions owned by the engine (not the app), shared caches keyed by scope,
  default session = last *opened* (not last used, so a click in another window never retargets
  an agent), session ids never reused within a run, one engine thread for all sessions, one
  window per session, targeted reloads, wire v2, the two-session budget.
- `swiftpeek <file>` reuses the session already showing that file, else the empty default
  window, else opens a new one: a person editing several files gets one window each without
  piling up duplicates.

## Dependencies (lightness rule)
None added.

## Deviations from the plan
- No per-window process or thread: every session runs on the single engine thread (ADR-0027
  alternatives); a long evaluation in one window delays the others.
- The manual checklist rows W23–W26 were written but not run by hand in this session; the
  multi-window behavior is covered by `crates/swiftpeek/tests/app_e2e.rs` (two windows through
  the bridge, per-project watchers, hand-over reuse) and the shell-win unit tests.

## Known issues / debt
- Window positions are not remembered between runs; a new window goes at the top right, then
  left of the existing ones, then cascades when the row is full (`free_spot`).
- Generations are per session: an agent comparing generations must stay in one session.
- `list_sessions` reports each session's file, root, preview, title, generation, device and
  appearance, but not its window state (pin, zoom, position: the app's, not the engine's).
- Still open from 14b / 14a / 13d: `whole_corpus_survives_tapping_everything` (~45 s in debug)
  dominates `cargo test`; reload with nothing changed ~63 ms on the 480-file bench (warm
  resource listings); no EXIF orientation, HEIC undecoded; remote packages never fetched;
  prominent confirmation items, bottom toolbar inside a `TabView`, per-OS device profiles,
  `swiftpeek.exe app` sometimes outliving a test run, chart calibration, the interpreter
  `Double((i * 37) % 11 + 2)` fault, the Node 20 deprecation, the conformance handshake not
  yet run on macOS; `cargo-deny` not installed locally (CI only).

## Metrics (Windows 11, Rust 1.100.0, 2026-12-18)
- Tests: **915 passed**, 2 ignored, 0 failed (908 in 14b): new tests
  `sessions_are_addressed_by_id` (protocol),
  `a_scope_covers_its_sources_resources_and_manifests_only` (index),
  `sessions_are_independent_and_addressed_by_id`,
  `sessions_of_one_target_share_its_index_and_reload_together`,
  `a_person_opening_a_file_gets_the_window_showing_it` (engine),
  `new_windows_open_beside_the_others`, `watched_roots_are_the_outermost` (shell-win); the two
  app end-to-end tests now drive two windows / two projects (6.6 s). fmt and clippy
  `-D warnings` clean.
- Release `swiftpeek.exe`: **16 677 376 bytes (15.90 MiB)**, budget 20 MiB (ADR-0023);
  **+145 920 bytes (+143 KiB, +0.9 %)** over 14b (16 531 456).
- `target/release/xtask bench-project --budget` (400 screens, 480 files in scope, 450 catalog
  sets; 15 runs), passes: cold `open_preview` **392 ms** (budget 1 500); screenshot @3x 20 ms;
  reload with nothing changed 62.7 / 68.2 ms (median / p95); **reload after an edit of the
  previewed file 69.8 / 75.6 ms** (budget p95 150); another file 69.2 / 76.3 ms; a color set
  60.2 / 68.9 ms; **two sessions of the target after an edit 96.0 / 103.2 ms** (budget
  1.6 × 75.6 + 10 = 131 ms; the second session reads nothing from disk). Parts: cold index
  187 ms, refresh with nothing changed 3.8 ms, index clone 0.7 ms, resource scan cold 117 ms /
  warm 31 ms.

## Pointers for Stage 15 (Ecosystem & community)
1. Stage 15 scope (ROADMAP): docs site, agent skill / plugin packaging, VS Code extension,
   contribution guides for symbols and devices, issue triage automation.
2. The MCP surface to document and package is in `docs/mcp.md` (15 tools, sessions, error
   codes) and `crates/protocol/src/tools.rs` (the schemas are generated there: a docs site can
   render them from `swiftpeek mcp` `tools/list`).
3. A VS Code extension can drive the window app through the CLI (`swiftpeek <file>` opens or
   reuses a window, `swiftpeek quit`) or speak MCP; the wire format (ADR-0012, v2 since 14c)
   is internal and versioned — do not make the extension depend on it.
4. Contribution guides: symbols live in `crates/symbols/mapping.txt` (`cargo xtask symbols`),
   devices in `crates/devices` (13a); goldens and their bless commands
   are in CLAUDE.md.
5. Commits 13d (d33525a), 14a (40f2ede), 14b (f7fc5b2) and 14c are local only: push only with
   the user's OK.
