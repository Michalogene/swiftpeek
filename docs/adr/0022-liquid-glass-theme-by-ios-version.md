# ADR-0022 — An iOS 26 (Liquid Glass) theme chosen by iOS version, glass as flat paint

- Status: accepted (Stage 13c); the `IOS26` values of §2 amended by ADR-0024 (recorded frames)
- Date: 2026-12-16

## Context
Since Stage 5 the chrome (lists, buttons, controls, bars) comes from one `Theme` constant,
`IOS18` (ADR-0009). The iPhone 17 family and the iPhone Air ship with iOS 26, whose Liquid
Glass design changes the look: bars without backgrounds, toolbar items on glass, a floating
tab bar, capsule buttons, 52 pt list rows, pill-shaped switch and slider knobs, new vivid
system colors. The `.glass` / `.glassProminent` button styles and `glassEffect(_:in:)`
exist only on iOS 26. The iOS 26.2 conformance run of Stage 13b timed out on every device
after its screenshots, so its JSON (frames, chrome views, gallery views) is missing; the
screenshots (CI artifacts, never committed) are what we have.

## Decisions

### 1. Two themes, chosen by the device's iOS major
`DeviceProfile.ios` is the major version a device ships with: 18 for the 16 Pro, 16e and
SE, 26 for the 17 Pro, 17 Pro Max and Air. `RenderOptions.ios` overrides it;
`RenderOptions::ios_major()` resolves both and `theme::for_ios` picks `IOS18` or `IOS26`.
The environment carries the major too (`Env.ios`), because colors depend on it.
- MCP: `set_environment {theme: "auto" | "ios18" | "ios26"}`; action results and
  `status` report `theme`; `capabilities` lists `themes` and each device's default theme.
- CLI: `swiftpeek render --theme <auto|ios18|ios26>`. Window: context menu › iOS 26 look (Liquid Glass).

Considered: one theme per device — rejected: the look follows the OS, not the hardware, and
forcing either look on any device is useful (an app that still targets iOS 18 on a 17 Pro).

### 2. `IOS26` is `IOS18` with the measured differences
`IOS26` is written as struct updates of `IOS18` (`..IOS18.list`), so only what iOS 26
changed is listed: rows of 52 pt (row padding 15 pt), cards of radius 26, section headers
in the headline style and not uppercased, separators stopping at the trailing margin;
bordered and prominent buttons as capsules, `.bordered` on `secondarySystemFill`; switch
63 × 28 with a 37 × 24 knob, slider track 6 pt with a 38 × 24 knob, stepper and segmented
control as 32 pt capsules; navigation bar items as 44 pt glass circles (icon only) or
capsules in the label color 20 pt from the edges, the bar starting at the top safe-area
inset, a chevron-only back button, a 44 pt capsule search field, a 13.67 pt large-title top
inset; bottom toolbar items on 48 pt glass without a bar background; a floating tab bar
(62 pt glass capsule, 88 pt per tab, a pill behind the selected tab) hanging from the top
of the 49 pt bar into the bottom inset, so the content's safe area does not change. The new
theme fields (`header_uppercase`, `separator_trailing_inset`, `capsule`, `bordered_fill`,
`switch_knob_width`, `slider_knob`, `slider_track`, `stepper_*`, `BarMetrics.glass`,
`SearchMetrics`, `tab_unselected`) keep `IOS18` drawing exactly as before (no existing
golden changed).

The values are pixel measurements on the iPhone 17 Pro and Pro Max screenshots at @3x
(±0.33 pt), not UIKit frames; they are marked so in `theme.rs` until a complete iOS 26 run
records them.

### 3. Liquid Glass is a flat translucent fill
`glass.rs` paints glass as a shape with a translucent fill (light: white at 80 %, dark:
near-black at 90 %; `Glass.clear` at 30 %; a tint replaces the fill), a 1 pt rim and a soft
shadow (12 pt, 8 %). Nothing behind the glass is blurred or refracted. `Glass.regular`,
`.clear`, `.identity`, `.tint(_:)` and `.interactive()` are read; `glassEffectID` is the
identity (morphing is an animation). The glass styles also render with `IOS18`, since a
preview may use them whatever the selected look.

Considered: a blurred backdrop (the ARCHITECTURE risk table planned "cached blurred
layers") — rejected for now: a blur needs the pixels under the glass at paint time (a
second raster pass per glass shape), costs CPU on every frame and adds nothing a layout
preview needs; the screenshots show glass over flat backgrounds as nearly opaque anyway.

### 4. iOS 26 system colors
`style::system_color_for(name, scheme, ios)` returns the iOS 26 vivid colors (blue
`#0088FF` / `#0091FF`, green, red, orange, yellow, mint, teal, cyan, indigo, purple, pink,
brown) and falls back to the iOS 18 table for grays, labels, fills, separators and
backgrounds, which did not change. `Env::color` and `Color.blue`-style reads use it.

### 5. Calibration rules found on the iOS 18 references
- A list row keeps `(row height − body leading) / 2` above and below its text, clamped
  between the flexible padding and the theme's row padding: 11 pt at the default size, 9 pt
  at xxLarge (fixes L36 on the 16 Pro).
- Large bordered buttons are 50.33 pt high (15 pt insets), `.roundedBorder` fields 34 pt.
- The remaining iOS 18 drifts come from Inter's advance widths against SF Pro (±0.1 to
  −1.15 pt per character depending on size and weight), not from layout; they are accepted
  with reasons in `fixtures/conformance/accepted.txt`, and `fixtures/layout/L39_TextWidths`
  records SF Pro widths at 13 sizes and 3 weights for a later tracking table.

### 6. Implicit shape functions
`.rect(cornerRadius: 12)` in a `Shape` context evaluated to `()`: the static property
`Shape.rect` was found first, and its value (`Rectangle`) has no `rect(cornerRadius:)`
method. A call on an implicit member whose property value has no such method now resolves
the method on the contextual type's declaring protocol (`Registry::static_method_owner`).
This fixes `clipShape(.rect(cornerRadius:))`, `background(_:in:)` and `glassEffect(in:)`.

## Consequences
- Goldens: `fixtures/goldens/themes/` (control and navigation galleries on the 17 Pro,
  light and dark) from `fixtures/themes/LiquidGlass.swift`, which is outside
  `fixtures/layout` because the glass styles do not compile with the iOS 18 SDK.
- The fuzz checker renders every other preview with the iOS 26 theme.
- No new asset; the release binary grows by code only.
- Open: the landscape iOS 26 bars (a 38 pt floating tab bar with icons beside titles, bar
  items 24 pt from the top), the tab bar's selected pill size, grouped toolbar items sharing
  one capsule, prominent confirmation items, and the measured values (Stage 13d, once the
  harness writes its JSON on iOS 26).
