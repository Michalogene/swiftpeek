# ADR-0007 — Tree-walking interpreter, Swift-interface API registry, dynamic values

- Status: accepted (Stage 3)
- Date: 2026-12-11

## Context
ADR-0001 chose to interpret SwiftUI code in a native Rust engine instead of compiling it.
Stage 3 builds that interpreter (`crates/interp`) and the API registry (`crates/api`) over the
typed AST of ADR-0006. The golden rules apply: never crash on real code, same input ⇒ same
output, small dependencies (none were added: the two crates depend only on our own crates and
`insta` for tests).

There is no Swift type checker in SwiftPeek, and building one is out of scope for v0.1. The
interpreter must still resolve what Swift resolves through types: implicit members (`.blue`,
`.headline`), overloads chosen by labels, result-builder closures, contextual literals
(`let x: Double = 1`), labelled tuples, optionals.

## Decisions

### 1. A tree-walking interpreter over the AST, names resolved at run time
The interpreter walks `swiftpeek_syntax::ast` directly. ARCHITECTURE §4.3 planned "locals
resolved to slots"; Stage 3 uses **scopes by name** instead (`Scope` = small vector of
`Var { name, value, wrapped }`, searched innermost first). Preview bodies are a few hundred
nodes evaluated a handful of times per edit; a resolution pass would add a second view of the
AST to keep in sync with lowering for no measurable gain today. A slot pass can be added later
behind the same `Interp` API if profiling (Stage 7, hot reload budget) asks for it.

Declarations are collected once per evaluation into a `Program` (`program.rs`): types with
their stored properties, methods, statics, extensions and protocol conformances; protocol
extensions provide default implementations; the first declaration of a name wins (as the index
does for `decl.duplicate`). `#if` clauses are chosen statically by `ifconfig.rs` (`os(iOS)`,
`DEBUG`, `targetEnvironment(simulator)`, `canImport(<Apple module>)`, `swift(>=…)` up to 6.2
are true).

### 2. Dynamic values, copy-on-write, flattened optionals
`Value` (`value.rs`) is a dynamic enum: `Void`, `Nil`, `Bool`, `Int(i64)`, `Double(f64)`,
`Str(Rc<str>)` (also `Character` and `Substring`), `Array`, `Set`, `Dict` (insertion-ordered,
deterministic), `Tuple` (with labels), `Range`, `Struct`, `Object` (classes, shared
`RefCell`), `Enum` (with payload), `Func` (closures, methods, operator references, key-path
functions), `Type`, `KeyPath`, `Binding`, `Native` (a registry value: view, modifier result,
`Color`, `Font`…), `Date`, `Uuid` and `Opaque` (a placeholder with its reason and span).

- Value types are `Rc`s mutated through `Rc::make_mut` (copy-on-write); classes have identity.
  Dropping a deeply nested value goes through an explicit work list (`gc.rs`) so it never
  recurses on the stack.
- **Optionals are flattened**: `nil` is `Value::Nil` and `Optional<T>` holding `x` is `x`
  itself. `?.`, `if let`, `??`, `!` and `Optional.map` work on this representation. The cost is
  that `Optional<Optional<T>>` cannot be distinguished from `Optional<T>`; UI code practically
  never relies on it. `Optional.map/flatMap` on a value that has its own `map` (an optional
  `String` or `Array`) is resolved from the declared type of the place when there is one.
- Declared types are used where they change the value: `coerce` (`ops.rs`) converts integer
  literals to `Double`, relabels tuples (`[(day: String, events: [Event])]`), and coerces array
  elements, for annotated bindings, stored properties, parameters and returns. Locals do not
  carry a type afterwards.

### 3. The API registry is a Swift interface
The SwiftUI/Foundation surface is written as Swift declarations in
`crates/api/src/swiftui.swiftinterface` (≈ 1 500 lines, written from public documentation, no
Apple source copied) and parsed by SwiftPeek's own front-end on first use. A Rust table or a
JSON/TOML file was the alternative; Swift wins because:
- contributors write the API as it appears in Apple's documentation, with labels, defaults,
  variadics, generics and nested types (`Font.Weight`, `Calendar.Component`);
- the parser and lowering are exercised on every start (a broken entry is a syntax diagnostic,
  checked by the registry tests);
- the same file will generate `docs/compatibility.md` and the MCP `capabilities` answer.

The registry gives the interpreter: the expected type of every parameter (implicit members are
resolved against it, conformers searched for protocols such as `ShapeStyle`), overload selection
by Swift's argument-matching rules (`match_call`: labels, defaults, variadics, forward-scan
trailing closures; overloads listed in preference order), and result-builder parameters
(closure parameters returning a view). Semantics stay in the runtime (Stage 4+): a SwiftUI view
is a symbolic `Native` value (type, initializer, arguments, modifiers), printed as a text tree
by `tree.rs` for tests and `swiftpeek eval`.

Small parts of the standard library that are easier to write in Swift than in Rust live in a
**Swift prelude** (`crates/interp/src/prelude/`, extended by ADR-0030), appended after user
files so that user declarations win.

### 4. Total evaluation
Every evaluation step returns `Result<Value, Flow>`; `Flow` carries `return`, `break`,
`continue`, `fallthrough`, `throw`, optional-chain short-circuit and `Fault`. A fault (trap,
unknown name, unsupported construct, limit) is reported once as a `runtime.*` diagnostic and
becomes an `Opaque` value at the nearest boundary — the expression, the result-builder element,
the view body — so that the rest of the screen still evaluates (no cascade of diagnostics: an
opaque value absorbs member accesses, calls and operators silently). Codes are listed in
`docs/diagnostics.md`.

Bounds (`Limits`, configurable): fuel 2 000 000 steps per entry point, expression nesting 1 000,
call depth 200, collections ≤ 2²⁰ elements, strings ≤ 16 MiB. Evaluation runs on a
`FRONTEND_STACK_SIZE` (16 MiB) thread (`on_large_stack`). The interpreter is single-threaded
(`Rc`), so the engine actor of Stage 7 owns it.

### 5. Deterministic sources
`Config` fixes every source of variation: `Date()` is `now` (default Monday 2025-06-09 09:41
UTC), `UUID()` a counter-based sequence, `.random`, `shuffled()` and `randomElement()` a
seeded splitmix64, locale `en_US`, time zone UTC, `colorScheme` light. Dictionaries and sets
keep insertion order. The fuzzer checks that two evaluations of the same input give identical
trees, output and diagnostics.

### 6. Testing and fuzzing
- `crates/interp/src/tests/`: ≈ 460 script tests (language, types, collections, strings,
  Foundation, faults, views), view-tree snapshots of the whole corpus and acceptance projects,
  interaction tests (button taps and toggles through bindings), determinism.
- `swiftpeek_interp::check::check_eval`: the invariants of the `eval` fuzz target (no panic,
  bounded work, only `runtime.*` codes, ranges inside the file, determinism), shared by
  `cargo xtask fuzz --target eval` and `fuzz/fuzz_targets/eval.rs`.

## Consequences
- Fast to extend: a new SwiftUI API is usually one line of Swift in the interface; a new stdlib
  method is one match arm.
- No static type errors: code that Swift would reject may evaluate (e.g. `let x: Int = "s"`).
  SwiftPeek is a previewer, not a compiler; Xcode remains the authority.
- Known gaps (Stage 3 handoff): `lazy` properties are eager, grapheme clusters are approximated
  without Unicode tables, `Optional<Optional<T>>` collapses. Update (Stage 17): custom property
  wrappers, the declared type of locals and names declared by several files are handled, see ADR-0029.
- If performance requires it, slots and a resolution pass can replace scopes by name without
  changing the value model or the registry.
