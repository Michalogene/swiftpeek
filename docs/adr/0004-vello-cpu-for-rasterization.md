# ADR-0004 — Rasterize with vello_cpu at a pinned scalar SIMD level

- Status: accepted (Stage 1 spike)
- Date: 2026-12-10

## Context
`crates/render` turns the display list into pixels on the CPU (no GPU, for determinism). Target
from ARCHITECTURE §4.8: < 10 ms for a full frame of the default device at native scale
(iPhone 16 Pro, 1206 × 2622 px), and identical PNG bytes for identical input on every machine
(ARCHITECTURE §1, golden tests on Windows and Linux). Candidates: `tiny-skia` and `vello_cpu`.

Versions checked on crates.io on 2026-12-10: `tiny-skia 0.12.0` (2026-02-02, BSD-3-Clause) and
`vello_cpu 0.5.0` (2026-12-07, Apache-2.0 OR MIT; previous release 0.4.0 on 2026-11-11).

## Method
`spikes/common::settings_scene` builds one library-neutral display list of a realistic iOS
"Settings" screen at 3×: grouped background, status bar, Dynamic Island, large title, search
field, a profile card with a 6-layer soft shadow and a gradient avatar, 16 grouped rows (icon
squircles, labels, chevron strokes, separators, a switch), three wrapped footnote paragraphs and a
tab bar — **131 commands, 12,315 path segments, 781 glyph outlines** (Inter, extracted with
`skrifa`). Text is drawn as glyph outlines in both libraries so the comparison is fair.
`spikes/raster-tiny-skia` and `spikes/raster-vello-cpu` render it 30 times after a cold frame,
single-threaded, release profile, Windows 11 x86_64 with AVX2 (machine also running a game:
numbers are noisy, two sessions reported).

## Results
| | tiny-skia 0.12 | vello_cpu 0.5 — AVX2 (detected) | vello_cpu — SSE2 (baseline) | vello_cpu — scalar (fallback) |
|---|---|---|---|---|
| Build paths + render, median | 24.4 / 28.7 ms | 5.6 / 7.1 ms | 5.9 / 8.2 ms | 9.0 ms |
| Render only, median | 25.3 / 27.1 ms | 4.8 / 7.0 ms | 5.4 / 6.5 ms | **7.9 ms** |
| Render only, p95 | 27.8 / 36.3 ms | 6.2 / 10.7 ms | 6.7 / 10.1 ms | 9.4 ms |
| Repeatable on the same machine | yes | yes | yes | yes |
| Pixels identical to the scalar level | n/a | **no** (1 pixel, Δ = 1) | **yes, bit for bit** | — |
| Spike binary (incl. `skrifa` + `png`) | 1.14 MB | 1.92 MB (all levels compiled in) | | |

Visual comparison of the two libraries' frames: 2.08 % of pixels differ, mean channel
difference 0.19 / 255, maximum 89 on a few antialiased glyph edges — the frames look the same
(checked side by side at full size on the top of the screen).

Capabilities that matter for later stages:

| | tiny-skia | vello_cpu |
|---|---|---|
| Fills, strokes, linear/radial/sweep gradients, clips | yes | yes |
| Opacity / blend layers | via extra pixmaps | built-in layers (`push_opacity_layer`, `push_blend_layer`, masks) |
| Blurred shadows | no (manual box blur) | `fill_blurred_rounded_rect` + filter effects (blur for materials) |
| Glyph rendering | outlines only (bring your own cache) | glyph runs from `skrifa`/`peniko` fonts with hinting cache (`text` feature) |
| Maintenance | stable, slow-moving | active Linebender project, pre-1.0, monthly releases |

## Decision
Use **vello_cpu** in `crates/render` (added in Stage 4), single-threaded, with the SIMD level
**pinned to `Level::fallback()`** (scalar) for every frame whose pixels can be observed by a test
or an agent (PNG, MCP screenshots, goldens). This requires enabling `fearless_simd`'s
`force_support_fallback` feature through a direct, pinned dependency.

Reasons: tiny-skia misses the < 10 ms budget by 2.5× on a realistic 3× frame, while vello_cpu
meets it even on the scalar path; vello_cpu has the layers, blurred shadows and filters that
materials and shadows need; and it shares fonts/geometry types with parley (ADR-0003). The
measured SIMD divergence (AVX2 ≠ SSE2 = scalar) shows that letting the library pick the level at
runtime would break cross-machine determinism; the scalar level is the only one that exists on
every architecture (x86_64 and aarch64 Windows), so it is the deterministic reference.

## Consequences
- + 7.9 ms median per full 3× frame on the deterministic path; frames are rendered only when
  something changes, so idle CPU stays at 0.
- + Golden images can be compared byte-for-byte on Windows and Linux x86_64 runners.
- − ~25–40 % slower than the detected SIMD level. If the window ever needs it, the interactive
  window may render with the detected level (frames never exposed to agents or tests), but v0.1
  keeps one path for simplicity.
- − Pre-1.0 API churn (0.4 → 0.5 in four weeks): pin exactly, wrap behind `crates/render`'s own
  display-list API, upgrade deliberately with goldens as the safety net.
- − ~0.8 MB larger than tiny-skia in the spike binaries (several SIMD kernels are compiled in).
- To verify on CI (Stage 4): the scalar level produces identical bytes on Windows and Linux; and
  on an aarch64 runner when one is added.
