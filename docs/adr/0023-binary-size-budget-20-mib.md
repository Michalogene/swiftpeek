# ADR-0023 — The binary size budget becomes 20 MiB for v0.3

- Status: accepted (after Stage 13c, maintainer's decision)
- Date: 2026-12-16
- Supersedes: the 15 MB size row of ARCHITECTURE §1 (ADR-0005, ADR-0014 §5)

## Context
ARCHITECTURE §1 caps the portable `swiftpeek.exe` at 15 MB, checked by `cargo xtask
size-report` and `cargo xtask budgets` in CI and in the release pipeline. After Stage 13c
the release binary is 15 625 728 bytes (14.90 MiB): 0.10 MiB of headroom. Stage 14 (asset
catalogs with SVG / PDF images, custom fonts, several windows) will need parsing code that
does not fit in that margin, and compressing the embedded font and symbol data has an
unmeasured gain and a recurring cost.

## Decision
The size budget is **20 MiB** from v0.3 on. The gate stays: `size-report` and `budgets`
default to 20 MiB, CI passes `--budget-mb 20`, and every stage handoff still reports the
release size and its growth. The other budgets (start-up, save-to-pixels, idle CPU, RAM)
are unchanged. Rule 3 of `CLAUDE.md` still applies: every new dependency is justified by
size, licence and maintenance.

Considered:
- keep 15 MB and compress embedded data now — rejected: unmeasured gain, and Stage 14
  would likely exceed the budget anyway; compression stays an option before a release;
- remove the size budget — rejected: it is what keeps the tool light.

## Consequences
- `xtask/src/main.rs`, `xtask/src/budgets.rs`, `.github/workflows/ci.yml`, `CLAUDE.md` and
  ARCHITECTURE §1 say 20 MiB.
- v0.1.0 (already built under 15 MB) is unaffected.
