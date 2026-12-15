# Handoff — Stage 12a: layout APIs (lazy containers, `Grid`, `ViewThatFits`, `GeometryReader`, custom `Layout`)

## Summary
Stage 12 (API coverage II) is split in two. 12a covers the layout half: the L25 rule left open
by 11c, `Grid`, `ViewThatFits`, a real `GeometryProxy`, the custom `Layout` protocol,
`position`, and `AsyncImage` as an offline placeholder. 12b keeps the behaviour half
(gestures, transitions and animations, `matchedGeometryEffect`, Swift Charts, `.task` /
async patterns) and the SF Symbol metrics measured by the harness.

The L25 rule is fixed from the committed references (both devices now exact for L25, one
accepted drift fewer). Five new fixtures (L31–L35) carry identifiers; they are in the
generated harness but **not yet recorded**: their conformance verdicts need a macOS run.

| device | exact | text | drift | accepted |
|---|---|---|---|---|
| iPhone 16 Pro, 11c | 100 | 92 | 0 | 34 |
| iPhone 16 Pro, 12a | 113 | 92 | **0** | 21 |
| iPhone SE 3, 11c | 115 | 75 | 0 | 36 |
| iPhone SE 3, 12a | 128 | 75 | **0** | 23 |

## Delivered
1. **L25 rule** (`crates/layout`). Lazy stacks and lazy grids fill their cross axis
   (`Node::fill`, `CrossFill`: grow to a finite proposal, align the content in it). A
   horizontal-only `ScrollView` answers its content's height without clamping it to the
   proposal. In stacks, children of equal flexibility are served from the last one. With
   these three rules the L25 scroll view gets a third of the free height on both devices, as
   recorded; the L25 line left `accepted.txt`.
2. **`Grid` / `GridRow`**: `Kind::EagerGrid` (columns as wide as their widest single-column
   cell, rows as tall as their tallest cell, finite widths shared like a stack), `Kind::GridRow`
   (an `HStack` outside a grid), `gridCellColumns`, `gridColumnAlignment`,
   `gridCellUnsizedAxes`, `GridRow(alignment:)`; full-width views between rows.
   `gridCellAnchor` is accepted and ignored.
3. **`ViewThatFits`**: `Kind::FirstFit`; `layout_detailed` reports which child was chosen
   and the runtime prunes the others from the view tree (not drawn, not in the UI tree).
4. **Custom `Layout`** (ADR-0017 §1): user `sizeThatFits` / `placeSubviews` (with or without
   `makeCache`) run in the interpreter in rounds — unknown `subview.sizeThatFits` answers are
   zero and recorded, the engine measures them and asks again (≤ 8 rounds). `LayoutSubview`
   (`sizeThatFits`, `dimensions`, `place(at:anchor:proposal:)`, `priority`, `spacing`),
   `ProposedViewSize` (constants, `replacingUnspecifiedDimensions`), `ViewSpacing.distance`,
   `HStackLayout` / `VStackLayout` / `ZStackLayout` / `GridLayout` / `AnyLayout`, the
   `callAsFunction` trailing-closure sugar. New module `crates/interp/src/geometry.rs`.
5. **`GeometryProxy`**: `size`, `frame(in: .local | .global | .named)`, `safeAreaInsets`;
   `CGRect` computed members (`minX` … `maxY`, `midX`, `midY`, `width`, `origin`, `size`,
   `isEmpty`). **`position(x:y:)` / `position(_:)`**: `Kind::Position`.
6. **`AsyncImage`**: never loads (offline, deterministic). Shows its `placeholder:`, or calls
   the phase closure with `.empty`, or a `secondarySystemFill` rectangle; Info diagnostic
   `view.async-image` (`docs/diagnostics.md`).
7. **Fixtures** (all views to compare carry an `accessibilityIdentifier`):
   `L31_LazyContainers` (5 previews: scroll view first, alone, two of them, beside a greedy
   `Color`, lazy stacks), `L32_Grid`, `L33_ViewThatFits` (identifiers only on the children
   that SwiftPeek shows, so a wrong choice is reported as a missing view), `L34_GeometryReader`,
   `L35_CustomLayout` (flow layout, equal-width layout, `AnyLayout`).
8. **Tests**: 8 layout-engine tests (fill, tie order, grids, `ViewThatFits`, custom rounds,
   position), 5 runtime tests (proxy frames and insets on the 16 Pro, grid rows, pruned
   `ViewThatFits`, custom layouts and `AnyLayout`, `AsyncImage`), 5 more hostile previews
   (nonsense custom layout, a layout asking 10 000 proposals, `fatalError` in nested layouts,
   empty `ViewThatFits`, `gridCellColumns(100000)`). The conformance identifier test now
   measures every preview of a fixture, not only the first.

## Decisions and ADRs
- **ADR-0017** (new): custom layouts as rounds of questions (no re-entrant calls into the
  engine), `ViewThatFits` chosen by the engine and pruned by the runtime, lazy containers fill
  their cross axis, scroll height and tie order, `Grid` placement through the engine's row
  table, proxy values.
- `Measure` gains the defaulted `custom` method; `layout()` is unchanged, `layout_detailed()`
  returns the choices. No new dependency.

## Deviations from the plan
- Stage 12 split into 12a (layouts, this handoff) and 12b (behaviour). The ROADMAP stage text
  says so.
- The new macOS recording could not be done here: it needs the push (maintainer's OK). The
  L25 rule is therefore fitted to the existing references, and L31–L35 hold SwiftPeek's
  predictions until the next run.
- SF Symbol metrics from the harness move to 12b.

## Known issues / debt
- **Hypotheses to check with the recording** (expect drifts here first):
  - L31 "Color and scroll": a lazy grid's scroll view measures as inflexible (it fills a
    finite proposal but answers its content height to an infinite one), so it is served
    before the `Color` and takes the whole height (the `Color` gets 0). SwiftUI may split
    the height instead; if so, the flexibility probe of fill-to-proposal views is the rule to
    change, not the tie order.
  - L31 "Scroll first" / "Ties": the last-first tie order is inferred from one fixture.
  - Fixed-size grid tracks are centred in a filled width; columns of `Grid` share a finite
    width least-flexible first (not measured).
- `GeometryProxy.frame(in: .named(_))` is the global frame; `LayoutSubview.priority` is
  always 0; `ViewSpacing.distance` is always 8; `LayoutSubview` `dimensions` has no
  alignment guides; `gridCellAnchor` ignored.
- A custom layout re-runs its methods once per round; a hostile layout asking thousands of
  sizes is capped (32 needs per run, 64 per round, 8 rounds) and costs ~4.5 s in a debug
  build (bounded, no crash).
- `ViewThatFits` children that are not shown are still built (their `onAppear` runs).
- `AsyncImage` is not in the conformance fixtures (the network would make the recording
  non-deterministic).
- Still open from 11b / 11c: the 11b, 11c and 12a commits are local; the push runs the first
  gated conformance job. Node 20 deprecation warnings on `actions/*@v4`. Stage 9/10 debts
  unchanged.

## Metrics (Windows 11, Rust 1.100.0, 2026-12-15)
- Tests: **785 passed**, 2 ignored, 0 failed (`cargo test --workspace`; 772 in 11c). fmt and
  clippy `-D warnings` are clean.
- Conformance with the committed references: 226 views per device, 0 drift (table above).
  `cargo xtask conformance prepare` now generates 47 previews (9 new from L31–L35).
- Re-blessed and reviewed: L25 golden and layout snapshot; new goldens, layout snapshots and
  syntax snapshots for L31–L35; the 3 conformance report snapshots.
- Debug render of L31 preview 3 on the SE: ~116 ms. Release size not re-measured (no new
  dependency).

## Pointers for Stage 12b
1. With the maintainer's OK: push (11b, 11c, 12a), then `gh workflow run conformance.yml -f ios=18`,
   download the two references into `fixtures/conformance/`, run
   `cargo xtask conformance compare`, fix L31–L35 drifts (start with the L31 hypotheses
   above), list the understood rest in `accepted.txt` with reasons, re-bless the report
   snapshots.
2. Gestures: `onTapGesture` already exists for taps; add `DragGesture` / `LongPressGesture`
   / `simultaneousGesture` with the MCP `tap` / a new drag input, deterministic (no timers).
3. Transitions and animations render their **final** state (determinism); `withAnimation`
   just runs its body; `matchedGeometryEffect` places the source at the matched frame.
4. Swift Charts (`Chart`, `BarMark`, `LineMark`, `PointMark`, axes) as a basic static
   renderer. `.task` already runs like `onAppear` (`build.rs`); extend the async patterns
   (`async let`, `await` on local work, `Task { }`, `@MainActor` loaders) to run inline.
5. SF Symbol metrics: extend the harness to record `Image(systemName:)` sizes per scale and
   weight for the mapped symbols (numbers only), then replace the 1.1 × square model.
