# Handoff — Stage 13d: iOS 26 references, landscape glass bars and an Inter tracking table

## Summary
The iOS 26.2 conformance run 49892977594 (pushed harness fix of Stage 13c, `macos-15-intel`,
Xcode 26.3) wrote its JSON on all six devices. The iPhone 17 Pro, 17 Pro Max and Air
references are committed; the `IOS26` theme was rebuilt from their recorded frames (chrome
view trees, galleries, fixture frames) instead of the 13c screenshot measurements; the iOS 26
landscape bars and grouped toolbar capsules are implemented; and the `L39_TextWidths` widths
justified a per-size, per-weight tracking table for the bundled Inter. Result: **drift 0 on all
six references**, with 19 to 52 more exact views per device and five accepted rules removed.
This completes Stage 13.

## Delivered
- **References**: `fixtures/conformance/iphone-17-pro.json`, `iphone-17-pro-max.json`,
  `iphone-air.json` (iOS 26.2) and their reviewed report snapshots
  (`crates/conformance/src/snapshots/…recorded_iphone-17-*.snap`, `…iphone-air.snap`). Never
  any PNG. The 16 Pro / 16e / SE keep their iOS 18.6 references (each device keeps the iOS it
  ships with).
- **Devices** (`crates/devices`): landscape insets of the 17 Pro / Pro Max (0, 62, 20, 62) and
  Air (0, 68, 20, 68) — iOS 26 has no top inset in landscape (the published 20 pt was wrong);
  display corner radius 62 pt measured on all three; a `RECORDED_26` source. `docs/devices.md`
  updated (source [10]).
- **`IOS26` from recorded frames** (`crates/runtime/src/theme.rs`):
  - lists: layout margin 16 pt up to 402 pt wide, 20 pt from 420 pt (`wide_screen` 410), 16 pt
    in landscape (`landscape_compact`); headers 10 / 10 pt, footers 8 / 6 pt; flexible row
    content 22 pt (`flexible_row_vertical` 15); plain headers 62.33 pt; a `Label` row as high
    as its title (`label_icon_overflows`); a `Toggle` in a row as high as its label and a
    `Slider` 22 pt (`list_row_compact`, `list_slider_height`);
  - navigation bar: 44 pt item row + 10 pt (`GlassBars.bar_bottom`), items and large title at
    the layout margin (`Builder::bar()` / `list_margin()`), large title 3.67 / 7.67 pt, a bar
    button's frame = glass − 4 pt with its label 12 pt inside (`item_inset`, `button_padding`);
  - tab bar: 94 × 54 pt buttons 86 pt apart (`tab_width`, `tab_overlap`), pill = button;
  - segmented control 31 pt; sheets from the top safe-area inset (`sheet_top` 0);
  - bottom toolbar glass 7 pt below the bar's top, hanging into the bottom inset
    (`bottom_item_top`), except above a tab bar (`Env.above_tab_bar`).
- **Landscape glass bars** (`CompactGlassBars`): navigation bar 24 pt below the screen top,
  items 38 pt from the side edges (negative row padding into the side insets), a 44 pt tab bar
  capsule centred at the top of a 44 pt bar above the 20 pt inset (the content's safe area
  ends at the bar), buttons fitted to icon + 12 pt title (6 / 8 / 10.67 pt), 4 pt apart.
- **Grouped toolbar items** share one glass capsule (`Builder::glass_bar_group`), top and
  bottom bars; a single item keeps its circle / capsule.
- **Inter tracking table** (`swiftpeek_text::inter_tracking(size, weight)`, applied to
  `Design::Default` in `TextSystem::build`): regular corrected from 22 pt (−0.37 … −1.2 pt per
  character), semibold and bold at every size; interpolated by size and weight, scaled above
  56 pt. "Hamburg 42" now matches SF Pro to ≤ 0.34 pt at every size and weight.
- **Accepted** (`fixtures/conformance/accepted.txt`): removed L14 `title`, L15 `last-small`,
  L08 `badge-dot`, L32 `divider`, L36 `body` (now exact); added for the iOS 26 devices: L38
  (Arabic title/header line metrics), L36 `label-row` (xxLarge row grows to its icon), L16
  `second-equal` (Pro Max, Air: text cascade), L26 symbols (Pro Max, Air: pixel grid).
- **Tests**: `theme_tests.rs` — `ios26_bars_follow_the_recorded_frames`,
  `ios26_landscape_bars_are_compact_glass`, `ios26_grouped_toolbar_items_share_one_capsule`,
  updated `ios26_bars_float_on_glass`; text — `inter_tracking_follows_the_recorded_widths`,
  `inter_tracking_applies_to_the_default_design_only`; devices test of the landscape insets.

## Decisions and ADRs
- **ADR-0024** — recorded iOS 26 chrome, landscape glass bars, grouped capsules, the Inter
  tracking table (amends ADR-0022 §2 and ADR-0020's iOS 26 landscape insets).
- The tracking table is applied to the default design only; rounded / serif / monospaced
  stay uncalibrated (no SF reference for them yet).
- Accepting all of L38 on the iOS 26 devices (`*`): every row there moves by the same 5.5 pt
  from the Arabic title/header line height; a new real drift in L38 would be hidden on those
  three devices — revisit when fallback line metrics are modelled.

## Deviations from the plan
- The progress file for `Runner.finish()` was not needed (the run wrote its JSON).
- **Prominent confirmation items** (blue checkmark circles) not implemented: the recorded
  `confirmationAction` ("Done" in L27) is a plain text capsule, and this run's screenshots
  are unusable (below), so their look cannot be checked. → debt.

## Known issues / debt
- **Harness screenshots are out of step**: in run 49892977594 the `*-navigation-*` /
  `*-controls-*` shots show fixture previews (the handshake answers before the gallery is on
  screen). Glass paint, card radius 26, knob shapes and the search field's position inside its
  60 pt remain 13c screenshot values. Fix the handshake (wait for the window's content, or
  write the gallery name into the window and check it) before the next run.
- The bottom toolbar inside a `TabView` sits just above the floating tab bar (iOS 26 places
  it beside the tab bar); the grouped capsule's cell sizes are not recorded.
- Not modelled: the xxLarge `Label` row growing to its icon, Arabic (fallback) line metrics,
  `ToolbarSpacer`, tab bar minimize, scroll edge effects, glass morphing.
- The iOS 26.2 run shows the 16 Pro's landscape bottom inset at 20 pt (21 on iOS 18.6):
  profiles keep their shipping iOS; a per-OS profile would be needed to model both.
- Still open from 13b/13c: the `swiftpeek.exe app` process sometimes outliving a test run,
  chart calibration, vertical scroll views in an `HStack`, the interpreter
  `Double((i * 37) % 11 + 2)` fault, the Node 20 deprecation in the workflow.

## Metrics (Windows 11, Rust 1.100.0, 2026-12-17)
- Tests: **849 passed**, 2 ignored, 0 failed (844 in 13c). fmt and clippy `-D warnings` clean.
- Conformance (drift / exact of 383 views): 17 Pro 0 / 229, 17 Pro Max 0 / 226, Air 0 / 226
  (under the 13c theme: 54 / 152, 58 / 149, 59 / 149); 16 Pro 0 / 187, 16e 0 / 187, SE 0 / 223
  (13c: 168 / 166 / 193 exact). Accepted: 23 / 32 / 27 and 12 / 15 / 12.
- Goldens: 64 images re-blessed and reviewed (text widths from the tracking table on every
  device; the iOS 26 bars in `themes/*`); lint snapshots `offscreen` and `corpus_report`
  (touch-target and contrast numbers follow the new widths).
- Release `swiftpeek.exe`: **15 635 456 bytes (14.91 MiB)**, budget 20 MiB (ADR-0023);
  +9 728 bytes over 13c, code only.

## Pointers for Stage 14 (Real projects at scale)
1. Read ROADMAP Stage 14: SwiftPM / Xcode target discovery, asset catalogs (color sets,
   SVG/PDF), custom fonts, several sessions/windows, performance on large projects. The size
   budget (20 MiB) was raised for this stage's parsers: report the growth of each dependency.
2. Custom fonts: `FontSpec` has no family yet and `inter_tracking` applies to every
   `Design::Default` text — a bundled project font must bypass the Inter calibration.
3. Asset catalogs: `crates/runtime/src/assets.rs` (`Assets::scan`) is the entry point;
   colors from `.colorset` should resolve light/dark like the system colors (`Env::color`).
4. Before the next conformance run, fix the screenshot handshake in
   `conformance/harness/Sources/Runner.swift` (see Known issues); `gh workflow run
   conformance.yml -f ios=26 -f runner=macos-15-intel` records all six devices.
5. Never commit simulator screenshots or Apple files.
