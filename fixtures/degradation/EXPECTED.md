# Degradation fixture

Graceful degradation (Stage 7, `docs/diagnostics.md`): one screen that piles up what SwiftPeek
cannot render. Every problem stays local to the smallest view that has it; the rest of the
screen renders and stays interactive, nothing crashes or hangs.

| Line | Construct | Expected |
|---|---|---|
| 2–6 | `import SwiftData / MapKit / PhotosUI / AVKit / UIKit` | `import.unsupported` warnings |
| 8 | `@Model` class | the class still works as a plain class |
| 43 | `@Query var trips` | an empty array (SwiftData is not simulated): "Trips: 0" |
| 53 | `Map()` | placeholder 120 pt high + `runtime.stubbed` (a `Chart` until Stage 12b, now drawn) |
| 57 | `PhotosPicker` | placeholder + `runtime.stubbed` |
| 58 | `Image(uiImage: UIImage(named:)!)` | placeholder + `view.unsupported` info, no crash on the force unwrap of a stub |
| 59 | `Image("missing-banner")` | placeholder + `asset.missing` |
| 60 | `VideoPlayer` | placeholder 100 pt high + `runtime.stubbed` |
| 62 | `MysteryView(…)` (declared nowhere) | placeholder + `runtime.unknown-symbol` |
| 63 | `.neonGlow(radius:)` (unknown modifier) | "Glow" renders without it + `runtime.unknown-modifier` |
| 79 | `.modelContainer(for:inMemory:)` | ignored, `runtime.stubbed` info |
| 27 | `items[5]` out of range | placeholder for `FaultyRow` + `runtime.fault` error |
| 34 | `while true` | placeholder for `Spinning` + `runtime.fuel` error, no hang |
| 66 | `nothing!` (nil) | placeholder + `runtime.fault` |
| 68 | `Button("Tap me")` | tappable: "Taps: 1" after a tap |
