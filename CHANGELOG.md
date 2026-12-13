# Changelog

All notable changes to SwiftPeek are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [0.1.0] — 2026-12-13

First public release: preview SwiftUI screens on Windows and let AI agents drive them.

### The window
- `swiftpeek <file.swift>` opens a floating, always-on-top iPhone window (iPhone 16 Pro,
  iPhone SE 3rd gen; light / dark) that reloads on save and keeps `@State` across reloads by
  view identity; a broken save keeps the last good render with a banner.
- Tap, scroll, type (the IME composition window follows the caret), Return / Escape /
  arrows, navigation back, clipboard copy of the screen and paste into fields, drag & drop of
  a Swift file or a folder, zoom (Ctrl+wheel, Ctrl+= / Ctrl+− / Ctrl+0, which fits the screen
  when actual size would not), per-monitor DPI.

### Agents (MCP)
- `swiftpeek mcp`: an MCP stdio server driving the window (started on demand, shared between
  the person and several agents); `swiftpeek mcp --headless` runs the same tools without a
  window. Tools: `open_preview`, `screenshot` (light, dark or both, with the device frame),
  `get_ui_tree`, `tap`, `type_text`, `press_key`, `scroll`, `navigate_back`,
  `set_environment`, `get_diagnostics`, `reset_state`, `capabilities` (see `docs/mcp.md`).
- `swiftpeek setup claude|cursor|codex` adds the server to Claude Code, Cursor or Codex,
  showing a diff and never overwriting a different entry without `--force`; `--exe` and the
  Scoop `current` path keep the entry valid across upgrades.
- `swiftpeek doctor` checks the engine, the running app and every agent configuration.

### The engine
- Error-tolerant Swift parsing (tree-sitter-swift), a total interpreter for the Swift that UI
  code uses, SwiftUI's runtime (state, observation, environment, navigation, presentations,
  focus, virtual time) and layout, Inter text and 1 310 SF Symbol equivalents (Phosphor,
  Lucide), deterministic CPU rendering.
- Graceful degradation: `import UIKit` / `MapKit`, unknown views and modifiers, missing assets
  and runtime faults render as placeholders with structured diagnostics; nothing crashes.
- `Circle().trim(from:to:)` progress rings (with round caps and quarter-turn rotations).

### Quality
- 29 corpus screens, two acceptance scenarios (also checked live with Claude Code), golden
  images, UI-tree snapshots, MCP end-to-end tests, and fuzzing of the parser, the interpreter,
  the renderer and the agent configuration editor.
- Budgets enforced on release builds: a 15 MiB executable (14.0 MiB), first preview frame under
  300 ms, 0 % CPU when idle, under 50 MiB of RAM.

### Known limitations
- Windows x86_64 only (the engine builds on Linux and macOS; the window is Windows-only).
- The executable is not code-signed yet (SmartScreen may warn).
- See `docs/handoff/STAGE-09.md` for the known issues.

[0.1.0]: https://github.com/OWNER/swiftpeek/releases/tag/v0.1.0
