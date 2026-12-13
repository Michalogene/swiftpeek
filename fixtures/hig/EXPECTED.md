# HIG check fixtures

One screen per check of `crates/lint` (ARCHITECTURE §4.12, ADR-0015). The comment above each
view says what must and must not be reported; `crates/lint/src/tests.rs` asserts it and keeps
the reviewed findings as snapshots.

| File | Check |
|---|---|
| `Clean.swift` | none: a settings list that follows the HIG (light and dark) |
| `TouchTargets.swift` | `hig.touch-target` |
| `SafeArea.swift` | `hig.safe-area` |
| `Offscreen.swift` | `hig.offscreen` |
| `Contrast.swift` | `hig.contrast` |
| `Truncated.swift` | `hig.text-truncated` |
| `Overlap.swift` | `hig.overlap` |
| `TopLayer.swift` | only the top layer (an open sheet) is checked |

The `accessibilityIdentifier`s name the views whose frames the differential conformance harness
compares with SwiftUI in the iOS Simulator (`conformance/README.md`, ADR-0016); they do not
change what is reported.
