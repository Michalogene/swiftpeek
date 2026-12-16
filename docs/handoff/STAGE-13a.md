# Handoff — Stage 13a: devices, landscape and Dynamic Type sizes

## Summary
Stage 13 is split in two. 13a delivers the device and text-size half: four new devices (the
notched iPhone 16e, iPhone 17 Pro, 17 Pro Max and Air), landscape for every device, and the
twelve Dynamic Type sizes, reachable from the CLI, the MCP `set_environment` tool and the
window menu. The conformance harness is prepared to record landscape geometry and per-size
fonts, but nothing new was recorded: that needs a push and a macOS run, which wait for the
maintainer's OK. 13b keeps the iOS 26 / Liquid Glass look, RTL and locales, and the
accessibility inspector view.

## Delivered
1. **Devices** (`crates/devices`): `Orientation`, `TopCutout::Notch`, profile fields
   `orientation` and `navigation_bar_top_confidence`, `safe_area()` / `safe_rect()` (replace
   `safe_rect_portrait`), `oriented()`. New profiles `IPHONE_16E` (390 × 844, notch 162 × 34,
   safe area 47 / 34), `IPHONE_17_PRO` (402 × 874), `IPHONE_17_PRO_MAX` (440 × 956),
   `IPHONE_AIR` (420 × 912, top inset 68), built by `island_phone()`. Screens, scales and
   insets come from Use Your Loaf (re-checked on 2026-12-16, including the iOS 26 landscape
   insets: 20 / 62 / 20 / 62, Air 20 / 68 / 29 / 68); islands, notch, corner radii and home
   indicators are **estimated**. `ALL` has 6 profiles, `ALL_LANDSCAPE` their landscape
   versions.
2. **Landscape** (ADR-0020 §1): `landscape()` is a `const fn` turning a portrait profile
   (UIKit `landscapeRight`). Every consumer keeps a `&'static DeviceProfile`. The runtime sets
   compact vertical size class: 32 pt bars (`theme::CompactBars`, estimated), inline titles,
   horizontal tab items, no sheet top gap; bar backgrounds extend under the side insets. The
   chrome draws no status bar when its height is 0; the bezel turns the portrait frame
   (`bezel::turn_item`, shadows keep falling down); the safe-area banner sits in the safe rect.
3. **Dynamic Type** (ADR-0020 §3): `swiftpeek_text::DynamicTypeSize` (12 sizes, SwiftUI and
   UIKit names, `ax1…ax5`), the HIG size/leading table for every size and style
   (`style_spec_at`), `scaled_value` (UIFontMetrics-like). Runtime: `RenderOptions.dynamic_type`,
   `.dynamicTypeSize(_:)` (value and ranges clamp the subtree), `Font.custom(_:size:)` scales
   relative to `relativeTo:` (body by default) unless `fixedSize:`; navigation / bottom bar
   items and the search field stay at the default size (UIKit does not grow them); large
   titles grow.
4. **Interpreter**: `@Environment(\.dynamicTypeSize)`, `\.sizeCategory`,
   `\.horizontalSizeClass`, `\.verticalSizeClass` read the session values;
   `isAccessibilitySize` / `isAccessibilityCategory`; sizes and categories compare
   (`<`, `>=`…). Horizontal size class is regular in landscape on phones ≥ 896 pt wide.
5. **Surfaces**: `set_environment` takes `orientation` and `dynamicType` (unknown size →
   `environment.unknown-dynamic-type` with the list); `capabilities` lists the 6 devices with
   their `cutout`, both orientations and the 12 sizes; action data report `orientation` and
   `dynamicType`. CLI `render --landscape --dynamic-type <size>`. Window: "Landscape"
   (Ctrl+L) and a "Text size (Dynamic Type)" submenu; state survives both switches.
6. **Lint**: cutout checks name "the Dynamic Island" or "the notch".
7. **Conformance**: `DEVICES` carries the iOS major each device needs (16-family and 16e: 18,
   17-family and Air: 26); `devices_for(major)`; fixtures named `*Landscape*` are measured
   landscape; reference format gains `landscape` and per-category `fonts`; the report adds
   landscape and Dynamic Type sections. Harness (Swift, **not compiled locally**: no Mac):
   `requestGeometryUpdate` rotation, landscape chrome measurement, fonts for 12 categories;
   `project.yml` allows landscape. Workflow: `devices` input, compares every
   `iphone-*.json`, 150 min timeout.
8. **Fixtures**: `L36_DynamicType` (AX3, xSmall, xxxLarge, a list at xxLarge) and
   `L37_Landscape` (list, edges, tabs; rendered on the SE in landscape).
9. **Tests**: devices (geometry of every profile in both orientations, landscape derivation,
   published screens and landscape insets), text (sizes grow every style, names parse),
   runtime `environment_tests.rs` (5 tests: text styles follow the size, program reads size
   and size classes, bars keep their size, landscape bars and insets, switching keeps state),
   protocol orientation parsing, engine set_environment / capabilities, device-frame goldens
   for the 16e and two landscape frames, fuzz checker runs SE landscape and AX3 variants.

## Decisions and ADRs
- **ADR-0020** (new): landscape as derived profiles, new devices, Dynamic Type sizes and size
  classes.
- No new dependency.

## Deviations from the plan
- Stage split: 13a (this) and 13b (Liquid Glass, RTL & locales, accessibility inspector).
- **No new references recorded**: the harness changes are untested Swift; recording needs the
  12c and 13a commits pushed (maintainer's OK), then
  `gh workflow run conformance.yml -f ios=18 -f runner=macos-15-intel` (16 Pro, SE, 16e) and an
  iOS 26 run for the 17 family and Air.

## Known issues / debt
- **Estimated values** until recorded: corner radii, island / notch frames, home indicators,
  the 214 pt landscape home indicator, compact bar heights (32 pt), navigation bar tops of
  the new devices, the 16e corner radius (47.33).
- **iOS 26 landscape status bar**: the 17 family and Air have a 20 pt top inset in landscape;
  SwiftPeek still hides the status bar in landscape on every device. Check on the iOS 26 run.
- `@ScaledMetric` values are not scaled; `@Environment(\.dynamicTypeSize)` reads the session
  value, not a subtree's `.dynamicTypeSize`; disclosure chevrons and list accessories keep
  their default size; the accessibility sizes use the HIG leading table, not measured line
  heights (the harness `fonts` section will tell).
- Symmetric landscape cases (a 17 Pro Max at regular width) render the phone layout; no
  split views.
- Still open from 12c: chart calibration, vertical scroll views in an `HStack`, interpreter
  `Double((i * 37) % 11 + 2)` fault, Node 20 deprecation in the workflow.

## Metrics (Windows 11, Rust 1.100.0, 2026-12-16)
- Tests: **820 passed**, 2 ignored, 0 failed (`cargo test --workspace`; 811 in 12c). fmt and clippy `-D warnings` clean.
- New goldens: `bezel/iphone-16e`, `bezel/iphone-16-pro-landscape`,
  `bezel/iphone-se-3-landscape`, `layout/L36_DynamicType`, `layout/L37_Landscape`; all
  existing portrait goldens and snapshots unchanged (reviewed). Conformance generated-list
  snapshots re-blessed (a `landscape: false` line per preview, the new fixtures).
- Release size not re-measured (no dependency; the size table adds ~1 KB).

## Pointers for Stage 13b
1. Ask the maintainer to push 12c + 13a, then record:
   `gh workflow run conformance.yml -f ios=18 -f runner=macos-15-intel` (fixes any harness
   compile error first; compare landscape and fonts sections; replace the estimated values in
   `crates/devices` and `theme::CompactBars`).
2. iOS 26 run (`-f ios=26`, 17 Pro / Pro Max / Air): records the new chrome; base the Liquid
   Glass theme (`crates/runtime/src/theme.rs`, `bars.rs`, `chrome.rs`) on it, as a theme
   selected by the device's iOS version.
3. RTL & locales: `set_environment` already accepts `locale` (reports "not supported yet");
   add `layoutDirection`, mirrored stacks / padding / symbols, `.environment(\.locale)`, date
   and number formatting; bidi text is in `parley` already.
4. Accessibility inspector view: a window mode listing the UI tree with labels, traits and
   touch targets (the lint context has the data).
