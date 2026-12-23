# ADR-0009 — SF Symbol equivalents compiled ahead of time, `ios18` theme, controls, grids and scrolling

- Status: accepted (Stage 5)
- Date: 2026-12-12

## Context
Stage 4 (ADR-0008) drew SF Symbols as a neutral glyph and composed a handful of controls with
iOS 18 metrics written inline in `views.rs`. Stage 5 must make the corpus screens look like
iOS: ~400 symbol names from permissive icon sets, the common controls (pickers, sliders,
steppers, progress views, gauges…), list styles, lazy grids and scroll views with an offset —
without breaking determinism (no libm on the drawing path, pixel-exact goldens on every
platform), without new runtime dependencies, and without Apple assets.

## Decisions

### 1. Symbols are compiled by `cargo xtask symbols` into committed binary data
- `crates/symbols/mapping.txt` maps SF Symbol names to `ph` (Phosphor 2.1.1, MIT) or `lu`
  (Lucide 1.91.0, ISC) icons, with a `fill` flag. Derived names (`.fill`, `.circle`,
  `.square`, `.slash` and their `.fill`) are added when the Phosphor file exists.
- Only the SVGs the table uses are vendored in `assets/symbols/` (with each set's license);
  `cargo xtask symbols --import <phosphor-pkg> <lucide-pkg>` refreshes them from the npm
  packages (`@phosphor-icons/core`, `lucide-static`).
- The compiler (xtask, so not in the product binary) parses the SVGs, converts arcs to cubics
  and expands Lucide's strokes (round caps and joins; 1.5 units for the regular weight,
  2.25 for bold) with **kurbo** — already in the product dependency tree through `vello_cpu`,
  so no new crate. Outlines are normalised to nonzero winding and quantised to `i16` in
  1/4096 of the glyph box: `crates/symbols/data/symbols.bin` (≈ 588 KB, 1 310 names,
  1 678 glyphs), embedded with `include_bytes!`, plus the coverage report `docs/symbols.md`.
- The runtime only decodes the table and fills paths (no trigonometry, no stroke expansion), so
  the transcendental functions run once, on the maintainer's machine, and goldens stay
  identical across platforms. A test (`committed_symbol_data_is_up_to_date`) regenerates the
  data and compares it with the committed files.
- Resolution: exact name, then the bold variant for weights ≥ semibold, then fallbacks (drop
  `.fill`, then shorter dotted prefixes) reported as `symbol.approximated`; nothing at all ⇒
  neutral glyph + `symbol.unmapped`.
- `foregroundStyle(a, b)` draws `.fill` symbols (a shape with the mark knocked out) with the
  secondary style, an approximation of palette rendering good enough for badges.

Rejected: rasterising SVGs at runtime (needs an SVG parser and stroke expansion in the product
and libm on the drawing path); an icon font (no `.fill`/weight mapping, larger); compressing the
data now (the binary budget allows it; noted as debt).

### 2. System chrome and control metrics live in an `ios18` theme
`crates/runtime/src/theme.rs` holds the metrics as plain data (`ListMetrics`, `ButtonMetrics`,
`ControlMetrics`, `BarMetrics`) in one `Theme` constant, `IOS18`; the builder keeps a
`&'static Theme`. Controls (`controls.rs`), lists (`list.rs`) and bars (`bars.rs`) read it, so an
`ios26` theme can be added without touching layout or semantics (ARCHITECTURE §4.4).

### 3. Controls are ordinary view nodes, plus four drawing primitives
*Update (Stage 20b)*: the options of a picker and the pages of a `TabView` that come from a `ForEach` carry the
identity of their element as their tag, unless they have a `.tag`. In a `ForEach` over a range without `id:`,
the tag is the **position**: `ForEach(2..<9)` with the selection 2 shows 4. Both were read from the iOS 18.6
Simulator (`conformance/probes/ProbeTags.swift`, `ProbePages.swift`). One case differs: with an optional
selection iOS shows no value (the types are not the same), and SwiftPeek shows the option, because the
interpreter does not keep that a value is optional.

Pickers (menu, segmented, inline, wheel, navigation link), steppers, toggles (switch and button
styles), labels, text fields (plain and rounded border), date and color pickers, links, menus,
`ShareLink`, `EditButton`, `ContentUnavailableView`, `TextEditor`, `DisclosureGroup`, `GroupBox`
and `ControlGroup` are composed from stacks, text, shapes and symbols (`compose.rs`), so they lay
out with the SwiftUI rules and show up in the layout snapshots. Four new `Draw` items cover what
cannot be composed: `Slider`, `Progress` (linear bar), `Spinner` and `Ring` (circular gauge).
The spinner uses constant 45° unit vectors; the ring's arc and round caps are cubic Béziers
whose control points come from a deterministic polynomial `sin_cos_turns`
(`crates/render/src/trig.rs`, f64 Taylor series after quarter-turn reduction). Custom
`ButtonStyle`s are called through the interpreter: `makeBody(configuration:)` with a
`ButtonStyleConfiguration` native (`label`, `isPressed: false`, `role`).

### 4. Lazy grids and scroll offsets in the layout engine
- `Kind::Grid { spec }` indexes a side table of `GridSpec`s (tracks, axis, spacing, alignment)
  shared by the view tree and the layout tree. Tracks resolve like SwiftUI: fixed first,
  adaptive expanded to as many tracks as fit, the remaining space shared by flexible tracks
  (smallest maximum first); rows/columns are sized by their tallest/widest cell.
- `Kind::Scroll` gains an `offset`; layout clamps it to `[0, content − viewport]` and places the
  content at `−offset`. A horizontal-only scroll view is as tall as its content (a carousel in a
  `VStack`); otherwise a scroll view takes the proposal.
- Offsets are session state keyed by the scroll view's identity: `Session::scroll(id, dx, dy)`
  moves it (returns `false` when it cannot move), and the stored offsets are clamped against the
  frames of every render. A vertical scroll view that reaches the bottom of the safe area clips
  at the screen edge, so content shows under the home indicator like on a device.

### 5. Static system bars now, behaviour in Stage 6
The navigation bar (large or inline title, `toolbar` placements leading / trailing / principal,
`searchable` field, bottom toolbar) and `TabView` (iOS 18 `Tab` and `.tabItem`, selection,
badges, filled symbol for the selected tab, page style with index dots) are drawn statically.
Pushing screens, switching tabs, presenting sheets and editing text stay in Stage 6. Row options
(`listRowBackground`, `listRowInsets`, `listRowSeparator`, `badge`) and toolbar items travel
through builder side channels collected while the row / root is built.

## Consequences
- The corpus renders with 2 placeholders over ~1 500 nodes (0.1 %), both expected (a parse
  error in `18_half_typed`, Swift Charts in `20_dashboard_charts`).
- Editing the mapping requires `cargo xtask symbols`; a stale data file fails the test suite.
- The product binary grows by the symbol data (~0.6 MB uncompressed).
- Identity of generated background nodes is now derived from their content's identity
  (`…|background`), which changed some ids in the UI-tree snapshot.
