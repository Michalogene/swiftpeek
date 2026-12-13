# Handoff — Stage 8a: Windows app, named-pipe IPC, MCP bridge and hot reload

## Summary
SwiftPeek now has its human face. `swiftpeek [file.swift]` opens a floating, always-on-top,
per-pixel-alpha iPhone window (procedural device frame, hover toolbar, input, clipboard,
drag-and-drop) that reloads on save **keeping the preview's state** by view identity and keeps
the last good render, with a banner, when a save breaks the file. One app instance runs per
user; `swiftpeek mcp` is now a thin bridge that launches it when needed and forwards every tool
call over a per-user named pipe, so the person and any number of agents share one preview.
`swiftpeek mcp --headless` is unchanged.

Stage 8 was split (CLAUDE.md allows it): **8a** (this part) is the app, IPC, bridge, watcher
and hot reload, with automated tests; **8b** is `swiftpeek setup` / `doctor`, the MCP Inspector
check (needs the maintainer's OK to download it), budget measurements on a release build and
the manual checklist. Stage 8's "Done when" is therefore **not** claimed yet; the automated
part ("e2e via bridge green") is.

## Delivered
- **Engine** (`crates/engine`): `EngineHandle<E = Engine>` queues boxed jobs — `call`
  (`Request` → `Outcome`), `run` (closure, blocking), `post` (fire and forget) — all under
  `catch_unwind` + `Execute::recover`; `spawn_with_hook` runs a hook after every job.
  `Engine::view()` (display list, generation, stale message, device, appearance, file, root,
  title, previews, editing) and `Engine::input()` (`Tap`, `Drag`, `Wheel`, `Text`, `Key`) for
  the window; `Engine::reload()` for the watcher. `open_preview` on the same request adopts
  the old state (`state: {kept, reset}`) and checks last-good-render **before** preview
  selection. `screenshot { frame: true }` draws the device.
- **Hot reload with state** (`crates/interp/src/port.rs`, `crates/runtime`):
  `Interp::port_value` (types by name, fields by name, objects / cells memoized, bounded) and
  `same_shape`; `UiState.initials` (initial-value source per identity path and property),
  `Session::adopt_state`, `Builder::restore_state`; `@AppStorage`, tabs, disclosure, scroll,
  focus, carets, `onAppear` bookkeeping carried over. `reset_state` now re-evaluates the root
  preview (fixes root `@State` not being reset — Stage 6 bug).
- **Device frame** (`crates/runtime/src/bezel.rs`): body, side buttons, screen mask from the
  device profile; `framed`, `overlay`, stale `banner`, `message_screen` ("Open a SwiftUI
  file", "No preview"). Goldens `fixtures/goldens/bezel/iphone-16-pro.png`, `iphone-se-3.png`.
- **Protocol**: `screenshot.frame`; `protocol::wire` (v1: `hello`, `call`, `show`, `quit`,
  outcomes with base64 PNGs); `base64_decode`.
- **MCP**: `Backend::call_tool(tool, args, request)` so a backend can forward the raw call;
  server instructions mention the window.
- **shell-win** (only `unsafe` crate): `instance` (user SID, mutex / pipe names,
  `SWIFTPEEK_INSTANCE` suffix, `SingleInstance`), `pipe` (protected DACL user + SYSTEM,
  reject remote clients, first-instance flag), `client` (connect with retry on busy / not yet
  created), `bridge` (launch detached with non-inheritable std handles, `hello` version check,
  one retry), `watch` (`ReadDirectoryChangesW` overlapped + stop event, 25 ms debounce, 250 ms
  max, overflow = change), `clipboard` (`CF_DIB` over white + registered `PNG`; text),
  `app` (instance, pipe threads, engine hook producing frames, watcher manager following the
  project root), `window` (layered popup, per-monitor-v2 DPI, zoom, toolbar on hover, menu,
  shortcuts, input mapping, IME text via `WM_CHAR` surrogates, drag by bezel, drop, placement
  on the monitor under the mouse, fitted to its work area).
- **CLI** (`crates/swiftpeek`): `swiftpeek [file]` (hand over to the running app or launch it),
  `swiftpeek app [file]` (in-process), `swiftpeek quit`, `swiftpeek mcp` (bridge on Windows,
  headless elsewhere), help updated. Env: `SWIFTPEEK_INSTANCE`, `SWIFTPEEK_HIDDEN=1`.
- **Tests**: engine `hot_reload_keeps_state_by_identity`, `hot_reload_keeps_observable_objects`,
  `framed_screenshots_and_window_input`; runtime `device_frames_match_their_goldens`,
  `overlay_composites_straight_alpha`; protocol wire / base64 tests; shell-win 8 tests
  (names, mutex exclusivity, pipe round trip + name squatting refused + not found, debounced
  atomic save, relevance filter, placement clamp, toolbar icons); `tests/app_e2e.rs` (real
  binary): `bridge_launches_and_shares_the_app` (launch on first call, framed screenshot,
  typing and tapping, a second bridge sees the same generation, structured errors, quit and
  relaunch) and `watcher_hot_reloads_and_keeps_state` (save → reload with state, broken save →
  stale, hand-over of another file).
- **Docs**: ADR-0012, ARCHITECTURE §4.9 / §4.10 status, `docs/mcp.md` (bridge, `frame`,
  `state`, reload rules, `app.*` / `ipc.invalid` codes), README "What works today".

## Decisions and ADRs
- **ADR-0012** — window as a second engine client; state porting rules; last-good-render
  before preview selection; procedural device frame; single instance + pipe security + wire
  format; bridge launch and handle inheritance; watcher without `notify`; window design.
- No new third-party dependency (only more `windows-sys` features). The `notify` crate planned
  in ARCHITECTURE §4.9 was not needed.

## Deviations from the plan
- Stage split into 8a / 8b (see Summary).
- `swiftpeek` with no argument now opens the window (help: `--help`), as ARCHITECTURE §3 says.
- Momentum scrolling and animations are applied instantly in the window (the virtual clock
  settles them); real-time animation frames are not shown.
- Navigation pushed through links and presentations is reset on reload (destinations are
  closures of the old program); `@State` inside pushed screens is therefore reset too.

## Known issues / debt
- **Not yet measured**: startup < 300 ms and idle CPU 0 % on a release build (8b). Debug
  indications: `swiftpeek file.swift` → "running" in ~1.05 s including the detached launch and
  the first open; idle CPU 0.000 s over 5 s with the window shown; working set ~48 MB.
- MCP Inspector check (moved from Stage 7) still pending the maintainer's OK for `npx`.
- Manual checklist not run (hover toolbar, drag, IME candidate window, clipboard in other
  apps, DPI change across monitors, Ctrl+wheel zoom). A first visual check showed the window
  opened off the bottom of a smaller second monitor; fixed (placement on the monitor under the
  mouse, fit to height, clamp on resize) and re-checked.
- The IME composition window is not positioned at the caret (`ImmSetCompositionWindow`).
- Window drag-to-scroll converts points with the unsnapped bezel geometry (≤ 1 px offset).
- A tool call retried after a lost pipe connection may repeat an action that already ran.
- Without `root`, `open_preview` detects the project root by walking up to a `.git`/package
  marker; opening a fixture inside this repository therefore indexes the whole repository
  (warnings in the counts). Pre-existing behaviour.
- Linux / macOS: the window, pipe and watcher are Windows-only; other platforms fall back to
  headless (`cfg(windows)` gates), unverified in CI.

## Metrics (Windows 11, Rust 1.100.0, debug)
- Tests: **682 passed**, 2 ignored, 0 failed (`cargo test --workspace`); new this stage: 18
  (engine 3, protocol 4, runtime 2, shell-win 7, app e2e 2). `app_e2e` 4.5 s, `mcp_e2e` 0.9 s.
- Code: +5.3 k lines (shell-win ~2.9 k, of which `window.rs` 1.3 k).
- fmt, clippy `-D warnings`: clean.

## Pointers for Stage 8b
1. `swiftpeek setup claude|cursor|codex`: write the MCP entry `{"command": "<abs path to
   swiftpeek.exe>", "args": ["mcp"]}` idempotently, show the diff, never overwrite silently
   (ARCHITECTURE §3 / §7); `swiftpeek doctor`: version, instance / pipe reachability
   (`Bridge::new(...).ensure()` without launching), project root of a given file, fonts, agent
   configs found.
2. MCP Inspector: ask the maintainer before running
   `npx @modelcontextprotocol/inspector --cli target/debug/swiftpeek.exe mcp --headless --method tools/list`
   and the same without `--headless` (bridge; use `SWIFTPEEK_INSTANCE` to stay apart).
3. Budgets: release build only for measuring (`CARGO_BUILD_JOBS=4 cargo build --release -p
   swiftpeek`); time `swiftpeek app` to first `UpdateLayeredWindow` (add an opt-in timing log
   in `shell-win/src/app.rs`), idle CPU with `Get-Process` over ≥ 10 s, size report.
4. Manual checklist: write it in `docs/` (window, toolbar buttons, shortcuts, drag, wheel,
   IME, clipboard, drop, DPI across monitors, hot reload with state, broken save banner,
   bridge with two agents) and run it.
5. Code map: `crates/shell-win/src/{app,window,bridge,watch,pipe,instance,client,clipboard}.rs`,
   `crates/engine/src/engine.rs` (`view`, `input`, `reload`, `keep_if_broken`),
   `crates/interp/src/port.rs`, `crates/runtime/src/{bezel,build}.rs` (`restore_state`).
