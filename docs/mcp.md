# SwiftPeek MCP server

`swiftpeek mcp --headless` speaks the [Model Context Protocol](https://modelcontextprotocol.io)
over stdio: one JSON-RPC 2.0 message per line on stdin, responses on stdout, nothing else on
stdout. The engine runs in-process, without a window. (Until Stage 8, plain `swiftpeek mcp`
prints a note on stderr and behaves the same.) Design: ADR-0011, ARCHITECTURE §4.10.

Example client configuration (any MCP client that launches stdio servers):
```json
{ "mcpServers": { "swiftpeek": { "command": "swiftpeek", "args": ["mcp", "--headless"] } } }
```

## Protocol versions
| Era | Versions | How |
|---|---|---|
| Handshake | `2024-11-05`, `2025-03-26`, `2025-06-18`, `2025-11-25` | `initialize` → the client's version if supported, else `2025-11-25`; then `tools/list`, `tools/call`, `ping`. |
| Stateless | `2026-07-28` | No handshake: each request carries `_meta["io.modelcontextprotocol/protocolVersion"]`. `server/discover` returns the supported versions, capabilities, instructions and server info. Results carry `resultType: "complete"`; `tools/list` adds `ttlMs` and `cacheScope`. An unknown version is error `-32022` with `data.supported`. |

Only the `tools` capability is offered. Batches are accepted; notifications and responses from
the client are ignored; a message over 32 MiB or invalid UTF-8 is a parse error (`-32700`).

## Tools
Every tool result has a text block (a one-line summary, then the data as compact JSON),
`structuredContent` (the same data) and `isError`. Actions (`tap`, `type_text`, `scroll`,
`navigate_back`, `set_environment`, `reset_state`) settle before returning and accept
`screenshot: true` to append the resulting PNG.

| Tool | Arguments | Result data |
|---|---|---|
| `open_preview` | `path`, `preview?` (index or name), `view?` (a `View` type), `root?` | `previews`, `active`, `generation`, `reloaded`, `stale`, `title`, `diagnostics` counts, first `warnings`, `note` |
| `screenshot` | `appearance?: current\|light\|dark\|both`, `scale?` (0.5–3, default 2) | sizes; PNG image block(s) |
| `get_ui_tree` | `root?` (target), `depth?`, `include?: [frames, hidden, state, source, nodes]` | `elements` (refs, roles, labels, values, ids, frames, flags), `navigation`, `presentations`, `focused` |
| `tap` | `target` | action result |
| `type_text` | `target?` (default: focused field), `text`, `replace?`, `submit?` | action result |
| `press_key` | `key` (`return`, `escape`, `backspace`, `delete`, `left`, `right`, `home`, `end`) in the focused field; `escape` with no field focused goes back | action result |
| `scroll` | `target?` (scroll view), `direction` + `amount?`, or `to` (target to bring into view) | action result |
| `navigate_back` | — | action result (pops the stack or dismisses the top presentation) |
| `set_environment` | `device?`, `appearance?`, `dynamic_type?`, `locale?` | action result (+ `ignored` for values not modelled yet) |
| `get_diagnostics` | `severity?` (minimum), `category?` | `diagnostics` (each with `element` when it maps to one) |
| `reset_state` | — | action result (state, navigation, focus cleared) |
| `capabilities` | — | version, theme, devices, appearances, dynamic types, locales, modules (supported / stubbed), views, modifiers, mapped symbol count |

**Action result**: `generation`, `reacted` (the target handled the input; `false` for a
disabled control), `changed` (the settled UI tree or pixels differ), `target` (the element
acted on), `diff` (`title`, `presented`, `dismissed`, `added`, `removed`, `changed`, at most 25
entries), new `diagnostics`, `stale`, `device`, `appearance`.

`generation` grows only when a preview is opened or an action changes the settled result.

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
| `preview.none` | No preview is open: call `open_preview` first. |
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

An unknown tool name is the JSON-RPC error `-32602`. Diagnostics about the previewed code
(syntax, imports, runtime faults, rendering) are not tool errors: see `docs/diagnostics.md`.
