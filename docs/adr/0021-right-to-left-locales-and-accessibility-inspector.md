# ADR-0021 — Right to left by mirroring, a locale table, subtree environments and the accessibility inspector

- Status: accepted (Stage 13b)
- Date: 2026-12-16

## Context
Stage 13b adds right-to-left layout, locales, an accessibility inspector and the iOS 26
look. Before it, `set_environment {locale}` answered "not supported yet", the interpreter
formatted every number and date in `en_US`, the text crate had Latin fonts only, and the UI
tree ignored every accessibility modifier except `accessibilityIdentifier`. The 13a
`.dynamicTypeSize` modifier changed fonts below it but `@Environment(\.dynamicTypeSize)`
read the session's size everywhere.

## Decisions

### 1. Right to left is a post-layout mirror
Layout always runs left to right. `direction::mirror` then reflects the frames of every
subtree whose effective direction is right to left inside its nearest direction-changing
ancestor: a node's new x is `b − (x + w)` of the reflected parent box, and a subtree that
switches back to left to right (`.environment(\.layoutDirection, .leftToRight)`) gets a
translation that keeps its own content unmirrored. `ViewNode.rtl` marks the nodes where the
direction is set (`Some(true)` at the root when the session is right to left).

Mirroring geometry only would also flip what must not flip, so the painter and the builder
complete it:
- text keeps its glyph order (parley shapes bidi runs) and swaps `leading` / `trailing`
  alignment;
- `Switch`, `Slider` and `ProgressView` are drawn mirrored (`ScaleAbout { x: -1 }`), like
  UIKit;
- system chevrons (navigation link, back button, picker rows, disclosure groups) take the
  direction's glyph; `*.forward` / `*.backward` SF Symbols swap glyphs; other symbols and
  images are not flipped (`.flipsForRightToLeftLayoutDirection` is not modelled);
- horizontal scroll views keep their offset as distance from their leading edge (a drag's dx
  is negated) and the back swipe starts from the right edge.

Considered: a direction-aware layout (leading / trailing resolved during placement) —
rejected for now: every container (stacks, grids, `Layout`, alignment guides, overlays,
offsets) would need it, while a mirror is one total pass that cannot break left-to-right
layouts. Known limits: gradients, custom `Shape` paths and `offset(x:)` are mirrored as
geometry, which matches SwiftUI for offsets but not for asymmetric shapes.

### 2. A small locale table instead of ICU
`swiftpeek_interp::locale` holds ten locales (`en_US`, `en_GB`, `fr_FR`, `de_DE`, `es_ES`,
`it_IT`, `pt_BR`, `ja_JP`, `ar`, `he_IL`) as `const` data from CLDR: decimal and grouping
separators (with the minimum grouping digits), native digits, percent and currency patterns,
month and weekday names, the four date styles, 12/24-hour time and list joiners.
`by_id` falls back by language (`fr_CA` → `fr_FR`, `ar_SA` → `ar`, `iw` → `he`, any other
`en_*` → `en_GB`). Formatting builds the `en_US` text first and localizes it (separators,
digits, symbols), so existing formatters keep one code path.

Considered: `icu4x` — rejected for the size budget (data alone is several megabytes) and
for determinism of bundled data across versions; ten locales cover the RTL scripts and the
separator families. (Stage 23 added `zh_CN`, `zh_TW` and `ko_KR`, ADR-0036.) `.dateTime` field builders stay `en_US` (digits localized);
non-Gregorian calendars and string catalogs (`.xcstrings`, Stage 14) are out of scope.

### 3. Subtree environments
`.environment(\.locale, …)`, `.environment(\.layoutDirection, …)` and `.dynamicTypeSize(_:)`
build their content with the interpreter's locale, direction and Dynamic Type size
temporarily set (`EnvReads`), and user views built below re-read their `@Environment`
properties (`refresh_environment`). This fixes the 13a debt for `dynamicTypeSize` reads.
Following SwiftUI, `formatted()` keeps `Locale.current` (the session's locale), while
`Text(_:format:)`, `Text(date, style:)` and environment reads follow the subtree.
An unknown locale identifier in `.environment(\.locale, Locale(identifier:))` keeps the
outer locale and reports `environment.unknown-locale` (info).

### 4. Fallback fonts for Arabic and Hebrew
Inter has no Arabic or Hebrew glyphs. `assets/fonts/noto/` adds subsets of Noto Sans
Arabic (139 KB, variable weight) and Noto Sans Hebrew (24 KB), OFL-1.1, made with
`fonttools` (commands in its README). The text crate's family list is
`"Inter Variable", "Noto Sans Arabic", "Noto Sans Hebrew"`; fontique falls back per
character, so Latin text is unchanged (goldens identical).

### 5. Accessibility semantics and the inspector
The builder records `accessibilityLabel`, `Value`, `Hint`, `Hidden`, `AddTraits` /
`RemoveTraits` (accumulated as `+header -button`) and `accessibilityElement(children:)` as
node properties. The engine's semantic tree uses them: an accessibility label or value wins
over the text shown, `hint` and `traits` are reported when set, `accessibilityHidden`
elements stay in the tree (still tappable) but flagged, and `.combine` / `.ignore` make a
single leaf element of the subtree.

The **inspector** (`swiftpeek_engine::AccessibilityItem`) lists the VoiceOver stops in tree
order (SwiftUI's default; `.accessibilitySortPriority` is not modelled), each with what
VoiceOver would say (`"Share, Button, Shares the profile"`) and its issues: `no-label`,
`symbol-label` (an interactive element named only by its SF Symbol), `small-target` (the HIG
touch-target finding, which already leaves system chrome out). Agents get it from
`get_ui_tree {include: ["accessibility"]}`; the window draws numbered outlines
(Ctrl+I, "Accessibility inspector"; orange with `!` for stops with issues) with the HIG
overlay's `swiftpeek_lint::callout`, on its own copy of the display list, so screenshots
never contain it.

### 6. Harness: chrome views, galleries and screenshots
To build the iOS 26 theme from measurements rather than from marketing images, the harness
records, per bar, the UIKit view hierarchy under it (class, frame, alpha, corner radius,
background, label font and color, image tint), a gallery of controls and of navigation
chrome (light and dark), and asks the runner for simulator screenshots through a file
handshake (`shot-<name>.request` / `.taken`, `xcrun simctl io screenshot`). Screenshots are
CI artifacts for the maintainer's eyes only: they are Apple's rendering and are never
committed. The workflow selects the newest Xcode 26 for `ios=26` and takes a `macos-26`
runner option.

### 7. What the iOS 18 references changed
The first run of the 13a harness (iOS 18.6, `macos-15-intel`, 16 Pro, 16e, SE) replaced
three ADR-0020 estimates: in landscape the navigation bar keeps **44 pt** with an inline
title (the tab bar and the toolbar are 32 pt as estimated); the list layout margin is 16 pt
up to 395 pt wide (the 390 pt 16e) and is chosen by the screen's **short side** (UIKit keeps
the portrait margin in landscape); the 16e's navigation bar top (47) and corner radius
(47.33) are now measured. The Dynamic Type point sizes match at all twelve sizes. The
landscape home indicator and the notch are not measurable from UIKit views and stay
estimated. The references are committed in `fixtures/conformance/` (numbers only).
The iOS 26 theme moves to Stage 13c, built from the iOS 26 run's chrome views.

## Consequences
- MCP: `set_environment` takes `locale` (validated) and `layout_direction`; action results
  report `locale` and `layoutDirection`; `capabilities` lists the locales and directions;
  `get_ui_tree` takes `include: ["accessibility"]` and reports `hint`, `traits`,
  `accessibilityHidden`.
- CLI: `swiftpeek render --locale <id> [--rtl|--ltr]`. Window: Language menu, Right to left
  toggle, Accessibility inspector (Ctrl+I).
- The fuzz checker renders every fifth preview in Arabic, right to left.
- Release size grows by the two font subsets (~163 KB).
