# Handoff — Stage 20b: release v0.4

## Summary
SwiftPeek 0.4.0 is ready to tag: version, changelog, README with measured results and limits, icon, and
distribution files. The release executable passed the checks of `docs/release.md` §1 and a live session with
agents. They found two defects worth stopping for (pickers fed by a `ForEach` without `.tag`, memory over its
budget), now fixed. **No tag was created and nothing was published.** This is the last part of v0.4.

## Delivered
- **Version 0.4.0** in the workspace, the VS Code extension and the agent plugin; the `[Unreleased]` section
  closed as `[0.4.0]` and completed (it stopped at Stage 19a).
- **README for v0.4**: what is supported, the measures before and after, and a list of limits. Statements of
  `docs/diagnostics.md`, `docs/ARCHITECTURE.md` and `THIRD_PARTY_NOTICES.md` that Stages 17 to 20a had made wrong
  are corrected. `docs/compatibility.md` and `docs/tools.md` were already up to date (generated).
- **Icon**: `assets/icon/swiftpeek.svg` (original drawing: an eye looking through a phone) and `cargo xtask icon`,
  which draws the PNG of the extension and of the plugin with our own rasterizer (ADR-0028 §6).
- **Distribution files**: Scoop and winget manifests, zip and VSIX, checked (below). `docs/release.md` now says to
  submit the manifests of the tag's run, never those of a local build: the hash differs.
- **Fix: views of a `ForEach` are tagged with their identity** (`Builder::implicit_tag`, ADR-0009 §3).
  `Picker("Bed", selection: $bed) { ForEach(beds, id: \.self) { Text($0) } }` showed no value and its options
  could not be chosen, since Stage 5, without a diagnostic. No sample caught it: all of ours write `.tag`. The
  same holds for `TabView(selection:)`, and options inside a `Section` are found. Two probes drawn by the iOS
  18.6 Simulator settled the rules: in a range without `id:` the tag is the position, not the number.
- The message of `open_preview` on a folder no longer shows the `\\?\` prefix of Windows paths.

- **Memory and columns**, found by the checks of the release and fixed:
  - The window used 49 to 51 MiB on the maintainer's machine for a budget of 50 (CI: 43). It had grown with each
    stage since 0.3.0 (31 MiB) because the interpreter prelude did (250 KB of Swift). The AST kept more spare
    capacity than content and every program copied the bodies of all functions. Bodies are now shared (`Arc`),
    trees are stored without spare capacity, and three threads read the prelude instead of 21. Now 43.5 to
    46.9 MiB, and a hot reload of two sessions takes 100 ms instead of 130.
  - Columns of diagnostics counted bytes after a regular expression literal with non-ASCII text (found by the
    fuzzer: a range past the end of the file).
  - Two `xtask fuzz` running at once wrote in the same folder and reported false failures: one folder per process.

## Decisions and ADRs
- ADR-0009 §3 (updated): implicit tags, with the one known difference: with an optional selection iOS shows nothing
  and SwiftPeek shows the option.
- ADR-0028 §6 (new): the icon has one source, an SVG drawn by us; the PNG files are generated and checked.
- No new ADR: the next one is still 0035.

## Deviations from the plan
- The engine changed although the part only prepared a release: the picker defect would have been in the first
  minutes of a user's session, and the memory budget was missed. Everything was measured again after it.
- The live session with agents ran on the build before the memory fix. The survey draws the same thing with both.

## Acceptance
| Check (`docs/release.md` §1) | Result |
|---|---|
| fmt, clippy, tests | clean, 1 219 passed; no golden and no snapshot changed |
| JS tests with the release executable | 22 of 22 |
| Budgets of the release executable | 18.34 MiB of 20; first preview 187 ms of 300; idle CPU 0; RAM 43.5 to 46.9 MiB of 50 |
| Large project (`bench-project --budget`) | met: reload 85 ms, two sessions 100 ms, cold open 441 ms |
| Fuzzing, six targets | 0 failures (60 s each, final code; 200 s each before, which found the column defect) |
| Survey, 528 files | same figures as Stage 20a, no new message, no file greyer |
| Projects never seen, 180 files | unchanged since Stage 20a |
| Conformance with recorded references, 6 devices | 0 drift |
| CI on `main` (1a6fb76), Windows and Linux | green |
| `release.yml` started by hand, without a tag | green: all files built, no release created; RAM 38 MiB (43 before) |
| Live scenarios 1 and 2 with an agent | agree with their `EXPECTED.md` |
| Plugin, marketplace, winget and Scoop manifests | valid (`claude plugin validate`, `winget validate`, Scoop schema) |
| VSIX installed in a throwaway editor profile | installed as 0.4.0 with its icon |

## Metrics
| | 0.3.0 | 0.4.0 |
|---|---|---|
| Recent files (417) mostly grey | 36 % | 11.5 % |
| Recent files clean | 10 % | 41.7 % |
| `render` of a small screen, whole process | 103 ms | 163 ms |
| RAM of the window | 31 MiB | 47 MiB |

Code never seen, first tried with the build of Stage 19b and fixed in Stage 20a with these samples in view: of 12
screens 2 were right, 11 are now; of 180 files 11 were mostly grey, 8 are now, and 41 were clean, 64 are now.
47 files are greyer than after Stage 19b; the causes are in `STAGE-20a.md`.

## Known issues / debt
- **Startup and memory grow with the prelude**: it is parsed at each start. Parsing it at build time, or reading a
  file only when a project names what it declares, would give back most of both.
- The three frame buffers of the window take 8.6 MiB, as in 0.3.0.
- A text field that is filled loses its label in the UI tree (its title is only there while it is empty).
- An optional selection with untagged options (above).
- Markdown in a text literal is not interpreted (`Text("**bold**")` shows the asterisks) and nothing reports it. Already
  so in 0.3.0; left for after 0.4.0 by the maintainer's decision, and listed in the limits of the README and changelog.
- Rows W12 (IME), W20 (two agents at once) and W28 (agent mode of VS Code and Cursor) of `docs/manual-checklist.md` were
  not replayed on 0.4.0.
- The zoom is fitted to the monitor only when a window opens: moved to a smaller screen, the phone can be too tall
  (Ctrl+0 fits it).
- The toolbar buttons have no name on hover, and copying a screenshot gives no visible confirmation.

## Manual checks (2026-12-23, by the maintainer, on the release executable)
Passed: launch and single instance, toolbar and menu, drag and zoom, text, taps, scroll, navigation, shortcuts, copy and
paste, file drop with the HIG overlay, a second monitor, hot reload with its banner, idle (0 % CPU, 23 MB) and quit. The
reset of a `@State` whose initial value changes (W18) was checked by a script on a hidden window. The long fuzzing of
`docs/release.md` §1 ran on the final code: 27 293 inputs in 600 s, 0 failures.

## Left to the maintainer
**Update (2026-12-23)**: 0.4.0 is tagged and published on GitHub, with the Scoop bucket
`Michalogene/scoop-swiftpeek`. Nothing in the code changed since `1a6fb76`.

1. ~~The manual rows, on the 0.4.0 window.~~ Done (above).
2. Set the date of `[0.4.0]` in `CHANGELOG.md` to the day of the tag, then `docs/release.md` §2: tag `v0.4.0`, check
   the draft release, publish it.
3. Submit the Scoop and winget manifests **of that release**.

## Pointers
- `crates/runtime/src/build.rs` (`rows`, `implicit_tag`), `crates/interp/src/program.rs` (`prelude`),
  `crates/syntax/src/lower.rs` (`shared`), `xtask/src/icon.rs`.
- Probes: `conformance/probes/ProbeTags.swift`, `ProbePages.swift`.
