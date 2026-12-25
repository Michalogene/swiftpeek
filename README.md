# SwiftPeek

**Preview SwiftUI screens on Windows — and let your AI agent see and drive them.**
No Mac, no WSL, no cloud, no Swift toolchain: one portable `swiftpeek.exe` (19 MB).

![SwiftPeek: an agent opens a two-screen SwiftUI app, types, taps and navigates](docs/assets/swiftpeek-demo.gif)

- A floating, always-on-top **iPhone window** that reloads when you save, keeps your `@State`,
  and lets you tap, scroll and type.
- A built-in **MCP server**: Claude Code, Cursor or Codex can take screenshots (light and dark),
  read the UI tree, tap, type, navigate and read diagnostics — on the same window you see.
- **Unsupported code does not stop the preview**: what SwiftPeek does not know (UIKit views, `Map`, a
  missing image…) is a grey placeholder with a diagnostic, and the rest of the screen still works.

**It is not the iOS Simulator.** SwiftPeek is an independent re-implementation of SwiftUI: close enough to build a
screen and iterate on it, not to sign it off. Fonts, icons and emoji are not Apple's, and some screens come out
partly grey. [What it gets right, measured](#how-well-it-does-on-code-it-was-not-written-for), and
[its limits](#limits). Do the last check on an iPhone or in Xcode.

How: an error-tolerant Swift parser feeds an interpreter for the slice of Swift that UI code
uses, a re-implementation of SwiftUI's runtime and layout, and a deterministic CPU rasterizer.
Read [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

## Quickstart (60 seconds)
1. **Install** — download `swiftpeek-0.4.1-x86_64-pc-windows-msvc.zip` from the Releases page,
   extract it to a folder of your choice (for example `C:\Tools\SwiftPeek`) and add that folder
   to your `PATH`. Or with Scoop:
   `scoop bucket add swiftpeek https://github.com/Michalogene/scoop-swiftpeek`, then `scoop install swiftpeek`.
2. **Preview** — open a SwiftUI file that has a `#Preview` (or a `PreviewProvider`):
   ```text
   swiftpeek ContentView.swift
   ```
   Edit and save in any editor: the window updates. Drop another `.swift` file on it to switch.
3. **Connect your agent** — run once, then restart the agent:
   ```text
   swiftpeek setup claude      # or: cursor, codex (prints the change it makes; --dry-run)
   swiftpeek doctor            # checks the engine, the window and the agent configuration
   ```
   In VS Code, the [extension](editors/vscode/README.md) does it all from the editor. Claude Code
   can also install the [plugin](docs/agents.md#the-claude-code-plugin), which adds a skill.
   Then ask, for example: *"Open ContentView.swift in SwiftPeek, take light and dark
   screenshots, add an item called Milk and check it appears in the list."*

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

More: [using it with agents](docs/agents.md), [MCP server](docs/mcp.md) and
[tool reference](docs/tools.md), [diagnostics](docs/diagnostics.md),
[what is supported](docs/compatibility.md).

## What to expect from v0.4
- **SwiftUI**: stacks, grids, custom layouts, lists, forms, navigation, tabs, sheets and alerts, controls,
  gestures, drag and drop, `Canvas`, `Path` and `Shape`s, masks, blurs and blend modes, preferences and
  anchors, static Swift Charts, and 1 428 SF Symbol names mapped to open icon sets. Full list:
  [compatibility](docs/compatibility.md).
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

### How well it does on code it was not written for
Measured on the first preview of each file, with the method, the samples and the causes in
[real code](docs/real-code.md):

| | 0.3.0 | 0.4.0 |
|---|---|---|
| 417 recent files of 10 open-source projects: mostly a grey placeholder | 36 % | **11.5 %** |
| The same files: no grey area and no warning (which does not prove that the screen is right) | 10 % | **41.7 %** |

Before the last fixes, 0.4 was tried on code never seen until then:

| | First try | After the fixes |
|---|---|---|
| Twelve screens written by an agent that does not know SwiftPeek: right by eye | 2 | **11** |
| 180 files of three other projects: grey | 11 | **8** |
| 180 files of three other projects: clean | 41 | **64** |

The right column comes from code that was fixed with these screens in view, so it does not say how the next
twelve will do. The fixes also made 47 of 528 files greyer than before them, most often because a placeholder now
takes the room it has on iOS ([each file and its cause](docs/handoff/STAGE-20a.md#files-greyer-than-after-stage-19b)).

### Limits
It is an approximation of iOS, not a simulator. Layout is [compared with real
SwiftUI](fixtures/conformance/README.md) in the iOS Simulator for all six devices, and the known
differences are listed there. Expect these:
- **Grey placeholders** for `Map` and its markers, UIKit views (`UIViewRepresentable`), web content, media
  players, and the views of remote packages, whose sources are not read.
- **"…" instead of texts that Xcode generates** from string catalogs (`Text(.app(.tags))` with a
  `.xcstrings` file), or that a build script generates.
- **Markdown in texts is not interpreted**: `Text("**bold**")` shows the asterisks, where iOS shows bold text. The
  same goes for italics, links and code. No diagnostic reports it.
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
