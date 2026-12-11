# Handoff — Stage 2: Swift front-end: syntax, AST, index

## Summary
Any `.swift` file — even half-typed — now becomes a typed AST with spans and precise
diagnostics, and a project becomes an index of files, declarations, previews, entry points,
imports and stubbed module symbols. Every fixture lowers without panic, without `Error` /
`Unsupported` nodes (except the half-typed file, broken on purpose) and has a reviewed AST
snapshot; every fixture project has a reviewed index snapshot. The parse+lower fuzz gate ran
10 minutes clean (318 309 inputs, 0 failures). One planned item changed: edits reparse the whole file instead of
using tree-sitter's incremental reparse, which the fuzzer proved history-dependent (ADR-0006).

## Delivered
- **`crates/syntax`** (`swiftpeek-syntax`)
  - `ast.rs`: typed AST — `SourceFile`, `Decl`/`DeclKind` (import, struct/class/enum/actor/
    extension/protocol, var/let with accessors and observers, func, init, deinit, subscript,
    enum cases, typealias, associatedtype, operator, macro expansion, `#if`, `#warning`/`#error`),
    `Stmt` (expr, decl, return, throw, break/continue with labels, fallthrough, if/guard with
    condition lists, switch with patterns/where/`@unknown default`, for-in with `case`/`where`/
    `try await`, while, repeat-while, do-catch, defer, labeled, `#if`), `Expr` (literals, strings
    with interpolation segments, arrays/dicts/tuples, members, implicit members, optional chaining,
    force unwrap, calls with trailing closures (multiple, labelled), subscripts, closures with
    captures/params/effects, prefix/postfix/binary/assignment/ternary/range/cast/is/try/await,
    key paths, macros, `if`/`switch` expressions, types in expression position, pack expansion),
    `Pattern`, `Type` (named with generics, optional, IUO, array, dictionary, tuple, function,
    `some`/`any`, composition, metatype, `~Copyable`, packs). Every node has a byte `Span`.
  - `lower.rs`: total CST → AST lowering absorbing every grammar quirk of ADR-0002 (see
    ADR-0006 §1); `MAX_DEPTH = 192` with a `syntax.too-deep` diagnostic; `FRONTEND_STACK_SIZE`
    (16 MiB) for front-end threads.
  - `diag.rs`: diagnostics that describe the gap ("Expected an expression after `+=`.",
    "Expected `)`.", "Expected a member name after `.`.", "Unclosed `(`: expected `)`.").
  - `print.rs`: S-expression AST printer (`ParsedFile::dump_ast`) used by snapshots and the CLI.
  - `visit.rs`: `Visitor` trait + `walk_*` functions.
  - `span.rs`: `Span`, `Position`, `Range`, owned `LineIndex` (1-based line, character column).
  - `document.rs`: `Document` with `edit(start, end, text)` / `set_source` (full reparse).
  - `check.rs`: front-end invariants shared by both fuzzers (`check_source`,
    `check_incremental`).
  - `cst_dump.rs`: full CST dump (fields, anonymous tokens, `MISSING`) for grammar work.
  - `ParsedFile` (`source`, `ast`, `diagnostics`, `lines`, `range`, `text`, `has_errors`,
    `dump_ast`) and `parse_file()`; the Stage 1 `parse()` / `CstSummary` is kept.
- **`crates/index`** (`swiftpeek-index`)
  - `root.rs`: project root = nearest `Package.swift`, `*.xcodeproj`/`*.xcworkspace` or `.git`,
    else the file's directory; `.swift` discovery skipping hidden/build directories
    (`.build`, `DerivedData`, `Pods`, `Carthage`, `node_modules`, `build`), capped at 10 000
    files; local SwiftPM modules from `Sources/<Name>/`.
  - `project.rs`: `ProjectIndex` (`open`, `refresh` → `RefreshReport`, `set_file` for unsaved
    buffers, `forget_file`, `files`, `previews`, `previews_in`, `symbols`, `lookup`,
    `extensions_of`, `view_types`, `app_entries`, `diagnostics`, deterministic `report`).
    Cache by mtime + length, then FNV-1a content hash; parallel parsing on ≤ 4 scoped threads
    with the front-end stack size; files > 4 MiB skipped; lossy UTF-8 with a diagnostic.
  - `file.rs`: per-file facts — imports with support level, top-level and nested declarations
    (`Outer.Inner`, `#if` flagged), extensions with conformances, previews (`#Preview`,
    `#Preview("Name", traits: …)` with variadic traits, `@Previewable` vars with their wrapper,
    `PreviewProvider` with one preview per `Group` child and `.previewDisplayName`), `@main`
    entries, first use of each stubbed symbol of the imported modules.
  - `modules.rs`: module support table (SwiftUI, Foundation, Observation supported; Combine
    partial; UIKit, MapKit, SwiftData, Charts, PhotosUI, AVKit, AVFoundation, CoreData,
    CoreLocation, StoreKit, WebKit, SafariServices unsupported) and the stub registry skeleton
    (`StubKind::{View, Type, Attribute, Modifier}`: `Map`, `Marker`, `UIImage`, `UIPasteboard`,
    `@Model`, `@Query`, `Chart`, `BarMark`, `PhotosPicker`, `.mapStyle`, …).
  - `diagnostic.rs`: `Diagnostic { code, severity, category, message, file, range, hint }`
    (ARCHITECTURE §4.11) and conversions from syntax diagnostics. Codes in
    `docs/diagnostics.md`.
- **CLI**: `swiftpeek parse --ast <file>`, `parse --cst <file>`, `index <path>`; commands run on
  a 16 MiB-stack thread (exit code 3 for an internal failure).
- **Fuzzing**: `cargo xtask fuzz [--seconds N] [--seed S] [--jobs J]` and
  `fuzz --replay <files>` (stable, dependency-free, seeded); `fuzz/` cargo-fuzz crate with the
  `parse_lower` target (own workspace, excluded); `fuzz/regressions/` + `fuzz/README.md`.
- **Tests**: syntax unit tests (20, incl. deep nesting on a 2 MiB stack and the fuzz
  regression), 46 CST-summary + 46 AST snapshots with the "no Error/Unsupported node" gate,
  index unit tests (14: roots, scan, cache, unsaved buffers, duplicates, `@main`, nested types,
  local/unknown modules, encoding, determinism), 24 index snapshots + 7 acceptance assertions,
  CLI e2e (11).
- **Docs**: ADR-0006, `docs/diagnostics.md`, ARCHITECTURE §4.1/§4.2, ROADMAP.

## Decisions and ADRs
| ADR | Decision |
|---|---|
| 0006 | Own typed AST, total lowering, grammar quirks absorbed in lowering; recursion capped at 192 levels with 16 MiB front-end threads; **full reparse** on edits (incremental tree-sitter reparse is history-dependent); context-aware missing-token diagnostics; stable mutation fuzzer for the gate, cargo-fuzz for coverage-guided runs. |

Other decisions:
- Previews are labelled like Xcode: explicit name, else `Preview` (numbered when a file has
  several unnamed ones); provider children `Type 1`, `Type 2` unless `.previewDisplayName`.
  `PreviewRef::index` is the `--preview N` index within a file.
- Stub symbols match only modules the file imports; a name declared in the file shadows the
  stub; member names only match `Modifier` stubs. `CLLocationCoordinate2D` is listed under
  MapKit too (re-export).
- `decl.duplicate` ignores declarations inside `#if` (legitimate alternatives).
- The index diagnostic type lives in `crates/index` for now; `crates/protocol` will serialize it
  (Stage 7).

## Deviations from the plan
- **Incremental reparse dropped** (ADR-0006 §3): the fuzzer found both error-recovery and
  ambiguity differences between incremental and fresh parses, even on error-free text. A full
  parse is < 1 ms per screen (release), so `Document` reparses from scratch.
- **Fuzz gate on stable**: no nightly toolchain or cargo-fuzz is installed and nothing was
  downloaded; the 10-minute gate ran with `cargo xtask fuzz`. The `fuzz/` crate is written but
  **not compiled** (it needs `libfuzzer-sys` from crates.io and nightly).
- The index parses eagerly on `refresh` (ARCHITECTURE said "lazily"); with < 1 ms per file and
  the cache it is simpler and deterministic. Revisit for very large projects (Stage 14).
- No release build / size report this stage (no new third-party dependency; the Stage 1
  baseline stands).

## Known issues / debt
- Lowering is recursive: deep input relies on `MAX_DEPTH` and a 16 MiB stack. Every new thread
  that runs the front-end (engine actor, MCP workers) must use `FRONTEND_STACK_SIZE`.
- Attribute arguments that are not expressions (`@available(iOS 17, *)`) are kept verbatim as
  `Unsupported` expressions; `@available` semantics are not interpreted.
- `#if` conditions are stored as text; the interpreter must choose the active clause (treat
  `os(iOS)`, `DEBUG`, `canImport(SwiftUI)`, `targetEnvironment(simulator)` as true).
- Preview bodies are located by span (`Preview::body`); the interpreter needs a lookup from the
  span to the AST node (or the index could store a path into the AST).
- Stub uses record the first use per symbol and file only; Stage 7 will emit
  `view.placeholder` / `runtime.stubbed` at evaluation time.
- The cache treats a file with the same mtime and length as unchanged (fine on NTFS's 100 ns
  timestamps; an edit within the same tick that keeps the length would be missed until the next
  change).
- `decl.duplicate` does not consider nested-type or extension conflicts.

## Metrics (Windows 11, Rust 1.100.0, debug unless noted)
- Tests: 69 passing (`cargo test --workspace`), 46 + 46 syntax snapshots, 24 index snapshots.
- Parse (release, `cargo xtask parse-report`): ≤ 0.97 ms per corpus screen; lowering adds a
  fraction of that.
- `swiftpeek index .` on this repository (46 `.swift` files): 0.33 s end to end, debug build.
- Stack: ≈ 4–5 KiB per nesting level in debug after splitting `expr_inner`, ≈ 1 MiB at
  `MAX_DEPTH`.
- Fuzz gate: `xtask fuzz --seconds 600 --jobs 2` (release, seed 1592614637): 318 309 inputs,
  0 failures, ≈ 530 inputs/s (machine shared with a game). Before the fixes, short runs found
  a false-positive range invariant (end of file after a final newline) and the incremental
  reparse differences of ADR-0006.
- Code: ≈ 9 800 lines in `crates/syntax` + `crates/index` (lowering 3 300, AST 1 500).

## Pointers for Stage 3 (interpreter core)
- Start from `swiftpeek_syntax::parse_file` → `ParsedFile::ast`; use `ast::Visitor` for
  resolution passes (locals → slots). Read `crates/syntax/src/ast.rs` doc comments: literals keep
  their spelling, strings are already unescaped, `ExprKind::Type` marks types used as values
  (`[String]()`, `Foo<Int>()`), implicit members are `ExprKind::ImplicitMember`.
- Run evaluation on threads created with `swiftpeek_syntax::FRONTEND_STACK_SIZE`, and add the
  interpreter's own recursion limit (fuel) — the AST may be up to 192 levels deep.
- Use `swiftpeek_index::ProjectIndex` to resolve types across files (`lookup`,
  `extensions_of`) and to pick the preview (`previews_in(file)`, `Preview::body`,
  `previewables` → `@State` storage for `@Previewable`).
- `#if` clauses: `StmtKind::IfConfig` / `DeclKind::IfConfig` with textual conditions.
- Fuzz target `eval` should reuse `cargo xtask fuzz` (extend `run_one`) and
  `fuzz/fuzz_targets/`.
- Fixtures to start with: corpus 01 (counter), 19 (language features: enums with payloads,
  `switch` patterns, protocol extensions, `reduce(0, +)` with an operator reference).
