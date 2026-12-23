# Packaging

Templates filled in by `cargo xtask dist <swiftpeek.exe> --repo <owner/name>` (placeholders:
`{{version}}`, `{{url}}`, `{{sha256}}`, `{{SHA256}}`, `{{repo}}`); the filled-in copies land in
`target/dist/scoop/` and `target/dist/winget/` next to the release zip and its `.sha256`.

| Channel | Template | How it is published (maintainer, after the GitHub release is public) |
|---|---|---|
| GitHub Releases | — | `.github/workflows/release.yml` builds, gates and uploads to a **draft** release; publishing the draft is manual |
| Scoop | `scoop/swiftpeek.json` | a bucket repository (`scoop bucket add swiftpeek https://github.com/<owner>/scoop-swiftpeek`), or a PR to `ScoopInstaller/Extras` once the project is known |
| winget | `winget/SwiftPeek.SwiftPeek*.yaml` | `winget validate --manifest target/dist/winget`, then a PR to `microsoft/winget-pkgs` (`manifests/s/SwiftPeek/SwiftPeek/<version>/`), e.g. with `wingetcreate submit` |
| crates.io | — | not published (`publish = false`; the binary needs MSVC and is distributed prebuilt) |

The archive holds `swiftpeek.exe` at its root (winget `NestedInstallerType: portable`, Scoop
`bin`), the README, both licenses, `THIRD_PARTY_NOTICES.md` and the font / icon licenses under
`licenses/`. It is reproducible: rebuilding the same executable gives the same zip bytes.

After installing through Scoop, `swiftpeek setup <agent>` writes the `current` path
(`…\scoop\apps\swiftpeek\current\swiftpeek.exe`) so the MCP entry survives `scoop update`;
winget portable packages already live in a version-independent folder. `--exe <path>` overrides
the path in every case.

## Icon
`assets/icon/swiftpeek.svg` is the drawing (original work, no Apple asset); `cargo xtask icon` writes its PNG
copies for the VS Code extension and the agent plugin. `galleryBanner` in the extension's manifest uses its
dark blue.

## Code signing
Unsigned executables trigger SmartScreen warnings. The plan (ARCHITECTURE §7) is SignPath
Foundation, free for open-source projects: apply with the public repository, then set the
repository variables `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT_SLUG`,
`SIGNPATH_SIGNING_POLICY_SLUG` and the secret `SIGNPATH_API_TOKEN`; the release workflow then
signs `swiftpeek.exe` before zipping it. Without them it builds unsigned artifacts and says so.
