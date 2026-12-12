# Handoff — Stage 5: Containers, lists, symbols & visual fidelity

## Summary
Typical screens now look like iOS. 1 310 SF Symbol names are drawn with Phosphor (MIT) and
Lucide (ISC) glyphs, compiled ahead of time by `cargo xtask symbols`. The iOS 18 metrics live in
an `ios18` theme module. Controls (pickers in every iOS style, slider, stepper, progress views,
gauges, date / color pickers, links, menus, custom `ButtonStyle`s…), lists (inset-grouped,
grouped, plain, with separators, badges and row options), lazy grids, scroll views with clipping
and offsets, and static system bars (inline / large titles, toolbars, search field, bottom bar,
tab bar, page-style `TabView`) are rendered. The whole corpus renders with **2 placeholders over
1 497 nodes (0.13 %)**, both expected (`18_half_typed` parse error, Swift Charts in
`20_dashboard_charts`); the "Done when" target is < 5 %. Every corpus screen was reviewed
visually against its `EXPECTED.md`; 7 new corpus goldens and 6 new layout fixtures were blessed
after review.

## Delivered
- **`crates/symbols`** (rewritten): embedded `data/symbols.bin` (≈ 588 KB: 1 310 names, 1 678
  glyphs as quantised outlines), table parsed once (corrupt data ⇒ empty table, never a
  panic), `resolve(name, bold)` with fallbacks (`Match::Exact | Approximate(name)`),
  `contains`, `names`, `count`; 6 tests.
- **`crates/symbols/mapping.txt`**: 622 explicit names (+ 688 derived `.fill` / `.circle` /
  `.square` / `.slash` variants), grouped by theme. Coverage report: `docs/symbols.md`
  (generated).
- **`xtask symbols`** (`xtask/src/symbols.rs`): SVG subset parser, arcs → cubics, Lucide stroke
  expansion (round caps / joins, regular 1.5 / bold 2.25), winding normalisation,
  quantisation, binary packing, report; `--check` (±1 quantum tolerance) and `--import
  <phosphor-pkg> <lucide-pkg>` (copies only the needed SVGs + licenses into
  `assets/symbols/`). 5 tests incl. `committed_symbol_data_is_up_to_date`.
- **`assets/symbols/`**: 1 653 vendored SVGs (Phosphor 2.1.1 regular/bold/fill, Lucide 1.91.0)
  with their `LICENSE` files (downloaded from registry.npmjs.org with the user's approval).
- **`crates/runtime`**
  - `theme.rs`: `Theme` / `IOS18` (list, button, control, bar metrics).
  - `compose.rs`: stack / spacer / padding / frame / background / overlay helpers.
  - `controls.rs`: `Button` (built-in styles, `.plain` vs `.borderless`, control sizes, custom
    `ButtonStyle` via `makeBody(configuration:)`), `Link`, `Menu`, `ShareLink`, `EditButton`,
    `PasteButton`, `RenameButton`, `Toggle` (switch, button style), `Label` (list icon column,
    icon-only / title-only), `TextField` / `SecureField` (`.roundedBorder`), `Picker` (menu,
    segmented, inline, wheel, navigation link), `Slider`, `Stepper`, `ProgressView` (linear,
    circular spinner, labels), `Gauge` (linear, circular capacity), `DatePicker`, `ColorPicker`,
    `ContentUnavailableView` (incl. `.search`), `TextEditor`, `DisclosureGroup`, `GroupBox`,
    `ControlGroup`, `LazyVGrid` / `LazyHGrid`, `.labelsHidden()`.
  - `list.rs`: `List` / `Form` styles (inset-grouped default, grouped, plain), sections with
    headers / footers, separators aligned with the label text, `listRowSeparator`,
    `listRowBackground`, `listRowInsets`, `badge`, `scrollContentBackground(.hidden)`, scroll
    offset and clip.
  - `bars.rs`: navigation bar (large / inline title, `navigationBarTitle` incl. display mode,
    toolbar placements leading / trailing / principal / cancellation / confirmation, bottom
    toolbar, `searchable` field), `TabView` (iOS 18 `Tab` incl. `.badge`, `.tabItem` + `.tag`,
    selection binding, filled symbol for the selected tab, badges, page style + index dots).
  - `views.rs`: dispatch only, plus `ScrollView` (axes, offset, clip), `NavigationLink`
    (chevron in lists), text, images, stacks, shapes.
  - `build.rs`: new environment (list / picker / toggle / progress / label styles, control
    size, labels hidden, secondary foreground style, bar context…), row options and toolbar
    side channels, `safeAreaInset(edge:spacing:)`, `Text(date, style: .time / .date)`.
  - `paint.rs`: mapped symbols as filled paths (`symbol.approximated` /
    `symbol.unmapped`), slider, linear progress, spinner, gauge ring (Bézier arcs and round
    caps from `sin_cos_turns`), scroll clip extended under the home indicator.
  - `lib.rs`: `Session::scroll(id, dx, dy) -> bool`, `Session::scroll_offset(id)`, offsets
    clamped after every render; new diagnostics.
- **`crates/layout`**: `Kind::Grid` + `GridSpec` / `Track` / `TrackSize` (fixed, flexible,
  adaptive); `Kind::Scroll { offset }` clamped; horizontal-only scroll views hug their
  content's height. 27 tests (+4).
- **`crates/render`**: `sin_cos_turns` (deterministic polynomial sine / cosine in turns).
- **`crates/interp`** (host API): `call_method`, `has_member`, `conforms_to`, `format_date`.
- **Fixtures & goldens**: `fixtures/layout/L23_Controls`, `L24_PlainList`, `L25_LazyGrid`,
  `L26_Symbols`, `L27_ToolbarInline`, `L28_TabsDark` (+ goldens, layout and AST snapshots);
  corpus goldens 03 settings, 05 todos, 07 tab app, 08 product grid, 13 cart, 15 music player,
  20 dashboard (dark); corpus 01 (light / dark), 19 and acceptance 02 re-blessed after review
  (new symbol glyphs, list separators, ids of background nodes).
- **Tests** (runtime, +6): scroll API (offset, clamping, refusal), controls without placeholders,
  custom button styles, tab views, list styles and row options, symbol diagnostics; the corpus
  test now asserts the < 5 % placeholder ratio.
- **Docs**: ADR-0009, `docs/symbols.md`, `docs/diagnostics.md` (`symbol.approximated`, removed
  the obsolete `view.partial`), ARCHITECTURE §4.4 / 4.5 / 4.7 / 4.8 status, THIRD_PARTY_NOTICES
  (bundled icons, kurbo in xtask), CLAUDE.md (`cargo xtask symbols`).

## Decisions and ADRs
| ADR | Decision |
|---|---|
| 0009 | Symbols compiled by `xtask` (kurbo) into committed quantised outlines, filled at runtime (no libm / stroke expansion on the drawing path), fallbacks with `symbol.approximated`; `ios18` theme as data; controls composed of view nodes + `Slider` / `Progress` / `Spinner` / `Ring` draws with deterministic Bézier arcs; lazy grids and clamped scroll offsets in the layout engine, offsets as session state; static system bars (behaviour in Stage 6). |

Other decisions:
- `kurbo` is a workspace dependency used only by `xtask` (it was already in the product tree
  through `vello_cpu`, pinned `=0.13.1`).
- `.buttonStyle(.plain)` keeps the label's own colors; `.borderless` and automatic buttons in
  lists / bars are tinted (matches iOS).
- A `Label` with the body font in a list row gets the 28 pt icon column and 12 pt spacing;
  smaller labels inside a row (captions) stay compact; list label icons take the tint unless a
  foreground style is set.
- `foregroundStyle(a, b)` paints `.fill` symbols with `b` (palette approximation: the knocked-out
  mark shows the background), e.g. the blue `checkmark.seal.fill` badge of corpus 04.
- Bottom toolbar: separate items spread across the bar, the views of one `ToolbarItemGroup` sit
  side by side from the leading edge, a single view is centred.

## Deviations from the plan
- Parts of Stage 6 were drawn early because the corpus needed them to reach the placeholder
  target: toolbars, `searchable`, the tab bar and page-style `TabView` are rendered
  **statically** (no tab switching, no search editing, no navigation pushes).
- `EXPECTED.md` discrepancies kept on purpose: corpus 14 section headers read "THURSDAY, JAN 1"
  (`.dateTime.weekday(.wide).month().day()` abbreviates the month in Foundation; EXPECTED says
  "January"); corpus 16 "Sign Out" stays leading-aligned like a real `Form` button (EXPECTED says
  centred).
- Emoji (corpus 09 "🥨", corpus 11 flags) render as `.notdef` boxes: no emoji fallback in
  deterministic mode, as EXPECTED.md anticipates (ARCHITECTURE §4.6).
- No release build / size report / long fuzz run this stage (the maintainer asked to avoid
  release builds); a 150 s debug fuzz run of the `render` target was done instead (see metrics).

## Known issues / debt
- `scaleEffect`, `rotationEffect`, `mask`, `blur`, `blendMode` still ignored
  (`view.unsupported-modifier`): corpus 15 artwork is not scaled down when paused.
- The symbol data is embedded uncompressed (≈ 0.6 MB); compressing it (e.g. delta + deflate
  through the existing `miniz_oxide`) is easy if the size budget tightens.
- Divider orientation comes from the direct parent stack only (a `Divider` wrapped in a frame
  inside an `HStack` is horizontal); the stepper uses a fixed hairline instead.
- `Menu`, `DatePicker`, `ColorPicker`, `Picker(.menu)` show their closed state only; wheels
  show 5 rows without perspective; `TextEditor` does not scroll.
- Hit testing still ignores clipping: content scrolled out of a `ScrollView` / `List` can be hit.
- `swiftpeek render --tree | head` panics on the closed pipe inside the CLI's `println!`
  (caught and reported as an internal failure); printing should ignore `BrokenPipe`.
- Linux goldens are still unverified (no remote / CI run).
- The background node of composed controls is identified as `<content id>|background`, so ids
  are long but stable.

## Metrics (Windows 11, Rust 1.100.0, debug unless noted)
- Tests: `cargo test --workspace` — 621 passed, 2 ignored (interp 462, runtime 18, layout 27,
  syntax 22 + 1 + snapshot suites, CLI 18, api 15, index 14 + 7, render 10, text 7, symbols 6,
  xtask 5, others 1–4); `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D
  warnings` clean; `cargo xtask symbols --check` up to date.
- Fuzz: `cargo xtask fuzz --seconds 150 --jobs 2 --target render` (debug build, seed
  1592614637): 27 048 inputs, 0 failures.
- Corpus: 21 screens, 1 497 nodes, 2 placeholders (0.13 %); acceptance 02 keeps its 2 expected
  placeholders (storefront image, `Map`).
- Timings: debug `swiftpeek render` of corpus 03 / 19 / 07 on iPhone 16 Pro @3x (evaluation,
  build, layout, paint, raster, PNG) 181–203 ms in debug; release was not measured this stage
  (Stage 4: 7–14 ms warm).
- Size: not measured (no release build); the symbol data adds ≈ 0.6 MB to the Stage 4
  11.23 MiB, still well within the 15 MiB budget.
- Goldens: `fixtures/goldens` 2.2 MB (13 corpus / acceptance, 28 layout images).
- Code: `crates/runtime` ≈ 8 600 lines, `crates/layout` ≈ 1 260 (+ tests), `crates/symbols`
  ≈ 350, `xtask/src/symbols.rs` ≈ 780.

## Pointers for Stage 6 (interactivity, state & navigation)
- Navigation: `bars.rs::navigation()` builds the bar from `self.nav_title`, `nav_inline`,
  `toolbar` and `search_prompt`, collected while the root is built; a navigation state machine
  (path, `navigationDestination(for:)`, back button with the previous title) should feed it
  the top screen instead of the root.
- Tabs: `bars.rs::tab_view()` picks the tab from the `selection` binding (or the first); tab bar
  cells are not tappable yet — make them write the binding (or a session-held selection when
  there is none).
- Scrolling: `Session::scroll` + `scroll_offsets` exist; Stage 6 adds momentum on the virtual
  clock and should make hit testing respect clips (`Rendered::hit_test`).
- Controls already know their bindings (`Picker` selection, `Slider` / `Stepper` value,
  `Toggle` isOn, `TextField` text): wire taps / drags / text editing to `write_binding`.
- `searchable(text:)` draws a static field; the text binding is not read yet.
- Keep the drawing path libm-free: arcs through `swiftpeek_render::sin_cos_turns`, curved
  outlines as filled paths (never vello curved strokes).
