# ADR-0010 — Interaction model: registered actions, navigation and presentation state machines, virtual time

- Status: accepted (Stage 6)
- Date: 2026-12-12

## Context
Stages 4–5 (ADR-0008, ADR-0009) render a static `ViewTree`: buttons and toggles could be tapped
by node identity, scroll views had an offset, and the navigation bar, tab bar, sheets and
alerts did not exist as behaviour. Stage 6 must make screens behave like on a device — taps,
text editing, navigation push / pop, tab switching, sheets, alerts, confirmation dialogs,
menus, `searchable`, `onAppear` / `task` / `onChange`, `Task.sleep`, scroll momentum and basic
transitions — headlessly (the MCP server of Stage 7 drives the same `Session`), deterministic
(no wall clock), total (no panic on any input), and without new dependencies.

## Decisions

### 1. Full rebuild per render; interactive nodes register actions while the tree is built
The builder still rebuilds the whole tree from the interpreter's values at every render
(partial re-evaluation stays out of scope: the corpus screens build in a few ms). Every
interactive node registers an `Action` under its identity (`interact.rs`): `Run` (button,
`onTapGesture`, alert/dialog/menu buttons, which first close their presentation), `Toggle`,
`Set` (picker options, menu-picker items), `Step`, `Slide` (value under the finger, from the
track's frame), `Push` / `Pop`, `SelectTab`, `Focus`, `Expand`, `OpenMenu`, `Close`. Each
action remembers the `Scope` it was registered in (root, screen *n* of stack *s*, or a
presentation), so `dismiss()` — a `HostRequest` the interpreter queues — pops the right screen
or closes the right presentation. Text fields register a `Field` (binding, `onSubmit`,
`focused` binding and value, multi-line).

A list row whose content is a navigation link or a button forwards that action to the row,
so the whole row width is tappable.

### 2. Hit testing walks the tree, not a flat list of frames
`interact::hit_test` traverses from the root in reverse painting order (a background's base is
painted last, so it is tested first): hidden and fully transparent subtrees never receive
touches, a clipped subtree only inside its clip, opaque content (text, symbols, filled shapes,
controls) absorbs the touch so a control under it is not reached, and the innermost tappable
ancestor of the absorbing node receives it. Locators (`Rendered::find`) match an
`accessibilityIdentifier` (`#id`), a node identity, a text, an SF Symbol name, then a node name;
`Session::tap(locator)` runs the action of the nearest tappable ancestor.

### 3. Session-held view state (`UiState`)
State that SwiftUI keeps outside the user's model lives in the session: navigation stacks
(pushed entries with serial numbers, identities of the `path` binding's elements by position,
the source of every pushed screen), tab selections without a binding, disclosure expansion,
focus and caret positions, open menus, appearance keys, `onDisappear` actions, last
`onChange` values, scroll offsets / limits / momentum, frames of the last render (menus open
next to their button) and `@AppStorage` cells shared by key.

### 4. Navigation: every screen of a stack is built, only the top one is shown
`NavigationStack` builds its root and every pushed screen at each render (from the `path`
binding through `navigationDestination(for:)` matched by type key, from links pushed by taps,
and from presenting `navigationDestination(isPresented:)` / `(item:)`), each in its own scope,
so their `@State` stays alive while covered and is discarded when popped (a pushed screen's
identity includes its serial, so pushing again gives fresh state). Only the top screen is
attached under the bar; covered screens run no `onAppear` and their `onDisappear` fires.
Popping undoes the source of each removed screen (truncate the `path` binding — an array or the
prelude's `NavigationPath` —, drop pushed entries, write `false` / `nil`). A value pushed by a
link goes into the `path` binding when the stack has one. The back button shows the previous
screen's title (or "Back"); toolbars, titles and `searchable` are per screen.

### 5. Presentations are layers composed above the screen
`sheet` / `fullScreenCover` / `popover` (a sheet on iPhone), `alert`, `confirmationDialog`
and menus are collected while the tree is built (not from hidden tabs) and stacked in a
`ZStack` above the root with the `ios18` look (sheet card under the status bar with a 0.4
dim, 270 pt alert, bottom action sheet with a separate Cancel group, 250 pt menu with a clear
full-screen layer that closes it). Their content is built in a `Presentation` scope. Closing
writes `false` / `nil` to the binding and runs `onDismiss`.

### 6. Virtual time
The interpreter owns a virtual clock (seconds since the session started). `Task.sleep`
advances it inside a task; a task that would sleep past its horizon (10 s from its start) is
cancelled (`CancellationError`). `Task { }`, `DispatchQueue.main.async` / `asyncAfter` (with
`DispatchTime.now()` reading the clock) are queued as jobs. A render runs, after building,
the `onAppear` / `task` of views that appeared, `onDisappear` of views that went away,
`onChange` of values whose description changed, and jobs that are due — then builds again
(at most 6 rounds). `Session::advance(ms)` steps the clock in 1/60 s frames (jobs, scroll
momentum with `UIScrollView`'s normal deceleration, transitions); `settle()` runs everything
pending to completion. `Date.now` is the configured date plus the clock.

### 7. Transitions are optional and off by default
With animations off (the default, and what agents get), every change shows at once — the
determinism tests and goldens never see an intermediate frame. With `set_animations(true)`,
push (350 ms) and sheet presentation (300 ms) are drawn with an ease-in-out cubic (no
transcendental function) on the virtual clock; pop and dismiss are immediate.
`withAnimation` runs its body without interpolation.

### 8. Environment objects are injected by the runtime
`@EnvironmentObject` / `@Environment(Model.self)` properties evaluate to a silent marker; the
builder replaces markers with the object from `.environmentObject(_:)` / `.environment(_:)`
above the view, or reports `runtime.missing-environment-object` (the marker stays a
placeholder, nothing crashes). `@StateObject` objects are kept in the view's state cells.

## Consequences
- `Session` grows an interaction API: `tap`, `tap_at`, `type_text`, `key`, `navigate_back`,
  `drag`, `fling`, `advance`, `settle`, `set_scheme`, `set_animations`, `focused`,
  `reset_state`, `opened_urls`; `Rendered` gains locators (`find`, `text`, `prop`,
  `frame_of`, `shows_text`, `visible`). Stage 7 maps MCP tools onto it.
- Building covered screens and hidden tabs costs build time (not layout or paint); acceptable
  for preview-sized apps, revisit with partial re-evaluation.
- Two grammar quirks found by the tests are fixed in lowering (nested ternaries are
  right-associative; a trailing closure after a ternary belongs to its last operand).
- Not modelled yet: implicit / explicit animation interpolation, swipe actions, drag gestures
  other than scrolling and the back swipe, page-style `TabView` swiping, keyboard avoidance,
  text selection.
