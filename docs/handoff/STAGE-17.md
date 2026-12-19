# Handoff — Stage 17: real code, finding previews, language faults

## Summary
`cargo xtask real-code` measures SwiftPeek on the pinned open-source projects. Every file of the sample
with a live preview is now found, and the language faults listed in `docs/real-code.md` are fixed, each with
a test. The share of grey files hardly moves (37 % of the recent files, 36 % in 0.3.0): most of them still
stop on missing data types (Stage 18), as the table of causes predicted.

## Delivered
- **`cargo xtask real-code`** (`xtask/src/real_code.rs`): fetches the projects into `target/`, renders the
  listed files in parallel, prints the table, ranks causes by files and projects, compares with a baseline.
  The 0.3.0 executable reproduces the baseline: same exit codes, grey share within 0.002. The text of the
  diagnostics of one file (ACHN `DodoCodeDetailView.swift`) differs from the recorded one.
  The profile `survey` builds the executable without LTO.
- **Previews found** (`crates/index`): sources read per target, `previews` with `if #available`, provider
  previews in extensions, `#if` around `case`s. 23 files said "0 preview(s)"; the 4 left only have
  commented-out previews.
- **Language** (ADR-0029): `#if` in modifier chains and around `case`s; names seen from a file; local types;
  custom property wrappers with projection, also on statics; `.member` through static types
  (`crates/interp/src/infer.rs`); literals next to `%`; generic parameters known from the call.
- **A diagnostic is never drawn as text**: a string that cannot be computed shows `…`.
- **`fixtures/agent-code/`** in `cargo test` (`crates/runtime/tests/agent_code.rs`): no panic, diagnostics
  in a snapshot.
- The command line no longer panics when its output pipe is closed (`swiftpeek … | head`).
- **Cold open**, measured alone on the largest repositories with the survey profile: DuckDuckGo (2 968 files in
  scope) 4.2 → 2.7 s, Firefox 6.3 → 2.4 s. Scope detection walked the folders several times and the index
  and asset reading were sequential. A folder with `CACHEDIR.TAG` (cargo's `target/`) is skipped. What is
  left is parsing and the first read of the files.

## Decisions and ADRs
ADR-0029 (new); the known gaps of ADR-0007 updated.

## Deviations from the plan
None in scope. The agent screens get their goldens in Stages 18 and 19, when they are right.

## Known issues / debt
- 10 files are worse than in 0.3.0 by the grey share. They get further than before and then meet a missing
  type (`Bundle.resourceURL`, `UIFont`, a nil server), or show an empty box where a message was drawn.
- Not handled: project `@resultBuilder`s, wrappers with `static subscript(_enclosingInstance:)`, custom
  `AlignmentID`.
- `@State` inside a `ViewModifier` may be lost when its view is evaluated again: to check in Stage 19.

## Metrics
Windows 11, 2026-12-19. Debug tests: **975 passed**, 1 ignored, 0 failed. fmt and clippy clean.

| Survey, recent projects (417 files) | No preview | Grey | Partly grey | Warnings | Clean |
|---|---|---|---|---|---|
| 0.3.0 | 23 | 152 (36 %) | 72 | 130 | 40 (10 %) |
| Stage 17 | 4 | 153 (37 %) | 62 | 155 | 43 (10 %) |

Older code (111 files): 42 grey, 12 clean (43 and 12). 50 files better, 10 worse.

## Pointers for Stage 18
- Causes by files / grey files: `NSLock` 42/5, `srand48` 39/27, `\.modelContext` 34/13,
  `PassthroughSubject` 33/21, `NotificationCenter` 32/16, `ModelContainer` 28/13, `DispatchQueue` 26/19,
  `NSLocalizedString` 26/3, `CLLocation` 25/17, `Logger` 24/12, `Measurement` 19/15, `Decimal` 16/15.
- `crates/interp/src/prelude.swift` is the place for types that can be written in Swift; decoding needs a
  type value that keeps its arguments (`[Product].self`).
