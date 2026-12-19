//! `#if` inside a modifier chain (SE-0308) or between the cases of a `switch`:
//!
//! ```swift
//! Text("Hello")
//!     #if os(iOS)
//!     .navigationBarTitleDisplayMode(.inline)
//!     #else
//!     .frame(width: 400)
//!     #endif
//!     .padding()
//! ```
//!
//! The tree-sitter grammar reads the pieces as separate statements, so the block is resolved
//! before parsing (so is a block around the `case`s of a `switch`): the directives and the inactive clauses are replaced by spaces, byte for
//! byte, which leaves an ordinary chain whose spans still point into the original text. Every
//! other `#if` keeps all its clauses in the AST.

use std::ops::Range;

use crate::ifconfig::active_clause;

/// Deepest nesting of `#if` blocks that is looked at.
const MAX_NESTING: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Keyword {
    If,
    ElseIf,
    Else,
    EndIf,
}

/// One directive line, without its line break.
struct Line<'s> {
    keyword: Keyword,
    condition: &'s str,
    span: Range<usize>,
}

/// A clause: its condition (`None` for `#else`), its directive line and its body.
struct Clause<'s> {
    condition: Option<&'s str>,
    directive: Range<usize>,
    body: Range<usize>,
    nested: Vec<Block<'s>>,
}

struct Block<'s> {
    clauses: Vec<Clause<'s>>,
    end: Range<usize>,
}

/// `source` with the `#if` blocks of its modifier chains and `switch` cases resolved, or `None` when there is
/// none. The result has the same length and the same line breaks.
pub(crate) fn resolve(source: &str) -> Option<String> {
    if !source.contains("#if") {
        return None;
    }
    let blocks = blocks(source, &directives(source))?;
    let mut blank = Vec::new();
    for b in &blocks {
        mask(source, b, &mut blank);
    }
    if blank.is_empty() {
        return None;
    }
    blank.sort_by_key(|r: &Range<usize>| r.start);
    let mut out = String::with_capacity(source.len());
    let mut at = 0;
    for r in blank {
        out.push_str(source.get(at..r.start)?);
        for c in source.get(r.clone())?.chars() {
            if matches!(c, '\n' | '\r') {
                out.push(c);
            } else {
                out.extend(std::iter::repeat_n(' ', c.len_utf8()));
            }
        }
        at = r.end;
    }
    out.push_str(source.get(at..)?);
    Some(out)
}

/// Adds to `blank` what disappears from `block` and from the blocks nested in it.
fn mask(source: &str, block: &Block<'_>, blank: &mut Vec<Range<usize>>) {
    if !block.clauses.iter().any(|c| continues(source, c)) {
        for nested in block.clauses.iter().flat_map(|c| &c.nested) {
            mask(source, nested, blank);
        }
        return;
    }
    let active = active_clause(block.clauses.iter().map(|c| c.condition));
    for (i, c) in block.clauses.iter().enumerate() {
        blank.push(c.directive.clone());
        if Some(i) == active {
            for nested in &c.nested {
                mask(source, nested, blank);
            }
        } else {
            blank.push(c.body.clone());
        }
    }
    blank.push(block.end.clone());
}

/// `true` when the first token of the clause is `.name` (it continues an expression), `case`
/// or `default` (it continues a `switch`).
fn continues(source: &str, clause: &Clause<'_>) -> bool {
    let mut rest = source.get(clause.body.clone()).unwrap_or("").trim_start();
    loop {
        if let Some(r) = rest.strip_prefix("//") {
            rest = r.split_once('\n').map_or("", |(_, r)| r).trim_start();
        } else if let Some(r) = rest.strip_prefix("/*") {
            rest = r.split_once("*/").map_or("", |(_, r)| r).trim_start();
        } else {
            break;
        }
    }
    if rest.starts_with("#if") {
        return clause
            .nested
            .first()
            .is_some_and(|b| b.clauses.iter().any(|c| continues(source, c)));
    }
    let word = |w: &str| {
        rest.strip_prefix(w)
            .and_then(|r| r.chars().next())
            .is_some_and(|c| !c.is_alphanumeric() && c != '_')
    };
    if word("case") || word("default") || word("@unknown") {
        return true;
    }
    rest.strip_prefix('.')
        .and_then(|r| r.chars().next())
        .is_some_and(|c| c.is_alphabetic() || c == '_')
}

/// The `#if` blocks of a directive list; `None` when the directives do not match up (the
/// lowering reports it).
fn blocks<'s>(source: &'s str, lines: &[Line<'s>]) -> Option<Vec<Block<'s>>> {
    let mut top: Vec<Block<'s>> = Vec::new();
    let mut open: Vec<Vec<Clause<'s>>> = Vec::new();
    for l in lines {
        if l.keyword != Keyword::If {
            let last = open.last_mut()?.last_mut()?;
            last.body = last.directive.end..l.span.start;
        }
        let clause = Clause {
            condition: (l.keyword != Keyword::Else).then_some(l.condition),
            directive: l.span.clone(),
            body: l.span.end..source.len(),
            nested: Vec::new(),
        };
        match l.keyword {
            Keyword::If if open.len() >= MAX_NESTING => return None,
            Keyword::If => open.push(vec![clause]),
            Keyword::ElseIf | Keyword::Else => open.last_mut()?.push(clause),
            Keyword::EndIf => {
                let block = Block {
                    clauses: open.pop()?,
                    end: l.span.clone(),
                };
                match open.last_mut().and_then(|c| c.last_mut()) {
                    Some(outer) => outer.nested.push(block),
                    None => top.push(block),
                }
            }
        }
    }
    open.is_empty().then_some(top)
}

/// The directive lines of `source`, comments and string literals skipped.
fn directives(source: &str) -> Vec<Line<'_>> {
    let bytes = source.as_bytes();
    let at = |i: usize| bytes.get(i).copied().unwrap_or(0);
    let mut out = Vec::new();
    let mut i = 0;
    // Nothing but blanks since the line started.
    let mut fresh = true;
    while i < bytes.len() {
        match at(i) {
            b'\n' => {
                fresh = true;
                i += 1;
                continue;
            }
            b' ' | b'\t' | b'\r' => {
                i += 1;
                continue;
            }
            b'/' if at(i + 1) == b'/' => {
                i = line_end(bytes, i);
                continue;
            }
            b'/' if at(i + 1) == b'*' => {
                i = comment_end(bytes, i);
                continue;
            }
            b'#' => {
                let end = line_end(bytes, i);
                if fresh && let Some(line) = directive(source, i, end) {
                    out.push(line);
                    i = end;
                    continue;
                }
                let hashes = bytes
                    .get(i..)
                    .map_or(1, |b| b.iter().take_while(|c| **c == b'#').count().max(1));
                i += hashes;
                if at(i) == b'"' {
                    i = string_end(bytes, i, hashes);
                }
            }
            b'"' => i = string_end(bytes, i, 0),
            _ => i += 1,
        }
        fresh = false;
    }
    out
}

fn directive(source: &str, start: usize, end: usize) -> Option<Line<'_>> {
    let text = source.get(start..end)?;
    let word = text.get(1..)?;
    let len = word
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(word.len());
    let keyword = match word.get(..len)? {
        "if" => Keyword::If,
        "elseif" => Keyword::ElseIf,
        "else" => Keyword::Else,
        "endif" => Keyword::EndIf,
        _ => return None,
    };
    Some(Line {
        keyword,
        condition: word.get(len..)?.trim(),
        span: start..end,
    })
}

fn line_end(bytes: &[u8], from: usize) -> usize {
    let rest = bytes.get(from..).unwrap_or(&[]);
    from + rest.iter().position(|b| *b == b'\n').unwrap_or(rest.len())
}

/// The end of the (nestable) block comment at `start`.
fn comment_end(bytes: &[u8], start: usize) -> usize {
    let mut depth = 0usize;
    let mut i = start;
    while i < bytes.len() {
        match bytes.get(i..i + 2) {
            Some(b"/*") => {
                depth += 1;
                i += 2;
            }
            Some(b"*/") => {
                depth -= 1;
                i += 2;
                if depth == 0 {
                    return i;
                }
            }
            _ => i += 1,
        }
    }
    bytes.len()
}

/// The end of the string literal whose quote is at `quote`, opened with `hashes` `#`s. A
/// single-line literal ends with its line at the latest.
fn string_end(bytes: &[u8], quote: usize, hashes: usize) -> usize {
    let multiline = bytes.get(quote..quote + 3) == Some(b"\"\"\"".as_slice());
    let quotes = if multiline { 3 } else { 1 };
    let closes = |i: usize| {
        bytes.get(i..i + quotes + hashes).is_some_and(|s| {
            s.iter()
                .enumerate()
                .all(|(k, b)| *b == if k < quotes { b'"' } else { b'#' })
        })
    };
    let mut i = quote + quotes;
    while i < bytes.len() {
        match bytes.get(i) {
            Some(b'\\') if hashes == 0 => i += 2,
            Some(b'\n') if !multiline => return i,
            Some(b'"') if closes(i) => return i + quotes + hashes,
            _ => i += 1,
        }
    }
    bytes.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<&str> {
        s.lines().map(str::trim).filter(|l| !l.is_empty()).collect()
    }

    #[test]
    fn keeps_the_active_clause_of_a_chain() {
        let src = "Text(\"é\")\n  #if os(macOS)\n  .a(\"ü\")\n  #elseif os(iOS) // phone\n  .b()\n  #else\n  .c()\n  #endif\n  .d()\n";
        let out = resolve(src).unwrap();
        assert_eq!(out.len(), src.len());
        assert_eq!(out.matches('\n').count(), src.matches('\n').count());
        assert_eq!(lines(&out), ["Text(\"é\")", ".b()", ".d()"]);
        assert_eq!(out.find(".d()"), src.find(".d()"));
    }

    #[test]
    fn resolves_nested_blocks_and_leaves_the_others() {
        let src = "#if DEBUG\nstruct A {\nvar b: some View {\nText(\"\")\n#if os(iOS)\n#if os(macOS)\n.x()\n#else\n.y()\n#endif\n#endif\n}\n}\n#endif\n";
        let out = resolve(src).unwrap();
        assert!(out.starts_with("#if DEBUG\n"));
        assert!(out.ends_with("#endif\n"));
        assert!(out.contains(".y()") && !out.contains(".x()"));
        assert_eq!(out.matches("#if").count(), 1);
    }

    #[test]
    fn keeps_the_active_cases_of_a_switch() {
        let src = "switch x {\n#if os(iOS)\ncase .a: 1\n#else\ncase .b: 2\n#endif\ndefault: 3\n}\n";
        let out = resolve(src).unwrap();
        assert_eq!(lines(&out), ["switch x {", "case .a: 1", "default: 3", "}"]);
    }

    #[test]
    fn ignores_declarations_comments_and_strings() {
        for src in [
            "#if os(iOS)\nimport UIKit\n#endif\n",
            "let s = \"\"\"\n#if x\n.a\n#endif\n\"\"\"\n",
            "/*\n#if x\n.a\n#endif\n*/\n",
            "// #if x\n.a\n",
            "#if x\n.a\n",
            "#endif\n#if\n",
            "#if x\n...\n#endif",
            "#",
            "\"",
            "#if",
        ] {
            assert_eq!(resolve(src), None, "{src}");
        }
    }
}
