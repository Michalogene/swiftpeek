# ADR-0030 — Data: `Codable`, exact values, formatters and inert services

- Status: accepted (Stage 18a)
- Date: 2026-12-19

## Context
Most grey files of `docs/real-code.md` stopped on a data type or a system service the interpreter did not
know: `JSONDecoder`, `Data`, `Decimal`, `DateFormatter`, `NotificationCenter`, `DispatchQueue`… One missing
value makes a whole model `Opaque`, so a screen without a single unusual view came out empty. The answers
have to stay deterministic and offline (golden rule 2), and the Rust side has to stay small.

## Decisions

### 1. Written in Swift where possible: `crates/interp/src/prelude/`
The prelude is now six files: `core` (`Result`, `OptionSet`, `NavigationPath`), `coding` (decoders, encoders,
containers, errors), `formatting` (formatters, localization), `units` (units, measurements), `services`
(logging, locks, queues, notifications) and `system` (files, process, network). It is ordinary Swift
that the interpreter runs; Rust only has the primitives: the JSON reader and writer (`json.rs`), `Data`
(`data.rs`), exact decimals (`decimal.rs`), date patterns (`dates.rs`), formatter cores (`formatters.rs`,
`measure.rs`), URLs (`url.rs`) and the `Codable` synthesis (`codable.rs`).
- They are parsed once per process, in parallel, from the start of the program (`warm_up`) while the project is
  being read: parsed as one text they added 70 ms to every start.
- A project declaration with the same name wins.
- A prelude type is never the answer to a `.member` without a contextual type (except `Result`): otherwise
  `.medium` could become a `DateFormatter.Style`.

### 2. Three new kinds of values
- `Value::Decimal` (a 128-bit integer and a power of ten), so that
  `0.1 + 0.2 == 0.3`. Literals next to a `Decimal` are decimals.
- `Value::Data` (shared bytes).
- A type value keeps its arguments (`TypeRef::Applied`): `[Product].self`, `Page<Product>.self` and
  `[String: [Item]].self` can be decoded.

### 3. `Codable` is synthesized over a tree
`JSONDecoder` reads JSON into a tree; the synthesized `init(from:)` of a struct, class or enum walks the
stored properties with their written types, `CodingKeys`, optionals and key / date / data strategies. A
handwritten `init(from:)` runs as written, on containers that are prelude types over the same tree. Errors are
the real `DecodingError` cases with their coding path, so `catch` branches behave. XML property
lists are read (`plist.rs`); encoded ones are stored as JSON: what is encoded can be decoded, the bytes are
not those of Foundation. Binary property lists are not read.

### 4. Services answer like an idle device without network or files
- `Logger`, `os_log`, signposts: nothing. `NSLock`, `OSAllocatedUnfairLock`, `Mutex`: run the closure (the
  interpreter has one thread); `Thread.isMainThread` is `true`.
- `NotificationCenter`: observers are called, synchronously. Publishers are silent until Stage 18b.
- `DispatchQueue`, `OperationQueue`, `RunLoop`: work is queued on the runtime's virtual clock (ADR-0010).
- `URLSession`: every request fails with `URLError.notConnectedToInternet`. No socket is opened.
- `FileManager`: an empty disk; writes succeed and keep nothing. `UserDefaults`: empty, in memory.
- `Bundle.url(forResource:)` finds the project's resources; their bytes are read through a function the
  runtime gives to the interpreter (`ResourceReader`, at most 8 MiB each), which keeps `crates/interp` free
  of file access.

### 5. Lazy and computed variables
A `lazy var` holds a mark until its first access, then runs its initial value with `self`. A computed global
(`var files: FileManager { .default }`) runs its getter at each read. Both used to be evaluated too early.

### 6. Products a package computes
A local package may compute its products (`products: XcodeSupport.products + […]`). When an Xcode target links
a product nobody declares, every library module of such a package is in scope.

## Consequences
- Localized strings give their default value or their key: `.strings` and `.xcstrings` files are not read.
- A new prelude file has to stay small (about 15 KB): the largest one sets the time of the whole.
- No new dependency.
- Supersedes the prelude paragraph of ADR-0007 (one file, only `Result`).
