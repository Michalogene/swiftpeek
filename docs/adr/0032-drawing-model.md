# ADR-0032 — Drawing model: deferred shapes, canvas log, preference rounds, UIKit values

- Status: accepted (Stage 19a)
- Date: 2026-12-21

## Context
Stage 19a draws what real screens draw beyond rectangles and text: paths and shapes of the project,
`rotationEffect`, `mask`, `blur`, `blendMode` and color filters, `Canvas`, `TimelineView`, `visualEffect`,
preferences and anchors. Real code also reaches SwiftUI through UIKit values: `UIColor` (with a
`dynamicProvider`), `UIFont`, `UIImage`, `AttributedString`, and asks for numbers (`color.resolve(in:)`,
`uiColor.getRed`, `uiImage.size`). Most of these depend on a frame that only the layout knows, and some of
them change the frames others read.

## Decisions

### 1. Shapes wait for their frame
A `Path` is a value of the prelude (`prelude/drawing.swift`): a list of elements, with arcs, ellipses and
nested shapes kept symbolic. A shape the runtime does not know as a kind (`Path`, a `Shape` of the project,
a trimmed, rotated, scaled, inset or transformed shape) is registered while the tree is built
(`ShapeKind::Path`) and its outline is computed once the view has its frame (`shapes.rs`), by calling
`path(in:)` of the project with that rectangle. Outlines are flattened by the render crate (`stroke.rs`:
caps, joins, dashes, trim; `affine.rs`). Depth and element counts are capped; a shape past a cap is drawn
as what was outlined so far, with a diagnostic.

### 2. Effects change drawing, never layout
`rotationEffect`, `scaleEffect`, `transformEffect`, `rotation3DEffect` (flattened, no perspective),
`blur`, `colorMultiply`, `saturation`, `grayscale`, `brightness`, `contrast`, `hueRotation`,
`colorInvert`, `luminanceToAlpha`, `blendMode` and `mask` are draw wrappers (`Draw::{Transform, Blur,
Colors, Blend, Mask}`). The display list gains `PushTransform`, `PushBlend` and `PushEffect`; the CPU
rasterizer draws the group in a layer and composes it. A blur is a separable Gaussian computed in `f32`
(at half size for large radii), so the pixels stay the same on every machine.

### 3. A canvas is a log of drawing commands
`GraphicsContext` is written in Swift (`prelude/graphics.swift`). Its methods append commands to a log
instead of drawing: fill, stroke, draw a resolved text, image or symbol, clip, layer, filter, transform,
opacity, blend mode. The renderer runs once the canvas has its size, after the layout; the runtime then
turns the log into display-list items (`canvas.rs`). Texts, images and symbols the renderer draws are
ordinary views, built and measured apart, so `text.measure(in:)` gives the same numbers as a `Text`.
A canvas never changes the layout. Operations, re-runs (a renderer that measures before drawing) and layer
depth are capped.

### 4. Geometry readers and preferences resolve in rounds
`GeometryReader` content, `visualEffect`, `anchorPreference`, `overlayPreferenceValue` /
`backgroundPreferenceValue`, `onPreferenceChange` and named coordinate spaces need frames. They are
deferred (`preferences.rs`): the tree is laid out, the deferred content is built with the frames it asked
for, then laid out again. Preferences are reduced in tree order with the project's
`reduce(value:nextValue:)`. A change of state made by `onPreferenceChange` is applied like `onChange`, and
the tree is built again. This stops after at most 8 rounds (`MAX_ROUNDS`): a view that keeps changing what
it measures is shown as it is at the last round. Same input, same rounds, so the result stays
deterministic.

### 5. Time-driven views follow the virtual clock
`TimelineView`, `PhaseAnimator` and `KeyframeAnimator` read the session's virtual clock (ADR-0010): a
schedule gives the date of the frame, a phase animator shows its first phase, a keyframe animator its
initial value at time 0 and the value of its tracks as the clock moves. Nothing reads the wall clock.

### 6. UIKit and Foundation values live in the prelude
`prelude/uikit.swift` holds `Color.Resolved`, `UIColor` accessors, `UITraitCollection`, `UIFont` (and
`UIFontMetrics`), `UIBezierPath`, CGRect helpers, `UIEdgeInsets`, `AttributeContainer`, `AttributedString`
(attributes of the whole string; Markdown marks are removed) and `NSAttributedString`. What needs the
engine goes through a `StyleReader` the runtime gives the interpreter: the numbers of a color in the light
or dark appearance (asset catalog colors included), and the size of an image asset. A
`UIColor(dynamicProvider:)` is run once for each appearance when it is made, so it is a plain value with a
light and a dark color. `Image(.logo)`, `UIImage(resource:)` and `UIImage(named:)` draw the asset;
`UIImage(systemName:)` draws the symbol. A string whose parts have their own attributes is drawn as plain
text with the attributes of the whole string.

### 7. Layout values travel with the subviews
`.layoutValue(key:value:)` is kept per node; a custom `Layout` receives, for each subview, the values set
on it or on the view it wraps alone, and `subview[Key.self]` reads them, or `Key.defaultValue`.

## Consequences
- Everything stays on the CPU, in safe Rust, and deterministic.
- A canvas or effect never moves another view, so the conformance harness checks their frames only; how
  they look is checked by goldens reviewed by eye (fixtures `L40`–`L45`).
- Not drawn: perspective of 3D rotations, Metal shaders (`colorEffect`, `layerEffect`, `distortionEffect`
  are unknown modifiers: the view is drawn unchanged, with a warning).
  Parts of an `AttributedString` with their own attributes are drawn since ADR-0037.
