//! Invariants of the front-end, checked by the fuzz targets (`fuzz/`, `cargo xtask fuzz`) and
//! by tests. Each check returns a description of the first violation instead of panicking, so
//! the caller decides how to report it.

use crate::ast::{Decl, Expr, Pattern, Stmt, Type};
use crate::visit::{self, Visitor};
use crate::{Document, ParsedFile, Span, parse_file};

/// Records the first span that is out of bounds, reversed or not on a `char` boundary.
struct SpanCheck<'s> {
    source: &'s str,
    bad: Option<String>,
}

impl SpanCheck<'_> {
    fn span(&mut self, what: &str, span: Span) {
        if self.bad.is_none()
            && self
                .source
                .get(span.start as usize..span.end as usize)
                .is_none()
        {
            self.bad = Some(format!(
                "{what} span {}..{} is invalid for a source of {} bytes",
                span.start,
                span.end,
                self.source.len()
            ));
        }
    }
}

impl Visitor for SpanCheck<'_> {
    fn visit_decl(&mut self, d: &Decl) {
        self.span("decl", d.span);
        visit::walk_decl(self, d);
    }
    fn visit_stmt(&mut self, s: &Stmt) {
        self.span("stmt", s.span);
        visit::walk_stmt(self, s);
    }
    fn visit_expr(&mut self, e: &Expr) {
        self.span("expr", e.span);
        visit::walk_expr(self, e);
    }
    fn visit_pattern(&mut self, p: &Pattern) {
        self.span("pattern", p.span);
        visit::walk_pattern(self, p);
    }
    fn visit_type(&mut self, t: &Type) {
        self.span("type", t.span);
        visit::walk_type(self, t);
    }
}

/// Parses and lowers `source`, then checks that every AST span and diagnostic range is valid
/// and that the AST prints. A panic inside is itself a violation (callers catch it).
///
/// # Errors
/// A description of the first violated invariant.
pub fn check_source(source: &str) -> Result<ParsedFile, String> {
    let parsed = parse_file(source);
    let mut spans = SpanCheck { source, bad: None };
    spans.span("file", parsed.ast.span);
    visit::walk_file(&mut spans, &parsed.ast);
    if let Some(bad) = spans.bad {
        return Err(bad);
    }
    // The furthest valid position is the end of the file (line N + 1, column 1 after a final
    // newline).
    let eof = parsed.lines().position(source, source.len());
    for d in &parsed.diagnostics {
        if d.range.start > d.range.end || d.range.end > eof {
            return Err(format!(
                "diagnostic range {} is invalid (end of file {eof}): {d}",
                d.range
            ));
        }
    }
    let _ = parsed.dump_ast();
    Ok(parsed)
}

/// Builds `source` by an edit — the text `source[cut..cut+len]` is removed, the document is
/// parsed, then the text is inserted back with [`Document::edit`] — and checks that the result
/// equals a fresh parse of `source` (the AST must not depend on the edit history). `cut` and `len` are clamped to `char` boundaries.
///
/// # Errors
/// A description of the difference.
pub fn check_incremental(source: &str, cut: usize, len: usize) -> Result<(), String> {
    let start = floor_char_boundary(source, cut.min(source.len()));
    let end = floor_char_boundary(source, start.saturating_add(len).min(source.len()));
    let (Some(head), Some(middle), Some(tail)) = (
        source.get(..start),
        source.get(start..end),
        source.get(end..),
    ) else {
        return Ok(());
    };
    let mut doc = Document::new(format!("{head}{tail}"));
    doc.edit(start, start, middle)
        .map_err(|e| format!("edit rejected: {e:?}"))?;
    if doc.source() != source {
        return Err("document text differs after the edit".to_owned());
    }
    let fresh = parse_file(source);
    if doc.parsed().ast != fresh.ast {
        return Err(format!(
            "incremental AST differs from a fresh parse (insert {:?} at {start}):\n--- incremental\n{}\n--- fresh\n{}",
            middle,
            doc.parsed().dump_ast(),
            fresh.dump_ast()
        ));
    }
    if doc.parsed().diagnostics != fresh.diagnostics {
        return Err(format!(
            "incremental diagnostics differ (insert {middle:?} at {start}): {:?} vs {:?}",
            doc.parsed().diagnostics,
            fresh.diagnostics
        ));
    }
    Ok(())
}

fn floor_char_boundary(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}
