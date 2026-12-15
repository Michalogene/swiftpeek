# Handoff — Stage 12b: gestures, animations in their final state, Swift Charts, async patterns

## Summary
12b delivers the behaviour half of Stage 12. Gestures run on the session's touches, on the
virtual clock, with exact values (drags, `@GestureState`, long presses, counted and located
taps, priorities against scroll views, pull to refresh); agents get a `drag` tool and
`tap {count, duration}`. Animations and transitions are shown in their final state,
`matchedGeometryEffect` places views at their source's frame and `scaleEffect` is drawn. Swift
Charts render as a static chart instead of a placeholder. The async patterns of data-loading
screens (`.task`, `async let`, `Task.sleep`, `@MainActor` models, `refreshable`) run to their
settled state. The conformance harness records SF Symbol metrics (numbers only).

The macOS recording planned for 12b could not run: the three commits 11b, 11c, 12a and the
harness commit were pushed with the maintainer's OK, but the conformance job failed four times
with "The job was not acquired by Runner of type hosted" (GitHub capacity for macOS arm64
runners, runs `49616712689` and `49618045586` ×3). The stage is therefore split: recording
L31–L35 and the symbol metrics, fixing their drifts and using the metrics move to **12c**.

## Delivered
1. **Gestures** (`crates/runtime/src/gesture.rs`, ADR-0018 §1): `.gesture`,
   `.simultaneousGesture`, `.highPriorityGesture` (`including: .none / .subviews` turn them
   off), `DragGesture(minimumDistance:coordinateSpace:)` with `onChanged` / `onEnded` /
   `updating` and a full `DragGesture.Value` (`location`, `startLocation`, `translation`,
   `velocity`, `predictedEndLocation`, `predictedEndTranslation`, `time`),
   `LongPressGesture` and `onLongPressGesture(minimumDuration:…perform:onPressingChanged:)`
   (and the `pressing:` overload), `TapGesture(count:)`, `SpatialTapGesture`,
   `onTapGesture(count:)` and `onTapGesture { location in }`, composition
   (`simultaneously`, `sequenced`, `exclusively`, `map`), `@GestureState` reset at the end of a
   gesture, `refreshable` on a pull of 60 pt at the top of a scroll view or list. Session API:
   `touch_begin` / `touch_move` / `touch_end`, `swipe`, `long_press(_at)`, `tap_count(_at)`
   (a pull in `touch_end` runs the refresh). Unsupported shapes give `view.unsupported-gesture` (info).
2. **Agents and window**: MCP `drag {from, to | by, steps?}` (13 tools now),
   `tap {count?: 1–3, duration?: 0–60 s}`; the window posts touches while dragging and a long
   press when the button is held 0.5 s without moving. The UI tree has `gestures` on elements
   (`"drag"`, `"tap×2, longPress"`…); drag-only views are `group` containers.
3. **Animations** (`crates/runtime/src/animate.rs`, ADR-0018 §3): `phaseAnimator` (first
   phase), `keyframeAnimator` (initial value), `matchedGeometryEffect` (two extra layout passes:
   size, then position), `scaleEffect` as a display-list transform about its anchor
   (`Draw::Scale`), `rotationEffect` by whole turns as the identity. Surface added to the
   registry: `Transaction`, `withTransaction`, the gesture types, `phaseAnimator`,
   `keyframeAnimator`. The interpreter now calls a static method that shares its name with a
   static property (`.easeInOut(duration: 0.3).delay(0.1)`).
4. **Swift Charts** (`crates/runtime/src/chart.rs`, ADR-0018 §4): `Chart` (content, data,
   `id:`), `BarMark` (vertical, horizontal, `xStart/xEnd`, `yStart/yEnd`, stacked by category,
   `position(by:)` groups, `width:` / `height:` as `MarkDimension`), `LineMark` (series by
   `foregroundStyle(by:)` or `series:`, `symbol`), `PointMark`, `AreaMark` (stacked series,
   ranges), `RuleMark`, `RectangleMark`, `SectorMark` (`innerRadius`, `outerRadius`,
   `angularInset`); `foregroundStyle`, `cornerRadius`, `opacity`, `lineStyle(lineWidth:)`,
   `symbolSize`; `chartXAxis` / `chartYAxis` (visibility, `AxisMarks(position: .leading)`),
   `chartLegend(.hidden)`, `chartXScale` / `chartYScale` (`domain:` ranges, arrays,
   `.automatic(includesZero:)`), `chartForegroundStyleScale` (mapping, `domain:range:`). Other
   chart modifiers and `annotation` are accepted and not drawn; non-mark content gives
   `view.unsupported-chart-content` (info). `Charts` is `Partial` in the module table;
   `BarPlot`… and the selection / scroll modifiers stay stubs.
5. **State fix** (ADR-0018 §5): a closure reading a binding into a `@State` collection while
   that collection is mutated sees its value (`items.removeAll { $0.id == item.id }` in
   `ForEach($items)` removed nothing before).
6. **Gesture lookup**: a locator finds a recognizer on the located view, its ancestors, then
   inside it (identifiers usually sit outside the gesture modifiers).
7. **Harness**: `conformance/harness/Sources/Symbols.swift` records, for the 1 310 mapped
   symbols, the `UIImage` size, alignment insets and baseline and the SwiftUI size at 100 pt,
   plus a weight × scale grid for 10 symbols; `crates/conformance` generates the symbol list
   and parses the table (`Reference.symbols`). Pushed in `250d545`.
8. **Fixtures**: corpus `30_gesture_board`, `31_animated_settings` (golden in dark),
   `32_sales_charts`, `33_async_feed`, each with `EXPECTED.md`, golden image and snapshots;
   corpus 20 now draws its bar chart; `fixtures/degradation` uses a `Map` where it used a
   `Chart`.
9. **Tests**: `crates/runtime/tests/gestures.rs` (11: drags, minimum distance,
   `@GestureState`, long press, counted / located / `TapGesture` taps, priorities with scroll
   views, refresh, the three corpus screens driven end to end, the state fix),
   `crates/runtime/tests/charts.rs` (5), chart unit tests (nice domains, number labels, short
   dates), protocol parsing of `tap` / `drag`, an engine MCP test driving corpus 30 with
   `drag` and `tap {count, duration}`.

## Decisions and ADRs
- **ADR-0018** (new): gestures on the session's touches, two agent affordances, final-state
  animations, Swift Charts as one static leaf, state readable while mutated, symbol metrics as
  numbers.
- No new dependency. `Draw` gains `Scale` and `Chart` (public types `ChartDraw`, `ChartMark`,
  `ChartValue`, `MarkKind`, `MarkSize`).

## Deviations from the plan
- **Split**: the L31–L35 recording, their drift fixes and the use of the symbol metrics move
  to 12c (no macOS runner could be acquired). The ROADMAP stage text says so.
- The 12b commit is **local** (the maintainer's push authorization covered 11b–12a and the
  harness commit, both pushed).

## Known issues / debt
- **Charts are approximations**: band ratio 0.6, 6.2 pt points, caption 2 labels, y labels
  vertically centred on their grid lines on the trailing side, vertical grid lines at the
  centre of categorical bands, numeric x labels leading-aligned on their tick, legend always
  below. Dates are categories (evenly spaced, "Dec 15"), not a time scale. Lines are straight
  (interpolation methods ignored), all symbols are circles, dashes ignored, no annotations.
  A chart in a `ScrollView` without a `frame(height:)` takes the flexible default height.
- **Gestures**: magnification and rotation never fire (one pointer); handlers on a composed
  gesture are dropped (diagnostic); `frame_of` / the UI tree report the layout frame of an
  `.offset` view, not its moved frame (SwiftUI's accessibility frame moves).
- **Animations**: `rotationEffect` by other angles is still not drawn (info diagnostic);
  repeating animations show their start.
- Interpreter: `Double((i * 37) % 11 + 2)` types the integer literals as `Double` and faults on
  `%` (seen while writing a scratch chart; pre-existing, not fixed).
- Emoji have no glyph (no emoji font is bundled); fixtures use SF Symbols.
- The state fix copies a `@State` collection once per mutation (copy-on-write, like Swift).
- Still open from 11b–12a: L31–L35 unrecorded (hypotheses in `STAGE-12a.md`), Node 20
  deprecation warnings on `actions/*@v4`.

## Metrics (Windows 11, Rust 1.100.0, 2026-12-15)
- Tests: **806 passed**, 2 ignored, 0 failed (`cargo test --workspace`; 785 in 12a). fmt and
  clippy `-D warnings` are clean.
- Conformance with the committed references unchanged: iPhone 16 Pro exact 113, text 92,
  drift 0, accepted 21; iPhone SE 3 exact 128, text 75, drift 0, accepted 23.
- Re-blessed and reviewed: corpus 15 (the `scaleEffect(0.85)` is now drawn) and 20 (the chart)
  goldens and layout snapshots, index / interpreter snapshots of corpus 20, the degradation
  syntax snapshots, the lint corpus report (touch-target findings of corpus 31); new goldens
  and snapshots for corpus 30–33.
- Debug renders: corpus 20 ~148 ms, corpus 32 ~120 ms. Release size not re-measured (no new
  dependency).

## Pointers for Stage 12c
1. Rerun the macOS job: `gh workflow run conformance.yml -f ios=18` (or rerun run
   `49618045586`). If GitHub still cannot provide a `macos-15` arm64 runner, consider an
   Intel label (`macos-15-intel` / `macos-13`) in `.github/workflows/conformance.yml` — a
   workflow change to agree with the maintainer first.
2. Download the two artifacts into `fixtures/conformance/` (`iphone-16-pro.json`,
   `iphone-se-3.json`), run `cargo xtask conformance compare`, fix L31–L35 starting with the
   L31 hypotheses of `STAGE-12a.md` (flexibility probe of fill-to-proposal views, tie order),
   list the understood rest in `accepted.txt` with reasons, re-bless the report snapshots.
3. Symbol metrics: `Reference.symbols` (`crates/conformance/src/reference.rs`) holds them;
   derive a compact table (numbers only) into `crates/symbols` (e.g. through
   `cargo xtask symbols`) and use it in `build.rs` `symbol_node` instead of the 1.1× square
   model; update the symbol lines of `accepted.txt`.
4. Optional: add a chart fixture to the harness (identified `Chart` frames only measure the
   chart's frame; mark positions need a snapshot comparison) to calibrate the proportions in
   `chart.rs`.
