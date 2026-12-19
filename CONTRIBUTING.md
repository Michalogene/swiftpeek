# Contributing to SwiftPeek

Thanks for your interest! SwiftPeek is built in stages (see [`docs/ROADMAP.md`](docs/ROADMAP.md));
please open an issue before starting a large change so it fits the current stage.

## Ground rules
1. **Never crash on real SwiftUI code.** Unknown or broken input becomes an `Opaque` value or a
   placeholder plus a structured diagnostic. A panic is a bug — please report it with the input.
2. **Determinism.** The same input produces the same PNG bytes and the same UI-tree JSON: no wall
   clock, no unseeded randomness, no GPU in the engine.
3. **Lightness.** Every new dependency needs a justification (size, license, maintenance).
4. **Platform split.** Engine crates are platform-independent and `#![forbid(unsafe_code)]`;
   only `crates/shell-win` may use `unsafe` and Win32 APIs.
5. **Legal.** No Apple assets (SF fonts, SF Symbols, bezel images). Fonts must be OFL, icons
   MIT/ISC, code dependencies permissive (`cargo deny check`).
6. **Tests come with the code**: unit, snapshot (`insta`), golden images, end-to-end MCP and fuzz
   targets where input is untrusted. Fix root causes; never weaken a test to make it pass.
7. An architectural change needs a new or updated ADR in `docs/adr/` (`NNNN-title.md`).

## Before sending a pull request
```text
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
Snapshot changes: review the `.snap.new` files (or run tests with `INSTA_UPDATE=always` and
review the diff in git) — never accept snapshots blindly.

Changing a tool, view, modifier, module or device also changes generated pages: run
`cargo xtask docs`. Links in Markdown files are checked by `cargo test -p xtask`. JavaScript (the VS
Code extension and the triage script) has no dependency; its tests need only Node:
```text
node --test ".github/scripts/*.test.mjs" "editors/vscode/test/*.test.js"
```

## Good places to start
- [Adding SF Symbols](docs/contributing/symbols.md): no Rust needed.
- [Adding a device](docs/contributing/devices.md): mostly finding trustworthy numbers.
- Adding a corpus screen, below.
- Issues labelled `good first issue` ([how issues are triaged](docs/contributing/triage.md)).

## Adding a corpus screen
Create `fixtures/corpus/NN_name/` with one or more `.swift` files and an `EXPECTED.md` that
describes the look, the behaviour, the APIs exercised and the expected diagnostics. Real-world
screens are very welcome; strip anything proprietary first.

## Commits
[Conventional Commits](https://www.conventionalcommits.org/) (`feat(layout): …`, `fix(syntax): …`).
All repository content is in English.

## License of contributions
Unless you explicitly state otherwise, any contribution you intentionally submit for inclusion
is dual licensed under MIT OR Apache-2.0, without any additional terms or conditions.
