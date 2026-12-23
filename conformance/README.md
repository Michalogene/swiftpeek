# Differential conformance harness

SwiftPeek re-implements SwiftUI layout. This harness checks it against the real thing: an iOS
app lays out the same fixtures with SwiftUI in the iOS Simulator and records the frames of
their views; SwiftPeek lays them out too, and a report lists the drifts. Design: ADR-0016.

## How views are matched

Fixtures name the views to compare with `.accessibilityIdentifier("…")` (a plain SwiftUI
modifier, so the fixtures stay ordinary SwiftUI). `cargo xtask conformance prepare` copies
`fixtures/layout/*.swift` and `fixtures/hig/*.swift` into `harness/Generated/` with:

- every `.accessibilityIdentifier(` replaced by `.conformanceIdentifier(`, which sets the same
  identifier and records the view's global frame with a background `GeometryReader`
  (`harness/Sources/Probe.swift`);
- every `#Preview { … }` moved into a registry entry the app iterates;
- top-level names that clash between fixtures renamed in the later file.

The app (`harness/Sources/Runner.swift`) shows each preview full screen in a
`UIHostingController`, waits for it to settle, and writes `Documents/conformance.json`
(format `swiftpeek-conformance/1`, see `crates/conformance/src/reference.rs`) with:

- the screen, scale, safe-area insets, status bar frame and display corner radius;
- the frames of an inline and a large navigation bar, a toolbar and a tab bar;
- `UIFont.preferredFont(forTextStyle:)` metrics of every text style;
- per preview, the probe frame of each identified view (and its accessibility frame when
  unambiguous, as a cross-check).
- (Stage 13b) the view tree under each bar (`chrome.views`: class, frame, corner radius,
  colors), the frames of a gallery of SwiftUI controls (`gallery`, `galleryViews`), and
  simulator screenshots of the bars and galleries in light and dark, taken by `run` through a
  file handshake (`Documents/shot-<name>.request` → `<device>-<name>.png`). The screenshots
  are CI artifacts for maintainers: they contain Apple's fonts and symbols, **never commit
  them**; only numbers read from them go into the repository.

`cargo xtask conformance compare` renders the same previews with SwiftPeek on the same
device and compares the frames: exact within ±0.5 pt; for views that draw text or symbols,
x and width within max(3 pt, 6 %) (Inter is not SF Pro), y and height still ±0.5 pt.

## Running it

On macOS with Xcode 16 or later, an iOS 18 simulator runtime and
[XcodeGen](https://github.com/yonaskolb/XcodeGen) (`brew install xcodegen`):

```sh
cargo xtask conformance run --out target/conformance      # build, run on both devices
cargo xtask conformance compare target/conformance/iphone-16-pro.json \
    target/conformance/iphone-se-3.json --markdown target/conformance/report.md
```

`run` creates a fresh simulator per device (`iPhone 16 Pro`, `iPhone SE (3rd generation)`),
installs and launches the app, waits for its result, then deletes the simulator. Next to each
`<device>.json` it leaves the app log and the simulator's device type profile
(`<device>-devicetype.json`, for maintainers: never commit Apple files or images).

The GitHub workflow `.github/workflows/conformance.yml` does the same on `macos-15` and
publishes the report in the job summary and as the `conformance` artifact. When GitHub cannot
provide an arm64 runner ("The job was not acquired by Runner of type hosted"), dispatch it on
Intel: `gh workflow run conformance.yml -f ios=18 -f runner=macos-15-intel` (Stage 12c: the
Intel simulator records the same frames).

`-f ios=26` records the iOS 26 chrome (Liquid Glass) on the iPhone 17 family and Air: the
workflow selects the runner's newest Xcode 26 and downloads the iOS runtime when the image
lacks it.

`prepare` and `compare` run on any OS: a reference recorded on a Mac can be compared on
Windows.

## Screenshots of whole screens

`cargo xtask conformance screens <file.swift>…` (macOS; workflow `screens.yml`) builds each file as
an app of its own, shows its first preview on an iPhone 16 Pro and takes a screenshot in light and
dark: what iOS really draws, to judge SwiftPeek by eye beyond frames (Stage 20a). `probes/` holds the
screens written to ask the Simulator a question. The images contain Apple's fonts and symbols:
**never commit them**.

| Probe | Question |
|---|---|
| `ProbeBars` | Widths and corners of chart bars on numbers, dates and categories; places of the axis labels |
| `ProbeButtons` | The color of a button's label and fill when a style is set outside it; button toggles |
| `ProbeCharts` | Axis values and labels, annotations, curves |
| `ProbeOrphans` | When the word before a lone last word goes down with it |
| `ProbeTags`, `ProbePages` | What a picker or a paged `TabView` selects when the views of a `ForEach` have no `.tag` |
| `ProbeParagraphs` | The same in paragraphs of three lines or more |
| `ProbeRows` | Labels, pickers, separators, disabled controls and headers in a list |
| `ProbeSections` | What modifiers on a whole `Section` do |
| `ProbeShapes` | Shapes in rows, chains of shape modifiers, boolean operations, meshes |
| `ProbeTexts` | Dates, durations, slanted text and font designs |
| `ProbeTicks` | The values an automatic axis chooses, by range and by height |
| `ProbeWraps` | Short last lines, and the proposal the children of stacks get |

The first application of a simulator that has just started is slow to show: the tool waits longer for it,
and rejects a screen whose application is not running.

## Recording references

Commit a run's `iphone-16-pro.json` and `iphone-se-3.json` in `fixtures/conformance/`. The
test `recorded_reference_reports` of `swiftpeek-conformance` then keeps their reports as
reviewed snapshots: every layout change shows which views it moves towards or away from
SwiftUI. Re-record when the fixtures change (`prepare` keeps the harness in step with them)
or when moving to a new iOS version.

## Accepted drifts and the gate

`fixtures/conformance/accepted.txt` lists the drifts that are understood and not fixed, one
per line: `<fixture> <identifier or prefix*> [<device id>] <reason>` (the bundled Inter is not
SF Pro, symbols are squares, documented decisions, rules the fixtures cannot pin down yet).
`compare` marks them `accepted` and prints their reasons under each fixture's table. With
`--fail-on-drift` it fails on any other drift or missing view: the macOS workflow uses it, so
a layout change that moves a view away from SwiftUI fails the job. When a fix makes an
accepted view exact, remove its line.

## Adding views to compare

Add `.accessibilityIdentifier("kebab-case-id")` at the end of the modifier chain whose frame
should match. Avoid it on `Spacer`, on `Picker` options and inside `.tabItem` labels (the
probe is a background and would change them). An identifier used in a `ForEach` may repeat or
interpolate (`"row-\(i)"`). The test `every_fixture_identifier_is_found_by_swiftpeek` checks
that SwiftPeek lays out every literal identifier.
