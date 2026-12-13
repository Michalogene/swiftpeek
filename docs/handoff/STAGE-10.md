# Handoff — Stage 10: HIG checks and richer diagnostics

## Summary
SwiftPeek now checks the rendered screen against six Human Interface Guidelines rules and
reports the results as `hig` diagnostics that name UI-tree elements. The UI tree gained
**visible frames**: a layout frame clipped by `.clipped()` / clip shapes, scroll viewports and
the screen. The agent of the Stage 9 acceptance run was misled by the unclipped frame of the
`scaledToFill` placeholder; that element now reports `visibleFrame` 200 pt high.
`get_diagnostics` filters by category (one or several), code (exact or prefix) and element.
The window draws an optional overlay of the findings (Ctrl+H, toolbar, context menu). The
overlay never reaches screenshots: a test checks that the PNG bytes are unchanged with it on.
The CLI gained `render --hig` and `--hig-overlay`. v0.1.0 is still **not published**; it waits
for the maintainer's OK.

## Delivered
- **Visible frames** (`crates/runtime/src/visible.rs`). `visible::frames(tree, frames,
  screen, safe_bottom, clips)` walks the tree iteratively and intersects each layout frame
  with the clips of its ancestors. `Clips` picks which clips apply: the screen, scroll
  viewports (with the painter's safe-bottom extension) and shape clips (`.clipped()`,
  `clipShape`, placeholders). `Rendered::visible_frames()` uses all of them. `Rendered` also
  carries `safe_area`, `truncated` (nodes whose text the painter elided) and `content_len`
  (display-list items before the device chrome).
- **UI tree**: each element has an optional `visibleFrame` (emitted only when it differs from
  `frame`) and `offscreen: true` when nothing of it is visible. Both appear only with frames
  included. Acceptance 02's hero placeholder: `frame` 370×370 at y = −7, `visibleFrame`
  370×200 at y = 0 (tested).
- **`crates/lint`** (`swiftpeek-lint`, engine-side, `#![forbid(unsafe_code)]`, no new
  third-party dependency). `check(&Rendered, &DeviceProfile) -> Vec<Finding>`, at most 25
  findings per code, in tree order. Only the top presentation layer is checked (a sheet,
  alert or menu hides what is below). Device chrome and system controls are exempt.
  | code | rule |
  |---|---|
  | `hig.touch-target` | tappable hit area < 44×44 pt (list rows use the row; fields, disabled controls, system controls and system-styled buttons exempt) |
  | `hig.safe-area` | content under the Dynamic Island, the status bar band or the home indicator (scrolled content and vertical-scroll content over the home indicator exempt) |
  | `hig.offscreen` | content past a screen edge on an axis no scroll view can bring into view (shape-clipped frame) |
  | `hig.contrast` | WCAG 2 ratio of text against the pixels behind it (< 3:1 warning; < 4.5:1 for small text, warning; system label / tint colors skipped in the 3–4.5 band) |
  | `hig.text-truncated` | elided text: info for `lineLimit` or chrome, warning for a frame too short; warning for text cut by a clip |
  | `hig.overlap` | two different texts drawn over each other; tappable hit areas overlapping (not nested) |
- **Contrast on pixels**: the background is rendered at scale 2 from the display list without
  glyphs and without the device chrome. The text colour is composited over it. Up to 24×8
  samples are taken, and the 10th-percentile ratio is kept. sRGB → linear uses an 8-bit LUT
  (no `powf`: determinism rule).
- **Engine**: `get_diagnostics` adds the HIG findings, computed on demand and cached by
  (generation, device, appearance). Each one carries `element` (ref) and `frame`. New
  filters: `category` (string or array, validated), `code` (exact, or prefix such as `hig`
  or `hig.`), `element`. New `byCategory` counts; the summary says how many findings come
  from HIG checks. Action diffs do not run the checks (by design, cost).
  `Engine::hig_findings()` serves the window.
- **Window** (`shell-win`): a "HIG overlay" toggle (toolbar icon `checklist`, Ctrl+H, context
  menu, checked state). It draws a tinted box, an outline and a tag chip for each finding on a
  copy of the display list. The title shows "— HIG: N finding(s)" while the overlay is on. The
  frame key includes the overlay state, so toggling repaints at once.
- **CLI**: `swiftpeek render --hig` prints the findings as `// diagnostic` lines and a count;
  `--hig-overlay` draws them on the PNG.
- **Fixtures** `fixtures/hig/` (8 screens + `EXPECTED.md`): `Clean` (no finding),
  `TouchTargets`, `SafeArea`, `Offscreen`, `Contrast`, `Truncated`, `Overlap`, `TopLayer`.
  Each has cases that must and must not be reported. Syntax snapshots added (100 % clean).
- **Corpus report** (insta snapshot `corpus_report`): all `fixtures/corpus` and
  `fixtures/acceptance` previews, light and dark. Calibration took it from 354 findings to
  **141** (80 touch-target, 61 contrast warnings) in 15 of the 31 projects. They were
  reviewed one by one: small icon buttons ("Forgot password?" 108×18, 34 pt habit circles),
  tertiary text, white text over the approximated material of the weather card.
- **Docs**: `docs/mcp.md` (visible frames, `get_diagnostics` arguments, HIG),
  `docs/diagnostics.md` (HIG table), README (Ctrl+H), `docs/manual-checklist.md` (new W6b),
  CHANGELOG `[Unreleased]`, ARCHITECTURE §4.12.

## Decisions and ADRs
- **ADR-0015** (new): visible frames and HIG checks. Checks run on the rendered result in a
  separate crate, not in the interpreter. Results are on demand and cached, not in action
  diffs. Only the top layer is checked; chrome is exempt. Contrast uses pixels at scale 2, a
  10th percentile and a LUT. The overlay is drawn only in the window. Severities and the cap
  of 25 per code are recorded there.
- No new third-party dependency. `swiftpeek-lint` depends on runtime, layout, render,
  devices, index and text.

## Deviations from the plan
- Tap and scroll hit-testing still use layout frames (only the reported frames are
  clipped). The painter order decides the target, as before; no behaviour change was needed.
- Text fields are exempt from the touch-target check: their visible height comes from their
  style, which the corpus showed to be noisy. Revisit with Stage 13's Dynamic Type.

## Known issues / debt
- **`ignoresSafeArea()` on a container** extends only the container's frame after layout
  (`extend_to_screen`); its children stay in the safe area. Real SwiftUI lays the children
  out in the extended frame. The `SafeArea` fixture uses offsets because of this. Stage 11
  (differential conformance) should measure and fix it.
- Contrast over **materials** uses the approximated material colour (corpus 06 weather card:
  white text on `.ultraThinMaterial` reports about 1.6:1). Real blur would raise it. Either
  approximate materials better (Stage 13, Liquid Glass) or relax the contrast check over
  materials.
- The Dynamic Island, status bar band and home indicator geometry are estimates from
  `swiftpeek-devices`. Measure them against the Simulator in Stage 11.
- HIG findings are not in action diffs; an agent must call `get_diagnostics` after an
  action. This is documented in `docs/mcp.md`.
- Manual check W6b (overlay in the real window) was not run by hand; it is covered by a
  `#[cfg(windows)]` test that compares window pixels and screenshot bytes.
- Release size and budgets were not re-measured (no release build in this stage). The CI
  budget gate will catch a regression; `swiftpeek-lint` is small (no new dependency).
- Stage 9 debts still open: v0.1.0 not published (no git remote), SignPath not applied for,
  W10 / W12 not checked by hand, Linux goldens never verified (CI has never run).

## Metrics (Windows 11, Rust 1.100.0, 2026-12-13)
- Tests: **755 passed**, 2 ignored, 0 failed (`cargo test --workspace`, debug); fmt and
  clippy `-D warnings` clean. New tests: visible frames (4), lint fixtures and corpus
  report (10 + snapshots), contrast maths, engine HIG diagnostics, filters and navigation,
  CLI `--hig`, window title and overlay (Windows).
- Corpus: 141 HIG findings (80 touch-target, 61 contrast), 0 safe-area / offscreen /
  truncated / overlap in the corpus; `fixtures/hig/Clean.swift`: 0.
- Cost (debug, corpus 22): `render` 311–346 ms, `render --hig` 323–348 ms (about +15 ms, in
  the noise). The engine computes the checks once per generation and appearance.

## Pointers for Stage 11 (differential conformance vs real SwiftUI)
1. Stage 11 needs a **macOS CI runner** with Xcode and the iOS Simulator. No git remote
   exists yet: creating the GitHub repository and pushing need the maintainer's OK (the same
   step as publishing v0.1.0, `docs/release.md`).
2. The harness should dump frames for `fixtures/layout/` (and the `fixtures/hig/` screens)
   from a real app: each view's global frame through a `GeometryReader` /
   `onGeometryChange` probe, keyed by an accessibility identifier. Compare them with
   `swiftpeek render --layout` and write a report of the drifts with a tolerance.
3. Known drifts to check first: children of a container with `ignoresSafeArea()`, the
   safe-area insets and Dynamic Island rect per device, list row heights and insets, text
   metrics (Inter vs SF: widths will differ; compare positions with a text tolerance).
4. Visible frames (`visibleFrame`) and the HIG checks depend on these geometries; rerun the
   `corpus_report` snapshot after each fix and review the change.
