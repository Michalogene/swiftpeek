# SwiftPeek — Roadmap

Each stage is done in **its own Claude Code conversation**. A stage ends with green tests, a
handoff note in `docs/handoff/STAGE-NN.md`, an updated status table below, a commit, and the
prompt that starts the next stage (protocol in `CLAUDE.md`).

Stages 18 to 20 (v0.4) are split into six parts, **one part per conversation** (table in the v0.4
section). Each part ends with green tests, its own handoff (`STAGE-18a.md`…), the status table, a commit
and the prompt of the next part.

## Status

| # | Stage | Milestone | Status |
|---|---|---|---|
| 0 | Architecture & roadmap | — | ✅ done |
| 1 | Foundations & technical spikes | v0.1 | ✅ done |
| 2 | Swift front-end: syntax, AST, index | v0.1 | ✅ done |
| 3 | Interpreter core | v0.1 | ✅ done |
| 4 | Runtime core, layout, text, render (headless) | v0.1 | ✅ done (Linux unverified) |
| 5 | Containers, lists, symbols & visual fidelity | v0.1 | ✅ done (Linux unverified) |
| 6 | Interactivity, state & navigation | v0.1 | ✅ done (Linux unverified) |
| 7 | Engine, MCP server & graceful degradation | v0.1 | ✅ done (MCP Inspector checked in 8b) |
| 8 | Windows app: floating iPhone, hot reload, IPC | v0.1 | ✅ done |
| 9 | Hardening & v0.1.0 release | v0.1 | ✅ done (not published: awaiting OK) |
| 10 | HIG checks & richer diagnostics | v0.2 | ✅ done |
| 11 | Differential conformance vs real SwiftUI | v0.2 | ✅ 11a, 11b, 11c done (no unexplained drift; macOS job gates) |
| 12 | API coverage II | v0.2 | ✅ done (12a, 12b, 12c) |
| 13 | iOS 26 chrome, devices, Dynamic Type, localization | v0.3 | ✅ done (13a devices, landscape, Dynamic Type; 13b RTL, locales, accessibility inspector, iOS 18 references; 13c Liquid Glass theme; 13d iOS 26 references, landscape glass bars, Inter tracking) |
| 14 | Real projects at scale | v0.3 | ✅ done (14a asset catalogs, SVG / PDF, project fonts; 14b SwiftPM / Xcode targets, target resources, JPEG, large-project budget; 14c several sessions / windows) |
| 15 | Ecosystem & community | v0.3 | ✅ done (extension not on the Marketplace yet) |
| 16 | Release v0.3 | v0.3 | ✅ done (published on GitHub) |
| 17 | Real code: measure, find every preview, language faults | v0.4 | ✅ done |
| 18a | Real code: data (`Data`, JSON, `Decimal`, formatters, inert services) | v0.4 | ✅ done |
| 18b | Real code: state (SwiftData, `@Entry`, Combine) | v0.4 | ✅ done |
| 19a | Real code: drawing | v0.4 | ✅ done |
| 19b | Real code: interaction, first causes of the survey | v0.4 | ✅ done |
| 20a | Check on code never seen | v0.4 | ✅ done |
| 20b | Release v0.4 | v0.4 | ✅ done (published on GitHub) |
| 21 | 0.4.1: the look of the window | v0.4 | ✅ done (published on GitHub and Scoop) |
| 22 | 0.4.1: a device frame of real metal | v0.4 | ✅ done (published on GitHub and Scoop) |
| 23 | 0.4.1: emoji and CJK text, release preparation | v0.4 | ✅ done (published on GitHub and Scoop) |
| 24 | 0.4.2: fewer errors and grey areas on modern screens | v0.4 | ✅ done (published on GitHub and Scoop) |

## v0.1 acceptance criteria (the target of stages 1–9)

1. **Two-screen app** (`fixtures/acceptance/01_two_screen_app`): `NavigationStack`, `TextField`,
   a `Button` that changes `@State`, a `List`, a `NavigationLink` to a detail screen with its own
   interactive state. Through MCP, Claude Code takes screenshots (light + dark), types text, taps
   buttons, navigates forth and back, and verifies the results.
2. **Unsupported APIs** (`fixtures/acceptance/02_unsupported_apis`): `import UIKit`,
   `import MapKit`, a `Map()` view and a missing image asset. The screen renders, stays
   interactive, never crashes, and MCP reports structured warnings. (Since Stage 19b, `UIKit` is a
   partial module: the import itself is an info and its views warn, ADR-0033.)

Both scenarios run as automated end-to-end tests (headless) **and** are checked live with
Claude Code against the real window at Stage 9.

---

## Stage 1 — Foundations & technical spikes
**Goal**: a professional repository skeleton and evidence-based choices for the risky libraries.
- `git init`; licenses (MIT, Apache-2.0), README skeleton, CONTRIBUTING, CODE_OF_CONDUCT,
  SECURITY, THIRD_PARTY_NOTICES, `.gitignore`, `.editorconfig`, `rust-toolchain.toml`.
- Cargo workspace with all crates of ARCHITECTURE §5 as compiling skeletons; workspace lints;
  release profile; `xtask` skeleton.
- GitHub Actions workflows (Windows + Linux): fmt, clippy, tests, cargo-deny, size report.
  *Creating the GitHub repository and pushing requires the user's explicit OK.*
- Write the two acceptance fixtures and ~20 realistic corpus screens (`fixtures/corpus/`) with
  an `EXPECTED.md` describing what each should look like and do.
- Spikes, each concluded by an ADR (`docs/adr/0002…`): tree-sitter-swift parse quality on the
  fixtures; `parley` vs `cosmic-text` with Inter; `tiny-skia` vs `vello_cpu` on a full 3× frame;
  release binary size baseline with these dependencies.
- `swiftpeek --version` and `swiftpeek parse <file>` (CST summary + syntax errors).
**Done when**: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test` pass locally; ADRs
0002–0005 written; size baseline recorded.

## Stage 2 — Swift front-end: syntax, AST, index
**Goal**: any `.swift` file — even half-typed — becomes a typed AST with precise diagnostics.
- Lowering CST → AST for declarations, statements, expressions, attributes, property wrappers,
  macros (`#Preview`), trailing closures, result-builder bodies, string interpolation.
- Error nodes and syntax diagnostics with spans; document edits (full reparse: tree-sitter's
  incremental reparse is history-dependent with this grammar, ADR-0006).
- Project index: root detection, multi-file declarations, previews (several named `#Preview`,
  `PreviewProvider`, `@main App`), imports + module stub registry skeleton.
- Snapshot tests on every fixture; first fuzz target (`parse+lower`): `fuzz/` (cargo-fuzz,
  nightly) and `cargo xtask fuzz` (stable, used for the gate).
**Done when**: 100 % of fixtures lower without panic; snapshots reviewed; fuzz runs 10 min clean.

## Stage 3 — Interpreter core
**Goal**: evaluate the Swift subset UI code uses, totally and deterministically.
- Value model, environments, structs/classes/enums/protocol extensions, closures, control flow,
  pattern matching, optionals, string interpolation, collections API, ranges.
- API registry mechanism (`crates/api`) with contextual implicit members and label-based
  overload selection; Foundation shims (deterministic `Date`, `UUID`, formatting basics).
- Faults → `Opaque` + diagnostics; fuel and recursion limits.
- Registry written as a Swift interface; names resolved through scopes (no slot pass yet);
  flattened optionals (ADR-0007). `async`/`await` evaluates synchronously; the virtual clock
  moves to Stage 6.
**Done when**: interpreter test suite (hundreds of cases) green; fuzz target `eval` clean;
no panic on the corpus.

## Stage 4 — Runtime core, layout, text, render (headless)
**Goal**: `swiftpeek render` produces a correct PNG for simple screens.
- View graph & identity, `@ViewBuilder` (if/else, switch, `ForEach`), environment basics,
  modifier pipeline from the registry.
- Layout: `Text`, `Image` (assets), `VStack/HStack/ZStack`, `Spacer`, `Divider`, `padding`,
  `frame`, `fixedSize`, `background/overlay`, shapes, `Color`, gradients, safe areas.
- Text with bundled Inter (Dynamic Type table) through `parley`, display list, CPU raster with
  `vello_cpu` at the scalar SIMD level, PNG, device profiles (iPhone 16 Pro, iPhone SE 3rd gen —
  data already in `crates/devices`), light/dark system colors. Vendoring Inter 4 (variable)
  requires downloading it: ask the user first.
- `render` CLI with `--tree` JSON; golden image + layout snapshot tests.
**Done when**: goldens for ~20 layout fixtures pass on Windows and Linux; render < 50 ms.
*Delivered (see `docs/handoff/STAGE-04.md`, ADR-0008)*: 22 layout fixtures + 4 corpus/acceptance
goldens, pixel-exact on Windows; warm render of corpus 19 in 7–14 ms (release). **Linux is not
verified**: there is no git remote (so CI never ran) and no WSL/Docker locally. The renderer
avoids libm transcendentals so Linux should match byte for byte; the first CI run on
`ubuntu-latest` must confirm it (see the handoff for what to do if it differs).

## Stage 5 — Containers, lists, symbols & visual fidelity
**Goal**: typical screens look like iOS.
- `ScrollView`, `List` (inset-grouped, plain), `Section` headers/footers, `Form`, `LazyVStack`,
  `Label`, `LabeledContent`, controls' static look (`Button` styles, `Toggle`, `Slider`,
  `Picker` menu/segmented, `ProgressView`, `TextField`/`SecureField`, `Stepper`).
- SF Symbol mapping (~400 names) with Phosphor/Lucide, compiled at build time; coverage report.
- Continuous corners, shadows, materials (approximation), `ios18` chrome theme.
**Done when**: corpus screens render with < 5 % placeholders; goldens reviewed visually.
*Delivered (see `docs/handoff/STAGE-05.md`, ADR-0009)*: 1 310 SF Symbol names (Phosphor /
Lucide, compiled by `cargo xtask symbols`, coverage in `docs/symbols.md`), `ios18` theme,
controls, list styles, lazy grids, scroll clip and offsets; the corpus renders with 0.13 %
placeholders (2 expected ones). Toolbars, `searchable`, the tab bar and page-style `TabView` are
already drawn statically; Stage 6 gives them behaviour.

## Stage 6 — Interactivity, state & navigation
**Goal**: screens behave like on a device.
- Observation & invalidation (`@State`, `@Binding`, `@Observable`, `@Bindable`,
  `ObservableObject` family, `@Environment`, `@FocusState`, `@AppStorage`).
- Hit-testing and events: tap, scroll (momentum on virtual clock), text editing model.
- `NavigationStack` (links, `navigationDestination`, path, back button), tab switching,
  `sheet`, `alert`, `confirmationDialog`, `searchable` text (the static look of the bars,
  toolbars, large / inline titles and tab bar exists since Stage 5).
- Virtual clock (`Task.sleep`, `.task`, `Task { }` run on it), basic transitions (push, sheet),
  `withAnimation`; settle semantics.
**Done when**: acceptance scenario 1 passes as a headless Rust integration test.
*Delivered (ADR-0010)*: `crates/runtime/tests/acceptance_01.rs` (light, dark, appearance
switch). Animation interpolation beyond push / sheet transitions, swipe actions and page-style
`TabView` swiping are left for later stages (see `docs/handoff/STAGE-06.md`).

## Stage 7 — Engine, MCP server & graceful degradation
**Goal**: an agent can drive SwiftPeek reliably.
- Engine actor, sessions, `generation`, settle; `protocol` crate.
- MCP stdio server: initialize/negotiation, all tools of ARCHITECTURE §4.10, targets/locators,
  UI diffs, inline screenshots; `swiftpeek mcp --headless`.
- Degradation: module stubs (`Map`, `UIImage`, `@Model`…), unknown views/modifiers, missing assets,
  runtime faults, last-good-render; `docs/diagnostics.md`.
**Done when**: both acceptance scenarios pass as scripted MCP e2e tests; MCP Inspector checked.
*Delivered (ADR-0011)*: `crates/protocol`, `crates/engine`, `crates/mcp`, `swiftpeek mcp
--headless`, `crates/swiftpeek/tests/mcp_e2e.rs` (both scenarios over stdio), `docs/mcp.md`,
`fixtures/degradation/`. The MCP Inspector check was not run (download needs the maintainer's
OK) and moves to Stage 8; the screenshot device `frame` comes with the Stage 8 chrome (see
`docs/handoff/STAGE-07.md`).

## Stage 8 — Windows app: floating iPhone, hot reload, IPC
**Goal**: the human experience.
- Win32 layered always-on-top window, device frame, DPI, hover toolbar, input & IME, clipboard.
- File watcher + hot reload with state preservation; last-good-render banner.
- Single instance + named-pipe IPC; `swiftpeek mcp` bridge auto-launching the app.
- `swiftpeek setup claude|cursor|codex`, `swiftpeek doctor`.
- MCP Inspector check of `swiftpeek mcp` and `--headless` (moved from Stage 7).
**Done when**: manual checklist passes; startup < 300 ms; idle CPU 0 %; e2e via bridge green.

Split in two (see `docs/handoff/STAGE-08a.md`, ADR-0012):
- **8a ✅** — window (layered, DPI, toolbar, input, IME text, clipboard, drop), device frame,
  watcher + hot reload keeping state by view identity, last-good-render banner, single
  instance + named pipe, `swiftpeek mcp` bridge auto-launching the app; e2e via bridge green.
- **8b ✅** — `swiftpeek setup claude|cursor|codex`, `swiftpeek doctor`, MCP Inspector check
  (download needs the maintainer's OK), startup / idle CPU measured on a release build, manual
  checklist written and passed.
*Delivered (ADR-0013)*: setup / doctor, Inspector check (headless + bridge), first preview frame
187–225 ms and 0 % idle CPU on a release build after two startup fixes, `docs/manual-checklist.md`
run (see `docs/handoff/STAGE-08b.md`).

## Stage 9 — Hardening & v0.1.0 release
**Goal**: something thousands of developers can trust.
- Live acceptance session with Claude Code on both scenarios; fixes.
- Fuzz campaign, corpus extension, perf and size budgets as CI gates.
- README (GIF, 60-second quickstart), docs, issue templates; release pipeline (zip, winget,
  Scoop, signing); tag `v0.1.0` *(publishing requires the user's explicit OK)*.
**Done when**: all budgets met, release artifacts built, acceptance criteria demonstrated.
**Delivered**: live acceptance with Claude Code on both scenarios (installed zip, `setup claude`,
real window); budgets as gates (`cargo xtask budgets`: 13.98 MiB, first preview frame median
231 ms, 0 % idle CPU, 26 MiB); reproducible zip + SHA-256 + Scoop / winget manifests (`cargo
xtask dist`), release workflow with conditional SignPath signing and draft releases (ADR-0014);
setup fuzz target (`swiftpeek-agentconf`); corpus 22–29; README GIF, CHANGELOG, templates.
Local tag `v0.1.0`; publishing waits for the maintainer (`docs/release.md`).

## Stage 10 — HIG checks & richer diagnostics (v0.2)
Touch targets, safe area / Dynamic Island overlap, offscreen content, contrast on rendered
pixels, truncated text, overlaps; overlays in the window; `get_diagnostics` categories.
**Done when**: the six checks run on the rendered screen with fixtures that must and must not
be reported, a clean screen has no finding, the corpus findings are reviewed as a snapshot,
`get_diagnostics` filters by category / code / element with element refs, the UI tree has
visible frames, and the window overlay never reaches screenshots.
*Delivered (ADR-0015)*: `runtime::visible` (visible frames; `visibleFrame` / `offscreen` in
the UI tree), `crates/lint` (six checks, calibrated on the corpus: 141 findings in 15 of the
31 corpus/acceptance projects, light + dark, from 354 before calibration), `fixtures/hig/`, on-demand `hig`
diagnostics with `element` and `frame`, `get_diagnostics` `category[]` / `code` / `element`
filters and `byCategory`, the window overlay (Ctrl+H) and `swiftpeek render --hig[-overlay]`
(see `docs/handoff/STAGE-10.md`).

## Stage 11 — Differential conformance vs real SwiftUI (v0.2)
macOS CI job: iOS Simulator harness dumps frames for the layout fixtures; comparison report;
fix the drifts found.

Split in three (see `docs/handoff/STAGE-11a.md`, `STAGE-11b.md`, ADR-0016): the harness can
only run on macOS, and the first run turned up more drifts than one conversation can fix:
- **11a ✅** — fixtures name their views with `accessibilityIdentifier`; `crates/conformance`
  (harness generation, reference format, comparison, Markdown / JSON report);
  `conformance/harness` (XcodeGen spec, Swift app recording probe frames, safe area, bars,
  `UIFont` metrics); `cargo xtask conformance prepare | run | compare`;
  `.github/workflows/conformance.yml` (`macos-15`); first known drift fixed:
  `ignoresSafeArea()` on a container lays its children out in the extended frame
  (`L29_IgnoresSafeAreaContent`); new `L30_InsetGroupedList`.
- **11b ✅** — public GitHub repository (`Michalogene/swiftpeek`); the harness builds and runs
  on `macos-15` (Xcode 16.4, iOS 18.6); references for both devices committed in
  `fixtures/conformance/` with reviewed report snapshots; device values confirmed (16 Pro
  corner radius now measured); drifts analysed and ranked in the handoff; the first CI run's
  two test failures fixed (watcher race, OS-dependent paths).
- **11c ✅** — drifts fixed in the handoff's order: SF vertical text metrics (line pitch,
  no leading after the last line, pixel ceiling), 2 pt text-to-text stack spacing,
  `padding(EdgeInsets)`, square `Circle`, lists (UIKit layout margin, row padding from the
  text, separators without height, header / footer / empty-section spacing, `Color` and
  `Label` rows), navigation bar top per device, bar button padding, search bar height,
  centred sheet content, control heights, large image scale, text fields, character-level
  truncation. The rest is listed with reasons in `fixtures/conformance/accepted.txt`
  (Inter widths, symbol metrics, the L12 drawn-frame decision, open rules for Stage 12) and
  the macOS job now runs `compare --fail-on-drift`.
**Done when** (11c): every drift of the recorded reports is either fixed or listed with its
reason in the handoff, and the goldens, layout snapshots and recorded reports are re-blessed
and reviewed.

## Stage 12 — API coverage II (v0.2)
`Grid`, lazy grids, `GeometryReader`, `ViewThatFits`, custom `Layout`, gestures
(`onTapGesture`, `DragGesture`, long press), transitions & animations, `matchedGeometryEffect`
(basic), `AsyncImage` (offline placeholder), basic Swift Charts, `.task`/async patterns.
Split in three parts:
- **12a ✅** — the L25 rule (lazy containers fill their cross axis, a horizontal scroll view
  is as tall as its content's answer, equally flexible stack children are served last-first —
  revised in 12c;
  L25 now exact on both devices), `Grid` / `GridRow` and the grid cell modifiers,
  `ViewThatFits` (engine choice, unchosen children pruned), custom `Layout` run in rounds
  with `LayoutSubview` / `ProposedViewSize` and the built-in `*StackLayout` / `AnyLayout`,
  `GeometryProxy` frames and safe-area insets, `position`, offline `AsyncImage`; fixtures
  L31–L35 with identifiers (ADR-0017).
- **12b ✅** — gestures run on the session's touches (`DragGesture`, `@GestureState`, long
  presses on the virtual clock, counted and located taps, priorities against scroll views,
  pull to `refreshable`), a `drag` MCP tool and `tap {count, duration}`, animations in their
  final state (`phaseAnimator`, `keyframeAnimator`, `matchedGeometryEffect`, `scaleEffect`
  drawn), static Swift Charts (bar, line, point, area, rule, rectangle, sector marks, series,
  legends, axes and scales; `Charts` partial), async patterns, SF Symbol metrics recorded by
  the harness (numbers only); corpus 30–33 (ADR-0018).
- **12c ✅** — L31–L35 and the SF Symbol metrics recorded (on `macos-15-intel`: no arm64
  runner could be acquired; the workflow takes a `runner` input), drifts fixed: a horizontal
  scroll view is served first in its stack with a share of the whole stack, ties keep their
  order, lazy stacks are whole points long; symbols sized from a numbers-only metrics table
  (`crates/symbols/data/metrics.txt`, generated by `cargo xtask symbols`) instead of the 1.1×
  square; 0 drift on both devices (ADR-0019). Chart calibration moved to the debt list.

## Stage 13 — iOS 26 chrome, devices, Dynamic Type, localization (v0.3)
Liquid Glass theme approximation, more devices (17 Pro, Pro Max, 16e…), landscape, Dynamic Type
sizes, RTL & locales, accessibility inspector view.

Split in four parts:
- **13a** ✅ — devices (16e with a notch, 17 Pro, 17 Pro Max, Air), landscape for every device
  (compact bars, side insets, turned bezel), the twelve Dynamic Type sizes (text styles, scaled
  custom fonts, `.dynamicTypeSize`, environment reads, size classes), MCP / CLI / window
  controls, harness prepared for landscape and per-size fonts (ADR-0020). See
  `docs/handoff/STAGE-13a.md`.
- **13b** ✅ — right to left as a post-layout mirror (system chevrons, mirrored switches and
  sliders, `*.forward` / `*.backward` symbols, RTL horizontal scrolls and back swipe), ten
  locales (CLDR numbers, currencies, percents, dates, native digits) with `set_environment
  {locale, layout_direction}`, subtree `.environment(\.locale / \.layoutDirection)` and
  `.dynamicTypeSize` reads, Noto Sans Arabic / Hebrew fallback subsets (OFL), accessibility
  modifiers in the UI tree and the accessibility inspector (`get_ui_tree {include:
  ["accessibility"]}`, window Ctrl+I), the harness recording chrome view hierarchies, a
  control gallery and simulator screenshots (artifacts only), and the iOS 18.6 references
  of the 16 Pro, 16e and SE (44 pt compact navigation bar, list margins by the screen's
  short side) (ADR-0021). See `docs/handoff/STAGE-13b.md`.
- **13c** ✅ — an `IOS26` Liquid Glass theme next to `IOS18`, chosen by the device's iOS
  version or forced (`set_environment {theme}`, `--theme`, window menu): glass as flat
  translucent paint, glass bar items, floating tab bar, capsule controls, 52 pt rows, the
  iOS 26 palette, the `.glass` / `.glassProminent` styles and `glassEffect`; the iOS 18
  drifts 39 → 0 (row padding rule, button and field heights, font-width cascades accepted,
  `L39_TextWidths`); implicit `Shape` functions; landscape status bar answered (hidden on
  iOS 26 too). Measured on the iOS 26.2 screenshots: that run wrote no JSON (harness fix
  committed, not yet run) (ADR-0022). See `docs/handoff/STAGE-13c.md`.
- **13d** ✅ — the iOS 26.2 references of the 17 Pro, 17 Pro Max and Air committed (run
  49892977594: the harness fix worked); `IOS26` rebuilt from the recorded frames (16 / 20 pt
  margin by width and 16 pt in landscape, 54 pt bar from the safe-area top, 52 pt rows with
  10 pt headers, compact controls in rows, 94 pt overlapping tab buttons, sheets from the
  safe-area top), landscape insets corrected (no top inset); landscape glass bars (bar 24 pt
  below the top, items 38 pt from the edges, 44 pt fitted tab capsule); grouped toolbar items
  on one capsule; an Inter tracking table from `L39_TextWidths` (ADR-0024). Drift 0 on all
  six references, 19–52 more exact views per device, five accepted rules removed. Prominent
  confirmation items moved to the debt list (no usable screenshot). See
  `docs/handoff/STAGE-13d.md`.

## Stage 14 — Real projects at scale (v0.3)
SwiftPM / Xcode target discovery, asset catalogs (color sets, SVG/PDF), custom fonts, several
sessions/windows, performance on large projects.

Split in three parts:
- **14a** ✅ — project resources (ADR-0025): asset catalogs (color sets per appearance with
  float / 8-bit / hex components and system references; PNG, SVG and PDF image sets with
  appearances, scales, namespaces and template rendering; `renderingMode`), the generated asset
  symbols (`Color(.brand)`, `Image(.logo)`, `.foregroundStyle(.brand)`), a new
  `swiftpeek-vector` crate (own SVG and PDF readers), project fonts for `Font.custom` with
  their own metrics and no SF calibration; diagnostics `asset.unsupported`,
  `asset.approximated`, `font.missing`, `font.substituted`; `xtask fuzz --target assets`; the
  conformance screenshot handshake fixed (not yet run on macOS). Fixture
  `fixtures/projects/BrandApp`. See `docs/handoff/STAGE-14a.md`.
- **14b** ✅ — targets, target resources and large projects (ADR-0026): the scope of a preview
  is the SwiftPM (`Package.swift`, read over the AST) or Xcode (`project.pbxproj`, own plist
  reader) target of its file plus the local targets it imports (folder fallback); hostile
  projects cannot widen it; target resources (loose PNG / JPEG images, `Bundle.module` /
  `Bundle.main` resource URLs, fonts) in target order; JPEG decoded with `zune-jpeg` (scalar
  only, pixel hashes pinned); reloads read only what changed (scope, index and asset caches);
  `cargo xtask bench-project --budget` (cold open ≤ 1 500 ms, reload after an edit ≤ 150 ms
  p95; measured 371 ms and 80 ms); `xtask fuzz --target project`; diagnostic
  `project.manifest`. Fixtures `Shop`, `DesignKit`, `XcodeShop`. See
  `docs/handoff/STAGE-14b.md`.
- **14c** ✅ — several sessions / windows (ADR-0027): engine sessions (`s1`, `s2`…) with their
  own preview, state, refs, generation and environment, sharing the index and resources of a
  target (caches keyed by scope, one refresh for every session of a target); MCP addressing
  (`open_preview` returns `session` and takes `session` / `new_session`, `session?` on the other
  tools with the last opened session as default, new tools `list_sessions` / `close_session`,
  error `session.not-found`); the window app shows one window per session (Ctrl+N, Ctrl+W,
  hand-over opening or reusing the window of a file, wire format v2), and a save reloads only
  the sessions whose scope covers the changed path (`Scope::covers`, one watcher per outermost
  root); `bench-project` two-session budget (p95 103 ms against 131 ms). See
  `docs/handoff/STAGE-14c.md`.

## Stage 15 — Ecosystem & community (v0.3)
Docs site, agent skill/plugin packaging, VS Code extension, contribution guides for symbols and
devices, issue triage automation. Decisions: ADR-0028.

**Delivered**
- `cargo xtask docs`: committed reference pages `docs/tools.md` and `docs/compatibility.md`, checked by
  a test. `cargo xtask site`: the repository's Markdown as static HTML; `site.yml` deploys it by hand.
- `plugins/swiftpeek/` (Claude Code plugin: MCP server and skill), with the repository as its
  marketplace; `docs/agents.md`.
- `editors/vscode/`: preview command, Problems panel, MCP server provider, agent setup;
  `cargo xtask vsix` packages it.
- `docs/contributing/symbols.md`, `devices.md` and `triage.md`; issue forms for symbols and devices.
- `triage.yml` and `.github/scripts/triage.mjs`: labels, missing information, what is already
  supported, related requests.

**Done when** (defined in this stage; the plan gave none)
- Generated pages, links and anchors of every Markdown file, manifest versions and device
  declarations are checked by `cargo test`.
- The plugin passes `claude plugin validate --strict`; the VSIX installs in a VS Code-based editor and
  the extension opens a preview and reports its diagnostics there.
- The JavaScript tests pass, the extension's against the real engine, and run in CI.
- The steps of the symbol and device guides were carried out once as written.

Publishing (push, Pages, Marketplace, Open VSX, labels) stays with the maintainer: `docs/release.md`.

## Stage 16 — Release v0.3
Everything needed to publish v0.3.0, up to (not including) the tag. No new feature: fix what blocks
the release, bring the public documentation up to date, build and measure.

- Conformance: explain and fix the `L38_RightToLeft` drifts of the iOS 18 run 50475789815, and commit
  its references, so that `cargo test` covers right to left on every device.
- Version 0.3.0 in `Cargo.toml`, the VS Code extension and the agent plugin.
- README for v0.3; the `[Unreleased]` section of the changelog closed as `[0.3.0]`; outdated notes of
  earlier handoffs marked as such.
- `docs/release.md` section 1 on the release build; what `release.yml` will run (the VSIX step has
  never run there) rehearsed locally.
- The rows of `docs/manual-checklist.md` still to do by hand, listed for the maintainer.

**Delivered**: the large title rules recorded on six devices (52 pt view, taller line in Arabic script),
the iOS 18 references of run 50475789815, 0.3.0 everywhere, README and changelog, the Noto license in the
archive, release notes cut from the changelog. See `docs/handoff/STAGE-16.md`.

**Done when**
- `cargo xtask conformance compare --fail-on-drift` passes on the references of the six devices, with
  no `*` entry for `L38_RightToLeft` in `accepted.txt`.
- fmt, clippy, `cargo test --workspace` and the JavaScript tests pass; a test checks that the changelog
  has a section for the workspace version and that the README names its archive.
- The release `swiftpeek.exe` is at most 20 MiB and passes `xtask budgets`; `xtask fuzz` finds nothing;
  `xtask dist` and `xtask vsix` write the files that `release.yml` attaches to the draft release.
- The handoff lists what is left to the maintainer: checklist rows, live acceptance, tag, publication.

Pushing, tagging and publishing need the maintainer's explicit OK (`docs/release.md`, sections 2 and 3).

## v0.4 — Modern SwiftUI as people and agents write it (stages 17–20)
0.3.0 never crashed on 528 files of real projects, but 152 of the 417 recent ones came out as a grey
placeholder. v0.4 has one goal: the modern SwiftUI that developers and AI agents write today (iOS 17 and
18, `#Preview`, `@Observable`, SwiftData, async loading) previews correctly. Baseline, causes and method:
`docs/real-code.md`.

**Priorities**, in this order when two things compete: the screens of `fixtures/agent-code/`; causes found
in several recent projects; causes found in one. Count files and projects, not diagnostics. Work on the
general cause, never on one project's names.

**Out of scope**: drawing UIKit, MapKit or web content; the network; sources of remote packages; APIs that
only old code uses, unless they cost a line in the registry; iOS 26 finishing touches; Windows on ARM.
MovieSwiftUI and ACHNBrowserUI stay in the survey as a regression check, not as a target.

**For every stage**: the golden rules hold (total stages, determinism, 20 MiB and startup budgets, an ADR
for architectural changes). New values must stay deterministic: fixed clock, seeded randomness, no disk and
no network. Where there is no Simulator reference, say "unverified" in the handoff.

**Parts** (one per conversation; a part that is too large is split again the same way):

| Part | Content |
|---|---|
| 18a | Data: `Data`, `JSONDecoder` / `JSONEncoder` + `Codable`, `Decimal`, `Measurement`, `DateFormatter` and friends, `NSLocalizedString`, `String.LocalizationValue`, `srand48` / `drand48`; `Logger`, `NSLock`, `Mutex`, `NotificationCenter`, `DispatchQueue`, offline `URLSession` |
| 18b | State: SwiftData in memory, `EnvironmentKey` and `@Entry`, `StateObject(wrappedValue:)`, Combine; then "Done when" of Stage 18 |
| 19a | Drawing: `rotationEffect`, `mask`, `blur`, `blendMode`, `Canvas`, `TimelineView`, `visualEffect`, preferences and anchors, `ModifiedContent`, `UIColor` and `UIImage` (+ `UIFont`, `AttributedString`, `Color.resolve`, `AnyShapeStyle`, `backgroundStyle`, `contentMargins`, `layoutValue`, `ContainerRelativeShape`) |
| 19b | Interaction (drag and drop, `viewAligned`, effect and haptic options, `PhotosPicker`), then the first causes of the survey; "Done when" of Stage 19 |
| 20a | Check on code never seen (12 screens of an agent that does not know SwiftPeek, 3 recent projects), general fixes only |
| 20b | Preparation of 0.4.0, push, green CI, local install updated, final report |

## Stage 17 — Real code: measure, find every preview, language faults (v0.4)
- `cargo xtask real-code`: fetch the pinned projects into `target/`, render the listed files in parallel,
  print the table of `docs/real-code.md`, rank causes by files and projects, compare with a baseline file.
  First check that it reproduces the 0.3.0 numbers. It needs the network, so it is not part of `cargo test`.
- `fixtures/agent-code/` in `cargo test`: no panic, diagnostics in a snapshot, goldens once a screen is right.
- Every preview is found: the files that the project index loses (Home Assistant), `previews` with
  `if #available`.
- Language: integer literals next to `%` and in mixed `Int` / `Double` expressions, `.member` lookup with
  the right contextual type, "not callable" values, `#if` inside modifier chains, supported modifiers
  refused on valid receivers, custom property wrappers with their projected value.
- A diagnostic is never drawn as the text of a screen.
- Cold open of a very large repository: measure alone, find what dominates, fix it if it is ours.

**Done when**: `xtask real-code` is committed with the reproduced baseline; no file of the sample with a live
preview answers "0 preview(s)"; each language case of `docs/real-code.md` has a test and passes.

## Stage 18 — Real code: data and state (v0.4)
- Foundation as screens use it: `Data`, `JSONDecoder` / `JSONEncoder` with `Codable` synthesis and the
  common strategies, `Decimal`, `Measurement`, `DateFormatter` and friends, `NSLocalizedString`,
  `String.LocalizationValue`, seeded `srand48` / `drand48`.
- SwiftData in memory: `@Model`, `ModelContainer`, `ModelConfiguration`, `modelContext` (insert, delete,
  save, fetch), `@Query` with sort and filter, `.modelContainer`, relationships as plain references.
- State: custom `EnvironmentKey` and `@Entry`, `StateObject(wrappedValue:)`, the Combine subset that view
  models use (`PassthroughSubject`, `CurrentValueSubject`, `sink`, `assign`, `onReceive`).
- Inert but harmless: `Logger`, `NSLock`, `Mutex`, `NotificationCenter`, `DispatchQueue.main` on virtual
  time, `URLSession` failing like a device that is offline.

**Done when**: ExpenseList, ProductCatalog and WeatherHome show their content, and adding an expense in the
first one updates the list; each data and state case of `docs/real-code.md` has a test and passes.

## Stage 19 — Real code: drawing and interaction (v0.4)
- `rotationEffect`, `mask`, `blur`, `blendMode`, `Canvas` (paths, text, images), `TimelineView` on virtual
  time, `visualEffect`, preferences and anchors, `ModifiedContent`, more `ContentUnavailableView` and
  toolbar forms.
- `draggable` / `dropDestination`, `scrollTargetBehavior(.viewAligned)`, options of symbol effects and
  haptics accepted without a warning, `PhotosPicker` drawn as its label.
- Colors and images that come through UIKit: `UIColor` initializers and system colors, `Color(uiColor:)`,
  `Image(uiImage:)` from project assets.
- Then whatever `xtask real-code` ranks first.

**Done when**: the twelve agent screens have no grey area, no error and no warning about a public SwiftUI
API, each one reviewed by eye and covered by a golden; cases added to the conformance harness for the new
drawing, recorded if a macOS run is possible.

## Stage 20 — Release v0.4 (v0.4)
- Held-out check, against overfitting: 12 new screens written by an agent that does not know SwiftPeek, and
  3 recent projects that are not in the baseline. Measure once, report as is, fix general causes only.
- Version 0.4.0, changelog, README and `docs/compatibility.md`; measured results and limits stated honestly
  in the README; `docs/release.md` section 1 on the release build; live acceptance.
- Distribution files ready to submit (Scoop, winget, an original icon for the extension and the plugin).

**Done when** (v0.4 as a whole)
- Recent projects: grey files at most **15 %** (36 % in 0.3.0) and clean files at least **35 %** (10 %). If a
  target is missed, the handoff lists the files left with their cause; the target and the sample do not move.
- The held-out screens: at least 10 of 12 right by eye. The held-out projects: results published as measured.
- Nothing lost: no drift in conformance, no golden changed without a reviewed reason, budgets met, fuzzing
  finds nothing.
- Everything is committed and CI is green. Tagging and publishing need the maintainer's explicit OK.

## Stage 21 — 0.4.1: the look of the window (v0.4)
Before a demo video, the window only: no change to the SwiftUI engine, no other feature.
- Names of the toolbar buttons on hover, and a confirmation when a screenshot is copied.
- A discreet disc under the cursor while the button is held on the screen.
- The window fits the monitor it is moved to.
- A realistic device frame: thin metal band with soft reflections, side buttons, clean island, soft shadow.

**Done when**: tests pass, budgets met, no Apple asset; the maintainer has seen it on screen before any tag.

## Stage 22 — 0.4.1: a device frame of real metal (v0.4)
Asked for by the maintainer after trying 0.4.1, before the public launch on X and Reddit. The device frame looks like an
object on the desk: metal with reflections and depth, credible side buttons, no Apple asset.

**Done when**: tests pass, budgets met; the maintainer has seen it before anything is pushed, tagged or published.

**Outcome (2026-12-24)**: approved.

## Stage 23 — 0.4.1: emoji and CJK text, release preparation (v0.4)
The launch on X and Reddit sends people to the README, and code written by agents is full of emoji: they must be drawn.
- Emoji in color, Chinese, Japanese and Korean, with the fonts installed with Windows: never copied, opened only when a
  character needs them, and read by the Windows side for engine crates that stay portable and without `unsafe` (ADR-0036).
- Sequences (skin tones, families, variation selectors, keycaps, flags), line breaks, and the Chinese, Japanese or Korean
  form of a character after the language of the preview.
- A diagnostic for a character that no font has.
- A demo GIF with the current device frame, and a README that can be understood in a few seconds.
- The checks of `docs/release.md` §1, the survey of real code, drafts of the release notes and of the launch posts.

**Done when**
- One screen with emoji, Chinese, Japanese and Korean is drawn without a "no glyph" box, the same in the window,
  `swiftpeek render` and MCP (with and without the window), in texts, fields, buttons, bars and charts.
- Tests and goldens read no system font: they use small fonts made for them. No golden without these characters changes.
- Budgets met in release with and without these characters on screen: 20 MiB, 300 ms, 50 MiB, 0 % idle.
- The survey of real code has no file in a worse class; every check of `docs/release.md` §1 is run or reported as not run.
- Nothing is pushed, tagged or published before the maintainer's explicit OK, asked separately for each step.

## Stage 24 — 0.4.2: fewer errors and grey areas on modern screens (v0.4)
Pure SwiftUI only, as agents (Claude, Cursor, Codex) write it: no UIKit, `Map`, web view or external library.
- The five to ten most frequent causes of errors and warnings in the surveyed code with the best ratio of impact to
  complexity, basic Markdown in `Text` among them.
- About fifteen realistic and varied app screens (`fixtures/app-screens/`), committed before any render or fix, then the
  visible defects they show.
- The same measures before (0.4.1) and after, on the survey, the earlier agent screens and the new ones.

**Done when**
- Tests pass; no surveyed file is in a worse class without an explanation; every new screen is read by eye before and after.
- Budgets met in release: 20 MiB, 300 ms, 50 MiB, 0 % idle.
- Nothing is pushed, tagged or published.

**Outcome (2026-12-25)**: the fifteen screens have no warning any more (14 before) and no known defect. The survey moves
little (modern: 41.7 → 42.4 % clean, 11.5 % grey; one file in a worse class, explained), what is left being mostly outside pure SwiftUI.
