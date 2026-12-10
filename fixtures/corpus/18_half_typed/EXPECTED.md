# Corpus 18 — Half-typed file

A file saved in the middle of an edit. It is **expected to have syntax errors**; it exercises
error recovery and the last-good-render policy (ARCHITECTURE §4.1).

## Syntax errors (by design)
1. `count +=` with no right-hand side (line 18).
2. `Image(systemName: "star.fill"` missing its closing parenthesis (line 22).
3. `.foregroundStyle(.` incomplete implicit member and call (line 27).

## Expected behaviour
- `swiftpeek parse` lists the three regions as `syntax.*` diagnostics and still reports the
  top-level `import`, `struct HalfTypedView`, `struct StillHealthyView` and `#Preview`.
- When it is the first file opened (no last good render): the preview renders the healthy parts
  (title, text field, button) and a placeholder for the broken regions, plus diagnostics.
- When it is a re-save of a previously valid file: the window keeps the last good frame with a
  banner; MCP responses carry `stale: true`.
- `StillHealthyView` (if selected as the target view) renders normally.
