# ADR-0019 — The recorded stack rule for horizontal scroll views, and SF Symbol metrics

- Status: accepted (Stage 12c)
- Date: 2026-12-16

## Context
Stage 12a fitted the lazy-container rules to one reference (L25) and added fixtures
`L31`–`L35` to test them; Stage 12b added SF Symbol metrics to the conformance harness. Neither
could be recorded then: GitHub could not provide a `macos-15` arm64 runner five times in a row.
Stage 12c recorded both on `macos-15-intel` (same iOS 18.6 Simulator and Xcode 16.4; the 38
previews recorded before on arm64 came out byte-identical), so the hypotheses can be checked
and the 1.1× square model of symbols replaced.

## Decisions

### 1. A horizontal scroll view is served first in its vertical stack
The recording contradicts both L31 hypotheses of Stage 12a:
- "Scroll first", "Single scroll", L25: a carousel (a horizontal `ScrollView` whose
  `LazyHGrid` fills any height) gets exactly a third of a three-child stack wherever it sits —
  before texts and lazy grids whose height is fixed;
- "Ties": two carousels and a text: a third each;
- "Color and scroll": half each with a greedy `Color` (SwiftPeek gave the whole height to the
  scroll view, served in the finite tier before the `Color`).

SwiftUI's flexibility probe evidently ranks such a scroll view below the inflexible views. In
`Engine::stack`, a horizontal-only scroll view in a vertical stack (seen through padding,
backgrounds, overlays and offsets) now forms a tier served before every other child of its
priority, and its share is computed over the whole priority group (`remaining / peers`, less
only the minimums of lower priorities), not over its tier. The last-first tie order of 12a
explained L25 only through this effect: ties keep their source order again (no reference
depends on it).

Rejected: making the scroll view infinitely flexible (it would then take what the texts leave,
not a third), and giving it a negative flexibility in the probe (it would stay in the finite
tier, which is offered the `Color`'s space too, so it would still take the whole height).

### 2. Lazy stacks are a whole number of points long
A `LazyVStack` holding one 20.33 pt text is 21 pt high, a `LazyHStack` holding a 32.67 pt text
33 pt wide, on both devices; the content stays at the start. A lazy stack's length along its
axis is rounded up to whole points. Whether rows are rounded one by one is not pinned (one-row
fixtures).

### 3. SF Symbols are sized from the recorded metrics, as numbers
`cargo xtask symbols` derives `crates/symbols/data/metrics.txt` from the symbol table of
`fixtures/conformance/iphone-16-pro.json` (35 KB of text: no artwork, no Apple file):
- `s <name> <width> <height> <baseline>` — SwiftUI's fitted size of `Image(systemName:)` at the
  regular weight and medium scale, and the `UIImage` baseline offset, in 1/10000 of the point
  size, for the 1 014 mapped names iOS knows (296 derived names such as `airplane.fill` do not
  exist in iOS);
- `v <weight> <scale> <wf> <hf>` — the mean size factor of each of the 15 weight × scale
  configurations over the 10 names measured in all of them (the spread is ±3 %).

`swiftpeek_symbols::metrics` / `factor` read it (a corrupt table reads as empty);
`build::symbol_size` gives a symbol `metrics × point size × factor` (weights between the
measured ones are interpolated), rounded **up** to the pixel (L26 and `TouchTargets` match on
both devices only with the ceiling). A weight or scale grows a symbol about its centre: the
baseline moves by half of the height change (true within a point over the variants). Names
that were not measured keep the 1.1× square. Bars keep their 1.3 multiplier of the medium size.
`--check` fails when the table is stale against the committed reference.

Drawing: the frame has the SF proportions while a Phosphor / Lucide glyph is drawn in a square
it fills along its dominant dimension, so the glyph box is the frame's longer side, centred.
Tab bar icons sit in a box of one height (the former square) so titles line up.

## Consequences
- Conformance with the new references: iPhone 16 Pro exact 163, text 122, drift 0, accepted
  14; iPhone SE exact 186, text 97, drift 0, accepted 16. The four symbol lines of
  `accepted.txt` are gone; one Inter-width line (`L32` divider) is added.
- Symbol frames, lint touch-target findings and goldens of screens with symbols change.
- The conformance workflow takes a `runner` input (`macos-15` by default, `macos-15-intel`).
