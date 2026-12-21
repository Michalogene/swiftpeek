# Changelog

All notable changes to SwiftPeek are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added
- `cargo xtask real-code`: a survey of pinned open-source projects (`docs/real-code.md`).
- Data (ADR-0030): `Data`, `Codable` with `JSONDecoder` / `JSONEncoder` and XML property lists, exact
  `Decimal`, `Measurement` and units, `DateFormatter`, `NumberFormatter` and the other formatters,
  `NSLocalizedString`, `String.LocalizationValue`, `srand48` / `drand48`.
- Services that answer like an idle offline device: `Logger`, locks, `NotificationCenter`, `DispatchQueue`,
  `FileManager`, `UserDefaults`, `URLSession` (every request fails with "not connected to the internet").
- State (ADR-0031): SwiftData in memory (`@Model`, `@Query`, `ModelContainer`, `modelContext`, relationships,
  `#Predicate`), keys added to `EnvironmentValues` and `@Entry`, `StateObject(wrappedValue:)`, and Combine
  (subjects, `$published`, timers, operators, `onReceive`) on virtual time.
- Resources of the project are found by `Bundle.url(forResource:)` and can be decoded.
- Drawing (ADR-0032): `Path` and the `Shape`s of a project, stroke styles and `trim`, `rotationEffect`,
  `mask`, `blur`, `blendMode` and color filters, real angular gradients, `Canvas` (paths, text, images,
  symbols, layers and filters), `TimelineView`, `PhaseAnimator` and `KeyframeAnimator` on virtual time.
- Geometry: preferences and anchors (`onPreferenceChange`, `overlayPreferenceValue`, `proxy[anchor]`),
  named coordinate spaces, `visualEffect`, `ModifiedContent`, `layoutValue` in custom layouts,
  `contentMargins`, `backgroundStyle`, `AnyShapeStyle`, `ContainerRelativeShape`.
- Values from UIKit: `UIColor` (with `dynamicProvider`), `UIFont`, `UIImage` from assets, resources and
  symbols, `Color.resolve(in:)`, `AttributedString`, `UITraitCollection` and `UIContentSizeCategory`.
- Asset symbols of folders that provide a namespace (`ImageResource.Fountain.terracotta`), and
  `OpenURLAction { url in … }` handlers set with `.environment(\.openURL, …)`.

### Fixed
- Every live preview of the surveyed projects is found (previews in extensions, under `if #available`…).
- Language: `#if` in modifier chains, names seen from a file, local types, custom property wrappers, `lazy`
  and computed globals, extensions of aliased and nested types, module-qualified names (ADR-0029).
- Language: `Button("Save", action: save)` with a method, optional calls (`onTap?()`), local functions used
  before their declaration, `@autoclosure`, names such as `items(with:)`, subscripts in extensions, a variable
  named `copy`, labels and default values in enum cases.
- An icon-only `Label` keeps its title for VoiceOver, the UI tree and `tap`.
- A view that contains itself no longer takes up to a minute when its inputs hold unknown values.
- A value that cannot be computed shows `…` instead of a diagnostic drawn as text.
- Overloads: a UIKit or Foundation value no longer picks a project's `init(_ hex: UInt32)` or another
  numeric overload; operators and implicit members of a project's extensions of `CGPoint` and `CGRect` are
  found; `Angle` arithmetic (`.degrees(x) / 8`, `-angle`).
- A `ShapeStyle` shortcut declared `where Self == Color` no longer applies to other styles, which made
  `Color(.assetSymbol)` loop when both had the same name.
- Large projects open faster (DuckDuckGo: 4.2 s to 2.7 s when measured for Stage 17).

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

[0.3.0]: https://github.com/Michalogene/swiftpeek/releases/tag/v0.3.0
