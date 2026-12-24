# Handoff — Stage 22: a device frame of real metal

## Summary
Asked for by the maintainer after trying 0.4.1, before the public launch: a device frame that looks like an object on the
desk. **Reviewed and approved on 2026-12-24. Nothing was pushed, tagged or published.**

## Delivered
- **Device frame** (`crates/runtime/src/chassis.rs`, new; `bezel.rs`; ADR-0012 §4): the body is shaded pixel by pixel from its
  distance to the outline. Titanium that reflects five soft lights, brushed grain, polished edge, joint before the glass,
  buttons in their slots, antenna lines, a shadow in three layers. Public dimensions only, no Apple artwork.
- **`Bezel`** keeps the shadow in one byte per pixel: the window takes 1.7 MiB less than with the first version of this frame.
- **Rasterizer** (`complete_edges`): at a scale such as 125 % the last column and row of a picture were mixed with the
  background, a light line against the frame. They now repeat the ones before them.
- README: emoji, Chinese, Japanese and Korean added to the limits; ARCHITECTURE §4.6 no longer says they work.

## Decisions and ADRs
- ADR-0012 §4 updated. The next ADR is 0036 (0035 is reserved).

## Deviations from the plan
- The rasterizer fix changes pictures at scales where the side of the screen is not a whole number of pixels. No golden
  or snapshot other than the five of `fixtures/goldens/bezel/` changed.

## Acceptance
| Check | Result |
|---|---|
| fmt, clippy, tests | clean; JS tests 22 of 22 with the release executable |
| Goldens | the five of `fixtures/goldens/bezel/`, reviewed by eye |
| Real window (2560×1440, 125 %) | seen on a light and a dark backdrop |

## Metrics (maintainer's machine, 125 %)
| | 0.4.0 | 0.4.1 now | Budget |
|---|---|---|---|
| Executable | 18.34 MiB | 18.42 MiB | 20 |
| First preview frame, median of 5 | 205 ms (Stage 20b) | 189 ms | 300 |
| RAM of the window | 46.6 to 47.5 MiB (measured again) | 47.6 to 48.2 MiB | 50 |
| Idle CPU | 0 ms in 10 s | 0 ms in 10 s | 20 ms in 10 s |

Stage 21 reported 44.1 MiB; the 0.4.0 executable measured the same day gave more than in its own stage, so
compare only figures of one session. The picture of the window exists three times (ours, the bitmap given to Windows,
and a copy that Windows keeps), 9 MiB at 125 % and more on a denser monitor: the first place to look for memory.

## Known issues / debt
- **Emoji, Chinese, Japanese and Korean are drawn as a "no glyph" box, without a diagnostic.** Known since Stage 5, never told to
  users until now. Code written by agents is full of emoji: worth fixing before or soon after the launch.
- `docs/assets/swiftpeek-demo.gif` shows an older frame.
- Fuzzing, the survey and conformance were not run again. `cargo deny` is not installed here: CI runs it.

## Pointers
- To release: date of `[0.4.1]` in `CHANGELOG.md`, then `docs/release.md` §2.
