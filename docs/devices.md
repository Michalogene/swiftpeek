# Device profiles

Source of truth: `crates/devices/src/lib.rs`. Every number has a confidence level:

- **Official** — published by Apple (technical specifications, developer documentation).
- **Measured** — read from devices or the iOS Simulator and reported consistently by the
  developer community.
- **Estimated** — not published; derived from related measurements. The differential harness
  (`cargo xtask conformance run`, ADR-0016) records the simulator's safe area, status bar,
  display corner radius and bar frames; its report puts them next to these values. The
  Dynamic Island and home indicator rectangles are not exposed by any API.

Each profile also names the iOS major it ships with (`ios`), which picks the default look
(ADR-0022): **iOS 18** for the iPhone 16 Pro, 16e and SE (the `ios18` theme), **iOS 26** for
the iPhone 17 Pro, 17 Pro Max and Air (the `ios26` Liquid Glass theme). `set_environment
{theme}` and `swiftpeek render --theme` override it. In landscape, iOS 26 hides the status
bar like iOS 18 and has **no top inset** (recorded in the iOS 26.2 Simulator, Stage 13d; the
20 pt published by the community was wrong); its navigation bar still starts 24 pt below the
screen top. The iOS 26.2 run also gave the iPhone 16 Pro a 20 pt landscape bottom inset
(21 pt on iOS 18.6): profiles keep the values of the iOS version they ship with.

All values are in points (pt), portrait, unless stated otherwise. Verified on 2026-12-10
(iPhone 16 Pro, SE) and 2026-12-16 (16e, 17 Pro, 17 Pro Max, Air).

## iPhone 16 Pro (default) — `iphone-16-pro`
| Property | Value | Confidence | Source |
|---|---|---|---|
| Screen | 402 × 874 pt | Official / Measured | [1], [2] |
| Scale | @3x | Official | [1], [2] |
| Native resolution | 1206 × 2622 px (460 ppi) | Official | [2] |
| Safe area, portrait | top 62, bottom 34, left 0, right 0 | Measured | [1], [7] |
| Safe area, landscape | top 0, bottom 21, left 62, right 62 | Measured | [1] |
| Status bar height | 54 pt | Measured | [1], [7] |
| Navigation bar top | 56.33 pt (above the 62 pt safe-area top) | Measured | [7] |
| Display corner radius | 62 pt | Measured (private `_displayCornerRadius`, iOS 18.6 Simulator; Apple does not publish it, see [3]) | [7] |
| Dynamic Island | 126 × 37 pt at (138, 14) | **Estimated** (14/15 Pro capsule size, centred, shifted down by the 3 pt the top inset grew from 59 to 62) | [1], [4] |
| Home indicator | 134 × 5 pt, 8 pt above the bottom edge | **Estimated** | — |

## iPhone SE (3rd generation) — `iphone-se-3`
| Property | Value | Confidence | Source |
|---|---|---|---|
| Screen | 375 × 667 pt (4.7" class) | Official / Measured | [1] |
| Scale | @2x | Official | [1] |
| Native resolution | 750 × 1334 px | Official | [5] |
| Safe area, portrait | top 20 (status bar), bottom 0 | Measured | [6], [7] |
| Safe area, landscape | all 0 (status bar hidden on iPhone in landscape) | Measured | — |
| Status bar height | 20 pt | Measured | [6], [7] |
| Navigation bar top | 20 pt | Measured | [7] |
| Display corner radius | 0 (square display) | Official | — |
| Top cutout / home | none / physical home button | Official | — |

Note [6] also documents an iOS 26 beta bug where `safeAreaInsets.top` is 0 on the SE when the
status bar is initially hidden; SwiftPeek models the normal 20 pt behaviour.

## iPhone 16e — `iphone-16e`
| Property | Value | Confidence | Source |
|---|---|---|---|
| Screen | 390 × 844 pt | Official / Measured | [1], [8] |
| Scale | @3x | Official | [8] |
| Native resolution | 1170 × 2532 px | Official | [8] |
| Safe area, portrait | top 47, bottom 34 | Measured (iPhone 14 class) | [1] |
| Safe area, landscape | top 0, bottom 21, left 47, right 47 | Measured (iPhone 14 class) | [1] |
| Status bar height | 47 pt | Measured (iPhone 14 class) | [1] |
| Navigation bar top | 47 pt | **Estimated** | — |
| Display corner radius | 47.33 pt | **Estimated** (iPhone 12–14 `_displayCornerRadius` reported by developers) | [3] |
| Notch | 162 × 34 pt at (114, 0), lower corners 20 pt | **Estimated** (iPhone 13 / 14 notch) | — |
| Home indicator | 134 × 5 pt, 8 pt above the bottom edge | **Estimated** | — |

## iPhone 17 Pro — `iphone-17-pro`, iPhone 17 Pro Max — `iphone-17-pro-max`, iPhone Air — `iphone-air`
| Property | 17 Pro | 17 Pro Max | Air | Confidence | Source |
|---|---|---|---|---|---|
| Screen | 402 × 874 pt | 440 × 956 pt | 420 × 912 pt | Official / Measured | [9] |
| Scale | @3x | @3x | @3x | Official | [9] |
| Native resolution | 1206 × 2622 px | 1320 × 2868 px | 1260 × 2736 px | Official | [9] |
| Safe area, portrait | 62 / 34 | 62 / 34 | 68 / 34 | Measured (harness, iOS 26.2) | [9], [10] |
| Safe area, landscape (top / left / bottom / right) | 0 / 62 / 20 / 62 | 0 / 62 / 20 / 62 | 0 / 68 / 20 / 68 | Measured (harness, iOS 26.2) | [10] |
| Status bar height | 54 pt | 54 pt | 54 pt | Measured (harness) | [9], [10] |
| Navigation bar top | 62 pt (iOS 26: the safe-area top) | 62 pt | 68 pt | Measured (harness); the iOS 18 look forced on them uses 5.67 pt above the safe-area top (**Estimated**) | [10] |
| Display corner radius | 62 pt | 62 pt | 62 pt | Measured (harness) | [10] |
| Dynamic Island | 126 × 37 pt, 14 pt below the top, centred | same | same, 20 pt below the top | **Estimated** | — |
| Home indicator | 134 × 5 pt, 8 pt above the bottom edge | same | same | **Estimated** | — |

These devices need an iOS 26 simulator runtime (Xcode 26) to be recorded by the harness; iOS 26
draws Liquid Glass bars. Recorded in Stage 13d (`fixtures/conformance/iphone-17-pro.json`,
`iphone-17-pro-max.json`, `iphone-air.json`, iOS 26.2, Xcode 26.3).

## Landscape
`swiftpeek_devices::landscape` derives the landscape profile of every device (`ALL_LANDSCAPE`):
the device is turned a quarter counter-clockwise (UIKit's `landscapeRight`, the top of the phone
on the left), the screen and pixels are swapped, the safe area is the landscape one, the status
bar is hidden (iPhones hide it in landscape), the navigation bar starts at the top, the cutout is
on the left edge and the home indicator runs along the new bottom edge, centred and 214 pt long
(**estimated**). Bars use the compact vertical size class (32 pt, no large titles; **estimated**
until the harness's `landscape` section is recorded). See ADR-0020.

## Sources
1. Use Your Loaf, "iPhone 16 Screen Sizes" — <https://useyourloaf.com/blog/iphone-16-screen-sizes/>
   (402 × 874 @3x, 1206 × 2622, insets 62/34 portrait and 0/21/62/62 landscape, 54 pt status bar;
   complete list including 375 × 667 @2x for the SE).
2. Apple, iPhone 16 Pro technical specifications — <https://www.apple.com/iphone-16-pro/specs/>.
3. Apple Developer Forums, "Screen Corner Radius Border" (Apple does not publish corner radii) —
   <https://developer.apple.com/forums/thread/762419>.
4. Use Your Loaf, "iPhone 15 Screen Sizes" — <https://useyourloaf.com/blog/iphone-15-screen-sizes/>
   (15 Pro: top inset 59 pt, 54 pt status bar).
5. Device resolution table — <https://gist.github.com/ricsantos/e7baee6885626b9cb87c021a5097623f>.
6. Apple Developer Forums, "Incorrect safeAreaInsets.top on iPhone SE (2nd/3rd gen) – iOS 26
   Beta" — <https://developer.apple.com/forums/thread/794554>.
7. SwiftPeek conformance harness, iOS 18.6 Simulator, Xcode 16.4 (Stage 11b) —
   `fixtures/conformance/iphone-16-pro.json` and `iphone-se-3.json`. UIKit bars measured there:
   inline navigation bar 44 pt and large-title bar 96 pt below the status bar; tab bar 49 pt plus
   the bottom inset (83 pt on the 16 Pro); toolbar 49 pt above the bottom inset.

8. Apple, iPhone 16e technical specifications — <https://www.apple.com/iphone-16e/specs/>.
9. Use Your Loaf, "iPhone 17 Screen Sizes" — <https://useyourloaf.com/blog/iphone-17-screen-sizes/>
   (17, 17 Pro, 17 Pro Max and Air: sizes, scale, portrait and landscape insets).
10. SwiftPeek conformance harness, iOS 26.2 Simulator, Xcode 26.3 (Stage 13d, CI run
   49892977594) — `fixtures/conformance/iphone-17-pro.json`, `iphone-17-pro-max.json`,
   `iphone-air.json`: safe areas in both orientations, corner radius, the Liquid Glass bars
   (54 pt navigation bar from the safe-area top, 106 pt with a large title, 62 pt floating tab
   bar capsule; in landscape a 54 pt bar 24 pt below the top and a 44 pt tab bar).

## Adding a device
Add a `DeviceProfile` constant with its sources, append it to `ALL_PORTRAIT` (its landscape
profile follows), add it to `DEVICES` in `crates/conformance/src/lib.rs` with the first iOS
major whose simulator runtime has it, and extend this table. The
unit tests check that pixels = points × scale and that every cutout and indicator lies inside the
screen and the safe areas.
