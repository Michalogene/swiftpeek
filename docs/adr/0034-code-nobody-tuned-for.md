# ADR-0034 — Code nobody tuned for: screens of a provider, widgets, chart plans, unsigned integers, drawn images

- Status: accepted (Stage 20a)
- Date: 2026-12-22

## Context
Stage 20a measured SwiftPeek on code it had never met: twelve screens written by an agent that was told
nothing about it (`fixtures/held-out`) and three projects outside the survey. The result was written down
before any fix (`docs/real-code.md`): two screens of twelve were right. Nearly every fault was general: a
wrong number drawn with confidence, a chart scaled differently from iOS, a button that lost its colour. The
fixes below follow three rules: a cause must be general, a sample is never edited, and what is not known is
said by a diagnostic or a probe, not assumed quietly.

## Decisions

### 1. A preview provider has one screen per view
`previews` of a `PreviewProvider` is a builder; Xcode shows one preview for each view it returns, through
`Group`, `ForEach` and helpers. The number of views is only known by running it, so the static index keeps
its count (it must stay cheap) and `swiftpeek_runtime::screens` evaluates the providers of one file when a
file is opened. The numbers it gives are the preview numbers of the engine, the MCP server and
`swiftpeek render`; modifiers on a group apply to each view, `previewDisplayName` names it. `#Preview`
stays one screen, as in Xcode. `swiftpeek eval` still shows the whole value of the provider.

### 2. Widgets are drawn as widgets
`Widget`, timelines, `#Preview(as:widget:timeline:)` and `WidgetPreviewContext` give the first entry in the
size of its family on the canvas colour, with the system margins and `containerBackground`. WidgetKit
becomes a partial module: there is no timeline browser, no rendering mode, no Live Activity.

### 3. A chart is planned, then drawn
`chart_plan.rs` turns marks into scales, ticks and labels before anything is placed: dates are a scale of
their own with calendar ticks, categories keep their order, stacking and series colours are resolved once,
and annotations take room. The catmull-rom, monotone, cardinal and step curves are computed exactly. Axis
content of the program (`AxisMarks { … }`) is built with the ordinary view builder.

### 4. `UInt64` is a value of its own
The interpreter kept every integer in an `i64`. A seeded generator written in a preview (SplitMix64,
xorshift) works on the full 64 bits, so its numbers, and the whole mock data after them, were wrong.
`Value::UInt` exists only for values above `i64::MAX`; the other widths wrap by their declared type.
`Int.random(in:using:)`, `shuffled(using:)` and the others follow the algorithms of the Swift standard
library with a generator of the program, so the numbers are those of the iPhone. Without a generator they
stay seeded (rule 2 of the project).

### 5. Combined shapes and enclosed symbols
`union`, `intersection`, `subtracting` and `symmetricDifference` work on outlines flattened to segments
(`boolean.rs`): they are split where they cross and the pieces on the right side are kept. A symbol whose
`.circle` or `.square` variant no free icon set has is composed from the plain glyph and the outline.

### 6. Pictures made by the program
`CIFilter.qrCodeGenerator` is common in screens (tickets, sharing). The modules come from `qrcodegen`
1.8.0 (MIT, no dependency, about 25 KB of code) rather than from our own encoder, whose tables and mask
rules would be a second source of errors. The other Core Image filters are unknown members and say so.
`MeshGradient` is drawn in a fixed 256 × 256 picture, scaled to its frame: bounded and deterministic.

### 7. Two packages are part of the prelude
Views of large projects read `@Dependency(\.x)` (swift-dependencies) and `Image(systemSymbol:)`
(SFSafeSymbols). Both are a few lines and draw nothing by themselves, so the prelude has a version of them;
a type of the project with the same name replaces it. Packages that draw (image loaders, Lottie) stay
placeholders.

### 8. A local package may be imported without being listed
Xcode builds all products into one folder, so a target can import a package that only another target
lists. The scope of an Xcode target therefore adds the local packages its sources import (the first 4 KB of
each file are read, only when some local package is not listed).

### 9. UIKit views in SwiftUI are named placeholders
A `UIViewRepresentable` is a view: it takes its frame, its modifiers, and draws a placeholder with the name
of the type and one warning. Before, it was "not a view", which hid the cause.

### 10. Rules read from screenshots of iOS
Frames (ADR-0015) do not tell colors, corners, lines and shadows. `cargo xtask conformance screens` draws
whole screens on an iPhone 16 Pro with iOS 18.6; the rules below come from them, not from a sample.

- **Lists.** A first section without a header starts 35.33 pt down, or right under a large title. The space
  of a header depends on its prominence. A separator starts under the title of the row, wherever it is.
- **Buttons.** A bordered button is gray unless it has a `.tint` of its own; a disabled one is gray whatever
  its style. A button toggle has a fill only when it is on.
- **Corners.** A side too short for the full easing of a continuous corner keeps the radius and eases less,
  down to a circular arc. Each corner of `UnevenRoundedRectangle` is treated on its own.
- **Shadows.** `.shadow` is cast by each element drawn under it, not by the box of the view
  (`Effect::Shadow`).
- **Bottom insets.** A scroll view shows its content behind `.safeAreaInset(edge: .bottom)`, and what ignores
  the safe area goes on under an inset of any edge, which is drawn over it.
- **Stacks offered no length** (in a scroll view) offer their own to their children, so a line beside a text is as
  high as the row. L49 showed that this also holds on a text baseline and in a `ZStack`. When a filled child on a
  baseline becomes higher than the texts, the texts stay where they are: that is a choice, not a measure.
- **Maps.** A `Map` reaches the screen edges by itself; so does its placeholder.
- **Status bar.** Each side of it is black or white after what is under it, in both appearances
  (`UIStatusBarStyle.default` since iOS 17); the home indicator is black or a dark gray (0.3). The rasterizer decides (`Effect::Contrast`), since
  only it knows the pixels: a luma of 0.65 separates the two colors measured (white over 0.57, black over
  0.72). The exact threshold of iOS is not known.
- **Long words.** A word wider than its text goes on on the next line, wherever it is cut ("$3,040.0" and
  "0"); on a single line it ends with an ellipsis. So a text can be squeezed under the width of its longest
  word, which changes how a row shares its space.
- **Last lines.** A last word alone on its line takes the word before it along ("in | one tap"), as the
  `pushOut` strategy of `NSParagraphStyle` does. Read from 127 texts of `ProbeOrphans` and
  `ProbeParagraphs`: the paragraph has two lines (longer ones keep the lone word), the last word has at most 9 characters (11 is too long; 10 is not known), both words fit, and their line is not much wider than
  what stays above it (1.7 times is, 1.9 is not; 1.8 is our threshold). The width of the text
  then counts the space at the end of the line.
- **Shrinking texts.** `minimumScaleFactor` was accepted and ignored. A text that would be truncated now
  gets the largest font, by hundredths and not under the factor, that needs no "…". The steps of iOS are
  not known.

### 11. What the last look at the survey added
Reading every file that got greyer, however little, showed three causes older than this stage:
- **A closure in a condition.** `if names.filter { … }.count == 0 {` is valid Swift; the grammar reads the
  closure as the body of the `if`. The pass that runs before the parser tells one from the other as Swift does,
  by what follows the `}`, and puts parentheses on the blanks around the last clause (`if`, `while`).
- **Private statics.** `private static let footnote` in an `extension Font` replaced `Font.footnote` in the whole
  project. The private statics of an extension of a system type are now seen by their file only, and two
  files may each have one of the same name.
- **`minimumScaleFactor`** (above), which a text narrower than its word made visible.

## Consequences
- The outcome of the two measures is in `docs/real-code.md`; the rules iOS alone can settle are read from
  `conformance/probes` drawn by the Simulator (`cargo xtask conformance screens`). These pictures contain
  Apple's fonts and are never committed.
- A provider with several views gets more preview numbers than before: number *n* of a file may be another
  screen than in 0.3.
- Opening a file with a provider runs its `previews` once more to count its screens.
