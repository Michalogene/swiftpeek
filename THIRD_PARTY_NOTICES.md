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

Libraries selected by the Stage 1 spikes and added with the stages that use them:
`parley` (Apache-2.0 OR MIT), `vello_cpu` (Apache-2.0 OR MIT), `png` (MIT OR Apache-2.0) and
their Linebender dependencies (`skrifa`, `peniko`, `kurbo`, `fearless_simd`, all Apache-2.0 OR
MIT) — see ADR-0003 and ADR-0004.

## Development-only
`insta` (Apache-2.0) for snapshot tests.

## Fonts and icons (planned, not yet bundled)
| Asset | License |
|---|---|
| Inter 4 (Rasmus Andersson) | SIL Open Font License 1.1 |
| Source Serif 4 (Adobe) | SIL Open Font License 1.1 |
| JetBrains Mono | SIL Open Font License 1.1 |
| Nunito | SIL Open Font License 1.1 |
| Phosphor Icons | MIT |
| Lucide | ISC |

The full license texts are shipped next to each asset under `assets/` when it is added.
No Apple fonts, SF Symbols or device images are distributed.
