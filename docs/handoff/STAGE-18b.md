# Handoff — Stage 18b: state

## Summary
Second half of Stage 18, which is now **finished**. SwiftData runs in memory, projects can add keys to
`EnvironmentValues` (`EnvironmentKey`, `@Entry`), `StateObject(wrappedValue:)` works in an initializer, and
Combine publishers really send, on virtual time (ADR-0031). ExpenseList, ProductCatalog and WeatherHome show
their content, and adding an expense updates the list and its total. On the survey, grey recent
files go from 113 to 102 (27 % to 24 %) and clean ones from 54 to 82.

## Delivered
- **SwiftData** (`prelude/swiftdata.swift`, `swiftdata.rs`): `@Model`, `ModelContainer`, `ModelContext`
  (insert, delete, save, rollback, fetch), `FetchDescriptor`, `#Predicate`, `SortDescriptor`, `@Query`,
  `@Relationship` with inverses and delete rules, `.modelContainer`.
- **Environment** (`prelude/environment.swift`, `environment.rs`): keys of the project, `@Entry`,
  `.environment(\.key, value)`, `transformEnvironment`.
- **Combine** (`prelude/combine.swift`, `prelude/publishers.swift`, `observe.rs`): subjects, `Just`, `Future`,
  `Deferred`, `Empty`, `Fail`, `Publishers.*`, about sixty operators, `$published`, `objectWillChange`,
  `Timer.publish`, `NotificationCenter.publisher`, `onReceive`. `_SilentPublisher` is gone.
- **Runtime**: `Button("Save", action: save)` with a method was not called; an icon-only `Label` keeps its title
  for VoiceOver, the UI tree and `tap`; `.listRowBackground(.clear)` removes the card; the grouped background
  goes up under the title when the list has a `.safeAreaInset`.
- **Language**, from the survey (tests at the end of `crates/interp/src/tests/real_code.rs`): optional calls
  (`onTap?()` with a nil function was an error), a variable named `copy`, local functions used before their
  declaration, names such as `items(with:)`, `@autoclosure`, subscripts in extensions of built-in types, a property
  and a method of the same name, labels and defaults in enum cases, literals typed by an alias, assigning
  `size.width`, `rect.origin` or `components.hour`, `@FocusState` flags starting at `false`, a model
  named like a system view (`struct List`).
- **Golden**: `fixtures/goldens/agent/ExpenseList.png`.

## "Done when" of Stage 18
| Criterion | Proof |
|---|---|
| ExpenseList, ProductCatalog, WeatherHome show their content | goldens `fixtures/goldens/agent/*.png`, snapshot `agent_code` |
| Adding an expense updates the list | `adding_an_expense_updates_the_list` (`crates/runtime/tests/state.rs`) |
| Each data and state case has a test | last column of the case table in `docs/real-code.md` |

## Decisions and ADRs
ADR-0031 (new). ADR-0030 §4 points to it for publishers.

## Deviations from the plan
None in scope. Several language faults of the survey were fixed here rather than in 19b, because they hid the
state cases.

## Known issues / debt
- `T.self` in a generic function is unknown when only a later operator settles `T`
  (`load().replaceError(with: X())`): "Cannot find `T`", 10 files of one old project.
- An untyped `FetchDescriptor()` finds nothing. `rollback()` does not restore property values.
- `w ?? 0` where `w: Double?` was bound by a `switch` pattern gives `0`, not `0.0` (dynamic types).
- A space before `;` after a call is a parse error (tree-sitter).
- Core Data, GRDB and dependency containers of remote packages stay unknown: they are behind most grey files
  of Pulse and part of those of Firefox.
- `BackyardGrid` and three other files of Backyard Birds are greyer than in 18a: they show their backyards
  now, on a `ContainerRelativeShape` that is not drawn (19a).
- `MovieBackdropsRow` (old code) is greyer too: its publishers run and it now stops on `ModifiedContent` (19a).
- The order and timing of Combine were checked against Apple's documentation, not on a device: unverified.

## Metrics
Windows 11, 2026-12-20. Debug tests: **1 077 passed**, 1 ignored, 0 failed. fmt and clippy clean.

| Survey, recent projects (417 files) | No preview | Grey | Partly grey | Warnings | Clean |
|---|---|---|---|---|---|
| 0.3.0 | 23 | 152 (36 %) | 72 | 130 | 40 (10 %) |
| Stage 18a | 4 | 113 (27 %) | 59 | 187 | 54 (13 %) |
| Stage 18b | 4 | 102 (24 %) | 62 | 167 | 82 (20 %) |

Older code (111 files): 27 grey, 14 clean (38 and 13 in 18a). Against 0.3.0: 146 files better, 15 worse (listed
by the survey). No panic, no timeout.

CI is green on Windows and Linux for the code commit, release budgets (size, startup, idle CPU, RAM) included.
The conformance run against the iOS Simulator is green too.

Fuzzing, 60 s and 4 jobs each: `eval` 17 606 inputs, `project` 3 476, `render` 23 954, no failure.

Times with the `survey` profile (no LTO), one process at a time, against the last executable of 18a:
- `swiftpeek render` of a small screen: 89 → 92 ms (median of 30).
- Cold open, whole command, median of 3: DuckDuckGo 2.97 → 3.01 s, Firefox 2.11 → 2.13 s, Pocket Casts
  1.36 → 1.36 s.
- The same executable grows from 18.5 to 18.8 MB; the release one is checked by CI (budget: 20 MiB).

## Pointers for Stage 19a
- Causes in the recent projects, files / grey files: `UIColor` 80/8 (`dynamicProvider:` 49/3, then `_:` and
  `red:green:blue:alpha:`), `UIImage` 50/5 (`resource:` 30/3), `Font(uiFont)` 43/3, `UIFont` 28/5, `AttributedString`
  15/11 (not looked at: often next to another cause), `.backgroundStyle` 11/0, `Color.resolve(in:)` 9/6
  (IceCubes `Theme.swift:220`), `TimelineView` 9/2, `AnyShapeStyle` 8/0, preferences 8/3,
  `ContainerRelativeShape` 7/0, `.contentMargins` 7/0, `rotationEffect`, `blur` and `blendMode` 5 each,
  `ModifiedContent` 4/3, `mask` 3/1, `PhaseAnimator` 1/1.
- For 19b: `\.widgetFamily` 5/4, `.scrollBounceBehavior` 10/2, `.accessibility` 10/1, `.animation` of a `TimelineView`
  schedule 9/2 (19a), a `UIViewRepresentable` with `.ignoresSafeArea` 3/3, a `Widget` used as a preview 8 grey files.
- `cargo xtask real-code` reference: `target/real-code/s18b3.json` (local, ignored by git).
- `UIColor`: `crates/interp/src/prelude/` is the place for what can be written in Swift; system colors were added in
  18a.
- `LayoutSubview[Key.self]` with `.layoutValue(key:value:)`, `ImageResource`, `AnyShapeStyle`, `ContainerRelativeShape`
  and `.backgroundStyle` are what Backyard Birds needs next.
- Next ADR number: 0032.
