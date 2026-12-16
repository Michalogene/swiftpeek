# Handoff — Stage 12c: L31–L35 and SF Symbol metrics recorded, drifts fixed

## Summary
12c closes Stage 12. The conformance job could not get a `macos-15` arm64 runner a fifth time
(run `49827337006`), so the workflow gained a `runner` input and, with the maintainer's OK,
the 12b commit and the workflow change were pushed and the job ran on `macos-15-intel` (run
`49831476357`, iOS 18.6, Xcode 16.4). The Intel simulator reproduced the 38 previously
recorded previews byte for byte; the new references add L31–L35 and the SF Symbol table.
L33–L35 were already right. The L31 drifts showed that both 12a hypotheses were wrong: a
horizontal scroll view is served *first* in its stack. Symbols are now sized from the recorded
metrics instead of the 1.1× square. Both devices have **0 drift**.

## Delivered
1. **References**: `fixtures/conformance/iphone-16-pro.json` and `iphone-se-3.json` re-recorded
   (47 previews each, plus `symbols`: 1 310 names at 100 pt, 150 weight × scale variants).
2. **Stack rule** (`crates/layout/src/lib.rs`, ADR-0019 §1): a horizontal-only scroll view in
   a vertical stack (through padding / background / overlay / offset) is a tier served before
   every other child of its priority, with a share counted over the whole priority group.
   Ties keep their source order (the 12a last-first order is reverted; no reference needs it).
3. **Lazy stacks** (ADR-0019 §2): a lazy stack's length along its axis is rounded up to whole
   points (L31 "Lazy stacks": 21 pt for a 20.33 pt text, 33 pt for a 32.67 pt one).
4. **SF Symbol metrics** (ADR-0019 §3): `cargo xtask symbols` writes
   `crates/symbols/data/metrics.txt` (35 KB, numbers only: 1 014 names iOS knows + 15
   configuration factors) from the committed 16 Pro reference; `--check` (and the xtask test)
   fails when it is stale. `swiftpeek_symbols::{metrics, factor, size, metrics_count, Scale}`
   read it. `build::symbol_size` uses metrics × point size × weight/scale factor, rounded up
   to the pixel; baseline from the metrics (moving by half the height change); unmeasured names
   keep the 1.1× square. `Draw::Symbol` gains `baseline` (fraction of the height from the
   bottom), used for baseline alignment instead of the fixed 0.82.
5. **Drawing**: a glyph is drawn in a square of the frame's longer side (the free glyphs fill
   their square along their dominant dimension); tab bar icons sit in a box of one height so
   the titles line up.
6. **Workflow**: `.github/workflows/conformance.yml` takes `runner` (`macos-15` default,
   `macos-15-intel`); `conformance/README.md` documents the fallback (commit `2d51095`,
   pushed).
7. **accepted.txt**: the four symbol lines removed (now exact / text on both devices); one
   line added: `L32_Grid divider` (an unsized divider spanning a grid 2 pt narrower because of
   Inter's header widths).
8. **Tests**: layout `horizontal_scroll_views_are_served_first` (the four L31 shapes, replacing
   the 12a tie-order test), `lazy_stacks_are_whole_points_long`; symbols
   `parses_rows_and_factors`, `corrupt_text_reads_as_empty`, `factors_interpolate_between_weights`,
   `committed_table_has_the_measured_names` (bold heart at 28 pt = L26's 35.33 × 31.33).

## Decisions and ADRs
- **ADR-0019** (new): scroll views served first, whole-point lazy stacks, symbol metrics as a
  committed numbers-only table. ADR-0017 §4 and ADR-0018 §6 point to it.
- No new dependency.

## Deviations from the plan
- Recorded on `macos-15-intel` instead of `macos-15` (arm64 capacity); the arm64 default is
  kept for pushes.
- **Chart calibration not done**: it needs a new harness fixture and another macOS run
  (identified `Chart` frames only measure the chart; mark positions need image comparison).
  Moved to the debt list (Stage 13 or later).

## Known issues / debt
- **Symbols**: one factor per weight × scale for all names (±3 %); seal at 34 pt is 44.0 wide
  vs 43.67 (within the text tolerance). Names iOS does not know (296 derived `.fill`
  variants…) draw a glyph at the 1.1× square where SwiftUI draws nothing. Approximate matches
  (`bell.badge.waveform` → `bell.badge`) keep the square, not the matched name's metrics.
  Bars keep their 1.3 multiplier of the medium size (not re-measured).
- **Stack rule**: only horizontal scroll views in vertical stacks are served first; the
  symmetric case (a vertical scroll view in an `HStack`) is unmeasured. Whether lazy stacks
  round each row or only their total is not pinned.
- **Charts** still approximations (see STAGE-12b).
- The push of `2d51095` also queued an arm64 run (`49831475729`), expected to fail on capacity.
- Still open from 12b: interpreter `Double((i * 37) % 11 + 2)` fault, magnification / rotation
  gestures, emoji glyphs, Node 20 deprecation warnings on `actions/*@v4`.

## Metrics (Windows 11, Rust 1.100.0, 2026-12-16)
- Tests: **811 passed**, 2 ignored, 0 failed (`cargo test --workspace`; 806 in 12b). fmt and
  clippy `-D warnings` clean.
- Conformance (`compare --fail-on-drift` passes): iPhone 16 Pro exact 163, text 122, drift 0,
  accepted 14 (was 113 / 92 / 0 / 21 over 38 previews); iPhone SE exact 186, text 97, drift 0,
  accepted 16 (was 128 / 75 / 0 / 23). Before the fixes: 21 and 20 drifts (L31, L32).
- macOS job on Intel: ~41 min (arm64 runs took ~15 min).
- Re-blessed and reviewed: goldens and layout snapshots of 14 corpus screens and L23, L24,
  L26–L28, L30, L31 (symbol sizes, the L31 rule); UI JSON of corpus 01; lint corpus and touch
  target reports (real symbol sizes: `play.fill` 38.67 × 42.67 is now below 44 pt); the two
  recorded conformance reports.
- Debug render of L31 preview 0: ~106 ms. Release size not re-measured (no dependency; the
  metrics table adds ~35 KB of embedded text).

## Pointers for Stage 13
1. Stage 13 (iOS 26 chrome, devices, Dynamic Type, localization): new devices need new
   references — extend `crates/devices` and the harness device list, record with
   `gh workflow run conformance.yml -f ios=<n> [-f runner=macos-15-intel]`, then
   `cargo xtask symbols` if the symbol table changed.
2. Dynamic Type: symbol sizes scale with the point size already (`symbol_size`); text styles
   need the per-size tables of the harness's `fonts` section.
3. Chart calibration (optional): add a `fixtures/layout` chart fixture with identified
   surroundings and compare snapshots by eye; tune `chart.rs` proportions.
4. The 12c commit is local: pushing it needs the maintainer's OK.
