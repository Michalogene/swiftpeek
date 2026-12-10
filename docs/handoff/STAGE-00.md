# Handoff — Stage 0: Architecture & roadmap

## Summary
Defined the product architecture and the staged execution plan. No code yet; the folder is not
yet a git repository (Stage 1 runs `git init` and makes the first commit, including these docs).

## Delivered
- `docs/ARCHITECTURE.md` — design, budgets, pipeline, MCP tool surface, quality strategy, legal.
- `docs/ROADMAP.md` — 15 stages, v0.1 acceptance criteria, Definition of Done per stage.
- `docs/adr/0001-interpret-swiftui-in-a-native-rust-engine.md`.
- `CLAUDE.md` — golden rules and the stage protocol (handoff + continuation prompt).

## Key decisions
- Rust, single static binary; interpret SwiftUI (no Swift toolchain); CPU rasterizer for
  determinism; raw Win32 shell; app instance + thin `swiftpeek mcp` stdio bridge over a named
  pipe; engine actor with `generation` + settle semantics; virtual clock.
- Free substitutes: Inter / Source Serif 4 / JetBrains Mono / Nunito (OFL); Phosphor + Lucide
  for SF Symbols names (mapping table).
- Chrome theme `ios18` first; Liquid Glass (`ios26`) in Stage 13.

## Open choices to settle by spikes in Stage 1
- tree-sitter-swift parse quality (fallback: hand-written parser behind `crates/syntax`).
- `parley` vs `cosmic-text`; `tiny-skia` vs `vello_cpu`; binary size baseline.

## Environment
Windows 11, Rust 1.100 stable MSVC, VS 2022 Build Tools, Git 2.54, gh, Node.js, Python 3.12.

## Pointers for Stage 1
- Pin dependency versions after checking the latest releases (tree-sitter, tree-sitter-swift,
  parley, tiny-skia/vello_cpu, windows-sys, insta).
- Verify device metrics (iPhone 16 Pro: 402×874 pt @3x; iPhone SE 3rd gen: 375×667 pt @2x;
  safe areas, corner radii, Dynamic Island rect) and record sources in `crates/devices`.
- Ask the user before creating the GitHub repository or pushing anything.
