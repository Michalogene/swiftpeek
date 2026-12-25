# Handoff — Stage 23: emoji and CJK text, 0.4.1 ready to release

## Summary
Emoji, Chinese, Japanese and Korean are drawn with the fonts installed with Windows (ADR-0036), the window takes less
memory, the demo and the top of the README are ready for the launch. **Nothing was pushed, tagged or published: each step
waits for the maintainer's explicit OK.**

## Delivered
- **Fallback fonts** (`crates/text`, `crates/shell-win/src/fonts.rs`): the engine asks, the shell maps the files of
  Windows read-only. Never copied, opened only when a character needs them.
- Sequences of emoji, flags as letters, line breaks, forms of Han characters after the locale, whole emoji in editing,
  locales `zh_CN`, `zh_TW`, `ko_KR`, diagnostic `font.missing-glyph`.
- **Memory of the window** (`crates/shell-win/src/window.rs`, ADR-0012 §9): the bitmap given to Windows lives for one update.
- `docs/assets/swiftpeek-demo.gif`: metal frame, "Walk the dog 🐕" typed (14 frames, 228 KB).
- README: "It is not the iOS Simulator" and its limits before the first scroll; "never refuses to preview" is gone.

## Decisions and ADRs
- ADR-0036 (new), ADR-0012 §9 (updated). 0035 is reserved; the next ADR is 0037.

## Deviations from the plan
- With `fixtures/languages/Languages.swift` the window took 51.1 MiB, over its 50. The budget was not raised: the window
  kept its last picture twice, besides the copy of Windows. One of the two is gone.

## Acceptance
| Check | Result |
|---|---|
| Same picture of `Languages.swift` in `render`, MCP without a window, MCP with the window | pixel for pixel at scale 3; nothing on stderr (no "ICU4X data error" in release) |
| Thai, Hindi | boxes and `font.missing-glyph`; Arabic and Hebrew have bundled fonts |
| Real window, press, drag and release by a script | only the pixels of the touch disc change, none stays after |
| fmt, clippy, tests | clean, 1 245 passed, 1 ignored (`struct_lazy_property`, known gap) |
| JS tests with the release executable | 22 of 22 |
| `docs`, `icon`, `symbols` `--check` | up to date |
| `xtask dist`, `xtask vsix`, `winget validate` | pass |
| Fuzz, 600 s, 2 workers, every target | 8 807 inputs, no failure |
| Survey of real code, against 0.4.0 | 528 files: 0 better, 0 worse (modern: 11.5 % grey, 41.7 % clean, as in 0.4.0); 180 files of three other projects: 0 better, 0 worse |

## Metrics (maintainer's machine, 125 %)
| | `01_two_screen_app` | `Languages.swift` | Budget |
|---|---|---|---|
| Executable | 18.50 MiB | the same | 20 |
| First preview frame, median of 5 | 220 ms | 213 ms | 300 |
| RAM of the window, 4 and 5 readings | 41.5 to 46.2 MiB | 44.7 to 48.0 MiB | 50 |
| Idle CPU, 10 s | 0 to 16 ms (one tick of the clock) | 0 ms | 20 ms |

Startup is measured with nothing else running: two measures at once gave medians up to 297 ms.

RAM before the change of the window, the same day, one reading each: 48.8 and 51.1 MiB.

## Not verified
- `cargo deny` is not installed here: CI runs it. No dependency was added.
- Widths of emoji and CJK text were not compared with iOS.
- The manual checklist was not done by hand (real mouse and keyboard, IME, Win+. picker), nor the live acceptance
  session with an agent, which needs `swiftpeek setup claude`, so the maintainer's OK.
- Only this version of Windows 11 was tried; the fonts of another one may give another picture.

## Known issues / debt
- Emoji have Microsoft's drawing and are wider than on iOS; two weights only for CJK.
- `fixtures/fonts` are drawn for the project by a script: they check the fallback, not the look of the real fonts.
- `origin/site/swiftpeek-lens` (landing page of 2026-12-23) was left as it is. `site-draft` is local and must not be pushed.

## Pointers
- To release: date of `[0.4.1]` in `CHANGELOG.md`, then `docs/release.md` §2 and §3. Push, tag, publication and Scoop each
  need their own OK. Until the release is public, the README on `main` names an archive that does not exist yet: keep
  the push and the release close.
- The drafts of the launch posts are not in git: `out/launch/0.4.1-posts.md` on the maintainer's machine.
