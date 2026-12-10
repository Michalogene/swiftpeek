//! Error-tolerant Swift parsing.
//!
//! Stage 1 scope: parse a source file with the pinned `tree-sitter-swift` grammar and expose a
//! deterministic [`CstSummary`] (node counts, top-level declarations, `#Preview` macros) plus
//! syntax diagnostics for `ERROR` / `MISSING` nodes. Stage 2 adds the typed AST and lowering
//! behind this same crate API (ADR-0002).
//!
//! The parser never panics on any input: every failure becomes a [`SyntaxDiagnostic`].

#![forbid(unsafe_code)]

use std::fmt;

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Version of the `tree-sitter-swift` grammar this crate is built against.
pub const GRAMMAR_VERSION: &str = "tree-sitter-swift 0.7.4";

/// A 1-based position. `column` counts Unicode scalar values from the start of the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    /// 1-based line.
    pub line: u32,
    /// 1-based column, in characters.
    pub column: u32,
}

/// A source range `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Range {
    /// Start position (inclusive).
    pub start: Position,
    /// End position (exclusive).
    pub end: Position,
}

/// Kind of syntax problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SyntaxDiagnosticCode {
    /// Text the grammar could not fit (`ERROR` node).
    UnexpectedText,
    /// A token the grammar expected but did not find (`MISSING` node).
    MissingToken,
    /// The parser produced no tree at all (should never happen; reported, not panicked).
    ParserUnavailable,
}

impl SyntaxDiagnosticCode {
    /// Stable diagnostic code (see `docs/diagnostics.md`, Stage 7).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UnexpectedText => "syntax.unexpected",
            Self::MissingToken => "syntax.missing",
            Self::ParserUnavailable => "syntax.parser-unavailable",
        }
    }
}

/// A syntax diagnostic with its range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxDiagnostic {
    /// What went wrong.
    pub code: SyntaxDiagnosticCode,
    /// Where.
    pub range: Range,
    /// Human-readable message.
    pub message: String,
}

/// A top-level declaration found in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopLevelItem {
    /// `struct`, `class`, `enum`, `extension`, `protocol`, `func`, `var`/`let`, `import`,
    /// `typealias`, `#Preview`, `macro`, or the raw node kind for anything else.
    pub kind: String,
    /// Declared name (or the macro's title for `#Preview("Title")`), when there is one.
    pub name: Option<String>,
    /// 1-based line of the declaration.
    pub line: u32,
}

/// Deterministic summary of a concrete syntax tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CstSummary {
    /// Size of the input in bytes.
    pub bytes: usize,
    /// Number of lines of the input.
    pub lines: usize,
    /// Total number of CST nodes.
    pub nodes: usize,
    /// Number of named CST nodes.
    pub named_nodes: usize,
    /// Number of `ERROR` nodes.
    pub error_nodes: usize,
    /// Number of `MISSING` nodes.
    pub missing_nodes: usize,
    /// Bytes covered by outermost `ERROR` nodes.
    pub error_bytes: usize,
    /// Top-level declarations in source order.
    pub top_level: Vec<TopLevelItem>,
    /// Syntax diagnostics in source order.
    pub diagnostics: Vec<SyntaxDiagnostic>,
}

impl CstSummary {
    /// `true` when the tree has no `ERROR` and no `MISSING` node.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.diagnostics.is_empty()
    }

    /// Share of the input bytes that parsed outside `ERROR` nodes, in `[0, 1]`.
    #[must_use]
    pub fn clean_ratio(&self) -> f64 {
        if self.bytes == 0 {
            return 1.0;
        }
        #[allow(clippy::cast_precision_loss)]
        let ratio = 1.0 - (self.error_bytes as f64 / self.bytes as f64);
        ratio.clamp(0.0, 1.0)
    }
}

/// Parses Swift source and summarizes the resulting CST.
///
/// Total: always returns a summary; a parser failure is reported as a diagnostic.
#[must_use]
pub fn parse(source: &str) -> CstSummary {
    let lines = LineIndex::new(source);
    let mut summary = CstSummary {
        bytes: source.len(),
        lines: lines.line_count(),
        nodes: 0,
        named_nodes: 0,
        error_nodes: 0,
        missing_nodes: 0,
        error_bytes: 0,
        top_level: Vec::new(),
        diagnostics: Vec::new(),
    };

    let Some(tree) = parse_tree(source) else {
        summary.diagnostics.push(SyntaxDiagnostic {
            code: SyntaxDiagnosticCode::ParserUnavailable,
            range: Range {
                start: Position { line: 1, column: 1 },
                end: lines.position(0),
            },
            message: "The Swift parser produced no syntax tree.".to_owned(),
        });
        return summary;
    };

    let root = tree.root_node();
    walk(root, source, &lines, &mut summary);

    let mut cursor = root.walk();
    for child in root.named_children(&mut cursor) {
        if let Some(item) = top_level_item(child, source) {
            summary.top_level.push(item);
        }
    }
    summary
        .diagnostics
        .sort_by(|a, b| a.range.cmp(&b.range).then(a.code.cmp(&b.code)));
    summary
}

/// Parses `source` into a raw tree-sitter tree, or `None` if the parser is unavailable.
#[must_use]
pub fn parse_tree(source: &str) -> Option<tree_sitter::Tree> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_swift::LANGUAGE.into())
        .ok()?;
    parser.parse(source, None)
}

/// Iterative pre-order walk (no recursion: deeply nested input cannot overflow the stack).
fn walk(root: tree_sitter::Node<'_>, source: &str, lines: &LineIndex<'_>, out: &mut CstSummary) {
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
                range: range_of(node, lines),
                message: format!("Missing `{}`.", printable_kind(node.kind())),
            });
        } else if node.is_error() {
            out.error_nodes += 1;
            if error_depth.is_none() {
                error_depth = Some(depth);
                out.error_bytes += node.end_byte().saturating_sub(node.start_byte());
                out.diagnostics.push(SyntaxDiagnostic {
                    code: SyntaxDiagnosticCode::UnexpectedText,
                    range: range_of(node, lines),
                    message: format!("Unexpected `{}`.", excerpt(source, node)),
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
                return;
            }
            depth = depth.saturating_sub(1);
            if error_depth == Some(depth) {
                error_depth = None;
            }
        }
    }
}

fn printable_kind(kind: &str) -> &str {
    if kind.is_empty() { "token" } else { kind }
}

/// First line of the node's text, trimmed and shortened to at most 40 characters.
fn excerpt(source: &str, node: tree_sitter::Node<'_>) -> String {
    let text = source.get(node.start_byte()..node.end_byte()).unwrap_or("");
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

fn range_of(node: tree_sitter::Node<'_>, lines: &LineIndex<'_>) -> Range {
    Range {
        start: lines.position(node.start_byte()),
        end: lines.position(node.end_byte()),
    }
}

fn node_text<'s>(node: tree_sitter::Node<'_>, source: &'s str) -> &'s str {
    source.get(node.start_byte()..node.end_byte()).unwrap_or("")
}

fn line_of(node: tree_sitter::Node<'_>) -> u32 {
    u32::try_from(node.start_position().row)
        .unwrap_or(u32::MAX - 1)
        .saturating_add(1)
}

fn top_level_item(node: tree_sitter::Node<'_>, source: &str) -> Option<TopLevelItem> {
    let line = line_of(node);
    let name = node
        .child_by_field_name("name")
        .map(|n| node_text(n, source).trim().to_owned());
    let kind = match node.kind() {
        "comment" | "multiline_comment" => return None,
        "class_declaration" => node
            .child_by_field_name("declaration_kind")
            .map_or("class", |k| node_text(k, source).trim())
            .to_owned(),
        "protocol_declaration" => "protocol".to_owned(),
        "function_declaration" => "func".to_owned(),
        "property_declaration" => {
            let binding = first_child_of_kind(node, "value_binding_pattern")
                .map_or("var", |b| node_text(b, source).trim());
            let name = first_child_of_kind(node, "pattern")
                .map(|p| node_text(p, source).trim().to_owned());
            return Some(TopLevelItem {
                kind: binding.to_owned(),
                name,
                line,
            });
        }
        "import_declaration" => {
            let module = first_child_of_kind(node, "identifier")
                .map(|i| node_text(i, source).trim().to_owned());
            return Some(TopLevelItem {
                kind: "import".to_owned(),
                name: module,
                line,
            });
        }
        "typealias_declaration" => "typealias".to_owned(),
        "macro_invocation" => return Some(macro_item(node, source, line)),
        "ERROR" => return None,
        other => {
            // Expressions at top level (e.g. `#Preview { … }` parsed as a call) are reported
            // with their raw kind unless they are a macro invocation.
            if let Some(mac) = first_descendant_of_kind(node, "macro_invocation", 2) {
                return Some(macro_item(mac, source, line));
            }
            other.to_owned()
        }
    };
    Some(TopLevelItem { kind, name, line })
}

fn macro_item(node: tree_sitter::Node<'_>, source: &str, line: u32) -> TopLevelItem {
    let text = node_text(node, source).trim_start();
    let macro_name: String = text
        .chars()
        .skip(1)
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    let title = text
        .get(1 + macro_name.len()..)
        .map(str::trim_start)
        .filter(|rest| rest.starts_with("(\""))
        .and_then(|rest| rest.get(2..))
        .and_then(|rest| rest.split('"').next())
        .map(str::to_owned);
    TopLevelItem {
        kind: format!("#{macro_name}"),
        name: title,
        line,
    }
}

fn first_child_of_kind<'t>(
    node: tree_sitter::Node<'t>,
    kind: &str,
) -> Option<tree_sitter::Node<'t>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).find(|c| c.kind() == kind)
}

fn first_descendant_of_kind<'t>(
    node: tree_sitter::Node<'t>,
    kind: &str,
    max_depth: usize,
) -> Option<tree_sitter::Node<'t>> {
    if node.kind() == kind {
        return Some(node);
    }
    if max_depth == 0 {
        return None;
    }
    let mut cursor = node.walk();
    let children: Vec<_> = node.named_children(&mut cursor).collect();
    children
        .into_iter()
        .find_map(|c| first_descendant_of_kind(c, kind, max_depth - 1))
}

/// Byte offset → line / character column.
#[derive(Debug)]
struct LineIndex<'s> {
    source: &'s str,
    /// Byte offset of the start of each line.
    starts: Vec<usize>,
}

impl<'s> LineIndex<'s> {
    fn new(source: &'s str) -> Self {
        let mut starts = vec![0];
        starts.extend(source.match_indices('\n').map(|(i, _)| i + 1));
        Self { source, starts }
    }

    fn line_count(&self) -> usize {
        if self.source.is_empty() {
            0
        } else if self.source.ends_with('\n') {
            self.starts.len() - 1
        } else {
            self.starts.len()
        }
    }

    fn position(&self, byte: usize) -> Position {
        let byte = byte.min(self.source.len());
        let line_idx = self
            .starts
            .partition_point(|&s| s <= byte)
            .saturating_sub(1);
        let line_start = self.starts.get(line_idx).copied().unwrap_or(0);
        let column = self
            .source
            .get(line_start..byte)
            .map_or(byte - line_start, |s| s.chars().count());
        Position {
            line: u32::try_from(line_idx + 1).unwrap_or(u32::MAX),
            column: u32::try_from(column + 1).unwrap_or(u32::MAX),
        }
    }
}

impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

impl fmt::Display for CstSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "bytes: {}  lines: {}", self.bytes, self.lines)?;
        writeln!(f, "nodes: {} ({} named)", self.nodes, self.named_nodes)?;
        writeln!(
            f,
            "errors: {}  missing: {}  error bytes: {} ({:.1} % clean)",
            self.error_nodes,
            self.missing_nodes,
            self.error_bytes,
            self.clean_ratio() * 100.0
        )?;
        writeln!(f, "top-level:")?;
        for item in &self.top_level {
            match &item.name {
                Some(name) => writeln!(f, "  {:>4}  {} {}", item.line, item.kind, name)?,
                None => writeln!(f, "  {:>4}  {}", item.line, item.kind)?,
            }
        }
        if self.diagnostics.is_empty() {
            writeln!(f, "diagnostics: none")?;
        } else {
            writeln!(f, "diagnostics:")?;
            for d in &self.diagnostics {
                writeln!(
                    f,
                    "  {}-{}  {}  {}",
                    d.range.start,
                    d.range.end,
                    d.code.as_str(),
                    d.message
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_is_clean() {
        let s = parse("");
        assert!(s.is_clean());
        assert_eq!(s.lines, 0);
        assert!(s.top_level.is_empty());
        assert!((s.clean_ratio() - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn simple_view_is_clean_and_listed() {
        let src = "import SwiftUI\n\nstruct ContentView: View {\n    var body: some View {\n        Text(\"Hello\")\n    }\n}\n\n#Preview(\"Light\") {\n    ContentView()\n}\n";
        let s = parse(src);
        assert!(s.is_clean(), "{s}");
        let kinds: Vec<_> = s
            .top_level
            .iter()
            .map(|i| (i.kind.as_str(), i.name.as_deref()))
            .collect();
        assert_eq!(
            kinds,
            vec![
                ("import", Some("SwiftUI")),
                ("struct", Some("ContentView")),
                ("#Preview", Some("Light")),
            ]
        );
        assert_eq!(s.top_level[1].line, 3);
        assert_eq!(s.lines, 11);
    }

    #[test]
    fn half_typed_file_keeps_healthy_parts() {
        let src = "import SwiftUI\n\nstruct A: View {\n    var body: some View {\n        Text(\"x\"\n    }\n}\n\nstruct B: View {\n    var body: some View { Text(\"b\") }\n}\n";
        let s = parse(src);
        assert!(!s.is_clean());
        assert!(
            s.top_level.iter().any(|i| i.name.as_deref() == Some("B")),
            "{s}"
        );
    }

    #[test]
    fn garbage_never_panics() {
        for src in [
            "}}}}",
            "struct {",
            "\u{0}\u{1}\u{ffff}",
            "#Preview(",
            "\"\\(",
            "let x = [[[[",
        ] {
            let s = parse(src);
            assert!(s.clean_ratio() >= 0.0);
        }
    }

    #[test]
    fn deep_nesting_does_not_overflow() {
        let src = format!("let x = {}1{}", "(".repeat(5_000), ")".repeat(5_000));
        let s = parse(&src);
        assert!(s.nodes > 5_000);
    }

    #[test]
    fn columns_count_characters() {
        let idx = LineIndex::new("é = 1\nab");
        assert_eq!(idx.position(2), Position { line: 1, column: 2 });
        assert_eq!(idx.position(7), Position { line: 2, column: 1 });
        assert_eq!(idx.position(100), Position { line: 2, column: 3 });
    }
}
