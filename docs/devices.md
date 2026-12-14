# Device profiles

Source of truth: `crates/devices/src/lib.rs`. Every number has a confidence level:

- **Official** — published by Apple (technical specifications, developer documentation).
- **Measured** — read from devices or the iOS Simulator and reported consistently by the
  developer community.
- **Estimated** — not published; derived from related measurements. The differential harness
  (`cargo xtask conformance run`, ADR-0016) records the simulator's safe area, status bar,
  display corner radius and bar frames; its report puts them next to these values. The
  Dynamic Island and home indicator rectangles are not exposed by any API.

All values are in points (pt), portrait, unless stated otherwise. Verified on 2026-12-10.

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

## Adding a device
Add a `DeviceProfile` constant with its sources, append it to `ALL`, and extend this table. The
unit tests check that pixels = points × scale and that every cutout and indicator lies inside the
screen and the safe areas.
