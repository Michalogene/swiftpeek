# Handoff — Stage 19b: interaction

## Summary
Second half of Stage 19. Views can be dragged and dropped, scroll views snap to their targets, effect and
haptic options are accepted, `PhotosPicker` is drawn as its label. The twelve screens of
`fixtures/agent-code` now render without grey area, error or warning, each read by eye and covered by a
golden: **"Done when" of Stage 19 is met**. Then the first causes of the survey: UIKit services, Core Data in
memory, regular expressions, `URLSessionTask`, and several faults of the language. On the surveyed recent
projects, grey files go from 93 to 77 and clean files from 101 to 110. The target "no file greyer than after
19a" is **missed by six files**, three of them by less than 2 points (causes below).

## Delivered
- **Drag and drop** (`runtime/drag.rs`, `prelude/interaction.swift`): `draggable` (with preview),
  `dropDestination(for:)` with `isTargeted`, `onDrag` / `onDrop` (item providers, `DropDelegate`),
  `Transferable` payloads kept as values. The MCP tool `drag` has `hold` (0.5 s or more lifts the view).
- **Scrolling** (`runtime/scrolling.rs`): `scrollTargetBehavior(.viewAligned / .paging)`,
  `scrollTargetLayout`, `scrollPosition(id:anchor:)`, `ScrollPosition`, `defaultScrollAnchor`,
  `containerRelativeFrame`, `ScrollViewReader.scrollTo`. A `ScrollView` hugs its content and margins across
  its axis: the accepted drift `scroll` of L45 is gone from `accepted.txt`.
- **Bars and safe area**: the content of a navigation stack or tab is a safe region between its bars;
  backgrounds grow under the bars; bars are touched before the content. Sheets open at their detent.
- **Materials** blur what is under them (`Paint::Backdrop`). They are no longer reported as approximated.
- **Effects**: options of `symbolEffect`, `.sensoryFeedback`, `contentTransition` accepted without a warning.
- **Regular expressions** (`interp/regex.rs`, `matching.rs`, `syntax/regex_literal.rs`): literals,
  `Regex`, `wholeMatch` and friends, `NSRegularExpression`, `range(of:options: .regularExpression)`,
  `NSPredicate(format: "SELF MATCHES %@")`; bounded steps, no new dependency.
- **UIKit services** (`prelude/devices.swift`): `UIApplication`, `UIDevice`, `UIScreen`, `UIPasteboard`,
  feedback generators, item providers. `UIKit`, `PhotosUI` and `CoreData` are partial modules.
- **Core Data in memory** (`prelude/coredata.swift`): `NSManagedObject` classes of the project, contexts,
  containers, fetch requests, `@FetchRequest`, `NSFetchedResultsController`, predicates, `environment
  (\.managedObjectContext)`.
- **Foundation**: `URLSessionTask` and its metrics, `Progress`, `NSNull` in JSON objects,
  `Date.addTimeInterval`, `MemoryLayout`, `NSParagraphStyle`, `NSAttributedString.Key` as a struct,
  `URLRequest.CachePolicy` raw values, `ContentSizeCategory`, all spring animations.
- **Images in texts**: `Text("\(Image(systemName: "star")) 4.5")` draws the symbol.
- **Hit testing**: a stroked outline lets touches through (a card's border hid its gestures).
- **Language** (each with a test in `interp/src/tests/real_code.rs`, `matching.rs` or `syntax/src/tests.rs`):
  a trailing closure after `try` / `await` belongs to the call; `.zero + x` kept its dot; `Box<Int>.size`
  inside an operator chain; `&+=`, `<<=`, `^=`…; enums with any integer raw type; local types and type
  aliases at any depth; overloads of local functions; `Int32` / `Int` overloads; a pair given to a function
  of two parameters; `{ return .x }()` knows its result type; keys of an empty dictionary; `X.self` is not
  an instance of `X`; ternaries choose the overload both branches fit; inits of extensions keep the
  implicit one; inherited convenience inits make the subclass; `@Previewable` state runs the preview again.
- **Tests**: `runtime/tests/drag_and_drop.rs`, `runtime/tests/screens.rs`, `interp/src/tests/matching.rs`,
  an engine test that moves a Kanban card through the MCP tool, fixtures `fixtures/layout/L46_ScrollSizing`
  (7 previews), `L47_Interaction` (3 previews) and `L48_ScrollPositions` (4 previews) with goldens and
  Simulator cases.

## Decisions and ADRs
ADR-0033 (new), twelve decisions. The two that were left open by 19a:
- `import UIKit` is `import.partial` (info). **This changes acceptance scenario 2 of v0.1**, which expected
  `import.unsupported` on line 2; `fixtures/acceptance/02_unsupported_apis/EXPECTED.md`, the roadmap note
  and the tests say so. The views of UIKit still give a warning where they are used.
- A ternary is scored by the lower of its branches, so `scaleEffect(on ? 1 : 0.85)` takes the `CGFloat`
  overload.

## Deviations from the plan
- Core Data was not in the plan; it was the first cause of grey files left (Pulse: 23 → 6 grey files).
- Materials, detents, bars and the safe area were reworked because reading the twelve screens by eye showed
  defects that no diagnostic reported.

## Known issues / debt
- **Six survey files are greyer than after 19a** (32 are less grey):
  - Pocket Casts `TroubleshootingView` (0.72 → 0.83) and `SuggestedFoldersView` (0.93 → 0.98): the background
    is an unknown color (`ThemeStyle` and `L10n` are generated at build time and ignored by that repository's
    git) and backgrounds now extend under the bars, as on iOS.
  - Pocket Casts `EditFolderView` (0.73 → 0.84) and DuckDuckGo `SimplifiedConnectingSheetView` (0.049 →
    0.054): their `PreviewProvider` returns several views. Xcode shows one preview for each; SwiftPeek still
    **stacks them on one screen**, which overflows differently now. To fix in general (20a).
  - Pulse, tvOS demo `ContentView` (0 → 0.018): Core Data runs further; a `LoggerSessionEntity` then reaches
    a row that only takes messages and tasks (Pulse's own `fatalError`), and `objectID` is missing. Why that
    object is in the list was not investigated.
  - Ice Cubes `StatusRowView` (0.030 → 0.035): `Image(uiImage:)` with an image made at run time is now a
    placeholder of its own instead of nothing.
- Unverified against iOS: blur radius and tints of materials, the height of `.medium` sheets, snapping
  distances, the drag preview. The Simulator harness compares frames of the first state only.
- Text with an image in the middle of several lines does not wrap around it.
- Core Data: `.xcdatamodeld` files are not read; `@SectionedFetchRequest` is a stub; `objectID` is missing.
- `ProxyRepresentation` conversions are not run; `RegexBuilder` is not supported.
- `flags |= on ? 1 : 0`: the ternary is still grouped wrongly by the grammar after an assigning operator.
- Next causes in grey files: `L10n` (generated), Pocket Casts themes (generated), EmojiText and other
  remote packages, UIKit views. In files that are drawn: `navigationBarItems`, `disableAutocorrection`,
  `.accessibility(…)`, `EditMode.isEditing`, `SwitchToggleStyle`, `contextMenu(preview:)`,
  `Task.sleep(for:)` overloads, `UIApplication.backgroundRefreshStatus`, the symbol `photo.badge.plus`.

## Metrics
| Survey, recent projects (417 files) | No preview | Grey | Partly grey | Warnings | Clean |
|---|---|---|---|---|---|
| 0.3.0 | 23 | 152 (36 %) | 72 | 130 | 40 (10 %) |
| Stage 19a | 4 | 93 (22 %) | 38 | 181 | 101 (24 %) |
| Stage 19b | 4 | 77 (18 %) | 40 | 186 | 110 (26 %) |

Older code (111 files): 23 grey, 25 clean. Against 19a: 29 files in a better class, 3 worse (above).
Against 0.3.0: 216 better, 11 worse. No panic, no timeout.

Tests: 1 148 in the workspace, all green; fmt and clippy clean.
Fuzzing, 60 s: `parse` 9 148 inputs, `eval` 2 980, `project` 1 209, `render` 5 838, no failure.
Startup (`swiftpeek render` of a small screen, median of 30, `survey` profile): 106 → 117 ms (budget 300).
Executable (`survey` profile): 19.2 → 19.8 MB; the release one is
17.62 MiB in CI (budget 20 MiB), first frame 140 ms, 41 MiB of RAM.

## Simulator references
Fixtures `L46_ScrollSizing` (7 previews), `L47_Interaction` (3) and `L48_ScrollPositions` (4) are recorded on
the three iOS 18.6 devices: **0 drift** (iphone-16-pro 631 exact views, 16e 632, SE 671). They disproved
three assumptions, now fixed (ADR-0033 §2): short content of a two-way scroll view, scrolling to a row of
`ForEach(0..<n)` without `.id`, and the first value of `scrollPosition(id:)`. The drift `scroll` of L45 is
fixed and gone from `accepted.txt`; one line is new there, L46 `scroll`: UIKit's frame agrees with ours (the
harness logs it), SwiftUI's geometry reports the safe-area frame, as for L12 (ADR-0016 §8).
The harness now logs the frame, offset and content size of every `UIScrollView` (`*-app.log`), which tells a
scroll that did not happen from a probe that did not see it.
`crates/symbols/data/metrics.txt` derives from these references: 45 symbols got their real size, two agent
goldens changed for that reason (reviewed).

## Pointers for 20a
- Twelve screens written by an agent that does not know SwiftPeek, and three recent projects that are not in
  the survey. Judge first, write the results down, then fix general causes only. Do not edit the samples.
- First general fix to consider: a `PreviewProvider` with several views is several previews (see above).
- `cargo xtask real-code` reference: `target/real-code/s19c.json` (final code; local, ignored by git); `cmp.py` and
  `why.py` next to it; startup bench `target/t18/bench_b.py`; `target/t19b/tests.py` runs the whole test
  suite in parallel in about 90 s; `target/t19b/pulse.py <project> <survey.json>` makes a contact sheet of
  the grey files of a project.
- After recording new references, run `cargo xtask symbols` (the metrics derive from them). GitHub sometimes
  has no free macOS runner: the job fails after 15 minutes without starting; `gh run rerun <id>`.
- Never run `swiftpeek mcp` without `--headless` in a script: it opens the window.
- Next ADR number: 0034.
