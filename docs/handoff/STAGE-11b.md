# Handoff — Stage 11b: the harness runs, references committed, drifts measured

## Summary
SwiftPeek is now measured against real SwiftUI. With the maintainer's OK, the repository was
published on GitHub (`Michalogene/swiftpeek`, public, no tag and no release). The macOS
workflow *Conformance (iOS Simulator)* now builds the harness and runs it on iOS 18.6
(Xcode 16.4, `macos-15`). The references of both devices are committed in
`fixtures/conformance/`, and their report snapshots are reviewed.

The first run found far more drifts than one conversation can fix, so Stage 11 is split again:
**11b** (this part) delivers the running harness, the references, the confirmed device values
and the analysis below. **11c** fixes the drifts in the order given here.

## Delivered
- **Harness fixes** (the Swift sources compiled on the first try; the issues were in the
  build and in the measurement):
  - No app icon: XcodeGen's application preset asks `actool` for `AppIcon`, so the build failed.
    `ASSETCATALOG_COMPILER_APPICON_NAME` is now empty in `project.yml` (target level, because
    the preset overrides the project level), and `xtask` also clears it on the `xcodebuild`
    command line.
  - `xtask conformance run` makes `--out` absolute. `xcodebuild` runs in the harness
    directory, so a relative `target/conformance` put DerivedData in the wrong place.
  - Probes of an earlier fixture (a sheet still being dismissed) recorded into the next one:
    `hig/TouchTargets` got TopLayer's `sheet-button`. Probes now keep the generation of the
    fixture they were created for (`FrameRecorder.generation`). The runner dismisses any
    presented controller before switching, and waits 1.5 s instead of 0.25 s when a
    presentation is on screen.
- **References**: `fixtures/conformance/iphone-16-pro.json` and `iphone-se-3.json`, each with
  38 previews and 226 views (run 49347410909). Two runs gave identical frames, so the
  harness is deterministic. The report snapshots `recorded_iphone-16-pro` and
  `recorded_iphone-se-3` (crate `swiftpeek-conformance`) are blessed. The snapshot made on
  Windows is byte-identical to the report the macOS job wrote, apart from the corner-radius
  confidence changed afterwards.
- **Device values** (`crates/devices`, `docs/devices.md` source [7]): the simulator confirms
  every estimated or community value. 16 Pro: safe area 62/0/34/0, status bar 54, corner
  radius 62 (now **Measured**). SE 3: safe area 20/0/0/0, status bar 20, corner radius 0.
  UIKit bars: inline navigation bar 44 pt and large-title bar 96 pt below the status bar
  (y = 56.33 on the 16 Pro, 20 on the SE). The tab bar is 49 pt plus the bottom inset (83 on
  the 16 Pro). The toolbar is 49 pt above the bottom inset.
- **First CI run** (`ci.yml`, triggered by the push): Linux and Windows ran the whole
  suite for the first time. **The goldens passed on Linux.** Two tests failed and are fixed:
  - `setup::tests::targets_follow_the_environment` hard-coded `\` separators; it now joins
    the expected paths the way the code does.
  - `watcher_reports_debounced_changes` exposed a real race: the first
    `ReadDirectoryChangesW` was issued by the watcher thread after `watch()` returned, so a
    change made right after it was lost. `watch()` now waits (up to 2 s) until the first
    request is armed.

## Measured drifts (iOS 18.6; Δ = SwiftPeek − simulator)
Counts: 16 Pro 41 exact, 6 text, 179 drift; SE 41 exact, 7 text, 178 drift. Nothing is
missing on either side. Most drifts come from the first item; the rest are grouped by cause, in
the order 11c should fix them.

1. **Text height** (almost every text and every stack around it). SwiftUI uses SF Pro's
   metrics: ascender 1950, descender −494 per 2048 em, so `lineHeight` = 1.19336 × size
   (body 20.29). The *line pitch* of the text styles is the HIG leading (body 22 = 20.29 +
   `UIFont.leading` 1.71). The last line gets **no** leading:
   `height = ceil_px((n − 1) × pitch + lineHeight)`. Measured: body 1 line 20.33, 2 lines
   42.33, 3 lines 64.33, 5 lines 108.33 (@3x), 20.5 (@2x). Every style matches this rule
   (largeTitle 40.67, title 33.67, title2 26.33, title3 24, callout 19.33, subheadline 18,
   footnote 15.67, caption 14.33, caption2 13.33). `Font.system(size:)` has no leading
   (pitch = lineHeight): 20 pt → 24, 28 pt → 33.67. SwiftPeek today: the HIG pitch for one
   line too (body 22) and Inter's metrics for `system(size:)` (28 pt → 34). Fix in
   `crates/text` (`dynamic_type.rs` + `lib.rs`): position lines by the pitch, put each
   baseline at the SF ascender from the line top, and make the height
   `(n − 1) × pitch + 1.19336 × size`. The pixel ceiling belongs where sizes are rounded
   (`runtime/src/paint.rs` `ceil_px`). Glyphs stay Inter.
2. **Default spacing between two texts in a `VStack`**: 2 pt in SwiftUI (L01 `center-2`:
   512.5 + 20.33 + 2 = 534.83) against SwiftPeek's 8. Probably text-to-text spacing derived
   from the font metrics. Check other pairs (text/non-text stays 8) once item 1 is fixed.
3. **`padding(EdgeInsets(...))` ignored**: L04 `edge-insets` gets the default 16 pt on every
   side (SwiftPeek 54 high, simulator 40.33 = 4 + 20.33 + 16).
4. **Shapes in an `HStack`** (L09): `Circle` takes a square (80 × 80) and leaves the width to
   its siblings (`Capsule` 133 wide). SwiftPeek gives each shape an equal share (115.33).
5. **Lists**:
   - Inset-grouped margin depends on the width: row content x = 40 on the 16 Pro (20 pt card
     margin + 20 pt row inset), 32 on the SE (16 + 16). SwiftPeek uses 16 + 20 = 36
     everywhere. This matches UIKit's layout margins (20 on 390+ pt widths, 16 below).
   - Plain list (L24): rows start at x = 20 on the 16 Pro and 16 on the SE. The first row's y
     is 14 pt lower. A row's identifier frame is the full row content width
     (`inbox` 362 wide). A `Label` row is 27 high (icon line), not 22.
   - L30: header y +3; the `Color` row's colour is 36 high (SwiftPeek: 10). Section spacing
     and footer offsets follow once text heights are fixed.
6. **Sheet content is centred** (hig/TopLayer): a lone button in a `.sheet` sits in the
   middle of the sheet (y 448.83 on the 16 Pro, 346.25 on the SE). SwiftPeek puts it at the
   top (72).
7. **Toolbar items** (L27): navigation bar buttons are 28.33 high at y = 64.33 (16 Pro; nav bar
   at 56.33), and wider (+8). The scroll content below also moves once text is fixed.
8. **Symbols** (L26): image sizes differ by 0.7–6 pt (`heart.fill` bold 35.33 × 31.33,
   large `star` 28 × 26.67, `seal` 43.67). SF Symbol metrics per scale and weight are needed
   (`crates/symbols`).
9. **Controls** (L23): `Slider` is 31 high (28 in SwiftPeek), segmented 31 (32), small
   prominent button 39.67 × 28 (42 × 30).
10. **Lazy grid** (L25): everything is 82.17 pt higher in SwiftUI. Look at what precedes the
    grid in the fixture (title, scroll content inset) before changing the grid itself.
11. **`ignoresSafeArea`** (L12, L29): the 11a rule is **confirmed** for containers (L29
    `stack` exact at 0 0 402 × 874, children at the edges). In L12 the probe on
    `Color.ignoresSafeArea()` records the *safe-area* frame (0 62 402 × 778), while SwiftPeek
    reports the extended one. SwiftUI's geometry for a leaf that ignores the safe area keeps
    its layout frame; only the drawing extends. Decide in 11c whether the UI tree should
    report the layout frame (the probe's) or the drawn one (the HIG checks use visible
    frames).
12. **Small offsets** that should disappear with item 1: L18 (−1.67), L20 (±0.83), L21, L28
    (`unavailable` −1.02), L06 `fill` (+5 = 3 × 1.67).

Exact today: fixed frames (L05), system colours (L10), gradients (L11), aspect ratios (L17,
within 0.13), image assets (L22), ZStack alignment of non-text views (L03), the L29 container.

## Decisions and ADRs
- No new ADR. ADR-0016 still holds: the references are committed, the report snapshots track
  them, and the job reports without gating. The harness fixes are implementation details
  (`conformance/README.md` still describes the flow).
- Stage 11 is split into 11a / 11b / 11c (CLAUDE.md allows it); the ROADMAP gives 11c its
  "Done when".
- The harness iterations ran on a work branch (`stage-11b-harness`, pushed) and are squashed
  into the stage commit on `main`.

## Deviations from the plan
- No drift was fixed in 11b: the text fix moves almost every golden and layout snapshot, and it
  deserves a fresh conversation with the measurements above. The plan's "record the measured
  device values" is done; "fix the drifts" moves to 11c.

## Known issues / debt
- `main` on GitHub is at the 11a commit. The 11b commit is local until the maintainer allows a
  push (that push also runs CI and the conformance job on `main`).
- GitHub's macOS arm64 runners are sometimes saturated: one dispatch was never picked up
  ("not acquired by Runner"); a rerun worked. A full run takes about 16 minutes.
- Node 20 deprecation warnings on `actions/checkout@v4` and `actions/upload-artifact@v4`.
  Harmless today; bump the actions when v5 versions are standard.
- Stage 9/10 debts still open: v0.1.0 not published (tag local only), SignPath, W10 / W12 /
  W6b by hand, release size and budgets not re-measured (the CI `release budgets` job
  passed on GitHub's Windows runner).

## Metrics (Windows 11, Rust 1.100.0, 2026-12-14)
- Tests: **768 passed**, 2 ignored, 0 failed (`cargo test --workspace`). The recorded-reference
  test now checks two real reports. fmt and clippy `-D warnings` are clean.
- Conformance: 226 views per device; 16 Pro 41 exact / 6 text / 179 drift; SE 41 / 7 / 178.
- macOS job: ~16 min (build ~1 min, two simulators). CI (`ci.yml`) on GitHub: fmt, deny, fuzz
  smoke and release budgets green on the first run; clippy + test failed on Linux and Windows
  for the two tests fixed here.

## Pointers for Stage 11c
1. Text first (item 1). Change `crates/text`, then re-bless everything:
   `SWIFTPEEK_BLESS=1 INSTA_UPDATE=always cargo test -p swiftpeek-runtime`,
   `INSTA_UPDATE=always cargo test -p swiftpeek-conformance`, the lint `corpus_report`, and
   review the diffs. The recorded reports should then show most stacks as exact or text.
2. Then items 2–4 (small, local layout rules), then lists (5), sheets (6), toolbar (7),
   controls (9), symbols (8), grid (10). After each, re-bless and review the recorded
   reports: they are the measure of progress, and no new macOS run is needed unless a fixture
   changes.
3. If a fixture changes, rerun the workflow (`gh workflow run conformance.yml -f ios=18`,
   then download the `conformance` artifact) and replace both references.
4. Decide item 11 (L12 leaf frames), then consider `--fail-on-drift` with an allow-list of
   accepted drifts (for example text widths from Inter) so the macOS job can gate.
