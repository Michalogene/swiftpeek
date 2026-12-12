# Handoff — Stage 4: Runtime core, layout, text, render (headless)

## Summary
`swiftpeek render <file.swift>` now turns a preview into a PNG at the device's native scale
(iPhone 16 Pro @3x by default, iPhone SE 3rd gen @2x), with the iOS 18 status bar, Dynamic
Island and home indicator drawn by SwiftPeek, plus the UI tree as JSON (`--tree`) or the
laid-out view tree as text (`--layout`). The pipeline is interpreter values → resolved view
tree (environment, modifiers, `@State` by identity) → SwiftUI two-phase layout → display list →
vello_cpu raster (scalar level) → PNG. 22 layout fixtures and 4 corpus / acceptance screens
have reviewed, pixel-exact golden images and layout snapshots; taps work (corpus 01 counter,
corpus 19 toggle "Orders (6)" → "Orders (2)", acceptance 02 favorites); acceptance 02 shows the
220 pt rounded map placeholder. A warm release render of corpus 19 (evaluation + layout + raster) takes 7–14 ms, well under
the 50 ms budget.

## Delivered
- **`crates/runtime`** (≈ 5 200 lines incl. tests)
  - `tree.rs`: `ViewTree` / `ViewNode` (identity, name, props, layout `Kind`, `Draw`,
    priority, safe-area edges, tappable, intrinsic size), `Fill`, `ShapeKind`, `TextDraw`,
    text dump with frames (layout snapshots).
  - `build.rs` + `views.rs`: builder from interpreter values — user views through `body` with
    `@State` re-bound per identity path (`StateStore`, pruned each build), builder flattening
    (`TupleView`, `_ConditionalContent`, `ForEach` with `id:` identities, `Group`, closures),
    `Env` (scheme, font, foreground, tint, disabled, line limit, alignment, text case,
    tracking, underline/strikethrough, button style, image scale, list context), environment
    modifiers, wrapper modifiers (padding, frame, fixedSize, offset, aspectRatio,
    background/overlay incl. `in:` shapes and view builders, border, opacity, clipShape /
    clipped / cornerRadius, shadow, hidden, layoutPriority, ignoresSafeArea), views (Text incl.
    `+`, format styles and dates; Image assets and symbols; stacks; Spacer; Divider; shapes with
    fill/stroke/strokeBorder; Color, gradients, materials (approx.); Button styles; Toggle;
    Label; List/Form/Section inset-grouped; NavigationStack/View with large title;
    ScrollView; GeometryReader (second pass); TextField/SecureField; LabeledContent;
    NavigationLink; TabView first tab), placeholders that keep their modifiers.
  - `style.rs`: iOS 17/18 system colors light/dark, `ShapeStyle` resolution, gradients, unit
    points, alignments, edges, insets, shapes, fonts (`Font` styles, `.system(size:weight:design:)`,
    `.bold()`…) to `FontSpec`.
  - `paint.rs`: text measurement for layout (pixel-ceiled, height-limited lines with "…"),
    painting in tree order (backgrounds before their base), shapes, text runs + decorations,
    images, basic symbols (plus, minus, xmark, checkmark, chevrons, circle, square; neutral glyph
    otherwise), switch, placeholder (fill, diagonals, label), opacity/clip layers, shadows.
  - `chrome.rs`: status bar, Dynamic Island, home indicator from the device profile.
  - `json.rs`: deterministic UI tree JSON. `assets.rs`: `*.imageset` catalog scan (best PNG
    scale, lazy decode, ≤ 16 MiB). `check.rs`: fuzz invariants (`check_render`).
  - Public API: `Session::{open, open_with, render, tap, options, output}`, `Rendered`
    (`tree`, `frames`, `list`, `frame`, `diagnostics`, `layout_dump`, `ui_tree_json`,
    `hit_test`), `RenderOptions`, `Scheme`, `Assets`, `render_preview`, `ui_tree`.
- **`crates/layout`**: geometry (`Size`, `Point`, `Rect`, `Insets`, `Proposal`, alignments,
  `Edges`), `Kind`s, `Tree`, `Measure`, `Screen`, `layout()` / `size_that_fits()`; stacks with
  priority groups, flexibility order and the spacer refinement; flexible frames; baselines;
  safe areas; pixel rounding; 23 tests.
- **`crates/text`**: parley with the bundled Inter 4.1 variable font only; Dynamic Type
  "Large" table, SF-like tracking, weight/opsz axes, synthesized italic, tabular digits, line
  limit with "…", layout cache; 7 tests.
- **`crates/render`**: display list, vello_cpu raster at `Level::fallback()` single-threaded,
  continuous corners, platform-independent ellipses/corners/strokes/shadows (`shadow.rs`),
  images, gradients, layers, PNG encode/decode, frame diff; 9 tests.
- **`crates/interp`**: public host API (`host.rs`: `view_body`, `call_closure`,
  `read_binding`/`write_binding`, `state_cells`/`with_state_cells`, `for_each_items`,
  `row_identity`, `describe_value`, `read_member`…); view modifiers on an `Opaque` value build
  `View` natives (placeholders keep their modifiers; two interp snapshots re-blessed after
  review: acceptance 02 and corpus 20 now show `.frame(height: 220)` / `.clipShape` under the
  placeholder); `init` natives expose their arguments as properties (`CGSize.width`,
  `GeometryProxy.size`).
- **CLI**: `swiftpeek render [-o out.png] [--preview N] [--device id] [--dark] [--no-chrome]
  [--tree] [--layout] <file>`; diagnostics and timing on stderr. 3 new e2e tests.
- **Fixtures & goldens**: `fixtures/layout/L01…L22` (+ `Assets.xcassets/checker.imageset`,
  a generated checkerboard), `fixtures/goldens/layout/*.png` (iPhone SE, L19 in dark),
  `fixtures/goldens/corpus/*.png` (corpus 01 light + dark, corpus 19, acceptance 02 on iPhone
  16 Pro), insta layout snapshots in `crates/runtime/src/snapshots/`.
- **Fuzzing**: `cargo xtask fuzz --target render` (and in `all`).
- **Assets**: `assets/fonts/inter/InterVariable.ttf` + `LICENSE.txt` (OFL 1.1, rsms/inter v4.1,
  downloaded with the user's approval).
- **Docs**: ADR-0008, `docs/diagnostics.md` (rendering codes), ARCHITECTURE §4.4–4.8 status,
  THIRD_PARTY_NOTICES (new crates, Inter), CLAUDE.md commands, ROADMAP, fuzz README.

## Decisions and ADRs
| ADR | Decision |
|---|---|
| 0008 | Resolved `ViewTree` mirrored 1:1 by the layout tree; environment resolved while building, layout/drawing modifiers as wrapper nodes; `@State` by identity path; placeholders keep modifiers; stack refinement "finite flexibility before spacers"; `GeometryReader` second pass; Inter-only text; display list + vello_cpu scalar; **no libm transcendental on the drawing path** (Bézier ellipses/corners, even-odd stroke rings, own Gaussian shadows); chrome drawn by SwiftPeek. |

Other decisions:
- Goldens are pixel-exact (no tolerance). Layout fixtures render on iPhone SE @2x to keep
  goldens small (≈ 30–130 KB); corpus screens on iPhone 16 Pro @3x.
- The display corner mask and the bezel are not part of the frame (the window draws them,
  Stage 8); screenshots are full rectangles.
- `background(Color)` extends into the safe area like SwiftUI's
  `background(_:ignoresSafeAreaEdges:)`.
- Rendering diagnostics have no source range yet (identity → source mapping is Stage 7).

## Deviations from the plan
- **Linux goldens not verified locally**: there is no WSL/Docker on the maintainer's machine
  and no git remote, so CI has never run. The renderer was made libm-free on purpose (ADR-0008
  §7); the remaining risk is glyph flattening (`powf` in vello's segment count). If
  `ubuntu-latest` differs, `target/golden-failures/` holds the actual images: compare, then
  either remove the source of the difference or keep per-OS goldens (never a tolerance without
  an ADR).
- Symbols are drawn as simple strokes or a neutral glyph until the Stage 5 mapping.
- Fonts: only Inter (no Source Serif / JetBrains Mono / Nunito yet, no subsetting/compression,
  no emoji/CJK fallback): `.rounded`, `.serif`, `.monospaced` fall back to Inter.
- The `ios18` chrome theme module of ARCHITECTURE §4.4 is still inline in `views.rs` /
  `chrome.rs` (list, navigation, buttons); Stage 5 should move it into a theme module.

## Known issues / debt
- Text `""` measures 0 × 0 (SwiftUI may reserve a line height); `Text` in a `frame(height:)`
  truncates lines that do not fit, but `minimumScaleFactor`, `truncationMode` and
  `allowsTightening` are ignored.
- `ScrollView` content is not clipped and has no scroll offset; `List` / `Form` are a
  static inset-grouped approximation (no plain style, no swipe actions, no row separators
  insets per accessory); `TabView` shows its first tab without a tab bar.
- `mask`, `blendMode`, `blur`, `rotationEffect`, `scaleEffect`, `overlay` with multiple
  alignments per child, `alignmentGuide`, `ViewThatFits`, `Grid`, lazy grids are not supported
  (`view.unsupported-modifier` / placeholder).
- Materials are approximated by translucent system fills; angular gradients by linear ones.
- Image assets: PNG only (no PDF/SVG/HEIC), no `Color` assets (`asset.missing`, gray).
- Hit testing ignores clipping and z-order beyond "innermost tappable".
- The interp `tree.rs` text tree and the runtime builder duplicate some knowledge of views;
  the interp tree stays the `eval` debug format.

## Metrics (Windows 11, Rust 1.100.0, debug unless noted)
- Tests: `cargo test --workspace` — 600 passed, 2 ignored (interp 462, runtime 12 suites
  covering 22 layout fixtures + 4 corpus/acceptance goldens and layout snapshots, layout 23,
  syntax 22 + 1 + snapshot suites, CLI 18 (3 new render e2e), api 15, index 14 + 7, render 9,
  text 7, others 1–4); `cargo fmt --check` and `cargo clippy --workspace --all-targets -D
  warnings` clean.
- Timings (`cargo run --release -p swiftpeek-runtime --example bench`, release build without
  LTO in `target/bench`, corpus 19 on iPhone 16 Pro @3x): evaluation + render warm 7–14 ms, of
  which raster 6–12 ms; cold `Session::open` ≈ 34 ms (dominated by the one-time parse of the
  API registry); PNG encode (`Compression::Fast`) 2.5–5 ms. Goldens are written with
  `encode_png_compact` (smaller files, not on the hot path).
- Size: `cargo xtask size-report target/release/swiftpeek.exe --budget-mb 15` — 11.23 MiB
  (release, LTO), within the 15 MiB budget; the bundled Inter variable font is the largest
  new item.
- Fuzz gate: `xtask fuzz --seconds 600 --jobs 2 --target render` (release, seed 1592614637):
  220 573 inputs, 0 failures, ≈ 360 inputs/s (each input is parsed, evaluated, built, laid
  out, painted and rasterized on iPhone SE; frames, image size, determinism and taps checked
  on one input in eight).
- Code: `crates/runtime` ≈ 5 250 lines, `crates/layout` ≈ 1 960, `crates/render` ≈ 1 370,
  `crates/text` ≈ 700 (all including unit tests); 69 new crates in `Cargo.lock`, all
  MIT/Apache-2.0/Zlib/Unicode-3.0 (checked with `cargo metadata` against `deny.toml`;
  cargo-deny itself is not installed locally).

## Pointers for Stage 5 (containers, lists, symbols & visual fidelity)
- Start from `crates/runtime/src/views.rs`: `list()`, `button()`, `toggle()`, `navigation()`
  hold the iOS 18 metrics; move them into a theme module (`ios18`) as planned.
- SF Symbols: `paint.rs::symbol()` is the drawing hook and emits `symbol.unmapped`; the
  mapping table belongs in `crates/symbols` (Phosphor MIT / Lucide ISC, compiled to path data
  at build time). Symbol sizes come from `build.rs::symbol_node()` (font size × 1.1 × image
  scale).
- `ScrollView` needs clipping and an offset; `List` plain style, separators, accessories;
  `Picker`, `Slider`, `Stepper`, `ProgressView` are placeholders today.
- Visual review: render corpus screens with `swiftpeek render --layout` and compare with each
  `EXPECTED.md`; add goldens with `SWIFTPEEK_BLESS=1` once reviewed.
- Keep the drawing path libm-free (no kurbo arcs or curved stroke expansion, no vello blurred
  rects) or the Linux goldens will drift.
- Check the first CI run on `ubuntu-latest` for golden differences (see deviations).
