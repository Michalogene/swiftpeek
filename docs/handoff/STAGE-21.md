# Handoff — Stage 21: 0.4.1, the look of the window

## Summary
Four changes to the Windows window before a demo video, and nothing else: names of the toolbar buttons and a
confirmation of copies, a touch disc under the cursor, a window that fits the monitor it is moved to, and a
realistic device frame. The SwiftUI engine is untouched. **No tag was created, nothing was pushed or published.**

## Delivered
- **Device frame** (`crates/runtime/src/bezel.rs`, ADR-0012 §4): titanium band made of gradients and strokes, side
  buttons, antenna lines, thinner black border, camera in the island or notch, a shadow in two layers that fades
  before the edge of the image (it was cut before). Public dimensions only, no Apple artwork.
- **`Bezel`**: the frame is drawn once per device and scale, and reused for each picture of the window.
- **Labels and messages** (`crates/shell-win/src/hud.rs`, ADR-0012 §9): name and shortcut of the button under the
  mouse, "Screenshot copied" or the reason of a failure for 1.6 s, also with Ctrl+C.
- **Touch disc**: shown while the button is held on the screen, clipped to the screen, never in screenshots.
- **Fit to the monitor** (`fitted_zoom`, `Ui::monitor_check`): when a drag ends, or on a move without a drag or a
  change of display; the zoom the person chose comes back on a monitor where it fits.
- A press interrupted by another window now ends (it stayed held before; the disc would have stayed on screen).
- Version 0.4.1 in the workspace, the extension, the plugin, the README and the changelog ("unreleased").

## Decisions and ADRs
- ADR-0012 §4 and §8 updated, §9 added. The next ADR is still 0035.
- Labels are drawn by us instead of the Win32 tooltip control: same look as the toolbar, no new dependency.
- `chrome.rs` changed without changing a pixel: the island and notch are now one function, used by the frame too.

## Deviations from the plan
- None in scope. Restoring the size on the way back to a larger monitor was not asked for in words; without it a
  window would stay small after one visit to the laptop.

## Acceptance
| Check | Result |
|---|---|
| fmt, clippy, tests | clean, 1 223 passed (4 new); JS tests 22 of 22 with the release executable |
| Goldens | the five of `fixtures/goldens/bezel/` changed, reviewed by eye; no other golden or snapshot |
| Real window, two monitors (2560×1440 and 1920×1080, both 125 %) | driven by a script: frame, label of the camera button, disc during a drag, after release and after a lost capture, "clipboard is busy" message and its end, size on the small monitor and back, by a move and by a simulated drag |

## Metrics (maintainer's machine, same session)
| | 0.4.0 | 0.4.1 | Budget |
|---|---|---|---|
| Executable | 18.34 MiB | 18.40 MiB | 20 |
| First preview frame, median of 5 | 205 ms | 151 ms | 300 |
| RAM of the window | 46.1 MiB | 44.1 MiB | 50 |
| Idle CPU | 0 ms in 10 s | 0 ms in 5 × 8 s | 20 ms in 10 s |
| Device frame in each picture, 100 % | 31 ms | 2 ms | |

- The two startup series ran one after the other: the difference is partly noise. Drawing the frame itself takes
  longer than before (41 ms instead of 31), once.
- One `budgets` run of 0.4.1 reported 31 ms of idle CPU, over its limit. The mouse was in use on that machine during
  the run. Five more samples, with the mouse checked to be away from the window, gave 0 ms.

## Known issues / debt
- Not seen on the real window: the successful copy (the test would have replaced the maintainer's clipboard; its label
  was checked as a picture), two monitors with different scales, a real drag by hand.
- Fuzzing, the survey and conformance were not run again: the engine did not change.
- Rows W12, W20 and W28 of `docs/manual-checklist.md` are still to be replayed; W4b, W9b and W16b are new. Neither VS
  Code nor Cursor is installed on the maintainer's machine; Antigravity IDE, built on VS Code, is.

## Pointers
- To release: date of `[0.4.1]` in `CHANGELOG.md`, then `docs/release.md` §2. The README already names the 0.4.1 zip:
  push it with the tag, not before.
- `docs/assets/swiftpeek-demo.gif` does not show the window's new frame.
