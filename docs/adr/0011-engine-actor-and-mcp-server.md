# ADR-0011 — Engine actor, protocol crate and a synchronous dual-era MCP server

- Status: accepted (Stage 7)
- Date: 2026-12-12

## Context
Stage 6 (ADR-0010) gave the runtime a headless `Session` that can be tapped, typed into,
navigated and settled on a virtual clock. Stage 7 must let an AI agent drive it reliably:
an engine that owns sessions and numbers settled states, a transport-independent command
protocol (the Stage 8 app reuses it over a named pipe), an MCP stdio server with the tools of
ARCHITECTURE §4.10, and graceful degradation on real-world code (unsupported modules, unknown
views and modifiers, missing assets, runtime faults, broken edits). Constraints: no async
runtime, determinism, no panic reaching the client, small dependencies.

`Session` is not `Send` (the interpreter holds `Rc`), and evaluation needs the large frontend
stack (`swiftpeek_syntax::FRONTEND_STACK_SIZE`).

## Decisions

### 1. The engine is an actor on one dedicated thread
`swiftpeek_engine::EngineHandle` spawns the thread `swiftpeek-engine` with the frontend stack
size and owns an `Engine` there; callers send `Request`s over an `mpsc` channel and block on
the reply. Every command runs inside `catch_unwind`: a panic (always a bug) becomes the error
outcome `engine.internal-error` and the engine **recovers** by reopening the active preview
from its last open command (`Execute::recover`), so the next command works. The handle only moves `Request`s and
`Outcome`s (both `Send`) across threads; the `Execute` trait lets tests inject a panicking
engine.
Dropping the handle closes the queue and joins the thread.

### 2. `crates/protocol`: one typed command set, parsed strictly
`Request { command, screenshot }` / `Outcome { summary, data, images, is_error }` are the only
types the engine sees; `parse_request(tool, args)` turns MCP arguments into a `Command` and
rejects unknown arguments, wrong types and out-of-range values (`scale` 0.5–3) with an
`ArgError` that the server reports as an `isError` tool result (`arguments.invalid`), never as
a crash. Tool names, descriptions and JSON Schemas live in `protocol::tool_specs()` so the
Stage 8 bridge advertises exactly the same tools. Targets (`Target`) are a ref string or
`{ref}`, `{id}`, `{text}`, `{role, name}`, `{point}`.

### 3. Dependency: `serde_json` (no derive), own base64
`serde_json =1.0.157` (MIT/Apache-2.0, already in the lock as a build dependency of
tree-sitter, no proc-macro features) is the JSON model for the protocol, the server and the UI
tree. `serde` derive is not used: arguments are read by hand so error messages name the exact
argument. PNG bytes are encoded by a 30-line RFC 4648 encoder (`protocol::base64_encode`,
tested against the RFC vectors) instead of a crate.

### 4. MCP: synchronous newline-delimited JSON-RPC, both protocol eras
`crates/mcp` is a small synchronous JSON-RPC 2.0 layer over stdin/stdout (one message per line,
batches accepted, messages capped at 32 MiB, invalid UTF-8 → parse error, notifications and
client responses ignored). The official `rmcp` SDK was re-evaluated and rejected: it requires
`tokio` (golden rule 3, no async runtime without an ADR) and adds far more code than the
≈ 370 lines it would replace.

Two protocol eras are served by the same code:
- **Handshake era** (`2024-11-05`, `2025-03-26`, `2025-06-18`, `2025-11-25`): `initialize`
  negotiates the version (the client's if supported, else the latest), then `ping`,
  `tools/list`, `tools/call`.
- **Stateless era** (`2026-07-28`): no handshake; each request carries
  `_meta["io.modelcontextprotocol/protocolVersion"]`; `server/discover` returns supported
  versions, capabilities, instructions and server info; results carry `resultType: "complete"`;
  `tools/list` adds `ttlMs` / `cacheScope`; an unsupported version is error `-32022` with the
  supported list.

Tool results carry a text block (one-line summary + compact JSON), optional `image` blocks
(base64 PNG), `structuredContent` and `isError`. An unknown tool is JSON-RPC error `-32602`;
everything else that goes wrong in a tool is an `isError` result with a stable `code`
(`docs/mcp.md`).

### 5. Semantic UI tree with stable refs, and UI diffs
`get_ui_tree` does not dump runtime nodes; `engine::ui` classifies them into agent-facing
elements (`button`, `textField`, `toggle`, `slider`, `stepper`, `picker`, `link`, `tab`,
`segment`, `navigationBar`, `tabBar`, `list`, `scrollView`, `sheet`, `alert`, `dialog`, `menu`,
`text`, `image`, `placeholder`…) with label, value, identifier, frame, enabled / focused /
selected / hidden and source location; purely structural nodes are omitted. Refs (`e<N>`) are
assigned by node identity in pre-order and kept in an identity → ref map for the whole preview
session, so a ref stays valid while its view's identity does; a ref whose view is gone is
`target.stale-ref`. Every action returns a diff against the previous settled state (screen
title, presented / dismissed layers, added / removed / changed elements, capped at 25).

### 6. Settle and `generation`
An action renders, then runs at most 4 rounds of `Session::settle` + render while the session
is not idle (pending jobs, scroll momentum or a transition). `generation` increases only when
the settled result differs from the previous one (UI tree or pixels) or a preview is opened, so
agents can detect no-ops (`changed: false`); a tap on a disabled control returns
`reacted: false` rather than an error.

### 7. Degradation and last-good-render
- Reopening the same preview after an edit with **syntax errors** keeps the previous session
  and its last good render, marked `stale: true`, with the new syntax diagnostics; a clean
  edit replaces it. A file with no `#Preview` falls back to its first `View` type (noted in
  the result); `view: "Name"` previews any view through an in-memory
  `#Preview { Name() }`.
- Modifiers that belong to a stubbed module (`.modelContainer` from SwiftData…) are
  `runtime.stubbed` **info** and ignored; `@Query` properties start as an empty array.
- Runtime values remember their call site (`NativeValue::site`), so view nodes carry a source
  location and rendering diagnostics (`view.*`, `asset.missing`, `symbol.*`) now have a file
  and range; the MCP layer links a diagnostic to the element (`e<N>`) built at that site.

### 8. Screenshots
Default scale 2 (a 402 × 874 pt iPhone 16 Pro screen is 804 × 1748 px, enough for a model,
half the bytes of @3x); `appearance: "both"` renders light then dark and restores the scheme.
The device frame (`frame` argument of §4.10) is deferred to Stage 8 with the window chrome.

### 9. `swiftpeek mcp` before Stage 8
`swiftpeek mcp --headless` runs the engine in-process. Until the app and its named pipe exist,
plain `swiftpeek mcp` prints a note on stderr and behaves like `--headless`.

## Consequences
- The engine and the protocol are transport-agnostic; Stage 8 adds a pipe transport and the
  window as a second client of the same actor.
- One engine thread serializes all work: a long render blocks other clients (acceptable for a
  single-user preview; fuel limits bound it).
- Supporting a future MCP revision means adding it to the version lists and, if needed, a
  result-shape branch in `crates/mcp`.

## Alternatives considered
- `rmcp` / `tokio`: rejected (async runtime, size), see §4.
- Exposing raw runtime nodes to agents: rejected; too noisy and unstable across stages.
- A `Mutex<Session>` shared across threads: impossible (`Rc`) and would not serialize
  commands with the file watcher of Stage 8.
