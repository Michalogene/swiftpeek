# SwiftPeek

> **Status: pre-alpha (Stage 1 of the [roadmap](docs/ROADMAP.md)).** Nothing to install yet.

SwiftPeek previews **SwiftUI screens on Windows** — no Mac, no WSL, no cloud, no Swift
toolchain. It is a single portable `swiftpeek.exe` that shows a floating, always-on-top iPhone
window with hot reload, and embeds an **MCP server** so AI agents (Claude Code, Cursor, Codex…)
can take screenshots, read the UI tree, tap, type and navigate.

How: an error-tolerant Swift parser feeds an interpreter for the slice of Swift that UI code
uses, a re-implementation of SwiftUI's runtime and layout protocol, and a deterministic CPU
rasterizer. Anything it does not understand renders as a clean placeholder with a diagnostic —
it never refuses to preview. Read [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

## What works today
```text
swiftpeek --version
swiftpeek parse <file.swift>          # CST summary + syntax diagnostics
swiftpeek parse --sexp <file.swift>   # raw tree-sitter CST
```

## Building
Requires Rust (the version is pinned in `rust-toolchain.toml`) and, on Windows, the MSVC build
tools (tree-sitter compiles a small C parser).
```text
cargo build
cargo test --workspace
cargo xtask parse-report        # parse quality over fixtures/
```

## Project layout
`crates/` (engine crates, platform-independent and `#![forbid(unsafe_code)]`; `shell-win` is
the only Win32 crate), `fixtures/` (acceptance scenarios and a corpus of realistic screens, each
with an `EXPECTED.md`), `spikes/` (Stage 1 measurements behind ADR-0003..0005), `docs/`.

## Contributing
See [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md).
Security issues: [SECURITY.md](SECURITY.md).

## License
Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option. Unless you explicitly state otherwise, any
contribution intentionally submitted for inclusion in SwiftPeek by you, as defined in the
Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
Third-party components: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

SwiftPeek is not affiliated with or endorsed by Apple Inc. Swift, SwiftUI, iPhone and SF Symbols
are trademarks of Apple Inc., used here only to describe compatibility. SwiftPeek ships no Apple
fonts, symbols or device images.
