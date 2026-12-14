# Handoff — Stage 11c: the conformance drifts are fixed or explained

## Summary
Stage 11b's first simulator run left 179 drifting views on the iPhone 16 Pro and 178 on the
SE. 11c fixed them in the handoff's order, re-measuring with the committed references after each
step (no new macOS run: no fixture changed). Every remaining difference is listed with its
reason in `fixtures/conformance/accepted.txt`. The macOS job now gates with
`compare --fail-on-drift`.

| device | exact | text | drift | accepted |
|---|---|---|---|---|
| iPhone 16 Pro, 11b | 41 | 6 | 179 | — |
| iPhone 16 Pro, 11c | 100 | 92 | **0** | 34 |
| iPhone SE 3, 11b | 41 | 7 | 178 | — |
| iPhone SE 3, 11c | 115 | 75 | **0** | 36 |

("text": within the text tolerance, x and width within max(3 pt, 6 %) because Inter is not
SF Pro; y and height are still strict.)

## Delivered (in fix order; Δ counts are 16 Pro drifts after each step)
1. **Text vertical metrics** (`crates/text`, 179 → 79). Lines are SF Pro high
   (`SF_LINE_HEIGHT` = 2444/2048 × size) with the baseline at `SF_ASCENT` = 1950/2048 × size;
   consecutive baselines are `FontSpec::line_height` apart (the Dynamic Type leading, 22 for
   body; `None` for `Font.system(size:)`, where the pitch is the line height); the last line
   has no leading. Parley still breaks lines and shapes Inter; `extract` moves each line's
   glyphs onto the SF baseline. `TextLayout` gains `line_pitch` and `line_height`;
   `fit_text` (runtime) uses them to count the lines that fit a short frame. The runtime's
   `ceil_px` already rounded heights up. Tests: every text style's one-line height, 2/3/5-line
   body, `system(size:)` 20 → 24 and 28 → 33.67, all against the measured values.
2. **Text-to-text stack spacing** (79 → 69): `swiftpeek_layout::TEXT_TEXT_SPACING` = 2 between
   two texts in a `VStack` with default spacing. Text edges are found through passthrough,
   background, overlay, offset and fixedSize wrappers and the first/last child of vertical
   stacks (`Measure::is_text`, `Engine::edge_is_text`). HStacks keep 8 (not measured).
3. **`padding(EdgeInsets(...))`**: the unlabeled `EdgeInsets` argument was resolved by
   another overload and ignored; `padding_insets` now takes an `EdgeInsets` value from any
   argument.
4. **`Circle` is square**: new `Kind::Square` (largest square of the proposal), used for
   `Circle` and circle arcs. In an `HStack` it leaves the rest of the width to its siblings.
5. **Lists** (`list.rs`, theme `ListMetrics` rewritten):
   - UIKit layout margin: 20 pt on screens wider than 380 pt, else 16. It is the
     inset-grouped card margin and the row, header and footer insets.
   - New `Kind::RowPadding`: a row is ≥ 4 pt from its edges and ≥ 11 pt from its text
     (`Engine::text_span` finds where the text sits). Text rows get 11, a `Label` row (27 pt
     icon) or a `Toggle` row stays 44, a wrapped paragraph gets 11 above and below.
   - `Color`/shape rows fill the row (`frame(minHeight: 36, idealHeight: 36)` inside 4 pt).
   - Separators are overlays at the bottom of the row above, so rows are exactly 44 pt apart.
   - Inset grouped: header 17 pt below the section top and 6 above the card; footer 6 below
     the card and 12 under its text; an empty header or footer between sections is 17.5
     rounded up to the pixel (35 at @2x, 35.33 at @3x). First header-less section: 20
     (unchanged, not measured).
   - Plain list: section header 48 pt high; rows at the layout margin.
   - `Label` rows: icon at the large scale, icon column 32 + 12 spacing.
6. **Navigation bar top** (devices + `Kind::BarTop`): `DeviceProfile::navigation_bar_top`
   (56.33 on the 16 Pro, 20 on the SE, measured). A navigation stack that starts at the
   safe-area top rises by the difference and lays its content out in the taller frame, so the
   large-title bar ends at 152.33 as in UIKit.
7. **Toolbar items**: bar buttons are padded 4 pt on every side (28.33 high, +8 wide); the
   search bar under the navigation bar is 52 pt (6 above the field, 10 below).
8. **Sheet content is centred**; the sheet's top gap is 10 pt below the safe area with a home
   indicator, 20 with a home button (content area 72…840 on the 16 Pro, 40…667 on the SE).
9. **Controls**: `Slider` and segmented `Picker` frames 31 pt (the knob stays 27); small
   bordered buttons use the subheadline font with 5 pt vertical padding (28 high); one-line
   text fields are as high as the style's line pitch (22 at body).
10. **Symbols**: `imageScale(.large)` is 1.44 × medium (fitted to the measured large
    `star.fill` and to list `Label` icons, 26.67–27 pt at body). Medium symbols are still
    1.1 × size squares (see accepted drifts).
11. **Truncation**: `lineLimit` truncation keeps as many characters as fit before the "…"
    (binary search over character boundaries), not only whole words, like UIKit.
12. **Conformance tooling**: `Verdict::Accepted`, `compare::Accepted` (parser for
    `fixtures/conformance/accepted.txt`: `<fixture> <id or prefix*> [<device>] <reason>`),
    `DeviceReport::accept`; the report prints each accepted reason under its fixture, the JSON
    report has a `reason` field, and the text-style table shows SwiftPeek's SF line height and
    line pitch. `xtask conformance compare` loads the list from `<fixtures>/conformance/`.
    The macOS workflow runs `--fail-on-drift` (the summary is still written when it fails)
    and also triggers on changes to `accepted.txt`.

## Decisions and ADRs
- **ADR-0016 amended** (decisions 8–10): SF vertical metrics and the new layout rules; a leaf
  that ignores the safe area reports its **drawn** frame (L12: SwiftUI's geometry keeps the
  safe-area layout frame; SwiftPeek's UI tree shows what is drawn, which agents tap and the
  HIG checks measure); accepted drifts and the gate.
- New layout kinds `Square`, `RowPadding`, `BarTop` and the `Measure::is_text` hook are
  documented in `crates/layout`; `docs/devices.md` lists the navigation bar top.
- No new dependency.

## Accepted drifts (each with its reason in `fixtures/conformance/accepted.txt`)
- **Inter widths**: L14 `title` (+3.67 pt), L15 `last-small` (x after a wider title, baseline
  exact), L08 `badge-dot` (follows the badge width), L19 `subtitle` on the SE (different line
  break), `hig/Offscreen` `scrollable-*` (x accumulates along a horizontal scroll).
- **Symbol metrics**: L26 `heart-bold`, `seal`, `star-large`; all of `hig/TouchTargets` (the
  `xmark` symbol is 3.3 pt shorter in SF, which moves the centred stack by 1.67).
- **Decision**: L12 `background` (drawn frame, above).
- **Open rules** (not enough fixtures to pin them down):
  - L25: SwiftUI gives the horizontal `ScrollView` exactly one third of the free height
    (706/3 on the 16 Pro, 575/3 on the SE), served before the two lazy grids; SwiftPeek sizes
    it to its 68 pt content. This implies that a horizontal scroll view is vertically greedy
    and that ties between infinitely flexible children are not served in source order.
  - L24 `inbox`: a badged row's identifier covers the whole row content (362 × 22) in SwiftUI.
  - L28 `unavailable` / `group-box`: SwiftUI leaves `ContentUnavailableView` off the pixel grid
    (614.02 pt); SwiftPeek rounds.

## Deviations from the plan
- Symbols were not given per-glyph metrics: SwiftPeek ships no SF Symbols data, and three
  probed symbols are not enough for a model. Only the large scale was fitted.
- The lazy-grid drift (L25) turned out to be a stack-distribution rule, not a grid rule; it
  is documented rather than guessed.
- Two fixes beyond the list, found while reviewing the reports: text field heights and
  character-level truncation.

## Known issues / debt
- Unmeasured values kept as before: the space above a first header-less list section (20),
  the bottom content inset of lists (20), the split of the search bar's 52 pt (6 / 10),
  HStack text-to-text spacing (8), mini control size fonts.
- `TEXT_TEXT_SPACING` is a constant measured for body over body; SwiftUI derives it from the
  fonts. Pairs of other styles may differ.
- Still open from 11b: the 11b and 11c commits are local (pushing needs the maintainer's OK;
  the push also runs the gated macOS job for the first time). Node 20 deprecation warnings
  on `actions/*@v4`. Stage 9/10 debts unchanged (v0.1.0 not published, SignPath, W10 / W12 /
  W6b by hand, release size re-measure).

## Metrics (Windows 11, Rust 1.100.0, 2026-12-14)
- Tests: **772 passed**, 2 ignored, 0 failed (`cargo test --workspace`; 768 in 11b). fmt and
  clippy `-D warnings` are clean.
- Conformance: 226 views per device, 0 unexplained drift (table above).
- Re-blessed and reviewed: 45 golden PNGs (layout, corpus, bezel: the status bar clock is
  now placed with SF metrics), 41 runtime insta snapshots, 4 lint snapshots (touch-target and
  overlap sizes follow the new text heights), the 3 conformance report snapshots.

## Pointers for Stage 12
1. Push 11b + 11c (with the maintainer's OK) and watch the first gated conformance run. If it
   fails, the report lists the new drifts; a drift that is understood goes into
   `accepted.txt` with its reason, never by loosening the tolerance.
2. Stage 12 covers lazy grids and `GeometryReader`: start with the L25 rule (horizontal
   `ScrollView` vertically greedy; order of ties among infinitely flexible stack children).
   Add a fixture with the scroll view first and last, and with a single flexible view, then
   re-record (`gh workflow run conformance.yml -f ios=18`) and replace both references.
3. Every new fixture should carry identifiers so the gate covers it; new SwiftUI API
   behaviour (gestures, `ViewThatFits`, custom `Layout`) can be measured the same way.
4. Symbol metrics: the harness could record `Image(systemName:)` sizes per scale and weight
   for the mapped symbols (numbers only, no Apple asset) to replace the square model.
