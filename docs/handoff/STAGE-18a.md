# Handoff — Stage 18a: data and inert services

## Summary
First half of Stage 18. Screens that decode JSON, format dates, prices and units, or touch a system service
now show their content: `Data`, `Codable`, `Decimal`, `Measurement`, the formatters, localization defaults and
services that answer like an idle offline device (ADR-0030). ProductCatalog and WeatherHome show their data.
On the survey of real code, grey recent files go from 153 to 113 (37 % to 27 %). Stage 18 is **not** finished:
state (SwiftData, `@Entry`, `StateObject(wrappedValue:)`, Combine) is 18b.

## Delivered
- **Values** (`crates/interp/src`): `data.rs`, `decimal.rs` (exact, `0.1 + 0.2 == 0.3`), `json.rs`, `plist.rs`
  (XML), `codable.rs` (synthesis over a tree, real `DecodingError`s), `dates.rs`, `formatters.rs`, `measure.rs`,
  `url.rs`. Type values keep their arguments (`[Product].self`, `Page<Product>.self`).
- **Prelude** (`crates/interp/src/prelude/`): six Swift files instead of one, parsed in parallel and in the
  background from the start of the program (`swiftpeek_interp::warm_up`).
- **Services**: `Logger`, `OSLog`, locks, `Mutex`, `NotificationCenter` (synchronous), `DispatchQueue` /
  `OperationQueue` / `RunLoop` on virtual time, `FileManager` (empty), `UserDefaults`, offline `URLSession`,
  `Thread`, `ProcessInfo`, `NSRange`.
- **Resources**: `Bundle.url(forResource:)` finds project files; the runtime reads them (`ResourceReader`,
  8 MiB at most), so a screen can decode its bundled JSON.
- **Language**, from the survey: `lazy` and computed globals, extensions of aliases and nested types,
  module-qualified names, `self = .case`, generic initializers, change through a get-only property that
  returns an object, `#selector`, closures that keep the object of a class `init`.
- **Index**: products that a local package computes bring its library modules into scope.
- **Modules table**: Dispatch, OSLog, os and Synchronization are known (`docs/compatibility.md`).
- **Endless views** (found by the fuzzer, older than this part): a view that contains itself is now recognized
  when its inputs hold unknown values, and once the maximum depth is reached only 2 000 more views are built.
  The case went from 53 s to 0.2 s.
- **Goldens**: `fixtures/goldens/agent/ProductCatalog.png` and `WeatherHome.png`.

## Decisions and ADRs
ADR-0030 (new). ADR-0007: its prelude paragraph now points to it.

## Deviations from the plan
None in scope. `UIColor` system colors were added early (RecipeDetail needed one); its initializers stay in 19a.

## Known issues / debt
- `.strings` and `.xcstrings` files are not read: a localized text is its default value or its key.
- Encoded property lists are JSON inside; binary property lists are not read.
- Publishers (`NotificationCenter.publisher`, `URLSession.dataTaskPublisher`, `Timer.publish` beyond what the
  runtime already drove) send nothing until 18b (`_SilentPublisher` in `prelude/services.swift`).
- `swiftpeek eval --script` does not run queued work (`DispatchQueue.main.async`, `Task`); previews do.
- WeatherHome still reports `.viewAligned` (19b). ProductCatalog has two unmapped symbols.
- Six files are greyer than in Stage 17 because they now get further: a network or decoding failure is thrown
  and forced (`TodayVillagerVisitsSection`), `WidgetFamily` (`WidgetAreasView`), source files that the project
  generates and does not commit (`PodcastHeaderView`, `CategoryButtonStyle`). Not understood:
  `TurnipsChartMinMaxCurves` ("Cannot compare Function with Int", `TurnipsChart.swift:82`,
  `self.count > 1` in an `extension Array`); it does not reproduce in a small file.
- The formats of formatters were checked against Apple's documentation and known outputs, not against a
  Simulator: unverified.

## Metrics
Windows 11, 2026-12-19. Debug tests: **1 046 passed**, 1 ignored, 0 failed. fmt and clippy clean.

| Survey, recent projects (417 files) | No preview | Grey | Partly grey | Warnings | Clean |
|---|---|---|---|---|---|
| 0.3.0 | 23 | 152 (36 %) | 72 | 130 | 40 (10 %) |
| Stage 17 | 4 | 153 (37 %) | 62 | 155 | 43 (10 %) |
| Stage 18a | 4 | 113 (27 %) | 59 | 187 | 54 (13 %) |

Older code (111 files): 38 grey, 13 clean (42 and 12 in Stage 17). Against 0.3.0: 111 files better, 12 worse.

Fuzzing, 4 jobs: `eval` and `project` 60 s each, no failure; `render` found the endless
view above, then ran 60 s without a failure. CI is green on Windows and Linux, release budgets included.

Times with the `survey` profile (no LTO), one process at a time, against the Stage 17 executable:
- `swiftpeek render` of a small screen: 161 → 167 ms (median of 30). Parsed as a single text the larger prelude
  cost 70 to 85 ms more; it is now parsed in parallel and in the background.
- Cold open, whole command: DuckDuckGo 4.8 → 4.7 s, Firefox 3.7 → 3.7 s, Pocket Casts 1.7 → 2.2 s (local
  modules that were missing are now read). The machine was slower than for Stage 17 (2.7 s then), so only the pairs compare.
- The same executable grows from 17.8 to 18.3 MB; the release executable was not built (budget: 20 MiB).

## Pointers for Stage 18b
- Causes by files / grey files: `\.modelContext` 34/2, `PassthroughSubject` 29/20, `ModelContainer` 28/2, "random
  number in an empty range" 24/1 (the birds project picks from an empty SwiftData fetch), `StateObject` 13/2,
  `Publishers` 11/2, `\.themeManager` 11/1, "Binding is not callable" 10/7 (`$mode.sink`: `$` of a `@Published`
  in a class must be its publisher).
- Publishers can be written in the prelude (a new `combine.swift`; keep each file near 15 KB, the largest one
  sets the start time). `NotificationCenter.publisher` then replaces `_SilentPublisher`.
- `GlobalVar.computed`, `StoredProp.lazy` and `modify_computed` (`place.rs`) are models for the getters of
  `EnvironmentValues` extensions and `@Entry`.
- `cargo xtask real-code` reference: `target/real-code/s18a3.json` (local, ignored by git).
- Later: `UIColor(dynamicProvider:)` 48/4, `Font(uiFont)` 42/4, `UIImage(resource:)` 29/4 → 19a;
  `.scrollBounceBehavior`, `.accessibility`, `WidgetFamily`, `AnyShape` → 19b.
- Next ADR number: 0031.
