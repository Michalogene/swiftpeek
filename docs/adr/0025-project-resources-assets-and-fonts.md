# ADR-0025 — Project resources: asset catalogs, vector images and project fonts

- Status: accepted (Stage 14a)
- Date: 2026-12-17
- Amends: ADR-0008 (a fill rule on paths), ADR-0003 (fonts other than the bundled faces)

## Context
Real projects draw with their own resources: `Assets.xcassets` color sets (light and dark),
image sets in PNG, SVG or PDF (often marked as templates), the Swift symbols Xcode generates
for them (`Color(.brand)`, `Image(.logo)`, `.foregroundStyle(.brand)`), and fonts shipped in
the target (`Font.custom("Brand-Bold", size:)`). Until Stage 13 SwiftPeek decoded only PNG
image sets: every color asset rendered gray, vectors were placeholders and every custom font
was drawn with Inter and its SF calibration (tracking table, SF line height).

Stage 14 is split: **14a** project resources (this ADR); **14b** SwiftPM / Xcode target
discovery, target resources outside catalogs and performance on large projects; **14c**
several sessions and windows.

## Decisions

### 1. Asset catalogs: what is read
`Assets::scan(root)` walks the project (depth 8; hidden, `build`, `DerivedData`, `target`,
`node_modules`, `Pods`, `Carthage` skipped) and reads every `*.xcassets`:
- Folders with `"provides-namespace": true` prefix their sets (`Icons/star`); other folders
  are transparent. Sets with other extensions (`.appiconset`, `.symbolset`…) are ignored.
- **Image sets**: entries of idiom `universal` or `iphone` (others ignored); appearance
  `luminosity` light / dark / any; the highest scale wins (a single-scale vector wins over
  bitmaps). `template-rendering-intent: template` draws in the foreground style;
  `.renderingMode(.original | .template)` overrides it.
- **Color sets**: components as floats (`"0.5"`), 8-bit integers (`"128"`) or hexadecimal
  (`"0x80"`), `srgb`, `extended-srgb`, `display-p3`, `gray-gamma` and `extended-gray`
  spaces, and references to system colors (`"reference": "systemOrangeColor"`). The high
  contrast variants are ignored; **Display P3 is drawn as if it were sRGB** (an sRGB entry
  of the same appearance is preferred). Colors resolve per scheme exactly like the system
  colors (`StyleCtx`), so dark mode and the scheme override follow them.
- Lookups are exact, then ASCII case-insensitive (Xcode accepts both on a case-insensitive
  file system).
- **JPEG and HEIC are not decoded** (`asset.unsupported`, placeholder): the candidate decoder
  (`zune-jpeg`) uses SIMD paths whose output must first be proven identical on every machine
  (ADR-0004's lesson). Decision deferred to 14b with loose target images.

### 2. `swiftpeek-vector`: own SVG and PDF readers
A new engine crate (`crates/vector`, `#![forbid(unsafe_code)]`) turns an SVG file or the
first page of a PDF into a `VectorImage`: fills (nonzero or even-odd) and strokes of paths in
solid colors or linear / radial gradients, with opacity groups, in a fixed size in points.
- **SVG**: an own total XML reader (entities, CDATA, comments; 200 000 elements, depth 128),
  `viewBox` + `preserveAspectRatio`, presentation attributes < `<style>` type / class / id
  rules < `style`, `use` / `symbol` / nested `svg`, gradients with `href` chains, units and
  transforms, all path commands (packed arc flags included), CSS colors. Clip paths, masks,
  filters, dashes, text, embedded images and patterns are ignored and reported in the
  image's notes (`asset.approximated`, info).
- **PDF**: an object scanner that does not trust the cross-reference table (objects are found
  by scanning, object streams and XRef streams included), the page tree with inherited
  `MediaBox` / `CropBox` / `Resources` / `Rotate`, `FlateDecode` / `ASCIIHex` / `ASCII85`
  streams, the path, color (gray, RGB, CMYK), graphics state (`ca`, `CA`, `LW`) and Form
  XObject operators. Text, images, shadings and soft masks are notes.
- **Why not `resvg`/`usvg` or a PDF crate**: `usvg` brings `roxmltree`, `svgtypes`, `fontdb`,
  `rustybuzz` and image decoders for features previews do not need (an estimated several
  hundred KiB of release code, not measured, plus system font loading); the PDF crates (`lopdf`, `pdf`) pull in `nom`/`flate2` and
  much more than Xcode's single-page vector assets use. The own readers are about 3 400 lines
  with their tests and need no new crate.
- **Determinism**: arcs, rotations and gradient angles use polynomial `sin_cos`, `tan` and
  `atan2` (`geom.rs`), never libm (ADR-0008). The runtime flattens vector strokes to lines
  (≈ 4 segments per point, at most 256 per curve) so `kurbo` strokes only lines with butt or
  miter joins, which need no trigonometry.
- **Limits**: 16 MiB per file, 500 000 drawing items, PDF nesting depth 64, inflated streams
  64 MiB; a damaged file yields a partial image or an error, never a panic.

`swiftpeek_render::Shape` gains `EvenOdd(Vec<PathEl>)`, a path filled with the even-odd rule.

### 3. Generated asset symbols
Xcode generates `ColorResource` / `ImageResource` static members named in lower camel case
(words split on non-alphanumerics and case changes, a trailing `Color` / `Colour` / `Image`
dropped, a leading digit escaped with `_`): `brand-accent` → `.brandAccent`, `SurfaceColor`
→ `.surface`, `URLIcon` → `.urlIcon`. `Assets::symbols()` computes them and the interpreter
resolves them as a fallback of static member lookup (`Interp::asset_static`): on `Color`,
`UIColor`, `ColorResource` and `ShapeStyle` (and in an implicit `.member` position) they are
colors, on `ImageResource`, `UIImage` and `Image` they are image names. A user declaration of
the same name wins. Generating a virtual Swift file was rejected: user `init(_:)` extensions
on `Color` shadow the native initializers and recurse.

### 4. Project fonts
Every `.ttf`, `.otf` and `.ttc` of the project outside catalogs (sorted, 32 MiB per file,
96 MiB and 512 faces in all) is read with `read-fonts` into a `FontTable`: family, PostScript
and full names (English first), weight class, italic, and the `hhea` ascender / descender /
line gap. `Font.custom(name, size:)` finds a face by PostScript or full name, then by family
(the regular upright face closest to 400), then loosely (case, spaces, `-`, `_` ignored).
- The faces are registered in the text system (`TextSystem::set_project_fonts`) and a
  `FontSpec` carries the chosen `FaceId`; text in a project face is shaped with that family
  first and the bundled faces as fallback for missing glyphs, uses the face's own line height
  and ascent, its weight axis only (`wght`), and **no SF calibration**: neither the SF Pro
  tracking table nor `inter_tracking` applies.
- A name of a font family that ships with iOS (`Avenir-Heavy`, `Helvetica Neue`, `Georgia`…:
  Apple's fonts cannot be bundled) is drawn with Inter and reported as `font.substituted`
  (info); any other unknown name is drawn with Inter too, as `font.missing` (warning). Unreadable font files are listed by
  `Assets::unreadable_fonts`.

### 5. Dependencies
`read-fonts =0.47.0` (default features off, `std`) and `fdeflate =0.3.7` become direct
dependencies (of `swiftpeek-text` and `swiftpeek-vector`). Both were already in the release
binary with these versions and features (through `parley`/`fontique` and `png`): no new code is
downloaded, and the size growth is our own code only (handoff 14a for the numbers).

### 6. Diagnostics
`asset.unsupported` (warning: an asset exists but cannot be drawn — JPEG, HEIC, unreadable
file), `asset.approximated` (info: a vector image drawn without some of its features),
`font.missing` (warning), `font.substituted` (info); `asset.missing` now covers color assets
as well ("…renders gray").

## Consequences
- The CLI, the MCP server and the window app see project resources with no option; the window
  app's watcher reloads on font changes too.
- The fuzzer gains `--target assets` (mutated SVG, PDF, PNG, `Contents.json` and fonts written
  into a one-catalog project and rendered; `swiftpeek_runtime::check::check_assets`).
- Not modelled: high-contrast and wide-gamut colors, per-device idioms other than iPhone,
  symbol sets (`.symbolset`), data sets, image slicing (`resizing`), on-demand resources,
  `Bundle.module` lookups (14b), JPEG / HEIC (14b).
