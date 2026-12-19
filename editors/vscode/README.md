# SwiftPeek for VS Code

Preview SwiftUI screens on Windows without leaving the editor. The extension is a thin client
of [SwiftPeek](https://github.com/Michalogene/swiftpeek): the preview is its floating,
always-on-top iPhone window, which reloads when you save and keeps your `@State`.

## Requirements
Install SwiftPeek first
([quickstart](https://github.com/Michalogene/swiftpeek#quickstart-60-seconds)) and either add its
folder to `PATH` or set `swiftpeek.path` to the full path of `swiftpeek.exe`. Run
**SwiftPeek: Check the Installation** to verify it.

## What it does
- **Open Preview** (the phone button of a `.swift` editor, or the explorer's context menu) saves
  the file and opens its first `#Preview`. A file that is already previewed reuses its window;
  another file opens its own.
- **Problems panel**: SwiftPeek's diagnostics (unsupported APIs, runtime faults, missing assets,
  HIG checks such as contrast and touch targets) for the files you preview, refreshed on save.
- **Agents**: in VS Code's agent mode, the *SwiftPeek* MCP server is available without
  configuration. **SwiftPeek: Connect an Agent** configures Claude Code, Cursor or Codex after
  showing you the change.
- **Close All Preview Windows** quits the window app.

## Settings
| Setting | Default | Meaning |
|---|---|---|
| `swiftpeek.path` | empty | Full path of `swiftpeek.exe`; empty uses the one on `PATH`. A user setting only: a repository cannot change which program runs. |
| `swiftpeek.diagnostics` | `true` | Show diagnostics in the Problems panel for previewed files. |

## Limits
- The window needs Windows. With a build of SwiftPeek for another system, only the diagnostics
  and the headless tools work.
- Diagnostics come from a second, windowless SwiftPeek process: they describe the screen as it
  opens (first preview, default device), not the state you reached by tapping in the window.
- In a remote or WSL workspace, the extension runs where the files are, and the window cannot
  open there.

The extension has no dependency, collects nothing and makes no network request. License: MIT OR
Apache-2.0. SwiftPeek is not affiliated with or endorsed by Apple Inc.
