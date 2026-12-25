# Real code: how much of it SwiftPeek previews

The corpus in `fixtures/corpus/` was written with SwiftPeek in mind, so it says little about code the
project has never seen. This page records two measurements on such code. They are the baseline of v0.4
(Stages 17 to 20 of `docs/ROADMAP.md`).

## Baseline of 0.3.0 (2026-12-19)

### Open-source projects
Twelve projects at pinned commits, at most 60 files with previews for each, the first preview of each file
on the iPhone 16 Pro. Data: `fixtures/real-code/baseline-0.3.0.json` (no third-party source is copied here).

| Set | Files | No preview found | Grey | Partly grey | Clean |
|---|---|---|---|---|---|
| Recent (10 projects) | 417 | 23, of which 4 are only commented-out previews | **152** | 72 | **40** |
| 2019–2021 style (MovieSwiftUI, ACHNBrowserUI) | 111 | 0 | 43 | 13 | 12 |

- *Grey*: the placeholder color covers more than 80 % of the content. *Partly grey*: 5 to 80 %.
  *Clean*: at most 5 % and no warning or error (which does not prove that the screen is right).
- No panic, no timeout.
- Recent projects, grey / files: HackingWithSwift 6/47, IceCubesApp 12/17, Firefox iOS 16/46,
  clean-architecture-swiftui 1/3, Food Truck 19/49, Backyard Birds 14/29, Pulse 25/46, Home Assistant
  18/60, Pocket Casts 25/60, DuckDuckGo 16/60.
- Cold open on the largest repositories is slow: DuckDuckGo (8 944 Swift files) 5.8 s median and 34 s at
  worst. Four renders ran at once on a machine in use, so these are orders of magnitude only.

### Screens written by an agent
Twelve screens written by Claude in one go, for iOS 18, by a session that had no access to this project and
was not told about it: `fixtures/agent-code/`. Do not edit them to make them pass. There is no Simulator
reference; they were judged by eye.

| Result | Screens |
|---|---|
| Right (6) | ChatScreen, HabitDashboard, KanbanBoard (no drag and drop), MusicPlayer, RecipeDetail, SettingsScreen |
| Usable with a defect (2) | OnboardingFlow (missing symbol, button cut at the bottom: to check), ProfileEditor (`PhotosPicker`) |
| Wrong (4) | ExpenseList (SwiftData: no data), ProductCatalog (`JSONDecoder`: empty), WeatherHome (`%`, stays on its spinner), WorkoutTimer (grey block) |

So new code written by an agent does much better than existing projects, and fails on data more than on
layout.

## Progress
Measured with `cargo xtask real-code` on the same files.

| Recent projects | No preview found | Grey | Partly grey | With warnings | Clean |
|---|---|---|---|---|---|
| 0.3.0 | 23 | 152 | 72 | 130 | 40 |
| Stage 17 (finding previews, language) | 4 (commented-out previews only) | 153 | 62 | 155 | 43 |
| Stage 18a (data, inert services) | 4 | 113 | 59 | 187 | 54 |
| Stage 18b (state: SwiftData, environment, Combine) | 4 | 102 | 62 | 167 | 82 |
| Stage 19a (drawing, UIKit values) | 4 | 93 | 38 | 181 | 101 |
| Stage 19b (interaction, UIKit services, Core Data) | 4 | 77 | 40 | 186 | 110 |
| Stage 20a (code never seen, below) | 4 | 48 | 40 | 151 | 174 |
| Stage 24 (0.4.2, below) | 4 | 48 | 39 | 149 | 177 |

0.4.0 gives the same figures as Stage 20a: the one fix made since (pickers, below) changes what eight of these
files show, not their class. The targets of 0.4 on these 417 files were at most 15 % grey and at least 35 % clean: **11.5 % and 41.7 %**. In
the older code (111 files), 23 are grey and 32 clean. Against 0.3.0, 278 files are in a better class and 9 in a
worse one. The files that got greyer since Stage 19b are explained in `docs/handoff/STAGE-20a.md`.

The twelve screens of `fixtures/agent-code/` are all right since Stage 19b: no grey area, no error, no
warning, each read by eye and covered by a golden.

## Held-out check of 0.4 (Stage 20a, 2026-12-22)
Code that no earlier stage has seen, to tell how much of the progress above is specific to the survey. It was
measured **once** with the executable of the end of Stage 19b (commit `5f58014`), and the tables "Before" were
written and committed before anything was fixed. The samples are never edited.

### Twelve new screens
`fixtures/held-out/`, written on 2026-12-22 by a new Claude session started in an empty folder, without the
context, the tools or the name of this project. It was asked for "twelve SwiftUI screens for iOS 18, the kind you
would ship in real apps", varied, without the usual tutorial subjects, with Apple frameworks only, in one go. It
delivered thirteen; the rule, fixed before any render, was to keep the first twelve in the order they were
written (the last one, an apartment listing, was not rendered and is not in the repository). There is no
Simulator reference: each was judged by eye against its source. *Right* means that nothing visible in the first
frame differs from what iOS is expected to draw, apart from the font and the drawing of the icons.

**Before: 2 right of 12.**

| Screen | Before | Why |
|---|---|---|
| BirdingOnboarding | wrong | The text of the "Continue" button is white on white, "Skip" is blue: `.foregroundStyle` set on a `Button` is ignored |
| BoardingPass | wrong | No notches (`Path.subtracting`), a symbol for the QR code (`CIFilter`), "Boarding starts in in 1 hour" (`Text(_:style: .relative)`), `Duration` units |
| CardControls | wrong | A `Section { } header: { } .disabled()` becomes one row with its header inside; italics lean to the left; no symbol for `wave.3.right` |
| ClinicIntake | **right** | |
| InvoiceEditor | wrong | Amounts without currency (`Decimal.FormatStyle.Currency` kept in a property), placeholder instead of the rate, bottom bar truncated and without the title of its button |
| LibraryCatalog | wrong | Initials drawn as `["T", "G"]` (`joined()`), a button toggle that is off looks on |
| MetroLineGuide | wrong | The line and the rings of the stops are missing (`.fill().stroke(_, lineWidth:)`, height of flexible shapes in a row) |
| ParkingFinder | wrong | `Map` is a placeholder (known limit) |
| ProPaywall | wrong | `MeshGradient` is a placeholder, button and link colors ignored, status bar black on black |
| RunSplits | wrong | Chart axes ignore `AxisValueLabel { }` and `AxisMarks(values:)`, no annotation, last bar outside the plot; italics; status bar |
| SeatPicker | **right** | By eye only: other seats are taken than on iOS, because arithmetic on `UInt64` is not exact |
| SolarDashboard | wrong | No symbol for `battery.75percent`, curves drawn as straight lines, axis labels and unit ignored |

Five of the twelve had no error and no warning (BirdingOnboarding, ClinicIntake, RunSplits, SeatPicker,
SolarDashboard) and three of these five were wrong: a clean report does not prove that a screen is right.

**After: 11 right of 12** (Stage 20a, 2026-12-23; the target was 10). This time each screen was also compared by
eye with a screenshot of the iOS 18.6 Simulator, in light and dark. The one still wrong is **ParkingFinder**: the
map itself is a placeholder, and so are its markers; the bar and the button over it are drawn.

What still differs in the eleven others, and was not counted as wrong: SwiftPeek draws Inter in place of the serif,
rounded and monospaced fonts of Apple, and its own icons; its clock is fixed (June 9, 2025, 9:41); the
screenshot of ProPaywall caught an animation midway; materials are a little darker in dark mode.

These figures are from the code that was fixed with these screens in view. They say that the causes are gone, not
how SwiftPeek does on the next twelve.

### Three projects
Chosen for three different profiles before any render: a small app, a mature app in several modules, a recent
library of components. None is in the survey. At most 60 files with previews each, drawn at random (Python
`random.Random(20)` over the sorted list). Pinned commits and results by file:
`fixtures/real-code/held-out-19b.json`.

| Before | Files | No preview found | Grey | Partly grey | With warnings | Clean |
|---|---|---|---|---|---|---|
| foqos (`c31de2d`) | 60 | 0 | 3 (5 %) | 2 | 41 | 14 (23 %) |
| swift-paperless (`ae3429a`) | 60 | 2 | 4 (7 %) | 6 | 43 | 5 (8 %) |
| ShipSwift (`d05d75e`) | 60 | 0 | 4 (7 %) | 4 | 30 | 22 (37 %) |
| **All** | 180 | 2 | **11 (6 %)** | 12 | 114 | **41 (23 %)** |

The same files after the fixes of Stage 20a (commit `58efe21`, `fixtures/real-code/held-out-20a.json`); no target was
set for them:

| After | Files | No preview found | Grey | Partly grey | With warnings | Clean |
|---|---|---|---|---|---|---|
| foqos | 60 | 0 | 1 (2 %) | 3 | 24 | 32 (53 %) |
| swift-paperless | 60 | 2 | 4 (7 %) | 7 | 41 | 6 (10 %) |
| ShipSwift | 60 | 0 | 3 (5 %) | 3 | 28 | 26 (43 %) |
| **All** | 180 | 2 | **8 (4 %)** | 13 | 93 | **64 (36 %)** |

swift-paperless hardly moves: its texts are symbols that Xcode generates from string catalogs
(`Text(.app(.tags))`), which SwiftPeek does not generate. They are drawn as "…".

### One more screen, for the release (Stage 20b, 2026-12-23)
In the live session of the release, an agent that does not know SwiftPeek wrote a thirteenth screen (a garden
planner) and checked it with the MCP tools. It had no grey area and no error, and it was **wrong**: a
`Picker` fed by a `ForEach` without `.tag` showed no value and could not be changed. The defect dated from Stage 5.
Eight files of the survey had it, five of them counted as clean, and none of the 24 agent screens, which all write `.tag`.
It is fixed. This is what the figures above cannot say: a clean file may be wrong.

## Fifteen app screens for 0.4.2 (Stage 24, 2026-12-25)
`fixtures/app-screens/`, written by Claude as varied screens of real apps, pure SwiftUI for iOS 18, and committed
before any render (`59c8d85`). Unlike those of `held-out/`, they were written by a session that knows this project,
to find defects and not to measure a success rate. Judged by eye against their source; no Simulator reference.

| Screen | 0.4.1 | 0.4.2 |
|---|---|---|
| ArticleReader | Markdown marks shown, styled quote plain | right |
| AssistantChat | Markdown marks shown in the answers | right |
| BankingHome | operations replaced by "…" | right |
| CryptoPortfolio | area of the chart plain blue, long amounts on the axis, one icon missing | right |
| FitnessSummary | units as large as the values, gradients of the rings turned, two icons missing | right |
| FoodDelivery | Search tab missing, separator horizontal, Markdown marks | right, network image as its placeholder |
| LanguageLesson | progress style of the project ignored, dotted underline refused | right |
| MailInbox | no mail | right, one `alignmentGuide` ignored |
| MonthCalendar | title without its sizes and weights | right |
| PodcastPlayer | `0:12:34`, no seconds in the skip buttons | right |
| SleepReport | chart empty, source of a `Text` shown as text | right |
| SmartHome | gauge closed, border shape ignored, uneven grid | right |
| SocialProfile | photo grid in one column | right |
| TaskEditor | description a grey block, picker without its value | right |
| TripItinerary | header black, two icons as grey blocks | right |

| Total | 0.4.1 | 0.4.2 |
|---|---|---|
| Warnings | 14, in 10 screens | 0 |
| Screens with a visible defect | 15 | 0 known |

Five of the fifteen had no warning in 0.4.1 and were wrong too. As before, the figures after say that these causes are gone,
not how the next fifteen screens will do. Of the 24 earlier agent screens, two change, both for the better (a
gradient that turns with its ring, a legend drawn by the style of the project).

On the survey the gain is small, because what is left there is mostly outside pure SwiftUI (generated symbols, UIKit,
Keychain, databases, packages):

| 0.4.1 → 0.4.2 | Grey | Partly grey | With warnings | Clean |
|---|---|---|---|---|
| Recent projects, 417 files | 48 → 48 | 40 → 39 | 151 → 149 | 174 → 177 |
| Older code, 111 files | 23 → 23 | 10 → 6 | 46 → 50 | 32 → 32 |
| The three projects above, 180 files | 8 → 6 | 13 → 11 | 93 → 93 | 64 → 68 |

Fourteen files are in a better class than in 0.4.1 and one in a worse one: Backyard Birds' BirdFoodShop (with warnings →
partly grey) now lays out its shelves, which are made of StoreKit views, where it showed thin empty strips.

## Causes in the recent projects
As found in 0.3.0.
Files may count in several rows. "Grey" means that the cause is present in a grey file, not that it is the
only cause: an external package or UIKit is often there too.

| Family | Files | Grey | Projects |
|---|---|---|---|
| Foundation values: `Data`, `Decimal`, `Measurement`, `JSONDecoder`, `DateFormatter`, `NSLocalizedString`, `srand48`… | 99 | 51 | 8 |
| Faults (`nil` unwrapped, empty range), often caused by an earlier missing value | 75 | 49 | 7 |
| `NotificationCenter`, `DispatchQueue`, `Logger`, `NSLock`, `Mutex`, `URLSession` | 106 | 41 | 6 |
| A `.member` that finds no type, or the wrong one (`.now` read as `Calendar.Component`) | 96 | 40 | 7 |
| "Not callable" and operator errors | 46 | 32 | 8 |
| Custom `EnvironmentValues` and unmodelled keys | 68 | 26 | 10 |
| UIKit bridges: `UIColor`, `UIImage`, `UIFont`, `UIApplication` | 91 | 19 | 7 |
| Combine (`PassthroughSubject`, `Publishers`) | 32 | 18 | 6 |
| SwiftData | 36 | 14 | 3 |
| `#if` inside a modifier chain | 31 | 4 | 5 |
| A supported modifier refused (`.frame`, `.padding`, `.onAppear`) | 36 | 4 | 6 |

### Small cases that reproduce a cause
Each was run on 0.3.0. The last column names the test that now covers it.

| Code | Result in 0.3.0 | Covered by |
|---|---|---|
| A file with a plain `#Preview` in Home Assistant, `Sources/App/Settings/NFC/NFCTagView.swift` | "0 preview(s)" in the project, renders when copied alone: the project index loses it (16 files of the sample) | Stage 17 |
| `static var previews: some View { if #available(iOS 14, *) { Text("a") } }` | No preview found | Stage 17 |
| `(0..<9).map { index in S(a: 18 + Double(index % 6) * 1.5, b: …) }` | `%` is unavailable for Int: the literal `6` is read as a Double (known since Stage 12) | Stage 17 |
| `Text("a")` then `#if os(iOS)`, `.frame(width: 100)`, `#endif` | `directive` is not supported | Stage 17 |
| `@Environment(\.foo)` with a custom `EnvironmentKey` | Placeholder instead of the value | `environment_values_of_the_project`, `environment_values_go_down_the_tree` |
| `@propertyWrapper struct C` with a computed `wrappedValue` | The wrapper is not applied | Stage 17 |
| `_v = StateObject(wrappedValue: V())` in an `init` | `StateObject` not found | `state_objects_made_in_an_initializer_and_publishers` |
| `try! JSONDecoder().decode(U.self, from: Data("{…}".utf8))` | `JSONDecoder` not found | `json_decodes_what_the_compiler_synthesizes` |
| `DateFormatter()`, `NSLocalizedString("Hello", comment: "")` | Not found, and the diagnostic is drawn as the text | `date_formatters`, `logs_and_localized_text` |
| `ModelContainer` in memory, `insert`, then `@Query` | Inert: the list is empty | `queries_follow_the_model_context`, `models_are_stored_and_fetched` |
| `.preference(key:value:)` with `.onPreferenceChange` | Ignored | `preferences_and_anchors_reach_their_readers` |
| `ModifiedContent(content: self, modifier: M())` | Placeholder | `modified_content_and_named_spaces` |
| `.rotationEffect(.degrees(30)).mask(Circle())` | Both ignored | `effects_draw_without_moving_views` |
| `Canvas { … }`, `TimelineView(.animation) { … }` | Placeholder | `canvases_draw_after_layout_and_timelines_follow_virtual_time` |
| `UIColor { traits in … }`, `Font(UIFont…)`, `AttributedString`, `.contentMargins`, `.layoutValue` | Placeholder or ignored | `uikit_values_draw_like_swiftui_ones` |
| `Image(.logo)`, `UIImage(resource:)`, `uiImage.size`, `Color(.brand).resolve(in:)` | Placeholder | `uikit_images_and_colors_use_the_project_resources` |

Seen in the agent's screens: `.draggable`, `.dropDestination`, `.visualEffect`, `.viewAligned`,
`String.wholeMatch`, symbol effect options, `SensoryFeedback.impact(flexibility:)`, the symbol `water.waves`.

## Method
`cargo xtask real-code` does all of this (network once, then several minutes):
1. Clone each project of the baseline file at its `commit` (shallow, without LFS). It is read only and
   stays outside the repository.
2. For each entry of `files`: `swiftpeek render <file> -o <png>` with the default options.
3. Grey share: crop the PNG to x 0–1206, y 200–2500; resize to 120×230 with nearest neighbour; take the
   share of pixels equal to `#e5e5ea`, the placeholder fill.
4. Diagnostics: the `error`, `warning` and `info` lines, each distinct message once per file.

The files were drawn at random once; the list in the baseline file is the sample, so keep it. The numbers
depend on the machine only for the timings.
