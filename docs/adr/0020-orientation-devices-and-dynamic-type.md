# ADR-0020 — Landscape as derived device profiles, new devices, and Dynamic Type sizes

- Status: accepted (Stage 13a)
- Date: 2026-12-16

## Context
Stage 13 adds more devices (iPhone 17 family, iPhone Air, iPhone 16e), landscape, Dynamic
Type sizes, the iOS 26 look, locales and an accessibility view. Every engine stage reads the
device through `&'static DeviceProfile` (runtime screen and safe area, chrome, bezel, lint,
engine, window). The text crate had the HIG Dynamic Type table at the default size only, and
the interpreter answered `large`, `compact` / `regular` for `@Environment(\.dynamicTypeSize)`
and the size classes.

## Decisions

### 1. Landscape is a profile, not a flag
`swiftpeek_devices::landscape(p)` is a `const fn` that turns a portrait profile into its
landscape profile: screen and pixels swapped, `safe_area_landscape`, no status bar (iPhones
hide it), navigation bar at the top, the cutout turned to the left edge (UIKit's
`landscapeRight`: top of the phone on the left), the home indicator along the new bottom edge
(214 pt long, **estimated**). `ALL_LANDSCAPE` lists them in `ALL`'s order;
`by_id_oriented` / `DeviceProfile::oriented` switch between them. Profiles carry their
`orientation`; `safe_area()` / `safe_rect()` replace `safe_rect_portrait()`.
Every consumer keeps taking a `&'static DeviceProfile`, so layout, painting, lint and the
window need no orientation parameter. The device frame of a landscape profile is the
portrait frame turned a quarter (`bezel::turn_item`: rectangles and gradients; shadows keep
falling down).

Considered: an `orientation` field in `RenderOptions` with every consumer rotating geometry
itself — rejected, it would duplicate the rotation in five crates.

### 2. Compact vertical size class
A landscape profile makes the builder use `BarMetrics::compacted()` (theme `compact`): 32 pt
navigation, tab and tool bars, tab items with the title beside the icon, no large titles
(the title is inline), full-height sheets. Bar backgrounds run under the side insets. The
interpreter's size classes follow the device: compact height in landscape, regular width in
landscape from 896 pt (the Max / Plus / Air phones). These values are **estimated** until the
harness records the landscape bars (§5).

### 3. New devices
`iphone-16e` (390 × 844 @3x, notch: `TopCutout::Notch`, 47 pt status bar), `iphone-17-pro`
(402 × 874), `iphone-17-pro-max` (440 × 956) and `iphone-air` (420 × 912, 68 pt top inset).
Screen, scale and safe areas come from published / community-measured values; the corner
radius, island, notch, home indicator and navigation bar top are **estimated** (marked by
`Confidence`, `navigation_bar_top_confidence` is new) until the harness records them. The
17 family needs an iOS 26 simulator runtime, whose bars are the Liquid Glass ones (Stage 13b).

### 4. Dynamic Type sizes
`swiftpeek_text::DynamicTypeSize` (12 sizes, SwiftUI and UIKit names, `ax1`…`ax5`) and the
HIG table of every text style at every size (`style_spec_at`); `large` keeps its HIG tracking,
other sizes take the SF Pro tracking of their point size. `scaled_value` scales like
`UIFontMetrics` (ratio of the style's point sizes). The environment carries the size:
`RenderOptions::dynamic_type`, `.dynamicTypeSize(_:)` (a size or a range that clamps), text
styles and `Font.custom(_:size:[relativeTo:])` grow, `.system(size:)` and
`.custom(_:fixedSize:)` do not, symbols follow their font. UIKit bars keep the default size
(navigation and tool bar items, search field, tab bar); large titles grow. The interpreter
reads the session's size (`dynamicTypeSize`, `sizeCategory`, ordering, `isAccessibilitySize`).
`@ScaledMetric` is not scaled yet.

### 5. Harness
The harness records the text styles at every size category (`fonts[].category`), turns
fixtures whose file name contains `Landscape` (`requestGeometryUpdate`) and, after the
fixtures, records the device and its bars in landscape (`landscape` section). `DEVICES` gains
the new devices with the first iOS major whose runtime has them; `run` records by default
those the chosen runtime knows; the workflow compares every recorded device and takes a
`devices` input. New fixtures: `L36_DynamicType` (sizes set with the modifier, so the harness
needs no trait override) and `L37_Landscape`.

## Consequences
- MCP `set_environment` takes `orientation` and validates `dynamic_type`; every action result
  reports `orientation` and `dynamicType`; `capabilities` lists orientations, the 12 sizes and
  each device's cutout. `swiftpeek render --landscape --dynamic-type <size>`; the window has
  Landscape (Ctrl+L) and a Text size menu.
- Estimated values stay estimated until a macOS run records them; the reports show them next
  to the simulator's.
