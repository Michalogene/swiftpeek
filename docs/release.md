# Releasing SwiftPeek

The maintainer's checklist (ADR-0014). Nothing here publishes by itself: a tag push produces a
**draft** release; making it public, the Scoop bucket and the winget PR are explicit steps.

## 1. Before tagging (reference machine, Windows 11)
```text
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
node --test ".github/scripts/*.test.mjs" "editors/vscode/test/*.test.js"
cargo build --release -p swiftpeek -p xtask
target/release/xtask budgets target/release/swiftpeek.exe          # 300 ms startup budget
target/release/xtask fuzz --seconds 600 --jobs 2 --target all      # no failure
target/release/xtask dist target/release/swiftpeek.exe --repo <owner>/swiftpeek
target/release/xtask vsix
winget validate --manifest target/dist/winget
```
Keep the mouse away from the window while `budgets` measures idle CPU (hovering animates the
toolbar). Then the manual checklist (`docs/manual-checklist.md`) on the release build and the
live acceptance session below.

### Live acceptance with an agent
1. Extract `target/dist/swiftpeek-<version>-x86_64-pc-windows-msvc.zip` to a folder outside
   the repository (this is "the installed binary") and run `swiftpeek setup claude` from it.
   `swiftpeek doctor` must show the Claude Code entry pointing to that executable.
2. In a new Claude Code session, run both scenarios of `fixtures/acceptance/` (their
   `EXPECTED.md`): open the preview, screenshot light + dark, type, tap, navigate forth and
   back, read the UI tree and the diagnostics. The window must show every step. Give the
   agent plain-language steps, not the `EXPECTED.md` files, and compare its report with them.
   Non-interactively, from a copy of the fixtures:
   `claude -p "<steps>" --allowedTools mcp__swiftpeek --output-format stream-json --verbose`.
3. Record the outcome in the stage handoff.

## 2. Tag and build
Set the date of the version in `CHANGELOG.md` to the day of the tag.
```text
git tag -a v<version> -m "SwiftPeek <version>"
git push origin v<version>          # needs the maintainer's explicit OK
```
`.github/workflows/release.yml` checks the tag against the workspace version, builds, runs the
budgets (1 s startup hard limit on shared runners), signs when SignPath is configured, runs
`xtask dist` and `xtask vsix`, and creates the draft release with the zip, its `.sha256` and the
VSIX. Its text is the changelog section of the version (`target/dist/release-notes.md`). The `dist`
artifact of the run also holds the filled-in Scoop and winget manifests.

## 3. Publish (explicit OK)
Submit the Scoop and winget manifests of the `dist` artifact **of the tag's run** (`gh run download <id> -n
dist`), not those of a local build: they hold the hash of the archive that GitHub built, and two machines do
not give the same executable. Compare it with the `.sha256` of the release.

1. Review the draft release notes (the version's section of `CHANGELOG.md`) and publish the draft.
2. Scoop: commit `scoop/swiftpeek.json` as `bucket/swiftpeek.json` of a repository named `scoop-swiftpeek`
   (`scoop bucket add swiftpeek https://github.com/<owner>/scoop-swiftpeek`).
3. winget: `winget validate --manifest <dir>` then a PR to `microsoft/winget-pkgs` under
   `manifests/s/SwiftPeek/SwiftPeek/<version>/` (for example with `wingetcreate submit`).
4. Check the installs: `scoop install swiftpeek` / `winget install SwiftPeek.SwiftPeek`, then
   `swiftpeek doctor` and `swiftpeek setup claude` (the Scoop entry must use the `current`
   path).

## VS Code extension and docs site (explicit OK)
- `cargo xtask vsix` writes `target/dist/swiftpeek-vscode-<version>.vsix`; the release workflow attaches
  it to the draft. Anyone can install it with `code --install-extension <file>`. To publish that same
  file: `npx @vscode/vsce publish --packagePath <file>` (Marketplace, publisher `swiftpeek`, to be
  created once) and `npx ovsx publish <file>` (Open VSX: Cursor, VSCodium…).
- Docs site: in the repository settings, choose GitHub Actions as the Pages source (once), then
  `gh workflow run site.yml`. Preview it locally with `cargo xtask site` (`target/site/index.html`).
- Triage labels: `gh workflow run triage.yml` (once, and after changing `.github/labels.json`).
- Bump `version` in `editors/vscode/package.json` and `plugins/swiftpeek/.claude-plugin/plugin.json`
  with the workspace version (a test compares them).

## Code signing (once)
Apply to [SignPath Foundation](https://signpath.org/) with the public repository; then set the
repository variables `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT_SLUG`,
`SIGNPATH_SIGNING_POLICY_SLUG` and the secret `SIGNPATH_API_TOKEN`. Until then the workflow
builds unsigned executables and says so.
