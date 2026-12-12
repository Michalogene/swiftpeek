# Handoff — Stage 6: Interactivity, state & navigation

## Summary
Screens now behave like on a device, headlessly. A `Session` can be tapped (by
`accessibilityIdentifier`, text, SF Symbol name, node identity or point), typed into (caret,
keys, `onSubmit`, `@FocusState`), navigated (`NavigationStack` with links, value links, the
`path` binding, `navigationDestination(for:/isPresented:/item:)`, back button with the previous
title, edge swipe), switched (tabs with or without a selection binding), and shows sheets, full
screen covers, alerts, confirmation dialogs and menus, closed by their buttons, by tapping
outside a menu or by `dismiss()`. `onAppear`, `task`, `onChange`, `onDisappear`, `Task.sleep`,
`Task { }`, `DispatchQueue.main.async(After:)` run on a virtual clock; scroll views can be
dragged and flung with momentum; push and sheet transitions are optional (off by default).
**Done when is met**: acceptance scenario 1 runs as the headless Rust integration test
`crates/runtime/tests/acceptance_01.rs` (light, dark, appearance switch, Detail preview).

## Delivered
- **`crates/runtime/src/interact.rs`** (new): `Action` (Run, Toggle, Set, Step, Slide, Push,
  Pop, SelectTab, Focus, Expand, OpenMenu, Close) with its `Scope` (root / screen / presentation),
  `Field`, `UiState` (navigation stacks, tabs, expansion, focus and carets, menus, appearance,
  `onDisappear`, `onChange`, scroll offsets / limits / momentum, anchors, `@AppStorage` cells,
  transition, serials), public `Key`, tree hit testing (reverse paint order, clips, hidden /
  transparent subtrees skipped, opaque content absorbs), `parents`, `visible`, easing, text
  editing helpers; unit tests.
- **`crates/runtime/src/present.rs`** (new): presentation collection (`sheet`,
  `fullScreenCover`, `popover`, `alert` incl. legacy `Alert(...)`, `alert(presenting:)`,
  `confirmationDialog` with `titleVisibility`), `Menu` and menu-style `Picker` menus, and their
  `ios18` layers (sheet card + 0.4 dim + slide-up, 270 pt alert with side-by-side / stacked
  buttons, bold cancel and red destructive, action sheet with separate Cancel, 250 pt menu with
  checkmarks / icons anchored next to its button and a full-screen dismiss layer).
- **`bars.rs`**: the navigation state machine (all screens built in their scope, top one shown,
  back button, per-screen title / toolbar / search / `navigationBarBackButtonHidden`,
  `navigation.no-destination`), push transition, editable `searchable` field; `TabView` builds
  every tab (hidden ones keep state, present nothing, run no `onAppear`, their nodes dropped),
  tappable tab items writing the binding or the session selection.
- **`controls.rs`**: buttons (actions, closing their presentation), toggles, text fields /
  secure fields / text editors (caret composition, focus, `Field` registration), segmented /
  inline / wheel / menu pickers, sliders (value under the finger), steppers (± halves, bounds,
  `onIncrement` / `onDecrement`), disclosure groups (binding or session state).
- **`views.rs` / `list.rs`**: `NavigationLink` pushes (destination or value), list rows forward
  link / button actions to the whole row; scroll offsets read from `UiState`.
- **`build.rs`**: interactive modifiers (`accessibilityIdentifier`, `onSubmit`, `focused`,
  `onTapGesture`, `onAppear`, `task` / `task(id:)`, `onDisappear`, `onChange` incl. `initial:`,
  presentations, `navigationDestination`, `navigationBarBackButtonHidden`, `environmentObject`,
  `environment(_:)`), environment-object injection (`runtime.missing-environment-object`),
  shared `@AppStorage` cells, identifiers in the tree / dumps / UI-tree JSON.
- **`lib.rs`**: `Session` interaction API — `tap`, `tap_at`, `type_text(target, text, replace,
  submit)`, `key`, `navigate_back`, `drag`, `fling`, `advance(ms)`, `settle`, `set_scheme`,
  `set_animations`, `focused`, `reset_state`, `opened_urls`, `clock_ms`; effects loop after each
  build (≤ 6 rounds); `Rendered` locators `find`, `text`, `text_of`, `prop`, `frame_of`,
  `shows_text`, `visible`, `hit_test` (now clip-aware).
- **`check.rs`** (fuzz invariant): the same interaction sequence on two sessions never panics
  and gives the same pixels.
- **`crates/interp`**: virtual clock and job queue (`take_due_jobs`, `next_due`, `run_task`
  with cancellation horizon), `HostRequest` (`dismiss()`, `openURL`), `Task.sleep` /
  `checkCancellation` / `isCancelled` / `detached`, `DispatchQueue` async / asyncAfter / sync,
  `DispatchTime.now()`, `Date.now` follows the clock; `@EnvironmentObject` /
  `@Environment(Model.self)` markers; `@StateObject` kept in state cells; `NavigationPath` in the
  prelude; `Duration` (`.seconds`, `.milliseconds`…) in the API registry.
- **`crates/syntax`**: two grammar quirks fixed in lowering — nested ternaries are
  right-associative, a trailing closure after a ternary belongs to its last operand
  (`q.isEmpty ? all : all.filter { … }`); 2 tests.
- **Tests**: `crates/runtime/tests/acceptance_01.rs` (4) and `tests/interaction.rs` (12:
  navigation path / value links / sheet / dismiss, alerts / dialogs / menus, tabs, text editing
  and FocusState, controls, environment objects / StateObject / AppStorage, appear / task /
  onChange / virtual time, scroll momentum and clipped hit testing, searchable, `@Bindable` /
  `@Binding` / `withAnimation`, transitions, tapping every tappable node of the whole corpus).
- **Docs**: ADR-0010, `docs/diagnostics.md` (2 codes), ARCHITECTURE §4.4 status, ROADMAP.

## Decisions and ADRs
| ADR | Decision |
|---|---|
| 0010 | Full rebuild per render with actions registered by node identity and scope; tree-walking hit testing; session-held `UiState`; every screen of a stack built, top one shown; presentations as layers above the root; virtual clock with effects run after each build; transitions optional and off by default; environment objects injected by the runtime. |

Other decisions:
- Submitting a single-line field ends editing (focus lost) before `onSubmit` runs, as on iOS.
- A toolbar declared on the root screen belongs to it (not shown on pushed screens), as in
  SwiftUI (corpus 21's "Home" button is therefore never visible; kept as is).
- A disabled button does not react to taps (`Session::tap` returns `false`).
- Typing into a single-line field drops newlines; `Key::Return` submits instead.

## Deviations from the plan
- Observation-based partial re-evaluation (ARCHITECTURE §4.4) is not implemented: every render
  rebuilds the tree (fast enough for previews; no observable difference).
- `withAnimation` / `.animation` run without interpolation; only push and sheet transitions are
  animated (when enabled).
- Acceptance step 3 leaves the typed spaces in the field (that is what the app does); the test
  clears the field before opening the detail.

## Known issues / debt
- Building covered screens and hidden tabs costs build time; revisit with partial
  re-evaluation if large apps get slow.
- `onChange` keys use the order of `onChange` modifiers in the build: a conditional `onChange`
  before another can shift keys (one spurious call at worst).
- Swipe actions, long press, drag gestures other than scrolling / edge swipe, page-style
  `TabView` swiping, keyboard avoidance, text selection and IME composition are not modelled.
- During a push transition the navigation bar shows the new screen's bar at once (no
  cross-fade); the covered screen is not dimmed.
- `DatePicker` / `ColorPicker` are still static.
- Menus anchor to the frame of their button in the *previous* render (first open after a layout
  change may be off by that change).
- Linux goldens are still unverified.

## Metrics (Windows 11, Rust 1.100.0, debug)
- Tests: `cargo test --workspace` — 641 passed, 2 ignored (+20: runtime integration 16 —
  acceptance 4, interaction 12 —, runtime unit 2, syntax 2); `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D
  warnings` clean.
- Goldens unchanged pixel for pixel; 7 layout / corpus snapshots re-blessed after review (new
  tappable wrapper nodes, identifiers, search field node).
- Fuzz: `xtask fuzz --seconds 150 --jobs 2 --target render` (debug build, seed 1592614637, now
  with the interaction sequence of `check_render`): 21 908 inputs, 0 failures.
- Timings: debug `swiftpeek render` of acceptance 01 / corpus 21 on iPhone 16 Pro @3x:
  104–109 ms (Stage 5: 181–203 ms for other screens); the full acceptance scenario (≈ 20
  renders) runs in 0.45 s in debug. Release not measured (no release builds this stage).
- Size: not measured (no release build); no new dependency.
- Code: `crates/runtime` ≈ 12 070 lines (+3 470: `interact.rs` 490, `present.rs` 890),
  integration tests 890 lines.

## Pointers for Stage 7 (Engine, MCP server & graceful degradation)
- Map the MCP tools of ARCHITECTURE §4.10 onto `Session`: `tap {id|text|point}` →
  `Session::tap` / `tap_at` (locator syntax in `Rendered::find`), `type_text {id, text,
  replace, submit}` → `type_text`, `navigate_back`, `scroll`/`swipe` → `drag` / `fling` +
  `advance`, `wait`/`settle` → `advance` / `settle`, `screenshot {appearance: both}` →
  `set_scheme` + `render` (state is kept), `reset` → `reset_state`.
- Acceptance scenario 1 as an MCP e2e test can replay `tests/acceptance_01.rs` step for step.
- UI-tree JSON already carries `identifier`; add `tappable` targets and focus for agents.
- Diagnostics of the runtime still have no source range (map view identities back to source).
- `Session` is single-threaded (`Interp` holds `Rc`); the engine actor must own it on one thread
  with a large stack (`swiftpeek_interp::on_large_stack`).
