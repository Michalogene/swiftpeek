# ADR-0018 — Gestures, animations in their final state, and static Swift Charts

- Status: accepted (Stage 12b)
- Date: 2026-12-15

## Context
Stage 12b covers the rest of the "API coverage II" list: gestures beyond a plain tap
(`DragGesture`, long presses, counted and located taps, `@GestureState`, gesture priorities,
`refreshable`), transitions and animations, `matchedGeometryEffect`, basic Swift Charts and the
async patterns of data-loading screens. Every one of these is, in SwiftUI, a function of time
or of a continuous touch. SwiftPeek's rules stay: the same input gives the same PNG and the
same UI tree (no wall clock, ADR-0010's virtual clock only), the engine is total, and the
agent tools stay few.

## Decisions

### 1. Gestures run on the session's touches, deterministically
`.gesture(_:)`, `.simultaneousGesture(_:)`, `.highPriorityGesture(_:)`, `.onLongPressGesture`
and the counted (`count: 2`) or located (`{ location in }`) `.onTapGesture` become a wrapper
node plus a recognizer list registered under the wrapper's identity
(`crates/runtime/src/gesture.rs`). The gesture value is the interpreter's native chain
(`DragGesture(minimumDistance:).updating($s) { }.onChanged { }.onEnded { }`); composition
(`simultaneously`, `sequenced`, `exclusively`) contributes each part's recognizers.
Handlers attached *to a composed gesture* receive a composed value SwiftPeek does not model:
the gesture is dropped with an info diagnostic `view.unsupported-gesture`.

The session drives them:
- a touch (`touch_begin` / `touch_move` / `touch_end`, or `swipe` = a whole drag in frame
  steps) hits the innermost view with a drag recognizer or a scroll view. High-priority
  gestures of ancestors win over the hit view, simultaneous ones run with it; a drag
  recognizer starts after its `minimumDistance`; otherwise the touch scrolls. `DragGesture.Value`
  is built from the last render's frames and the virtual clock (`velocity` from the touch
  steps, `predicted…` from UIKit's normal deceleration);
- `@GestureState` cells are saved when a gesture starts and restored when it ends;
- `long_press(locator, ms)` presses for a virtual duration: `onPressingChanged(true)`, the
  clock jumps `ms`, `perform` runs when `ms ≥ minimumDuration`, then `pressing` is false
  again. No timer runs;
- `tap_count(locator, n)` runs the recognizers with that count; a single tap on a view whose
  gestures do not include a single tap goes to the next tappable ancestor;
- a pull of 60 pt or more on a scroll view at its top runs its `refreshable` action as a task.

Magnification and rotation gestures are recognized without a diagnostic but never fire: the
window has one pointer. A locator finds a recognizer on the located view, its ancestors, then
inside it (an `accessibilityIdentifier` usually sits outside the gesture modifiers).

### 2. Two agent affordances, no new concept
The protocol gains one tool and two arguments rather than a gesture vocabulary:
`drag {from, to | by, steps?}` (one frame of virtual time per step) and `tap {count?}` /
`tap {duration?}` (seconds on the virtual clock; not both). The window maps a mouse drag to
`touch_begin` / `touch_move` / `touch_end` and a press held 0.5 s without moving to a long
press of the held time. Tool count: 12 → 13.

### 3. Animations are shown in their final state
SwiftPeek renders the state a screen settles in, never an intermediate frame:
`withAnimation`, `.animation(_:value:)`, `.transition`, `.contentTransition`, `.symbolEffect`
change nothing on a still frame; `phaseAnimator` shows its first phase (the rest state of a
triggered animator, the start of a repeating one); `keyframeAnimator` shows its initial value.
`matchedGeometryEffect(id:in:isSource: false)` takes the source's frame with two extra layout
passes (size through a `Frame`, then position through an `Offset`); with no source on screen
it does nothing. `scaleEffect` is now drawn, as a display-list transform about its anchor
(layout unchanged, like SwiftUI); a `rotationEffect` by whole turns is the identity.
Rejected: sampling animations at a fixed time — it would make every golden depend on curve
parameters SwiftPeek cannot measure, for no benefit to a static preview.

### 4. Swift Charts are one static leaf
`Chart` builds one flexible node drawing `Draw::Chart` (`crates/runtime/src/chart.rs`). Its
content (data-driven, `ForEach`, conditionals) is flattened into resolved marks:
`BarMark` (vertical / horizontal / ranges, stacked by category, side by side with
`position(by:)`), `LineMark` / `AreaMark` (connected per series in data order), `PointMark`,
`RuleMark`, `RectangleMark`, `SectorMark` (pie, donut, angular inset). Numbers are
quantities on a linear scale with 1-2-5 ticks that includes zero unless
`.automatic(includesZero: false)`; strings, enum cases and dates are categories in order of
first appearance (dates as short dates, evenly spaced). `foregroundStyle(by:)` colors series
from a fixed palette (or `chartForegroundStyleScale`) and adds a legend. The `chart…` view
modifiers travel down the environment. Axis labels, legend and grid are painted with the
caption 2 style; the proportions (bar band ratio 0.6, 6.2 pt points, label gaps) are
approximations to calibrate with the conformance harness. Annotations, selections, scrolling
and interpolation methods are accepted and not drawn. The `Charts` module becomes `Partial`;
vectorized plots (`BarPlot`…) stay stubs.
Rejected: composing charts from shape and text nodes. Axis layout depends on measured label
widths and on the data domain, and the result is not a SwiftUI view hierarchy anyway; a leaf
keeps the tree, the UI JSON (`image` role) and the layout snapshots simple.

### 5. State stays readable while it is mutated
A mutating call on a `@State` value (`items.removeAll { $0.id == item.id }`) used to move the
value out of its cell for the duration, so a binding read inside the closure (`item` from
`ForEach($items)`) saw nothing. The cell now keeps its value and the mutation works on a copy
written back at the end — SwiftUI's get / mutate / set. Cost: one copy-on-write of the stored
collection per mutation, as in Swift.

### 6. SF Symbol metrics come from the harness, as numbers
The conformance harness records, for each symbol SwiftPeek maps, the `UIImage` size,
alignment insets and baseline and the SwiftUI size at 100 pt, plus a weight × scale grid for a
sample. Only these numbers are committed (`fixtures/conformance/*.json`); no Apple glyph or
file is. They replace the 1.1× square model of symbol sizes once a reference has been
recorded (done in Stage 12c, ADR-0019 §2).

## Consequences
- Gesture handlers, long presses and refreshes are testable headlessly and over MCP with exact
  values; a recording of a session replays identically.
- Screens with charts render instead of showing a placeholder; their exact look is an
  approximation until calibrated.
- What a still frame cannot show (animation curves, transition frames, multi-touch) is a
  documented limitation, not a diagnostic: the code is valid and the final state is right.
