//! Human-readable dump of the full tree-sitter CST (named and anonymous nodes, field names,
//! leaf text). A debugging aid for grammar work: `swiftpeek parse --cst <file>`.

use std::fmt::Write as _;

/// Dumps the CST of `source`, one node per line, indented by depth.
///
/// Anonymous tokens are quoted, `MISSING` and `ERROR` nodes are flagged, and leaves show their
/// text. Iterative: deeply nested input cannot overflow the stack.
#[must_use]
pub fn cst_dump(source: &str) -> String {
    let Some(tree) = crate::parse_tree(source) else {
        return "<no tree>\n".to_owned();
    };
    let mut out = String::new();
    let mut cursor = tree.walk();
    let mut depth = 0usize;
    loop {
        let node = cursor.node();
        let indent = "  ".repeat(depth);
        let field = cursor
            .field_name()
            .map(|f| format!("{f}: "))
            .unwrap_or_default();
        let missing = if node.is_missing() { "MISSING " } else { "" };
        let kind = if node.is_named() {
            node.kind().to_owned()
        } else {
            format!("{:?}", node.kind())
        };
        let start = node.start_position();
        let _ = write!(
            out,
            "{indent}{field}{missing}{kind} [{}:{}]",
            start.row + 1,
            start.column + 1
        );
        if node.child_count() == 0 && node.is_named() {
            let text = source.get(node.start_byte()..node.end_byte()).unwrap_or("");
            let text: String = text.chars().take(60).collect();
            let _ = write!(out, " {text:?}");
        }
        out.push('\n');

        if cursor.goto_first_child() {
            depth += 1;
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return out;
            }
            depth = depth.saturating_sub(1);
        }
    }
}
