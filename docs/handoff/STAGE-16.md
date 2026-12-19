# Handoff — Stage 16: release v0.3

## Summary
SwiftPeek 0.3.0 is ready to be tagged. The last iOS conformance drifts (right to left) are explained
and fixed, the version, README and changelog describe v0.3, and the release archive and the VSIX were
built and checked locally. Nothing was pushed, tagged or published: no version of SwiftPeek has been
published yet (`v0.1.0` is a local tag only), so 0.3.0 will be the first public release.

## Delivered
- **Right-to-left conformance** (`Builder::large_title_insets` in `crates/runtime/src/bars.rs`,
  `SF_ARABIC_LABEL_LINE_HEIGHT` and `has_arabic_script` in `crates/text`). The 30 drifts of run
  50475789815 had two causes, and the one assumed until now was only partly right:
  - Arabic lines are not taller everywhere. In the recorded frames a SwiftUI `Text` in Arabic keeps
    SF Pro's line height (20.33 pt at 17 pt), so neither rows nor section headers grow. Only the large
    title does, because it is a `UILabel`: +5.67 pt at 3×, +5.5 pt at 2×, on iOS 18.6 and 26.2. One line
    height, between 1.353 and 1.363 em, explains the six devices.
  - On iOS 18 at 3×, 0.33 pt more came from our title insets: the title view is 52 pt high (recorded
    in `navigationBarLarge`), ours was 51.67 pt. This one affected Latin titles too.
- **References**: `iphone-16-pro.json`, `iphone-16e.json` and `iphone-se-3.json` replaced by those of
  run 50475789815 (59 previews instead of 54: they now hold L38 and L39). `recorded_reference_reports`
  therefore checks right to left on the six devices without a Mac. `cargo xtask symbols` gives the same
  data from the new 16 Pro file.
- **`accepted.txt`**: the three `L38_RightToLeft.swift *` entries (17 Pro, 17 Pro Max, Air) are gone and
  none was added.
- **Release archive**: it did not ship the license of the bundled Noto Sans Arabic and Hebrew fonts,
  nor did `THIRD_PARTY_NOTICES.md` name them. Fixed; a test now requires a license for every folder of
  `assets/fonts` and `assets/symbols`.
- **Release notes**: `xtask dist` writes `release-notes.md`, the changelog section of the version (an
  error when there is none); `release.yml` uses it instead of the whole changelog.
- **Version 0.3.0** in `Cargo.toml`, the VS Code extension and the agent plugin. README rewritten for
  v0.3, changelog closed (stages 12 to 14 were partly missing from it), outdated notes of STAGE-15
  marked.

## Decisions and ADRs
- ADR-0024 has an update on the large title; no new ADR (no architectural change).
- The growth of an Arabic title goes below the text. The frames do not show where UIKit puts the
  baseline, so the Latin position is kept.
- Hebrew titles do not grow: nothing recorded says that they do.

## Deviations from the plan
None. The "Done when" was written at the start of the stage.

## Known issues / debt
- The VSIX step of `release.yml` has still never run on GitHub; the same commands were run locally. Its
  first run will be the tag, or `gh workflow run release.yml` before it: started by hand, the workflow
  builds and uploads the artifacts and creates no release.
- The iOS 18 conformance job has not run since the fix. `compare --fail-on-drift` on the frames of its
  last run gives 0 drift; pushing this commit starts the job.
- Not recorded: the baseline of an Arabic large title, Hebrew large titles. A fixture with both would
  settle them at the next macOS run.
- `xtask budgets` is sensitive to other programs and to the mouse: see Metrics.
- The executable is not signed (SignPath not requested).
- Open from STAGE-15: no Marketplace / Open VSX publisher, no icon for the extension and the plugin, the
  Problems panel describes the first preview on the default device, `actions/*@v4` on Node 20 in the
  older workflows.

## Metrics
Windows 11, Rust 1.100.0, 2026-12-19:
- Rust tests: **933 passed**, 2 ignored, 0 failed (927 in stage 15). fmt and clippy `-D warnings` clean.
- JavaScript tests: **22 passed**, the extension's against the release executable.
- Conformance, drift 0 on the six references: exact views 237 / 237 / 275 (16 Pro / 16e / SE) and
  237 / 234 / 234 (17 Pro / 17 Pro Max / Air); they were 229 / 229 / 267 and 229 / 226 / 226.
- Goldens re-blessed: 13 corpus screens with a large title on the 16 Pro (one pixel) and L38 (5.5 pt).
  In the HIG corpus report, the contrast measured on one dimmed text moved with it (same finding).
- Release `swiftpeek.exe`: **16 677 376 bytes (15.90 MiB)**, budget 20 MiB. Zip 5 799 054 bytes, VSIX
  15 155 bytes.
- Startup (budget 300 ms), medians of 7 runs, alternating with the installed 0.1.0 on a machine in use:
  **275, 225, 228 ms** for 0.3.0 against 306, 278, 211 ms. Two earlier series under a higher load (54 %
  of the CPU taken by other programs) missed the budget: 344 and 327 ms.
- Idle CPU 0 ms over 10 s in four of five series (828 ms in the first one; 0.1.0 also had one such
  series, 453 ms: something else woke the window, probably the mouse). RAM 29 to 33 MiB (budget 50).
- `bench-project --budget`: cold open 359 ms, reload after an edit 97 ms p95, two sessions 128 ms p95.
- Fuzzing: 47 465 inputs in 600 s over every target (2 jobs), 0 failures.

## Left to the maintainer
1. Manual checklist on the release build: rows W23 to W28 have never been run by hand; the others were
   last run for earlier stages and `docs/release.md` asks for all of them.
2. Live acceptance with an agent (`docs/release.md`, section 1).
3. Push, then wait for CI and the conformance job; run `release.yml` by hand once if wanted.
4. Tag `v0.3.0`, review the draft release, publish. Set the date of the changelog section to the day of
   the tag.
5. Then Scoop, winget, the Marketplace, Open VSX and the docs site (`gh workflow run site.yml`).

## Pointers for what comes next
The roadmap ends here. Candidates for a next stage: code signing, the Arabic and Hebrew title fixture,
the xxLarge `Label` row (last iOS 26 metric accepted as not modelled), an icon for the extension and
the plugin, Windows on ARM.
