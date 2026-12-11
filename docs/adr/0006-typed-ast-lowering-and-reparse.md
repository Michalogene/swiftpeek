# ADR-0006 — Typed AST, total lowering, depth limit and full reparse

- Status: accepted (Stage 2)
- Date: 2026-12-11

## Context
ADR-0002 chose tree-sitter-swift for parsing and kept tree-sitter types out of the engine. Stage 2
turns the CST into a typed AST for the interpreter (Stage 3) and the index, under the golden
rules: never crash on real code, deterministic output, small dependencies.

## Decisions

### 1. Our own typed AST, lowered totally
`swiftpeek_syntax::ast` is a plain Rust tree (`Decl`, `Stmt`, `Expr`, `Pattern`, `Type`), every
node with a byte `Span`. Lowering (`lower.rs`) never fails:
- `ERROR` / `MISSING` nodes become `…::Error` nodes; valid syntax that is not modelled
  (`#selector`, `#keyPath`, playground literals, verbatim attribute arguments such as
  `iOS 17, *`) becomes `Unsupported` + a `syntax.unsupported` warning. Healthy siblings of a
  broken node are always kept.
- Grammar quirks are absorbed in lowering, not in later stages: implicit members parsed as
  `prefix_expression`, return types under the function `name` field, `class_declaration` +
  `declaration_kind` for every nominal type, flat `if`/`guard` conditions and `case` patterns,
  flat `#if` directives rebuilt into `IfConfig` clauses, `throw` / `defer` / `fallthrough`
  special forms, `Capsule()` parsed either as a call or a `constructor_expression` (both lower
  to the same `Call` of an `Ident`).
- Literals keep their source spelling (`0xFF`, `1_000`); strings are unescaped and multi-line
  strings dedented in lowering; interpolations are lowered expressions.
- An S-expression printer (`ParsedFile::dump_ast`, `swiftpeek parse --ast`) is the snapshot
  format for every fixture.

### 2. Bounded recursion
Lowering is recursive (readable, mirrors the grammar). Nesting is capped by `MAX_DEPTH = 192`
levels; deeper input lowers to `Error` nodes with one `syntax.too-deep` diagnostic. Measured in a
debug build: ≈ 4–5 KiB of stack per level after keeping the dispatch functions small, i.e.
≈ 1 MiB at the limit. Every thread that runs the front-end uses
`FRONTEND_STACK_SIZE = 16 MiB` (the CLI runs its commands on such a thread; the index parses on
scoped worker threads with that size). No fixture comes near the limit.

### 3. Full reparse instead of tree-sitter incremental reparse
The roadmap planned incremental reparsing. The stable fuzzer (`cargo xtask fuzz`) checks that a
document built by an edit equals a fresh parse of the same text. With tree-sitter-swift 0.7.4
that invariant fails: after an edit, the incremental reparse sometimes recovers from errors
differently and, on error-free text, resolves grammar ambiguities differently (`.white.opacity`
lowered as a type, `Capsule()` as a constructor —
`fuzz/regressions/incremental-ambiguity-player.swift`). The AST would then depend on the edit
history, which breaks determinism (golden rule 2: same input ⇒ same output).

A full parse + lowering costs < 1 ms per screen in release (largest fixture: 0.97 ms parse),
far below the hot-reload budget. So `Document::edit` / `set_source` keep the edit API but
reparse from scratch. Incremental reparse may come back only if the fuzz invariant holds with
a future grammar version.

### 4. Diagnostics describe what is missing
tree-sitter sometimes invents a token for an incomplete expression (`count +=` →
`MISSING "!"`). Diagnostics look at the context instead: a zero-width node after an operator
or keyword reports "Expected an expression after `+=`.", missing punctuation reports
"Expected `)`.", a trailing dot "Expected a member name after `.`.", unbalanced brackets
"Unclosed `(`: expected `)`.".

### 5. Fuzzing on stable
No nightly toolchain is required for the Stage 2 gate: `cargo xtask fuzz` is a seeded,
dependency-free mutation fuzzer (fixtures as seeds, Swift token dictionary, splices, deep
nesting, watchdog for hangs). The coverage-guided `fuzz/` crate (cargo-fuzz + libfuzzer-sys,
own workspace, excluded from the product workspace and its cargo-deny check) runs the same
invariants (`swiftpeek_syntax::check`) on nightly.

## Consequences
- The interpreter consumes `ast` only; spans map back to the source through `LineIndex`.
- `Document` costs one full parse per edit; acceptable by measurement, revisit for very large
  files in Stage 14.
- Grammar upgrades must re-run `cargo xtask fuzz` (edit invariant) and the AST snapshots.
