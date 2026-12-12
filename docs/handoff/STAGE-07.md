# Handoff — Stage 7: Engine, MCP server & graceful degradation

## Summary
An AI agent can now drive SwiftPeek. `swiftpeek mcp --headless` is an MCP stdio server (12
tools) on top of an engine actor that owns the preview session on one large-stack thread,
settles every action, numbers settled states (`generation`) and answers with a semantic UI
tree (stable refs `e12`), compact UI diffs, inline PNG screenshots and structured diagnostics
linked to source lines and elements. Real-world code degrades gracefully: unsupported modules
are stubbed, unknown views / modifiers / assets become placeholders or are ignored with a
diagnostic, runtime faults stay local, a broken edit keeps the last good render, and an engine
panic is reported and recovered from.
**Done when is met** for the scripted part: both acceptance scenarios pass as MCP e2e tests
(`crates/swiftpeek/tests/mcp_e2e.rs`, the real binary over stdio). **The MCP Inspector check
was not run** (it needs downloading `@modelcontextprotocol/inspector` through `npx`, which
needs the maintainer's OK); see Deviations.

## Delivered
- **`crates/protocol`**: `Command` (12 tools), `Request { command, screenshot }`, `Outcome`
  (summary, data, PNGs, `is_error`), `Target` (ref, `id`, `text`, `role`+`name`, `point`),
  strict `parse_request` (unknown / ill-typed / out-of-range arguments → `ArgError`),
  `tool_specs()` (names, titles, descriptions, JSON Schemas), RFC 4648 `base64_encode`; 5 tests.
- **`crates/engine`**: `EngineHandle` (thread `swiftpeek-engine`, `FRONTEND_STACK_SIZE`, mpsc
  queue, `catch_unwind` → `engine.internal-error` + `Execute::recover` reopening the preview);
  `Engine` — `open_preview` (project root detection or `root`, preview by index / name, `view:`
  through an in-memory `#Preview`, fallback to the file's first `View` when it has no preview,
  reload with last-good-render `stale`), actions (`tap` with tappable ancestor / descendant,
  disabled → `reacted: false`; `type_text` on a target or the focused field; `press_key`;
  `scroll` by direction / amount or `to` an element, up to 30 steps; `navigate_back`;
  `set_environment` device / appearance, `dynamic_type` / `locale` reported as `ignored`;
  `reset_state`), settle (≤ 4 rounds while not idle), `generation` only on change, UI diff
  (≤ 25 entries), fresh diagnostics per action, `screenshot` (scale 2 default, `both`),
  `get_ui_tree` (root / depth / include frames, hidden, state, source, nodes), `get_diagnostics`
  (index + stale + render, deduplicated, sorted, filtered, `element` link), `capabilities`;
  `ui.rs` semantic classification, refs and diff; 9 tests (incl. a panicking engine).
- **`crates/mcp`**: synchronous JSON-RPC 2.0 server (`Server`, `Backend`, `serve`): handshake
  versions `2025-11-25`, `2025-06-18`, `2025-03-26`, `2024-11-05` and stateless `2026-07-28`
  (`server/discover`, `_meta` version, `resultType`, `ttlMs` / `cacheScope`, `-32022`), batches,
  notifications, 32 MiB cap, invalid UTF-8; 6 tests incl. 4 000 seeded mutated messages.
- **`crates/swiftpeek`**: `mcp --headless` (and `mcp` falling back to headless with a stderr
  note); e2e `tests/mcp_e2e.rs` (6): acceptance 01 light and dark step for step (taps, typing,
  submit, navigation, sheets, appearance), acceptance 02 (2 placeholders incl. the 220 pt Map,
  `import.unsupported`, `runtime.stubbed`, `asset.missing` at `StoreView.swift:24:17` linked to
  its element, buttons still work), stateless protocol without handshake, structured errors and
  survival, `scroll to` on a 40-row list.
- **Source locations**: `NativeValue::site` (interp) → `ViewNode::source` (`SourceLoc`) →
  file and range on rendering diagnostics (`view.*`, `asset.missing`, `symbol.*`), shown by
  `swiftpeek render` too.
- **Degradation**: stubbed-module modifiers are `runtime.stubbed` info and ignored; `@Query`
  is an empty array; new fixture `fixtures/degradation/` (SwiftData, Charts, PhotosPicker,
  UIImage, VideoPlayer, unknown view and modifier, missing asset, index out of range, infinite
  loop, force-unwrap of `nil`) with `EXPECTED.md`, covered by an engine test and syntax
  snapshots; `fixtures/acceptance/02_unsupported_apis/EXPECTED.md` updated to the real output.
- **Docs**: ADR-0011, new `docs/mcp.md` (versions, tools, targets, error codes),
  `docs/diagnostics.md` (source ranges, `runtime.stubbed` info, last good render),
  ARCHITECTURE §4.10 status, ROADMAP.

## Decisions and ADRs
| ADR | Decision |
|---|---|
| 0011 | Engine actor on a dedicated large-stack thread with panic recovery; `protocol` crate with strict hand-written parsing; `serde_json` (no derive) + own base64; synchronous dual-era MCP server (`rmcp` rejected: `tokio`); semantic elements with identity-stable refs and diffs; `generation` only on change; last-good-render; call sites as source locations; screenshot scale 2. |

Other decisions:
- A plain string target is a ref when it looks like `e<N>`, else a text.
- Text targets match exact visible text, then an element label, then a substring; several
  matches are always `target.ambiguous` with candidates.
- Refs are cleared when a different preview is opened, kept across reloads of the same one.
- `press_key` is an extra tool (not in §4.10) for return / escape / caret keys.
- Diagnostics already reported are not repeated in later action results (only fresh ones);
  `get_diagnostics` always returns all of them.

## Deviations from the plan
- **MCP Inspector not checked** (download needs the maintainer's OK). Command to run it:
  `npx @modelcontextprotocol/inspector --cli target/debug/swiftpeek.exe mcp --headless --method tools/list`
  (and the UI mode without `--cli`). Do it at the start of Stage 8 or 9.
- `screenshot.frame` (device bezel) is not implemented: the frame belongs to the Stage 8 window
  chrome.
- No `wait` tool: actions settle themselves on the virtual clock.
- `dynamic_type` other than `large` and `locale` other than `en_US` are accepted and reported
  in `ignored` (Stage 13).
- No coverage-guided fuzz target for the MCP layer; a seeded mutation test (4 000 messages) runs
  in `cargo test` instead.

## Known issues / debt
- An infinite loop in a view body costs ≈ 1 s per render in debug before `runtime.fuel` stops
  it (fixture `degradation`); release is much faster but not measured.
- Reloading rebuilds the session (state is lost); hot reload with state preservation is
  Stage 8.
- `UIPasteboard` writes are reported as a `runtime.stubbed` warning on first tap (could be info).
- Placeholders inside a `ScrollView` with no proposed height are 10 pt high.
- One engine thread serializes all clients; a slow render blocks the others.
- The `frame` of elements is in screen points of the current device; elements of covered
  navigation screens and hidden tabs are not listed.
- Linux goldens are still unverified.

## Metrics (Windows 11, Rust 1.100.0, debug)
- Tests: `cargo test --workspace` — 664 passed, 2 ignored (+23: protocol 5, engine 9, mcp 6,
  e2e MCP 6, minus the 3 placeholder tests of the former stub crates; 2 new syntax snapshot
  files for the degradation fixture); `cargo fmt --check`
  and `cargo clippy --workspace --all-targets -- -D warnings` clean.
- Goldens and runtime snapshots unchanged.
- Fuzz: `xtask fuzz --seconds 120 --jobs 2 --target all` (debug build, seed 1592614637, 76
  seed inputs incl. the degradation fixture): 11 084 inputs, 0 failures.
- Timings: the 6 MCP e2e tests (real debug binary over stdio, both acceptance scenarios step
  for step) run in 1.7 s; the engine tests in 2.5 s (the `degradation` fixture's fuel loop
  dominates).
- Size: not measured (no release build). New dependency: `serde_json` (already in the lock as
  a build dependency).
- Code: `crates/protocol` ≈ 1 090 lines, `crates/engine` ≈ 2 720, `crates/mcp` ≈ 660, e2e
  540.

## Pointers for Stage 8 (Windows app: floating iPhone, hot reload, IPC)
- The app's engine is the same `EngineHandle<Engine>`: the window becomes a second client of the
  actor (send `swiftpeek_protocol::Request`s, or add window-specific commands to `Execute`).
- The `swiftpeek mcp` bridge should forward the MCP JSON lines (or `Request` / `Outcome`) over
  the named pipe; `crates/mcp::Server` already takes any `Backend`, so the bridge can be a
  `Backend` that talks to the pipe. Plain `swiftpeek mcp` currently runs headless
  (`crates/swiftpeek/src/main.rs`, `mcp_command`).
- Hot reload: `Engine::open_preview` with the same path reloads; it keeps the last good render
  on syntax errors (`Active::stale`) but rebuilds the session, losing `@State`. State
  preservation needs a mapping of state cells by view identity across reloads.
- Run the MCP Inspector check (see Deviations).
- Keep `CARGO_BUILD_JOBS=4` and avoid release builds unless measuring the Stage 8 budgets
  (startup < 300 ms, idle CPU 0 %).
