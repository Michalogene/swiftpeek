# ADR-0028 — Docs site, agent plugin, editor extension and issue triage

- Status: accepted (Stage 15)
- Date: 2026-12-19

## Context
Stage 15 opens SwiftPeek to users and contributors: a documentation site, the agent skill as an
installable package, a VS Code extension, contribution guides, and automated issue triage.
Constraints: small dependencies that are justified, nothing published without the maintainer's explicit
OK, no Apple assets, a wire format that stays internal (ADR-0012), and documentation that cannot
drift silently from the code.

## Decisions

### 1. The repository's Markdown is the documentation; generated pages are committed
There is no second copy of the docs for a site. Two reference pages are generated from the code and
**committed**, like `docs/symbols.md`:
- `docs/tools.md` from `swiftpeek_protocol::tool_specs()` (what `tools/list` answers);
- `docs/compatibility.md` from the `capabilities` answer (promised by ARCHITECTURE §6).

`cargo xtask docs` writes them and a unit test fails when they are stale. Committing them lets GitHub
readers, the site and the triage script use them without building anything.

### 2. `cargo xtask site`: static HTML from our own generator
The generator (`xtask/src/site.rs`) renders the listed pages and every ADR to plain HTML with one
stylesheet, no script on documentation pages and reproducible bytes. Links between
pages become relative; links to other repository files go to GitHub. A link to a missing file **or
heading** is an error, checked for *every* Markdown file by `cargo test`, not only those on the site.

Markdown is parsed by `pulldown-cmark` (MIT; adds `pulldown-cmark-escape` and `unicase`), used by
`xtask` only: the product binary does not link it. mdBook or a JavaScript generator would need
another tool to install, a table of contents file to maintain and a client-side script, and would not
check anchors the way GitHub builds them.

After generation, copy the contents of `landing/` over `target/site/` to replace the home page.
The landing page uses local scripts and shares a self-hosted Recursive subset (OFL) with the docs.
Run `python3 landing/prepare-assets.py` from the root with Pillow to refresh the committed WebP
renders, Swift excerpts and social image. Serving the site requires no asset build or external requests.

Deployment to GitHub Pages is a workflow run by hand (`site.yml`), never on push.

### 3. One skill, packaged as a Claude Code plugin
`plugins/swiftpeek/` holds the plugin: the MCP server entry (`swiftpeek mcp`, from `PATH`) and the
skill `skills/swiftpeek/SKILL.md`. `.claude-plugin/marketplace.json` at the root makes the repository
a marketplace. The skill is a plain file in the Agent Skills format, usable by other agents as it
is. Tests check that the skill and `docs/mcp.md` name every tool, and that versions match.

The plugin cannot know an absolute path, so it needs `swiftpeek` on `PATH`; `swiftpeek setup claude`
(ADR-0013) stays the way that does not. Having both lists the tools twice; the docs say to choose.
`setup` does not install the skill: it edits one entry of one file, and writing files into an agent's
folder is a different promise.

### 4. A VS Code extension without dependencies
`editors/vscode/` is plain JavaScript (no TypeScript build, no npm dependency) over two public
surfaces: the command line (`swiftpeek <file>`, `quit`, `doctor`, `setup`) for the window, and MCP
(`swiftpeek mcp --headless`) for the diagnostics of the Problems panel. It never speaks the pipe's
wire format.

- Diagnostics use a separate headless engine, not the window's session: opening a preview through the
  bridge would change the default session under an agent's feet. The cost is a second process, started
  with the first preview only, and diagnostics that describe the screen as it opens.
- The executable comes from a **machine-scoped** setting or from absolute entries of `PATH`, resolved
  by the extension. `CreateProcess` and `spawn` also search the working directory on Windows: a
  repository containing a `swiftpeek.exe` must never get it run.
- The editor's agent gets the server through `lm.registerMcpServerDefinitionProvider`.

`cargo xtask vsix` writes the package with the reproducible zip writer of `dist`; `vsce` would bring
over a hundred npm packages to zip eight files. The release workflow attaches it to the draft release.
Publishing to the Marketplace or Open VSX is a manual step.

### 5. Deterministic triage, without a language model
`.github/workflows/triage.yml` runs `.github/scripts/triage.mjs` (plain Node, no dependency) on new and
edited issues. Forms make the issues parseable, so rules are enough: area labels, `needs-info` when
the `doctor` report is missing, what the committed reference pages say about the requested API, and
related open requests. A model would cost money, vary between runs and read untrusted text with a
token that can write.

Issue text is untrusted. It is read from the event file, never interpolated in a command, and a
comment contains only names found in our own documentation. The job has `issues: write` and nothing
else, writes one comment per issue and updates it, and never closes an issue.

### 6. One drawing for every icon (update, Stage 20b)
The Marketplace refuses SVG icons and a plugin can only name a file of its own folder, so both need a PNG.
`assets/icon/swiftpeek.svg` is the source (original work, under the licenses of the project); `cargo xtask icon`
draws the copies with our own SVG reader and rasterizer, and a unit test fails when one is stale. The
executable has no icon resource: it would need a resource compiler in the build.

## Consequences
- Changing a tool, a view, a modifier, a module, a device or a symbol requires `cargo xtask docs`;
  the test message says so.
- The version number is also in the plugin and the extension manifests; a test compares them with the
  workspace.
- Node is needed to run the JavaScript tests (`node --test`), in CI and by contributors who touch
  these files. It is not needed to build or use SwiftPeek.
- Workflows that react to issues or deploy the site can only be exercised on GitHub, after a push.
