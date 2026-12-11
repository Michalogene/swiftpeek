# Diagnostic codes

Diagnostics follow the shape of ARCHITECTURE §4.11 (`code`, `severity`, `category`, `message`,
`file`, `range`, `hint`). Codes are stable: tools and agents may match on them. This list grows
with each stage.

## Syntax (`crates/syntax`)
| Code | Severity | Meaning |
|---|---|---|
| `syntax.unexpected` | error | Text the parser could not fit (an `ERROR` node). The message names the problem: "Expected a member name after `.`.", "Unclosed `(`: expected `)`.", or "Unexpected `…`." |
| `syntax.missing` | error | Something is missing (a zero-width `MISSING` node): "Expected `)`.", "Expected an expression after `+=`.", "Expected a name after `let`." |
| `syntax.too-deep` | error | Nesting deeper than `MAX_DEPTH` (192) levels; the deeper part becomes error nodes. Reported once per file. |
| `syntax.parser-unavailable` | error | The parser produced no tree (should never happen). |
| `syntax.unsupported` | warning | Valid Swift that SwiftPeek does not model (`#selector`, `#keyPath`, playground literals); the expression becomes an `Unsupported` node. |
| `syntax.directive` | warning | Unbalanced `#if` / `#elseif` / `#else` / `#endif`. |

## Files and imports (`crates/index`)
| Code | Severity | Category | Meaning |
|---|---|---|---|
| `import.unsupported` | warning | semantic | The module is not rendered (`UIKit`, `MapKit`, `SwiftData`, `Charts`, `PhotosUI`, `AVKit`, …). Its well-known symbols are stubbed (module stub registry, `crates/index/src/modules.rs`). |
| `import.partial` | info | semantic | Only a subset of the module is supported (`Combine`). |
| `import.unknown` | warning | semantic | Not a known module and not a local SwiftPM target; its symbols render as placeholders. |
| `decl.duplicate` | warning | semantic | A type is declared twice outside `#if`; the first declaration (by file key, then position) is used. |
| `app.multiple-main` | warning | semantic | More than one `@main` type; the first one is the entry point. |
| `file.encoding` | warning | syntax | The file is not valid UTF-8; invalid bytes were replaced. |
| `file.too-large` | warning | syntax | The file exceeds 4 MiB and is not indexed. |
| `file.unreadable` | warning | syntax | The file could not be read. |
