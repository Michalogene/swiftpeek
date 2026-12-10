# ADR-0005 — Release binary size baseline and build profile

- Status: accepted (Stage 1 spike)
- Date: 2026-12-10

## Context
ARCHITECTURE §1 sets a budget of **≤ 15 MB** for the single portable `swiftpeek.exe`, with no
runtime dependencies (static CRT). Stage 1 must record a baseline with the libraries chosen in
ADR-0002..0004 so later stages can see what they spend.

## Build profile (both workspaces)
```toml
[profile.release]
lto = "fat"
codegen-units = 1
opt-level = 3
panic = "unwind"      # catch_unwind at the engine-actor boundary (ARCHITECTURE §4.3)
strip = "symbols"
debug = false
```
plus `-C target-feature=+crt-static` for `cfg(all(windows, target_env = "msvc"))` in
`.cargo/config.toml`. Verified: neither binary below imports `vcruntime140.dll` or any
`api-ms-win-crt-*` DLL; the only imports are `kernel32.dll`, `ntdll.dll`,
`api-ms-win-core-synch-l1-2-0.dll` and `dbghelp.dll` (Rust std backtraces), all part of Windows.

`opt-level = "s"`/`"z"` was not adopted: the renderer and the interpreter are the hot paths of
the save-to-pixels budget; revisit only if the size budget gets tight.

## Measurements (Windows 11, x86_64-pc-windows-msvc, Rust 1.100.0, 2026-12-10)
| Binary | Size | Content |
|---|---:|---|
| `spike-size-empty` | 0.21 MB (211,968 B) | `println!` only: std + static CRT floor |
| **`swiftpeek.exe` (Stage 1)** | **4.37 MiB (4,581,376 B)** | CLI + `tree-sitter` + `tree-sitter-swift` + skeleton crates |
| `spike-raster-tiny-skia` | 1.14 MB | tiny-skia + skrifa + png |
| `spike-raster-vello-cpu` | 1.92 MB | vello_cpu (all SIMD levels) + skrifa + png |
| `spike-text-cosmic` | 1.39 MB | cosmic-text + skrifa + png |
| `spike-text-parley` | 1.98 MB | parley + skrifa + png |
| **`spike-size-baseline`** | **7.58 MiB (7,948,800 B)** | the chosen stack wired together: tree-sitter-swift parse → parley layout → vello_cpu raster (`text` feature, scalar level) → png encode |

Where the bytes go: the `tree-sitter-swift` grammar dominates — its generated `parser.c` is
23 MB of C (11,522 parse states, 567 symbols; the large-state table alone is
2,332 × 567 × 2 B ≈ 2.6 MB) and compiles to a 4.4 MB static library. The text + raster stack adds
≈ 3.2 MB on top of `swiftpeek.exe`.

## Projection against the 15 MB budget
| Item | Estimate |
|---|---:|
| Baseline stack (measured) | 7.6 MB |
| Bundled fonts: Inter 4 variable + Source Serif 4 + JetBrains Mono + Nunito, subset to Latin/Latin-Ext/Greek/Cyrillic and compressed | 1.5–2.5 MB |
| Symbol glyph paths (~400, compiled) | 0.2–0.4 MB |
| Interpreter, runtime, layout, MCP, shell code + `serde_json` | 2–3 MB |
| **Total** | **≈ 11–13.5 MB** |

## Decision
Keep the profile above; record **4.37 MiB** for `swiftpeek.exe` and **7.58 MiB** for the chosen
stack as the Stage 1 baselines. CI runs `cargo xtask size-report target/release/swiftpeek.exe
--budget-mb 15` on Windows and fails above the budget.

## Consequences
- + Static, dependency-free executable confirmed.
- − The margin is real but not large (≈ 1.5–4 MB). If it shrinks: subset fonts harder, compress
  embedded fonts (decode lazily), drop vello_cpu SIMD kernels we never use (we pin the scalar
  level — check whether `fearless_simd` can be built without them), and as a last resort move the
  Swift grammar tables to a compressed blob decoded at startup.
- Every stage reports the size of `swiftpeek.exe` in its handoff.
