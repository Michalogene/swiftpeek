//! Deterministic CST summary (`swiftpeek parse`): node counts, top-level declarations and
//! syntax diagnostics. Kept from Stage 1 as a cheap, grammar-level view of a file.

use std::fmt;

use crate::{LineIndex, Position, Range, SyntaxDiagnostic, SyntaxDiagnosticCode};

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

    let Some(tree) = crate::parse_tree(source) else {
        summary.diagnostics.push(SyntaxDiagnostic {
            code: SyntaxDiagnosticCode::ParserUnavailable,
            range: Range {
                start: Position { line: 1, column: 1 },
                end: lines.position(source, 0),
            },
            message: "The Swift parser produced no syntax tree.".to_owned(),
        });
        return summary;
    };

    let root = tree.root_node();
    let stats = crate::diag::walk(root, source, source, &lines);
    summary.nodes = stats.nodes;
    summary.named_nodes = stats.named_nodes;
    summary.error_nodes = stats.error_nodes;
    summary.missing_nodes = stats.missing_nodes;
    summary.error_bytes = stats.error_bytes;
    summary.diagnostics = stats.diagnostics;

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
                writeln!(f, "  {}  {}  {}", d.range, d.code.as_str(), d.message)?;
            }
        }
        Ok(())
    }
}
