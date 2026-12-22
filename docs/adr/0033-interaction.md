# ADR-0033 — Interaction: drag and drop, scroll targets, backdrops, regular expressions, UIKit as a partial module

- Status: accepted (Stage 19b)
- Date: 2026-12-22

## Context
The twelve screens of `fixtures/agent-code` still lost behaviour at the end of Stage 19a: cards that cannot
be dragged, carousels that do not snap, a photo picker drawn as a placeholder, materials reported as
approximated, `String.wholeMatch` missing. Reading them again also showed what no diagnostic said: a hero
image that stops under the navigation bar, a badge after the chevron, an axis with the wrong labels, a
medium sheet that opens full height. The survey of real projects adds services of UIKit that screens call
without drawing anything (`UIApplication`, `UIDevice`, haptic generators).

## Decisions

### 1. Drag and drop runs inside the session
A finger held 0.5 s on a view with `draggable` / `onDrag` lifts it: the session keeps the payload, draws
the preview (or the view itself) under the finger, and tells the innermost view under it that takes such a
type that it is targeted. Releasing calls the action of `dropDestination(for:)`, or `onDrop` with item
providers or a `DropDelegate`, with a location in the view's own space. Payloads are values of the
interpreter: nothing is encoded, so a `Codable`, `String`, `URL` or project type arrives as it left.
`ProxyRepresentation` conversions are not run. The `drag` tool gains `hold` (seconds the finger rests
first); a drag without it scrolls, as before.

### 2. A scroll view knows its anchor and its targets
`ScrollView` hugs its content (and its margins) on the axis it does not scroll, which is what iOS does.
`defaultScrollAnchor` places short content and the first offset; `scrollPosition`, `ScrollPosition` and
`ScrollViewReader.scrollTo` move the offset the session keeps. `scrollTargetBehavior(.viewAligned)` and
`.paging` choose the offset when the finger leaves or the momentum ends: the nearest target in the
direction of the fling, among the children of `scrollTargetLayout`. `containerRelativeFrame` is resolved by
the layout from the nearest scroll view or screen, without its margins.

The Simulator corrected three assumptions (L46, L48, iOS 18.6):
- a view that scrolls both ways centres content shorter than itself; one that scrolls one way starts at
  the edge;
- the rows of `ForEach(0..<n)` are not targets of `scrollTo` or `scrollPosition(id:)` without an `.id(…)`;
  those of `ForEach(items)` and `ForEach(…, id: \.self)` are;
- the view that a position names when its scroll view is made does not move it. One named later does, from
  `onAppear` on, and so does a first edge or point (`ScrollPosition(edge:)`, `(x:)`).

These are surprises that a person would meet on the iPhone, so the preview shows them rather than what the
code seems to say. A proxy moves the scroll views of its own `ScrollViewReader` only.

### 3. The safe area belongs to the screen between its bars
The content of a navigation stack or of a tab is a *safe region* of the layout (`Node::safe_region`): the
safe area of what is inside is the frame the bars leave, and `ignoresSafeArea` or a background grows from
there under the bars, up to the edges of the stack (the sheet, or the screen). Bars are drawn over the
content and are touched before it (`ViewNode::in_front`). Such a region takes the size it is proposed,
whatever its content needs.

### 4. A material samples what is under it
`Paint::Backdrop` replaces the flat translucent colors: the rasterizer draws the items before it again at a
reduced scale, blurs and saturates them, and lays the tint on top. The blur radius, saturation and tints
were chosen by eye against iOS pictures, not measured. The number of redrawn items is capped, and a material
past the cap (or inside another one) is a flat tint, so that a list of a thousand materials stays bounded.
Materials are no longer reported as approximations.

### 5. Regular expressions run in a bounded matcher of our own
`Regex`, regex literals, `wholeMatch` / `firstMatch` / `prefixMatch` / `matches` / `replacing`,
`NSRegularExpression`, `String.range(of:options:)` and `NSPredicate(format: "SELF MATCHES %@")` share one
backtracking matcher (`crates/interp/src/regex.rs`) over grapheme clusters, the unit of the interpreter's
strings. We did not take the `regex` crate: it has no look-around or back-references, works on bytes and adds
about 1 MiB. Steps and program size are capped; past them the match fails with a diagnostic. Bare literals
(`/^\d+$/`) are masked before tree-sitter reads the file, because the grammar takes some of them for
operators. `RegexBuilder` is not supported.

### 6. `UIKit` and `PhotosUI` are partial modules
Their values and services work: colors, fonts, images, traits, `UIApplication.shared`, `UIDevice`,
`UIScreen`, `UIPasteboard` (in memory), feedback generators (silent), item providers, the photo picker. A
file that imports `UIKit` for them deserves `import.partial` (info), like `SwiftData`, not a warning that
says nothing of it is rendered. UIKit views are still placeholders, reported where they are used.
**This changes a scenario of v0.1**: acceptance test 2 expected `import.unsupported` on line 2
(`import UIKit`); it now expects `import.partial` there, and still a warning for each view the module does
not draw. `MapKit` stays unsupported.

### 7. A preview with `@Previewable` state runs again
The macro makes a view of the body. The interpreter keeps the scope of these declarations and runs the rest
of the body again when a digest of their values changed since the last run. Without `@Previewable`, a
preview is still evaluated once.

### 8. Overloads: a ternary fits what both branches fit
`scaleEffect(on ? 1 : 0.85)` took the `CGSize` overload, because a ternary had no score. The score of a
ternary argument is the lower of its branches'. A trailing closure never stands for an untyped parameter
when another overload declares a closure.

### 9. Core Data lives in memory
Core Data was the first cause of grey files left in the survey. Classes that inherit `NSManagedObject` are
objects of the interpreter, contexts and fetch requests are written in Swift in the prelude
(`prelude/coredata.swift`) over the store that SwiftData already uses, and `@FetchRequest` is a `@Query`.
Predicates and sort descriptors are the ones SwiftData uses. `CoreData` becomes a partial module: model
files (`.xcdatamodeld`) are not read, so a class that only such a file declares stays unknown, and
`@SectionedFetchRequest` is a stub. Nothing is ever written to disk.

### 10. A view that is only an outline lets touches through
A stroked shape without fill takes a touch within reach of its line, not inside it. The border that cards
draw in an `overlay` no longer hides the gestures of the card.

### 11. Images stand inside texts
`Text("\(Image(systemName: "star")) 4.5")` keeps the image as a private character of the string, and the
runtime draws such a text as a row on one baseline. A text of several lines with an image in the middle does
not wrap around it.

### 12. The parser gives suffixes and dots back to their operand
Three more cases where the grammar groups differently from Swift are put right while lowering, next to those
of ADR-0006: a trailing closure after `try` / `await` belongs to the call, `.zero + x` is a member followed
by an operator, and `Box<Int>.size` inside an operator chain is a generic type. All three silently changed
the meaning of valid code.

## Consequences
- The layout crate gains `safe_region` and scroll anchors; the display list gains one paint. Both stay
  deterministic, and the golden images of lists under large titles changed: their background now reaches the
  top of the screen, as on iOS.
- Sheets open at their smallest detent (`presentationDetents`), or at the one `selection:` holds. The height
  of `.medium` (half of a large sheet) is not recorded in the simulator: the harness does not see sheets.
- Dragging between two apps, spring-loaded drops and the lift animation are not simulated.
