//! Syntax diagnostics from the CST: one per outermost `ERROR` node and one per `MISSING` node,
//! with messages that describe what is missing rather than echoing the token tree-sitter
//! invented during error recovery (ADR-0002: `count +=` is reported as a missing expression,
//! not as a missing `!`).

use crate::{LineIndex, Span, SyntaxDiagnostic, SyntaxDiagnosticCode};

/// Counters gathered by the CST walk.
#[derive(Debug, Default)]
pub(crate) struct CstStats {
    pub(crate) nodes: usize,
    pub(crate) named_nodes: usize,
    pub(crate) error_nodes: usize,
    pub(crate) missing_nodes: usize,
    pub(crate) error_bytes: usize,
    pub(crate) diagnostics: Vec<SyntaxDiagnostic>,
}

/// Tokens that tree-sitter inserts to close or separate constructs; for these, "Expected `X`"
/// is the right message. Any other missing node stands for a missing expression or name.
const PUNCTUATION: &[&str] = &[
    ")", "]", "}", ">", "(", "[", "{", "\"", "\"\"\"", ":", ",", ";", "=", "->", "in", "else",
];

/// Iterative pre-order walk (no recursion: deeply nested input cannot overflow the stack).
///
/// `source` is the parsed text; `original`, of the same length, is the file as written: columns
/// count its characters.
pub(crate) fn walk(
    root: tree_sitter::Node<'_>,
    source: &str,
    original: &str,
    lines: &LineIndex,
) -> CstStats {
    let mut out = CstStats::default();
    let mut cursor = root.walk();
    // Depth of the outermost ERROR node we are inside, if any.
    let mut error_depth: Option<usize> = None;
    let mut depth = 0usize;
    loop {
        let node = cursor.node();
        out.nodes += 1;
        if node.is_named() {
            out.named_nodes += 1;
        }
        if node.is_missing() {
            out.missing_nodes += 1;
            out.diagnostics.push(SyntaxDiagnostic {
                code: SyntaxDiagnosticCode::MissingToken,
                range: lines.range(original, span(node)),
                message: missing_message(node, source),
            });
        } else if node.is_error() {
            out.error_nodes += 1;
            if error_depth.is_none() {
                error_depth = Some(depth);
                out.error_bytes += node.end_byte().saturating_sub(node.start_byte());
                out.diagnostics.push(SyntaxDiagnostic {
                    code: SyntaxDiagnosticCode::UnexpectedText,
                    range: lines.range(original, span(node)),
                    message: error_message(node, source),
                });
            }
        }

        if cursor.goto_first_child() {
            depth += 1;
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                if error_depth == Some(depth) {
                    error_depth = None;
                }
                break;
            }
            if !cursor.goto_parent() {
                return out;
            }
            depth = depth.saturating_sub(1);
            if error_depth == Some(depth) {
                error_depth = None;
            }
        }
    }
}

fn span(node: tree_sitter::Node<'_>) -> Span {
    Span::new(node.start_byte(), node.end_byte())
}

fn text<'s>(node: tree_sitter::Node<'_>, source: &'s str) -> &'s str {
    source.get(node.start_byte()..node.end_byte()).unwrap_or("")
}

/// Message for a `MISSING` node.
pub(crate) fn missing_message(node: tree_sitter::Node<'_>, source: &str) -> String {
    let kind = node.kind();
    if !node.is_named() && PUNCTUATION.contains(&kind) {
        return format!("Expected `{kind}`.");
    }
    let what = match kind {
        "simple_identifier" | "type_identifier" | "identifier" => "a name",
        k if k.ends_with("_type") => "a type",
        _ => "an expression",
    };
    // Climb through the zero-width wrappers error recovery built around the invented token
    // (`bang` around a missing `!`), then look at what precedes the hole.
    let mut hole = node;
    while let Some(parent) = hole.parent() {
        if parent.start_byte() != parent.end_byte() {
            break;
        }
        hole = parent;
    }
    let mut prev = hole.prev_sibling();
    while let Some(p) = prev {
        if !matches!(p.kind(), "comment" | "multiline_comment") && p.end_byte() > p.start_byte() {
            break;
        }
        prev = p.prev_sibling();
    }
    match prev.map(|p| last_token(p, source)) {
        Some(token) if !token.is_empty() => format!("Expected {what} after `{token}`."),
        _ => format!("Expected {what}."),
    }
}

/// The text of the last token of `node`, shortened.
fn last_token(node: tree_sitter::Node<'_>, source: &str) -> String {
    let mut n = node;
    while n.child_count() > 0 {
        let Some(last) = n.child(n.child_count() - 1) else {
            break;
        };
        n = last;
    }
    let t = text(n, source).trim();
    if t.chars().count() > 24 {
        let mut s: String = t.chars().take(24).collect();
        s.push('…');
        s
    } else {
        t.to_owned()
    }
}

/// Message for an outermost `ERROR` node.
pub(crate) fn error_message(node: tree_sitter::Node<'_>, source: &str) -> String {
    let full = text(node, source).trim();
    if full.ends_with('.') && !full.ends_with("..") {
        return "Expected a member name after `.`.".to_owned();
    }
    for (open, close) in [('(', ')'), ('[', ']'), ('{', '}')] {
        let opens = full.chars().filter(|c| *c == open).count();
        let closes = full.chars().filter(|c| *c == close).count();
        if opens > closes {
            return format!("Unclosed `{open}`: expected `{close}`.");
        }
    }
    format!("Unexpected `{}`.", excerpt(full))
}

/// First non-empty line of `text`, shortened to at most 40 characters.
fn excerpt(text: &str) -> String {
    let first = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let mut out: String = first.chars().take(40).collect();
    if first.chars().count() > 40 || text.trim().lines().count() > 1 {
        out.push('…');
    }
    out
}
