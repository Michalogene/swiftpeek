# Handoff — Stage 13b: right to left, locales, accessibility inspector, iOS 18 references

## Summary
SwiftPeek now lays out right-to-left screens (Arabic, Hebrew) by mirroring the left-to-right
layout, formats numbers, currencies, percents and dates in ten locales, re-reads
`@Environment` values below a subtree that changes the locale, the direction or the
Dynamic Type size, reads the accessibility modifiers into the UI tree and ships an
accessibility inspector for agents (`get_ui_tree {include: ["accessibility"]}`) and for
the window (Ctrl+I). The harness now records the UIKit view hierarchies of the bars, a
control and navigation gallery and simulator screenshots; its first run after 13a (iOS
18.6) was compared and committed, which corrected three 13a estimates.

The Liquid Glass / iOS 26 theme was **moved to Stage 13c**: the stage was too large for one
conversation, and the iOS 26 run (17 family and Air) was still recording when this part
was closed.

## Delivered
- **Right to left** (`crates/runtime/src/direction.rs`): post-layout mirror of every
  right-to-left subtree, left-to-right islands, `ViewNode.rtl` (dumped as `[rtl]` / `[ltr]`);
  text alignment swap, mirrored `Toggle` / `Slider` / `ProgressView`, system chevrons by
  direction (navigation links, back button, picker rows, disclosure groups), `*.forward` /
  `*.backward` symbol swap, horizontal scroll offsets from the leading edge, back swipe from
  the right edge. `layoutDirection` reads in the interpreter.
- **Locales** (`crates/interp/src/locale.rs`): `en_US`, `en_GB`, `fr_FR`, `de_DE`, `es_ES`,
  `it_IT`, `pt_BR`, `ja_JP`, `ar`, `he_IL` (CLDR separators, grouping minimum, native
  digits, percent and currency patterns, month / weekday names, date styles, 12/24 h, list
  joiners); language fallback in `by_id`; `Locale(identifier:)`, `.identifier`,
  `.languageCode`; `formatted()`, `Text(_:format:)`, `Text(date, style:)` localized.
- **Subtree environments**: `.environment(\.locale)`, `.environment(\.layoutDirection)` and
  `.dynamicTypeSize` build their content with the interpreter's reads switched
  (`EnvReads`) and user views below re-read `@Environment` (`refresh_environment`); an
  unknown locale reports `environment.unknown-locale` (info).
- **Fonts**: `assets/fonts/noto/` — Noto Sans Arabic (139 KB, wght axis) and Noto Sans
  Hebrew (24 KB) subsets, OFL-1.1, with the `fonttools` commands in its README; family list
  `"Inter Variable", "Noto Sans Arabic", "Noto Sans Hebrew"`.
- **Controls**: MCP `set_environment {locale, layout_direction}` (validated; action results
  report `locale` and `layoutDirection`; `capabilities` lists locales and directions); CLI
  `swiftpeek render --locale <id> [--rtl|--ltr]`; window Language menu and Right to left
  toggle; the fuzz checker renders every fifth preview in Arabic.
- **Accessibility**: `accessibilityLabel / Value / Hint / Hidden / AddTraits /
  RemoveTraits / Element(children:)` recorded on nodes; UI tree elements use them (`hint`,
  `traits`, `accessibilityHidden`, `.combine` / `.ignore` leaves). Inspector
  (`crates/engine/src/a11y.rs`): VoiceOver stops in order with `speech`
  (`"Share, Button, Shares the profile"`) and `issues` (`no-label`, `symbol-label`,
  `small-target`); window overlay through `swiftpeek_lint::callout` (blue, orange with `!`),
  never in screenshots; title shows `VoiceOver: N stops`.
- **Harness** (pushed in `6dfdf6f`): `ChromeViews.dump`, `ControlGallery`,
  `NavigationGallery`, screenshot handshake with `xcrun simctl io`, Xcode 26 selection,
  `macos-26` runner option.
- **iOS 18.6 references** (`fixtures/conformance/iphone-16-pro.json`, `iphone-16e.json`
  (new), `iphone-se-3.json`): compact navigation bar 44 pt (was 32, estimated), list margin
  16 pt up to 395 pt wide and chosen by the screen's short side, 16e navigation bar top and
  corner radius measured. Drifts: 50 → 39 (7 / 21 / 11).
- Fixtures: `layout/L38_RightToLeft` (golden + snapshot), `accessibility/Inspector`.

## Decisions and ADRs
- ADR-0021 — right to left by mirroring, a ten-locale table instead of ICU, subtree
  environments, Noto fallback fonts, accessibility semantics and the inspector, harness
  chrome capture, the reference-driven corrections.

## Deviations from the plan
- Liquid Glass / iOS 26 theme and the 17-family / Air references → Stage 13c (see the
  pointers). The iOS 26 run `49856944917` was dispatched on `macos-15-intel` with
  `ios=26`.
- The landscape home indicator (214 pt) and the 16e notch cannot be measured from UIKit
  views: still estimated.

## Known issues / debt
- Remaining iOS 18 drifts (in the committed reports): `L36_DynamicType` layout at the large
  and accessibility sizes (x offsets of 5–17 pt, wrapped body heights), `L16_LayoutPriority`
  `second-equal` and three `L26_Symbols` sub-point offsets on the 16e, `L37` bar width
  (0.67 pt). The Dynamic Type point sizes themselves match.
- RTL: `.flipsForRightToLeftLayoutDirection` not modelled; gradients and custom `Shape`
  paths are mirrored as geometry; `offset(x:)` mirrored (to confirm with the harness, which
  has no RTL fixture recorded yet: L38 is in the generated harness, not yet in a reference).
- Locales: `.dateTime` field builders keep `en_US` patterns (digits localized); no
  non-Gregorian calendars; no string catalogs (`.xcstrings`, Stage 14).
- Accessibility: `.accessibilitySortPriority`, rotors, custom actions and
  `accessibilityRepresentation` not modelled; `.ignore` keeps the texts as label;
  `@ScaledMetric` still unscaled.
- Tests: a `target\debug\swiftpeek.exe app` process sometimes outlives a test run (seen
  twice; its parent test process gone) and locks the executable for the next build; find
  which e2e test leaks it (`crates/swiftpeek/tests/app_e2e.rs` first).
- Release size close to the budget (see Metrics).
- Still open from 12c / 13a: chart calibration, vertical scroll views in an `HStack`,
  interpreter `Double((i * 37) % 11 + 2)` fault, Node 20 deprecation in the workflow, the
  iOS 26 landscape status bar (20 pt top inset on the 17 family).

## Metrics (Windows 11, Rust 1.100.0, 2026-12-16)
- Tests: **835 passed**, 2 ignored, 0 failed (`cargo test --workspace`; 820 in 13a). fmt and clippy `-D warnings`
  clean.
- New goldens / snapshots: `layout/L38_RightToLeft`; `L37_Landscape` re-blessed (44 pt
  compact bar, reviewed: matches the simulator); conformance generated list (L38) and
  recorded reports (new references, 16e added); syntax snapshots of the two new fixtures.
  Existing portrait goldens unchanged.
- Release `swiftpeek.exe`: **15 584 256 bytes (14.86 MiB)**, budget 15 MiB (13.98 MiB at the
  last measure in Stage 9; the two font subsets are 163 KB of it). **Only 0.14 MiB of
  headroom left**: Stage 13c must not add assets; consider compressing the embedded font
  and symbol data or splitting debug-only tables if anything grows.

## Pointers for Stage 13c
1. Download the iOS 26 artifact: `gh run download 49856944917 -D <empty dir>` (if it failed
   or expired, re-run `gh workflow run conformance.yml -f ios=26 -f runner=macos-15-intel`,
   or `-f runner=macos-26`). Look at `*-portrait-*.png`, `*-controls-*.png`,
   `*-navigation-*.png` (never commit them) and at `chrome.views` / `galleryViews` in the
   JSON: bar background classes and corner radii, floating tab bar frame, glass button
   insets and radii, toggle / slider / segmented sizes.
2. Add an `IOS26` `Theme` next to `IOS18` (`crates/runtime/src/theme.rs`) and choose it by
   the device's iOS version (the 17 family and Air only exist on iOS 26); paint the glass
   materials as flat translucent fills with a hairline (no blur: determinism and budget).
3. Commit the 17 Pro / Pro Max / Air references, mark their estimated `DeviceProfile`
   values measured, and answer the landscape status bar question from `landscape.statusBar`.
4. Then the iOS 18 drifts above (`L36` first: compare its `fonts` section — sizes match —
   with the line heights and paddings).
