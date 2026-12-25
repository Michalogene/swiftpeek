# Changelog

All notable changes to SwiftPeek are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [0.4.2] — unreleased

Texts with several styles, custom control styles, and the forms of modern SwiftUI that agents write most. Fifteen new app
screens were written before the work (`fixtures/app-screens/`) and are now drawn without a warning
([before and after](docs/real-code.md)).

### Added
- Markdown in localized texts, as on iOS: bold, italics, strikethrough, links, code, and `^[…](inflect: true)`. It is
  read in literals and `LocalizedStringKey`, not in `String` variables or `verbatim:` (ADR-0037).
- Texts made of texts keep their styles: `Text("\(Text("54").bold()) bpm")`, `Text("a") + Text("b").bold()`.
- `AttributedString` with parts: `a[range].foregroundColor`, `append`, `runs`, `AttributedString(markdown:)`.
- Styles of the project for `Toggle`, `Label`, `ProgressView`, `Gauge`, `GroupBox`, `LabeledContent`,
  `DisclosureGroup` and `TextField` (`makeBody(configuration:)`), as for `Button` before.
- `Gauge` with `.accessoryCircular`: an open ring with a dot at the value, its label or bounds in the opening.
- `MeshGradient` fills a shape; `.linearGradient(…)`, `.radialGradient(…)` and `.angularGradient(…)` with colors, stops or a
  `Gradient`.
- `buttonBorderShape(.circle)` and `.roundedRectangle(radius:)`; `Tab` with a role or a `label:`; `TextField` with a prompt
  and an axis; `DatePicker` and `DisclosureGroup` with a `label:`; the `#URL("…")`
  macro that several Swift packages declare.
- `underline(pattern:)` and `strikethrough(pattern:)`: dots and dashes.
- Swift Charts: `RectangleMark` over a range of one axis, `clipShape` on a mark, gradients on `AreaMark`.
- About ninety more SF Symbol names, and the seconds inside `gobackward.15` and `goforward.30`.
- Language and Foundation: static members in `extension [Model]`, labels of tuples from their type, compact currencies
  (`$1.2M`), `Duration` patterns with padding, `.rounded(increment:)`, `.init(…)` in the closure of `map`,
  `SystemRandomNumberGenerator`, `reserveCapacity`.

### Changed
- In a localized text, an interpolated `Int` is grouped (`12,345`) and an interpolated `Double` has six decimals, as
  on iOS: `Text("\(3.5) km")` shows `3.500000 km`.

### Fixed
- `@ViewBuilder var content: Content` without a written `init`: `content.padding()` was a placeholder, and with several
  views the modifier now applies to each of them.
- `Divider().frame(height: 20)` in an `HStack` was horizontal.
- A gradient on a trimmed circle did not turn with `rotationEffect(.degrees(-90))`.
- `ForEach(names, id: \.self, content: Text.init)` had no rows.
- A `Toggle` with `labelsHidden()` took more width than its switch and could push its row out of its column.
- `.background.secondary` was almost invisible; the prompt of a `TextField` ignored its own color.
- `$1` in a closure inside another closure changed what the outer one received.

## [0.4.1] — 2026-12-25

Emoji, Chinese, Japanese and Korean, and a new look of the window. A screen without these characters is drawn as in
0.4.0.

### Added
- Emoji in color, with skin tones, families and the other sequences, and Chinese, Japanese and Korean text, in place of
  "no glyph" boxes (ADR-0036). They use the fonts installed with Windows, opened only when a screen needs them: emoji
  have Microsoft's drawing and not the one of iOS, country flags are shown as letters, and the picture can change with
  the version of Windows. `SWIFTPEEK_SYSTEM_FONTS=0` turns them off.
- Chinese characters take the form of the locale of the view (Japanese, simplified or traditional Chinese, Korean).
- Locales `zh_CN`, `zh_TW` and `ko_KR`.
- Diagnostic `font.missing-glyph` for a character that no font has.
- Toolbar buttons say their name and shortcut when the mouse is on them.
- Copying a screenshot is confirmed under the toolbar (also with Ctrl+C), or says why it failed.
- A discreet disc follows the cursor while the button is held on the screen: it shows that the screen is
  dragged like with a finger. Screenshots never contain it.

### Changed
- The device frame looks like metal: a rounded titanium band that reflects soft lights, with a polished edge, brushed
  grain, side buttons in their slots, antenna lines and a joint before the glass. The black border is thinner, the
  camera is in the Dynamic Island or notch, and the shadow fades out instead of being cut at the edge of the window.
  Still drawn from the public dimensions, without any Apple artwork. `screenshot {frame: true}` has it too, and
  its size changes a little (495 × 967 points for the iPhone 16 Pro).
- The frame is drawn once and reused: 2 ms of each picture of the window instead of 31.
- The window keeps one copy of its picture less in memory: about 3 MiB at 125 %, more on a denser monitor.

### Fixed
- Backspace, Delete and the arrows treat an emoji made of several characters as one; a secure field shows one dot for it.
- A window moved to a smaller screen is zoomed out to fit it, and gets its size back on the larger one.
- A press that another window interrupts (Alt+Tab, a menu) ends there instead of staying held.
- At a scale such as 125 %, a light line no longer shows between the right or bottom edge of the screen and the frame.

## [0.4.0] — 2026-12-23

The SwiftUI that people and agents write today: data, state, drawing and interaction. The goal was code
that nobody had tuned SwiftPeek for; the measures, samples and method are in `docs/real-code.md`.

| Measured on code of others | 0.3.0 | 0.4.0 |
|---|---|---|
| 417 recent files of 10 open-source projects: mostly a grey placeholder | 36 % | **11.5 %** |
| The same files: no grey area, no warning | 10 % | **41.7 %** |

- Code never seen before, measured first and fixed after. Twelve screens written by an agent: 2 were right,
  11 are now. Three more projects (180 files): 11 grey files, now 8; 41 clean files, now 64. The second
  figures come from code that was fixed with these samples in view: they do not predict the next ones.
- Against 0.3.0, 278 of all 528 surveyed files are in a better class and 9 in a worse one. 47 files are greyer
  than they were in the build before the last fixes, most of them because placeholders now have the size
  they have on iOS; each one is explained in `docs/handoff/STAGE-20a.md`.

### Added
- Data (ADR-0030): `Data`, `Codable` with `JSONDecoder` / `JSONEncoder` and XML property lists, exact
  `Decimal`, `Measurement` and units, `DateFormatter`, `NumberFormatter` and the other formatters,
  `NSLocalizedString`, `String.LocalizationValue`, `srand48` / `drand48`.
- Services that answer like an idle offline device: `Logger`, locks, `NotificationCenter`, `DispatchQueue`,
  `FileManager`, `UserDefaults`, `URLSession` (every request fails with "not connected to the internet").
- State (ADR-0031): SwiftData in memory (`@Model`, `@Query`, `ModelContainer`, `modelContext`, relationships,
  `#Predicate`), keys added to `EnvironmentValues` and `@Entry`, `StateObject(wrappedValue:)`, and Combine
  (subjects, `$published`, timers, operators, `onReceive`) on virtual time.
- Core Data in memory: `NSManagedObject` classes of the project, contexts, containers, `@FetchRequest`,
  predicates (model files are not read).
- Drawing (ADR-0032): `Path` and the `Shape`s of a project, stroke styles and `trim`, `rotationEffect`,
  `mask`, `blur`, `blendMode` and color filters, real angular gradients, `Canvas` (paths, text, images,
  symbols, layers and filters), `TimelineView`, `PhaseAnimator` and `KeyframeAnimator` on virtual time,
  `MeshGradient`, `union` / `subtracting` and the other operations on shapes, QR codes of Core Image.
- Materials blur what is under them.
- Geometry: preferences and anchors (`onPreferenceChange`, `overlayPreferenceValue`, `proxy[anchor]`),
  named coordinate spaces, `visualEffect`, `ModifiedContent`, `layoutValue` in custom layouts,
  `contentMargins`, `backgroundStyle`, `AnyShapeStyle`, `ContainerRelativeShape`.
- Interaction (ADR-0033): drag and drop (`draggable`, `dropDestination`, `onDrag`, `onDrop`), scroll targets and
  positions (`viewAligned`, `scrollPosition`, `ScrollViewReader`, `containerRelativeFrame`), options of symbol
  effects and haptics, `PhotosPicker` drawn as its label. The MCP tool `drag` takes `hold` to lift a view.
- Charts are planned before they are drawn: axes and their own content, annotations, date scales and the
  interpolation curves.
- Values from UIKit: `UIColor` (with `dynamicProvider`), `UIFont`, `UIImage` from assets, resources and
  symbols, `Color.resolve(in:)`, `AttributedString`, `UITraitCollection`, `UIContentSizeCategory`, and the
  services `UIApplication`, `UIDevice`, `UIScreen`, `UIPasteboard`.
- Regular expressions: literals, `Regex`, `wholeMatch` and `NSRegularExpression` (not `RegexBuilder`).
- Widgets (first timeline entry, in the size of their family), values of `MapKit` and `CoreLocation`,
  `@Dependency` and `Image(systemSymbol:)`.
- 150 more modifiers (353) and 118 more SF Symbol names (1 428).
- Resources of the project are found by `Bundle.url(forResource:)` and can be decoded; asset symbols of
  folders that provide a namespace (`ImageResource.Fountain.terracotta`); `OpenURLAction { url in … }`.
- An icon for the VS Code extension and the agent plugin.
- For contributors: `cargo xtask real-code` (the survey of pinned open-source projects), `cargo xtask
  conformance screens` (whole screens drawn by the iOS Simulator), `cargo xtask icon`.

### Changed
- A `PreviewProvider` gives one preview per view it returns, as in Xcode, instead of stacking them. Number *n*
  of a file may therefore be another screen than in 0.3.
- `import UIKit`, `PhotosUI`, `CoreData`, `SwiftData` and `MapKit` are reported as partially supported (`import.partial`,
  info) instead of unsupported. UIKit views and `Map` still give a warning where they are used.
- Closer to screenshots of iOS 18.6 (ADR-0034): list separators and margins, bordered and disabled buttons,
  continuous corners, shadows cast by each element, status bar color, content behind bottom insets, long
  words, a short last word of a paragraph, `minimumScaleFactor`.
- A view that cannot be drawn takes its place in the layout and shows its name.

### Fixed
- Every live preview of the surveyed projects is found (previews in extensions, under `if #available`…).
- Language: `#if` in modifier chains, names seen from a file, local types, custom property wrappers, `lazy`
  and computed globals, extensions of aliased and nested types, module-qualified names (ADR-0029).
- Language: `Button("Save", action: save)` with a method, optional calls (`onTap?()`), local functions used
  before their declaration, `@autoclosure`, names such as `items(with:)`, subscripts in extensions, a variable
  named `copy`, labels and default values in enum cases, closures in conditions, private statics that stay in
  their file, a trailing closure after `try` or `await`.
- Integers of 64 unsigned bits are exact, and a seeded generator written in the preview gives the numbers it
  gives on an iPhone.
- A `Picker` or a `TabView` whose views come from a `ForEach` without `.tag` knows its selection: each view is
  tagged with the identity of its element (its position in a range), as on iOS. The value was empty and options
  could not be chosen.
- Columns of diagnostics after a regular expression literal with accents or emoji on the same line.
- An icon-only `Label` keeps its title for VoiceOver, the UI tree and `tap`.
- A view that contains itself no longer takes up to a minute when its inputs hold unknown values.
- A value that cannot be computed shows `…` instead of a diagnostic drawn as text.
- Overloads: a UIKit or Foundation value no longer picks a project's `init(_ hex: UInt32)` or another
  numeric overload; operators and implicit members of a project's extensions of `CGPoint` and `CGRect` are
  found; `Angle` arithmetic (`.degrees(x) / 8`, `-angle`).
- A `ShapeStyle` shortcut declared `where Self == Color` no longer applies to other styles, which made
  `Color(.assetSymbol)` loop when both had the same name.
- Large projects open faster (DuckDuckGo: 4.2 s to 2.7 s when measured for Stage 17).

### Known limitations
- Grey placeholders: `Map` with its markers, UIKit views, web content, media players, and the views of remote
  packages, whose sources are not read.
- Texts that Xcode generates from string catalogs (`Text(.app(.tags))` with a `.xcstrings` file) are drawn as
  "…".
- Markdown in a text is not interpreted: `Text("**bold**")` shows the asterisks, where iOS shows bold text (also
  italics, links and code). No diagnostic reports it.
- Serif, rounded and monospaced fonts are drawn with Inter; SF Symbols with open equivalents.
- Windows x86_64 only. The executable is not code-signed (SmartScreen may warn).

## [0.3.0] — 2026-12-19

First public release. It holds everything since 0.1.0, which was never published.

### Added
- Devices: iPhone 16e, 17 Pro, 17 Pro Max and Air next to the 16 Pro and the SE, all of them in
  landscape (`--landscape`, Ctrl+L, `set_environment {orientation}`).
- The iOS 26 look (Liquid Glass bars, floating tab bar, capsule controls, new metrics and colors) on
  the devices that ship with iOS 26; iOS 18 on the others. `--theme` and `set_environment {theme}`
  force either. `glassEffect` and the glass button styles are drawn as flat translucent paint.
- Dynamic Type: the twelve text sizes, scaled custom fonts and `@Environment(\.dynamicTypeSize)`.
- Right to left and ten locales (English, French, German, Spanish, Italian, Portuguese, Japanese,
  Arabic, Hebrew): mirrored layout and controls, localized numbers, currencies and dates, Noto Sans
  Arabic and Hebrew.
- Accessibility: labels, values, hints and traits in the UI tree, and an inspector in the window
  (Ctrl+I) and over MCP (`get_ui_tree {include: ["accessibility"]}`).
- Project resources (ADR-0025): asset catalogs (color and image sets with appearances; PNG, JPEG, SVG
  and PDF), generated asset symbols (`Color(.brand)`, `Image(.logo)`), `Bundle.module` /
  `Bundle.main` resources and the project's own fonts (`Font.custom`).
- Real projects (ADR-0026): the preview sees the SwiftPM or Xcode target of its file and the local
  targets it imports; reloads read only what changed.
- Layout: `Grid`, `ViewThatFits`, custom `Layout` types, `AnyLayout`, `GeometryReader` with
  coordinate spaces, `position`; `AsyncImage` shows its placeholder (nothing is downloaded).
- VS Code extension (`editors/vscode/`): open a preview from the editor, SwiftPeek's diagnostics in
  the Problems panel on save, the MCP server for the editor's agent, and agent setup.
- Claude Code plugin and agent skill (`plugins/swiftpeek/`), installable from this repository with
  `/plugin marketplace add`; guide in `docs/agents.md`.
- Generated reference pages: every MCP tool argument (`docs/tools.md`) and the supported modules,
  views and modifiers (`docs/compatibility.md`); a documentation site (`cargo xtask site`).
- Guides to add SF Symbols and devices, issue forms for both, and automated issue triage (ADR-0028).
- Several previews at once (ADR-0027): preview sessions (`s1`, `s2`…) with their own state,
  refs, generation and environment. `open_preview` returns `session` and takes `session` or
  `new_session: true`; every other tool takes `session` (default: the session opened last);
  new tools `list_sessions` and `close_session`. The window app shows one window per session
  (Ctrl+N opens the preview in a new window, Ctrl+W closes one, titles end with the session
  id); `swiftpeek <file>` reuses the window showing the file or opens a new one; a save
  reloads only the windows of the edited target, sharing one index refresh and one resource
  scan between windows of the same target.
- HIG checks on the rendered screen (`crates/lint`): touch targets under 44×44 pt, content
  under the Dynamic Island / status bar / home indicator, offscreen content, text contrast
  measured on the pixels (WCAG 2), truncated or clipped text, overlapping texts and hit
  areas. Over MCP they are `get_diagnostics` diagnostics of category `hig`, each with the
  element ref and the frame concerned; `swiftpeek render --hig` lists them and
  `--hig-overlay` draws them on the PNG.
- `get_diagnostics` filters: `category` accepts an array, new `code` (code or prefix) and
  `element` (ref) filters; results add `byCategory` counts.
- UI tree: `visibleFrame` (the part of the frame that is drawn, cut by clips, scroll views and
  the screen) and `offscreen: true`.
- Window: an optional HIG overlay (Ctrl+H, toolbar, menu) with the number of findings in the
  title; screenshots and copies never contain it.
- Differential conformance against real SwiftUI: an iOS Simulator harness
  (`conformance/`, `cargo xtask conformance prepare | run | compare`, macOS CI workflow)
  records the frames of the fixtures' identified views, the safe area, bars and text metrics,
  and a report lists where SwiftPeek's layout drifts. The references of six devices (iOS 18.6
  and 26.2) are committed in `fixtures/conformance/`.
- Gestures (ADR-0018): `DragGesture` (`onChanged`, `onEnded`, `updating` with
  `@GestureState`, minimum distance, velocities on the virtual clock), `LongPressGesture` and
  `onLongPressGesture` (`onPressingChanged`), `TapGesture` and `onTapGesture(count:)` /
  located taps, `simultaneousGesture` / `highPriorityGesture` against scroll views, and pull
  to `refreshable`. The window drags and long-presses (hold 0.5 s); agents get a `drag` tool
  and `tap {count, duration}`.
- Animations in their final state: `phaseAnimator` (first phase), `keyframeAnimator`
  (initial value), `matchedGeometryEffect`, and `scaleEffect` drawn about its anchor.
- Swift Charts, drawn statically: bar (stacked, grouped, horizontal, ranges), line, point,
  area, rule, rectangle and sector marks, series colors and legends, axis visibility, scale
  domains and `chartForegroundStyleScale`. `import Charts` is now partially supported.
- The conformance harness records SF Symbol metrics (sizes, insets, baselines — numbers only).
- Corpus screens 30–33: gesture board, animated settings, sales charts, async feed.

### Changed
- The executable may be up to 20 MiB (15 before, ADR-0023): more fonts, symbols and decoders.

### Fixed
- The large title of the navigation bar takes 52 pt on 3× iOS 18 devices (0.33 pt were missing), and
  the taller line UIKit gives a title in Arabic script: content below it was 5.5 to 6 pt too high.
- The release archive and `THIRD_PARTY_NOTICES.md` include the license of the Noto fonts.
- The `drag` tool's schema showed a garbled character in the description of `to`.
- A closure that reads a binding into a `@State` collection while that collection is mutated
  (`items.removeAll { $0.id == item.id }` in `ForEach($items)`) now sees the current value.
- `.easeInOut(duration:).delay(_:)` and other static methods that share a name with a static
  property (`Animation.easeInOut`) can be called.
- The Windows file watcher could miss a change made right after it started (it now returns
  once the first change request is armed).
- `ignoresSafeArea()` on a container now lays its content out in the extended frame: its
  children reach the screen edges, as in SwiftUI (only the container's frame grew before).

## [0.1.0] — 2026-12-13 (not published)

First version: preview SwiftUI screens on Windows and let AI agents drive them.

### The window
- `swiftpeek <file.swift>` opens a floating, always-on-top iPhone window (iPhone 16 Pro,
  iPhone SE 3rd gen; light / dark) that reloads on save and keeps `@State` across reloads by
  view identity; a broken save keeps the last good render with a banner.
- Tap, scroll, type (the IME composition window follows the caret), Return / Escape /
  arrows, navigation back, clipboard copy of the screen and paste into fields, drag & drop of
  a Swift file or a folder, zoom (Ctrl+wheel, Ctrl+= / Ctrl+− / Ctrl+0, which fits the screen
  when actual size would not), per-monitor DPI.

### Agents (MCP)
- `swiftpeek mcp`: an MCP stdio server driving the window (started on demand, shared between
  the person and several agents); `swiftpeek mcp --headless` runs the same tools without a
  window. Tools: `open_preview`, `screenshot` (light, dark or both, with the device frame),
  `get_ui_tree`, `tap`, `type_text`, `press_key`, `scroll`, `navigate_back`,
  `set_environment`, `get_diagnostics`, `reset_state`, `capabilities` (see `docs/mcp.md`).
- `swiftpeek setup claude|cursor|codex` adds the server to Claude Code, Cursor or Codex,
  showing a diff and never overwriting a different entry without `--force`; `--exe` and the
  Scoop `current` path keep the entry valid across upgrades.
- `swiftpeek doctor` checks the engine, the running app and every agent configuration.

### The engine
- Error-tolerant Swift parsing (tree-sitter-swift), a total interpreter for the Swift that UI
  code uses, SwiftUI's runtime (state, observation, environment, navigation, presentations,
  focus, virtual time) and layout, Inter text and 1 310 SF Symbol equivalents (Phosphor,
  Lucide), deterministic CPU rendering.
- Graceful degradation: `import UIKit` / `MapKit`, unknown views and modifiers, missing assets
  and runtime faults render as placeholders with structured diagnostics; nothing crashes.
- `Circle().trim(from:to:)` progress rings (with round caps and quarter-turn rotations).

### Quality
- 29 corpus screens, two acceptance scenarios (also checked live with Claude Code), golden
  images, UI-tree snapshots, MCP end-to-end tests, and fuzzing of the parser, the interpreter,
  the renderer and the agent configuration editor.
- Budgets enforced on release builds: a 15 MiB executable (14.0 MiB), first preview frame under
  300 ms, 0 % CPU when idle, under 50 MiB of RAM.

### Known limitations
- Windows x86_64 only (the engine builds on Linux and macOS; the window is Windows-only).
- The executable is not code-signed yet (SmartScreen may warn).
- See `docs/handoff/STAGE-09.md` for the known issues.

[0.4.2]: https://github.com/Michalogene/swiftpeek/releases/tag/v0.4.2
[0.4.1]: https://github.com/Michalogene/swiftpeek/releases/tag/v0.4.1
[0.4.0]: https://github.com/Michalogene/swiftpeek/releases/tag/v0.4.0
[0.3.0]: https://github.com/Michalogene/swiftpeek/releases/tag/v0.3.0
