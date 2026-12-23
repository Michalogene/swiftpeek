# Third-party notices

SwiftPeek is licensed under `MIT OR Apache-2.0`. It depends on the third-party components below.
The authoritative list of Rust crates and their licenses is produced by `cargo deny check
licenses` (allowed licenses: see `deny.toml`); this file lists the components that matter for
redistribution of the binary and any bundled assets.

## Code linked into `swiftpeek.exe` (Stage 1)
| Component | License | Use |
|---|---|---|
| [tree-sitter](https://github.com/tree-sitter/tree-sitter) (runtime, Rust binding) | MIT | incremental parsing |
| [tree-sitter-swift](https://github.com/alex-pinkus/tree-sitter-swift) (grammar) | MIT | Swift grammar |
| [windows-sys](https://github.com/microsoft/windows-rs) | MIT OR Apache-2.0 | Win32 bindings (`shell-win`) |

## Code linked into `swiftpeek.exe` (Stage 4)
| Component | License | Use |
|---|---|---|
| [parley](https://github.com/linebender/parley) 0.14 | Apache-2.0 OR MIT | text layout (ADR-0003) |
| [vello_cpu](https://github.com/linebender/vello) 0.5 | Apache-2.0 OR MIT | CPU rasterizer (ADR-0004) |
| [fearless_simd](https://github.com/linebender/fearless_simd) 1.3 | Apache-2.0 OR MIT | SIMD abstraction, pinned to the scalar level |
| [png](https://github.com/image-rs/image-png) 0.18 | MIT OR Apache-2.0 | PNG encoding / decoding |
| [zune-jpeg](https://github.com/etemesi254/zune-image) 0.5 (and `zune-core` 0.5) | MIT OR Apache-2.0 OR Zlib | JPEG decoding of image assets, scalar paths only (Stage 14b, ADR-0026) |
| [qrcodegen](https://github.com/nayuki/QR-Code-generator) 1.8 | MIT | QR codes of `CIFilter` (Stage 20a, ADR-0034) |

Their transitive dependencies (Linebender `skrifa`, `read-fonts`, `peniko`, `kurbo`, `color`,
`harfrust`, ICU4X segmentation data, `fdeflate`, `miniz_oxide`, `crc32fast`…) are permissive
(MIT, Apache-2.0, Zlib, Unicode-3.0); `cargo deny check licenses` is the authority. Since
Stage 14a `read-fonts` (project fonts) and `fdeflate` (PDF streams) are also direct
dependencies, with the same versions (ADR-0025).

## Development-only
`insta` (Apache-2.0) for snapshot tests; `kurbo` (Apache-2.0 OR MIT, already linked through
`vello_cpu`) in the `xtask` symbol compiler; `miniz_oxide` (MIT OR Zlib OR Apache-2.0) and
`crc32fast` (MIT OR Apache-2.0), already in the tree, for the release zip of `xtask dist`.

## Release archive
The `swiftpeek-<version>-<target>.zip` built by `cargo xtask dist` ships this file, both
SwiftPeek licenses and the font and icon licenses (`licenses/Inter-OFL.txt`,
`licenses/Noto-OFL.txt`, `licenses/Phosphor-LICENSE.txt`, `licenses/Lucide-LICENSE.txt`) next to `swiftpeek.exe`.

## Bundled fonts
| Asset | License | Where |
|---|---|---|
| Inter 4.1 variable (`InterVariable.ttf`, Rasmus Andersson, from github.com/rsms/inter tag v4.1) | SIL Open Font License 1.1 | `assets/fonts/inter/` (license text in `LICENSE.txt`), embedded in `swiftpeek.exe` |
| Noto Sans Arabic and Noto Sans Hebrew (subsets; The Noto Project Authors, from github.com/google/fonts) | SIL Open Font License 1.1 | `assets/fonts/noto/` (license text in `LICENSE.txt`, how they were reduced in `README.md`), embedded in `swiftpeek.exe` |

## Bundled icons (Stage 5)
Only the SVG files used by `crates/symbols/mapping.txt` are vendored; `cargo xtask symbols`
compiles them into `crates/symbols/data/symbols.bin`, embedded in `swiftpeek.exe`.

| Asset | License | Where |
|---|---|---|
| Phosphor Icons 2.1.1 (`@phosphor-icons/core`, regular / bold / fill weights) | MIT | `assets/symbols/phosphor/` (license text in `LICENSE`) |
| Lucide 1.91.0 (`lucide-static`) | ISC | `assets/symbols/lucide/` (license text in `LICENSE`) |

## Fonts (planned, not yet bundled)
| Asset | License |
|---|---|
| Source Serif 4 (Adobe) | SIL Open Font License 1.1 |
| JetBrains Mono | SIL Open Font License 1.1 |
| Nunito | SIL Open Font License 1.1 |

The full license texts are shipped next to each asset under `assets/` when it is added.
No Apple fonts, SF Symbols or device images are distributed.
