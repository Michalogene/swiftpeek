# Handoff — Stage 11a: differential conformance harness and comparator

## Summary
SwiftPeek can now be compared with real SwiftUI. The fixtures name the views to compare with
`.accessibilityIdentifier("…")`. A generated iOS app (`conformance/harness`) lays the same
previews out in the iOS Simulator and records each view's global frame, together with the
device's safe area, status bar, display corner radius, UIKit bar frames and `UIFont` text
metrics. `cargo xtask conformance compare` lays the previews out with SwiftPeek and writes a
drift report. A macOS workflow runs the whole chain.

Stage 11 was split (CLAUDE.md allows it). The harness can only run on macOS, and the
repository has **no remote**: creating the GitHub repository and pushing need the
maintainer's explicit OK, the same step as publishing v0.1.0. **11a** (this part) delivers
everything that can be built and tested on Windows, plus the first known drift fixed
(`ignoresSafeArea()` on a container). **11b** runs the harness, commits the references and
fixes the drifts it measures. **The Swift harness has never been compiled**: expect a few
fixes on the first macOS run.

## Delivered
- **Fixtures**: 181 `accessibilityIdentifier` calls (some in `ForEach`) in `fixtures/layout` (L01–L30) and
  `fixtures/hig` (all 8). They name stacks, texts of every style, frames, shapes, list rows,
  controls, toolbar buttons, grid cells and HIG cases. Two new layout fixtures, each with a
  golden image and a layout snapshot:
  `L29_IgnoresSafeAreaContent` (a container that ignores the safe area) and
  `L30_InsetGroupedList` (rows, a label row, a value row, a `Color` row, a wrapped row, a
  toggle, a header and a footer). Layout snapshots now print identifiers (`Text("Leading")
  #leading-1 @ …`). No frame and no golden pixel changed.
- **`crates/conformance`** (`swiftpeek-conformance`, `#![forbid(unsafe_code)]`, no new
  third-party dependency):
  - `generate`: harness sources. `.accessibilityIdentifier(` becomes
    `.conformanceIdentifier(`. `#Preview` bodies become `ConformanceFixtures` registry entries
    in the same file, so private types stay visible. Top-level names that clash are renamed
    in the later file (today `L12_SafeArea`'s `SafeAreaView`). `@Previewable` previews are
    skipped and listed.
  - `reference`: the `swiftpeek-conformance/1` JSON (device, system, screen and corner radius,
    safe area, status bar, `chrome` bar frames, `fonts`, per-preview `frames` with optional
    `ax` cross-check).
  - `ours`: SwiftPeek's frames of the identified nodes reachable from the root, with
    `visible` and `text` (the subtree draws text or a symbol).
  - `compare`: pairing by identifier, in reading order for repeated identifiers.
    `Tolerance` is 0.5 pt; text views get x and width within max(3 pt, 6 %), y and height
    still 0.5 pt. Verdicts: `exact`, `text`, `drift`, `missing-swiftpeek`,
    `missing-simulator`, `offscreen`. An `ax≠probe` flag marks entries where the probe and
    the accessibility frame disagree by more than 1 pt.
  - `report`: Markdown (summary per device, device and text-style tables side by side,
    non-exact views with Δx Δy Δw Δh) and JSON (every view).
- **`conformance/harness`**: `project.yml` (XcodeGen, iOS 18.0, Swift 5 mode, no signing,
  scheme `ConformanceHarness`, the layout fixtures' asset catalog); `Sources/Probe.swift`
  (registry types, `conformanceIdentifier`, `FrameProbe` background `GeometryReader` per
  instance, `FrameRecorder`); `Sources/Runner.swift` (bars, fixtures with dark mode by file
  name, accessibility walk, `UIFont` metrics, JSON to `Documents/conformance.json` + a
  `.done` marker, `exit(0)`); `Sources/AppDelegate.swift` (scene lifecycle). `Generated/`,
  `Info.plist` and the `.xcodeproj` are git-ignored. `conformance/README.md` explains it all.
- **xtask** `conformance prepare [--out]`, `run [--out] [--ios 18] [--devices] [--timeout]`
  (macOS only: XcodeGen, `xcodebuild`, newest iOS runtime of the major version, a fresh
  simulator per device, `SIMCTL_CHILD_SWIFTPEEK_DEVICE`, app log, device type profile as JSON,
  simulator always deleted), `compare <ref.json>… [--fixtures] [--markdown] [--json]
  [--fail-on-drift]`. On Windows, `run` explains that it needs macOS.
- **CI**: `.github/workflows/conformance.yml` on `macos-15` (manual dispatch with an iOS
  input, and pushes to `main` that touch layout, runtime, text, devices, the fixtures or the
  harness). It writes the report to the job summary and uploads the JSON, Markdown and logs as
  the `conformance` artifact. It reports only; it does not gate.
- **Layout fix**: `ignoresSafeArea()` / `edgesIgnoringSafeArea` on a view that touches the
  safe area now **re-arranges it in the extended frame**, so its children reach the screen
  edges, as in SwiftUI. The new `extends_content` flag on layout and view nodes is set only by
  the user modifier. The runtime's own extensions (sheet cards, list and section backgrounds,
  `background(_:ignoresSafeAreaEdges:)`) still grow their frame only. If the content does not
  accept the larger size, it keeps its place, as before. Four layout unit tests cover this.
- **Docs**: ADR-0016, ARCHITECTURE §4.13 and §5, `conformance/README.md`,
  `fixtures/conformance/README.md`, `docs/devices.md` (what the harness measures), CHANGELOG
  `[Unreleased]`, ROADMAP (split, 11b "Done when").

## Decisions and ADRs
- **ADR-0016** (new). Views are matched by `accessibilityIdentifier`. The harness app is
  generated from the fixtures, and its Xcode project comes from XcodeGen (CI-only tool, MIT).
  The harness also measures device geometry and fonts. `xtask` drives `simctl`. The ADR also
  records the tolerances and verdicts, that references are committed and their reports kept
  as snapshots, and the `extends_content` layout rule.
- iOS 18 is the default runtime, matching the `ios18` theme. `--ios 26` is ready for
  Stage 13.

## Deviations from the plan
- The stage is split. No reference exists yet, so no measured drift could be fixed, and the
  report shows nothing real yet. The first fix comes from the Stage 10 debt: `ignoresSafeArea`
  semantics are well documented and the corpus shows the gap.
- Text line heights were **not** changed without measurements. SwiftPeek uses the HIG
  leading table (body 22 pt), while SF Pro's `lineHeight` is about 20.29 pt and SwiftUI rounds
  it to the pixel. This is the biggest expected drift: changing it moves almost every golden.
  Stage 11b should do it from the recorded `fonts` and text frames.
- `corpus_report` (swiftpeek-lint) was rerun after the fix: **unchanged** (141 findings). The
  corpus uses `ignoresSafeArea()` only on leaf colours and gradients. The HIG fixture
  snapshots changed only by line numbers (identifiers added); this was checked by diffing
  them with line numbers masked.

## Known issues / debt
- The harness has never compiled. Likely first-run issues: Swift 6 SDK isolation warnings
  (the project uses Swift 5 mode on purpose), fixtures that real Swift rejects (none known;
  `L20` imports MapKit and shows a `Map`), XcodeGen scheme or Info.plist details, and
  `simctl launch --stdout/--stderr` support on the runner's Xcode.
- Frames of views hosted outside the root hosting controller (toolbar items, tab items) may
  come back in another coordinate space or not at all. The report will show them as
  `missing-swiftpeek`, `missing-simulator` or `ax≠probe`; decide in 11b whether to use the
  accessibility frame for them.
- The text classification is coarse. A view that draws no text, but sits next to text, gets
  the strict tolerance on x, so it may show as a drift that only comes from the font. Tune
  this with real data (for example, a separate "position depends on text" flag).
- The Dynamic Island and home indicator rectangles cannot be measured through an API; they stay
  estimated (the device type profile in the artifact may help).
- Stage 9 and 10 debts still open: v0.1.0 not published (no remote), SignPath, W10 / W12 /
  W6b by hand, Linux goldens never verified (CI never ran), release size and budgets not
  re-measured (no release build in this stage either; the new crate is xtask-only).

## Metrics (Windows 11, Rust 1.100.0, 2026-12-13)
- Tests: **768 passed**, 2 ignored, 0 failed (`cargo test --workspace`, debug; 755 at Stage 10). fmt and clippy `-D warnings` are clean. New tests:
  layout `extends_content` (4), conformance (9: generation of a small set, generation of
  all 38 previews with every identifier turned into a probe, every literal identifier found
  by SwiftPeek on both devices, reference parsing, tolerances, repeated identifiers, the
  report on a synthetic reference, recorded references). The new fixtures add goldens and
  syntax snapshots.
- `cargo xtask conformance prepare`: 39 files, 38 previews, 1 rename. `compare` on a
  hand-written one-preview reference: about 8 s including the debug `cargo run` start-up.
- Binary: unchanged dependency tree for `swiftpeek.exe` (the new crate is used by `xtask`
  only).

## Pointers for Stage 11b
1. **Ask the maintainer** to create the GitHub repository and push (`docs/release.md` lists
   the publishing steps; the conformance workflow needs only the push). Then run
   *Conformance (iOS Simulator)* with `workflow_dispatch` and read the job log. Fix the harness
   until both devices produce `iphone-16-pro.json` and `iphone-se-3.json`.
2. Commit both files in `fixtures/conformance/` and bless the `recorded_*` snapshots of
   `swiftpeek-conformance` (`INSTA_UPDATE=always cargo test -p swiftpeek-conformance`).
   Review them: they are the baseline.
3. Fix the drifts in this order, re-blessing goldens (`SWIFTPEEK_BLESS=1`), layout
   snapshots, the recorded reports and `corpus_report` after each fix, and reviewing the
   diffs:
   - text line heights per style (`crates/text/src/dynamic_type.rs`, `fonts` in the
     reference, `L14`, `L13`, `L15`);
   - safe area, status bar, corner radius and bar heights per device (`crates/devices`,
     runtime `theme.rs`; `chrome` in the reference);
   - list rows: heights, insets, header and footer spacing, and the `Color` row (`L24`,
     `L30`, `hig/Clean`);
   - `ignoresSafeArea` children (`L29`, `L12`, `hig/SafeArea`): confirm the 11a rule;
   - controls and bars (`L23`, `L27`, `L28`).
4. Once the drifts are reviewed, consider `--fail-on-drift` with a list of accepted drifts,
   so the macOS job can gate.
