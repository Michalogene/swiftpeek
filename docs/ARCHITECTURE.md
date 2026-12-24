# SwiftPeek — Architecture

> Status: **accepted** (Stage 0, spikes settled in Stage 1). The Stage 1 decisions are recorded
> in ADR-0002 (tree-sitter-swift), ADR-0003 (parley), ADR-0004 (vello_cpu, scalar SIMD level)
> and ADR-0005 (size baseline: `swiftpeek.exe` 4.37 MiB, chosen stack 7.58 MiB).

SwiftPeek is a native Windows preview engine for SwiftUI/iOS screens: a floating, always-on-top
iPhone window with hot reload, plus a built-in MCP server so AI agents (Claude Code, Cursor,
Codex) can see, inspect and drive the UI. No Mac, no WSL2, no cloud, no Swift toolchain.

---

## 1. Non-negotiables and budgets

| Property | Budget (v0.1) | How it is enforced |
|---|---|---|
| Distribution | One portable `swiftpeek.exe`, no installer, no runtime deps (static CRT) | release CI |
| Binary size | ≤ 20 MiB (15 MB until v0.2, ADR-0023) | `cargo xtask budgets` / `size-report` in CI, fails above budget |
| Cold start → first pixel | < 300 ms (hard limit 1 s) | `cargo xtask budgets` (first preview frame from `SWIFTPEEK_TIMING`): 300 ms on the reference machine before a release, 1 s on CI runners (ADR-0014) |
| Save → updated pixels | < 50 ms p95 for a 300-line screen | criterion bench |
| Large project (480 files in scope, 450 catalog sets) | cold `open_preview` ≤ 1 500 ms; reload after an edit ≤ 150 ms p95 | `cargo xtask bench-project --budget` in release (ADR-0026) |
| Idle CPU | 0 % (event-driven, no render loop) | `cargo xtask budgets`: CPU time of the idle app over 10 s (CI + release) |
| RAM, typical screen | < 50 MB working set | `cargo xtask budgets` (CI + release) |
| Crashes on real SwiftUI code | **0** — the pipeline is total | fuzzing + corpus, panic = bug |
| Determinism | Same inputs ⇒ identical PNG bytes and UI-tree JSON | golden tests on Windows + Linux |

---

## 2. Key decision: interpret, don't compile (ADR-0001)

| Option | Verdict |
|---|---|
| Swift toolchain for Windows + a SwiftUI re-implementation (OpenSwiftUI/Tokamak style) | ❌ multi-GB toolchain + Visual Studio, seconds-long builds, and one unsupported API = compile error = no preview at all. Breaks zero-friction and graceful degradation. |
| Remote Mac / cloud simulator | ❌ excluded by the vision (cost, latency, privacy). |
| Transpile to HTML and render in WebView2 | ❌ heavy runtime (100 MB+ RAM), CSS layout ≠ SwiftUI layout; still needs a Swift front-end. |
| **Native engine in Rust**: error-tolerant Swift parser → interpreter for the Swift subset UI code uses → re-implementation of SwiftUI runtime semantics and layout protocol → deterministic CPU rasterizer | ✅ chosen |

Why it works: SwiftUI screens written by humans or agents use a small, regular slice of Swift
(structs, properties, closures, result builders, a few stdlib collections, Foundation formatting).
Anything outside that slice becomes an **`Opaque` value** that renders as a clean placeholder
and emits a diagnostic — instead of failing the whole preview like a compiler would.

Why Rust: single static binary without GC/runtime; memory safety and exhaustive `match` help
the "never crash" rule; the ecosystem has exactly what we need (tree-sitter, parley/swash,
tiny-skia/vello_cpu, windows-sys); the engine is platform-independent, so it is tested on Linux
CI and can be compared against real SwiftUI on macOS CI.

---

## 3. Process model

```
 Claude Code / Cursor / Codex
          │ stdio · JSON-RPC (MCP)
          ▼
 swiftpeek.exe mcp            named pipe (per-user ACL)      swiftpeek.exe  (app instance)
 thin bridge, no GUI,   ─────────────────────────────────►   ├─ UI thread: one floating iPhone window per session
 stdout = protocol only                                       ├─ Engine actor: sessions, interpreter,
          │                                                   │   layout, raster (single command queue)
          └─ --headless: engine in-process, no window         └─ Watchers (one per project root): changes → reloads
```

One binary, several roles:

| Command | Role |
|---|---|
| `swiftpeek [file.swift]` | Open (or focus) the floating window showing the file (a new window for a new file). Single instance per user. |
| `swiftpeek mcp` | MCP stdio bridge. Connects to the running app, auto-launches it if needed. |
| `swiftpeek mcp --headless` | Same tools, engine in-process, no window (CI, remote agents). |
| `swiftpeek render <file> [--preview N] [--device D] [--appearance dark] -o out.png [--tree out.json]` | One-shot render, used by CI and golden tests. |
| `swiftpeek setup <claude\|cursor\|codex>` | Idempotent MCP configuration for each agent (shows the diff, never overwrites silently). |
| `swiftpeek doctor` | Environment and configuration checks. |

Why a bridge instead of a window inside the MCP process: the window survives agent restarts;
several agents and the human share the same previews; stdout can never be polluted by GUI
code; a stuck GUI cannot block the protocol.

**Sessions (Stage 14c, ADR-0027)**: the engine holds several preview sessions (`s1`, `s2`…),
each with its own preview, state, refs, `generation` and environment; tools take `session?`
(default: the session opened last) and the app shows one window per session. Sessions of
the same target share the index and resources of their scope.

**Determinism and "no screenshot before the frame is ready"**: the engine is an actor. Every
command (window input, file watcher, MCP) goes through one queue and returns only after
*settle*: parse → evaluate → layout → paint complete, and the **virtual clock** advanced past
pending animations. Each settled state carries a monotonically increasing `generation` number
returned to every client. A screenshot is always of a settled generation.

---

## 4. Pipeline

```
.swift files
  → syntax      tree-sitter-swift (incremental, error-tolerant) → own typed AST with spans
  → index       declarations across the project, previews, imports, module stubs
  → interpreter Swift subset, dynamic values + contextual typing via the API registry, fuel limits
  → runtime     SwiftUI semantics: identity, state, observation, environment, navigation
  → layout      SwiftUI propose/respond protocol
  → display list + semantic tree (inspection, hit-testing, accessibility)
  → raster      CPU, deterministic → window / PNG
  → lint        HIG checks on semantic tree + display list → diagnostics
```

### 4.1 Syntax (`crates/syntax`)
- Pinned **tree-sitter-swift** grammar (MIT) through the `tree-sitter` crate: error recovery for
  free. Edits reparse the whole file (< 1 ms per screen): tree-sitter's incremental reparse can
  give a history-dependent tree with this grammar, which would break determinism (ADR-0006). ADR-0002: 100 % of the valid fixtures and of 22 recent-syntax
  snippets parse without `ERROR`/`MISSING` nodes, ≈ 1 ms per screen; no fallback parser needed.
  The grammar is vendored into the repository only if it ever needs a patch.
- Lowering into our own AST (Rust enums, every node has a `Span`). `ERROR`/`MISSING` nodes become
  `Expr::Error` / `Stmt::Error` / `Decl::Error`: a half-typed file still yields its healthy parts.
  Nesting is capped at `MAX_DEPTH` (192) levels with a `syntax.too-deep` diagnostic; front-end
  threads run with a 16 MiB stack (ADR-0006).
- **Last-good-render policy**: if a syntax error breaks the active preview, the window keeps the
  last good frame with a non-modal banner; MCP responses carry `stale: true` + diagnostics.

### 4.2 Index (`crates/index`)
- Scope (Stage 14b, ADR-0026): `Scope::detect` finds the file's target in the nearest
  `Package.swift` (read over the typed AST, never run) or `*.xcodeproj` (own old-style plist
  reader: build phases, synchronized folders, target and local package dependencies); the
  scope is that target plus the local targets it imports, rooted at their common ancestor.
  Without a target (or with an explicit `root`) the scope is a folder: the nearest
  `Package.swift`, `*.xcodeproj` or `.git`, else the file's directory. The scope's `.swift`
  files are indexed (cached by mtime + content hash read from directory listings, parsed in
  parallel; hidden, build and bundle directories skipped). Unsaved buffers override the disk
  (`ProjectIndex::set_file`).
- Discovers `#Preview { }`, `#Preview("Name", traits: …) { }` (several per file), legacy
  `PreviewProvider`, and `@main struct …: App`. Without previews, a target view can be named.
- Imports: `SwiftUI`, `Foundation`, `Observation` are supported; `Combine`, `SwiftData` and
  `CoreData` (in memory, ADR-0031 and ADR-0033) and `Charts` (static charts, ADR-0018) are partial (`import.partial` info).
  The values screens take from `UIKit` (`UIColor`, `UIFont`, `UIImage`, `UITraitCollection`) and
  `AttributedString` live in the interpreter prelude (ADR-0032), with the services screens call
  (`UIApplication`, `UIDevice`, haptics) and the photo picker (ADR-0033): `UIKit` and `PhotosUI` are
  partial modules, and UIKit views are not drawn. `WidgetKit` is partial too: a widget is drawn in
  the size of its family (ADR-0034). `MapKit` gives its values (coordinates, regions), not the map.
  `AVKit`, … produce an `import.unsupported` warning, and a **module
  stub registry** maps their well-known symbols (`Map`, `Marker`, `UIImage`,
  `VideoPlayer`, `BarPlot`, …) to stubs with meaningful placeholders instead of
  "unknown identifier".

### 4.3 Interpreter (`crates/interp`)
- Tree-walking interpreter over the typed AST, names resolved at run time through scopes
  (ADR-0007; a slot pass can come later if profiling asks for it). Dynamic value model:
  `Int | Double | Bool | String | Array | Dictionary | Set | Tuple | Range | Struct |
  Class(shared ref) | Enum | Closure | KeyPath | Binding | Native (registry value: views,
  colors, fonts…) | Date | UUID | Opaque{reason, span}`; optionals are flattened (`nil` or the
  value itself).
- Swift semantics UI code relies on: value vs reference semantics (copy-on-write), `inout`,
  closures and captures, computed properties and observers, `static`, protocol extensions with
  default implementations, enums with associated values, `switch` pattern matching, optionals
  (`?.`, `if let`, `guard let`, `??`), string interpolation, ranges, the usual collection API
  (`map`, `filter`, `reduce`, `sorted`, `first(where:)`, `enumerated`, `indices`, `contains`…),
  synthesized `Identifiable`/`Hashable`/`Equatable`, `async`/`await` and `.task` driven by the
  virtual clock (`Task.sleep` advances virtual time).
- **Contextual typing without a full type checker**: the SwiftUI/Foundation surface is described
  in a declarative **API registry** (`crates/api`, written as a Swift interface file parsed by
  our own front-end — ADR-0007): for each initializer and modifier, argument
  labels, parameter kinds (`Color`, `Font`, `Alignment`, `Edge.Set`, `ShapeStyle`, …) and defaults.
  Implicit member expressions (`.blue`, `.headline`, `.leading`) resolve against the expected kind
  at the call site; overloads are picked by labels + arity + trailing closures. The registry also
  generates `docs/compatibility.md` and the MCP `capabilities` answer.
- **Totality**: every operation yields `Result<Value, Fault>`. Faults (unknown symbol, type
  mismatch, index out of range, force-unwrap of `nil`, `fatalError`) become `Opaque` values or a
  placeholder for the *smallest enclosing view*, plus a diagnostic. Execution **fuel** per body
  evaluation and a recursion limit turn infinite loops into placeholders, not hangs. `catch_unwind`
  at the actor boundary is the last line of defence; any panic is a bug and, in debug builds, the
  input is saved as a regression fixture.
- **Determinism**: `Date()` is a fixed preview date, `UUID()` a seeded sequence, `.random` a seeded
  PRNG, locale `en_US` and time zone UTC by default (all configurable through `set_environment`).

### 4.4 SwiftUI runtime (`crates/runtime`)
- Views are cheap descriptions; the runtime keeps a persistent **view graph** keyed by structural
  identity (builder position path + type + explicit `.id` / `ForEach` ids). It owns `@State`,
  `@StateObject`, focus, scroll offsets and text-editing state. State survives hot reload when
  identity and type still match (`reset_state` clears it).
- **Observation**: reads of `@State`, `@Observable` properties and `@Published` values during
  `body` are recorded; writes invalidate dependents; only dirty subtrees re-evaluate.
  Supported: `@State`, `@Binding` (`$x`, `Binding(get:set:)`, `.constant`), `@Observable` +
  `@Bindable` + `@Environment(Model.self)`, `ObservableObject`/`@Published`/`@StateObject`/
  `@ObservedObject`/`@EnvironmentObject`, `@Environment(\.colorScheme | \.dismiss | …)`,
  `@AppStorage` (in-memory per session), `@FocusState`.
- **Modifiers are data** in the registry with a role: layout (`padding`, `frame`, `offset`,
  `fixedSize`, `layoutPriority`…), drawing (`foregroundStyle`, `background`, `overlay`,
  `clipShape`, `shadow`, `opacity`…), environment (`font`, `tint`, `disabled`…), semantics
  (`accessibility*`, `navigationTitle`, `toolbar`…), preferences. Unknown modifier ⇒ passthrough
  + warning; the view still renders.
- **Navigation & presentation** are explicit state machines: `NavigationStack` (path,
  `navigationDestination(for:)`, value and destination links, back button with previous title),
  `TabView` (classic and iOS 18 `Tab`), `sheet`/`fullScreenCover`/`alert`/`confirmationDialog`
  (`popover` adapts to a sheet on iPhone), `toolbar` placements, `searchable`.
- **System chrome as a theme**: navigation bar, large titles, tab bar, inset-grouped lists and
  control styles live in a theme module — `ios18` and `ios26` (Liquid Glass, chosen by the
  device's iOS version, ADR-0022) — so the visual generation can evolve without touching
  layout or semantics.
- **Status (Stage 4, ADR-0008)**: the headless pipeline is in place. `Session` (open / render
  / tap / hit_test) builds a resolved `ViewTree` from interpreter values (environment resolved
  while building, layout/drawing modifiers as wrapper nodes, `@State` kept by identity path),
  lays it out, paints a display list and rasterizes it; `swiftpeek render` drives it. Observation
  and partial re-evaluation, navigation state machines and presentation are later stages.
- **Status (Stage 5, ADR-0009)**: the `ios18` theme (`theme.rs`) holds list, button, control and
  bar metrics. Controls (`controls.rs`: pickers in all iOS styles, slider, stepper, progress
  views, gauges, date / color pickers, links, menus, custom `ButtonStyle` via `makeBody`…),
  lists (`list.rs`: inset-grouped, grouped and plain styles, separators, badges, row options)
  and static system bars (`bars.rs`: inline / large titles, toolbar placements, `searchable`,
  bottom toolbar, tab bar for `Tab` and `.tabItem`, page-style `TabView`) are drawn; scroll
  offsets are session state (`Session::scroll`). Their behaviour (navigation, tab switching,
  editing) is Stage 6.
- **Status (Stage 6, ADR-0010)**: interactive nodes register actions (with the scope that
  `dismiss()` applies to) while the tree is built; hit testing walks the tree (clips, hidden
  and opaque views); the session keeps navigation stacks, tab selections, focus and carets,
  open menus, appearance and `onChange` state, scroll momentum and `@AppStorage`.
  `NavigationStack` builds every pushed screen (state kept while covered, fresh when pushed
  again) and shows the top one with a back button; tabs switch on tap; sheets, covers,
  alerts, confirmation dialogs and menus are layers above the screen; text fields edit with a
  caret and `@FocusState`. Effects (`onAppear`, `task`, `onChange`, `onDisappear`, jobs) run
  after each build on a virtual clock (`Session::advance` / `settle`); push and sheet
  transitions are optional. Partial re-evaluation is still not done (full rebuild per render).
- **Status (Stage 14a, ADR-0025)**: `Assets::scan` reads the project's asset catalogs (color
  sets resolved per scheme like the system colors; PNG, SVG and PDF image sets with
  appearances, scales, namespaces and template rendering) and fonts; the interpreter resolves
  the generated asset symbols (`Color(.brand)`, `Image(.logo)`, `.foregroundStyle(.brand)`).
- **Status (Stage 14b, ADR-0026)**: `Assets::for_scope` reads the resources of the preview's
  scope only (the target's locations first, then its dependencies'): catalogs, loose PNG / JPEG
  images by name (`banner@2x.png` → `Image("banner")`), bundle resource files for
  `Bundle.main` / `Bundle.module` `url(forResource:withExtension:)` (fixed
  `/SwiftPeek/Preview.app` paths) and fonts. JPEG is decoded (`zune-jpeg`, scalar paths only);
  HEIC is reported (`asset.unsupported`). A rescan reuses unchanged catalog sets, fonts and
  decoded images (stamps from directory listings).

- **Status (Stage 19a, ADR-0032)**: shapes of the project and `Path` are outlined once their view
  has a frame; drawing effects (rotation, blur, color filters, blend modes, masks) wrap the view
  without moving it; `Canvas` logs drawing commands that become display-list items;
  `GeometryReader`, `visualEffect`, preferences and anchors are resolved in at most 8 layout
  rounds; `TimelineView` and the animators read the virtual clock.
- **Status (Stage 20a, ADR-0034)**: a `PreviewProvider` has one screen per view it returns
  (`screens.rs`); widgets are drawn at the size of their family (`widget.rs`); a chart is planned
  (`chart_plan.rs`: scales, ticks, labels, room for annotations) then drawn (`chart.rs`); shapes
  combine (`boolean.rs`); `MeshGradient` is a picture (`mesh.rs`).

### 4.5 Layout (`crates/layout`)
- Faithful re-implementation of SwiftUI's two-phase protocol: a parent proposes a
  `ProposedViewSize` (each axis `nil | finite | ∞`), the child answers a size, the parent places.
- Same algorithms as SwiftUI: stacks distribute space by flexibility (least flexible first,
  `layoutPriority` groups), platform default spacing, `Spacer(minLength:)`, `frame` (fixed and
  flexible, alignment), `fixedSize`, alignment guides, `ZStack`, `overlay`/`background` sized by
  their base, scroll views proposing `nil` on the scroll axis, safe-area propagation and
  `ignoresSafeArea`, keyboard avoidance. Later: `GeometryReader`, `ViewThatFits`, `Grid`,
  lazy grids, custom `Layout`.
- Pixel rounding at `1/scale` like SwiftUI. Property tests guard invariants (no NaN, no negative
  sizes); differential tests against real SwiftUI guard fidelity (§6).
- **Status (Stage 4)**: stacks (with the "finite flexibility before spacers" refinement of
  ADR-0008), `Spacer`, `Divider`, padding, fixed and flexible frames, `fixedSize`,
  background/overlay, offset, aspect ratio, `ZStack`, scroll (proposes `nil`), `GeometryReader`
  (second pass), baselines, `layoutPriority`, safe areas and `ignoresSafeArea` are implemented.
  Stage 5 adds lazy grids (`Kind::Grid`: fixed, flexible and adaptive tracks) and scroll offsets
  clamped to the content (ADR-0009).
- **Status (Stage 20a, ADR-0034)**: a stack or a flexible frame that is offered no length across
  offers its own to its children (a line beside a text is as high as the row, in a scroll view too).

### 4.6 Text & fonts (`crates/text`)
- Shaping, bidi and line breaking with `parley` (HarfRust shaping, no system font backends;
  ADR-0003: ~1.6× faster than `cosmic-text` on a screen of text and the only one exposing
  variation axes such as Inter's `opsz` per span).
- Bundled OFL fonts, subset (Latin, Latin-Ext, Greek, Cyrillic), compressed, decoded lazily:
  **Inter 4** (variable `wght` + `opsz`, closest free match for SF Pro Text/Display),
  **Source Serif 4** (`.serif`), **JetBrains Mono** (`.monospaced`), **Nunito** (`.rounded`).
- Emoji, Chinese, Japanese, Korean and rare symbols come from the fonts installed with Windows (ADR-0036). The engine
  asks for a font through the `FallbackFonts` trait when a text needs it; `shell-win` maps its file. Their picture
  depends on the version of Windows; `SWIFTPEEK_SYSTEM_FONTS=0` turns them off, and tests use `fixtures/fonts`.
  A character that no font has is drawn as Inter's "no glyph" box and reported (`font.missing-glyph`).
- iOS Dynamic Type table (size, weight, leading, tracking per text style and size category) as data.
- SF Pro is **never** bundled (Apple license). Users who own it may opt in with `--font-dir`.
- **Status (Stage 4)**: Inter 4.1 variable is bundled uncompressed (880 KB, embedded); the other
  faces and subsetting/compression come later; `.rounded`/`.serif`/`.monospaced`
  fall back to Inter.
- **Status (Stage 13a, ADR-0020)**: the Dynamic Type table covers the twelve sizes
  (`DynamicTypeSize`, `style_spec_at`, `scaled_value`); custom fonts scale relative to a text
  style unless `fixedSize`; bars keep the default size.
- **Status (Stage 13c, ADR-0022)**: two themes, `IOS18` and `IOS26` (Liquid Glass), chosen
  by the device's iOS major (`DeviceProfile.ios`) or forced (`RenderOptions.ios`,
  `set_environment {theme}`, `--theme`); glass is a flat translucent fill with a rim and a
  shadow (`glass.rs`); iOS 26 colors come from `system_color_for`.
- **Status (Stage 14a, ADR-0025)**: project fonts (`.ttf` / `.otf` / `.ttc` outside asset
  catalogs) are read with `read-fonts` into a `FontTable` and registered in the text system;
  `Font.custom` resolves by PostScript, full or family name to a `FaceId` on `FontSpec`, shaped
  with the face's own `hhea` metrics and no SF calibration (no tracking table, no
  `inter_tracking`); the bundled faces are the glyph fallback.

### 4.7 SF Symbols equivalents (`crates/symbols`)
- Apple's SF Symbols cannot be redistributed. We ship a **mapping table** from SF Symbol names
  (`heart.fill`, `chevron.right`, `person.crop.circle`, …) to glyphs from permissive icon sets:
  **Phosphor** (MIT — regular/bold/fill weights map well to `.fill` and `fontWeight`) and
  **Lucide** (ISC) as a complement. Glyphs are compiled to path data at build time.
- Target: the ~400 most used names in v0.1, 1,000+ later, coverage report generated in CI.
  Unmapped name ⇒ neutral glyph + `symbol.unmapped` diagnostic.
- Honors font size/weight, `imageScale`, `foregroundStyle`, approximations of
  `symbolRenderingMode`.
- **Status (Stage 5, ADR-0009)**: 1 310 names (622 listed in `crates/symbols/mapping.txt`, the
  rest derived `.fill` / `.circle` / `.square` / `.slash` variants), compiled by
  `cargo xtask symbols` with kurbo into `crates/symbols/data/symbols.bin` (quantised outlines,
  filled nonzero at runtime: no stroke expansion or trigonometry on the drawing path); the
  coverage report is `docs/symbols.md`. Unmapped names fall back to the closest mapped prefix
  (`symbol.approximated`) or the neutral glyph (`symbol.unmapped`).

### 4.8 Rendering (`crates/render`)
- Display list: rects, continuous-corner rounded rects ("squircles"), paths, text runs, images,
  gradients, shadows, blur/materials, clips, opacity groups.
- **CPU rasterizer** — `vello_cpu` with the SIMD level pinned to the scalar `Level::fallback()`
  (ADR-0004: 7.9 ms median for a full 1206 × 2622 frame vs 25 ms for `tiny-skia`; the detected
  AVX2 level differs from SSE2/scalar by one pixel, so the level is pinned for byte-identical
  output across machines); frames are rendered only when something changed.
- Screenshots are rendered offscreen at the device's native scale (@3x/@2x), independent of the
  monitor DPI, with or without device frame; PNG via the `png` crate.
- **Cross-platform pixels (Stage 4, ADR-0008)**: no libm transcendental on the drawing path —
  ellipses and corners are explicit Béziers, closed-shape strokes are even-odd rings, shadows use
  our own closed-form Gaussian. Arcs (gauge rings, Stage 5) use the polynomial
  `swiftpeek_render::sin_cos_turns`, never `f32::sin`.
- **Vector assets (Stage 14a, ADR-0025)**: `crates/vector` reads SVG files and the first page
  of PDF files (own total readers, polynomial trigonometry) into fills and strokes; the runtime
  scales them to the image frame, flattens strokes to lines and fills with `Shape::Path` or
  `Shape::EvenOdd`.
- **JPEG (Stage 14b, ADR-0026)**: `decode_jpeg` uses `zune-jpeg` without its SIMD features and
  with its unsafe paths off (integer IDCT: identical pixels on every machine; pinned by a
  pixel-hash test on Windows and Linux).

### 4.9 Windows shell (`crates/shell-win`) — the only crate allowed `unsafe`
- Raw Win32 through `windows-sys` (no GUI framework): per-monitor-v2 DPI awareness, layered
  window (`UpdateLayeredWindow`, per-pixel alpha) → a floating device silhouette with rounded
  corners and soft shadow, always-on-top toggle, drag by the bezel, zoom steps.
- A slim toolbar appears on hover: preview picker, device, light/dark, reset state, pin, copy
  screenshot. `hud.rs` draws the name of the button under the mouse, the confirmation of a copy and
  the touch disc over the window's pixels; they are never part of a screenshot (ADR-0012 §9).
- Input mapping: click = tap, drag = scroll/pan with momentum, wheel = scroll, keyboard → focused
  `TextField` (WM_CHAR + IME composition, selection, clipboard), `Esc` = back/dismiss.
- File watching via `ReadDirectoryChangesW` (own small wrapper, no `notify` crate), ~25 ms
  debounce, atomic-save patterns of common editors handled.
- `fonts.rs` maps the fonts of Windows (read only, on demand, once per process) for the text engine (ADR-0036).
- Idle = blocked in `GetMessage`; the only timer takes a short message away, once.
- Single instance: named mutex + named pipe `\\.\pipe\swiftpeek-<user SID>` restricted to the
  current user.
- **Status (Stage 8a, ADR-0012)**: window, toolbar, input, clipboard, drag-and-drop, watcher,
  single instance, pipe server and the `swiftpeek mcp` bridge are implemented; the window is a
  second client of the engine actor (`EngineHandle::post` / `run`, `Engine::view` / `input`).
  Hot reload keeps `@State` / `@AppStorage` by view identity when the property's initial value
  is unchanged (`Interp::port_value`). The device frame is drawn by `runtime::bezel`. Momentum
  and animations are applied instantly in the window; the IME composition window is not
  positioned yet. Stage 8b (ADR-0013): `setup` / `doctor`, `SWIFTPEEK_TIMING=1` startup
  milestones, budgets measured on a release build, manual checklist in `docs/manual-checklist.md`.
  Stage 14c (ADR-0027): one window per engine session, created and closed by a message-only
  controller window when the sessions change; input, menus and frames are routed per window;
  one watcher per outermost project root, and a save reloads only the sessions whose scope
  covers the changed path (`Engine::reload_changed`). Ctrl+N opens the preview in a new
  window, Ctrl+W closes one; closing the last window quits the app.

### 4.10 MCP server (`crates/mcp`)
- MCP over stdio, protocol revision negotiated at `initialize` (latest stable at implementation
  time, backward compatible with `2025-06-18`). Implemented as a small synchronous JSON-RPC layer
  over `serde_json` (no async runtime); validated with the official MCP Inspector and our own
  conformance tests. *(Re-evaluate the official `rmcp` SDK in Stage 7.)*
- Tools — deliberately few, each returning `structuredContent` + a short text summary; actions
  settle before returning:

| Tool | Arguments | Returns |
|---|---|---|
| `open_preview` | `path`, `preview?`, `view?` | previews in file, active preview, diagnostics summary, `generation` |
| `screenshot` | `appearance?: current\|light\|dark\|both`, `frame?`, `scale?` | PNG image(s) |
| `get_ui_tree` | `root?`, `depth?`, `include?: [state, frames, hidden]` | semantic tree: refs, role, label, text, value, frame (pt), traits, enabled; navigation stack; presentations |
| `tap` | `target`, `count?`, `duration?` | UI diff, diagnostics delta, `generation` |
| `type_text` | `target?`, `text`, `replace?`, `submit?` | idem |
| `scroll` | `target?`, `direction` + `amount` or `to` | idem |
| `drag` | `from`, `to` or `by`, `steps?`, `hold?` | idem (drag gestures, scrolling, `refreshable`; ADR-0018; `hold` lifts a draggable view, ADR-0033) |
| `navigate_back` | — | pops the stack or dismisses the top presentation |
| `set_environment` | `device?`, `appearance?`, `orientation?`, `dynamic_type?`, `locale?`, `layout_direction?` | idem |
| `get_diagnostics` | `severity?`, `category?` | structured diagnostics |
| `reset_state` | — | clears state & navigation |
| `capabilities` | — | devices, supported APIs, symbol coverage, version |

- **Targets** work like Playwright locators: `"e12"` (ref from the last tree),
  `{ "id": "loginButton" }` (`accessibilityIdentifier`), `{ "text": "Sign in" }`,
  `{ "role": "button", "name": "Save" }`, `{ "point": { "x": 120, "y": 300 } }`. Ambiguity is a
  structured error listing the candidates — never a silent guess.
- Every action response contains the new `generation`, a compact UI diff (screen title, pushed /
  presented screens, changed values) and new diagnostics. `screenshot: true` on any action inlines
  the resulting PNG to save a round trip. Element refs are stable while identity is stable.
- **Status (Stage 7, ADR-0011)**: `crates/protocol` (typed commands, strict argument parsing,
  tool schemas), `crates/engine` (actor thread with `catch_unwind` recovery, semantic UI tree,
  refs, diffs, `generation`, settle, last-good-render) and `crates/mcp` (synchronous JSON-RPC,
  handshake versions `2024-11-05`…`2025-11-25` and stateless `2026-07-28`; `rmcp` rejected:
  it needs `tokio`). An extra `press_key` tool covers return / escape / editing keys. Default
  screenshot scale is 2; the device `frame` arrived in Stage 8a. Reference: `docs/mcp.md`.
- **Stage 8a**: `swiftpeek mcp` bridges to the app over the named pipe (wire format
  `protocol::wire` v1, ADR-0012); `--headless` keeps the in-process engine.
- **Stage 14c (ADR-0027)**: sessions — `open_preview` returns `session` and takes `session?` /
  `new_session?`, every other tool but `capabilities` takes `session?`, and two tools
  `list_sessions` / `close_session` (15 tools). Wire format v2 adds the `open` message
  (`swiftpeek <file>`: the window showing the file, the empty window, or a new one).

### 4.11 Diagnostics
```json
{ "code": "import.unsupported", "severity": "warning", "category": "semantic",
  "message": "Module 'WebKit' is not supported; web content is not rendered.",
  "file": "Sources/App/StoreView.swift",
  "range": { "start": { "line": 3, "column": 1 }, "end": { "line": 3, "column": 14 } },
  "element": "e14", "hint": "Keep the import; SwiftPeek previews the rest of the screen." }
```
Categories: `syntax`, `semantic`, `runtime`, `layout`, `asset`, `hig`. Codes are stable and
documented in `docs/diagnostics.md`.

### 4.12 HIG checks (`crates/lint`, v0.2)
`hig.touch-target` (interactive hit area < 44×44 pt), `hig.safe-area` (content under the Dynamic
Island / home indicator), `hig.offscreen` (content clipped by the screen), `hig.contrast` (WCAG
ratio measured on the rendered pixels behind the text), `hig.text-truncated`, `hig.overlap`.
- **Status (Stage 10, ADR-0015)**: `swiftpeek_lint::check(&Rendered, &DeviceProfile)` runs the
  six checks on a settled render: layout frames, *visible frames* (`runtime::visible`: frames
  cut by clip shapes, scroll viewports and the screen), the painter's truncated texts and a
  glyph-free raster at scale 2 for contrast (8-bit luminance table, no `powf`). Only the top
  presentation layer is checked; system chrome and system controls are left out. The engine
  computes them on demand for `get_diagnostics` (cached per generation, device and
  appearance), never in action diffs; the UI tree exposes `visibleFrame` / `offscreen`. The
  window draws them with `swiftpeek_lint::overlay` on its own copy of the display list
  (Ctrl+H), so screenshots stay byte-identical; `swiftpeek render --hig[-overlay]` runs them
  from the CLI.

### 4.13 Differential conformance (`crates/conformance`, `conformance/harness`, v0.2)
- **Status (Stage 11a, ADR-0016)**: fixtures name the views to compare with
  `accessibilityIdentifier`. `cargo xtask conformance prepare` generates an iOS app from
  `fixtures/layout` and `fixtures/hig` (identifiers become frame probes, previews a registry);
  `run` builds it with XcodeGen + `xcodebuild` and records, in fresh iPhone 16 Pro and SE
  simulators, every probe frame plus safe area, status bar, bar frames and `UIFont` metrics
  (`swiftpeek-conformance/1` JSON); `compare` lays the same previews out with SwiftPeek and
  writes a Markdown / JSON drift report (±0.5 pt; text: x and width within max(3 pt, 6 %)).
  `.github/workflows/conformance.yml` runs it on `macos-15`; committed references in
  `fixtures/conformance/` become reviewed report snapshots on every OS.

---

## 5. Workspace layout

```
swiftpeek/
├─ Cargo.toml              workspace, shared lints, profiles (release: lto, codegen-units=1, panic=unwind)
├─ crates/
│  ├─ syntax/    tree-sitter wrapper, AST, lowering, syntax diagnostics
│  ├─ index/     project index, previews, imports, module stubs
│  ├─ api/       declarative SwiftUI/Foundation API registry + generated compatibility docs
│  ├─ interp/    Swift-subset interpreter, values, stdlib & Foundation shims
│  ├─ runtime/   view graph, identity, state/observation, environment, navigation, events
│  ├─ layout/    layout protocol and containers
│  ├─ text/      fonts, shaping, Dynamic Type
│  ├─ symbols/   SF Symbol name → free glyph mapping (build-time compiled)
│  ├─ render/    display list, rasterizer, PNG
│  ├─ vector/    SVG and PDF image assets → paths (own readers, ADR-0025)
│  ├─ devices/   device profiles (size, scale, safe areas, corner radius, island / notch; landscape derived)
│  ├─ lint/      HIG checks
│  ├─ conformance/ differential conformance: harness sources, frame comparison, drift report
│  ├─ engine/    sessions, actor, virtual clock, settle, determinism
│  ├─ protocol/  shared command/response types (serde) for MCP and IPC
│  ├─ mcp/       MCP stdio server
│  ├─ shell-win/ Win32 window, input, IPC server, watcher (Windows-only, may use unsafe)
│  ├─ agentconf/ agent MCP configuration files: format-preserving JSON / TOML planning (setup, doctor)
│  └─ swiftpeek/ the binary (CLI dispatch)
├─ assets/       fonts/ and symbols/ sources + their licenses
├─ fixtures/     acceptance/, corpus/ (real & AI-generated screens), layout/, hig/, conformance/, projects/
├─ conformance/  iOS Simulator harness app (XcodeGen spec, Swift sources) — macOS CI only
├─ tests/        end-to-end MCP sessions
├─ fuzz/         cargo-fuzz targets
├─ editors/      vscode/: the VS Code extension (plain JavaScript, no dependency)
├─ plugins/      swiftpeek/: the agent plugin (MCP server entry and skill)
├─ packaging/    Scoop and winget manifest templates (filled in by `xtask dist`)
├─ xtask/        codegen, fuzzing, parse/size reports, budgets gate, release dist, docs site, VSIX
└─ docs/         ARCHITECTURE, ROADMAP, adr/, handoff/, diagnostics, compatibility
```

Rules: `#![forbid(unsafe_code)]` in every crate except `shell-win`; every crate except
`shell-win` and the binary builds and tests on Linux and macOS.

---

## 6. Quality strategy

1. **Unit tests** in every crate.
2. **Snapshot tests** (`insta`): AST, UI tree, layout frames as JSON.
3. **Golden images**: fixtures rendered headless; tolerant comparison; `cargo xtask bless`
   updates them; diff images uploaded as CI artifacts.
4. **End-to-end MCP tests**: spawn `swiftpeek mcp --headless`, play scripted JSON-RPC sessions.
   The v0.1 acceptance scenarios are encoded as such tests.
5. **Robustness**: `cargo-fuzz` targets (parse, lower, evaluate, full pipeline) with the invariant
   "no panic, bounded time and memory"; crashing inputs become fixtures. `proptest` for layout.
6. **Corpus conformance**: 100+ realistic screens (hand-written and AI-generated). CI tracks
   crashes (must be 0), placeholders and diagnostics; publishes `docs/compatibility.md`.
7. **Differential conformance vs real SwiftUI** (v0.2): a macOS GitHub runner renders the same
   fixtures in the iOS Simulator through a tiny harness that dumps view frames; our frames must
   match within ±0.5 pt (text-dependent sizes with a font tolerance).
8. **Performance gates**: criterion benches + CI budgets for size, startup, reload, RAM.
9. **Hygiene**: rustfmt, clippy `-D warnings`, `cargo-deny` (licenses: MIT, Apache-2.0, BSD,
   ISC, Zlib, Unicode; OFL for fonts only; advisories), pinned toolchain, Conventional Commits.

---

## 7. Distribution & onboarding

- GitHub Releases (`.zip` with one `.exe` at its root, reproducible, with a `.sha256`), winget
  (portable zip), Scoop; built by `cargo xtask dist` and `.github/workflows/release.yml`, which
  stops at a draft release (ADR-0014, `docs/release.md`). x86_64 in v0.1.0; aarch64 once a
  Windows-on-Arm runner can run the gates. Static CRT. Code signing through SignPath Foundation
  (free for OSS) to avoid SmartScreen, enabled in the workflow once the project is accepted.
  `setup` writes Scoop's upgrade-stable `current` path; `--exe` overrides the path.
- `swiftpeek setup claude` → `mcpServers.swiftpeek` in `~/.claude.json` (`--project`:
  `.mcp.json`); `setup cursor` → `~/.cursor/mcp.json` (`--project`: `.cursor/mcp.json`);
  `setup codex` → `[mcp_servers.swiftpeek]` in `~/.codex/config.toml`. The entry is
  `<exe> mcp`; edits are format-preserving, shown as a diff, idempotent, and a different
  existing entry is only replaced with `--force` (ADR-0013). `swiftpeek doctor` checks the
  engine, the running app (without launching it) and every agent configuration.
- Agent guide: the skill `plugins/swiftpeek/skills/swiftpeek/SKILL.md` teaches the efficient loop
  (`open_preview → screenshot(both) → get_ui_tree → act → get_diagnostics`); the repository is a
  Claude Code marketplace that installs it with the MCP server (ADR-0028, `docs/agents.md`).
- VS Code extension (`editors/vscode/`): the window through the CLI, the Problems panel through
  `mcp --headless`, the MCP server for the editor's agent; packaged by `cargo xtask vsix`.
- Docs site: `cargo xtask site` renders the repository's Markdown to static HTML; `docs/tools.md` and
  `docs/compatibility.md` are generated from the code by `cargo xtask docs`.

## 8. Legal

- Code: `MIT OR Apache-2.0`. Fonts: SIL OFL 1.1 (licenses shipped, Reserved Font Name clauses
  respected). Icons: MIT / ISC, credited in `THIRD_PARTY_NOTICES.md`.
- No Apple assets of any kind (fonts, symbols, device bezel images, wallpapers). Device frames are
  drawn by SwiftPeek from public dimensions.
- Not affiliated with Apple. "Swift", "SwiftUI" and "iPhone" are Apple trademarks used
  nominatively; check the "SwiftPeek" name for trademark issues before 1.0.

## 9. Main risks

| Risk | Mitigation |
|---|---|
| Swift's semantic surface is huge | Scope to what UI code uses; corpus-driven priorities; `Opaque` degrades gracefully |
| Layout drifts from real SwiftUI | Differential tests on macOS CI; layout rules written from observed behavior |
| Grammar gaps (new macros, typed throws, `~Copyable`…) | Vendored grammar we can patch and upstream; parser isolated behind one crate |
| Visual identity without SF fonts/symbols | Inter with optical sizes + Dynamic Type tables; curated symbol mapping; opt-in local SF fonts |
| Liquid Glass (iOS 26) is costly on CPU | Theme abstraction; glass painted as flat translucent fills, no blur (ADR-0022) |
| Scope creep | Strict stage Definition of Done; the compatibility matrix makes gaps explicit |
