# Acceptance 02 — Unsupported APIs

v0.1 acceptance scenario 2 (`docs/ROADMAP.md`): the screen uses `import UIKit`, `import MapKit`,
a `Map` view and an image asset that does not exist. It must render, stay interactive, never
crash, and report structured warnings.

## Look
- Grouped background (`Color(uiColor: .systemGroupedBackground)` maps to the system grouped
  background color: UIKit color *names* used through SwiftUI initializers are supported).
- Top: a **200 pt high placeholder** for the missing `"storefront"` asset, full width, clipped
  (neutral fill + photo glyph + the asset name).
- "Corner Café" in title bold, the address below in secondary color.
- A **220 pt high map placeholder** with 12 pt rounded corners, labelled "Map" (MapKit is not
  rendered). The `Marker` content is not drawn.
- A prominent "Add to favorites" button with a filled heart, "Favorited 0 times", and a plain
  "Copy address" button.

## Behaviour
1. `tap {id: "favoriteButton"}` → "Favorited 1 times". The haptic call
   (`UIImpactFeedbackGenerator`) is a no-op stub: no crash, at most one `runtime.stubbed` info
   diagnostic.
2. `tap {id: "copyButton"}` → the button title becomes "Copied". `UIPasteboard` is stubbed
   (in-memory); the state change still happens.
3. Light and dark screenshots both render.

## Diagnostics (structured, via `get_diagnostics`)
| code | severity | where |
|---|---|---|
| `import.unsupported` | warning | line 2 (`UIKit`) |
| `import.unsupported` | warning | line 3 (`MapKit`) |
| `view.placeholder` (Map) | warning | `Map(...)`, line 35 |
| `asset.missing` (`storefront`) | warning | `Image("storefront")`, line 24 |
| `runtime.stubbed` (`UIImpactFeedbackGenerator`, `UIPasteboard`) | info | on first tap |

No `error` severity, no syntax diagnostics (the file is valid Swift).
