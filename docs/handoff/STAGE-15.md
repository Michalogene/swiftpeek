# Handoff — Stage 15: ecosystem and community

## Summary
Last planned stage (v0.3). SwiftPeek can now be presented, installed into agents and editors, and
contributed to: reference pages generated from the code, a static documentation site, a Claude Code
plugin with a skill, a VS Code extension, guides for symbols and devices, and deterministic issue
triage. Decisions are in **ADR-0028**. Nothing was pushed or published.

## Delivered
- **Generated reference** (`xtask/src/docs.rs`, `cargo xtask docs [--check]`): `docs/tools.md` (every
  tool and argument, from `tool_specs()`) and `docs/compatibility.md` (modules, views, modifiers,
  devices, from `capabilities`), committed and checked by a test.
- **Docs site** (`xtask/src/site.rs`, `xtask/site/style.css`, `cargo xtask site [--out] [--repo]
  [--check]`): 17 pages and every ADR as static HTML, light and dark, no script, reproducible. The link
  check covers every Markdown file of the repository, anchors included. `.github/workflows/site.yml`
  deploys to GitHub Pages, by hand only.
- **Agent plugin** (`plugins/swiftpeek/`, `.claude-plugin/marketplace.json`): MCP entry and
  `skills/swiftpeek/SKILL.md`; `docs/agents.md` explains every way to connect an agent.
- **VS Code extension** (`editors/vscode/`): Open Preview (editor button, explorer, palette), Close All
  Preview Windows, Check the Installation, Connect an Agent (shows the diff first), diagnostics in the
  Problems panel on save, MCP server provider for agent mode. `cargo xtask vsix` packages it; the
  release workflow attaches the VSIX to the draft release.
- **Guides**: `docs/contributing/symbols.md`, `devices.md`, `triage.md`; issue forms
  `symbol_request.yml` and `device_request.yml`.
- **Triage** (`.github/workflows/triage.yml`, `.github/scripts/triage.mjs`, `.github/labels.json`):
  area labels, `needs-info`, what this version knows about the requested name, related requests; one
  comment, updated in place. Run by hand, the workflow syncs the labels.
- **Fix**: five strings and comments held mis-encoded characters (`â€¦`), one of them in the `drag`
  schema sent to agents.
- CI: the JavaScript tests run on both systems, the extension's against the debug build.

## Decisions and ADRs
- **ADR-0028**: the repository's Markdown is the only documentation; own site generator with
  `pulldown-cmark`; one skill in one plugin; an extension limited to the CLI and MCP, with a separate
  headless engine for diagnostics; VSIX without `vsce`; triage by rules, without a language model.
- The "Done when" of the stage did not exist: it was written in the roadmap during the stage.

## Dependencies (lightness rule)
`pulldown-cmark` 0.13.6 (MIT, `html` feature only), with `pulldown-cmark-escape` and `unicase`: `xtask`
only. `swiftpeek.exe` links none of them. No npm dependency anywhere.

## Verified by hand
- `claude plugin validate --strict`: marketplace and plugin pass. `claude --plugin-dir … mcp list` lists
  the plugin's server.
- The VSIX was installed, and the extension run in a real extension host, with a throwaway profile of a
  VS Code-based editor (Antigravity, VS Code 1.107): activation, Open Preview, the diagnostic on the
  right line, cleared after the fix was saved, MCP API present, quit.
- The site was looked at at desktop and phone widths; no horizontal overflow.
- Symbol guide: a name was added, compiled, tested and reverted; a missing glyph gives the documented
  message.
- Device guide: an iPhone 17 profile was added as written, rendered in both orientations and reverted.
  With only the profile added, two tests failed and named what was missing.

## Known issues / debt
> **Outdated since 2026-12-19** (see STAGE-16): after this handoff, CI passed on Windows and Linux at
> 9edab71, `site.yml` deployed the site (run 50479097798, Pages source set to GitHub Actions) and
> `triage.yml` ran by hand and created the labels. The first two entries below are kept as history, and
> the README was rewritten in Stage 16, when the VSIX step of `release.yml` also ran for the first time.

- **Never run on GitHub**: `site.yml`, `triage.yml` and the VSIX step of `release.yml`. The triage
  script is tested against a fake GitHub only.
- The first push (commits 13d to 15) failed CI twice, fixed in the next commit: on Linux, the
  project fuzz check of 14b compared with a path that kept its `..`; on Windows, the extension
  attached diagnostics to the canonical path when the folder was opened by a short name or a link.
  `cargo test` stopped at that crate, so the crates after `index` have **not run on Linux since
  13c**: CI now uses `--no-fail-fast`, and its next run may show more.
- The `--import` step of the symbol guide was not run (it downloads two npm packages); the package
  names, versions and inner paths were checked against the registry.
- VS Code itself and Cursor were not tried (not installed); checklist rows W27–W28 cover them. Rows
  W23–W26 (several windows, 14c) have still not been run by hand.
- The Marketplace publisher `swiftpeek` does not exist yet; the extension and the plugin have no icon
  (the Claude plugin directory warns about it).
- The Problems panel describes the first preview on the default device, not the state of the window.
- Plugin and `swiftpeek setup claude` together list the tools twice: documented, not detected by
  `doctor`.
- `actions/*@v4` in the older workflows still run on the deprecated Node 20; the new ones use current
  versions.
- README still describes v0.1 in places (14 MB, two devices, "What to expect from v0.1"): to be
  rewritten for the next release.
- Open from earlier stages: see STAGE-14c.

## Metrics
Windows 11, Rust 1.100.0, 2026-12-19:
- Rust tests: **927 passed**, 2 ignored, 0 failed (915 in 14c): 12 new ones in `xtask` (generated pages,
  links and anchors, self-contained and reproducible site, VSIX, versions, plugin, devices). fmt and
  clippy `-D warnings` clean.
- JavaScript tests: **22 passed** (13 extension, 2 of them against the real engine; 9 triage).
- Site: 47 files, 1.1 MB. VSIX: 14 807 bytes, 8 files.
- Release `swiftpeek.exe` was not rebuilt: the only change in it is the corrected characters (15.90 MiB
  in 14c, budget 20 MiB).

## Pointers for what comes next
The roadmap has no Stage 16. The natural next step is releasing v0.3:
1. Get CI green on both systems (see Known issues); run `triage.yml` by hand once to create the labels.
2. Bump the version in `Cargo.toml`, `editors/vscode/package.json` and
   `plugins/swiftpeek/.claude-plugin/plugin.json` (a test compares them), refresh the README, close the
   `[Unreleased]` section of the changelog.
3. Follow `docs/release.md`: manual checklist (W23–W28 first), live acceptance, tag, draft release; then
   Pages, Marketplace and Open VSX.
