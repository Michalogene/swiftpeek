# ADR-0029 — Real code: conditional chains, names seen from a file, property wrappers, static types

- Status: accepted (Stage 17)
- Date: 2026-12-19

## Context
The baseline of `docs/real-code.md` showed that a large share of the failures on real projects do not
come from missing views but from the language: `#if` inside a modifier chain, two files that declare the
same private name, types declared in a function, project property wrappers, and `.member` expressions
resolved against the wrong type. ADR-0007 resolved names globally ("the first declaration wins") and
listed custom property wrappers as a known gap. There is still no type checker, and none is planned.

## Decisions

### 1. `#if` in a chain or around `case`s is resolved before parsing
The grammar reads `#if` only around whole statements and declarations. `crates/syntax/src/postfix_if.rs`
finds the blocks whose clauses start with `.name`, `case` or `default` and replaces the directives and
the inactive clauses by spaces, byte for byte: the rest is ordinary Swift and spans still point into the
original text. Every other `#if` keeps all its clauses in the AST. Patching the grammar was the
alternative; it would have cost a fork of the generated parser and an AST node for a chain with several
versions, which nothing needs since one configuration is ever evaluated.

The evaluation of conditions (`ifconfig.rs`) and the module table (`modules.rs`) moved to
`crates/syntax` because the front-end, the index and the interpreter now share them.

### 2. A name means what it means in its file
A `Program` is still one flat set of files (a target and its local dependencies, ADR-0026), so the same
name may be declared several times: `private` helpers, `Constants` in every screen, two modules.
- The first declaration keeps its name; the others get a key marked with an unprintable character
  (`display_name` removes it from messages and trees).
- `pick` chooses for a given file: its own declaration, else the non-private one with the most folders in
  common. Private types named like a system type (`private struct Section`) are always keyed apart.
- Types in signatures and stored properties are made absolute when the program is built
  (`absolute_types`): `Variant` written in `TierBadge` is `TierBadge.Variant` for every caller.
- `SwiftUI.Color` and `Swift.max` name the system's declaration even next to a project's own `Color`.
- A type declared in a function, an accessor or `#Preview` belongs to a nameless scope and is bound in
  the scope of the body when the declaration is reached.

### 3. Generic parameters stand for their constraint
`func theme<T: Theme>(_ t: T)` takes a `Theme` for the purpose of resolving `.dark`. A parameter bound by
the call (a metatype argument, the assigned type) is a type value in the body, so `T()` and `T.self` work.

### 4. Project property wrappers are stored values
`@Clamped(0...10) var level = 5` stores an instance of `Clamped` (`Wrapper::Custom`); reading goes
through `wrappedValue`, `$level` through `projectedValue`. `@State` inside such a wrapper is found and
kept by the runtime like the view's own (`state_cells`, names `prop.inner`). Not handled: the
`static subscript(_enclosingInstance:)` form.

### 5. Static types only where a value cannot tell
`infer.rs` follows declarations to answer "what type is this expression" without evaluating it, or `None`.
It is used for `nil ?? .empty`, for the operand next to an implicit member, and to choose between
overloads. It is not a type checker and reports nothing. A `.member` of a type the engine knows is no
longer looked up in unrelated types; the guess remains only when there is no contextual type.

### 6. An unknown text is shown as `…`
The diagnostic says why a string is unknown; its message is never drawn. A title that cannot be computed
is still a title, so the rest of the screen keeps its layout.

## Consequences
- ADR-0007's "first declaration of a name wins" and its custom-wrapper gap are superseded by sections 2
  and 4. Declared types of locals are now kept (`Scope`), also against that ADR's section 2.
- Building a program costs one more pass over the signatures, only for names that are ambiguous.
- `cargo xtask real-code` measures all this on the pinned projects (not in `cargo test`: it needs the
  network once, and several minutes).
