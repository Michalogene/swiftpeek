# Stage 1 spikes

Throw-away measurement programs behind ADR-0003 (text layout), ADR-0004 (rasterizer) and
ADR-0005 (binary size). This is a **separate Cargo workspace**, excluded from the product
workspace, so the rejected alternatives never enter `swiftpeek.exe`.

| Crate | Measures |
|---|---|
| `common` | shared workload: text items, the 3× "Settings" display list, glyph outlines via `skrifa`, timing, hashing, PNG output |
| `text-parley`, `text-cosmic` | layout time and determinism of the text workload |
| `raster-tiny-skia`, `raster-vello-cpu` | full-frame render time at 1206 × 2622 px, determinism across SIMD levels |
| `size-empty`, `size-baseline` | release binary size floor and the size of the chosen stack |

Fonts are **not** in the repository. Pass a directory containing `Inter-Regular.otf` and
`Inter-SemiBold.otf` (or `.ttf`):

```text
cd spikes
cargo build --release
target/release/spike-text-parley <font-dir>
target/release/spike-raster-vello-cpu <font-dir> out.png
target/release/spike-size-baseline <font-dir>
```

The spikes are not linted or tested by CI; they are kept for reproducibility of the ADRs and
may be deleted once Stage 4 has real benchmarks (`criterion`) in `crates/text` and
`crates/render`.
