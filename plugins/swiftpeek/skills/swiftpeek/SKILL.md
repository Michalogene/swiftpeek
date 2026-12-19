---
name: swiftpeek
description: Preview and check SwiftUI screens on Windows with the SwiftPeek MCP tools (open_preview, screenshot, get_ui_tree, tap, get_diagnostics). Use when writing, changing, fixing or reviewing SwiftUI views, when asked what a screen looks like or whether a flow works, and after editing a .swift file that has a #Preview, on a machine without Xcode.
---

# Checking SwiftUI work with SwiftPeek

SwiftPeek interprets a SwiftUI file and shows it on a simulated iPhone, without a Mac. It is an
approximation of iOS: trust it for structure, state, navigation and layout, not for pixel-exact
fonts or for code outside SwiftUI. It does not compile Swift: a screen that renders may still
fail to build in Xcode, so never report a successful build from it.

## The loop
1. `open_preview {path}` with the absolute path of a file that has a `#Preview`. Read `stale`,
   `diagnostics` and `warnings` in the answer. If the file has no preview, pass
   `view: "ContentView"` rather than adding one the user did not ask for.
2. `screenshot {appearance: "both"}` and look at both images.
3. `get_ui_tree` for exact labels, values, frames and refs (`e12`). Prefer it to reading text
   from a picture.
4. Act: `tap`, `type_text`, `press_key`, `scroll`, `drag`, `navigate_back`. Every action waits
   until the screen is settled and returns a diff; add `screenshot: true` only when you need to
   see the result. Never sleep between calls.
5. `get_diagnostics {severity: "warning"}`. In a large project, filter by `category` or `code`.
6. After editing the file, call `open_preview` again: values of `@State` are kept when their
   declaration did not change. Call `reset_state` to start from a fresh launch.

## Choosing a target
- Best: `{"id": "saveButton"}` (an `accessibilityIdentifier`) or `{"text": "Save"}`.
- A ref from the last `get_ui_tree` is precise, but `target.stale-ref` means the view is gone:
  read the tree again.
- `target.ambiguous` lists `candidates`: pick one, do not retry the same target.
- Use `{"point": {"x": 120, "y": 300}}` (points, not pixels) only for canvases and gestures.

## Before saying a screen is done
- Light and dark, and one large text size: `set_environment {dynamic_type: "accessibility3"}`.
- The small phone: `set_environment {device: "iphone-se-3"}`. Put the device and text size back
  afterwards: the person sees the same window.
- `get_diagnostics {category: "hig"}`: touch targets under 44 pt, low contrast, truncated text,
  content under the Dynamic Island.
- For right-to-left languages, `set_environment {locale: "ar"}`.
- Walk the flow you changed (open, type, submit, go back), not only its first screen.

## Reading the result
- A gray labelled box is a placeholder: the diagnostic names the API SwiftPeek does not draw
  (`MapKit`, `UIKit`…). The code may be perfectly right. Do not rewrite it to please the
  preview; say that this part could not be checked.
- `symbol.approximated`, `view.approximated` and `font.substituted` describe the preview, not a
  defect of the code.
- `stale: true` means the last save does not parse and the image shows the previous version: fix
  the syntax errors first.
- `runtime.fault` is a real trap (index out of range, force-unwrapped `nil`…) at the given line.
- `capabilities` lists the supported views, modifiers, devices and locales.

## Several screens
`open_preview {path, new_session: true}` opens a second window and returns its `session`; pass it
to the other tools (they default to the session opened last). `list_sessions` shows what is
open. Use `close_session` on the sessions you opened, and leave the person's windows alone.

## If the tools are missing or fail
- No SwiftPeek tools: ask the user to run `swiftpeek setup claude` (or `cursor`, `codex`) and
  restart the agent. `swiftpeek doctor` explains most problems.
- `app.version-mismatch`: an older window app is running; `swiftpeek quit`, then retry.
- Without MCP, `swiftpeek render <file.swift> -o out.png --dark --hig` writes a screenshot and
  prints the diagnostics.
