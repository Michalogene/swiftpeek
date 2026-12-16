# ADR-0014 — Release engineering and budget gates

- Status: accepted (Stage 9)
- Date: 2026-12-13

## Context
Stage 9 turns the Stage 8 application into the v0.1.0 release: ARCHITECTURE §1 budgets must
become gates instead of measurements, the release needs artifacts for GitHub Releases, winget
and Scoop (§7), the executable should be signed, and the agent configuration editor of
`swiftpeek setup` (ADR-0013), which edits files we do not own, must be fuzzed like the other
untrusted inputs. Constraints: no publishing without the maintainer's explicit OK, no new
runtime dependency, reproducible outputs, and no Win32 code outside `crates/shell-win`.

## Decisions

### 1. One workspace version, `0.1.0`
Every crate shares `workspace.package.version`; `swiftpeek --version` reports it, the release
workflow refuses a tag that differs (`v<version>`), and `cargo xtask dist` refuses an executable
that reports another version.

### 2. `cargo xtask dist`: a reproducible zip, its checksum and the manifests
`xtask dist <swiftpeek.exe> --repo <owner/name>` writes to `target/dist/`:
- `swiftpeek-<version>-x86_64-pc-windows-msvc.zip` with `swiftpeek.exe`, `README.md`, both
  licenses, `THIRD_PARTY_NOTICES.md` and the font / icon licenses under `licenses/`, **at the
  root** (winget `NestedInstallerType: portable` and Scoop `bin` expect the executable there);
- `<zip>.sha256` in `sha256sum` format;
- `scoop/swiftpeek.json` and `winget/SwiftPeek.SwiftPeek*.yaml` filled in from `packaging/`.

The archive is reproducible (fixed order, 1980-01-01 timestamps, deflate level 9): rebuilding
the same executable gives the same bytes and hash. The ZIP writer (~100 lines) and SHA-256
(FIPS 180-4, checked against the standard test vectors) live in `xtask`; deflate and CRC-32 use
`miniz_oxide` and `crc32fast`, **already in the lock file** through `png` / `fdeflate` / `flate2`,
pinned and used by `xtask` only. A `zip` / `sha2` crate would have added ~10 crates for this.

Only x86_64 ships in v0.1.0. aarch64 needs a Windows-on-Arm runner to run the gates (an
x64 runner cannot execute the ARM64 binary to check its version and budgets); it is a later
addition to the release matrix.

### 3. Package managers: templates, manual publication
`packaging/scoop/swiftpeek.json` (with `checkver` / `autoupdate`) and the three winget manifests
(schema 1.10, `InstallerType: zip`, `NestedInstallerType: portable`, alias `swiftpeek`) are
templates; `dist` fills in the version, URL and hash. Submitting them (a Scoop bucket or
`ScoopInstaller/Extras`, a PR to `microsoft/winget-pkgs`) is a maintainer step after the GitHub
release is public — never automated.

Upgrade-stable MCP entries: Scoop installs each version in `…\apps\swiftpeek\<version>\` and
points `…\apps\swiftpeek\current` at the latest, so `setup` rewrites a versioned Scoop path to
the `current` one when it exists (`swiftpeek_agentconf::stable_exe_path`); winget portable
packages already live in a version-independent folder. `setup --exe <path>` overrides the path
in every case (shims, custom installs).

### 4. Release workflow: build, gate, sign, draft
`.github/workflows/release.yml` runs on a `v*` tag (or by hand): release build, `xtask
budgets`, code signing, `xtask dist`, artifacts uploaded, and a **draft** GitHub release
holding the zip and its checksum. Publishing the draft is manual. Signing uses SignPath
Foundation (free for open-source projects, ARCHITECTURE §7): the step runs only when the
repository variables `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT_SLUG`,
`SIGNPATH_SIGNING_POLICY_SLUG` and the secret `SIGNPATH_API_TOKEN` exist; otherwise the build is
unsigned and the workflow warns. Applying to SignPath needs the public repository, so v0.1.0 may
ship unsigned.

### 5. `cargo xtask budgets`: the ARCHITECTURE §1 budgets as a gate
`xtask budgets <swiftpeek.exe>` checks, on a release build:
- **size** ≤ 15 MiB (20 MiB since ADR-0023);
- **startup**: the app is launched `--runs` times (default 5) through the launcher, each run on
  its own instance (`SWIFTPEEK_INSTANCE`) with `SWIFTPEEK_TIMING=<file>` (ADR-0013 §5); the
  median "first preview frame presented" must be under `--startup-ms` (default 300) and every
  run under the 1 s hard limit. The fixture's Swift files are first copied to
  `target/budgets/project/` with a `Package.swift`, so the project root is the app's own
  folder: a fixture inside this repository would otherwise belong to the repository's project
  (`.git`) and the cold start would index every fixture (about +250 ms), which measures the
  repository rather than a user's app;
- **idle CPU**: after the first frame and a settle delay, the app's CPU time over
  `--idle-seconds` (default 10) must stay under `--idle-cpu-ms` (default 20 ms, about one
  scheduler tick: 0 % in practice);
- **RAM**: working set under 50 MiB.

Process counters are read with PowerShell's `Get-Process`, so `xtask` keeps
`#![forbid(unsafe_code)]` and no Win32 binding. The timing lines carry the pid of the process that wrote them; the
gate keeps the lines of the process that logged `app started` (the launcher logs its own
`main entered`) and reads that process's counters.

Thresholds by machine: shared CI runners are slower and noisier than a developer machine, so
the CI job and the release workflow gate startup on the **1 s hard limit** (and idle CPU on
50 ms over 10 s) while printing the median; the **300 ms budget** is checked on the reference
machine before tagging (`docs/release.md`). If CI medians prove stable, the CI threshold can be
tightened without a new ADR.

### 6. The configuration editor becomes its own crate, and is fuzzed
The pure part of `setup` — `Format`, `Entry`, `plan`, `read_entry`, the JSON span scanner,
the TOML line scanner, `unified_diff`, `stable_exe_path` — moves from the binary into
`crates/agentconf` (`swiftpeek-agentconf`, platform-independent, `#![forbid(unsafe_code)]`,
depends on `serde_json` only). The binary keeps the file system, the agents' paths and the
command. This lets `xtask` and the cargo-fuzz workspace link it.

`swiftpeek_agentconf::check::check_config` states the invariants for any text and entry:
no panic; a planned write is idempotent (planning again gives `Unchanged`) and reads back as
exactly the entry; in JSON, the parsed document outside `mcpServers.swiftpeek` is unchanged;
`Unchanged` means `read_entry` already finds an equivalent entry. Fuzzers: `cargo xtask fuzz
--target setup` (mutations of `fixtures/setup/` with a JSON / TOML dictionary, both formats;
`--target all` gives one input in four to it) and `cargo fuzz run setup_plan` (nightly). CI
runs a 2-minute stable smoke fuzz of every target on each push.

## Consequences
- ARCHITECTURE §1 ("How it is enforced"), §5 (workspace layout) and §7 (distribution) are
  updated; `docs/release.md` is the maintainer's checklist.
- Nothing in the repository publishes anything by itself: a tag push produces a draft; the
  Scoop / winget submissions and the SignPath application are manual.
- The manifests point to the GitHub repository given by `--repo` (the workflow passes
  `github.repository`); there is no git remote yet, so local runs default to `OWNER/swiftpeek`.
