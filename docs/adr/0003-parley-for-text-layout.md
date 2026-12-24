# ADR-0003 — Lay out text with parley

- Status: accepted (Stage 1 spike)
- Date: 2026-12-10

## Context
`crates/text` needs shaping, bidi and line breaking for the bundled OFL fonts (Inter 4 variable
with `wght` + `opsz`, Source Serif 4, JetBrains Mono, Nunito), with iOS Dynamic Type values
(size, absolute line height, tracking in points) and **no** dependence on system fonts or the
system locale in deterministic mode. Candidates: `parley` and `cosmic-text`.

Versions checked on crates.io on 2026-12-10: `parley 0.14.0` (2026-12-02, Apache-2.0 OR MIT,
HarfRust shaping, fontique font collection) and `cosmic-text 0.19.0` (2026-04-22, MIT OR
Apache-2.0, HarfRust shaping, fontdb font database).

## Method
`spikes/text-parley` and `spikes/text-cosmic` lay out the same workload
(`spikes/common::text_workload`): one screen of text — 30 single-line labels at iOS text styles
(34 pt semibold large title, 22/17/15/13/12 pt…) and three paragraphs wrapped at 370 / 338 pt
(English, a Latin-Ext/Greek/Cyrillic/typography paragraph, a footnote). Fonts are registered
explicitly from memory (Inter 3.019 Regular + SemiBold, static OTF, found locally — not
redistributed); system font discovery is off in both. 200 timed runs after one cold run, release
profile (`lto = "fat"`, `codegen-units = 1`), Windows 11 x86_64, two sessions (the machine was
also running a game, so absolute numbers are noisy; the ratio was stable).

## Results
| | parley 0.14 | cosmic-text 0.19 |
|---|---|---|
| Font registration (2 faces) | 0.3–0.4 ms | 0.2–0.3 ms |
| Full workload, cold | 1.3–3.0 ms | 2.1–2.2 ms |
| Full workload, median | **0.59–0.73 ms** | 1.05–1.12 ms |
| Full workload, p95 | 1.7–1.9 ms | 2.3 ms |
| Glyphs / lines | 973 / 44 | 963 / 44 (no glyphs for collapsed trailing spaces) |
| "Settings" 34 pt semibold width | 140.78 pt | 140.78 pt |
| English paragraph height (22 pt leading) | 154.00 pt (7 lines) | 154.00 pt (7 lines) |
| Repeatable glyph-position hash | yes | yes |
| Release spike binary (incl. `skrifa` + `png` from the shared crate) | 1.98 MB | 1.39 MB |
| Variable-font axes (`wght`, `opsz`) per span | **yes** (`FontVariations`) | no (weight matching only) |
| Tracking / line height | `LetterSpacing` in pt, `LineHeight::Absolute` | `LetterSpacing` in em, `Metrics::line_height` |
| System dependencies with system fonts off | none | `sys-locale` always compiled in (overridable) |
| Ecosystem | Linebender (same `skrifa`/`peniko`/`kurbo` stack as `vello_cpu`) | Pop!_OS / iced |

Both agree to the hundredth of a point on widths and line breaks, so fidelity is not the
differentiator.

## Decision
Use **parley** (`default-features = false, features = ["std"]`: no system font backends) in
`crates/text`, added in Stage 4. Fonts are always registered explicitly; emoji/CJK fallback to
system fonts (ARCHITECTURE §4.6) is an opt-in collection added only outside deterministic mode (built in Stage 23, see ADR-0036).

Reasons: Inter's optical-size axis is how we approximate SF Pro Text vs Display, and only parley
exposes variation axes per span; it is ~1.6× faster on the workload; tracking is in points like
the Dynamic Type table; it shares font and geometry types with the rasterizer chosen in
ADR-0004, so glyph runs go from layout to raster without conversion and without duplicating
`skrifa`.

## Consequences
- + Deterministic: positions are a pure function of fonts + text + style; verified repeatable.
- + Per-span variations let `.fontWeight`, `.fontWidth` (later) and optical sizes map directly.
- − ~0.6 MB larger than cosmic-text in the spike binaries (parley bundles its own segmentation
  data); acceptable within the 15 MB budget (see ADR-0005).
- − parley is pre-1.0 with frequent releases (0.13 → 0.14 in three weeks): pin exactly and
  upgrade deliberately with the golden tests as the safety net.
- Follow-up for Stage 4: measure Inter 4 variable (`opsz` + `wght`) once the font is vendored
  (download requires the user's OK); re-run `spikes/text-parley` with it.
