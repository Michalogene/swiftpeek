# SwiftPeek

**Interactive SwiftUI previews on Windows. Save the file, and a small view updates in 86 ms (median).**

One portable 19 MB `swiftpeek.exe`. Hot reload runs on your PC, and AI agents can use the same preview over MCP.
You need no Mac, VM or cloud to preview.

**[Download SwiftPeek 0.4.2 for Windows](https://github.com/Michalogene/swiftpeek/releases/download/v0.4.2/swiftpeek-0.4.2-x86_64-pc-windows-msvc.zip)** (7 MB zip) · [Quickstart](#quickstart-60-seconds) · [All releases](https://github.com/Michalogene/swiftpeek/releases) · [Limits](#limits)

![A word changes in the Swift code, the iPhone preview changes color on save, then an AI agent drags and taps in the same window](docs/assets/swiftpeek-evenfall.gif)

*SwiftPeek 0.4.2 and VS Code, recorded on Windows. The save and the reload are uncut; the time the agent spends thinking is
trimmed. The flower is a set of pre-rendered pictures, and the rest of the app is drawn from its SwiftUI code:
[source of the demo](fixtures/showcase/README.md).*

- **Use the screen, not only look at it.** Tap, scroll, drag and type in a floating iPhone window.
- **Keep your place.** Edit in any editor and save: the window reloads and keeps your `@State`.
- **Let your agent check its own work.** Claude Code, Cursor and Codex can take screenshots, read the UI tree, tap, type and
  read diagnostics, in the window you see.
- **Unsupported code does not stop the preview.** What SwiftPeek does not know becomes a grey placeholder with a diagnostic. The rest
  of the screen still works.

> **SwiftPeek is not the iOS Simulator.** It is an independent re-implementation of SwiftUI, made to build a screen and
> iterate on it. It does not compile your app, and it can be wrong without a warning. Do the final test in Xcode or on an iPhone.

## Measured
| | SwiftPeek 0.4.2 |
|---|---|
| Hot reload, small view | **86 ms** median, 98 ms p95 |
| Hot reload, project of 480 Swift files | **124 ms** median, 134 ms p95 |
| Executable | 19 MB, with nothing else to install |
| Memory of the window, small app | 43 and 46 MB, two readings |
| CPU time while idle | 0 ms over 10 s |

Hot reload is timed end to end, from saving the file to the new color on screen: 20 color edits per case, on Windows 11 with a
Ryzen 7 7435HS. The small view is a six-row list and the large project is generated, so neither is the app in the recording.
[Method, samples and script](docs/performance.md)

## Quickstart (60 seconds)
1. **Install.** [Download the zip](https://github.com/Michalogene/swiftpeek/releases/download/v0.4.2/swiftpeek-0.4.2-x86_64-pc-windows-msvc.zip), extract `swiftpeek-0.4.2-x86_64-pc-windows-msvc.zip` to a folder such as `C:\Tools\SwiftPeek`, and add
   that folder to your `PATH`. Or use Scoop:
   ```text
   scoop bucket add swiftpeek https://github.com/Michalogene/scoop-swiftpeek
   scoop install swiftpeek
   ```
   The executable is not code-signed yet, so SmartScreen may warn on the first run. The release has a
   [SHA-256 file](https://github.com/Michalogene/swiftpeek/releases/download/v0.4.2/swiftpeek-0.4.2-x86_64-pc-windows-msvc.zip.sha256) to check the zip.
2. **Preview** a SwiftUI file that has a `#Preview` or a `PreviewProvider`:
   ```text
   swiftpeek ContentView.swift
   ```
   Edit and save: the window updates. Drop another `.swift` file on it to switch. No SwiftUI file at hand? Clone this
   repository and open the app of the recording, `fixtures/showcase/Evenfall/Sources/Evenfall/BloomView.swift`.
3. **Connect your agent** (optional), then restart it:
   ```text
   swiftpeek setup claude      # or: cursor, codex (prints the change it makes; --dry-run)
   swiftpeek doctor            # checks the engine, the window and the agent configuration
   ```

Prefer to stay in VS Code? The [extension](editors/vscode/README.md) opens previews from the editor and needs no agent setup.

## For AI agents
An agent that writes SwiftUI on Windows usually cannot see the result. SwiftPeek has an MCP server with 15 tools, so it can open the
preview, look at it in light and dark, use it, and read what is wrong.

![An agent types a task, opens it and switches it to done in the SwiftPeek preview](docs/assets/swiftpeek-demo.gif)

Ask, for example: *"Open ContentView.swift in SwiftPeek, take light and dark screenshots, add an item called Milk and check
it appears in the list."*

`swiftpeek mcp --headless` serves the same tools without a window, for CI and remote agents. Claude Code can also install the
[plugin](docs/agents.md#the-claude-code-plugin), which adds a skill. More: [using it with agents](docs/agents.md),
[MCP server](docs/mcp.md), [tool reference](docs/tools.md).

## What works
- **SwiftUI**: stacks, grids, custom layouts, lists, forms, navigation, tabs, sheets and alerts, controls,
  gestures, drag and drop, `Canvas`, `Path` and `Shape`s, masks, blurs and blend modes, preferences and
  anchors, static Swift Charts, and 1 570 SF Symbol names mapped to open icon sets.
- **State and data**: `@State`, `@Observable`, `@Binding`, `@AppStorage`, `@Entry`, Combine, SwiftData and Core
  Data in memory, `Codable` and JSON, formatters, regular expressions. The clock and the random numbers are
  fixed, and there is no network: a request fails like on a phone that is offline.
- **Six iPhones**, portrait and landscape: 16 Pro, 16e and SE with the iOS 18 look; 17 Pro,
  17 Pro Max and Air with the iOS 26 (Liquid Glass) look. Light and dark, the twelve Dynamic Type
  sizes, thirteen locales, right to left.
- **Your project**: the SwiftPM or Xcode target of the file, its asset catalogs (PNG, JPEG, SVG,
  PDF), its resources and its fonts.
- **Checks**: touch targets, contrast, safe areas, truncated text and overlaps, with the element and
  frame concerned; an accessibility inspector.

Every view and modifier: [compatibility](docs/compatibility.md). A listed name may still be approximated.

### How well it does on code it was not written for
The first preview of 417 recent files from 10 open-source projects:

| | 0.3.0 | 0.4.2 |
|---|---|---|
| Mostly a grey placeholder | 36 % | **11.5 %** |
| At most 5 % grey, and no warning | 10 % | **42 %** |

So more than half of these files still show a grey area or a warning. And a clean preview is not proof that the screen is
right: of twelve screens written by an agent that does not know SwiftPeek, 2 were right by eye at the first try, and 11
after fixes made with these screens in view. Method, samples and causes: [real code](docs/real-code.md).

## Limits
It is an approximation of iOS, not a simulator: do the final test in Xcode or on an iPhone. Layout is [compared with real
SwiftUI](fixtures/conformance/README.md) in the iOS Simulator for all six devices, and the known
differences are listed there. Expect these:
- **Grey placeholders** for `Map` and its markers, UIKit views (`UIViewRepresentable`), web content, media
  players, and the views of remote packages, whose sources are not read.
- **"…" instead of texts that Xcode generates** from string catalogs (`Text(.app(.tags))` with a
  `.xcstrings` file), or that a build script generates.
- **Links inside a text** (`Text("Read the [terms](https://…)")`) are drawn but cannot be tapped.
- **Emoji, Chinese, Japanese and Korean use the fonts of your Windows**: emoji have Microsoft's drawing, not Apple's,
  and are a little wider; country flags are shown as letters (`FR`). The picture can change with the version of
  Windows. Other scripts such as Thai or Hindi are boxes, with a diagnostic.
- **Fonts and icons**: no Apple font is shipped. Text is set in Inter, so widths differ by a percent or
  two, and serif, rounded and monospaced designs are drawn with Inter too. SF Symbols are drawn with
  open equivalents.
- **Finish**: glass is flat translucent paint; many animations show only their final state; 3D rotations have
  no perspective.
- **The executable is not code-signed yet**: SmartScreen may warn on the first run.

Unsupported APIs degrade instead of failing; please
[report them](.github/ISSUE_TEMPLATE/swiftui_support.yml) with a small example. When something
goes wrong, `swiftpeek doctor --json` is the first thing to attach to an issue.

## How it works
SwiftPeek does not compile your app. An error-tolerant Swift parser feeds an interpreter for the slice of Swift that UI code
uses, then a re-implementation of SwiftUI's runtime and layout, and a rasterizer that runs on the CPU. One unknown API
costs a placeholder, not the whole preview. Read [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

## Commands
```text
swiftpeek [file.swift]                # floating iPhone window, reloads on save
swiftpeek mcp                         # MCP server for agents, driving that window
swiftpeek mcp --headless              # the same tools without a window (CI, remote agents)
swiftpeek setup claude|cursor|codex   # add the MCP server to an agent (--project, --exe, --dry-run)
swiftpeek doctor [--json] [file]      # check the engine, the app and agent configurations
swiftpeek render <file.swift> -o out.png [--device iphone-17-pro] [--dark] [--landscape]
                                      [--dynamic-type ax3] [--theme ios26] [--locale ar]
swiftpeek eval <file.swift>           # view tree of the first #Preview
swiftpeek parse | index ...           # front-end inspection (see `swiftpeek --help`)
swiftpeek quit                        # close the window app (every window)
```
In the window: hover for the toolbar (each button says its name), hold the button and drag to scroll like
with a finger, right
click for the menu; Ctrl+D dark / light, Ctrl+R reset state, Ctrl+T always on top, Ctrl+H HIG
overlay, Ctrl+I accessibility inspector, Ctrl+L landscape, Ctrl+C copy the screen, Ctrl+V paste into a field, Ctrl+= / Ctrl+− / Ctrl+0 zoom, Esc back, Ctrl+N the same
preview in a new window, Ctrl+W close the window. Each `swiftpeek <file>` of another file opens
its own window (one session per window, addressed by agents with `session`).

More: [diagnostics](docs/diagnostics.md) and [devices](docs/devices.md).

## Building from source
Requires Rust (the version is pinned in `rust-toolchain.toml`) and, on Windows, the MSVC build
tools (tree-sitter compiles a small C parser).
```text
cargo build
cargo test --workspace
cargo build --release -p swiftpeek -p xtask
target/release/xtask budgets target/release/swiftpeek.exe   # size, startup, idle CPU, RAM
```
Releases: [`docs/release.md`](docs/release.md) and [`CHANGELOG.md`](CHANGELOG.md).

## Project layout
`crates/` (engine crates, platform-independent and `#![forbid(unsafe_code)]`; `shell-win` is
the only Win32 crate), `fixtures/` (acceptance scenarios and a corpus of realistic screens, each
with an `EXPECTED.md`), `editors/vscode/` (the VS Code extension), `plugins/` (the agent plugin and
skill), `packaging/` (Scoop and winget templates), `assets/` (fonts, icons), `spikes/` (Stage 1
measurements behind ADR-0003..0005), `docs/` (architecture, ADRs, roadmap, stage handoffs).

## Contributing
See [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md).
Security issues: [SECURITY.md](SECURITY.md).

## License
Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option. Unless you explicitly state otherwise, any
contribution intentionally submitted for inclusion in SwiftPeek by you, as defined in the
Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
Third-party components: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

SwiftPeek is not affiliated with or endorsed by Apple Inc. Swift, SwiftUI, iPhone and SF Symbols
are trademarks of Apple Inc., used here only to describe compatibility. SwiftPeek ships no Apple
fonts, symbols or device images.
