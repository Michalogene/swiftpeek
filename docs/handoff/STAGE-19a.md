# Handoff — Stage 19a: drawing

## Summary
First half of Stage 19. SwiftPeek now draws what real screens draw beyond rectangles and text: paths and
shapes of the project, rotation, masks, blur, blend modes and color filters, `Canvas`, `TimelineView` and
the animators on virtual time, `visualEffect`, preferences and anchors, `ModifiedContent`. Values that come
through UIKit and Foundation (`UIColor` with a `dynamicProvider`, `UIFont`, `UIImage`, `AttributedString`,
`Color.resolve`) are values of the interpreter prelude, answered from the project's assets (ADR-0032).
On the surveyed recent projects, grey files go from 102 to 93 and clean files from 82 to 101; no file is greyer
than after 18b.

## Delivered
- **Render crate** (`affine.rs`, `stroke.rs`, `effects.rs`, `bounds.rs`): affine transforms, stroke
  outlines (caps, joins, miter limit, dashes, trim), separable Gaussian blur, color matrices, masks, blend
  modes, angular (sweep) gradients; display-list items `PushTransform`, `PushBlend`, `PushEffect`.
- **Shapes** (`runtime/shapes.rs`, `prelude/drawing.swift`): `Path` (lines, curves, arcs, ellipses, rounded
  rectangles, sub-paths, `CGAffineTransform`), `Shape`s of the project through their `path(in:)`, `trim`,
  `stroke(style:)`, `strokeBorder`, `rotation`, `scale`, `offset`, `inset`, `transform`, `AnyShape`,
  `ContainerRelativeShape` (concentric inside `.containerShape`).
- **Effects** (`runtime/effects.rs`): `rotationEffect`, `rotation3DEffect` (no perspective),
  `transformEffect`, `projectionEffect`, `blur`, `colorMultiply`, `saturation`, `grayscale`, `brightness`,
  `contrast`, `hueRotation`, `colorInvert`, `luminanceToAlpha`, `blendMode`, `compositingGroup`,
  `drawingGroup`, `mask` (both forms), `flipsForRightToLeftLayoutDirection`.
- **Canvas** (`runtime/canvas.rs`, `interp/canvas.rs`, `prelude/graphics.swift`): `GraphicsContext` fill,
  stroke, clip, transforms, opacity, blend mode, layers with filters (blur, alpha threshold, color
  matrices, shadows), resolved text with `measure(in:)`, images and symbols (`symbols:`).
- **Time**: `TimelineView` (every schedule), `PhaseAnimator`, `KeyframeAnimator` on the virtual clock.
- **Geometry and preferences** (`runtime/preferences.rs`): `preference`, `transformPreference`,
  `anchorPreference`, `transformAnchorPreference`, `onPreferenceChange`, `overlayPreferenceValue`,
  `backgroundPreferenceValue`, `proxy[anchor]`, `coordinateSpace(name:)` and `.named`, `.scrollView`,
  `bounds(of:)`, `visualEffect`; at most 8 layout rounds.
- **UIKit and Foundation values** (`prelude/uikit.swift`, `interp/uikit.rs`, `runtime/style.rs`):
  `UIColor` initializers (components, white, hue, `dynamicProvider`, asset name, resource),
  `withAlphaComponent`, `getRed` / `getWhite` / `getHue`, UIKit system colors; `Color.Resolved`,
  `Color.resolve(in:)`, `Color(_ resolved:)`; `UIFont` and `Font(uiFont)`, `UIFontMetrics`;
  `UIImage(named:)`, `UIImage(resource:)`, `UIImage(systemName:)`, `ImageResource`, `Image(.logo)`,
  `uiImage.size`, `withRenderingMode`; `AttributedString` (whole-string color and font, Markdown marks
  removed), `NSAttributedString`; `UIBezierPath`, `UIEdgeInsets`, CGRect helpers.
- **Modifiers**: `AnyShapeStyle`, `backgroundStyle` (and `.background()` without arguments),
  `contentMargins` on scroll views, `layoutValue(key:value:)` read by `subview[Key.self]` in custom
  layouts, `ModifiedContent(content:modifier:)`. A project's own method of the same name as a registry
  method is called when the registry overload does not fit (`Text.font(size:style:weight:)`).
- **Conformance and goldens**: fixtures `fixtures/layout/L40_Paths` … `L45_UIKitValues` (goldens on the
  iPhone SE reviewed by eye, layout snapshots, and cases for the iOS Simulator harness).
- **Fixes found by the survey**: a UIKit or Foundation value no longer picks a project's numeric overload
  (`Color(_ hex: UInt32)` for a `UIColor`); operators and implicit members of project extensions of
  `CGPoint` / `CGRect`; `UITraitCollection`, `UIContentSizeCategory`, `UIFontDescriptor` traits,
  `UIFontMetrics.scaledValue(for:compatibleWith:)`, `NSMutableAttributedString()`; asset symbols of
  namespace folders (`ImageResource.Fountain.terracotta`) and generated symbols on `UIColor` / `UIImage`;
  `OpenURLAction { url in … }` (its handler runs instead of the host); `Angle` arithmetic; a protocol
  extension static of a concrete type (`extension ShapeStyle where Self == Color { static var x: Color }`)
  no longer applies to other conformers, which made `Color(.x)` loop in Backyard Birds.
- **Tests**: `crates/runtime/tests/drawing.rs` (preferences and anchors, `ModifiedContent` and named
  spaces, effects without moving views, canvas and timeline, UIKit values in light and dark, `OpenURLAction`
  handlers, `Angle` arithmetic), `style_shortcuts_of_asset_colors_do_not_loop`,
  `uikit_images_and_colors_use_the_project_resources` (BrandApp assets), render-crate tests for strokes,
  blur, masks and blending, `plain_markdown`.

## Decisions and ADRs
ADR-0032 (new): deferred shapes, effects that never move views, the canvas log, preference rounds,
virtual time for timelines, UIKit values in the prelude with a `StyleReader`, layout values per subview.

## Deviations from the plan
- More than the roadmap line: `UIFont`, `AttributedString`, `Color.resolve`, `AnyShapeStyle`,
  `backgroundStyle`, `contentMargins`, `layoutValue` and `ContainerRelativeShape` were added because the
  survey ranks them next to the planned items.
- The conformance cases L40–L45 were recorded by the push run of the "Conformance (iOS Simulator)"
  workflow (iOS 18.6, iPhone 16 Pro, 16e and SE) and added to `fixtures/conformance/`. Two drifts are
  listed in `accepted.txt` with their cause: `named-space` in L44 (0.17 pt of pixel rounding, ×4 in the
  fixture, 16 Pro only) and `scroll` in L45 (with `.contentMargins`, iOS sizes the ScrollView to its
  content plus the margins across the scroll axis). Every other view of L40–L45 is exact or within the
  text tolerance. The harness compares frames, not pixels: the drawing itself is checked by eye only.

## Known issues / debt
- `Text(attributed)` with parts that have their own attributes (Markdown `**bold**`, ranges) is drawn as
  plain text with the whole-string attributes only.
- `rotation3DEffect` has no perspective; Metal shaders (`colorEffect`, `layerEffect`,
  `distortionEffect`) are unknown modifiers.
- `scaleEffect(on ? 1 : 0.85)` binds the `CGSize` overload since the prelude extends `CGSize`; the runtime
  now reads a number under either label, but overload choice for mixed literal ternaries should be looked
  at (it may pick wrong overloads elsewhere).
- A view whose preference keeps changing is shown as it is after 8 rounds, without a diagnostic.
- `contentMargins` applies to `ScrollView` only, not to `List` / `Form`.
- Drawing (pixels) is checked against the documentation and by eye only: **unverified** against iOS;
  the frames of L40–L45 are verified by the Simulator run.
- `import UIKit` still gives an `import.unsupported` warning although its values are now drawn: the v0.1
  acceptance scenario 2 fixes that warning, so changing the module to partial is left as a decision for
  19b (it would make more survey files clean).
- `Text("Best Value \(Image(systemName: "sparkles"))")` shows the image's description instead of the symbol
  (Backyard Birds; unchanged since 0.3.0).
- External packages stay unknown: IceCubes `.emojiText.size(…)` (EmojiText) now reports "Value of type
  Function has no member `size`" in 4 files that were grey before.
- `UIGraphicsBeginImageContext` and other UIKit drawing (Home Assistant) are not modelled.
- The `survey` timings of the slowest DuckDuckGo files vary with the load of the machine (5.8 s to 16 s
  between runs); one file rendered alone takes the same time with the 18b and 19a executables (4.5–5.0 s).

## Metrics
| Survey, recent projects (417 files) | No preview | Grey | Partly grey | Warnings | Clean |
|---|---|---|---|---|---|
| 0.3.0 | 23 | 152 (36 %) | 72 | 130 | 40 (10 %) |
| Stage 18b | 4 | 102 (24 %) | 62 | 167 | 82 (20 %) |
| Stage 19a | 4 | 93 (22 %) | 38 | 181 | 101 (24 %) |

Older code (111 files): 23 grey, 24 clean (27 and 14 in 18b). Against 18b: 44 files better, none worse.
Against 0.3.0: 131 files better, 11 worse (15 in 18b): IceCubes `TranslationSettingsView`, Food Truck
widgets (2), Pulse `RichTextView`, Home Assistant (3), Pocket Casts (4); all were already worse in 18b. No
panic, no timeout.

An intermediate run (`s19a`) showed 122 grey files: the UIKit values of the prelude made new overloads
win where they should not. Fixed before the end of the stage (see "Delivered").

Tests: 1 100 in the workspace (all green), fmt and clippy clean.

Fuzzing, 60 s and 2 jobs each: `eval` 4 923 inputs, `project` 1 318, `render` 8 476, no failure (18b ran 4 jobs).

Times with the `survey` profile (no LTO), one process at a time, against the last executable of 18b:
- `swiftpeek render` of a small screen: 146 → 157 ms (median of 30; this machine was slower than in 18b,
  which measured 92 ms). The three new prelude files are parsed at startup; the budget is 300 ms.
- One DuckDuckGo file rendered alone (`AIChatHistoryEmptyStateView`): 4.6–4.8 s → 4.5–5.0 s.
- The same executable grows from 18.8 to 19.2 MB; the release one is checked by CI (budget: 20 MiB).

## Pointers for 19b
- Stage 19 "Done when": the 12 screens of `fixtures/agent-code` without grey area, error or warning on a
  public SwiftUI API, each reviewed by eye and covered by a golden. Still missing there (see
  `crates/runtime/tests/snapshots/agent_code__agent_screens_render_with_known_diagnostics.snap`):
  `.draggable`, `.dropDestination`, `.scrollTargetBehavior(.viewAligned)`, `String.wholeMatch`,
  `PhotosPicker`, symbol effect options, `.sensoryFeedback`, the `water.waves` symbol, approximated
  materials. Do not change those fixtures.
- Survey causes in grey files (s19a3): `UIApplication` 19, Core Data (`NSPersistentContainer`,
  `NSMergePolicy`…) 15, `URLSessionTask` 15, `L10n` (generated code, external) 13, Pocket Casts `ThemeStyle`
  implicit members 12+, `ContentSizeCategory.traitCollection` 11, `.interpolatingSpring` as an
  `Animation?` 6, `NSRegularExpression` 5. Images inside `Text` interpolation.
- Decide whether `import UIKit` becomes a partial module (more clean files; the v0.1 acceptance scenario 2
  expects `import.unsupported` on its line 2 and would need a documented change of that expectation).
- Overload choice for literal ternaries (`scaleEffect(on ? 1 : 0.85)` binds the `CGSize` overload).
- Conformance: model the ScrollView size with `.contentMargins` (accepted drift `scroll` in L45): add a
  fixture that varies the margins and the content width, record it, then fix the layout and remove the
  accepted line.
- `cargo xtask real-code` reference: `target/real-code/s19a3.json` (local, ignored by git); `cmp.py` and
  `why.py` sit next to it; the startup bench is `target/t18/bench_b.py`.
- Next ADR number: 0033.
