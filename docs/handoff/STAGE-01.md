# Handoff — Stage 1: Foundations & technical spikes

## Summary
The repository is now a professional skeleton: git, dual license, community files, a Cargo
workspace with every crate of ARCHITECTURE §5 compiling, workspace lints, release profile with a
static CRT, an `xtask`, CI workflows (not yet run: no GitHub repository), the two v0.1 acceptance
fixtures and a 21-screen corpus with `EXPECTED.md` files. The four spikes are settled by
ADR-0002..0005 with measured numbers. `swiftpeek --version` and `swiftpeek parse <file>` work.

## Delivered
- **Repository**: `git init` (branch `main`), first commit with the Stage 0 docs, then this stage.
  `LICENSE-MIT`, `LICENSE-APACHE`, `README.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`
  (adopts Contributor Covenant 2.1 by reference), `SECURITY.md`, `THIRD_PARTY_NOTICES.md`,
  `.gitignore`, `.gitattributes` (LF everywhere: fixtures and snapshots are byte-stable),
  `.editorconfig`, `rust-toolchain.toml` (1.100.0), `rustfmt.toml`, `clippy.toml`, `deny.toml`.
- **Workspace** (`Cargo.toml`): 16 crates under `crates/` + `xtask`; exact-pinned third-party
  versions; workspace lints (`unsafe_code = forbid`, clippy `unwrap_used`/`expect_used`/`panic`/
  `indexing_slicing`/`print_*` warn → denied by `-D warnings`; allowed in tests via
  `clippy.toml`); `crates/shell-win` has its own lint table allowing `unsafe` (with
  `undocumented_unsafe_blocks`). Release profile: fat LTO, 1 CGU, `panic = "unwind"`, stripped;
  `+crt-static` for Windows MSVC in `.cargo/config.toml`.
- **`crates/syntax`**: total `parse()` → `CstSummary` (node counts, `ERROR`/`MISSING`, clean-byte
  ratio, top-level declarations incl. `#Preview("Title")`, diagnostics `syntax.unexpected` /
  `syntax.missing` / `syntax.parser-unavailable` with 1-based line / character columns);
  iterative CST walk (no stack overflow); `parse_tree()` for raw access.
- **`crates/devices`**: iPhone 16 Pro (default) and iPhone SE 3rd gen profiles with confidence
  levels and sources; documented in `docs/devices.md`.
- **`crates/shell-win`**: `windows-sys 0.101.0`, one documented `unsafe` call (`GetDpiForSystem`),
  stubs on non-Windows.
- **`crates/swiftpeek`** (binary): `--version [--verbose]`, `parse <file>`, `parse --sexp <file>`,
  exit codes 0 / 1 (syntax errors) / 2 (usage, I/O).
- **`xtask`**: `parse-report [dir]` (Markdown table) and `size-report <exe> [--budget-mb N]`.
- **CI** (`.github/workflows/ci.yml`): fmt; clippy + tests + parse report on Windows and Ubuntu;
  cargo-deny (advisories, bans, licenses, sources); release size report on Windows (fails > 15 MB).
- **Fixtures**: `fixtures/acceptance/01_two_screen_app` (2 files) and `02_unsupported_apis`;
  `fixtures/corpus/01…21` (counter, login, settings form, profile, `@Observable` todo, weather,
  iOS 18 tabs, grid, chat, onboarding pager, searchable list, alerts/dialogs, cart, agenda,
  music player, legacy `ObservableObject` + `PreviewProvider`, custom components, a half-typed
  file, Swift language features, Charts dashboard, navigation path + item sheet), each with an
  `EXPECTED.md` (look, behaviour, APIs, expected diagnostics); `fixtures/syntax/` with 22
  recent-syntax snippets.
- **Spikes** (`spikes/`, separate workspace): `common`, `text-parley`, `text-cosmic`,
  `raster-tiny-skia`, `raster-vello-cpu`, `size-empty`, `size-baseline` + `spikes/README.md`.
- **Docs**: ADR-0002..0005, `docs/devices.md`, ARCHITECTURE status and §4.1/4.6/4.8 updated,
  CLAUDE.md "Commands" filled in, ROADMAP status + Stage 4 text updated.

## Decisions and ADRs
| ADR | Decision | Key numbers |
|---|---|---|
| 0002 | tree-sitter-swift 0.7.4 on tree-sitter 0.27.2; no fallback parser | 23/24 corpus files and 22/22 syntax snippets clean (the 24th is broken by design); 100.00 % bytes outside `ERROR`; ≈ 1.2 ms per screen (debug) |
| 0003 | parley 0.14.0 (no system fonts) over cosmic-text 0.19.0 | 0.59–0.73 ms vs 1.05–1.12 ms median for a full screen of text; identical widths/line breaks; variation axes only in parley |
| 0004 | vello_cpu 0.5.0, single-threaded, SIMD pinned to `Level::fallback()` | full 1206 × 2622 frame: 7.9 ms median scalar (5.4 SSE2, 4.8 AVX2) vs 25–27 ms tiny-skia 0.12; AVX2 ≠ SSE2 (1 px, Δ1), SSE2 == scalar bit for bit |
| 0005 | Release profile above; size baselines | `swiftpeek.exe` **4.37 MiB**; chosen stack **7.58 MiB**; empty program 0.21 MB; grammar ≈ 4.4 MB of objects; projection 11–13.5 MB ≤ 15 MB |

Other decisions: CLI parsing is hand-written (no `clap`) to stay small; spikes live in a
separate workspace so rejected libraries never reach the product; the `repository` key is not
set in Cargo manifests until the GitHub repository exists.

## Deviations from the plan
- **GitHub**: no repository created, nothing pushed (per the user's instruction). CI workflows
  are written but have **never run**; the action versions (`actions/checkout@v4`,
  `Swatinem/rust-cache@v2`, `EmbarkStudios/cargo-deny-action@v2`) should be checked when the
  repository is created.
- **cargo-deny** was not run locally (not installed; building it is heavy). Licenses were
  checked by hand from `cargo metadata`: all permissive (MIT, Apache-2.0, BSD-2/3,
  Zlib, Unicode-3.0, Unlicense OR MIT) and covered by `deny.toml`.
- **Inter**: the spikes used Inter **3.019** static OTF files found locally (shipped with an
  Android SDK JRE), not Inter 4 variable; nothing was downloaded and no font is in the repo.
- The text spike measures layout only; glyph rasterization through `vello_cpu`'s `text` feature
  is exercised only by `spike-size-baseline` (not benchmarked).
- Timings were taken while the machine was also running a game: absolute numbers are noisy,
  ratios were stable across two sessions.

## Known issues / debt
- Device metrics marked **Estimated** (16 Pro corner radius 62 pt, Dynamic Island 126 × 37 at
  (138, 14), home indicator 134 × 5) must be measured in the iOS Simulator (Stage 11).
- tree-sitter error recovery can describe a gap with an invented token (`count +=` → "Missing
  `!`"); Stage 2 diagnostics should talk about the missing expression.
- `fearless_simd`'s `force_support_fallback` feature must be enabled in `crates/render` (direct
  pinned dependency) for `Level::fallback()` to exist on x86_64.
- `insta` pulls `windows-sys 0.61.2` (dev-only) next to `0.101.0`: duplicate version warning in
  cargo-deny, harmless.
- The spikes are not linted or tested; delete them once Stage 4 has criterion benches.

## Metrics
- Tests: 30 Rust tests (`cargo test --workspace`), including 46 insta snapshots (one per fixture
  file) and 6 CLI end-to-end tests. fmt, clippy `-D warnings` and tests pass on Windows.
- Fixtures: 3 acceptance files, 21 corpus screens (1,958 lines with acceptance), 22 syntax
  snippets.
- Parse: ≈ 29 ms for all 24 screen files (debug), ≈ 1.2 ms each.
- Size: `swiftpeek.exe` 4,581,376 B; `spike-size-baseline` 7,948,800 B; no `vcruntime140.dll`.
- Render: 7.9 ms median per full 3× frame at the deterministic scalar level.

## Pointers for Stage 2 (Swift front-end: syntax, AST, index)
- Start in `crates/syntax/src/lib.rs`: keep `parse()` total; add the typed AST (`Decl`, `Stmt`,
  `Expr`, `Pattern`, `Type`, each with a `Span`) and the lowering from the tree-sitter CST.
  Grammar quirks to handle are listed in ADR-0002 (implicit members as `prefix_expression`,
  return type under the `name` field, `class_declaration` + `declaration_kind`, `diagnostic`
  nodes for `#warning`).
- Use `swiftpeek parse --sexp <file>` to see the CST of any construct; `fixtures/syntax/` and the
  corpus are the snapshot inputs (`crates/syntax/tests/fixtures.rs` already walks them — extend it
  to snapshot the AST).
- Incremental reparse: tree-sitter supports `Tree::edit` + reparse; keep the old tree per file.
- Index: previews come in three shapes in the corpus — `#Preview { }`, `#Preview("Name",
  traits: …) { }` (19, acceptance 01 `DetailView`), `PreviewProvider` with a `Group` (16) — and
  `@Previewable` (syntax/06). Multi-file declarations: acceptance 01 (`TaskItem` used across two
  files). Unsupported imports: acceptance 02 (`UIKit`, `MapKit`) and corpus 20 (`Charts`).
- First fuzz target `parse+lower` (cargo-fuzz needs nightly; keep it in `fuzz/`, outside the
  stable workspace).
- Cap cargo at 4 jobs on the maintainer's machine (`CARGO_BUILD_JOBS=4`).
