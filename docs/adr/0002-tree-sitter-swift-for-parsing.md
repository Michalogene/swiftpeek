# ADR-0002 — Parse Swift with tree-sitter-swift

- Status: accepted (Stage 1 spike)
- Date: 2026-12-10

## Context
ARCHITECTURE §4.1 proposes the `tree-sitter-swift` grammar (MIT) for an error-tolerant,
incremental parse, with a hand-written recursive-descent parser as the fallback behind the
`crates/syntax` API. The spike measures parse quality on our fixtures before Stage 2 builds the
AST on top of it.

Versions checked on crates.io on 2026-12-10 and pinned exactly: `tree-sitter = 0.27.2`
(2026-11-07, MIT), `tree-sitter-swift = 0.7.4` (2026-10-04, MIT, grammar by alex-pinkus).

## Method
`cargo xtask parse-report [dir]` parses every `.swift` file and reports `ERROR` / `MISSING`
nodes, the share of bytes outside `ERROR` nodes and the median parse time of 21 runs (debug
build of the workspace, dependencies at `opt-level = 1`, Windows 11, x86_64). The inputs:

- `fixtures/acceptance/` — the two v0.1 scenarios (3 files);
- `fixtures/corpus/` — 21 realistic screens (21 files, one broken by design);
- `fixtures/syntax/` — 22 snippets of recent or tricky Swift syntax: `if`/`switch` expressions,
  typed throws, `~Copyable` + `consuming`/`borrowing`, parameter packs, attached and freestanding
  macros, `@Previewable`, regex literals, `async let`/`sending`/`nonisolated(unsafe)`, opaque and
  existential types, custom result builders, raw and multi-line strings, `#if`, `#available` /
  `#unavailable`, `package` and `@retroactive`, key-path closures, multiple trailing closures,
  `@unknown default` and optional patterns, every SwiftUI property wrapper, `where` clauses,
  numeric literal forms and custom operators, actors.

## Results
| Set | Files | Lines | Files without ERROR/MISSING | Bytes outside ERROR | Total parse time |
|---|---:|---:|---:|---:|---:|
| acceptance + corpus | 24 | 1,958 | 23 / 24 (the 24th is the half-typed file) | 100.00 % | 29.0 ms (≈ 1.2 ms per screen) |
| syntax snippets | 22 | 115 | 22 / 22 | 100.00 % | 1.5 ms |

Clean is not the same as correct, so the S-expressions of the risky snippets were inspected
(`swiftpeek parse --sexp`): `if`/`switch` expressions appear as `if_statement` /
`switch_statement` in value position, `~Copyable` as `suppressed_constraint`, typed throws as
`throws_clause` with a type, regex literals as `regex_literal`, `#Preview(…) { }` as a
`macro_invocation` with a trailing `lambda_literal`, multiple trailing closures as one
`call_suffix` with labelled lambdas. All are usable for lowering.

The intentionally broken file (`corpus/18_half_typed`) yields 1 `ERROR` and 2 `MISSING` nodes
for its three edits in progress, and every top-level declaration around them is still found
(`import`, both structs, `#Preview`), which is exactly what the last-good-render and
partial-render policies need.

## Grammar quirks to handle in Stage 2 lowering
- Implicit member expressions (`.green`) are `prefix_expression` nodes whose operator is `.`.
- A function's return type is exposed under the field name `name` (next to the function name).
- `class_declaration` covers `struct`/`class`/`enum`/`extension`/`actor`; the keyword is the
  `declaration_kind` field. `final` is an `inheritance_modifier`.
- `#warning`/`#error` are `diagnostic` nodes.
- Error recovery sometimes invents an odd token: `count +=` at the end of a closure reports a
  `MISSING !`. Diagnostics must describe the *missing expression*, not echo the invented token.

## Decision
Use the pinned `tree-sitter-swift` grammar through the `tree-sitter` runtime, wrapped by
`crates/syntax` (no tree-sitter type leaks into other crates' APIs once the AST lands in
Stage 2). The hand-written parser fallback is **not** needed. If a grammar gap appears, vendor the
grammar into the repository, patch it and upstream the fix.

## Consequences
- + Error recovery and incremental reparse come for free; parse cost (≈ 1 ms per screen in a
  debug build) is negligible against the 50 ms save-to-pixels budget.
- + `crates/syntax` already offers a total `parse()` with stable diagnostic codes
  (`syntax.unexpected`, `syntax.missing`, `syntax.parser-unavailable`) and an iterative walk that
  cannot overflow the stack on deeply nested input (tested with 5,000 nested parentheses).
- − A C dependency: the grammar's `parser.c` is compiled with the MSVC/clang toolchain (`cc`).
  Linux and macOS CI need a C compiler, which their runners have.
- − The grammar evolves outside our control; the exact pin plus `fixtures/syntax/` and the insta
  snapshots of every fixture (`crates/syntax/tests/fixtures.rs`) detect regressions on upgrade.
