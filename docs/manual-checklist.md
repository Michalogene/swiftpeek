# Manual checklist — the window app

The window's behaviour that automated tests cannot see (hover, real mouse and keyboard,
IME, other applications' clipboards, monitors) is checked by hand before each release and
after any change to `crates/shell-win` (ROADMAP Stage 8 "Done when"). Automated coverage of
the same features: `crates/shell-win/src/tests.rs`, `crates/swiftpeek/tests/app_e2e.rs`,
`crates/swiftpeek/tests/setup_doctor.rs`, `crates/engine` (hot reload, window input).

## How to run it
1. Build the binary under test (`cargo build -p swiftpeek`, or the release build), and close
   any running app: `swiftpeek quit`.
2. Use a scratch copy of the acceptance fixture so edits do not touch the repository:
   copy `fixtures/acceptance/01_two_screen_app/` to a temporary folder (with an empty `.git`
   folder inside, so the project root is that folder and not the whole repository).
3. Open it: `swiftpeek <scratch>\ContentView.swift`.
4. Go through the table; write **pass**, **fail** (with an issue) or **n/a** (with the
   reason) and the date in the result column of a copy of this file, or in the stage handoff.

## Checklist

| # | Area | Step | Expected |
|---|---|---|---|
| W1 | Launch | `swiftpeek <file>` with no app running | Returns at once with "SwiftPeek … is running (pid N)"; a floating iPhone (rounded silhouette, no window border, transparent around the device) appears top-right of the monitor under the mouse, fully inside its work area, on top of other windows |
| W2 | Launch | Run `swiftpeek <file>` again | No second app and no second window: the window showing the file comes to the front (single instance) |
| W3 | Toolbar | Move the mouse over the device, then away | A pill toolbar appears above the device on hover and disappears when the mouse leaves |
| W4 | Toolbar | Click each button: previews (list), device, appearance, reset, pin, copy, zoom −, zoom +, close | Previews / device open a menu and switch; appearance toggles light/dark; reset restores the initial state; pin toggles always-on-top (icon state follows); copy puts a screenshot on the clipboard; zoom changes the size in steps; close closes the window (the last one quits the app) |
| W4b | Labels | Move the mouse along the toolbar; click the camera; press Ctrl+C with the mouse away from the window | Each button shows its name and shortcut under the toolbar, inside the window; "Screenshot copied" with a green check for about 1.5 s, both times |
| W5 | Menu | Right-click the device | Context menu with previews, devices, appearance, reset, pin, copy, zoom, close; each entry works |
| W6 | Shortcuts | With the window focused: Ctrl+D, Ctrl+R, Ctrl+T, Ctrl+C, Ctrl+= / Ctrl+−, Ctrl+0 | Dark toggle, reset, pin toggle, copy screenshot, zoom in / out, zoom reset |
| W6c | Landscape and text size | Ctrl+L; menu → Text size → accessibility3; Ctrl+L again; menu → Device → iPhone 16e | The device turns (island on the left, 32 pt bars, no large title) and back keeping the view state; text grows, bars keep their size; the 16e shows a notch |
| W6b | HIG overlay | Open `fixtures/hig/TouchTargets.swift`; press Ctrl+H (or the checklist toolbar button); Ctrl+C; Ctrl+H again | Orange outlines with size tags on "Edit", the xmark and the star; the title ends with "HIG: 3 findings"; the copied image has no outline; the second Ctrl+H removes them |
| W7 | Drag | Drag the device by its bezel (outside the screen) | The window moves with the mouse |
| W8 | Tap | Click a button of the preview (`Add` / counter) | The preview reacts once per click (taps hit the right element) |
| W9 | Scroll | Drag inside a scrollable list; use the mouse wheel over it | The content scrolls (drag follows the pointer; wheel scrolls by steps); no window move |
| W9b | Touch disc | Hold the button on a list and drag; release; hold again and press Alt+Tab | A grey disc is under the cursor while the button is held, on light and dark screens; it disappears at release and at Alt+Tab |
| W10 | Zoom | Ctrl+wheel over the device; then Ctrl+0 on a screen shorter than the device at 100 % (e.g. 1366×768) | The window zooms in / out around its top-right corner and stays inside the work area; Ctrl+0 fits the device to the work area instead of overflowing it |
| W11 | Text | Click the text field, type `héllo wörld`, Backspace, ←/→, Home/End, Enter | Characters appear (accents included), editing keys work, Enter submits |
| W12 | IME | Switch to an IME (e.g. Japanese or Pinyin), compose and commit a word in the text field | The composition text and the candidate list show at the caret (candidates below it, not over the field); the committed text appears in the field |
| W12b | Languages | Open `fixtures/languages/Languages.swift`; type an emoji with Win+. in the field, then Backspace | Emoji in color, Chinese, Japanese and Korean everywhere, flags as letters, no box; one Backspace removes the whole emoji |
| W13 | Clipboard | Ctrl+C in the window, paste into Paint / a chat app; copy text elsewhere and Ctrl+V in the focused text field | The pasted image is the screen at device resolution (white behind transparent pixels); the text is typed into the field |
| W14 | Drop | Drag a `.swift` file from Explorer onto the device | The window opens that file's first preview |
| W15 | Navigation | Tap a row that pushes a detail screen, then press Esc | Push transition result shown; Esc goes back |
| W16 | DPI | Move the window to a monitor with another scale (e.g. 100 % ↔ 150 %), or change the scale in Settings | The device keeps its physical size proportion and stays sharp (re-rendered at the new DPI); it stays inside the work area |
| W16b | Smaller screen | Drag the window from a large screen to a laptop screen, release, then drag it back; same with Win+Shift+arrow | Once released it fits the small screen with its toolbar; back on the large one it has its size again |
| W17 | Hot reload | Change a `@State` value through the UI (counter, text), then edit a label in the file and save | The preview reloads within a fraction of a second; the counter / text keep their values |
| W18 | Reload reset | Change the initial value of that `@State` in the file and save | That property is reset to its new initial value; other state is kept |
| W19 | Broken save | Save the file with a syntax error (delete a `}`) | The last good render stays, with a banner saying the preview is stale; fixing the file removes the banner |
| W20 | Agents | With the window open, run two MCP clients (`swiftpeek mcp`, e.g. two Inspector CLI calls or Claude Code + Inspector): `open_preview`, `tap`, `screenshot` | Both drive the same window; the window shows the agents' actions; generations increase for both |
| W21 | Idle | Leave the window alone for 30 s (mouse away) | 0 % CPU in Task Manager / `Get-Process` |
| W22 | Quit | `swiftpeek quit` | Every window closes; `swiftpeek doctor` reports the app is not running |
| W23 | Windows | `swiftpeek <other file>` (another project), then Ctrl+N in the first window | A second window opens left of the first for the other file, then a third with the first file; titles end with `[s1]`, `[s2]`, `[s3]`; each has its own state, device and appearance (Ctrl+D in one leaves the others) |
| W24 | Windows | Edit and save the other file; then the first file | Only the window(s) of the edited project reload (the others keep their state and do not flicker); both windows of the first file reload together |
| W25 | Windows | Agent: `list_sessions`, `tap {session: "s2"}`, `open_preview {new_session: true}`, `close_session {session: "s3"}` | The sessions match the window titles; the tap happens in window s2; a new window appears, then closes |
| W26 | Windows | Ctrl+W in each window in turn | Each closes its window; closing the last one quits the app |
| W27 | VS Code | Install `target/dist/swiftpeek-vscode-<version>.vsix`, open a `.swift` file with a `#Preview`, click the phone button of the editor | The floating window opens beside the editor; diagnostics appear in the Problems panel at the right lines, and change on save |
| W28 | VS Code | **SwiftPeek: Connect an Agent** → Cursor; then agent mode → tools | The dialog shows the diff and writes only after "Add"; the SwiftPeek server is listed and its tools run |
