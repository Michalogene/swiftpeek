# Agent configuration samples

Seeds for the `setup` fuzz target (`cargo xtask fuzz --target setup`, `cargo fuzz run
setup_plan`): realistic Claude Code / Cursor JSON and Codex TOML files, with CRLF line endings,
a BOM, tabs, comments, multi-line strings and an existing `swiftpeek` entry. `.json` files are
planned as JSON, `.toml` files as TOML (mutated inputs are tried in both formats).
