# Fuzzing the Swift front-end, the interpreter, the renderer, `setup` and project resources

Two fuzzers check the same invariants:
- **parse** (`swiftpeek_syntax::check`): parsing and lowering never panic, every AST span and
  diagnostic range is valid, the AST prints, and an edited document equals a fresh parse of the
  same text;
- **eval** (`swiftpeek_interp::check`): evaluating the input as a script and through each of
  its previews (small limits: 200 000 steps per entry point) never panics, stays within its
  step budget, reports only `runtime.*` diagnostics with ranges inside the file, and gives the
  same result twice;
- **render** (`swiftpeek_runtime::check`, stable fuzzer only): view tree, layout, paint and
  raster stay finite and deterministic, taps never panic;
- **setup** (`swiftpeek_agentconf::check`): planning the `swiftpeek` MCP entry in any Claude
  Code / Cursor JSON or Codex TOML text never panics; a planned write is idempotent, reads back
  as exactly the entry and leaves the rest of a JSON document's value untouched. Seeds:
  `fixtures/setup/`.
- **assets** (`swiftpeek_runtime::check::check_assets`, stable fuzzer only): an SVG, PDF or
  PNG image, an image set or color set `Contents.json`, or a font file is written into a
  one-catalog project (`target/fuzz-work/`), scanned and rendered in light and dark: no panic,
  finite frames, the same pixels twice. Seeds: `fixtures/projects/`.

## Stable: `cargo xtask fuzz` (no extra tools)

Mutation fuzzer seeded with every `fixtures/**/*.swift` file (byte edits, Swift token
dictionary, splices, deep nesting). Reproducible with `--seed`.

```text
cargo build --release -p xtask
target/release/xtask fuzz --seconds 600 --jobs 2 --target parse   # the Stage 2 gate
target/release/xtask fuzz --seconds 600 --jobs 2 --target eval    # the Stage 3 gate
target/release/xtask fuzz --seconds 600 --jobs 2 --target render  # the Stage 4 gate (layout, paint, raster)
target/release/xtask fuzz --seconds 600 --jobs 2 --target setup   # the Stage 9 gate (agent configuration files)
target/release/xtask fuzz --seconds 600 --jobs 2 --target assets  # the Stage 14a gate (asset catalogs, SVG / PDF, fonts)
target/release/xtask fuzz --seconds 600 --jobs 2                  # all of them (default `all`)
target/release/xtask fuzz --replay target/fuzz-artifacts/failure-*.swift   # .json / .toml: setup; .svg / .pdf / .png / .ttf / .*set.json: assets
```

Failures and timeouts (> 10 s for one input) are saved under `target/fuzz-artifacts/`.

## Coverage-guided: `cargo fuzz` (nightly, libFuzzer)

```text
rustup toolchain install nightly
cargo install cargo-fuzz
cd fuzz
cargo +nightly fuzz run parse_lower ../fixtures -- -max_total_time=600 -max_len=65536
cargo +nightly fuzz run eval ../fixtures -- -max_total_time=600 -max_len=65536 -timeout=10
cargo +nightly fuzz run setup_plan ../fixtures/setup -- -max_total_time=600
```

On Windows, cargo-fuzz needs the MSVC toolchain (AddressSanitizer runtime from Visual Studio).

## Regressions

`regressions/` keeps inputs that once broke an invariant; unit tests in `crates/syntax` replay
them. `incremental-ambiguity-player.swift` showed that tree-sitter's incremental reparse can
pick a different parse than a fresh parse (ADR-0006).
