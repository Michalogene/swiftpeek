# Handoff — Stage 13c: Liquid Glass (iOS 26) theme and the iOS 18 calibration

## Summary
SwiftPeek now draws two looks: the iOS 17 / 18 chrome (`IOS18`, unchanged) and an iOS 26
Liquid Glass approximation (`IOS26`), chosen by the iOS version the device ships with
(16 Pro, 16e, SE: iOS 18; 17 Pro, 17 Pro Max, Air: iOS 26) or forced from MCP, the CLI and
the window. Glass is painted as a flat translucent fill with a rim and a soft shadow (no
blur); the `.glass` / `.glassProminent` button styles and `glassEffect(_:in:)` render in
both looks; iOS 26's renewed system colors are used under the iOS 26 theme. The iOS 18
references now have **no unexplained drift** (39 → 0): L36's list rows follow a measured
padding rule, large buttons and rounded fields were corrected, and the remaining
differences, all due to Inter's advance widths against SF Pro or to the 16e simulator's
pixel grid, are accepted with reasons and a new width fixture (L39) for the next run.

The iOS 26.2 conformance run (`49856944917`) timed out on every device after taking its
screenshots, so it produced **no JSON**: the theme was measured on the screenshots
(@3x pixels, ±0.33 pt), the 17 Pro / Pro Max / Air references could not be committed, and
the harness got a fix for the probable cause. The stage is therefore split: **13d** reruns
iOS 26, commits the references and replaces the pixel measurements.

## Delivered
- **Theme selection**: `DeviceProfile.ios` (18 / 26), `RenderOptions.ios` override and
  `ios_major()`, `theme::for_ios`, `Env.ios`, `Session::set_ios`. MCP `set_environment
  {theme: "auto" | "ios18" | "ios26"}` (validated), `theme` in action results and status,
  `themes` and per-device `theme` in `capabilities`; CLI `swiftpeek render --theme`; window
  context menu "iOS 26 look (Liquid Glass)". The fuzz checker renders every other preview
  with the iOS 26 theme.
- **`IOS26`** (`crates/runtime/src/theme.rs`, as struct updates of `IOS18`): 52 pt rows,
  26 pt cards, headline section headers not uppercased, separators ending at the trailing
  margin, 28 pt `Label` icon column; capsule bordered / prominent buttons, `.bordered` on
  `secondarySystemFill`; switch 63 × 28 with a 37 × 24 pill knob; slider track 6 pt with a
  38 × 24 pill knob; stepper 93 × 32 and segmented control 32 pt as capsules (semibold − / +,
  22 pt divider); navigation bar from the top safe-area inset with 44 pt glass circles
  (icon items) and capsules (text items) in the label color 20 pt from the edges,
  chevron-only back button, 41/3 pt large-title top inset, 44 pt capsule search field with a
  17 pt label-colored magnifier; bottom toolbar items on 48 pt glass without a bar; floating
  tab bar (62 pt glass capsule, 88 pt per tab, 4 pt inset, selected pill on
  `secondarySystemFill`, unselected items in the label color) hanging into the bottom inset
  over the screen's background, the content's safe area unchanged.
- **Glass** (`crates/runtime/src/glass.rs`): `GlassKind` (regular, clear, identity),
  `Glass.tint(_:)` (outermost wins), `.interactive()` accepted, `glassEffectID` identity;
  `glass_bar_item` (circle around symbol-only content, else capsule); `GlassMetrics` in the
  theme (light white 80 %, dark near-black 90 %, 1 pt rim, 12 pt 8 % shadow). Registry:
  `GlassProminentButtonStyle`, `Glass`, `GlassEffectContainer`, `glassEffect(_:in:)`,
  `glassEffectID`, `tabBarMinimizeBehavior`, `scrollEdgeEffectStyle`,
  `backgroundExtensionEffect`, `ToolbarSpacer`.
- **Colors**: `system_color_for(name, scheme, ios)` with the iOS 26 vivid palette (blue
  `#0088FF` / `#0091FF` measured), used by `Env::color` and `Color.*` reads.
- **Painter**: `Draw::Switch` carries its track size and knob width, `Draw::Slider` its knob
  size and track thickness; knobs wider than high are pills (`Painter::knob`).
- **iOS 18 calibration**: list row text padding `(44 − body leading) / 2` clamped (L36 rows
  exact at xxLarge); large bordered buttons 50.33 pt (15 pt insets); `.roundedBorder`
  fields 34 pt; capsule corners for radii that reach half the height (stepper, segmented).
  Accepted (with reasons): L36 text-width cascades, L37 bar, L16 `second-equal` and three
  L26 symbols on the 16e. New fixture `layout/L39_TextWidths` ("Hamburg 42" at 13 sizes ×
  regular / semibold / bold) for an SF Pro width table.
- **Interpreter fix**: an implicit member call whose property of the same name has no such
  method resolves the method on the contextual protocol (`Registry::static_method_owner`):
  `.clipShape(.rect(cornerRadius:))`, `background(_:in: .rect(…))`, `glassEffect(in:)` and
  `.indexViewStyle(.page(backgroundDisplayMode:))` were `()` before.
- **Harness**: `Runner.finish()` replaces non-finite numbers by `null` and checks
  `isValidJSONObject` before `JSONSerialization` (an Objective-C exception there kills the
  app without a trace, the probable cause of the iOS 26 timeouts). **Not pushed.**
- **Tests / goldens**: `theme_tests.rs` (theme by device and option, headers and card
  radius, iOS 26 colors, glass styles in both themes, iOS 26 control shapes, glass bar items
  and floating tab bar frames, implicit shape functions, golden gallery); goldens
  `fixtures/goldens/themes/{controls,navigation,navigation_dark}.png` on the 17 Pro from
  `fixtures/themes/LiquidGlass.swift` (outside `fixtures/layout`: it does not compile with
  the iOS 18 SDK) with two layout snapshots; protocol, engine and CLI tests for `theme`;
  L39 golden and snapshots.

## Decisions and ADRs
- ADR-0022 — two themes chosen by iOS major; `IOS26` as measured differences; glass as flat
  paint (no blur); the iOS 26 palette; the calibration rules; implicit shape functions.
- Landscape status bar (asked in 13a/13b): **iOS 26 hides the status bar in landscape**
  like iOS 18 (17 Pro and Pro Max `landscape-*` screenshots show none; the Air shot was
  taken mid-rotation). The 17 family's 20 pt landscape top inset stays empty; nothing
  changes in the bezel. Recorded in `docs/devices.md`.
- The remaining iOS 18 drifts are font metrics, not layout: no layout rule was bent to
  absorb them; they wait for an SF Pro width table (L39) or stay accepted.

## Deviations from the plan
- The 17 Pro / Pro Max / Air references were not committed: the iOS 26 run wrote no JSON.
  `chrome.views` and `galleryViews` were not available; the theme comes from screenshots.
  → 13d.
- The landscape iOS 26 bars keep the iOS 18 compact look (measured on the screenshots but
  not implemented: a 38 pt floating tab bar with icons beside titles, 76–92 pt tabs, 23 pt
  above the bottom; navigation bar items 24 pt from the top and 38 pt from the side edge;
  44 pt bottom toolbar circle 28 pt above the bottom). → 13d.

## Known issues / debt
- iOS 26 values are pixel measurements: tab pill (91.33 × 53.33 measured vs 88 × 54
  drawn), tab icon size, glass rim / shadow colors, header padding (17 / 10), search field
  bottom inset (8), bar item spacing (12) are estimates.
- Not modelled: grouped toolbar items sharing one capsule, `ToolbarSpacer` (declared only), prominent
  confirmation items (blue checkmark circles), the bottom toolbar placed beside the tab
  bar, tab bar minimize on scroll, scroll edge effects, glass morphing, `GlassEffectContainer`
  merging, the toggle drawn 2 pt past its content edge in iOS 26, the stepper divider color.
- The harness screenshot handshake lags (shots taken up to one step late on the 17 Pro;
  some landscape shots were taken in dark appearance); lengthen the wait or check the
  window's content before answering `.taken`; the `landscape-large` shots are black.
- The harness fix is untested (no Swift toolchain here); it needs a push and a run.
- Still open from 13b: the `swiftpeek.exe app` process sometimes outliving a test run,
  chart calibration, vertical scroll views in an `HStack`, interpreter
  `Double((i * 37) % 11 + 2)` fault, Node 20 deprecation in the workflow.

## Metrics (Windows 11, Rust 1.100.0, 2026-12-16)
- Tests: **844 passed**, 2 ignored, 0 failed (`cargo test --workspace`; 835 in 13b). fmt
  and clippy `-D warnings` clean.
- Conformance (iOS 18.6 references): drift **0 / 0 / 0** on the 16 Pro / 16e / SE (was
  7 / 21 / 11); accepted 19 / 33 / 25; exact 168 / 166 / 193 of 329 views.
- New goldens: `themes/controls`, `themes/navigation`, `themes/navigation_dark`,
  `layout/L39_TextWidths`; re-blessed: the interpreter corpus tree of `10_onboarding_pages`
  (the `.page(backgroundDisplayMode:)` fix). **No existing golden image changed.**
- Release `swiftpeek.exe`: **15 625 728 bytes (14.90 MiB)**, budget 15 MiB (14.86 MiB in
  13b: +41 KB of code, no asset). **0.10 MiB of headroom**: Stage 13d must not grow the
  binary without compensating (compress the embedded font / symbol data first).

## Pointers for Stage 13d
1. Push this commit (maintainer's OK) so the harness fix reaches CI, then
   `gh workflow run conformance.yml -f ios=26 -f runner=macos-15-intel` (or
   `-f runner=macos-26`); if it still times out, add a progress file written before each
   phase of `finish()` and collect it with the screenshots.
2. Commit `fixtures/conformance/iphone-17-pro.json`, `iphone-17-pro-max.json`,
   `iphone-air.json`; mark the measured `DeviceProfile` values; compare `chrome.views` and
   `galleryViews` with `IOS26` and replace the pixel estimates (list `rg "Stage 13c"
   crates/runtime/src/theme.rs`). Decide how the conformance report treats the iOS 26
   chrome (the layout fixtures should match under `IOS26` on those devices).
3. Landscape iOS 26 bars (see Deviations), then grouped toolbar capsules and prominent
   confirmation items.
4. With the L39 widths from both runs, decide whether a per-size tracking table for Inter
   (in `swiftpeek_text::tracking_for_size`) removes the L36 / L16 accepted rules.
5. Never commit the screenshots; mind the size budget (see Metrics).
