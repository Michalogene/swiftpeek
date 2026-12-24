# Diagnostic codes

Diagnostics follow the shape of ARCHITECTURE §4.11 (`code`, `severity`, `category`, `message`,
`file`, `range`, `hint`). Codes are stable: tools and agents may match on them. This list grows
with each stage. Errors of the MCP tools themselves (`target.not-found`…) are listed in
`docs/mcp.md`.

## Syntax (`crates/syntax`)
| Code | Severity | Meaning |
|---|---|---|
| `syntax.unexpected` | error | Text the parser could not fit (an `ERROR` node). The message names the problem: "Expected a member name after `.`.", "Unclosed `(`: expected `)`.", or "Unexpected `…`." |
| `syntax.missing` | error | Something is missing (a zero-width `MISSING` node): "Expected `)`.", "Expected an expression after `+=`.", "Expected a name after `let`." |
| `syntax.too-deep` | error | Nesting deeper than `MAX_DEPTH` (192) levels; the deeper part becomes error nodes. Reported once per file. |
| `syntax.parser-unavailable` | error | The parser produced no tree (should never happen). |
| `syntax.unsupported` | warning | Valid Swift that SwiftPeek does not model (`#selector`, `#keyPath`, playground literals); the expression becomes an `Unsupported` node. |
| `syntax.directive` | warning | Unbalanced `#if` / `#elseif` / `#else` / `#endif`. |

## Files and imports (`crates/index`)
| Code | Severity | Category | Meaning |
|---|---|---|---|
| `import.unsupported` | warning | semantic | The module is not rendered (`AVKit`, `WebKit`, `StoreKit`, …). Its well-known symbols are stubbed (module stub registry, `crates/syntax/src/modules.rs`). |
| `import.partial` | info | semantic | Only a subset of the module is supported (`Combine`, `SwiftData`, `CoreData` in memory, `Charts`; the values and services of `UIKit`, `PhotosUI` and `MapKit`, not their views). |
| `import.unknown` | warning | semantic | Not a known module and not a local SwiftPM target; its symbols render as placeholders. |
| `decl.duplicate` | warning | semantic | A type is declared twice outside `#if`; the first declaration (by file key, then position) is used. |
| `app.multiple-main` | warning | semantic | More than one `@main` type; the first one is the entry point. |
| `file.encoding` | warning | syntax | The file is not valid UTF-8; invalid bytes were replaced. |
| `file.too-large` | warning | syntax | The file exceeds 4 MiB and is not indexed. |
| `file.unreadable` | warning | syntax | The file could not be read. |
| `project.manifest` | info | semantic | The preview's `Package.swift` or Xcode project was only partly understood (ADR-0026): no target is declared with literal `.target(name: …)` calls (every module of `Sources/` is indexed, SwiftPM's conventions), a target's path is outside the package root (ignored, as SwiftPM does), or an Xcode folder contains the project directory itself (confined to the project directory). |

## Evaluation (`crates/interp`)
Category `runtime`. A fault is reported once per code and place, with severity **error**; the
faulty expression becomes an opaque placeholder and evaluation continues around it (ADR-0007
§4). Warnings mark values that were replaced by a placeholder without stopping anything.
Placeholders absorb further member accesses, calls and operators silently (no cascade).

| Code | Severity | Meaning |
|---|---|---|
| `runtime.fault` | error | A Swift trap or uncaught error: integer overflow, division by zero, index out of range, force-unwrap of `nil`, failed `as!` cast, a `switch` with no matching case, `fatalError` / `precondition`, `try!` on a thrown error, an error thrown out of an entry point ("Uncaught error: …"). |
| `runtime.fuel` | error | The entry point (script, view body, closure called by the runtime) used more evaluation steps than `Limits::fuel` (2 000 000): an infinite or very long loop. |
| `runtime.recursion` | error | Call depth over `Limits::max_calls` (200) or evaluation nesting over `Limits::max_depth` (1 000); also a user view whose body contains the same view with the same inputs (it would never end): the inner one renders as a placeholder. |
| `runtime.limit` | error | A collection over `Limits::max_elements` (2²⁰) elements or a string over `Limits::max_string` (16 MiB). |
| `runtime.type-mismatch` | error / warning | An operation on values of the wrong kind (`"a" - 1`, calling a non-function, a pattern or cast that cannot apply, an argument the registry rejects). |
| `runtime.unknown-symbol` | warning | A name that is neither a local, a declaration of the project, a standard-library / Foundation name nor a registry type. |
| `runtime.stubbed` | warning / info | A symbol that an imported module does not provide here (`Map` from MapKit, `BarPlot` from Charts…, see the stub registry); a view renders as a placeholder, a type's values are inert and its calls do nothing (`AVPlayer`, `MKLocalSearch`) (warning). A modifier of such a module is ignored (info). |
| `runtime.unknown-member` | warning / error | A property, method or initializer that the value's type does not have (or that SwiftPeek does not implement yet), e.g. ``Value of type `Int` has no member `foo`.`` |
| `runtime.unknown-modifier` | warning | A view modifier that is not in the API registry; the view is kept without it. |
| `runtime.unsupported` | warning / error | Valid Swift that the interpreter does not evaluate yet: a regular expression construct that is not supported, some macros (`#{name}`), set operators, an environment value that is not modelled, a preview whose body was not found. |

## Rendering (`crates/runtime`)
Since Stage 7, rendering diagnostics carry the file and range of the call that built the view
(`NativeValue::site`); over MCP they also name the element (`e12`) built there.
| Code | Severity | Category | Meaning |
|---|---|---|---|
| `view.unsupported` | info | layout | A SwiftUI view SwiftPeek does not draw yet; it renders as a placeholder that keeps its modifiers. |
| `view.unsupported-modifier` | info | layout | A view modifier with no visual effect in SwiftPeek yet; the view is drawn without it. |
| `view.unsupported-gesture` | info | runtime | A gesture SwiftPeek cannot run (handlers on a composed gesture, a value that is not a gesture); the view is drawn without it (ADR-0018). |
| `view.unsupported-chart-content` | info | runtime | `Chart` content that is not a mark SwiftPeek draws (a view, a vectorized plot); it is skipped and the other marks are drawn. |
| `view.unsupported-style` | info | layout | A style (button style, shape style, mask…) that is not modelled; a default is used. |
| `view.approximated` | info | layout | Drawn with an approximation (angular gradients, blend modes…). |
| `view.not-a-view` | warning | layout | A value that is not a view in view position (a number, a string…); it renders as a placeholder. |
| `view.too-large` | warning | layout | The view tree is deeper than 96 levels or larger than 50 000 nodes; the rest is not rendered. |
| `view.too-many-rows` | info | layout | A `ForEach` / `List` with more than 500 rows; only the first 500 are rendered. |
| `view.async-image` | info | asset | `AsyncImage` never loads from the network (rendering is offline and deterministic): it shows its `placeholder`, its content closure called with `AsyncImagePhase.empty`, or a gray fill. Reported once per screen. |
| `asset.missing` | warning | asset | An image or color asset that is not in the asset catalogs (`*.imageset`, `*.colorset`) nor a loose image (`name.png`, `name@2x.jpg`) of the preview's target and the local targets it depends on (ADR-0026); the image renders as a placeholder, the color gray. |
| `asset.unsupported` | warning | asset | An image asset that exists but cannot be drawn: HEIC or another format SwiftPeek does not decode, a JPEG this decoder refuses (larger than 8 192 pixels, broken), or an unreadable file (ADR-0025, ADR-0026); it renders as a placeholder. |
| `asset.approximated` | info | asset | An SVG or PDF image drawn without some of its features (clip paths, masks, filters, dashes, text, embedded images, shadings…). |
| `font.missing` | warning | asset | `Font.custom` names a font the project does not ship (`.ttf` / `.otf` / `.ttc` files of the project); Inter stands in. |
| `font.substituted` | info | asset | `Font.custom` names a font family that ships with iOS (Avenir, Helvetica Neue, Georgia…) and cannot be bundled; Inter stands in. |
| `font.missing-glyph` | warning | asset | Characters that no available font has; they are drawn as a "no glyph" box. The message names them, and the place is the first view that shows them. Emoji, Chinese, Japanese and Korean use the fonts of Windows (ADR-0036): this appears for scripts that are not covered, and for all of them with `SWIFTPEEK_SYSTEM_FONTS=0` or outside Windows. |
| `symbol.unmapped` | info | asset | An SF Symbol with no open-source equivalent in the mapping and no related mapped name; a neutral glyph is drawn (mapped names: `docs/symbols.md`). |
| `symbol.approximated` | info | asset | An SF Symbol that is not mapped itself, drawn with the closest mapped name (`.fill` dropped or a shorter dotted prefix, e.g. `bell.badge.waveform` → `bell.badge`). |
| `runtime.missing-environment-object` | warning | runtime | A view reads an `@EnvironmentObject` / `@Environment(Model.self)` that no ancestor provides with `.environmentObject(_:)` / `.environment(_:)`; the property stays a placeholder. |
| `navigation.no-destination` | warning | runtime | A value was pushed on a `NavigationStack` (`NavigationLink(value:)`, the `path` binding) but no `navigationDestination(for:)` of the stack matches its type; the screen shows a placeholder. |

## HIG checks (`crates/lint`, category `hig`)
Computed on demand by `get_diagnostics` (and `swiftpeek render --hig`) on the settled screen:
its frames, visible frames and pixels (ADR-0015). Only the top layer is checked (the open
sheet, alert or menu, else the screen); system chrome (bars, tab bar, alerts, menus) and the
parts of system controls (toggles, steppers, sliders, pickers, segmented controls) follow
Apple's metrics and are left out. Each diagnostic names the `element` and the `frame`
concerned; at most 25 per code.

| Code | Severity | Meaning |
|---|---|---|
| `hig.touch-target` | warning | A tappable view (button, link, `onTapGesture`…) whose hit area is under 44×44 pt. In a list, the row is the hit area. Buttons with a system style (`.bordered`, `.borderedProminent`), text fields and disabled controls are not checked. |
| `hig.safe-area` | warning | Text, a symbol, a field or a tappable view drawn under the Dynamic Island, the status bar or the home indicator. Content of a scroll view that is scrolled, and scroll content passing under the home indicator, are expected. |
| `hig.offscreen` | warning | Content that extends past an edge of the screen along an axis no enclosing scroll view scrolls (it can never be seen). Content cut by its own `.clipped()` is not offscreen. |
| `hig.contrast` | warning / info | WCAG 2 contrast ratio of a text against the pixels drawn behind it (the screen rasterized without glyphs, 10th percentile of the samples under the text). Under 3:1: warning. Under 4.5:1 for text smaller than 18 pt (14 pt bold): info, except for Apple's label and tint colors, which sit there by design. Disabled controls and field text are not checked. |
| `hig.text-truncated` | warning / info | A text drawn with "…": info when its `.lineLimit` asks for it or a bar shortens it, warning when its frame is too short. Also a text cut by a clip (`.clipped()`, `clipShape`): warning. |
| `hig.overlap` | warning | A text drawn over another text (the same string twice, an echo effect, is not reported), or two tappable views whose hit areas overlap (taps there go to the one on top). |

## Last good render (`crates/engine`)
When a file that is already previewed is reopened with syntax errors, the engine keeps the
previous session and its last good render: the result says `stale: true`, and the syntax
diagnostics of the new text are reported with the rest. A clean edit replaces the session.
