# Handoff — Stage 3: Interpreter core

## Summary
SwiftPeek now evaluates the Swift subset UI code uses. `swiftpeek eval <file>` runs a preview
(or a script with `--script`) and prints the resulting SwiftUI view tree, `print` output and
`runtime.*` diagnostics. Every corpus and acceptance preview evaluates without panic and has a
reviewed tree snapshot; corpus 01 and 19 match their `EXPECTED.md` (including the
"Orders (6)" → "Orders (2)" toggle of corpus 19 driven through its binding). The SwiftUI
surface is described by an API registry written as a Swift interface and parsed by our own
front-end (ADR-0007). The interpreter suite has ≈ 460 cases; the `eval` fuzz gate ran 10 minutes clean
(232 754 inputs, 0 failures). The syntax lowering received precedence and nesting fixes found by the
interpreter, with five AST snapshots re-blessed after review.

## Delivered
- **`crates/api`** (`swiftpeek-api`)
  - `swiftui.swiftinterface` (≈ 1 500 lines): protocols, views, shapes, controls, containers,
    modifiers (as `extension View` methods), styles, `Color`, `Font`, `Alignment`, `Edge`,
    environment values, `CharacterSet`, `ComparisonResult`, `Calendar.Component`… Overloads in
    preference order; written from public docs, no Apple source.
  - `registry.rs`: `Api` tables built from the interface (`TypeSpec`, `CaseSpec`,
    `StaticMember`, conformers for protocol-typed implicit members, nested types).
  - `sig.rs`: `FuncSpec`, `ParamSpec` (labels, defaults, variadics, builder closures),
    `match_call` (Swift argument matching incl. forward-scan trailing closures).
  - `ty.rs`: `Ty` (registry type expressions, `is_int_name`, `is_float_name`).
  - Tests: 15 (parsing the interface with no diagnostics, implicit members, overloads).
- **`crates/interp`** (`swiftpeek-interp`, ≈ 14 650 lines + ≈ 2 100 lines of tests)
  - `value.rs` (value model, copy-on-write, flattened optionals), `gc.rs` (iterative drop of
    deep values), `program.rs` (declarations of all files + Swift prelude, extensions,
    conformances, `@propertyWrapper` detection), `interp.rs` (state, `Limits`, `Config`,
    diagnostics, deterministic sources), `eval.rs` / `stmt.rs` / `pattern.rs` (expressions,
    statements, result builders, patterns), `call.rs` (calls, initializers, memberwise inits,
    argument matching, closures, `inout`, optional `map`), `member.rs` / `place.rs` (members,
    subscripts, key paths, assignable places, observers `willSet`/`didSet`, statics, mutating
    methods), `ops.rs` (operators, comparison, `coerce` with declared types), `stdlib.rs`
    (≈ 250 String/Collection/Dictionary/Set/Range/numeric members, global functions), `chars.rs`
    (grapheme approximation), `foundation.rs` + `format.rs` (`Date`, `UUID`, `Calendar`,
    `DateFormatter`, `.formatted(...)`, number/currency/percent formatting, `String(format:)`),
    `native.rs` (registry values: views, modifiers, colors, fonts, bindings, environment),
    `ifconfig.rs` (`#if` evaluation), `describe.rs` (`description` / `debugDescription`),
    `tree.rs` (text tree of a view: user views are expanded through `body`, `@State` shown),
    `check.rs` (fuzz invariants, `check_eval`), `prelude.swift` (`Result`).
  - Public API: `Interp` (`new`, `run_file`, `eval_preview`, `refuel`, `output`, `steps`,
    `diagnostics`), `Program`, `Value`, `Config`, `Limits`, `Evaluation`, `run_script`,
    `evaluate_preview`, `on_large_stack`, `check::check_eval`.
- **`crates/syntax`**: lowering fixes — operator precedence rebuilt from the flat binary chains
  of tree-sitter-swift, mis-nested postfix suffixes, `fallthrough` at the end of a case,
  `catch E.case(let x)` patterns, `-(x)` / `!(x)` prefix calls, `class func` / `class var`.
  New tests `operator_precedence_is_rebuilt`, `fallthrough_catch_patterns_and_class_members`.
- **CLI**: `swiftpeek eval [--preview N] [--script] <file>` (16 MiB thread; exit 2 when the
  preview is missing). 4 new e2e tests (tree, preview selection, script + runtime errors, every
  corpus file without crash).
- **Fuzzing**: `cargo xtask fuzz --target parse|eval|all` (default `all`) and
  `fuzz --target X --replay <files>`; `fuzz/fuzz_targets/eval.rs` (cargo-fuzz, not compiled
  here, see Stage 2 deviation); `fuzz/README.md` updated.
- **Tests** (`crates/interp/src/tests/`): `lang` (134), `types` (79), `collections` (87),
  `strings` (84), `foundation` (38), `faults` (25), `views` (24, incl. button taps on corpus 01
  and the corpus 19 toggle), `corpus` (23 reviewed tree snapshots, no unexpected diagnostics,
  every fixture as a script, syntax fixtures, determinism), plus unit tests in `chars`, `format`,
  `ifconfig`, `check`.
- **Docs**: ADR-0007, `docs/diagnostics.md` (`runtime.*`), ARCHITECTURE §4.3, CLAUDE.md
  commands, ROADMAP.

## Decisions and ADRs
| ADR | Decision |
|---|---|
| 0007 | Tree-walking interpreter over the AST with **scopes by name** (no slot pass yet); dynamic `Value` with copy-on-write and **flattened optionals**; declared types used only to coerce (`Double` literals, tuple labels, array elements); API registry **written as a Swift interface** parsed by our front-end; Swift prelude for stdlib pieces; total evaluation with `Opaque` placeholders and `runtime.*` diagnostics; limits (fuel, depth, calls, sizes); deterministic `Config` (date, UUIDs, seeded PRNG, en_US/UTC). |

Other decisions:
- Views are symbolic `Value::Native { ty, member, recv, args }`: a modifier is a native whose
  receiver is the modified view. User views are structs; `tree.rs` expands them by evaluating
  `body`. The runtime (Stage 4) owns semantics; the interpreter only builds values.
- A fault is reported once per (code, place) and turns into a placeholder at the nearest
  expression / builder element; placeholders absorb further operations silently.
- Dates print like Apple's current formatters (U+202F narrow no-break space before AM/PM).
- `Map` was removed from the registry: it resolves through the MapKit stub registry
  (`runtime.stubbed`), as acceptance 02 expects.
- Static type errors are not reported (`let x: Int = "s"` evaluates): SwiftPeek is not a
  compiler. Test cases that expected them were removed, not weakened.

## Deviations from the plan
- **No slot resolution pass** (ARCHITECTURE §4.3 said "locals resolved to slots"): scopes by
  name are fast enough for preview bodies; revisit with profiling (ADR-0007 §1).
- **`async`/`await`**: `await` evaluates its operand; `Task.sleep` returns at once and
  `Task { … }` is not run. The virtual clock and `.task` belong to Stage 6.
- Fuzz gate on stable `cargo xtask fuzz` again (no nightly / cargo-fuzz installed).
- No release size report this stage (no third-party dependency added; `crates/api` and
  `crates/interp` depend only on workspace crates).

## Known issues / debt
- `lazy var` is evaluated eagerly; custom `@propertyWrapper` types are not applied (the
  property keeps its initial value; `runtime.unsupported`). Both have `#[ignore]` tests
  (`struct_lazy_property`, `property_wrapper_custom`).
- Locals carry no declared type: `Optional.map` on an optional `String` / `Array` local is
  resolved from the place's declared type when there is one, else as the collection's `map`.
  `Optional<Optional<T>>` collapses to `Optional<T>`.
- Graphemes are approximated without Unicode tables (combining marks, ZWJ sequences,
  variation selectors, skin tones, flags, CRLF); unusual scripts may count differently.
- Modifiers applied to a placeholder (opaque) view are dropped: acceptance 02 expects the map
  placeholder to keep `.frame(height: 220)` and `.clipShape(...)`. Stage 4/7 must keep a
  placeholder *view* with its modifiers.
- `GeometryReader` content is evaluated with a proxy without sizes (needs layout, Stage 4).
- `Text + Text` is a `Text +` node with both operands (the runtime concatenates runs).
- Regex literals, local types, local computed variables and set operators are
  `runtime.unsupported`.
- The interpreter API used by the tests to tap buttons and edit bindings (`call_value`,
  `binding_modify`, finding natives in builder closures) is `pub(crate)`; Stage 4/6 must expose
  a small public surface for the runtime (see pointers).
- Fuel is per entry point; a runtime that calls many closures must `refuel()` per event.

## Metrics (Windows 11, Rust 1.100.0, debug unless noted)
- Tests: `cargo test --workspace` — interp 462 passed (2 ignored), syntax 22 + 1 + snapshot
  suites, index 14 + 7, api 15, CLI 15; all green.
- Corpus evaluation: corpus 01 preview = 54 evaluation steps; the whole interp suite runs in
  a few seconds in debug.
- Fuzz gate: `xtask fuzz --seconds 600 --jobs 2 --target eval` (release, seed 1592614637):
  232 754 inputs, 0 failures, ≈ 390 inputs/s (each input is parsed, indexed, run as a script and
  its previews evaluated; determinism checked on 1 input in 8). A 90 s debug run before it:
  26 272 inputs, 0 failures.
- Code: `crates/interp` ≈ 14 650 lines (+ ≈ 2 100 lines of tests), `crates/api` ≈ 1 420 lines
  of Rust + 1 500 lines of Swift interface.

## Pointers for Stage 4 (runtime core, layout, text, render)
- Consume `Value::Native` view values (`crates/interp/src/native.rs`, `tree.rs` shows how to
  walk them): `ty` = view or modifier type, `member` = `init` or modifier name, `recv` = the
  modified view, `args` = labelled arguments (closures as `Value::Func`). Builder closures are
  evaluated by the interpreter with result-builder semantics (`TupleView`-like lists,
  `ForEach`, `if`/`switch` branches).
- Move or mirror `tree.rs` into `crates/runtime` to build the structured view tree; keep the
  text tree as the snapshot/debug format (`swiftpeek eval`, MCP `ui_tree` later).
- Expose from `swiftpeek-interp`: evaluate a user view's `body`, call a closure value (button
  action, `onAppear`), read/write a binding (`@State` cells are `BindingValue::Cell`), with
  `refuel()` per event. The test `Session` in `crates/interp/src/tests/views.rs` is the
  reference usage.
- Placeholders: a `Value::Opaque` in view position must become a placeholder view that keeps
  its modifiers (acceptance 02: 220 pt rounded map placeholder).
- Run the interpreter on a `FRONTEND_STACK_SIZE` thread (`on_large_stack`); it is `!Send`
  (`Rc`), so the engine actor owns it.
- Golden images start here: use corpus 01 and 19 trees (reviewed snapshots in
  `crates/interp/src/tests/snapshots/`) as the reference structure.
