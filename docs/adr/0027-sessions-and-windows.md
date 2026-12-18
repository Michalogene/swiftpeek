# ADR-0027 — Preview sessions, MCP addressing and one window per session

- Status: accepted (Stage 14c)
- Date: 2026-12-18
- Amends: ADR-0011 (one active preview), ADR-0012 (one window, one watcher, wire v1),
  ADR-0026 (caches of the last scope)

## Context
Until Stage 14b the engine held **one** open preview: its index, its runtime session, its
refs, its generation, and one environment (device, appearance, Dynamic Type, locale, theme)
for the whole engine; a second `open_preview` replaced it. The window app showed that one
preview in one window, and its watcher followed the active preview's project root. Real
work needs more: a person compares a screen on two devices or in two appearances side by
side, keeps a list and its detail screen open, or works on two projects; an agent verifies a
change on one screen while another stays open. Constraints: clients that ignore the change
must keep the one-preview behavior, the engine stays deterministic and single-threaded, and
the large-project budget of ADR-0026 must hold when two windows show the same target.

## Decisions

### 1. Sessions in the engine
`Engine` holds `sessions: BTreeMap<SessionId, Slot>`. A `Slot` is everything that used to be
per engine: the active preview (index, runtime session, render, snapshot, stale diagnostics,
previews, HIG cache), the element refs, the `generation`, the environment and the set of
diagnostics already reported. `SessionId` (`protocol`, displayed `s1`, `s2`…) numbers are
never reused while the engine runs; an id given to a failed `open_preview {new_session}` is
given again, since the client never saw a session. A session may have no preview (the app's
empty window).

The **default session** is the one opened (or reopened) last (`order`, the most recent last;
closing it falls back to the previous one). A request without `session` addresses it, and an
`open_preview` without `session` or `new_session` opens in it — or creates `s1` when there is
none — so a client that ignores sessions sees exactly the Stage 13 behavior. Window input does
not change the default (a person clicking a window does not redirect agents).

A panic during a command reopens only the session it ran on (`busy`); every session when it
happened outside one.

### 2. Caches shared by scope
The engine-wide caches (`Caches`) are keyed by scope (`Scope: PartialEq`), not by session:
- detected scopes by file (at most 32), re-detected when a manifest's stamp changes;
- one `Arc<ProjectIndex>` per scope: sessions of the same scope share it, and an open clones
  it (`Arc::unwrap_or_clone`) only to refresh it; an in-memory `view:` preview gets an index
  of its own so the generated file never leaks into another session;
- one `Assets` per scope (the incremental rescan of ADR-0026).

After each open, reload or close, entries of scopes no session uses are dropped, but the
newest (so closing and reopening the same file stays warm). With one session this is the
Stage 14b behavior and memory.

**Reload batches.** `Engine::reload_changed(paths)` reloads the sessions whose scope covers a
changed path (`Scope::covers`: a manifest, a new `Package.swift` under the root, a file under a
source directory or a source file not excluded, a resource location; everything under the
root for a folder scope; an empty list means "too many changes": every session). Within one
batch a scope's index is refreshed and its resources scanned once: the second session of the
same target reads nothing from disk and only evaluates and lays out. `bench-project` measures
it (§5).

### 3. MCP addressing
- `open_preview` returns `session` and accepts `session` (open in that one) or
  `new_session: true` (a new session, which becomes the default); both together is
  `arguments.invalid`.
- Every other tool but `capabilities` takes `session?`; the argument is validated by
  `parse_request` (`s` + digits) and lands in `Request::session`. Every result's data names
  the `session` it acted on.
- Two tools: `list_sessions` (id, file, root, preview, title, stale, generation, device,
  appearance, default) and `close_session {session}` (required: an agent cleaning up names
  what it closes). 15 tools in all.
- An unknown id is the tool error `session.not-found` with the open `sessions`.
- The environment is per session: a new session starts at the defaults (iPhone 16 Pro, light,
  `large`, `en_US`, `auto` theme), so its first screenshot does not depend on other sessions.

`docs/mcp.md` documents the model.

### 4. The window app: one window per session
- **Controller.** A message-only window (`HWND_MESSAGE`) on the UI thread owns window life
  cycles. After every engine job the hook compares the engine's session ids with the last
  ones it saw; on a change it stores them in `Shared::sessions` and posts `WM_APP_SYNC`; the
  controller then creates a window for each new session and destroys the windows of sessions
  that are gone. The app starts with session `s1` (the empty window, or the file of
  `swiftpeek app <file>`); its `WinShared` is created before the window so the first frame is
  still rendered while the window is being created (startup budget). When an agent closes the
  last session, the controller asks for a new empty one, so a window always remains.
- **Per-window state.** `WinShared` (session, frame slot, scale, force flag, HIG overlay,
  accessibility inspector, pending drag) replaces the app-wide fields; the hook publishes a
  frame per window, keyed per session. Input, menus, the clipboard copy and dropped files go
  to the window's session (`Engine::input_to`, `Request::in_session`). The title ends with
  the session id (`SwiftPeek — Sources/App/ContentView.swift [s2]`) so a person can tell an
  agent which window they mean.
- **Closing.** Closing a window (toolbar, Ctrl+W, menu) closes its session; closing the last
  window quits the app, as before. "Quit SwiftPeek" closes every window. A window closed by
  the person is remembered until the engine has closed its session, so a concurrent sync does
  not resurrect it.
- **New windows.** Ctrl+N / "New window with this preview" opens the same file and preview in
  a new session. A new window opens on the monitor under the mouse, left of the SwiftPeek
  windows already there, cascading when the row is full (`free_spot`).
- **Watchers.** One `ReadDirectoryChangesW` watcher per *outermost* project root of the open
  sessions (a root inside another is already covered); a debounced batch of relevant paths
  becomes one `reload_changed` job, so a save reloads only the windows of that target.
- **`swiftpeek <file>`** with the app running sends the new wire message `open {path}`
  (wire format v2): the engine (`open_for_person`) reloads the session already showing the
  file, else uses the default session when it shows nothing (the empty window), else opens a
  new session; that window comes to the front. Bridges and apps of different versions refuse
  each other already (`hello`), so the version bump needs no compatibility path.

### 5. Budget
`cargo xtask bench-project` adds "hot reload of two sessions of the target after an edit";
`--budget` fails when its p95 exceeds 1.6 × the one-session p95 + 10 ms (the evaluation and
layout are per session; parsing and scanning are not repeated). The existing budgets (cold
open ≤ 1 500 ms, p95 reload after an edit ≤ 150 ms) are unchanged.

## Consequences
- One engine thread still serializes every session: a long evaluation in one window delays
  the others (acceptable for previews; fuel limits bound it).
- Memory grows with the number of sessions (one runtime session and render each); indexes and
  resources of a target are shared.
- Generations are per session: an agent comparing generations must compare those of the same
  session.
- Tests: protocol parsing of `session` / `new_session` and the new tools, `Scope::covers`,
  engine sessions (independence, default, errors, closing, shared caches, targeted reload
  batches, `open_for_person`), window placement and watched roots, and the app end-to-end
  (two windows through the bridge, per-project watchers reloading only their windows,
  hand-over reusing the window of a file).

## Alternatives considered
- **One engine (thread) per window**: true parallelism, but no shared index or resources,
  N interpreter stacks, and MCP calls would have to be routed between actors; rejected.
- **Session = window handle, decided by the app**: would make headless MCP and the app
  behave differently; the engine owns sessions so both modes share one model.
- **Sessions keyed by file** (one session per file): cannot show the same file twice (two
  devices side by side), which is the most common comparison.
- **Default = last used session** (any tool call): a window click or a `screenshot` of another
  session would silently retarget an agent's next tap; "last opened" changes only on purpose.
