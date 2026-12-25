# Handoff — Stage 24: 0.4.2, fewer errors and grey areas on modern screens

## Summary
Fifteen new app screens were committed before any render; all fifteen had a visible defect in 0.4.1. The causes were
fixed in the engine, with the frequent ones of the survey that are pure SwiftUI. **0.4.2 is ready locally: nothing was pushed,
tagged or published.**

## Delivered
- **Texts with several styles** (ADR-0037): Markdown in localized strings, `Text` in `Text`, `Text + Text`,
  `AttributedString` with parts, inflection; underlines with dots and dashes. `interp/src/markdown.rs`, `runtime/src/rich.rs`.
- **Control styles of the project** (`runtime/src/styles.rs`): `makeBody` of `Toggle`, `Label`, `ProgressView`, `Gauge`,
  `GroupBox`, `LabeledContent`, `DisclosureGroup`, `TextField`.
- **View builder properties**: `@ViewBuilder var content: Content` without a written `init` holds the built view, so
  `content.padding()` works. It was a placeholder, in a pattern that agents write all the time.
- Open circular gauges, `buttonBorderShape`, `MeshGradient` in shapes, vertical dividers with a frame, gradients that turn,
  `Tab` with a role, `TextField(prompt:axis:)`, ranges of `RectangleMark`, about ninety SF Symbol names.
- Language: result type of the closure of `map`, labels of appended tuples, type of a computed property in an assignment,
  static members of `extension [Model]`, `SystemRandomNumberGenerator`, `reserveCapacity`. The full list is in `CHANGELOG.md`.
- `fixtures/app-screens/` with goldens, `fixtures/layout/L50` to `L52`, `runtime/tests/styles.rs`, `interp/src/tests/agent_habits.rs`.

## Decisions and ADRs
- ADR-0037 (new), ADR-0032 (note). 0035 is reserved; the next ADR is 0038.
- `.background.secondary` is the secondary system background, equal to the grouped background in light mode: the
  cards of SleepReport cannot be seen on it. Computed from the system values, not checked on a device.

## Deviations from the plan
- The survey moves little: what is left there is mostly generated symbols (`L10n`), UIKit, Keychain, databases, packages.
- One surveyed file is in a worse class (BirdFoodShop): its StoreKit views now have their real size.

## Before and after
| | 0.4.1 | 0.4.2 |
|---|---|---|
| Fifteen new screens: warnings | 14 | 0 |
| Fifteen new screens: with a visible defect | 15 | 0 known |
| Survey, 417 recent files: grey, partly, with warnings, clean | 48, 40, 151, 174 | 48, 39, 149, 177 |
| Three other projects, 180 files | 8, 13, 93, 64 | 6, 11, 93, 68 |

Details in `docs/real-code.md`. The survey was run on commit `8879287`; only the drawing of underlines changed after it.

## Acceptance
| Check | Result |
|---|---|
| fmt, clippy, tests | clean, 1 271 passed |
| JS tests with the release executable | 22 of 22 |
| `docs`, `icon`, `symbols` `--check` | up to date |
| Fuzz, 120 s, 2 workers, every target | 7 033 inputs, no failure |
| Earlier 24 agent screens | 22 identical, 2 better (HabitDashboard, SolarDashboard) |

## Metrics (maintainer's machine)
| | 0.4.1 | 0.4.2 | Budget |
|---|---|---|---|
| Executable | 18.50 MiB | 18.72 MiB | 20 |
| First preview frame, median of 5 | 220 ms | 200 and 210 ms | 300 |
| RAM of the window | 41.5 to 46.2 MiB | 43.1 and 46.4 MiB | 50 |
| Idle CPU, 10 s | 0 to 16 ms | 0 ms | 20 ms |

## Not verified
- No comparison with a Simulator: the screens were judged by eye against their source.
- The 600 s fuzz, `xtask dist`, `xtask vsix`, `winget validate`, the manual checklist and the live session with an agent
  (`docs/release.md` §1) are left for the release. `cargo deny` is not installed here; no dependency was added.

## Known issues / debt
- `code` in Markdown and `.monospaced` are drawn in Inter: no monospaced font is bundled. One needs an OFL font, so a
  download and the maintainer's OK.
- Links in a text are drawn, not tapped. `navigationSubtitle` is not shown. `alignmentGuide` is ignored in some places.
- An `AttributedString` made from an unknown value draws nothing, where a `Text` draws "…".
- `lungs.fill` is drawn as wind; `zzz` and the numbers 10 to 15 in circles have no icon.

## Pointers
- To release: date of `[0.4.2]` in `CHANGELOG.md`, `docs/release.md` §1 to §3. The README on `main` names the archive of
  0.4.2: keep the push and the release close. Push, tag, publication and Scoop each need their own OK.
- `cargo xtask real-code` gives the causes left; the first ones in reach of pure SwiftUI are `withCheckedContinuation`
  (28 files) and string catalog symbols (`Text(.app(.tags))`).
- Pictures before and after: `out/0.4.2/index.html` on the maintainer's machine, not in git.
