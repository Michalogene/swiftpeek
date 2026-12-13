# ADR-0013 — Agent setup and doctor

- Status: accepted (Stage 8b)
- Date: 2026-12-13

## Context
ARCHITECTURE §3 and §7 promise `swiftpeek setup <claude|cursor|codex>` ("idempotent MCP
configuration for each agent, shows the diff, never overwrites silently") and `swiftpeek
doctor` ("environment and configuration checks"). §7 suggested delegating Claude Code to
`claude mcp add swiftpeek -- <exe> mcp`. The agents keep their MCP servers in user files we do
not own: Claude Code in `~/.claude.json` (a large JSON file it rewrites itself, also holding
per-project state), Cursor in `~/.cursor/mcp.json`, Codex in `~/.codex/config.toml`. Those
files must survive our edit intact. Constraints: no new dependency without need, testable
without the agents installed, deterministic output.

## Decisions

### 1. Write the files ourselves, for every agent
`setup` edits the configuration file directly instead of calling `claude mcp add`:
- it works without the agent's CLI on `PATH` and can be tested with a temporary home;
- it can show the exact diff before writing and detect an existing, different entry;
- one code path for the three agents.

Files (user scope by default): Claude Code `~/.claude.json` (`$CLAUDE_CONFIG_DIR/.claude.json`
when set) top-level `mcpServers`; Cursor `~/.cursor/mcp.json`; Codex
`~/.codex/config.toml` (`$CODEX_HOME/config.toml`) table `[mcp_servers.swiftpeek]`.
`--project` writes the project-scope file in the current directory instead: `.mcp.json`
(Claude Code) or `.cursor/mcp.json` (Cursor); Codex has no project scope. The home is
`USERPROFILE` (else `HOME`).

The entry is `{"command": "<absolute path of the running swiftpeek.exe>", "args": ["mcp"]}`
(`\\?\` prefixes removed). A development build gets a note suggesting to re-run setup from the
installed binary.

### 2. Never silent, always idempotent
- An entry that launches the same program (paths compared case-insensitively, `/` = `\`)
  with the same arguments is **left alone**, whatever extra fields it has (`type`, `env`):
  "Already configured", nothing written, exit 0.
- Otherwise the change is printed as a unified diff. A missing entry is added (exit 0). A
  **different** `swiftpeek` entry is replaced only with `--force`; without it nothing is
  written and the command exits 1 with the `--force` command to run. `--dry-run` shows the
  diff and writes nothing.
- A file that cannot be edited safely (JSON with comments, `mcpServers` not an object, a
  TOML server defined as an inline table or with dotted keys) is refused (exit 2) with the
  entry to add by hand.
- Writes go to `<file>.swiftpeek-tmp` then rename over the file (atomic on NTFS), so an agent
  never reads half a file.

### 3. Format-preserving textual edits, no new dependency
`serde_json` (already a dependency) sorts object keys when it re-serializes, which would
rewrite `~/.claude.json` entirely. So the document is validated with `serde_json`, then
edited **in place**: a small span scanner finds the root object, `mcpServers` and the
`swiftpeek` member; the new text is spliced in with the document's indentation unit (spaces or
tabs), line endings (LF / CRLF) and BOM; key order and every other byte are kept. The result
is parsed again and must contain exactly the entry, otherwise nothing is written.

For TOML, only the `[mcp_servers.swiftpeek]` table is touched: a line scanner (aware of
multi-line arrays and strings) finds the table, its `command` and `args` keys (basic and
literal strings, string arrays over several lines), replaces or inserts those two keys and
keeps the other keys, sub-tables (`[mcp_servers.swiftpeek.env]`) and comments. A new table is
appended at the end. Paths are written as TOML literal strings (`'C:\…'`). A TOML crate
(`toml_edit`, ~10 dependencies) was not needed for this.

### 4. `doctor` reads, never acts
`swiftpeek doctor [--json] [file.swift]` prints one line per check (`ok`, `info`, `warn`,
`FAIL`) and exits 1 only on a failure:
- `version` and executable path; `platform` (OS, architecture, system DPI);
- `engine`: an in-memory preview (text + an SF Symbol) is evaluated and rasterized, and the
  pixels are checked for text and the symbol — interpreter, fonts, symbol table and
  rasterizer in one go, with its time;
- `app`: connects to this user's pipe (`SWIFTPEEK_INSTANCE` honoured) **without launching the
  app**; a running app must answer `hello` within 3 s with the same version and wire
  version (else a warning suggests `swiftpeek quit`);
- one check per agent configuration found (Claude Code user, local — `projects["C:/…"]` in
  `~/.claude.json` — and project scopes; Cursor user and project; Codex): entry pointing to
  this binary (`ok`), to another existing binary (`info`), to a missing file or with unexpected
  arguments (`warn`, with the `setup … --force` command), not configured (`info`);
- `file` (optional): project root, previews found, syntax errors in the project.

`--json` gives the same report as `{version, checks: [{id, status, message, data}], failures,
warnings}` for agents and scripts.

### 5. Opt-in startup timings
`SWIFTPEEK_TIMING=1` makes the app log milestones on stderr with the time since process
creation (`GetProcessTimes`): main entered, pipe created, engine created, window created,
preview evaluated, text system ready, first frame rendered, first frame presented, first
preview frame presented. Any other value is a file path the lines are appended to (the app
started by the launcher has no console). It is used to measure the startup budget
(ARCHITECTURE §1) on release builds and costs nothing when off. Wall-clock time is used only
for this log, never by the engine.

### 6. Startup path: no wasted rasterization, no wait on window creation
Measuring the budget showed two costs on the startup path (first preview frame at
305–346 ms, budget 300 ms):
- every engine `Session` rasterized the full device frame (1206×2622 at 3×) after each
  evaluation, although the window rasterizes its own frame at the window's scale and MCP
  screenshots rasterize on demand. Sessions opened by the engine now call
  `Session::set_rasterize(false)`: change detection compares the view tree and the display
  list (`DisplayList: PartialEq`; equal lists rasterize to equal pixels), and pixels are made
  only for a screenshot or the window. Direct users of `Session` (tests, CLI `render`) keep
  rasterizing by default.
- `CreateWindowExW` takes ~110–130 ms for the first window, and the engine waited for the
  window's DPI before rendering. The placement (monitor under the cursor, work area, DPI,
  zoom) is now computed **before** the window is created, so the engine renders in parallel;
  the first frame is posted to the window once it exists.

Result on a release build: first preview frame presented 187–225 ms after process creation.

## Consequences
- ARCHITECTURE §7 is updated: `setup claude` edits `~/.claude.json` instead of calling
  `claude mcp add`. If Claude Code rewrites `~/.claude.json` from a stale in-memory copy while
  it is running, the entry could be lost; the reload hint says to restart Claude Code, and
  `doctor` shows whether the entry is there.
- The scanner handles the JSON its own validation accepted; unusual but valid layouts (the
  server inside a nested object, duplicate keys) follow `serde_json`'s reading (last key wins).
- Scoop / winget installs (Stage 9) may prefer a stable shim path over the versioned
  executable path; `setup` would then need an `--exe` option.
