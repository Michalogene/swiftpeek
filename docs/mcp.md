# SwiftPeek MCP server

`swiftpeek mcp` speaks the [Model Context Protocol](https://modelcontextprotocol.io) over
stdio: one JSON-RPC 2.0 message per line on stdin, responses on stdout, nothing else on
stdout. Design: ADR-0011 (server), ADR-0012 (bridge), ARCHITECTURE §3 and §4.10.

- `swiftpeek mcp` (Windows) is a bridge to the SwiftPeek app — the floating iPhone window —
  over a per-user named pipe. It launches the app on the first tool call if it is not running
  (`SWIFTPEEK_HIDDEN=1` keeps the window hidden). The human and every connected agent share
  the same sessions: each preview session is one window, with the same `generation` and
  state for everyone; edits saved in an editor reload the windows of the edited project.
- `swiftpeek mcp --headless` runs the engine in-process, without a window (CI, remote agents,
  and the only mode on other platforms).

Configure an agent with `swiftpeek setup claude|cursor|codex` (user scope; `--project` for
`.mcp.json` / `.cursor/mcp.json` in the current directory): it adds the entry below with the
absolute path of the running `swiftpeek.exe`, prints the diff, leaves an equivalent entry
alone and replaces a different one only with `--force` (`--dry-run` writes nothing; ADR-0013).
`--exe <path>` writes another executable instead (a stable copy, a shim target); run from a
Scoop install (`…\apps\swiftpeek\<version>\`), the entry points to the `current` junction so
it survives upgrades (ADR-0014).
`swiftpeek doctor` then shows what each agent will launch. By hand, for any MCP client that
launches stdio servers:
```json
{ "mcpServers": { "swiftpeek": { "command": "C:\\path\\to\\swiftpeek.exe", "args": ["mcp"] } } }
```
Codex (`~/.codex/config.toml`):
```toml
[mcp_servers.swiftpeek]
command = 'C:\path\to\swiftpeek.exe'
args = ["mcp"]
```

Checked with the official MCP Inspector (`npx @modelcontextprotocol/inspector@2.19.0 --cli
swiftpeek.exe mcp [--headless] --method tools/list`, and `tools/call` of `open_preview` and
`screenshot`), headless and through the bridge (Stage 8b).

## Protocol versions
| Era | Versions | How |
|---|---|---|
| Handshake | `2024-11-05`, `2025-03-26`, `2025-06-18`, `2025-11-25` | `initialize` → the client's version if supported, else `2025-11-25`; then `tools/list`, `tools/call`, `ping`. |
| Stateless | `2026-07-28` | No handshake: each request carries `_meta["io.modelcontextprotocol/protocolVersion"]`. `server/discover` returns the supported versions, capabilities, instructions and server info. Results carry `resultType: "complete"`; `tools/list` adds `ttlMs` and `cacheScope`. An unknown version is error `-32022` with `data.supported`. |

Only the `tools` capability is offered. Batches are accepted; notifications and responses from
the client are ignored; a message over 32 MiB or invalid UTF-8 is a parse error (`-32700`).

## Sessions
A **session** (`s1`, `s2`…) is one open preview with its own view state, element refs,
`generation`, environment (device, appearance, Dynamic Type, locale, theme) and reported
diagnostics; in the app, each session is one window (its title ends with `[s2]`). Stage 14c,
ADR-0027.

- `open_preview` returns `session`. Without `session` or `new_session` it opens in the
  **default session** — the one opened (or reopened) last — replacing what it showed, so a
  client that ignores sessions keeps the one-preview behavior. `new_session: true` opens a
  new session (a new window), which becomes the default; `session: "s1"` opens in that one.
- Every other tool but `capabilities` and `list_sessions` takes `session?` (default: the
  default session), and every result names the `session` it acted on.
- `list_sessions` lists them (`session`, `file`, `root`, `preview`, `title`, `stale`,
  `generation`, `device`, `appearance`, `default`); `close_session {session}` closes one
  (its window), and the default falls back to the session opened last among the others.
- Session ids are never reused while the engine runs; a failed `open_preview` with
  `new_session` leaves no session behind. An unknown id is `session.not-found` (with the open
  `sessions`).
- Sessions of the same SwiftPM / Xcode target share its index and resources: a second window
  on the same target reads nothing from disk, and the app's reload after a save refreshes
  them once for all its windows. A save reloads only the windows whose target (or folder)
  contains the changed file (`Scope::covers`).
- `swiftpeek <file>` with the app running shows the file in the window that already shows it,
  else in the empty window, else in a new window.

## Tools
Arguments in full, generated from the schemas: [MCP tool reference](tools.md). How to make an agent use
them well: [Using SwiftPeek with agents](agents.md).

Every tool result has a text block (a one-line summary, then the data as compact JSON),
`structuredContent` (the same data) and `isError`. Actions (`tap`, `drag`, `type_text`, `scroll`,
`navigate_back`, `set_environment`, `reset_state`) settle before returning and accept
`screenshot: true` to append the resulting PNG.

| Tool | Arguments | Result data |
|---|---|---|
| `open_preview` | `path`, `preview?` (index or name), `view?` (a `View` type), `root?` (index every Swift file under this folder instead of the file's target), `session?` or `new_session?` | `session`, `previews`, `active`, `generation`, `reloaded`, `stale`, `state` (`kept` / `reset` cells on a reload), `title`, `target` (when the file belongs to a SwiftPM / Xcode target: `name`, `kind`, `project`, `dependencies`, ADR-0026), `diagnostics` counts, first `warnings`, `note` |
| `screenshot` | `appearance?: current\|light\|dark\|both`, `scale?` (0.5–3, default 2), `frame?` (draw the device around the screen) | sizes, `frame`; PNG image block(s) |
| `get_ui_tree` | `root?` (target), `depth?`, `include?: [frames, hidden, state, source, nodes, accessibility]` | `elements` (refs, roles, labels, values — an `.accessibilityLabel` / `.accessibilityValue` wins over the text shown —, `hint` and `traits` when set, `accessibilityHidden`, ids, frames, `visibleFrame` / `offscreen`, flags, `gestures` such as `"drag"` or `"tap×2, longPress"`), `navigation`, `presentations`, `focused`; with `accessibility`: the inspector's VoiceOver stops in order (`index`, `ref`, `role`, `speech` such as `"Share, Button, Shares the profile"`, `id`, visible `frame`, `issues`: `no-label`, `symbol-label`, `small-target`) |
| `tap` | `target`, `count?` (1–3: `onTapGesture(count:)`), or `duration?` (seconds, 0–60: a long press on the virtual clock) | action result |
| `type_text` | `target?` (default: focused field), `text`, `replace?`, `submit?` | action result |
| `press_key` | `key` (`return`, `escape`, `backspace`, `delete`, `left`, `right`, `home`, `end`) in the focused field; `escape` with no field focused goes back | action result |
| `scroll` | `target?` (scroll view), `direction` + `amount?`, or `to` (target to bring into view) | action result |
| `drag` | `from` (target or point), `to` (target or point) or `by: {dx, dy}`, `steps?` (1–120, one frame each; default from the distance), `hold?` (seconds the finger rests first; 0.5 lifts a `draggable` view) | action result: `DragGesture` handlers ran, or the scroll view under the finger scrolled, or a pull of 60 pt at the top ran `refreshable`, or the view was dropped on a `dropDestination` |
| `navigate_back` | — | action result (pops the stack or dismisses the top presentation) |
| `set_environment` | `device?`, `appearance?`, `orientation?` (`portrait` / `landscape`), `dynamic_type?` (`xSmall` … `large` … `accessibility5`, or `ax1`…`ax5`), `locale?` (one of the `capabilities` locales: `en_US`, `en_GB`, `fr_FR`, `de_DE`, `es_ES`, `it_IT`, `pt_BR`, `ja_JP`, `zh_CN`, `zh_TW`, `ko_KR`, `ar`, `he_IL`; other identifiers fall back by language), `layout_direction?` (`leftToRight` / `rightToLeft`; default: the locale's), `theme?` (`auto` — the device's iOS: `ios18` for the 16 Pro / 16e / SE, `ios26` Liquid Glass for the 17 family and Air —, `ios18`, `ios26`) | action result (`locale`, `layoutDirection`, `theme` added); unknown devices / sizes / locales are errors (`environment.unknown-device`, `environment.unknown-dynamic-type`, `environment.unknown-locale`) |
| `get_diagnostics` | `severity?` (minimum), `category?` (one or an array), `code?` (code or prefix: `hig.contrast`, `hig`, `runtime.`), `element?` (a ref) | `diagnostics` (each with `element` when it maps to one; HIG ones also carry `frame`), `counts`, `byCategory` |
| `reset_state` | — | action result (state, navigation, focus cleared) |
| `list_sessions` | — | `sessions` (see Sessions), `default` |
| `close_session` | `session` | `closed`, `default` (the new default, or `null`) |
| `capabilities` | — | version, theme, devices (with their cutout), appearances, orientations, dynamic types, locales (`id`, `name`, `rightToLeft`), layout directions, modules (supported / stubbed), views, modifiers, mapped symbol count |

**Frames**: `frame` is the layout frame `[x, y, width, height]` in points. When only part of
it is drawn — cut by `.clipped()` / `clipShape`, a scroll view or list viewport, or the
screen — the element also has `visibleFrame`, the part that is; `offscreen: true` means none
of it is (scrolled out, clipped away, off screen). A `scaledToFill` image in a 200 pt
`.clipped()` frame has a larger `frame` and a 200 pt high `visibleFrame`.

**HIG checks** (`category: "hig"`, ADR-0015): computed for the current settled screen when
`get_diagnostics` is asked for them (no `category`, or one that includes `hig`), cached per
generation, and never part of action diffs. Each names the `element` and the `frame` (screen
points) concerned. Codes: `docs/diagnostics.md`. In the window, Ctrl+H (or the checklist
button of the toolbar) draws them over the screen; screenshots never contain them.

**Action result**: `generation`, `reacted` (the target handled the input; `false` for a
disabled control), `changed` (the settled UI tree or pixels differ), `target` (the element
acted on), `diff` (`title`, `presented`, `dismissed`, `added`, `removed`, `changed`, at most 25
entries), new `diagnostics`, `stale`, `device`, `appearance`.

`generation` grows only when a preview is opened or an action changes the settled result.

**Reload**: opening the preview that is already open (or a save, in the app) keeps each
`@State` / `@AppStorage` value whose view identity, property name and initial-value source are
unchanged and whose type still matches; `state` reports the cells kept and reset. Navigation
and presentations are reset. A save that breaks the file keeps the last good render
(`stale`).

## Targets
| Form | Meaning |
|---|---|
| `"e12"` or `{ "ref": "e12" }` | A ref from the last `get_ui_tree`; stable while the view's identity is. |
| `{ "id": "loginButton" }` | `accessibilityIdentifier`. |
| `{ "text": "Sign in" }` (or a plain string) | Exact visible text, then an element label, then a substring. |
| `{ "role": "button", "name": "Save" }` | Role from the UI tree and label. |
| `{ "point": { "x": 120, "y": 300 } }` | Screen point (pt). |

Several matches are never guessed: the result is `target.ambiguous` with the candidates.

## Tool error codes
Errors are tool results with `isError: true` and `structuredContent.error = { code, message,
… }`; the session stays usable.

| Code | Meaning |
|---|---|
| `arguments.invalid` | Missing, unknown or ill-typed argument (the message names it). |
| `preview.none` | No preview is open (in the addressed session): call `open_preview` first. |
| `session.not-found` | No session has that id; `sessions` lists the open ones. |
| `file.not-found` | The path is not a file, or `root` is not a directory. |
| `file.outside-root` | The file is not under the given project root. |
| `preview.not-found` | No preview with that index / name, no `View` type to fall back to, or the preview cannot be evaluated. |
| `target.not-found` | Nothing on screen matches the target. |
| `target.stale-ref` | The ref's view is gone; call `get_ui_tree` again. |
| `target.ambiguous` | Several elements match; `candidates` lists them. |
| `target.not-actionable` | The match cannot receive the input (not tappable, not a field…); `matches` lists what was found. |
| `target.no-focus` | `type_text` without a target while no field is focused (`press_key` then answers `reacted: false`). |
| `target.no-scroll-view` | No scroll view on screen / around the `to` target. |
| `environment.unknown-device` | `device` is not a known profile (`devices` lists them). |
| `engine.png` | PNG encoding failed (should never happen). |
| `engine.internal-error` | A bug in SwiftPeek: the command failed, the engine recovered (`recovered`). Please report it. |
| `app.launch-failed` | (bridge) The app could not be started. |
| `app.unreachable` | (bridge) The app did not answer on its pipe within 10 s. |
| `app.version-mismatch` | (bridge) A running app of another version owns the pipe: run `swiftpeek quit`, then retry. |
| `app.disconnected` | (bridge) The connection to the app was lost twice in a row. |
| `ipc.invalid` | (pipe) A malformed message reached the app. |

An unknown tool name is the JSON-RPC error `-32602`. Diagnostics about the previewed code
(syntax, imports, runtime faults, rendering) are not tool errors: see `docs/diagnostics.md`.
