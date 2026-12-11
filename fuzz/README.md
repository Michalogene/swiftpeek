# Fuzzing the Swift front-end

Two fuzzers check the same invariants (`swiftpeek_syntax::check`): parsing and lowering never
panic, every AST span and diagnostic range is valid, the AST prints, and an edited document
equals a fresh parse of the same text.

## Stable: `cargo xtask fuzz` (no extra tools)

Mutation fuzzer seeded with every `fixtures/**/*.swift` file (byte edits, Swift token
dictionary, splices, deep nesting). Reproducible with `--seed`.

```text
cargo build --release -p xtask
target/release/xtask fuzz --seconds 600 --jobs 2      # the Stage 2 gate: 10 min clean
target/release/xtask fuzz --replay target/fuzz-artifacts/failure-*.swift
```

Failures and timeouts (> 10 s for one input) are saved under `target/fuzz-artifacts/`.

## Coverage-guided: `cargo fuzz` (nightly, libFuzzer)

```text
rustup toolchain install nightly
cargo install cargo-fuzz
cd fuzz
cargo +nightly fuzz run parse_lower ../fixtures -- -max_total_time=600 -max_len=65536
```

On Windows, cargo-fuzz needs the MSVC toolchain (AddressSanitizer runtime from Visual Studio).

## Regressions

`regressions/` keeps inputs that once broke an invariant; unit tests in `crates/syntax` replay
them. `incremental-ambiguity-player.swift` showed that tree-sitter's incremental reparse can
pick a different parse than a fresh parse (ADR-0006).
