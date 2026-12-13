# ADR-0015 — HIG checks on the rendered screen and visible frames

- Status: accepted (Stage 10)
- Date: 2026-12-13

## Context
Stage 10 adds the Human Interface Guidelines checks of ARCHITECTURE §4.12 and richer
diagnostics. The Stage 9 live acceptance showed a gap first: UI-tree frames were layout frames,
so an agent read a `scaledToFill` placeholder as 370 × 370 pt at y = −7 although only a 200 pt
high band of it is drawn. Offscreen, truncation and overlap checks need the same notion of
"what is actually visible". Constraints: determinism (same render ⇒ same findings, same JSON),
no new dependency, the screenshot PNGs must not change, the engine crates stay
platform-independent, and the checks must be quiet on ordinary screens — an agent that is told
about non-problems learns to ignore the tool.

## Decisions

### 1. Visible frames in the runtime
`swiftpeek_runtime::visible::frames` walks the tree once with a clip rectangle: the screen,
then each `Draw::Clip` node (`.clipped()`, `clipShape`, scroll views and lists, presentation
cards) and placeholders' own bounds, with the painter's rule that a vertical scroll view
reaching the bottom of the safe area shows content down to the screen edge. Clip shapes count
as their frames. Hidden and zero-opacity subtrees have no visible frame. `Clips` selects which
kinds apply (all; screen and scroll only; shapes only), which the checks use to tell "cut by
the screen" from "cut by its own clip". `Rendered` gains `safe_area`, `truncated` (text nodes
the painter drew with "…") and `content_len` (where the system chrome starts in the display
list).

The UI tree keeps `frame` as the layout frame (it says where scrolled-out content is, which
`scroll {to}` needs) and adds `visibleFrame` when only part of it is drawn and
`offscreen: true` when none is.

### 2. `crates/lint`: six checks on frames and pixels
`check(&Rendered, &DeviceProfile) -> Vec<Finding>` (code, severity, message, hint, node, rect,
tag, source). A context computes per node, once: parents, depth-first order, the three
visible-frame variants, top layer, system chrome, system control, field, disabled, scroll axes
and scrolled state, list row, opacity product. Checks:

- `hig.touch-target`: tappable views under 44 × 44 pt (the list row is the hit area inside a
  list).
- `hig.safe-area`: text, symbols, fields and tappables over the Dynamic Island, the status-bar
  band or the home indicator (device geometry from `swiftpeek-devices`).
- `hig.offscreen`: content whose shape-clipped frame goes past a screen edge along an axis no
  ancestor scroll view scrolls.
- `hig.contrast`: the screen is rasterized once more **without glyphs and without chrome** at
  scale 2; for each text, its fill colors (gradient stops included) with the view's and its
  ancestors' opacity are composited over up to 24 × 8 background samples under the visible
  frame; the ratio is the 10th percentile, so a gradient or image is judged by its worst part
  without one pixel deciding. Luminance comes from a 256-entry table of the sRGB transfer
  function (no `powf`: identical results on every platform).
- `hig.text-truncated`: painter-truncated texts, and texts whose visible frame is smaller
  with shape clips than with screen and scroll clips only.
- `hig.overlap`: texts over other texts (not the same string: echo effects), tappable views
  with intersecting hit areas (not nested).

At most 25 findings per code; order is fixed (code order, then tree order).

### 3. Calibration: what is *not* reported
Measured on the 29 corpus screens and both acceptance scenarios in light and dark (the
reviewed snapshot `crates/lint/src/snapshots/…corpus_report.snap`), the first version gave
354 findings, mostly noise; the rules below bring it to 141, all of which we would point out
in a design review:
- only the **top layer** (the last sheet, alert, dialog or menu in tree order, else the
  screen) is checked: what is under a sheet is covered;
- **system chrome** (navigation bar, tab bar, bottom bar, back button, toolbar items, search
  field, alerts, dialogs, menus) and **system controls** (Toggle, Stepper, Slider, Picker,
  DatePicker, ColorPicker, Gauge, ProgressView, segments, Edit / Paste / Rename buttons) use
  Apple's metrics and colors and are not checked for size, safe area, contrast or overlap;
- buttons drawn with a **system style** (`.bordered`, `.borderedProminent`: they size like
  system controls) and **text fields** are not touch-target findings;
- inside a **list**, the row is the hit area;
- scroll content under the home indicator is expected (it scrolls past it), so is scrolled
  content under the status bar;
- **contrast** below 3:1 is a warning for any text; 3:1–4.5:1 on small text is info, but not
  reported when every color of the text is one of Apple's label or tint colors
  (`secondaryLabel` is 3.4:1 on white, `systemBlue` 4.0:1 — Apple's choice, not the app's);
  disabled controls and field text (placeholders) are exempt as in WCAG.

### 4. On demand in the engine, never in action diffs
Contrast needs a raster; the engine does not rasterize on actions. HIG findings are computed
when `get_diagnostics` asks for category `hig` (or for all), cached by (generation, device,
appearance), and converted to diagnostics of category `hig` with the element ref
(`Snapshot::element_of(node)`), the source location of the node or its nearest sourced
ancestor, and the `frame` concerned. Action results stay as fast and as small as before.
`get_diagnostics` also gains `category` as an array, `code` (exact or dotted prefix) and
`element` filters, and `byCategory` counts.

### 5. Window overlay, outside the engine's pixels
`swiftpeek_lint::overlay` draws a tinted outline and a short tag per finding (color by code)
on a **copy** of the display list. The window's frame hook draws it when the overlay flag is
on (Ctrl+H, a toolbar button, a menu entry) and adds the count to the window title. The flag
is part of the published-frame key, so toggling re-renders. Engine screenshots and the copy
command never see it (tested). `swiftpeek render --hig` lists the findings with the other
diagnostics; `--hig-overlay` draws them on the PNG.

## Consequences
- Agents get located, actionable HIG feedback and can tell what is really visible; the
  overlay gives people the same view.
- The checks depend on the fidelity of layout and paint: a layout difference with real
  SwiftUI becomes a wrong finding. Known one: `ignoresSafeArea()` on a container extends its
  frame but not its children's (Stage 4 model), so content of such a container is not
  reported under the island although SwiftUI would put it there; Stage 11's differential
  harness should catch it.
- Contrast is measured on our rendering: approximated materials (ADR-0009) make the
  measurement approximate there too.
- The corpus report snapshot is the review surface for any change of rules.
