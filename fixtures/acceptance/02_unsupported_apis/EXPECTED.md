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
   (`UIImpactFeedbackGenerator(style:).impactOccurred()`) is a silent no-op (a void method of
   the API registry): no crash, no diagnostic.
2. `tap {id: "copyButton"}` → the button title becomes "Copied". `UIPasteboard` is a stub: the
   assignment does nothing, one `runtime.stubbed` warning is reported on that first tap (line
   57), and the state change still happens.
3. Light and dark screenshots both render.

## Diagnostics (structured, via `get_diagnostics`)
| code | severity | where |
|---|---|---|
| `import.unsupported` | warning | line 2 (`UIKit`) |
| `import.unsupported` | warning | line 3 (`MapKit`) |
| `runtime.stubbed` (`CLLocationCoordinate2D`) | warning | line 18 |
| `asset.missing` (`storefront`) | warning | `Image("storefront")`, line 24; `element` = the placeholder |
| `runtime.stubbed` (`Map`) | warning | `Map(...)`, line 35; `element` = the placeholder |
| `runtime.stubbed` (`UIPasteboard`) | warning | line 57, after the first tap on "Copy address" |

No `error` severity, no syntax diagnostics (the file is valid Swift). Both scenarios run as MCP
end-to-end tests in `crates/swiftpeek/tests/mcp_e2e.rs`.
