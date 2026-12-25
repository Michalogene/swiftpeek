# ADR-0012 — Window app, named-pipe IPC, MCP bridge and state-preserving hot reload

- Status: accepted (Stage 8a)
- Date: 2026-12-13 (§4 and §8 updated, §9 added for 0.4.1, 2026-12-23)

## Context
Stage 7 (ADR-0011) gave SwiftPeek an engine actor and a headless MCP server. Stage 8 adds the
human experience of ARCHITECTURE §3: one app instance per user owning a floating iPhone
window, reloading on save while keeping the preview's state, shared by any number of agents
through `swiftpeek mcp`, a thin stdio bridge that launches the app when needed. Constraints:
no async runtime, no GUI framework, `unsafe` only in `crates/shell-win`, idle CPU 0 %,
startup < 300 ms, deterministic engine, no panic reaching a client.

## Decisions

### 1. The window is a second client of the same engine actor
`EngineHandle<E = Engine>` now queues boxed jobs (`Box<dyn FnOnce(&mut E) + Send>`): `call`
(a `Request` → `Outcome`), `run` (any closure, blocking) and `post` (fire and forget), each
still under `catch_unwind` + `Execute::recover`. `spawn_with_hook` runs a hook after every
job; the app uses it to rasterize a new window frame only when the engine's `View` key
(`generation`, `stale`, device, appearance, window scale) changed, and to tell the watcher
the current project root. The window never touches a `Session`: it reads `Engine::view()`
(display list, metadata) and sends `Engine::input()` (`Tap`, `Drag`, `Wheel`, `Text`, `Key`).
MCP tools, window input and file changes are therefore serialized on one queue and observe
the same `generation`.

### 2. State-preserving hot reload by view identity
On reload of the same preview, `Session::adopt_state(&old)` moves the old state into the new
session. The runtime records, per view identity path (the same paths that key `@State`
cells), the source text of each state property's initial value (`UiState.initials`). When the
new build creates the cells of a view at the same path, `Builder::restore_state` restores a
cell's old value if the property has the same name, its initial value text is unchanged, and
the value can be ported:

- `Interp::port_value` rebuilds a value of the old program against the new program's types:
  structs, classes, enums and actors by type name (same kind), fields by name (a field that
  disappeared is dropped, a new field keeps its default), collections element-wise, objects
  and cells memoized so sharing and cycles survive. Closures, metatypes, key paths, opaque and
  custom runtime values are not portable (the cell is reset). Bounded: depth 64, 100 000 nodes.
- `same_shape(old, fresh)` must also hold (same discriminant / type name; `nil` matches all),
  so a property whose type changed is reset rather than mis-typed.

Also carried over: `@AppStorage` values (ported), selected tabs, expanded disclosure groups,
scroll offsets, focus, carets, `onAppear` bookkeeping and the identity serial. Navigation
pushed through links, presentations and running tasks are reset (their closures and
destinations belong to the old program). The open result reports
`state: { kept, reset }`. Same input still gives the same output: the reload is a pure
function of the old state and the new source.

`reset_state` now re-evaluates the root preview expression, which also resets `@State` of the
root view (a Stage 6 bug: the root's cells lived in the already evaluated preview value).

### 3. Last good render before preview selection
A broken save can remove the file's `#Preview` (it no longer parses). The engine checks
`keep_if_broken` before selecting the preview, for a reload of the same request, so the
window keeps the last good render with a banner (`stale`) instead of switching to "no preview".

### 4. Device frame drawn from public dimensions
`runtime::bezel` draws the device body, side buttons and screen mask procedurally from the
`devices` profile (screen size, corner radius, home button vs Dynamic Island); the screen
image is pasted pixel-aligned with an anti-aliased rounded mask. No Apple artwork.

The body is shaded pixel by pixel (`runtime::chassis`, 0.4.1): the distance to the outline and its
direction give the slope of the metal, which reflects a small studio of five soft lights (top left,
also in landscape) through a rough brushed surface, a polished edge and a joint before the glass.
Buttons stand in their slots, and the shadow has three layers computed from the same distance, without blurred
images. Only `+ − × ÷ √` on `f32`: the same pixels on every machine.

`Bezel` draws a frame once
for a device and a scale and keeps only the pixels around the screen (a few hundred kilobytes):
putting it around a new picture takes 2 ms instead of 31. It serves
`screenshot { frame: true }` and the window; the stale banner and the "open a file" / "no
preview" screens are display lists drawn in the same style. Golden images:
`fixtures/goldens/bezel/`.

### 5. Single instance and named-pipe IPC
- Names derive from the user SID: mutex `Local\swiftpeek-<SID>[-<suffix>]`, pipe
  `\\.\pipe\swiftpeek-<SID>[-<suffix>]` (`SWIFTPEEK_INSTANCE` sets the suffix for tests and
  side-by-side instances).
- The pipe has a protected DACL granting only the user and SYSTEM
  (`D:P(A;;GA;;;<SID>)(A;;GA;;;SY)`), `PIPE_REJECT_REMOTE_CLIENTS`, and the first instance is
  created with `FILE_FLAG_FIRST_PIPE_INSTANCE` so another process cannot squat the name.
- One thread per connection, synchronous byte-mode I/O; wire format
  (`protocol::wire`, version 1): newline-delimited JSON, client messages `hello`, `call`
  (`tool`, `arguments`, `show`), `show`, `quit`; replies are outcomes with base64 PNGs. A
  `hello` reply carries the app version and wire version: the bridge refuses a mismatch
  (`app.version-mismatch`) instead of speaking a different protocol.
- `swiftpeek [file]` hands the file over to a running instance (and focuses it) or launches
  one; `swiftpeek quit` closes it and waits until its pipe is gone.

### 6. `swiftpeek mcp` is a bridge
The MCP layer is unchanged: `crates/mcp::Backend` gained `call_tool(tool, args, request)`
(default: run the parsed `Request`), and the bridge backend forwards the raw call over the
pipe. On first use it connects, or launches `swiftpeek app` detached
(`DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP`, plus `CREATE_BREAKAWAY_FROM_JOB` when allowed)
and waits for `hello` (≤ 10 s). **Before spawning, the bridge makes its std handles
non-inheritable**: otherwise the app inherits the agent's stdio pipe and the agent never sees
EOF when the bridge exits. A lost connection is retried once (`app.disconnected` after that).
`--headless` keeps the in-process engine; non-Windows builds always run headless.

### 7. Watcher without a dependency
`ReadDirectoryChangesW` (overlapped) on the project root, waited with
`WaitForMultipleObjects` next to a stop event: no polling, no timer at rest. Changes are
filtered (`.swift`, assets, not hidden / build directories), debounced 25 ms (max 250 ms
from the first change) so editors' atomic saves give one reload; a buffer overflow counts as
"something changed". The `notify` crate mentioned in ARCHITECTURE §4.9 is not needed.

### 8. Window: raw Win32, layered, per-monitor DPI
`WS_EX_LAYERED | WS_EX_TOPMOST` popup updated with `UpdateLayeredWindow` from a premultiplied
BGRA DIB (per-pixel alpha, the bezel's rounded silhouette). Per-monitor-v2 DPI; the window
scale is `dpi / 96 × zoom`, the engine renders at that scale. It opens on the monitor under
the mouse, top-right of its work area, zoomed out to fit its height, and stays inside the
work area when its size changes. A 48 pt toolbar strip appears on hover (previews, device,
appearance, reset, pin, copy, zoom, close; also in the right-click menu and as shortcuts).
Input: click = tap, drag = scroll (drags merged while the engine is busy), wheel = scroll,
Ctrl+wheel = zoom, `WM_CHAR` (UTF-16 surrogates joined, so IME commits arrive as text) and
editing keys to the focused field, Esc = back, drag by the bezel moves the window, a dropped
`.swift` file opens. Copy puts `CF_DIB` (over white) and registered `PNG` on the clipboard;
Ctrl+V types clipboard text. Idle = blocked in `GetMessageW`.

### 9. What the window draws over the device (0.4.1)
`hud.rs` makes small pictures (label, message, touch disc) composed into the window's pixels, never
into the engine's frames. Labels are drawn with our own text and shapes rather than the Win32
tooltip control: same look as the toolbar, no common-controls dependency, no hover timer (they
show at once). The text system is not kept, only the glyphs of the few strings shown. While the
touch disc moves, only the pixels it leaves and enters are composed (`UpdateLayeredWindowIndirect`
with a dirty rectangle). The DIB lives for one update: Windows keeps its own copy of the pixels and the window
keeps the engine's last frame, so a third copy between updates would only cost memory. A message is taken away by a one-shot timer: idle
is still 0 % CPU.

A window fits its monitor: after a drag ends, or a move without one, and only if the work area
changed, the zoom becomes `min(zoom the person chose, zoom that fits)`. During the drag nothing is
resized, because the system's move loop would lose the point held by the mouse. The window is then
kept on the monitor it was fitted to, so that shrinking between two monitors cannot make it hop.

## Consequences
- Tests cover the engine (hot reload kept / reset counts, objects, framed screenshots, window
  input), runtime goldens for the frame, shell-win (names, mutex exclusivity, pipe round trip
  and squatting, debounced watcher, placement) and two end-to-end tests of the real binary
  (bridge launching and sharing the app, watcher hot reload with state, broken save, hand-over).
- Window behaviour itself (hover, drag, IME candidate window, clipboard in other apps) is
  verified manually (Stage 8b checklist).
- Known limits: momentum and animations are applied instantly in the window; the IME
  composition window is not positioned at the caret; a retried call after a lost connection
  may repeat an action that already ran.
