# ADR-0017 — Layout API coverage: custom layouts, `ViewThatFits`, `Grid`, lazy containers

- Status: accepted (Stage 12a)
- Date: 2026-12-15

## Context
Stage 12 widens the SwiftUI API SwiftPeek renders. Its layout half — `Grid`, the lazy-grid rule
left open by Stage 11c (L25), `GeometryReader`'s proxy, `ViewThatFits` and the custom `Layout`
protocol — touches the layout engine, which until now was a pure function of a tree and a
`Measure` host answering leaf sizes. Two of these APIs do not fit that model: a custom
`Layout` is user code (its `sizeThatFits` asks the sizes of its subviews, which the engine
computes), and `ViewThatFits` chooses which child exists after measuring them. Constraints:
the engine crates stay platform-independent and free of the interpreter; layout stays total
and deterministic; no new dependency.

## Decisions

### 1. Custom layouts run as rounds of questions, not re-entrant calls
`Kind::Custom` asks the host through `Measure::custom(node, proposal, place_in, known)`. The
host (the runtime's `Measurer`) runs the user's `sizeThatFits` or `placeSubviews` in the
interpreter (`Interp::run_layout`) with the subview sizes the engine already knows.
`subview.sizeThatFits(p)` answers from that table; an unknown size is recorded as a need and
answered with zero. The engine computes the needs and asks again, up to
`MAX_CUSTOM_ROUNDS` (8) rounds of at most 32 needs (`geometry::MAX_NEEDS`, 64 taken per round).
User code is deterministic, so the last run — with every answer known — is the result.
Rejected: calling the engine back from the interpreter while user code runs. The host would
hold `&mut` on itself while the engine needs it to measure leaves (and nested custom
layouts), which needs interior mutability across the engine boundary or an `unsafe` back
pointer. Re-running is cheaper to reason about and naturally handles nesting: the inner
layout runs while the outer one is not executing.

Consequences: a layout method may run several times per arrangement (the engine caches the
arrangement of a custom node per proposal within a pass); a method that faults or returns
NaN gives a `ZStack`-like fallback or finite zeros; subviews that `placeSubviews` does not
place are centred with an unspecified proposal, like SwiftUI. Bounds handed to
`placeSubviews` start at `(0, 0)`: positions are relative to the layout, which is what code
written against `bounds.minX` expects. `LayoutSubview.priority` is 0 and
`ViewSpacing.distance` is the default 8 pt (not modelled further yet).

`MyLayout { … }`, `MyLayout(spacing: 6) { … }`, `layout { … }` and
`AnyLayout(HStackLayout()) { … }` are recognised by the interpreter (a trailing closure an
initializer does not take is `callAsFunction`, Swift's sugar for `Layout`) and become a
`_LayoutView` native value. Built-in layouts (`HStackLayout`, `VStackLayout`, `ZStackLayout`,
`GridLayout`, `AnyLayout`) map to the existing containers.

### 2. `ViewThatFits` is decided by the engine and pruned by the runtime
`Kind::FirstFit` places only the first child whose ideal size (unspecified proposal on the
constrained axes) fits, or the last one. `layout_detailed` reports the choice
(`Laid::choices`); after the last layout round the runtime removes the other children from
the view tree, so they are neither drawn, nor in the UI tree, nor hit-testable. Their state
and `onAppear` still run once per build (they were built) — acceptable for a static choice.

### 3. Lazy containers fill their cross axis (`CrossFill`)
`LazyVStack`, `LazyHStack`, `LazyVGrid` and `LazyHGrid` answer at least the finite proposal
on their cross axis and align their content in it. The L25 reference shows a `LazyHGrid` of
two 30 pt rows in a horizontal `ScrollView` taking a third of the free height.

### 4. A horizontal scroll view is as tall as its content's answer; ties are served last-first
> Amended by ADR-0019 §1 (Stage 12c): the L31 recording shows the scroll view served *first*
> wherever it sits; ties keep their source order.
A horizontal-only `ScrollView` answers its content's height for the proposed height, without
clamping it to the proposal (`hig/Offscreen` shows it hugging an `HStack`; L25 shows it taking
what its lazy grid takes). In a stack, children of equal flexibility are now served from the
last one: in L25 the scroll view, last in source order and as inflexible as the two grids
(both probes give the same height), is offered a third of the space before them. This tie
order is the hypothesis that explains L25; fixture `L31_LazyContainers` pins the alternatives
(scroll view first, a single one, two of them, beside a greedy color) for the next recording.

### 5. `Grid` is its own kind; rows are placed by the grid
`Kind::EagerGrid` sizes columns by their widest single-column cell (sharing a finite width
like a stack, least flexible column first), rows by their tallest cell, and aligns each cell
in its slot (`gridColumnAlignment`, `GridRow(alignment:)`, grid alignment). Views outside a
`GridRow` span every column and widen the grid unless `gridCellUnsizedAxes(.horizontal)`.
`Kind::GridRow` nodes keep a frame (the row) and their cells as children: the grid stores
each row's placements in the engine while it is arranged, and the row reads them when it is
placed (outside a grid, a `GridRow` is an `HStack`). `gridCellAnchor` is ignored.

### 6. `GeometryProxy` and geometry values
The proxy carries its size, its global frame (`frame(in: .global)`; `.local` is its bounds;
`.named` is treated as global) and the safe-area insets its frame extends into. `CGRect`
gains its computed members (`minX` … `maxY`, `midX`, `origin`, `size`) and
`ProposedViewSize` its constants. `position(x:y:)` is a layout kind (greedy, child centred on
the point).

## Consequences
- `Measure` gains a defaulted `custom` method; `layout()` is unchanged and
  `layout_detailed()` adds the `ViewThatFits` choices.
- New layout kinds `EagerGrid`, `GridRow`, `FirstFit`, `Custom`, `Position`; nodes gain `fill`
  and `cell`.
- The tie order and the lazy fill are measured on one fixture (L25); L31–L35 carry
  identifiers so the next macOS recording confirms or corrects them. Until then their verdicts
  are SwiftPeek's prediction.
- `AsyncImage` never loads (offline, deterministic): placeholder, `.empty` phase or a gray
  fill, with the `view.async-image` diagnostic.
