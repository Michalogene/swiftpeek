# ADR-0031 — State: in-memory SwiftData, environment values and Combine

- Status: accepted (Stage 18b)
- Date: 2026-12-20

## Context
After Stage 18a the first causes of grey files were state: `@Query` and `\.modelContext`, keys that a project
adds to `EnvironmentValues`, `StateObject(wrappedValue:)` in an initializer, and the publishers of Combine. Each
of them feeds a whole screen, and each was inert: an empty list, a placeholder or a closure never called.

## Decisions

### 1. Written in Swift, like the data types of ADR-0030
Four more prelude files: `swiftdata`, `environment`, `combine` (subjects, subscriptions, sources) and
`publishers` (operators). Rust keeps what needs the object graph, the clock or the view tree: `swiftdata.rs`,
`environment.rs`, `observe.rs`.

### 2. SwiftData lives in memory
- A `ModelContainer` holds the inserted models. A fetch finds them and every model they refer to, so a
  relationship does not have to be inserted on its own. Order is the order of insertion, then the sort.
- `@Model` classes are observed like `@Observable` ones. `@Relationship(inverse:)`, and the inverse that can be
  deduced when only one property fits, are kept in step on both sides; `deleteRule` is applied on delete.
- `@Query` is run again at each render, from the container in the environment (`.modelContainer(for:)` or
  `.modelContainer(_:)`). That is the simplest rule that is right after an insertion, a deletion or the change
  of a sorted property, and the tree is rebuilt anyway.
- `#Predicate { … }` is the closure itself; it is not checked for what SQLite could run.
- Nothing is written to a file. `isStoredInMemoryOnly: false` gives an empty store, like a first launch.
  `rollback()` restores which models are in the store, not the values of their properties.

### 3. One value for the environment
`EnvironmentValues` is a struct of the prelude passed down the tree. `.environment(\.key, value)`
and `transformEnvironment` change a copy of it. A key of the project is the computed property the project
wrote over its `EnvironmentKey`, or an `@Entry`, whose default value is evaluated when it is read. What the device
says (`\.colorScheme`, `\.locale`, `\.dynamicTypeSize`…) still comes from the session.

### 4. Publishers push, without back-pressure
A publisher is a function that attaches a sink; an operator is a closure between two sinks. Every demand is
unlimited. Output and failure types are not checked.
- `$name` of a `@Published` property of an `ObservableObject` is its publisher; on a `@StateObject`,
  `$model.name` is still a binding. A value is sent in `willSet`, as Combine does.
- Time is the virtual clock of ADR-0010: `delay`, `debounce`, `throttle`, `receive(on:)` and
  `Timer.publish` queue work there. A repeating timer only ticks when a session advances
  time, so a static render never depends on it.
- `onReceive` runs its closure after the render in which the value arrived.
- Limits, since the code is untrusted: 100 repeating timers, one frame as the shortest interval, 1 000 waiting
  values, 1 000 jobs for one `RunLoop.run(until:)`.
- `NotificationCenter.publisher(for:)` really sends; `URLSession.dataTaskPublisher` fails as offline.

## Alternatives
- *A generic "unknown publisher" value that swallows every operator.* Cheaper, but view models fill their
  properties in `sink`, so screens stayed empty.
- *SQLite for SwiftData.* A dependency and files, for a preview that starts empty each time.
- *Dependency tracking for `@Query`.* Not needed while every render rebuilds the tree.

## Consequences
- An untyped `FetchDescriptor()` whose model type is only known from a later annotation finds nothing.
- `T.self` of a generic function is unknown when only a later operator settles `T`.
- History, `@ModelActor`, migrations, undo and CloudKit are not simulated. `AnySubscriber` and `Record` are stubs.
- Core Data is not covered.
- No new dependency.
- Replaces "publishers are silent" of ADR-0030 §4.
