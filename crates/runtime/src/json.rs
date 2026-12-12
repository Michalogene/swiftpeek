//! The UI tree as deterministic JSON (`swiftpeek render --tree`, later the MCP `ui_tree`):
//! keys in a fixed order, numbers with at most two decimals, no whitespace variation.

use swiftpeek_layout::Rect;

use crate::tree::{Draw, NodeId, ViewTree, num};

/// Escapes `s` as a JSON string literal.
pub(crate) fn string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The tree with its frames, as JSON (two-space indentation, one key per line).
#[must_use]
pub fn ui_tree(tree: &ViewTree, frames: &[Rect], device: &str, scheme: &str) -> String {
    let mut out = String::new();
    out.push_str("{\n  \"device\": ");
    string(device, &mut out);
    out.push_str(",\n  \"colorScheme\": ");
    string(scheme, &mut out);
    out.push_str(",\n  \"root\": ");
    match tree.root {
        Some(r) => node(tree, frames, r, 1, &mut out),
        None => out.push_str("null"),
    }
    out.push_str("\n}\n");
    out
}

fn indent(depth: usize, out: &mut String) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

fn node(tree: &ViewTree, frames: &[Rect], id: NodeId, depth: usize, out: &mut String) {
    let Some(n) = tree.get(id) else {
        out.push_str("null");
        return;
    };
    if depth > 200 {
        out.push_str("null");
        return;
    }
    let f = frames.get(id).copied().unwrap_or_default();
    out.push_str("{\n");
    indent(depth + 1, out);
    out.push_str("\"id\": ");
    string(&n.id, out);
    out.push_str(",\n");
    indent(depth + 1, out);
    out.push_str("\"type\": ");
    string(&n.name, out);
    out.push_str(",\n");
    indent(depth + 1, out);
    out.push_str(&format!(
        "\"frame\": [{}, {}, {}, {}]",
        num(f.x),
        num(f.y),
        num(f.width),
        num(f.height)
    ));
    if let Some(ident) = &n.identifier {
        out.push_str(",\n");
        indent(depth + 1, out);
        out.push_str("\"identifier\": ");
        string(ident, out);
    }
    if let Draw::Text(t) = &n.draw {
        out.push_str(",\n");
        indent(depth + 1, out);
        out.push_str("\"text\": ");
        string(&t.text, out);
    }
    if !n.props.is_empty() {
        out.push_str(",\n");
        indent(depth + 1, out);
        out.push_str("\"props\": {");
        for (i, (k, v)) in n.props.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            string(if k.is_empty() { "value" } else { k }, out);
            out.push_str(": ");
            string(v, out);
        }
        out.push('}');
    }
    if n.tappable {
        out.push_str(",\n");
        indent(depth + 1, out);
        out.push_str("\"tappable\": true");
    }
    if !n.children.is_empty() {
        out.push_str(",\n");
        indent(depth + 1, out);
        out.push_str("\"children\": [\n");
        for (i, &c) in n.children.iter().enumerate() {
            if i > 0 {
                out.push_str(",\n");
            }
            indent(depth + 2, out);
            node(tree, frames, c, depth + 2, out);
        }
        out.push('\n');
        indent(depth + 1, out);
        out.push(']');
    }
    out.push('\n');
    indent(depth, out);
    out.push('}');
}
