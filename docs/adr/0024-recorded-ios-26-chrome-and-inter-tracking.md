# ADR-0024 — Recorded iOS 26 chrome, landscape glass bars and an Inter tracking table

- Status: accepted (Stage 13d)
- Date: 2026-12-17
- Amends: ADR-0022 §2 (the `IOS26` values), ADR-0020 (the iOS 26 landscape insets)

## Context
ADR-0022 built the `IOS26` theme from pixel measurements of the iOS 26.2 screenshots, because
that conformance run wrote no JSON. The harness fix of Stage 13c worked: run 49892977594
(iOS 26.2, Xcode 26.3, `macos-15-intel`) recorded all six devices with their chrome view
trees (`chrome.views`), the control and navigation galleries (`galleryViews`) and the fixture
frames. The 17 Pro, 17 Pro Max and Air references are committed in `fixtures/conformance/`.
Its screenshots are out of step with the harness (they show fixtures, not the bars): only
numbers from the JSON are used.

Under the 13c theme the three devices had 54 / 58 / 59 drifts. The 13c handoff also left the
iOS 26 landscape bars unimplemented and an SF Pro width fixture (`L39_TextWidths`) waiting for
a tracking decision.

## Decisions

### 1. `IOS26` comes from recorded frames
What the run recorded replaces the estimates (the remaining screenshot values are marked so in
`theme.rs`: glass paint, card radius, knob shapes, the search field's position in its 60 pt):
- **Layout margin**: 16 pt up to the 402 pt 17 Pro, 20 pt from the 420 pt Air (`wide_screen`
  410), and 16 pt in landscape on every device (`landscape_compact`; iOS 18 keeps the portrait
  margin). The bar items, the large title and the search field use the same margin.
- **Lists**: 52 pt rows, text 15.83 pt from the row edges, a `Color` row content 22 pt high;
  inset-grouped headers 10 pt from the content top and from the card, footers 8 pt under the
  card and 16 pt from the next header; plain headers 62.33 pt. A `Label` row is as high as
  its title (the icon is centred on it); a `Toggle` in a row is as high as its label and a
  `Slider` 22 pt, the controls overflowing their frames (`list_row_compact`).
- **Navigation bar**: 54 pt from the top safe-area inset — a 44 pt item row (glass circles and
  capsules at the margin, the title centred on the row) and 10 pt below; 106 pt with a large
  title (3.67 pt above it, 7.67 pt below); `.searchable` adds 60 pt. A bar button's frame is
  its glass less 4 pt on every side, its label 12 pt from the frame's sides.
- **Tab bar**: a 62 pt capsule from the top of the 49 pt bar, buttons 94 × 54 pt, 86 pt apart
  (they overlap by 8 pt), the selected pill as large as the button.
- **Controls**: segmented control 31 pt; sheets start at the top safe-area inset.
- **Devices**: landscape insets of the 17 Pro and Pro Max (0, 62, 20, 62) and Air (0, 68, 20,
  68) — iOS 26 has no top inset in landscape; corner radius 62 pt measured on all three.

### 2. Landscape glass bars
`CompactGlassBars`: the navigation bar starts 24 pt below the screen top (the safe area has no
top inset) with its items 38 pt from the screen's side edges, i.e. inside the side insets
(a negative padding of the row); the tab bar is a 44 pt capsule centred at the top of a 44 pt
bar above the 20 pt bottom inset — so in landscape the tab bar *does* shorten the content's
safe area — with buttons fitted to an icon beside a 12 pt title (6 pt before the icon, 8 pt
between, 10.67 pt after, 4 pt apart).

### 3. Grouped toolbar items share one capsule
The views of one `ToolbarItemGroup` sit on a single glass capsule, icons in square cells
(`glass_bar_group`); a single view keeps its own circle or capsule. The bottom toolbar's glass
hangs 7 pt below the bar's top into the bottom inset (recorded on the gallery's bottom item).
Not recorded beyond one item: the group cell sizes are an approximation.

### 4. An Inter tracking table
`L39_TextWidths` shows systematic differences between Inter and SF Pro, identical on the six
devices: from 22 pt (SF's Display cut) Inter is 3–5 % wider in every weight; below, semibold
and bold Inter are 1–4 % narrower than SF Pro Text and regular matches within 0.07 pt per
character. `swiftpeek_text::inter_tracking(size, weight)` adds a correction per character
(interpolated by size and by weight between 400, 600 and 700; the 56 pt row scales above) to
the SF tracking of Inter text (`Design::Default` only; rounded, serif and monospaced designs are
not calibrated). Other strings confirm it ("Cancel" and "Done" in `L27` match to 0.67 pt).

Considered: no table (the 13c position) — rejected: the error is systematic, not per string;
correcting it made 19 to 52 more views exact per device and removed five accepted rules.
A per-glyph width table — rejected: SF Pro is not bundled and its widths cannot be shipped;
per-size tracking only needs numbers recorded by the harness.

## Consequences
- Conformance: drift 0 on all six references; exact views 177 / 174 / 174 → 229 / 226 / 226
  (17 Pro / Pro Max / Air) and 168 / 166 / 193 → 187 / 187 / 223 (16 Pro / 16e / SE).
  Remaining iOS 26 differences are accepted with reasons (Arabic line metrics in L38, the
  xxLarge `Label` row, text cascades, the simulator's pixel grid).
- *Update (Stage 16)*: the L38 difference was not the line metrics of every Arabic text. In the
  recorded frames a SwiftUI `Text` in Arabic keeps SF Pro's line height (20.33 pt at 17 pt); only the
  large title, a `UILabel`, grows: by 5.67 pt at 3× and 5.5 pt at 2×, on iOS 18.6 and 26.2, which one
  line height of 1.353 to 1.363 em explains (`SF_ARABIC_LABEL_LINE_HEIGHT`). On iOS 18 at 3× another
  0.33 pt came from our title insets (3 + 8 pt around 40.67 pt): the title view is 52 pt high on both
  systems, as recorded in `navigationBarLarge`. Both are modelled in `Builder::large_title_insets` and
  the L38 entries left `accepted.txt`. Not recorded: where the Arabic baseline sits in the taller
  label (SwiftPeek keeps the Latin one), and Hebrew titles (no growth).
- Every golden image with large or bold text changes slightly (re-blessed and reviewed).
- The glass paint (fill, rim, shadow), the card radius and the knob shapes are still
  screenshot measurements; a harness screenshot fix is needed to revisit them.
