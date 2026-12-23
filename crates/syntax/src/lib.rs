//! Error-tolerant Swift front-end: parsing, typed AST and syntax diagnostics.
//!
//! - [`parse_file`] parses a source text with the pinned `tree-sitter-swift` grammar and lowers
//!   the CST into the typed AST of [`ast`]; [`Document`] applies text edits and reparses
//!   (always from scratch, for determinism: ADR-0006).
//! - [`modules`] is the table of known Apple modules and [`ifconfig`] evaluates `#if` conditions
//!   for the previewed platform; `#if` blocks inside a modifier chain are resolved before
//!   parsing, every other one keeps all its clauses in the AST.
//! - [`check`] holds the invariants checked by the fuzzers.
//! - [`parse`] returns the Stage 1 [`CstSummary`] (node counts, top-level items).
//!
//! Every entry point is total: no input makes it panic, and every problem becomes a
//! [`SyntaxDiagnostic`]. No tree-sitter type appears in the AST (ADR-0002); [`parse_tree`] and
//! [`cst_dump`] expose the raw CST for debugging tools only.

#![forbid(unsafe_code)]

pub mod ast;
pub mod check;
mod cst_dump;
mod diag;
mod document;
pub mod ifconfig;
mod lower;
pub mod modules;
mod postfix_if;
mod print;
mod regex_literal;
mod span;
mod summary;
pub mod visit;

use std::fmt;
use std::sync::Arc;

pub use cst_dump::cst_dump;
pub use document::{Document, EditError};
pub use lower::{FRONTEND_STACK_SIZE, MAX_DEPTH};
pub use span::{LineIndex, Position, Range, Span};
pub use summary::{CstSummary, TopLevelItem, parse};

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Version of the `tree-sitter-swift` grammar this crate is built against.
pub const GRAMMAR_VERSION: &str = "tree-sitter-swift 0.7.4";

/// Severity of a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// The code is broken; the affected part is not previewed.
    Error,
    /// The preview works but something is approximated or ignored.
    Warning,
    /// Informational.
    Info,
}

impl Severity {
    /// Lower-case name (`error`, `warning`, `info`).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
        }
    }
}

/// Kind of syntax problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SyntaxDiagnosticCode {
    /// Text the grammar could not fit (`ERROR` node).
    UnexpectedText,
    /// A token, expression or name the grammar expected but did not find (`MISSING` node).
    MissingToken,
    /// The parser produced no tree at all (should never happen; reported, not panicked).
    ParserUnavailable,
    /// Valid Swift syntax that SwiftPeek does not model yet.
    Unsupported,
    /// Nesting deeper than [`MAX_DEPTH`].
    TooDeep,
    /// `#if` / `#elseif` / `#else` / `#endif` that do not pair up.
    UnbalancedDirective,
}

impl SyntaxDiagnosticCode {
    /// Stable diagnostic code (see `docs/diagnostics.md`, Stage 7).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UnexpectedText => "syntax.unexpected",
            Self::MissingToken => "syntax.missing",
            Self::ParserUnavailable => "syntax.parser-unavailable",
            Self::Unsupported => "syntax.unsupported",
            Self::TooDeep => "syntax.too-deep",
            Self::UnbalancedDirective => "syntax.directive",
        }
    }

    /// Severity of this kind of diagnostic.
    #[must_use]
    pub fn severity(self) -> Severity {
        match self {
            Self::UnexpectedText | Self::MissingToken | Self::ParserUnavailable | Self::TooDeep => {
                Severity::Error
            }
            Self::Unsupported | Self::UnbalancedDirective => Severity::Warning,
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

impl fmt::Display for SyntaxDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}  {} {}  {}",
            self.range,
            self.code.severity().as_str(),
            self.code.as_str(),
            self.message
        )
    }
}

/// A parsed and lowered source file.
#[derive(Debug, Clone)]
pub struct ParsedFile {
    source: Arc<str>,
    lines: LineIndex,
    /// The typed AST.
    pub ast: ast::SourceFile,
    /// Syntax diagnostics (CST errors and lowering diagnostics), sorted by position.
    pub diagnostics: Vec<SyntaxDiagnostic>,
}

impl ParsedFile {
    /// The source text the AST spans point into.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// A shared handle on the source text.
    #[must_use]
    pub fn source_arc(&self) -> Arc<str> {
        Arc::clone(&self.source)
    }

    /// The line table of the source.
    #[must_use]
    pub fn lines(&self) -> &LineIndex {
        &self.lines
    }

    /// Line / column range of `span`.
    #[must_use]
    pub fn range(&self, span: Span) -> Range {
        self.lines.range(&self.source, span)
    }

    /// The source text of `span`.
    #[must_use]
    pub fn text(&self, span: Span) -> &str {
        span.text(&self.source)
    }

    /// `true` if any diagnostic has error severity.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.code.severity() == Severity::Error)
    }

    /// Deterministic S-expression dump of the AST (used by snapshots and `swiftpeek parse --ast`).
    #[must_use]
    pub fn dump_ast(&self) -> String {
        print::dump(&self.ast, &self.source, &self.lines)
    }

    /// `parsed` is the text `tree` was parsed from: `source`, or `source` with some parts
    /// blanked out (same length, same lines).
    fn from_tree(source: Arc<str>, parsed: &str, tree: Option<&tree_sitter::Tree>) -> Self {
        let lines = LineIndex::new(&source);
        let Some(tree) = tree else {
            let diagnostics = vec![SyntaxDiagnostic {
                code: SyntaxDiagnosticCode::ParserUnavailable,
                range: lines.range(&source, Span::default()),
                message: "The Swift parser produced no syntax tree.".to_owned(),
            }];
            return Self {
                ast: ast::SourceFile {
                    items: Vec::new(),
                    span: Span::new(0, source.len()),
                },
                source,
                lines,
                diagnostics,
            };
        };
        let root = tree.root_node();
        let mut diagnostics = diag::walk(root, parsed, &source, &lines).diagnostics;
        let (ast, lowering) = {
            let mut lowerer = lower::Lowerer::new(parsed, &source, &lines);
            let ast = lowerer.source_file(root);
            // The copy has no spare capacity, like the bodies it shares (`lower::shared`): the
            // tree stays in memory while the file is open, the whole process for the prelude.
            (ast.clone(), lowerer.diagnostics)
        };
        diagnostics.extend(lowering);
        diagnostics.sort_by(|a, b| {
            a.range
                .cmp(&b.range)
                .then(a.code.cmp(&b.code))
                .then(a.message.cmp(&b.message))
        });
        diagnostics.dedup();
        Self {
            source,
            lines,
            ast,
            diagnostics,
        }
    }
}

/// Parses and lowers `source` into a [`ParsedFile`]. Total: never panics.
#[must_use]
pub fn parse_file(source: &str) -> ParsedFile {
    let resolved = postfix_if::resolve(source);
    let text = resolved.as_deref().unwrap_or(source);
    let masked = regex_literal::resolve(text);
    let text = masked.as_deref().unwrap_or(text);
    let tree = parse_tree(text);
    ParsedFile::from_tree(Arc::from(source), text, tree.as_ref())
}

/// Parses `source` into a raw tree-sitter tree, or `None` if the parser is unavailable.
///
/// For debugging tools (`swiftpeek parse --sexp`); engine code uses [`parse_file`].
#[must_use]
pub fn parse_tree(source: &str) -> Option<tree_sitter::Tree> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_swift::LANGUAGE.into())
        .ok()?;
    parser.parse(source, None)
}

#[cfg(test)]
mod tests;
