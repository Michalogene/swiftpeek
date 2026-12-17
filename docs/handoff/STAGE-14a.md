# Handoff — Stage 14a: asset catalogs, vector images and project fonts

## Summary
Stage 14 (Real projects at scale) is split in three: **14a** project resources (this part),
**14b** SwiftPM / Xcode target discovery, target resources and performance on large projects,
**14c** several sessions / windows. 14a makes previews draw with a project's own resources:
color sets in light and dark, PNG / SVG / PDF image sets, the Swift symbols Xcode generates for
them, and fonts shipped in the target (`Font.custom`), which now bypass the Inter / SF
calibration. The conformance screenshot handshake is fixed on both sides (app and host).
Decisions are in **ADR-0025**.

## Delivered
- **Asset catalogs** (`crates/runtime/src/assets.rs`, rewritten): `Assets::scan` walks the
  project (depth 8, build / hidden directories skipped) and reads every `*.xcassets`:
  - namespaces (`provides-namespace` → `Icons/star`), app icon and other sets ignored;
  - **color sets**: float, 8-bit and `0xHH` components, gray and RGB spaces, system color
    references (`systemOrangeColor` → `systemOrange`), light / dark / any; high contrast ignored,
    Display P3 drawn as sRGB (an sRGB entry is preferred); resolved per scheme in `StyleCtx`
    like the system colors (`Color("X")`, `UIColor(named:)`, `Color(uiColor:)`);
  - **image sets**: universal / iPhone idioms, appearances, highest scale, template rendering
    intent; PNG (raster), SVG and PDF (vector, drawn sharp at any size); JPEG / HEIC reported;
  - lookups exact then case-insensitive; image loads cached per (name, scheme).
- **`renderingMode(.template | .original)`** on rasters (tinted copy, original kept) and vectors
  (tint = the foreground style).
- **Generated asset symbols**: `Assets::symbols()` (Xcode's lower camel case rules,
  `symbol_name`), resolved by the interpreter as a fallback of static members
  (`Interp::asset_static`): `Color(.brandPrimary)`, `Color.highlight`, `.foregroundStyle(.brandAccent)`,
  `Image(.logo)`, `UIImage(named:)`.
- **`swiftpeek-vector`** (new engine crate, ~3 400 lines with tests): own total XML reader and
  SVG interpreter (viewBox / preserveAspectRatio, CSS rules, `use` / `symbol`, gradients with
  `href` chains, every path command, CSS colors); own PDF object scanner (no trust in xref,
  object and XRef streams, page tree inheritance, Flate / ASCIIHex / ASCII85, path / color /
  graphics state / Form XObject operators); unsupported features are notes
  (`asset.approximated`). Polynomial trigonometry (ADR-0008); limits on size, items, nesting.
- **Render**: `Shape::EvenOdd` (even-odd fill rule); the runtime paints vectors scaled into the
  image frame with strokes flattened to lines (`paint.rs`).
- **Project fonts** (`crates/text/src/project.rs`): `FontTable` reads `.ttf` / `.otf` / `.ttc`
  files with `read-fonts` (names, weight class, italic, `hhea` metrics); faces are registered
  in parley / fontique; `FontSpec.face: Option<FaceId>`; text in a project face uses the
  face's line height and ascent, its `wght` axis only and **no SF tracking / `inter_tracking`**;
  the bundled faces remain the glyph fallback. `Font.custom` resolves by PostScript, full,
  family (regular upright face) or loose name.
- **Diagnostics**: `asset.unsupported` (warning), `asset.approximated` (info), `font.missing`
  (warning), `font.substituted` (info, iOS system font families); `asset.missing` covers color
  assets (`docs/diagnostics.md`).
- **API**: `UIColor(named:)` in the SwiftUI interface.
- **Window app**: the watcher reloads on font file changes too (`ttf`, `otf`, `ttc`).
- **Conformance handshake fix** (`conformance/harness/Sources/Glass.swift`, `Screenshot`, and
  `xtask/src/conformance.rs`, `take_screenshots`): a hosted run (`SWIFTPEEK_DEVICE` set) waits
  up to 120 s for the host's answer (8 s for manual runs); before writing the request the app
  lays out its windows and flushes Core Animation; on a timeout it withdraws the request before
  the screen changes and logs it; the host discards a screenshot whose request disappeared while
  it was being taken. Root cause in run 49892977594: the app gave up after 8 s while
  `simctl io screenshot` was still busy, so every later image showed the next screen.
- **Fuzzing**: `xtask fuzz --target assets` (also one input in eight of `all`): mutated SVG,
  PDF, PNG, image set / color set `Contents.json` and font files (seeds `fixtures/projects/`,
  XML / PDF / JSON token dictionary) written into a one-catalog project under
  `target/fuzz-work/` and rendered light and dark (`swiftpeek_runtime::check::check_assets`);
  `--replay` recognizes `.svg`, `.pdf`, `.png`, `.ttf`, `.colorset.json`, `.imageset.json`.
- **Fixture** `fixtures/projects/BrandApp` (SwiftPM layout): `BrandCard.swift` uses every
  feature; resources generated deterministically by `fixtures/projects/tools/make_brand_app.py`
  (the "Peek Test" fonts — a tiny geometric face written for the tests, MIT OR Apache-2.0 — a
  light / dark @2x PNG and a FlateDecode PDF); SVGs and `Contents.json` written by hand. No
  Apple file.
- **Tests**: `crates/runtime/src/project_tests.rs` (11: scan, color sets, image sets, symbol
  names, broken resources, the card light and dark, `renderingMode` and symbols inline,
  goldens `fixtures/goldens/projects/brand-card-{light,dark}.png`, determinism, the fuzz check
  on fixtures and garbage); `crates/vector/src/tests.rs` + module tests (17); text tests for
  project fonts (3 new); syntax snapshots of the two new Swift files; watcher test extended.

## Decisions and ADRs
- **ADR-0025** — project resources: what is read from catalogs, own SVG / PDF readers instead
  of `usvg` / PDF crates, the symbol rules and their interpreter hook, project font metrics and
  calibration bypass, the two direct dependencies, the new diagnostics.
- Symbols are resolved natively (not a generated Swift file): user `init(_:)` extensions on
  `Color` would shadow the native initializers.
- A font of an iOS family (`Avenir-Heavy`…) is a substitution (info), not a missing font.

## Dependencies (lightness rule)
- `read-fonts =0.47.0` (default features off, `std`) — direct dependency of `swiftpeek-text`;
  already linked through parley / fontique with these features.
- `fdeflate =0.3.7` — direct dependency of `swiftpeek-vector` (PDF `FlateDecode`); already
  linked through `png`.
- No crate is downloaded that was not in the release binary before (`Cargo.lock` only gains the
  two edges and the new workspace crate).

## Deviations from the plan
- The stage was split (14a / 14b / 14c); target discovery, loose resources and performance move
  to 14b, several sessions / windows to 14c (ROADMAP updated).
- The handshake fix is in `Glass.swift` (where `Screenshot` lives) and the xtask host, not in
  `Runner.swift`, which only calls `Screenshot.request`. It is **not run yet**: macOS only.
- JPEG / HEIC stay undecoded (deferred to 14b with loose target images).

## Known issues / debt
- Display P3 colors are drawn as sRGB (slightly less saturated than on device); high-contrast
  variants and idioms other than iPhone are ignored.
- SVG: no clip paths, masks, filters, dashes, text, patterns or focal radial gradients; PDF: no
  text, images, shadings, soft masks or dashes (all reported as `asset.approximated`).
- `Bundle.module` / resources outside catalogs (loose PNGs in a target) are not looked up yet;
  `Image("name", bundle:)` ignores the bundle.
- `Font.custom` with an iOS system family draws Inter (Apple's fonts cannot be bundled); the
  `--font-dir` opt-in of ARCHITECTURE §4.6 is still not implemented.
- `Assets::scan` runs at every `open_preview` (engine) and once per CLI render: fine for
  the fixture, to measure on large projects in 14b (cache by modification time).
- Still open from 13d: prominent confirmation items, the bottom toolbar inside a `TabView`,
  per-OS device profiles, the `swiftpeek.exe app` process sometimes outliving a test run, chart
  calibration, the interpreter `Double((i * 37) % 11 + 2)` fault, the Node 20 deprecation.

## Metrics (Windows 11, Rust 1.100.0, 2026-12-17)
- Tests: **880 passed**, 2 ignored, 0 failed (849 in 13d). fmt and clippy `-D warnings` clean.
- Fuzz: `xtask fuzz --target assets --seconds 120 --jobs 2`: 7 987 inputs, 0 failures (66/s).
- Goldens: 2 new images (`projects/brand-card-light`, `-dark`), reviewed; no existing golden or
  snapshot changed (`degradation_fixture` now reports `asset.missing` instead of
  `view.unsupported` for `Image(uiImage: UIImage(named: "avatar")!)`: the initializer is now
  rendered and the asset is genuinely missing).
- Release `swiftpeek.exe`: **15 974 400 bytes (15.23 MiB)**, budget 20 MiB (ADR-0023);
  **+338 944 bytes (+331 KiB, +2.2 %)** over 13d (15 635 456): `swiftpeek-vector`, the asset
  catalog reader and the project font code; the two "new" direct dependencies were already
  linked, so no third-party code was added.
- Timing (release CLI, whole process, iPhone 16 Pro @3x): `render BrandCard.swift` 85–90 ms
  (scan, two fonts registered, SVG / PDF / PNG decoded, raster) vs 76–82 ms for
  `corpus/01_counter` — the resources cost under 10 ms.

## Pointers for Stage 14b (targets, target resources, performance)
1. Target discovery: parse `Package.swift` (the interpreter can evaluate the manifest's literal
   `Package(...)` value, or a dedicated reader over the AST) and `.xcodeproj/project.pbxproj`
   (an old-style plist: own small reader) to know a file's target, its sources and resources;
   scope `ProjectIndex` and `Assets::scan` to that target (today: the directory of the file).
2. Target resources: `resources: [.process("Resources")]`, loose images (`Image("photo")` from a
   PNG in the target), `Bundle.module`; decide JPEG (`zune-jpeg` scalar-only? measure size and
   prove determinism, or keep the placeholder).
3. Performance: a generated large project (hundreds of files, a big catalog, several fonts),
   measure index / scan / first render / hot reload in release, set a budget, cache the asset
   scan by modification time (the window app re-scans on every reload).
4. Before the next conformance run (`gh workflow run conformance.yml -f ios=26 -f
   runner=macos-15-intel`), check the new handshake in the log (`timed out` / `came too late`
   lines) and that the gallery screenshots show the galleries. A device run may now wait up
   to 120 s per screenshot; the per-device `--timeout` (600 s by default) still bounds it.
5. Commits 13d (d33525a) and 14a are local only: push only with the user's OK. Never commit
   simulator screenshots or Apple files.
