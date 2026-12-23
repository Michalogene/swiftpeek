# SwiftPeek — instructions for Claude Code

SwiftPeek is an open-source (`MIT OR Apache-2.0`) native Windows preview engine for SwiftUI:
a floating always-on-top iPhone window with hot reload plus a built-in MCP server for AI agents.
Read `docs/ARCHITECTURE.md` for the design and `docs/ROADMAP.md` for the stages.

## Languages
- Talk to the user in **French**.
- Everything in the repository (code, comments, docs, commit messages, ADRs, handoffs) is in
  **English** — this is an international open-source project.

## Golden rules
1. **Never crash on real SwiftUI code.** Every pipeline stage is total: unknown or broken input
   becomes an `Opaque` value / placeholder + a structured diagnostic. A panic is a bug.
2. **Determinism.** Same input ⇒ same PNG bytes and same UI-tree JSON. No wall clock, no
   unseeded randomness, no GPU in the engine.
3. **Lightness.** Respect the budgets in ARCHITECTURE §1. Justify every new dependency (size,
   license, maintenance); prefer small crates; no async runtime unless an ADR says so.
4. **Engine crates are platform-independent** and `#![forbid(unsafe_code)]`; only
   `crates/shell-win` may use `unsafe` and Win32 APIs.
5. **Legal.** Never add Apple assets (SF fonts, SF Symbols, bezel images). Fonts must be OFL,
   icons MIT/ISC, code dependencies permissive (checked by `cargo-deny`).
6. **Tests come with the code**: unit, snapshot (`insta`), golden images, e2e MCP, fuzz targets
   where input is untrusted. Fix root causes; never weaken a test to make it pass.
7. An architectural change = a new or updated ADR in `docs/adr/` (`NNNN-title.md`).

## Commands
Cap parallelism on the maintainer's machine: prefix cargo with `CARGO_BUILD_JOBS=4`.
```text
cargo build                                         # debug build of the product workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                              # unit + insta snapshots + CLI e2e
INSTA_UPDATE=always cargo test -p swiftpeek-syntax  # re-bless snapshots, then review the git diff
cargo run -p swiftpeek -- parse <file.swift>        # CST summary (--sexp raw tree, --cst full CST)
cargo run -p swiftpeek -- parse --ast <file.swift>  # typed AST + diagnostics
cargo run -p swiftpeek -- index <path>              # project index: previews, imports, stubs
cargo run -p swiftpeek -- eval <file.swift>         # evaluate the first preview → view tree (--preview N, --script)
cargo run -p swiftpeek -- render <file.swift>       # PNG of the first preview (-o, --device, --dark, --no-chrome, --tree, --layout)
SWIFTPEEK_BLESS=1 INSTA_UPDATE=always cargo test -p swiftpeek-runtime  # re-bless goldens + layout snapshots, then review
cargo xtask parse-report [dir]                      # parse quality table over fixtures/
cargo xtask symbols [--check]                       # recompile SF Symbol equivalents (crates/symbols/mapping.txt)
cargo xtask docs [--check]                          # regenerate docs/tools.md and docs/compatibility.md (after a tool / view / modifier / device / symbol change)
cargo xtask site                                    # docs site in target/site (links are checked by cargo test -p xtask)
cargo xtask vsix                                    # VS Code extension package in target/dist
cargo xtask icon [--check]                          # PNG icons of the extension and the plugin, from assets/icon/swiftpeek.svg
node --test ".github/scripts/*.test.mjs" "editors/vscode/test/*.test.js"  # JS tests (SWIFTPEEK_EXE=<exe> adds the end-to-end ones)
cargo xtask conformance prepare|compare <ref.json>  # differential conformance (run: macOS only, conformance/README.md)
cargo xtask real-code [--exe <exe>] [--out <json>]   # survey of pinned open-source projects (docs/real-code.md; network once, minutes)
cargo build --profile survey -p swiftpeek           # fast build without LTO for that survey → target/survey/swiftpeek.exe
cargo build --release -p swiftpeek                  # release (LTO); only when measuring
cargo xtask size-report target/release/swiftpeek.exe --budget-mb 20
target/release/xtask bench-project --budget           # large-project timings (build xtask in release first)
```
Spikes (`spikes/`, separate workspace, not in CI): see `spikes/README.md`.
Fuzzing (Stage 2): `cargo build --release -p xtask` then `target/release/xtask fuzz --seconds 600
--jobs 2 --target parse|eval|render|setup|assets|project|all` (stable); coverage-guided `cargo +nightly fuzz run parse_lower|eval` in `fuzz/` (see
`fuzz/README.md`). Golden images: `fixtures/goldens/` (pixel-exact; failures write the actual image
to `target/golden-failures/`).

## Stage protocol

### At the start of a stage
1. Read `docs/ROADMAP.md` (the stage section), the latest `docs/handoff/STAGE-NN.md`, and the
   relevant parts of `docs/ARCHITECTURE.md` and `docs/adr/`.
2. Stay within the stage scope. If something must move to another stage, note it in the handoff.

### At the end of a stage (mandatory, in this order)
1. `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and
   `cargo test --workspace` pass (plus any stage-specific gate in its "Done when").
2. Write `docs/handoff/STAGE-NN.md` with: summary, what was delivered, decisions and ADRs,
   deviations from the plan, known issues / debt, metrics (tests, size, timings), and precise
   pointers for the next stage.
3. Update the status table in `docs/ROADMAP.md` (and the stage text if the plan changed).
4. Commit on the local repository with a Conventional Commit message
   (e.g. `feat(stage-3): interpreter core`). Never push or publish without the user's explicit OK.
5. Finish your final message to the user (in French) with a short report and the continuation
   prompt, in a fenced block, following this template:

```text
Continue le projet SwiftPeek : exécute l'Étape <N> — <titre> décrite dans docs/ROADMAP.md.
Avant de coder, lis CLAUDE.md, la section Étape <N> de docs/ROADMAP.md, docs/handoff/STAGE-<N-1>.md
et les parties utiles de docs/ARCHITECTURE.md et docs/adr/.
Respecte le périmètre et le "Done when" de l'étape, avec tests automatisés, puis applique le
protocole de fin d'étape de CLAUDE.md (handoff, roadmap, commit, prompt de l'étape suivante).
Points d'attention : <2 à 5 points concrets tirés du handoff>
```

If a stage is too large for one conversation, split it (`4a`, `4b`…): finish a coherent,
tested part, follow the end-of-stage protocol for that part, and give the prompt for the rest.

## Environment (detected in Stage 0)
Windows 11, Rust 1.100 stable (`x86_64-pc-windows-msvc`), Visual Studio 2022 Build Tools (MSVC),
Git 2.54, GitHub CLI, Node.js, Python 3.12. No Swift toolchain (none is needed).
