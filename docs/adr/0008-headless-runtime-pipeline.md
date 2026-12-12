# ADR-0008 — Headless runtime pipeline: view tree, layout, text, display list, raster

- Status: accepted (Stage 4)
- Date: 2026-12-11

## Context
Stage 3 evaluates previews into symbolic values (`Value::Native { ty, member, recv, args }`,
user view structs, lazy builder closures, `Opaque` placeholders). Stage 4 must turn them into a
PNG that looks like iOS, deterministically (same input ⇒ same bytes on every platform), within
50 ms, without ever panicking on real code. ADR-0003 (parley) and ADR-0004 (vello_cpu at the
scalar SIMD level) chose the text and raster libraries; this ADR records how the pipeline is
assembled around them.

## Decisions

### 1. One resolved view tree, mirrored 1:1 by the layout tree
`crates/runtime` builds a `ViewTree` (`tree.rs`): plain data, one node per view **or modifier
that matters for layout or drawing**, each with a structural identity (`id`), a layout `Kind`
(`crates/layout`), a `Draw` (text, shape, image, symbol, placeholder, opacity, clip, shadow…)
and its children. The layout tree is a copy of the node kinds with the same ids, so frames index
both trees. The text dump of the tree with frames is the layout snapshot format; the JSON UI
tree (`--tree`, later MCP `ui_tree`) is written by hand with a fixed key order (no serde).

### 2. Environment resolved while building; modifiers become wrappers
The builder walks values top-down with an `Env` (color scheme, font, foreground style, tint,
line limit, alignment, text case, tracking, button style, disabled, list context…).
Environment modifiers (`font`, `foregroundStyle`, `tint`, `disabled`, `lineLimit`, `bold`…)
only change the `Env` of their content. Layout and drawing modifiers become wrapper nodes
(`.padding`, `.frame`, `.fixedSize`, `.offset`, `.aspectRatio`, `.background`, `.overlay`,
`.border`, `.opacity`, `.clipShape`, `.shadow`, `.hidden`). Semantic-only modifiers
(accessibility, `onTapGesture`…) are passed through; others are ignored with a
`view.unsupported-modifier` info. Controls (`Button`, `Toggle`, `Label`, `List`, `Section`,
`NavigationStack`…) are composed from primitives with iOS 18 metrics, enough for Stage 4
screens; Stage 5 refines them.

### 3. State by identity
A user view's identity is the path of builder positions, types and explicit ids
(`ForEach` rows use their `id`). Its `@State` cells are stored per identity in the session
(`StateStore`) and re-bound on every rebuild (`Interp::with_state_cells`), so taps survive
re-renders; state of views that disappear is dropped after each build. Taps run the button
action / flip the toggle binding through the interpreter's public host API (`host.rs`), with
fuel refilled per event.

### 4. Placeholders keep their modifiers
An `Opaque` value in view position becomes a `Placeholder` leaf (flexible, neutral fill,
diagonals, label). View modifiers applied to an `Opaque` value in the interpreter now build
`View` natives around it instead of being absorbed, so `Map { … }.frame(height: 220)
.clipShape(RoundedRectangle(cornerRadius: 12))` renders a 220 pt rounded placeholder.

### 5. SwiftUI's layout protocol, with two refinements
`crates/layout` implements propose / size / place: stacks serve children by `layoutPriority`
then by increasing flexibility, flexible frames follow the documented formula, `fixedSize`
proposes `nil`, background/overlay are sized by their base, frames snap to `1 / scale`.
Refinements found by the fixtures: inside a priority, **children of finite flexibility are
served before spacers**, which share the rest with infinitely flexible views (`HStack {
Text(long); Spacer() }` keeps the text on one line); `layoutPriority` and the stack axis of a
`Spacer` pass through wrappers. Sizes may be infinite only while a stack probes flexibility.
`GeometryReader` content is built after a first layout pass with the reader's size (up to four
rounds for nested readers).

### 6. Text: Inter variable, Dynamic Type "Large", no system fonts
`crates/text` wraps parley with the bundled `InterVariable.ttf` (OFL, rsms/inter v4.1) as the
only font; no system font is ever read (determinism, legality). Text styles use the iOS
Dynamic Type "Large" table; weights and optical size are variation axes; tracking follows the
SF tracking table interpolated by size; italic is synthesized; `.monospacedDigit` maps to
`tnum`; rounded/serif/monospaced designs fall back to Inter until a later stage bundles more
OFL faces. A `Text` keeps the lines that fit its proposed height and truncates the rest with
"…".

### 7. Display list and a platform-independent raster
`crates/render` defines a small display list (fill, stroke, glyph runs, images, shadows, clip
and opacity layers) rasterized by vello_cpu with `Level::fallback()` on one thread, then PNG
(`png`, fixed encoder settings). To make pixels identical on Windows and Linux, the renderer
avoids every libm transcendental on the drawing path: ellipses and circular corners are cubic
Béziers with a constant κ (no kurbo arcs), strokes of closed shapes are even-odd rings
between grown and shrunk outlines (no kurbo stroke expansion of curves, which uses `atan2` and
`sin_cos`), open paths use butt caps and miter joins, and shadows are computed by our own
closed-form Gaussian (Evan Wallace's rounded-box formula with a polynomial `erf` and an `exp`
built from `floor`) instead of vello's blurred rectangle. Glyph outlines still go through
vello's curve flattening, whose segment count uses `powf` (a last-bit difference only matters
when the count lands on an integer boundary); the Linux CI job is the check.

### 8. System chrome drawn by SwiftPeek
The status bar ("9:41", signal, battery), Dynamic Island and home indicator are drawn from the
device profile with our own shapes and Inter, never Apple artwork. The display corner mask
and bezel belong to the window (Stage 8).

## Consequences
- `swiftpeek render <file>` produces a PNG and the UI tree; the same `Session` drives the
  window and MCP later (`render`, `tap`, `hit_test`).
- Goldens are pixel-exact (`fixtures/goldens/`, blessed with `SWIFTPEEK_BLESS=1`), layout
  snapshots are insta text dumps; a failed comparison writes the actual image to
  `target/golden-failures/`.
- New dependencies: parley 0.14.0, vello_cpu 0.5.0, fearless_simd 1.3.0 (pinned to the scalar
  fallback), png 0.18.1 (all MIT/Apache-2.0 with permissive transitive dependencies).
