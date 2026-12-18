# ADR-0026 — Targets, target resources and large projects

- Status: accepted (Stage 14b)
- Date: 2026-12-18
- Amends: ADR-0025 (where resources are read from; JPEG), ARCHITECTURE §4.2 (project root)

## Context
Until Stage 14a a preview saw every Swift file under its project root (the nearest
`Package.swift`, `*.xcodeproj` or `.git`) and every asset catalog under it. Real repositories
break that model: a package has app, library, test and plugin targets; an Xcode project has an
app, its widgets and a scratch folder that belongs to no target; a monorepo holds several
unrelated sample apps. Declarations of another target leak into the preview (duplicate types,
wrong `decl.duplicate` warnings), resources of another target win name clashes, and on a large
repository every reload walked and stamped thousands of unrelated files. Resources outside
catalogs (`Bundle.module`, loose `banner@2x.png`, JPEG photos) were not looked up at all.

## Decisions

### 1. The scope of a preview
`swiftpeek_index::Scope::detect(file)` walks up from the file (at most 32 directories, stopping
at a `.git`). At each directory it reads `Package.swift`, then the `*.xcodeproj` bundles in
name order; the first project with a target whose sources contain the file wins. Within a
project, targets are ranked apps, libraries, extensions, other, tests (a file shared by an app
and its tests belongs to the app). The scope is that target plus, breadth first, the local
targets it imports: same-package targets (`"Core"`, `.target(name:)`), products of local
packages (`.package(path:)` + `.product(name:package:)`), Xcode target dependencies and the
products of an Xcode project's local Swift packages. Apps, extensions and tests are never
followed as dependencies (they are built first but not imported).

The index root is the deepest directory holding every involved project and source folder, so
index keys stay relative paths. A file in no target, or a project SwiftPeek cannot read, falls
back to the folder scope of Stage 13 (every Swift file under the project root; the CLI uses
the file's directory); an explicit `root` argument of `open_preview` also means a folder
scope. `ProjectIndex::
with_scope` indexes only the scope's files; `Scope::summary()` is printed by `swiftpeek
index` and the target is returned by `open_preview` (`target`: name, kind, project,
dependencies).

Hostile projects cannot widen a scope: a SwiftPM target path or `sources:` entry outside the
package root is ignored, as SwiftPM rejects it (`project.manifest` info); an Xcode folder that
contains the project directory itself (`/`, `../..`) is confined to the project directory; an
Xcode `<absolute>` path without a drive is on the project's drive (Windows). Walks are bounded
(10 000 files, 20 000 directories per walk, 32 projects per scope, 1 MiB manifests, 32 MiB
`project.pbxproj`).

### 2. SwiftPM manifests are read, not run
`Package.swift` is parsed with the Swift front end and its typed AST is visited
(`crates/index/src/manifest.rs`): every `.target`, `.executableTarget`, `.testTarget`,
`.macro`, `.plugin`, `.binaryTarget`, `.systemLibrary` call anywhere in the file (also
`Target.target(…)`, targets kept in variables or appended later) with its literal arguments
(`name`, `path`, `sources`, `exclude`, `resources`, `dependencies`), the products and the local
package dependencies. Computed arguments are ignored. Default target directories follow
SwiftPM (`Sources/<name>`, `Tests/<name>`, `Plugins/<name>`, `Source`, `src`, `srcs`; a single
regular target may live directly in `Sources/`). A manifest with no readable target uses
SwiftPM's conventions (every module of `Sources/`, each depending on the others) and reports
`project.manifest` (info). Running the manifest would need a Swift toolchain and arbitrary
code execution; the interpreter could evaluate it, but manifests use `PackageDescription`
APIs and environment checks a reader handles more predictably.

### 3. Xcode projects: an own old-style property list reader
`crates/index/src/plist.rs` is a total reader for OpenStep property lists (dictionaries,
arrays, quoted and bare strings, data, comments); broken input yields what was read.
`crates/index/src/xcode.rs` follows the group tree from the main group (`<group>`,
`SOURCE_ROOT`, `<absolute>`; built products and SDK files are not project files) and reads
native targets: the Swift files of their Sources phase, the files and folders of their
Resources phase (variant groups stand for their localized children), Xcode 16 synchronized
folders minus their membership exceptions, target dependencies, and package products (local
packages from `XCLocalSwiftPackageReference` or package folders added to a group). The
format is small; an own reader is total, bounded and adds no dependency.

### 4. Target resources
`Assets::for_scope(scope, previous)` scans the scope's resource locations in order — the
target's directory (or the files and folders of its Xcode Resources phase and synchronized
folders), then those of its dependencies; earlier locations win name clashes. Besides asset
catalogs (ADR-0025):
- **Loose images**: PNG and JPEG files outside catalogs are found by name, with Xcode's
  suffixes (`banner.png`, `banner@2x.png`, `banner@3x~iphone.jpg` → `Image("banner")`; iPad-only
  files ignored; highest scale wins); catalog sets win over loose files.
- **Bundle resources**: every other file is a bundle resource by its path relative to its
  location (`seed.json`, `Data/seed.json`). `Bundle.main`, `Bundle.module`,
  `Bundle(for:)`, `Bundle(identifier:)` are all the previewed target's bundle:
  `url(forResource:withExtension:subdirectory:)` and `path(forResource:ofType:inDirectory:)`
  return a file `URL` / path under the fixed `/SwiftPeek/Preview.app` (machine-independent,
  so UI trees stay deterministic) when the file exists, else `nil`. File contents are not
  read by the interpreter (no `Data(contentsOf:)` yet).
- **Fonts**: as in ADR-0025, now limited to the scope's locations.

### 5. JPEG: `zune-jpeg`, scalar only
Photos are JPEG in real projects; a placeholder for every photo made previews of shop / feed
screens useless. `zune-jpeg =0.5.15` (MIT OR Apache-2.0 OR Zlib, one dependency `zune-core`)
is built with default features off (`std` only: no `x86` / `neon` SIMD code is compiled) and
`set_use_unsafe(false)`: the integer IDCT, upsampling and color conversion are the same on
every machine. A test pins the pixel hashes of four fixture JPEGs (baseline and progressive;
4:2:0, 4:2:2 and 4:4:4); CI runs it on Windows and Linux. Baseline, progressive, grayscale, CMYK and
YCCK are decoded to opaque RGBA (RGB is requested: RGBA output returns CMYK as packed RGB);
sides above 8 192 pixels are refused; the decoder runs under `catch_unwind` (release builds
unwind) so a decoder bug is an `asset.unsupported` warning, not a crash. The EXIF orientation
is not applied (pixels are drawn as stored). HEIC stays undecoded
(`asset.unsupported`). Writing our own baseline + progressive decoder was the alternative: a
few thousand lines of code for a format with a mature, fuzzed, permissive Rust decoder.

### 6. Performance on large projects
- The engine keeps the last detected scope with the stamps (length, modification time) of its
  manifests: a reload of the same file reads no manifest while they do not change.
- A reload of the same scope clones the open preview's index and refreshes it: files are
  stamped from the directory listings (no per-file metadata call on Windows) and only new or
  changed files are read and parsed.
- The resource scan reuses the previous one: a catalog set whose directory listing (names,
  lengths, modification times) did not change is kept unparsed, fonts are kept when no font
  file changed, decoded images of unchanged sources are kept. Large catalogs are listed by up
  to four `std::thread`s (no async runtime): on Windows the listing system call dominates.
- Swift source walks skip bundles that hold no source (`*.xcassets`, `*.xcodeproj`,
  `*.xcworkspace`, `*.lproj`): a 450-set catalog was 450 directories listed per reload.
- `cargo xtask bench-project [--files N] [--runs R] [--budget]` generates a deterministic
  SwiftPM project (400 screens + 80 model files in scope, an unrelated 100-file target, 300
  color sets, 150 image sets, 40 loose PNG / JPEG images, 4 fonts) and measures through the
  engine: the cold `open_preview`, a screenshot, reloads (nothing changed, the previewed file
  edited, another file edited, a color set edited) and the index / scan parts.
  **Budgets (release build, reference machine): cold open ≤ 1 500 ms, p95 of a reload after
  an edit of the previewed file ≤ 150 ms.** Measured on Windows 11 (2026-12-18): cold open
  371 ms, reload after an edit 67.5 ms median / 80.1 ms p95, reload with nothing changed
  64 ms median; index refresh with nothing changed 3.5 ms (71 ms before the bundle skip).

### 7. Fuzzing and diagnostics
`xtask fuzz --target project` mutates the `Package.swift` and `project.pbxproj` seeds of
`fixtures/projects/` (SwiftPM and plist token dictionaries) and checks
`swiftpeek_index::check::check_project`: no panic, deterministic detection, the root is an
ancestor of the file and of every listed file, which exist, and the scope's index refreshes and
holds the file when the scope lists it. New diagnostic: `project.manifest` (info) for a
manifest without readable targets, a target outside the package root, or a confined Xcode
folder. `asset.unsupported` no longer covers JPEG.

## Consequences
- Previews of multi-target projects see only their own declarations and resources; folder
  scopes keep Stage 13 behavior for loose files and explicit roots.
- One new third-party crate pair in the release binary (`zune-jpeg`, `zune-core`); see the
  Stage 14b handoff for the size delta. `THIRD_PARTY_NOTICES.md` lists them.
- Not covered: `.xcworkspace` files (projects are found by walking up), remote package
  dependencies (never fetched: their imports stay `import.unknown`), build settings and
  configurations, Xcode file references through build variables (`$(SRCROOT)` in paths), `Data(contentsOf:)` of bundle resources, EXIF
  orientation, HEIC.
