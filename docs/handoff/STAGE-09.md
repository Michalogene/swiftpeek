# Handoff — Stage 9: hardening and v0.1.0 release

## Summary
SwiftPeek 0.1.0 is ready to publish. Nothing has been pushed or published: that needs the
maintainer's explicit OK. Both acceptance scenarios were run live: Claude Code (2.1.340,
Opus 5.5) was configured with `swiftpeek setup claude` from the installed release zip and drove
the real window through the bridge. Every SwiftPeek behaviour matched `EXPECTED.md`. The
agent's remarks led to two fixes (diagnostic wording, `setup --help`) and one known issue
(clipped frames in the UI tree). All budgets are met on a release build and are now
gates: `cargo xtask budgets` runs in CI and in the release workflow. The release pipeline
builds a reproducible zip with its SHA-256 and the Scoop and winget manifests, and signs
when SignPath is configured. The fuzzer now covers the agent configuration editor. A 10-minute
campaign found a real performance pathology, a view that contains itself, which is now fixed.

## Delivered
- **Live acceptance** (2026-12-13, release build, Windows 11). The zip was extracted to
  `%USERPROFILE%\SwiftPeek\`. `swiftpeek setup claude --dry-run` and then `setup claude` added
  the entry to `~/.claude.json` (a 12-line hunk; the rest of the file untouched). `swiftpeek
  doctor` reported `claude.user … runs this binary`. Each scenario then ran through
  `claude -p` with only the `mcp__swiftpeek` tools allowed. The agent got plain-language
  steps, without the `EXPECTED.md` files.
  - Scenario 1 (two-screen app): 17 turns, 21 s, $0.48. Open → light + dark → type → add (3
    rows, field cleared) → push → like ×2 ("1 like" then "2 likes") → Done on (green
    "Completed") → light + dark → back → reopen (fresh detail state, as EXPECTED §8) →
    0 diagnostics. All steps behaved as expected. The agent rated step 5 "FAIL" because it
    judged the fixture's own design: detail state is discarded on pop, which is intended.
  - Scenario 2 (unsupported APIs): 8 turns, 19 s, $0.37. Placeholders for the missing asset
    and the `Map`, "Favorited 1 times", "Copied", the `UIPasteboard` warning on the first
    tap, 6 warnings and 0 errors exactly as in the table, no crash.
  - Fixes from its remarks: `runtime.stubbed` said "it renders as a placeholder" even for
    non-visual types (`UIPasteboard`, `CLLocationCoordinate2D`). The text now depends on the
    stub kind (view → placeholder, type → "its values are inert and its calls do nothing",
    modifier → ignored). `swiftpeek <command> --help` used to fail ("unexpected argument").
    It now prints the usage.
- **Budget gates**: `cargo xtask budgets <exe>` (`xtask/src/budgets.rs`) checks size, startup
  (median and maximum over `--runs` launches, `SWIFTPEEK_TIMING`), idle CPU and working set,
  then quits each instance. The fixture runs from an isolated copy with a `Package.swift`: in
  the repository, the `.git` root made the cold start index every fixture (+250 ms). It
  measures the app process, not the launcher. CI's `budgets` job (release build) uses a 1 s
  startup limit and 50 ms of idle CPU (shared runners), and the reference machine uses
  300 ms (ADR-0014 §5).
- **Fuzzing**: the new crate `swiftpeek-agentconf` holds the pure part of `setup` (JSON span
  scanner, TOML line scanner, plan, diff, `stable_exe_path`). Its `check` module states the
  invariants: no panic, `Unchanged` reads the same entry back, `Write` keeps the old text and
  replans to `Unchanged`, and JSON outside `mcpServers.swiftpeek` is untouched. It is driven by
  `xtask fuzz --target setup` (seeds in `fixtures/setup/`, a JSON/TOML dictionary, both formats)
  and by the cargo-fuzz `setup_plan` target. CI gained a `fuzz` job (Ubuntu, 120 s, all
  targets, artifacts uploaded on failure).
- **Self-recursive views** (found by the campaign): a mutant of corpus 28 put the screen
  inside its own 5-row `ForEach`. It expanded 5ⁿ times up to the 50 000-node budget: 24 254
  nodes, 0.6 s per frame in release, a 10 s fuzz timeout. The runtime now keeps the stack of
  user views being built. A view whose inputs equal those of an ancestor stops with a
  `runtime.recursion` error and a "Recursive X" placeholder. Inputs are compared with
  `values_equal`: classes, closures and bindings by identity, the view's own `@State` cells
  by value. Recursive trees whose inputs change still build to the end (tested).
- **Packaging**: `cargo xtask dist <exe> [--repo owner/name]` (`xtask/src/dist.rs`) builds a
  reproducible zip and its `.sha256`, and fills `packaging/` into `target/dist/{scoop,winget}`.
  The zip holds the exe, README, both licenses, THIRD_PARTY_NOTICES and the font/icon licenses,
  with a fixed 1980-01-01 date and deflate only where smaller. `setup --exe <path>` is new. Run
  from a Scoop install, `setup` writes the `…\apps\swiftpeek\current\swiftpeek.exe` junction
  path, so the entry survives upgrades.
- **Release workflow** (`.github/workflows/release.yml`) runs on a `v*` tag or by hand. It
  checks the tag against the Cargo version, builds in release, runs the budgets, signs with
  SignPath only if `vars.SIGNPATH_ORGANIZATION_ID` is set (otherwise warns), runs `dist`,
  uploads the artifacts and creates a **draft** release with CHANGELOG notes.
  `docs/release.md` is the checklist; ADR-0014 records the decisions.
- **Docs and community**: README rewritten (GIF, 60-second quickstart, commands, shortcuts,
  v0.1 expectations). The GIF `docs/assets/swiftpeek-demo.gif` (204 KB, 13 frames) is
  generated by `docs/assets/make-demo-gif.py` from headless MCP screenshots of scenario 1.
  Also new: `CHANGELOG.md`, issue templates (bug with `swiftpeek doctor --json`, SwiftUI
  support, feature) and a PR template. `docs/mcp.md` (`--exe`), `docs/diagnostics.md`,
  `docs/manual-checklist.md` (W10, W12) and ARCHITECTURE §1/§5/§7 are updated.
- **Corpus extension**: 8 new screens (22–29: recipe detail, sign-up validation, expense
  tracker, notification settings, habit tracker, photo feed, order tracking, appearance
  settings) with EXPECTED notes, snapshots and 2 new goldens (24 dark, 26). They brought these
  fixes:
  - a stored property and a method sharing a base name (`expenses` / `expenses(in:)`): calls
    go to the method;
  - `trim(from:to:)` on `Circle` / `Ellipse` draws arcs (de Casteljau subdivision of the
    Bézier quarter arcs, deterministic), with round caps from `StrokeStyle(lineCap: .round)`
    and quarter-turn `rotationEffect` on arcs (progress rings);
  - a `Stepper` whose label is a `LabeledContent` no longer wraps its label.
- **Known debts of 8b fixed**:
  - presenting a sheet, alert or dialog now resigns the focused field below it (the sheet's
    own `onAppear` focus is kept);
  - "Actual size" (Ctrl+0) fits the work area when the device at 100 % would not;
  - the IME composition and candidate windows follow the caret (`WM_IME_STARTCOMPOSITION`,
    `ImmSetCompositionWindow` / `ImmSetCandidateWindow`; the caret rect comes from the
    engine's `View.caret`).

## Decisions and ADRs
- **ADR-0014** (new): release engineering and budget gates. It covers the reproducible zip,
  Scoop / winget manifests generated from templates, SignPath signing (conditional), draft
  releases only, budget thresholds per machine, the `agentconf` crate and the setup fuzz
  target, and the fixture isolation for the startup gate.
- No async runtime, no new third-party runtime dependency. `miniz_oxide` and `crc32fast` are
  xtask-only and were already in the lock through `png`.
- Version bumped to `0.1.0` (workspace).

## Deviations from the plan
- **Not published**: no git remote exists, nothing was pushed, no GitHub release, no winget /
  Scoop submission. The `v0.1.0` tag exists only locally. The manifests in `target/dist` say
  `OWNER/swiftpeek` unless `--repo` is given (the release workflow passes
  `github.repository`).
- **Signing**: the pipeline is ready, but SignPath (OSS program) needs an application by the
  maintainer. Until then releases are unsigned and SmartScreen may warn (stated in CHANGELOG).
- **Manual checklist** (W1–W22): not re-run by hand on the release build in this stage. The
  live sessions drove the real window through the bridge (open, tap, type, back, screenshots),
  and the shell-win changes are covered by unit tests. W10 (Ctrl+0 fit) and W12 (IME, no
  IME installed here) should be checked by hand before publishing (`docs/release.md`).
- aarch64-pc-windows-msvc is not built (x86_64 only); Linux goldens are still unverified
  (CI has never run: no remote).

## Known issues / debt
- **UI-tree frames are layout frames**, not clipped by `.clipped()`, scroll views or the
  screen. Seen live: the missing-asset placeholder (`scaledToFill`) reports 370×370 at y = −7
  but is drawn 200 pt high. Stage 10 (offscreen content, overlaps) should add visible frames.
- Opening a file inside a large repository indexes the whole project root on the cold path
  (about +250 ms with this repository's fixtures). Lazy / incremental indexing belongs to
  Stage 14 (real projects at scale).
- `check_eval` on a self-recursive view still takes about 1 s in the fuzz harness (the
  interpreter's limits are reached before the runtime's new check applies). The app path is
  fixed; tighten it if the fuzzer reports eval timeouts.
- `trim` is supported on `Circle` / `Ellipse` only; `rotationEffect` is applied only as
  quarter turns on arcs (other rotations are ignored, as before).
- A `Button` label with `.foregroundStyle(.secondary)` gets a light tint (hierarchical
  semantics are ambiguous). Corpus 22's heart shows it.
- The IME placement is implemented but not yet checked with a real IME (W12).
- Scenario fixture wording: the agent flagged "Favorited 1 times" (the fixture's own text, kept
  on purpose).

## Metrics (Windows 11, Rust 1.100.0, 2026-12-13)
- Tests: **734 passed**, 2 ignored, 0 failed (`cargo test --workspace`, debug, all green); fmt and clippy
  `-D warnings` clean.
- Release `swiftpeek.exe`: **14 658 560 bytes (13.98 MiB)**, budget 15 MiB. Zip 4.98 MB,
  reproducible (two builds, same SHA-256).
- `xtask budgets` (acceptance 01, 5 runs, release): first preview frame **median 231 ms**
  (205–318 ms); window created 112–164 ms, preview evaluated 157–252 ms. Idle CPU **0.0 ms
  over 10 s**, working set **26.0 MiB**. Corpus 01 gives the same results. Before the fixture
  isolation, the median was 473 ms because the cold start indexed the whole repository.
- Fuzz: `xtask fuzz --target setup` 60 s (debug), 1.30 M inputs, 0 failures. Campaign
  `--target all --seconds 600 --jobs 2` (release): first run found the self-recursive view timeout (fixed above); rerun **81 710 inputs in 600 s, 0 failures** (about 135 inputs/s; render checks dominate).
- Live acceptance: scenario 1 17 turns / 21 s / $0.48, scenario 2 8 turns / 19 s / $0.37.

## Pointers for Stage 10 (HIG checks & richer diagnostics)
1. Start from the UI tree: add **visible frames** (clip by `.clipped()`, scroll viewports and
   the screen). Offscreen content, truncation and overlap checks need them, and the live agent
   was confused by the unclipped frame of a `scaledToFill` placeholder (acceptance 02).
2. HIG checks belong to the runtime's rendered result (frames + pixels): touch targets
   (< 44×44 pt), the safe area / Dynamic Island overlap (device chrome geometry in
   `swiftpeek-devices`), contrast on rendered pixels, and truncated text (the text system knows
   when it elides). Report them as diagnostics with `element` refs, and make
   `get_diagnostics` filter by category.
3. Overlays in the window (shell-win) should be optional and deterministic. The screenshot
   PNG must stay byte-identical without them.
4. Before Stage 10 work, publishing v0.1.0 needs the maintainer's OK. Follow
   `docs/release.md`: create the GitHub repo, push, apply to SignPath, run the manual
   checklist (W10, W12), push the tag, review the draft release, then submit winget / Scoop.
