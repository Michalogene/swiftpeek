## What and why

<!-- What does this change, and which roadmap stage or issue does it belong to? -->

## Checklist
- [ ] `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and
      `cargo test --workspace` pass
- [ ] Tests come with the change (unit, snapshot, golden, MCP e2e or fuzz, as relevant); no test
      was weakened
- [ ] Snapshot / golden changes were reviewed image by image
- [ ] Generated pages are up to date (`cargo xtask docs`, `cargo xtask symbols`)
- [ ] No Apple assets; new dependencies are justified (size, license, maintenance)
- [ ] An ADR is added or updated for an architectural change
