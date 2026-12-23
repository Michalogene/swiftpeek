//! Lowering of the tree-sitter CST into the typed AST of [`crate::ast`].
//!
//! The lowering is total: every CST shape produces *some* AST node. Broken syntax becomes an
//! `Error` node (the CST walk in `diag.rs` reports it), valid syntax that is not modelled becomes
//! an `Unsupported` node plus a `syntax.unsupported` diagnostic, and nesting deeper than
//! [`MAX_DEPTH`] becomes an `Error` node plus one `syntax.too-deep` diagnostic, so that the
//! recursive lowering (and every recursive consumer of the AST) has a bounded stack depth.
//!
//! Grammar quirks handled here (ADR-0002): implicit members are `prefix_expression` nodes with a
//! `.` operator; a function's return type sits under the `name` field after `->`;
//! `class_declaration` covers struct/class/enum/actor/extension (`declaration_kind`); `if`
//! conditions and `case` patterns are flattened token sequences; `throw`, statement labels and
//! `#if` directives are siblings of the statements they apply to; `defer { }` parses as a call.

use std::sync::Arc;

use crate::ast::*;
use crate::{LineIndex, Span, SyntaxDiagnostic, SyntaxDiagnosticCode};

/// Maximum AST nesting depth (declarations, statements, expressions, patterns and types
/// together). Real SwiftUI screens stay well below 100 (ADR-0006). Lowering uses about 5 KiB of
/// stack per level in debug builds, so callers run the front-end on a thread with at least
/// 2 MiB of stack ([`FRONTEND_STACK_SIZE`] is the recommended size).
pub const MAX_DEPTH: usize = 192;

/// Recommended stack size for threads that run the front-end (and later the interpreter):
/// 16 MiB, ample for [`MAX_DEPTH`] in debug builds (ADR-0006).
pub const FRONTEND_STACK_SIZE: usize = 16 << 20;

type Node<'t> = tree_sitter::Node<'t>;
type Kid<'t> = (Option<&'t str>, Node<'t>);

/// All children of `node` with their field names, comments excluded.
/// `(a ? x : b) ? y : z` → `a ? x : (b ? y : z)`, following the chain of false branches.
fn reassociate_ternary(cond: Expr, then: Expr, otherwise: Expr, span: Span) -> Expr {
    match cond.kind {
        ExprKind::Ternary {
            cond: c,
            then: t,
            otherwise: o,
        } => {
            let inner = reassociate_ternary(*o, then, otherwise, span);
            Expr {
                kind: ExprKind::Ternary {
                    cond: c,
                    then: t,
                    otherwise: Box::new(inner),
                },
                span: Span::new(cond.span.start as usize, span.end as usize),
            }
        }
        kind => {
            let start = cond.span.start;
            Expr {
                kind: ExprKind::Ternary {
                    cond: Box::new(Expr {
                        kind,
                        span: cond.span,
                    }),
                    then: Box::new(then),
                    otherwise: Box::new(otherwise),
                },
                span: Span::new(start as usize, span.end as usize),
            }
        }
    }
}

fn kids(node: Node<'_>) -> Vec<Kid<'_>> {
    let mut out = Vec::with_capacity(node.child_count() as usize);
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if !matches!(child.kind(), "comment" | "multiline_comment") {
                out.push((cursor.field_name(), child));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    out
}

fn span_of(node: Node<'_>) -> Span {
    Span::new(node.start_byte(), node.end_byte())
}

fn kids_span(items: &[Kid<'_>], fallback: Span) -> Span {
    match (items.first(), items.last()) {
        (Some((_, a)), Some((_, b))) => span_of(*a).to(span_of(*b)),
        _ => fallback,
    }
}

/// `true` for an anonymous token with the given spelling.
fn is_tok(node: Node<'_>, tok: &str) -> bool {
    !node.is_named() && node.kind() == tok
}

fn is_type_kind(kind: &str) -> bool {
    matches!(
        kind,
        "user_type"
            | "type_identifier"
            | "array_type"
            | "dictionary_type"
            | "optional_type"
            | "tuple_type"
            | "function_type"
            | "opaque_type"
            | "existential_type"
            | "metatype"
            | "protocol_composition_type"
            | "suppressed_constraint"
            | "type_pack_expansion"
            | "type_parameter_pack"
            | "bracket_qualified_type"
    )
}

fn is_decl_kind(kind: &str) -> bool {
    matches!(
        kind,
        "property_declaration"
            | "function_declaration"
            | "class_declaration"
            | "protocol_declaration"
            | "typealias_declaration"
            | "init_declaration"
            | "deinit_declaration"
            | "subscript_declaration"
            | "import_declaration"
            | "operator_declaration"
            | "precedence_group_declaration"
            | "macro_declaration"
            | "associatedtype_declaration"
            | "protocol_property_declaration"
            | "protocol_function_declaration"
            | "diagnostic"
    )
}

fn is_modifier_kind(kind: &str) -> bool {
    matches!(
        kind,
        "visibility_modifier"
            | "member_modifier"
            | "function_modifier"
            | "mutation_modifier"
            | "property_modifier"
            | "parameter_modifier"
            | "inheritance_modifier"
            | "ownership_modifier"
            | "property_behavior_modifier"
    )
}

/// The first named node after the first `=` token of `items`.
fn after_eq<'t>(items: &[Kid<'t>]) -> Option<Node<'t>> {
    let eq = items.iter().position(|(_, c)| is_tok(*c, "="))?;
    items
        .get(eq + 1..)?
        .iter()
        .find(|(_, c)| c.is_named())
        .map(|(_, c)| *c)
}

fn strip_backticks(name: &str) -> &str {
    let name = name.trim();
    name.strip_prefix('`')
        .and_then(|n| n.strip_suffix('`'))
        .unwrap_or(name)
}

fn compact(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// A flattened list item: either a lowered item or a `#if`-family directive.
enum Flat<T> {
    Item(T),
    Directive(Directive),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DirectiveKind {
    If,
    ElseIf,
    Else,
    EndIf,
    Other,
}

struct Directive {
    kind: DirectiveKind,
    condition: Option<String>,
    span: Span,
}

/// An `#if` being assembled.
struct OpenIf<T> {
    outer: Vec<T>,
    clauses: Vec<IfConfigClause<T>>,
    condition: Option<String>,
    clause_span: Span,
    start: Span,
}

/// Pieces of a string literal before indentation stripping and merging.
enum Piece {
    Raw(String),
    Escaped(String, bool),
    Interp(Vec<Arg>),
}

/// The lowering state for one file.
pub(crate) struct Lowerer<'s> {
    src: &'s str,
    /// The source as written (`src` has its regex literals masked).
    original: &'s str,
    lines: &'s LineIndex,
    depth: usize,
    too_deep: bool,
    /// [`Closure::shorthand`] of the closure being lowered.
    shorthand: u8,
    pub(crate) diagnostics: Vec<SyntaxDiagnostic>,
}

/// A body to share. The copy has no spare capacity: a tree as it is built holds more than twice
/// the memory it needs.
fn shared(body: &Block) -> Arc<Block> {
    Arc::new(body.clone())
}

impl<'s> Lowerer<'s> {
    pub(crate) fn new(src: &'s str, original: &'s str, lines: &'s LineIndex) -> Self {
        Self {
            src,
            original,
            lines,
            depth: 0,
            too_deep: false,
            shorthand: 0,
            diagnostics: Vec::new(),
        }
    }

    // -- helpers ------------------------------------------------------------------------------

    fn text(&self, node: Node<'_>) -> &'s str {
        self.src
            .get(node.start_byte()..node.end_byte())
            .unwrap_or("")
    }

    /// The text of `node` in the source as written.
    fn written(&self, node: Node<'_>) -> &'s str {
        self.original
            .get(node.start_byte()..node.end_byte())
            .unwrap_or("")
    }

    fn ident(&self, node: Node<'_>) -> Ident {
        Ident {
            name: strip_backticks(self.text(node)).to_owned(),
            span: span_of(node),
        }
    }

    fn diag(&mut self, code: SyntaxDiagnosticCode, span: Span, message: String) {
        self.diagnostics.push(SyntaxDiagnostic {
            code,
            range: self.lines.range(self.original, span),
            message,
        });
    }

    fn unsupported(&mut self, node: Node<'_>, what: &str) {
        let message = format!("{what} is not supported yet; it is ignored by the preview.");
        self.diag(SyntaxDiagnosticCode::Unsupported, span_of(node), message);
    }

    /// Enters one nesting level; `false` (and one diagnostic per file) past [`MAX_DEPTH`].
    fn enter(&mut self, node: Node<'_>) -> bool {
        if self.depth >= MAX_DEPTH {
            if !self.too_deep {
                self.too_deep = true;
                self.diag(
                    SyntaxDiagnosticCode::TooDeep,
                    span_of(node),
                    format!(
                        "Code nested more than {MAX_DEPTH} levels deep is not previewed; \
                         the deepest part is replaced by a placeholder."
                    ),
                );
            }
            return false;
        }
        self.depth += 1;
        true
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    // -- files, statement lists and #if ---------------------------------------------------------

    pub(crate) fn source_file(&mut self, root: Node<'_>) -> SourceFile {
        SourceFile {
            items: self.statement_list(root),
            span: Span::new(0, self.src.len()),
        }
    }

    fn directive(&self, node: Node<'_>) -> Directive {
        let text = self.text(node).trim();
        let keyword: String = text
            .chars()
            .take_while(|c| *c == '#' || c.is_ascii_alphabetic())
            .collect();
        let rest = text.get(keyword.len()..).unwrap_or("").trim();
        let kind = match keyword.as_str() {
            "#if" => DirectiveKind::If,
            "#elseif" => DirectiveKind::ElseIf,
            "#else" => DirectiveKind::Else,
            "#endif" => DirectiveKind::EndIf,
            _ => DirectiveKind::Other,
        };
        Directive {
            kind,
            condition: (!rest.is_empty()).then(|| rest.to_owned()),
            span: span_of(node),
        }
    }

    /// Rebuilds nested `#if` blocks from a flat list of items and directives.
    fn assemble_if_config<T>(
        &mut self,
        flat: Vec<Flat<T>>,
        item_span: fn(&T) -> Span,
        wrap: fn(IfConfig<T>, Span) -> T,
    ) -> Vec<T> {
        let mut current: Vec<T> = Vec::new();
        let mut stack: Vec<OpenIf<T>> = Vec::new();
        for entry in flat {
            let d = match entry {
                Flat::Item(item) => {
                    current.push(item);
                    continue;
                }
                Flat::Directive(d) => d,
            };
            match d.kind {
                DirectiveKind::If => stack.push(OpenIf {
                    outer: std::mem::take(&mut current),
                    clauses: Vec::new(),
                    condition: d.condition,
                    clause_span: d.span,
                    start: d.span,
                }),
                DirectiveKind::ElseIf | DirectiveKind::Else => {
                    if let Some(open) = stack.last_mut() {
                        let items = std::mem::take(&mut current);
                        let span = items
                            .last()
                            .map_or(open.clause_span, |i| open.clause_span.to(item_span(i)));
                        open.clauses.push(IfConfigClause {
                            condition: open.condition.take(),
                            items,
                            span,
                        });
                        open.condition = if d.kind == DirectiveKind::ElseIf {
                            d.condition
                        } else {
                            None
                        };
                        open.clause_span = d.span;
                    } else {
                        self.diag(
                            SyntaxDiagnosticCode::UnbalancedDirective,
                            d.span,
                            "This directive has no matching `#if`.".to_owned(),
                        );
                    }
                }
                DirectiveKind::EndIf => {
                    if let Some(open) = stack.pop() {
                        current = Self::close_if(open, current, d.span, item_span, wrap);
                    } else {
                        self.diag(
                            SyntaxDiagnosticCode::UnbalancedDirective,
                            d.span,
                            "`#endif` has no matching `#if`.".to_owned(),
                        );
                    }
                }
                DirectiveKind::Other => {}
            }
        }
        while let Some(open) = stack.pop() {
            self.diag(
                SyntaxDiagnosticCode::UnbalancedDirective,
                open.start,
                "`#if` is missing its `#endif`.".to_owned(),
            );
            let end = current.last().map_or(open.clause_span, item_span);
            current = Self::close_if(open, current, end, item_span, wrap);
        }
        current
    }

    fn close_if<T>(
        mut open: OpenIf<T>,
        items: Vec<T>,
        end: Span,
        item_span: fn(&T) -> Span,
        wrap: fn(IfConfig<T>, Span) -> T,
    ) -> Vec<T> {
        let span = items
            .last()
            .map_or(open.clause_span, |i| open.clause_span.to(item_span(i)));
        open.clauses.push(IfConfigClause {
            condition: open.condition.take(),
            items,
            span,
        });
        let mut outer = open.outer;
        outer.push(wrap(
            IfConfig {
                clauses: open.clauses,
            },
            open.start.to(end),
        ));
        outer
    }

    /// Lowers the statements directly under `parent` (`source_file` or `statements`).
    fn statement_list(&mut self, parent: Node<'_>) -> Vec<Stmt> {
        let mut flat = Vec::new();
        let mut label: Option<Ident> = None;
        let mut throw_kw: Option<Node<'_>> = None;
        for (_, child) in kids(parent) {
            if !child.is_named() {
                continue;
            }
            match child.kind() {
                "statement_label" => {
                    let text = self.text(child).trim().trim_end_matches(':').trim_end();
                    label = Some(Ident {
                        name: strip_backticks(text).to_owned(),
                        span: span_of(child),
                    });
                    continue;
                }
                "throw_keyword" => {
                    if let Some(prev) = throw_kw.replace(child) {
                        flat.push(Flat::Item(Stmt {
                            kind: StmtKind::Throw(Expr::error(span_of(prev))),
                            span: span_of(prev),
                        }));
                    }
                    continue;
                }
                "directive" => {
                    flat.push(Flat::Directive(self.directive(child)));
                    continue;
                }
                "shebang_line" => continue,
                _ => {}
            }
            let mut stmt = if let Some(kw) = throw_kw.take() {
                let value = self.expr(child);
                Stmt {
                    span: span_of(kw).to(value.span),
                    kind: StmtKind::Throw(value),
                }
            } else {
                self.stmt(child)
            };
            if let Some(label) = label.take() {
                stmt = Stmt {
                    span: label.span.to(stmt.span),
                    kind: StmtKind::Labeled {
                        label,
                        stmt: Box::new(stmt),
                    },
                };
            }
            flat.push(Flat::Item(stmt));
        }
        if let Some(kw) = throw_kw {
            flat.push(Flat::Item(Stmt {
                kind: StmtKind::Throw(Expr::error(span_of(kw))),
                span: span_of(kw),
            }));
        }
        self.assemble_if_config(
            flat,
            |s| s.span,
            |config, span| Stmt {
                kind: StmtKind::IfConfig(config),
                span,
            },
        )
    }

    /// Lowers the member declarations of a type body.
    fn member_list(&mut self, body: Node<'_>) -> Vec<Decl> {
        let mut flat = Vec::new();
        for (_, child) in kids(body) {
            if !child.is_named() {
                continue;
            }
            if child.kind() == "directive" {
                flat.push(Flat::Directive(self.directive(child)));
            } else {
                flat.push(Flat::Item(self.decl(child)));
            }
        }
        self.assemble_if_config(
            flat,
            |d| d.span,
            |config, span| Decl {
                attrs: Vec::new(),
                modifiers: Vec::new(),
                kind: DeclKind::IfConfig(config),
                span,
            },
        )
    }

    /// The block made of the `{ statements }` children of `node` (or the whole node).
    fn block_of(&mut self, node: Node<'_>) -> Block {
        let ks = kids(node);
        let mut i = 0;
        self.take_block(&ks, &mut i).unwrap_or(Block {
            stmts: Vec::new(),
            span: span_of(node),
        })
    }

    /// Takes the next `{ statements }` group of `ks` starting at `*i`.
    fn take_block(&mut self, ks: &[Kid<'_>], i: &mut usize) -> Option<Block> {
        let mut j = *i;
        while let Some(&(_, c)) = ks.get(j) {
            if is_tok(c, "{") || c.kind() == "statements" {
                break;
            }
            j += 1;
        }
        let &(_, first) = ks.get(j)?;
        let start = span_of(first);
        let mut end = start;
        let mut stmts = Vec::new();
        if is_tok(first, "{") {
            j += 1;
        }
        if let Some(&(_, c)) = ks.get(j)
            && c.kind() == "statements"
        {
            stmts = self.statement_list(c);
            end = span_of(c);
            j += 1;
        }
        if let Some(&(_, c)) = ks.get(j)
            && is_tok(c, "}")
        {
            end = span_of(c);
            j += 1;
        }
        *i = j;
        Some(Block {
            stmts,
            span: start.to(end),
        })
    }

    // -- statements -----------------------------------------------------------------------------

    fn stmt(&mut self, node: Node<'_>) -> Stmt {
        let span = span_of(node);
        if !self.enter(node) {
            return Stmt {
                kind: StmtKind::Error,
                span,
            };
        }
        let kind = self.stmt_kind(node);
        self.leave();
        Stmt { kind, span }
    }

    fn stmt_kind(&mut self, node: Node<'_>) -> StmtKind {
        let kind = node.kind();
        if is_decl_kind(kind) {
            return StmtKind::Decl(Box::new(self.decl(node)));
        }
        match kind {
            "ERROR" => StmtKind::Error,
            "control_transfer_statement" => self.control_transfer(node),
            "if_statement" => StmtKind::If(Box::new(self.if_stmt(node))),
            "guard_statement" => StmtKind::Guard(Box::new(self.guard_stmt(node))),
            "switch_statement" => StmtKind::Switch(Box::new(self.switch_stmt(node))),
            "for_statement" => StmtKind::For(Box::new(self.for_stmt(node))),
            "while_statement" => StmtKind::While(Box::new(self.while_stmt(node))),
            "repeat_while_statement" => {
                StmtKind::RepeatWhile(Box::new(self.repeat_while_stmt(node)))
            }
            "do_statement" => StmtKind::Do(Box::new(self.do_stmt(node))),
            "simple_identifier" if self.text(node).trim() == "fallthrough" => StmtKind::Fallthrough,
            "call_expression" => match self.defer_body(node) {
                Some(block) => StmtKind::Defer(block),
                None => StmtKind::Expr(self.expr(node)),
            },
            "discard_statement" => {
                self.unsupported(node, "`discard self`");
                StmtKind::Expr(Expr {
                    kind: ExprKind::Unsupported(kind.to_owned()),
                    span: span_of(node),
                })
            }
            _ => StmtKind::Expr(self.expr(node)),
        }
    }

    /// `defer { … }` parses as a call of an identifier named `defer` with a trailing closure.
    fn defer_body(&mut self, node: Node<'_>) -> Option<Block> {
        let ks = kids(node);
        let callee = ks.iter().find(|(_, c)| c.is_named())?.1;
        if callee.kind() != "simple_identifier" || self.text(callee).trim() != "defer" {
            return None;
        }
        let suffix = ks.iter().find(|(_, c)| c.kind() == "call_suffix")?.1;
        let suffix_kids = kids(suffix);
        let lambdas: Vec<_> = suffix_kids
            .iter()
            .filter(|(_, c)| c.is_named())
            .map(|(_, c)| *c)
            .collect();
        match lambdas.as_slice() {
            [lambda] if lambda.kind() == "lambda_literal" => Some(self.block_of(*lambda)),
            _ => None,
        }
    }

    fn control_transfer(&mut self, node: Node<'_>) -> StmtKind {
        let ks = kids(node);
        let keyword = ks.first().map(|(_, c)| self.text(*c).trim()).unwrap_or("");
        // `throw` puts its operand next to a `throw_keyword` node, without the `result` field.
        let result = ks
            .iter()
            .find(|(f, c)| *f == Some("result") && c.is_named())
            .or_else(|| {
                ks.iter()
                    .find(|(_, c)| c.is_named() && c.kind() != "throw_keyword")
            })
            .map(|(_, c)| *c);
        match keyword {
            "return" => StmtKind::Return(result.map(|r| self.expr(r))),
            "throw" => {
                StmtKind::Throw(result.map_or_else(|| Expr::error(span_of(node)), |r| self.expr(r)))
            }
            "break" => StmtKind::Break(result.map(|r| self.ident(r))),
            "continue" => StmtKind::Continue(result.map(|r| self.ident(r))),
            "fallthrough" => StmtKind::Fallthrough,
            _ => {
                self.unsupported(node, &format!("`{keyword}`"));
                StmtKind::Expr(Expr {
                    kind: ExprKind::Unsupported(node.kind().to_owned()),
                    span: span_of(node),
                })
            }
        }
    }

    /// Kids of a conditional statement from after `keyword` up to its first block.
    fn condition_kids<'t>(ks: &[Kid<'t>], keyword: &str) -> (Vec<Kid<'t>>, usize) {
        let mut i = ks
            .iter()
            .position(|(_, c)| is_tok(*c, keyword))
            .map_or(0, |p| p + 1);
        let start = i;
        while let Some(&(_, c)) = ks.get(i) {
            if is_tok(c, "{") || matches!(c.kind(), "statements" | "else") {
                break;
            }
            i += 1;
        }
        (ks.get(start..i).unwrap_or(&[]).to_vec(), i)
    }

    fn conditions(&mut self, items: &[Kid<'_>], fallback: Span) -> Vec<Condition> {
        let mut groups: Vec<Vec<Kid<'_>>> = vec![Vec::new()];
        for &(field, c) in items {
            if field.is_none() && is_tok(c, ",") {
                groups.push(Vec::new());
            } else if let Some(g) = groups.last_mut() {
                g.push((field, c));
            }
        }
        groups
            .into_iter()
            .filter(|g| !g.is_empty())
            .map(|g| self.condition(&g, fallback))
            .collect()
    }

    fn condition(&mut self, group: &[Kid<'_>], fallback: Span) -> Condition {
        let span = kids_span(group, fallback);
        let Some(&(_, first)) = group.first() else {
            return Condition {
                kind: ConditionKind::Error,
                span,
            };
        };
        let kind = if is_tok(first, "case") {
            let eq = group
                .iter()
                .position(|(_, c)| is_tok(*c, "="))
                .unwrap_or(group.len());
            let pattern_items = group.get(1..eq).unwrap_or(&[]);
            let pattern = self.pattern_seq(pattern_items, false, span);
            let value = after_eq(group).map_or_else(|| Expr::error(span), |v| self.expr(v));
            ConditionKind::Case { pattern, value }
        } else if first.kind() == "value_binding_pattern" {
            let mutability = self.mutability(first);
            let name = group
                .iter()
                .find(|(f, _)| *f == Some("bound_identifier"))
                .map(|(_, c)| self.ident(*c));
            let ty = group
                .iter()
                .find(|(f, c)| *f == Some("name") && is_type_kind(c.kind()))
                .map(|(_, c)| *c);
            match name {
                Some(name) => ConditionKind::OptionalBinding {
                    mutability,
                    name,
                    ty: ty.map(|t| self.ty(t)),
                    value: after_eq(group).map(|v| self.expr(v)),
                },
                None => ConditionKind::Error,
            }
        } else if first.kind() == "availability_condition" {
            self.availability(first)
        } else {
            let named: Vec<_> = group.iter().filter(|(_, c)| c.is_named()).collect();
            match named.as_slice() {
                [(_, only)] => ConditionKind::Expr(self.expr(*only)),
                _ => ConditionKind::Error,
            }
        };
        Condition { kind, span }
    }

    fn availability(&self, node: Node<'_>) -> ConditionKind {
        let text = self.text(node).trim();
        let unavailable = text.starts_with("#unavailable");
        let inner = text
            .split_once('(')
            .map(|(_, rest)| rest.trim_end().trim_end_matches(')'))
            .unwrap_or("");
        let specs = inner
            .split(',')
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|s| !s.is_empty())
            .collect();
        ConditionKind::Availability { unavailable, specs }
    }

    fn if_stmt(&mut self, node: Node<'_>) -> IfStmt {
        let span = span_of(node);
        let ks = kids(node);
        let (cond_kids, mut i) = Self::condition_kids(&ks, "if");
        let conditions = self.conditions(&cond_kids, span);
        let then = self.take_block(&ks, &mut i).unwrap_or(Block {
            stmts: Vec::new(),
            span: Span::new(node.end_byte(), node.end_byte()),
        });
        let mut else_branch = None;
        if let Some(pos) = ks
            .iter()
            .skip(i)
            .position(|(_, c)| c.kind() == "else")
            .map(|p| p + i)
        {
            let mut j = pos + 1;
            match ks.get(j) {
                Some(&(_, next)) if next.kind() == "if_statement" => {
                    if self.enter(next) {
                        else_branch = Some(ElseBranch::If(Box::new(self.if_stmt(next))));
                        self.leave();
                    }
                }
                _ => {
                    else_branch = self.take_block(&ks, &mut j).map(ElseBranch::Block);
                }
            }
        }
        IfStmt {
            conditions,
            then,
            else_branch,
            span,
        }
    }

    fn guard_stmt(&mut self, node: Node<'_>) -> GuardStmt {
        let span = span_of(node);
        let ks = kids(node);
        let (cond_kids, mut i) = Self::condition_kids(&ks, "guard");
        let conditions = self.conditions(&cond_kids, span);
        let else_body = self.take_block(&ks, &mut i).unwrap_or(Block {
            stmts: Vec::new(),
            span: Span::new(node.end_byte(), node.end_byte()),
        });
        GuardStmt {
            conditions,
            else_body,
        }
    }

    fn while_stmt(&mut self, node: Node<'_>) -> WhileStmt {
        let span = span_of(node);
        let ks = kids(node);
        let (cond_kids, mut i) = Self::condition_kids(&ks, "while");
        let conditions = self.conditions(&cond_kids, span);
        let body = self.take_block(&ks, &mut i).unwrap_or(Block {
            stmts: Vec::new(),
            span: Span::new(node.end_byte(), node.end_byte()),
        });
        WhileStmt { conditions, body }
    }

    fn repeat_while_stmt(&mut self, node: Node<'_>) -> RepeatWhileStmt {
        let span = span_of(node);
        let ks = kids(node);
        let mut i = 0;
        let body = self.take_block(&ks, &mut i).unwrap_or(Block {
            stmts: Vec::new(),
            span,
        });
        let condition = ks
            .iter()
            .find(|(f, c)| *f == Some("condition") && c.is_named())
            .map_or_else(|| Expr::error(span), |(_, c)| self.expr(*c));
        RepeatWhileStmt { body, condition }
    }

    fn where_clause(&mut self, node: Node<'_>) -> Expr {
        kids(node)
            .iter()
            .find(|(_, c)| c.is_named() && c.kind() != "where_keyword")
            .map_or_else(|| Expr::error(span_of(node)), |(_, c)| self.expr(*c))
    }

    fn for_stmt(&mut self, node: Node<'_>) -> ForStmt {
        let span = span_of(node);
        let ks = kids(node);
        let mut pattern = None;
        let mut sequence = None;
        let mut where_clause = None;
        let mut is_await = false;
        let mut is_try = false;
        for &(field, c) in &ks {
            match (field, c.kind()) {
                (Some("item"), _) => {
                    let has_case = kids(c).first().is_some_and(|(_, k)| is_tok(*k, "case"));
                    pattern = Some(self.pattern(c, !has_case));
                }
                (Some("collection"), _) if c.is_named() => sequence = Some(self.expr(c)),
                (_, "where_clause") => where_clause = Some(self.where_clause(c)),
                (_, "await") if !c.is_named() => is_await = true,
                (_, "try_operator") => is_try = true,
                _ => {}
            }
        }
        let mut i = ks
            .iter()
            .position(|(f, _)| *f == Some("collection"))
            .map_or(0, |p| p + 1);
        let body = self.take_block(&ks, &mut i).unwrap_or(Block {
            stmts: Vec::new(),
            span: Span::new(node.end_byte(), node.end_byte()),
        });
        ForStmt {
            is_await,
            is_try,
            pattern: pattern.unwrap_or(Pattern {
                kind: PatternKind::Error,
                span,
            }),
            sequence: sequence.unwrap_or_else(|| Expr::error(span)),
            where_clause,
            body,
        }
    }

    fn do_stmt(&mut self, node: Node<'_>) -> DoStmt {
        let span = span_of(node);
        let ks = kids(node);
        let mut i = 0;
        let body = self.take_block(&ks, &mut i).unwrap_or(Block {
            stmts: Vec::new(),
            span,
        });
        let catches = ks
            .iter()
            .filter(|(_, c)| c.kind() == "catch_block")
            .map(|(_, c)| self.catch_clause(*c))
            .collect();
        DoStmt { body, catches }
    }

    fn catch_clause(&mut self, node: Node<'_>) -> CatchClause {
        let ks = kids(node);
        let mut pattern = None;
        let mut guard_expr = None;
        for &(field, c) in &ks {
            if field == Some("error") {
                pattern = Some(self.pattern(c, false));
            } else if c.kind() == "where_clause" {
                guard_expr = Some(self.where_clause(c));
            }
        }
        let mut i = 0;
        let body = self.take_block(&ks, &mut i).unwrap_or(Block {
            stmts: Vec::new(),
            span: Span::new(node.end_byte(), node.end_byte()),
        });
        CatchClause {
            pattern,
            guard_expr,
            body,
            span: span_of(node),
        }
    }

    fn switch_stmt(&mut self, node: Node<'_>) -> SwitchStmt {
        let span = span_of(node);
        let mut subject = None;
        let mut cases = Vec::new();
        for (field, c) in kids(node) {
            if field == Some("expr") && c.is_named() {
                subject = Some(self.expr(c));
            } else if c.kind() == "switch_entry" {
                cases.push(self.switch_case(c));
            } else if c.kind() == "directive" {
                self.unsupported(c, "`#if` inside a `switch`");
            }
        }
        SwitchStmt {
            subject: subject.unwrap_or_else(|| Expr::error(span)),
            cases,
            span,
        }
    }

    fn switch_case(&mut self, node: Node<'_>) -> SwitchCase {
        let mut case = SwitchCase {
            patterns: Vec::new(),
            is_default: false,
            is_unknown: false,
            guard_expr: None,
            body: Vec::new(),
            span: span_of(node),
        };
        let mut after_where = false;
        for (_, c) in kids(node) {
            match c.kind() {
                "switch_pattern" => {
                    for (_, p) in kids(c) {
                        if p.is_named() {
                            case.patterns.push(self.pattern(p, false));
                        }
                    }
                }
                "default_keyword" => case.is_default = true,
                "modifiers" => {
                    case.is_unknown = self.text(c).contains("unknown");
                }
                "where_keyword" => after_where = true,
                "statements" => case.body = self.statement_list(c),
                // A trailing `fallthrough` is a token of the entry, not of its statements.
                "fallthrough" => case.body.push(Stmt {
                    kind: StmtKind::Fallthrough,
                    span: span_of(c),
                }),
                _ if after_where && c.is_named() => {
                    case.guard_expr = Some(self.expr(c));
                    after_where = false;
                }
                _ => {}
            }
        }
        case
    }

    // -- patterns -------------------------------------------------------------------------------

    fn pattern(&mut self, node: Node<'_>, binding: bool) -> Pattern {
        let span = span_of(node);
        if !self.enter(node) {
            return Pattern {
                kind: PatternKind::Error,
                span,
            };
        }
        let pattern = match node.kind() {
            "pattern" => {
                let ks = kids(node);
                self.pattern_seq(&ks, binding, span)
            }
            "wildcard_pattern" => Pattern {
                kind: PatternKind::Wildcard,
                span,
            },
            "simple_identifier" if binding => Pattern {
                kind: PatternKind::Binding(self.ident(node)),
                span,
            },
            "ERROR" => Pattern {
                kind: PatternKind::Error,
                span,
            },
            _ => Pattern {
                kind: PatternKind::Expr(Box::new(self.expr(node))),
                span,
            },
        };
        self.leave();
        pattern
    }

    /// Assembles a pattern from a flat token / node sequence (the children of a `pattern` node
    /// or a flattened `case` condition).
    fn pattern_seq(&mut self, items: &[Kid<'_>], binding: bool, fallback: Span) -> Pattern {
        let span = kids_span(items, fallback);
        let make = |kind| Pattern { kind, span };
        let (Some(&(first_field, first)), Some(&(_, last))) = (items.first(), items.last()) else {
            return make(PatternKind::Error);
        };
        let rest = items.get(1..).unwrap_or(&[]);
        if is_tok(first, "case") {
            return self.pattern_seq(rest, binding, span);
        }
        if first.kind() == "value_binding_pattern" {
            let mutability = self.mutability(first);
            let inner = self.pattern_seq(rest, true, span);
            return make(PatternKind::ValueBinding {
                mutability,
                pattern: Box::new(inner),
            });
        }
        if is_tok(first, "is") {
            return match rest.iter().find(|(_, c)| c.is_named()) {
                Some(&(_, t)) => make(PatternKind::Is(self.ty(t))),
                None => make(PatternKind::Error),
            };
        }
        if let Some(as_pos) = items.iter().rposition(|(_, c)| is_tok(*c, "as")) {
            let sub = self.pattern_seq(items.get(..as_pos).unwrap_or(&[]), binding, span);
            let ty = items
                .get(as_pos + 1..)
                .and_then(|r| r.iter().find(|(_, c)| c.is_named()))
                .map_or(
                    Type {
                        kind: TypeKind::Error,
                        span,
                    },
                    |&(_, t)| self.ty(t),
                );
            return make(PatternKind::Cast {
                pattern: Box::new(sub),
                ty,
            });
        }
        if items.len() > 1 && is_tok(last, "?") {
            let sub = self.pattern_seq(items.get(..items.len() - 1).unwrap_or(&[]), binding, span);
            return make(PatternKind::Optional(Box::new(sub)));
        }
        if is_tok(first, ".") {
            if let Some(&(_, name)) = items.get(1)
                && name.kind() == "simple_identifier"
            {
                let args = self.pattern_args(items.get(2..).unwrap_or(&[]), binding, span);
                return make(PatternKind::EnumCase {
                    parent: None,
                    name: self.ident(name),
                    args,
                });
            }
            return make(PatternKind::Error);
        }
        // `Type.case` / `Type.case(…)` written with a type (catch clauses: `catch E.bad(let x)`).
        if first.kind() == "user_type"
            && items.get(1).is_some_and(|(_, c)| is_tok(*c, "."))
            && let Some(&(_, name)) = items.get(2)
            && name.kind() == "simple_identifier"
        {
            let args = self.pattern_args(items.get(3..).unwrap_or(&[]), binding, span);
            let parent = self.expr(first);
            return make(PatternKind::EnumCase {
                parent: Some(Box::new(parent)),
                name: self.ident(name),
                args,
            });
        }
        if items.len() >= 3
            && items.get(1).is_some_and(|(_, c)| is_tok(*c, "("))
            && matches!(first.kind(), "navigation_expression" | "simple_identifier")
        {
            let args = self.pattern_args(rest, binding, span);
            let (parent, name) = self.enum_case_head(first);
            return make(PatternKind::EnumCase { parent, name, args });
        }
        if is_tok(first, "(") && is_tok(last, ")") {
            let inner = items.get(1..items.len().saturating_sub(1)).unwrap_or(&[]);
            let mut elems = self.tuple_pattern_elems(inner, binding, span);
            if elems.len() == 1
                && elems.first().is_some_and(|e| e.label.is_none())
                && let Some(elem) = elems.pop()
            {
                return elem.pattern;
            }
            return make(PatternKind::Tuple(elems));
        }
        if items.len() == 1 {
            if first_field == Some("bound_identifier") {
                return make(PatternKind::Binding(self.ident(first)));
            }
            if first.is_named() {
                return self.pattern(first, binding);
            }
        }
        if let Some(&(_, node)) = items.iter().find(|(_, c)| c.is_named()) {
            self.unsupported(node, "This pattern form");
        }
        make(PatternKind::Error)
    }

    /// The `(…)` argument list of an enum-case pattern, if present.
    fn pattern_args(
        &mut self,
        items: &[Kid<'_>],
        binding: bool,
        span: Span,
    ) -> Option<Vec<TuplePatternElem>> {
        let (Some(&(_, open)), Some(&(_, close))) = (items.first(), items.last()) else {
            return None;
        };
        if !is_tok(open, "(") {
            return None;
        }
        let end = if is_tok(close, ")") {
            items.len() - 1
        } else {
            items.len()
        };
        let inner = items.get(1..end).unwrap_or(&[]);
        Some(self.tuple_pattern_elems(inner, binding, span))
    }

    fn tuple_pattern_elems(
        &mut self,
        items: &[Kid<'_>],
        binding: bool,
        span: Span,
    ) -> Vec<TuplePatternElem> {
        let mut elems = Vec::new();
        let mut depth = 0usize;
        let mut start = 0usize;
        let mut ranges = Vec::new();
        for (i, &(_, c)) in items.iter().enumerate() {
            if is_tok(c, "(") {
                depth += 1;
            } else if is_tok(c, ")") {
                depth = depth.saturating_sub(1);
            } else if is_tok(c, ",") && depth == 0 {
                ranges.push(start..i);
                start = i + 1;
            }
        }
        if start < items.len() {
            ranges.push(start..items.len());
        }
        for range in ranges {
            let elem = items.get(range).unwrap_or(&[]);
            let labelled = elem.len() >= 3
                && elem
                    .first()
                    .is_some_and(|(_, c)| c.kind() == "simple_identifier")
                && elem.get(1).is_some_and(|(_, c)| is_tok(*c, ":"));
            if labelled {
                let label = elem.first().map(|&(_, c)| self.ident(c));
                let pattern = self.pattern_seq(elem.get(2..).unwrap_or(&[]), binding, span);
                elems.push(TuplePatternElem { label, pattern });
            } else if !elem.is_empty() {
                let pattern = self.pattern_seq(elem, binding, span);
                elems.push(TuplePatternElem {
                    label: None,
                    pattern,
                });
            }
        }
        elems
    }

    fn enum_case_head(&mut self, node: Node<'_>) -> (Option<Box<Expr>>, Ident) {
        if node.kind() == "navigation_expression" {
            let expr = self.expr(node);
            if let ExprKind::Member { base, name } = expr.kind {
                return (Some(base), name);
            }
            return (
                None,
                Ident {
                    name: String::new(),
                    span: expr.span,
                },
            );
        }
        (None, self.ident(node))
    }

    fn mutability(&self, node: Node<'_>) -> Mutability {
        if self.text(node).trim_start().starts_with("let") {
            Mutability::Let
        } else {
            Mutability::Var
        }
    }

    // -- expressions ----------------------------------------------------------------------------

    pub(crate) fn expr(&mut self, node: Node<'_>) -> Expr {
        let span = span_of(node);
        if node.is_missing() || !self.enter(node) {
            return Expr::error(span);
        }
        let expr = self.expr_inner(node, span);
        self.leave();
        expr
    }

    fn named_child_expr(&mut self, node: Node<'_>, field: Option<&str>) -> Expr {
        let ks = kids(node);
        let found = ks
            .iter()
            .find(|(f, c)| c.is_named() && (field.is_none() || *f == field))
            .map(|(_, c)| *c);
        found.map_or_else(|| Expr::error(span_of(node)), |c| self.expr(c))
    }

    fn field_expr(&mut self, ks: &[Kid<'_>], field: &str, fallback: Span) -> Expr {
        ks.iter()
            .find(|(f, c)| *f == Some(field) && c.is_named())
            .map_or_else(
                || Expr::error(Span::new(fallback.end as usize, fallback.end as usize)),
                |(_, c)| self.expr(*c),
            )
    }

    /// Dispatch only: every arm is a small call so that the frame of this function (repeated
    /// at every nesting level) stays small in debug builds.
    fn expr_inner(&mut self, node: Node<'_>, span: Span) -> Expr {
        let kind = match node.kind() {
            "ERROR" | "bang" => ExprKind::Error,
            "simple_identifier" => self.identifier(node),
            "identifier" => return self.dotted_identifier(node),
            "self_expression" => ExprKind::SelfRef,
            "super_expression" => ExprKind::Super,
            "integer_literal" | "hex_literal" | "oct_literal" | "bin_literal" => {
                ExprKind::Int(self.text(node).trim().to_owned())
            }
            "real_literal" => ExprKind::Float(self.text(node).trim().to_owned()),
            "boolean_literal" => ExprKind::Bool(self.text(node).trim() == "true"),
            "nil_literal" => ExprKind::Nil,
            "line_string_literal" | "multi_line_string_literal" | "raw_string_literal" => {
                ExprKind::Str(self.string_lit(node))
            }
            "regex_literal" => ExprKind::Regex(self.written(node).to_owned()),
            "special_literal" | "selector_expression" => {
                ExprKind::MagicLiteral(self.text(node).trim().to_owned())
            }
            "array_literal" => self.array_literal(node),
            "dictionary_literal" => ExprKind::Dict(self.dictionary(node)),
            "tuple_expression" => return self.tuple(node, span),
            "navigation_expression" | "postfix_expression" | "call_expression"
                if self.misnested_postfix(node).is_some() =>
            {
                return self.binary_chain(node, Vec::new());
            }
            "navigation_expression" => return self.navigation(node, span),
            "prefix_expression" => return self.prefix(node, span),
            "postfix_expression" => return self.postfix(node, span),
            "call_expression" => return self.call(node, span),
            "constructor_expression" => return self.constructor(node, span),
            "macro_invocation" => ExprKind::Macro(Box::new(self.macro_expansion(node))),
            "lambda_literal" => ExprKind::Closure(Box::new(self.closure(node))),
            "additive_expression"
            | "multiplicative_expression"
            | "comparison_expression"
            | "equality_expression"
            | "conjunction_expression"
            | "disjunction_expression"
            | "bitwise_operation"
            | "infix_expression"
            | "nil_coalescing_expression" => return self.binary_chain(node, Vec::new()),
            "assignment" => return self.assignment(node, span),
            "ternary_expression" => self.ternary(node, span),
            "range_expression"
            | "open_start_range_expression"
            | "open_end_range_expression"
            | "fully_open_range" => return self.range(node, span),
            "as_expression" => self.cast(node, span),
            "check_expression" => self.check(node, span),
            "try_expression" => self.try_expr(node, span),
            "await_expression" => ExprKind::Await(Box::new(self.named_child_expr(node, None))),
            "unsafe_expression" | "consume_expression" => {
                let mut inner = self.named_child_expr(node, None);
                // `copy.items.append(x)`: a variable named `copy`, which the grammar reads as
                // the operator.
                if let Some(&(_, word)) = kids(node).first()
                    && self.text(word) != "unsafe"
                    && self.text(node).as_bytes().get(word.byte_range().len()) == Some(&b'.')
                {
                    let name = self.ident(word);
                    let base = Expr {
                        kind: ExprKind::Ident(name.name),
                        span: name.span,
                    };
                    if restore_base(&mut inner, &base) {
                        inner.span = span;
                    }
                }
                return inner;
            }
            "directly_assignable_expression" => {
                let mut inner = self.named_child_expr(node, None);
                inner.span = span;
                return inner;
            }
            "key_path_expression" => ExprKind::KeyPath(self.key_path(node)),
            "if_statement" => ExprKind::If(Box::new(self.if_stmt(node))),
            "switch_statement" => ExprKind::Switch(Box::new(self.switch_stmt(node))),
            "value_pack_expansion" => {
                ExprKind::PackExpansion(Box::new(self.named_child_expr(node, None)))
            }
            "value_parameter_pack" => {
                ExprKind::PackElement(Box::new(self.named_child_expr(node, None)))
            }
            k if is_type_kind(k) => ExprKind::Type(self.ty(node)),
            _ => self.unsupported_expr(node),
        };
        Expr { kind, span }
    }

    fn array_literal(&mut self, node: Node<'_>) -> ExprKind {
        let elems = kids(node)
            .iter()
            .filter(|(_, c)| c.is_named())
            .map(|(_, c)| self.expr(*c))
            .collect();
        ExprKind::Array(elems)
    }

    // -- operator chains ---------------------------------------------------------------------
    //
    // tree-sitter-swift nests binary operators with the wrong precedence (`a < b && c` is
    // `a < (b && c)`, `a && b || c` is `a && (b || c)`) and applies call, subscript, member and
    // `!`/`?` suffixes to a whole binary or prefix expression (`a + f(x)` is `(a + f)(x)`,
    // `!f(x)` is `(!f)(x)`). Chains are flattened into operands and operators and rebuilt with
    // Swift's precedence groups; misplaced suffixes move to the rightmost operand (ADR-0006).

    /// The postfix chain of `node` when its innermost target is a binary or prefix
    /// expression: that target, and the suffix nodes from the innermost outwards.
    fn misnested_postfix<'t>(&self, node: Node<'t>) -> Option<(Node<'t>, Vec<Node<'t>>)> {
        let mut chain = vec![node];
        let mut cur = node;
        // Bounded by the CST depth; iterative so that long chains cannot overflow the stack.
        loop {
            let target = postfix_target(cur)?;
            if is_postfix_kind(target.kind()) {
                chain.push(target);
                cur = target;
                continue;
            }
            if is_binary_kind(target.kind())
                || self.dotted_chain(target).is_some()
                || is_effect(target)
                || self.is_rotatable_prefix(target)
            {
                chain.reverse();
                return Some((target, chain));
            }
            return None;
        }
    }

    /// A prefix operator other than the implicit-member dot.
    fn is_rotatable_prefix(&self, node: Node<'_>) -> bool {
        node.kind() == "prefix_expression"
            && kids(node)
                .iter()
                .find(|(f, _)| *f == Some("operation"))
                .is_some_and(|(_, c)| self.text(*c).trim() != ".")
    }

    /// `.zero + x` reads as `.(zero + x)`: the operator chain under the dot, which belongs to
    /// its leftmost operand.
    fn dotted_chain<'t>(&self, node: Node<'t>) -> Option<Node<'t>> {
        if node.kind() != "prefix_expression" || self.is_rotatable_prefix(node) {
            return None;
        }
        let (_, target) = kids(node)
            .into_iter()
            .find(|(f, c)| *f == Some("target") && c.is_named())?;
        (is_binary_kind(target.kind()) && self.binary_parts(target).is_some()).then_some(target)
    }

    /// Lowers an operator chain rooted at `node` (a binary expression or a misnested postfix
    /// chain); `suffixes` apply to its rightmost operand.
    fn binary_chain(&mut self, node: Node<'_>, suffixes: Vec<Node<'_>>) -> Expr {
        enum Item<'t> {
            /// A chain or operand, its suffixes, and the dot in front of it.
            Node(Node<'t>, Vec<Node<'t>>, Option<Span>),
            Op(String),
        }
        let mut operands: Vec<(Node<'_>, Vec<Node<'_>>, Option<Span>)> = Vec::new();
        let mut ops: Vec<String> = Vec::new();
        let mut work = vec![Item::Node(node, suffixes, None)];
        while let Some(item) = work.pop() {
            match item {
                Item::Op(op) => ops.push(op),
                Item::Node(n, sfx, dot) => {
                    if is_binary_kind(n.kind())
                        && let Some((lhs, op, rhs)) = self.binary_parts(n)
                    {
                        work.push(Item::Node(rhs, sfx, None));
                        work.push(Item::Op(op));
                        work.push(Item::Node(lhs, Vec::new(), dot));
                    } else if let Some(chain) = self.dotted_chain(n) {
                        work.push(Item::Node(chain, sfx, Some(span_of(n))));
                    } else if is_postfix_kind(n.kind())
                        && let Some((base, mut chain)) = self.misnested_postfix(n)
                    {
                        chain.extend(sfx);
                        work.push(Item::Node(base, chain, dot));
                    } else {
                        operands.push((n, sfx, dot));
                    }
                }
            }
        }
        // The rebuilt tree is at most `ops.len()` levels deep.
        let mut entered = 0;
        for _ in 0..ops.len() {
            if !self.enter(node) {
                for _ in 0..entered {
                    self.leave();
                }
                return Expr::error(span_of(node));
            }
            entered += 1;
        }
        let mut exprs: Vec<Expr> = operands
            .into_iter()
            .map(|(n, sfx, dot)| {
                let e = self.with_suffixes(n, sfx);
                match dot {
                    Some(dot) => reroot_implicit(e, dot),
                    None => e,
                }
            })
            .collect();
        join_generic_members(&mut exprs, &mut ops);
        for _ in 0..entered {
            self.leave();
        }
        build_chain(exprs, ops).unwrap_or_else(|| Expr::error(span_of(node)))
    }

    /// `lhs`, operator and `rhs` of a binary CST node.
    fn binary_parts<'t>(&self, node: Node<'t>) -> Option<(Node<'t>, String, Node<'t>)> {
        let ks = kids(node);
        let field = |name: &str| {
            ks.iter()
                .find(|(f, c)| *f == Some(name) && c.is_named() && !c.is_missing())
                .map(|(_, c)| *c)
        };
        if node.kind() == "nil_coalescing_expression" {
            return Some((field("value")?, "??".to_owned(), field("if_nil")?));
        }
        let op = ks
            .iter()
            .find(|(f, _)| *f == Some("op"))
            .map(|(_, c)| self.text(*c).trim().to_owned())?;
        Some((field("lhs")?, op, field("rhs")?))
    }

    /// Lowers `node` with the postfix `suffixes` (innermost first) applied to it; a prefix
    /// operator or binary chain passes them on to its operand.
    fn with_suffixes(&mut self, node: Node<'_>, suffixes: Vec<Node<'_>>) -> Expr {
        let Some(last) = suffixes.last().copied() else {
            if is_binary_kind(node.kind()) && self.binary_parts(node).is_none() {
                return self.binary(node, span_of(node));
            }
            return self.expr(node);
        };
        let span = span_of(node).to(span_of(last));
        if is_binary_kind(node.kind()) && self.binary_parts(node).is_some() {
            return self.binary_chain(node, suffixes);
        }
        if self.dotted_chain(node).is_some() {
            return self.binary_chain(node, suffixes);
        }
        if self.is_rotatable_prefix(node) {
            let ks = kids(node);
            let op = ks
                .iter()
                .find(|(f, _)| *f == Some("operation"))
                .map_or(String::new(), |(_, c)| self.text(*c).trim().to_owned());
            let Some(target) = ks
                .iter()
                .find(|(f, c)| *f == Some("target") && c.is_named())
                .map(|(_, c)| *c)
            else {
                return Expr::error(span);
            };
            if !self.enter(node) {
                return Expr::error(span);
            }
            let operand = self.with_suffixes(target, suffixes);
            self.leave();
            let kind = match op.as_str() {
                "&" => ExprKind::InOut(Box::new(operand)),
                _ => ExprKind::Prefix {
                    op,
                    operand: Box::new(operand),
                },
            };
            return Expr { kind, span };
        }
        if is_effect(node)
            && let ks = kids(node)
            && let Some((_, inner)) = ks.iter().find(|(f, c)| *f == Some("expr") && c.is_named())
        {
            // `try? store.first(1) { … }`: `try` covers all that is on its right.
            if !self.enter(node) {
                return Expr::error(span);
            }
            let inner = Box::new(self.with_suffixes(*inner, suffixes));
            self.leave();
            let kind = if node.kind() == "try_expression" {
                ExprKind::Try {
                    kind: self.try_kind(&ks),
                    expr: inner,
                }
            } else {
                ExprKind::Await(inner)
            };
            return Expr { kind, span };
        }
        let mut base = self.expr(node);
        let mut entered = 0;
        for s in suffixes {
            if !self.enter(s) {
                base = Expr::error(span);
                break;
            }
            entered += 1;
            let span = base.span.to(span_of(s));
            base = match s.kind() {
                "call_expression" => self.call_on(Some(base), s, span),
                "navigation_expression" => self.navigation_on(Some(base), s, span),
                _ => self.postfix_on(Some(base), s, span),
            };
        }
        for _ in 0..entered {
            self.leave();
        }
        base
    }

    fn ternary(&mut self, node: Node<'_>, span: Span) -> ExprKind {
        let ks = kids(node);
        let cond = self.field_expr(&ks, "condition", span);
        let then = self.field_expr(&ks, "if_true", span);
        let otherwise = self.field_expr(&ks, "if_false", span);
        // `a ? x : b ? y : z` is read by the grammar as `(a ? x : b) ? y : z`; Swift's
        // ternary is right-associative: the last operand of the condition becomes the
        // condition of a ternary in the false branch.
        let nested = ks
            .iter()
            .any(|(f, c)| *f == Some("condition") && c.kind() == "ternary_expression");
        if nested && matches!(cond.kind, ExprKind::Ternary { .. }) {
            return reassociate_ternary(cond, then, otherwise, span).kind;
        }
        // `flags |= on ? 1 : 0` is read as `(flags |= on) ? 1 : 0`: the ternary is the operand.
        if let ExprKind::Assign { op, target, value } = cond.kind {
            let ExprKind::Binary {
                op: binary,
                lhs,
                rhs,
            } = value.kind
            else {
                return ExprKind::Assign { op, target, value };
            };
            let choice = Expr {
                span: rhs.span.to(otherwise.span),
                kind: ExprKind::Ternary {
                    cond: rhs,
                    then: Box::new(then),
                    otherwise: Box::new(otherwise),
                },
            };
            return ExprKind::Assign {
                op,
                target,
                value: Box::new(Expr {
                    kind: ExprKind::Binary {
                        op: binary,
                        lhs,
                        rhs: Box::new(choice),
                    },
                    span,
                }),
            };
        }
        ExprKind::Ternary {
            cond: Box::new(cond),
            then: Box::new(then),
            otherwise: Box::new(otherwise),
        }
    }

    fn cast(&mut self, node: Node<'_>, span: Span) -> ExprKind {
        let ks = kids(node);
        let value = self.field_expr(&ks, "expr", span);
        let op = ks
            .iter()
            .find(|(_, c)| c.kind() == "as_operator")
            .map_or("as", |(_, c)| self.text(*c).trim());
        let kind = match op {
            "as?" => CastKind::Optional,
            "as!" => CastKind::Forced,
            _ => CastKind::Plain,
        };
        let ty = self.field_type(&ks, &["name", "type"], span);
        ExprKind::Cast {
            expr: Box::new(value),
            kind,
            ty,
        }
    }

    fn check(&mut self, node: Node<'_>, span: Span) -> ExprKind {
        let ks = kids(node);
        let value = self.field_expr(&ks, "target", span);
        let ty = self.field_type(&ks, &["name", "type"], span);
        ExprKind::Is {
            expr: Box::new(value),
            ty,
        }
    }

    fn try_expr(&mut self, node: Node<'_>, span: Span) -> ExprKind {
        let ks = kids(node);
        let value = self.field_expr(&ks, "expr", span);
        ExprKind::Try {
            kind: self.try_kind(&ks),
            expr: Box::new(value),
        }
    }

    fn try_kind(&self, ks: &[(Option<&str>, Node<'_>)]) -> TryKind {
        let op = ks
            .iter()
            .find(|(_, c)| c.kind() == "try_operator")
            .map_or(String::new(), |(_, c)| compact(self.text(*c)));
        match op.as_str() {
            "try?" => TryKind::Optional,
            "try!" => TryKind::Forced,
            _ => TryKind::Plain,
        }
    }

    fn unsupported_expr(&mut self, node: Node<'_>) -> ExprKind {
        let kind = node.kind();
        let what = match kind {
            "key_path_string_expression" => "`#keyPath`",
            "playground_literal" => "Playground literals",
            _ => "This expression",
        };
        self.unsupported(node, what);
        ExprKind::Unsupported(kind.to_owned())
    }

    fn dotted_identifier(&mut self, node: Node<'_>) -> Expr {
        let mut expr: Option<Expr> = None;
        for (_, c) in kids(node) {
            if c.kind() == "simple_identifier" {
                let ident = self.ident(c);
                expr = Some(match expr {
                    None => Expr {
                        kind: ExprKind::Ident(ident.name),
                        span: ident.span,
                    },
                    Some(base) => {
                        let span = base.span.to(ident.span);
                        member(base, ident, span)
                    }
                });
            }
        }
        expr.unwrap_or_else(|| Expr::error(span_of(node)))
    }

    fn dictionary(&mut self, node: Node<'_>) -> Vec<(Expr, Expr)> {
        let mut pairs = Vec::new();
        let mut key: Option<Expr> = None;
        for (field, c) in kids(node) {
            match field {
                Some("key") if c.is_named() => key = Some(self.expr(c)),
                Some("value") if c.is_named() => {
                    let value = self.expr(c);
                    let k = key.take().unwrap_or_else(|| Expr::error(value.span));
                    pairs.push((k, value));
                }
                _ => {}
            }
        }
        pairs
    }

    fn tuple(&mut self, node: Node<'_>, span: Span) -> Expr {
        let mut elems = Vec::new();
        let mut label = None;
        for (field, c) in kids(node) {
            match field {
                Some("name") => label = Some(self.ident(c)),
                Some("value") if c.is_named() => elems.push(TupleElem {
                    label: label.take(),
                    value: self.expr(c),
                }),
                _ => {}
            }
        }
        if elems.len() == 1
            && elems.first().is_some_and(|e| e.label.is_none())
            && let Some(elem) = elems.pop()
        {
            // `(user?.name).orEmpty`: an optional chain ends at its parentheses.
            if !has_optional_link(&elem.value) {
                return elem.value;
            }
            elems.push(elem);
        }
        Expr {
            kind: ExprKind::Tuple(elems),
            span,
        }
    }

    fn navigation(&mut self, node: Node<'_>, span: Span) -> Expr {
        self.navigation_on(None, node, span)
    }

    /// `base.name` / `base?.name`; `given` replaces the lowered target (re-associated chains).
    fn navigation_on(&mut self, given: Option<Expr>, node: Node<'_>, span: Span) -> Expr {
        let mut base: Option<Expr> = None;
        let mut given = given;
        let mut optional: Option<Node<'_>> = None;
        let mut suffix: Option<Node<'_>> = None;
        for (field, c) in kids(node) {
            match field {
                Some("target") if c.is_named() => {
                    base = Some(match given.take() {
                        Some(g) => g,
                        None => self.expr(c),
                    });
                }
                Some("target") if is_tok(c, "?") => optional = Some(c),
                Some("suffix") => suffix = Some(c),
                Some("element") if c.is_named() => {
                    base = Some(Expr {
                        kind: ExprKind::Type(self.ty(c)),
                        span: span_of(c),
                    });
                }
                _ => {}
            }
        }
        let mut base = base
            .unwrap_or_else(|| Expr::error(Span::new(span.start as usize, span.start as usize)));
        if let Some(q) = optional {
            let s = base.span.to(span_of(q));
            base = optional_chain(base, s);
        }
        let name = suffix.and_then(|s| {
            kids(s)
                .iter()
                .find(|(f, c)| *f == Some("suffix") && c.is_named() && !c.is_missing())
                .map(|(_, c)| self.ident(*c))
        });
        match name {
            Some(name) => member(base, name, span),
            // `base.` with no member yet: keep the healthy base (the CST walk reports the gap).
            None => base,
        }
    }

    fn prefix(&mut self, node: Node<'_>, span: Span) -> Expr {
        if self.dotted_chain(node).is_some() {
            return self.binary_chain(node, Vec::new());
        }
        let ks = kids(node);
        let op = ks
            .iter()
            .find(|(f, _)| *f == Some("operation"))
            .map_or(String::new(), |(_, c)| self.text(*c).trim().to_owned());
        let target = ks
            .iter()
            .find(|(f, c)| *f == Some("target") && c.is_named())
            .map(|(_, c)| *c);
        let Some(target) = target else {
            return Expr::error(span);
        };
        let operand = self.expr(target);
        let kind = match op.as_str() {
            // `Page<Product>.self`, split at the angle brackets (`binary_expr`).
            "." if matches!(operand.kind, ExprKind::SelfRef) => ExprKind::ImplicitMember(Ident {
                name: "self".to_owned(),
                span: operand.span,
            }),
            "." => return reroot_implicit(operand, span),
            "&" => ExprKind::InOut(Box::new(operand)),
            _ => ExprKind::Prefix {
                op,
                operand: Box::new(operand),
            },
        };
        Expr { kind, span }
    }

    fn postfix(&mut self, node: Node<'_>, span: Span) -> Expr {
        self.postfix_on(None, node, span)
    }

    fn postfix_on(&mut self, given: Option<Expr>, node: Node<'_>, span: Span) -> Expr {
        let ks = kids(node);
        let operand = match given {
            Some(g) => g,
            None => self.field_expr(&ks, "target", span),
        };
        let op = ks
            .iter()
            .find(|(f, _)| *f == Some("operation"))
            .map_or(String::new(), |(_, c)| self.text(*c).trim().to_owned());
        if op == "!" {
            return force_unwrap(operand, span);
        }
        Expr {
            kind: ExprKind::Postfix {
                op,
                operand: Box::new(operand),
            },
            span,
        }
    }

    fn binary(&mut self, node: Node<'_>, span: Span) -> Expr {
        let ks = kids(node);
        let lhs = self.field_expr(&ks, "lhs", span);
        let rhs = self.field_expr(&ks, "rhs", span);
        let op = ks
            .iter()
            .find(|(f, _)| *f == Some("op"))
            .map_or("", |(_, c)| self.text(*c).trim());
        binary_expr(op, lhs, rhs, span)
    }

    fn assignment(&mut self, node: Node<'_>, span: Span) -> Expr {
        let ks = kids(node);
        let target = self.field_expr(&ks, "target", span);
        let value = self.field_expr(&ks, "result", span);
        let op_text = ks
            .iter()
            .find(|(f, _)| *f == Some("operator"))
            .map_or("=", |(_, c)| self.text(*c).trim());
        let op = match op_text {
            "=" => AssignOp::Assign,
            "+=" => AssignOp::Add,
            "-=" => AssignOp::Sub,
            "*=" => AssignOp::Mul,
            "/=" => AssignOp::Div,
            "%=" => AssignOp::Rem,
            other => return binary_expr(other, target, value, span),
        };
        Expr {
            kind: ExprKind::Assign {
                op,
                target: Box::new(target),
                value: Box::new(value),
            },
            span,
        }
    }

    fn range(&mut self, node: Node<'_>, span: Span) -> Expr {
        let mut start = None;
        let mut end = None;
        let mut closed = true;
        for (field, c) in kids(node) {
            match field {
                Some("start") if c.is_named() => start = Some(Box::new(self.expr(c))),
                Some("end") if c.is_named() => end = Some(Box::new(self.expr(c))),
                _ if is_tok(c, "..<") => closed = false,
                _ => {}
            }
        }
        Expr {
            kind: ExprKind::Range { start, end, closed },
            span,
        }
    }

    fn call(&mut self, node: Node<'_>, span: Span) -> Expr {
        self.call_on(None, node, span)
    }

    fn call_on(&mut self, given: Option<Expr>, node: Node<'_>, span: Span) -> Expr {
        let ks = kids(node);
        // `-(x)`, `!(a && b)`: the grammar reads a prefix operator before parentheses as a
        // call of the operator.
        if given.is_none()
            && let Some(&(_, op)) = ks.first()
            && let Some(spelling) = match op.kind() {
                "bang" => Some("!"),
                k @ ("-" | "+" | "!" | "~") if !op.is_named() => Some(k),
                _ => None,
            }
            && let Some(&(_, suffix)) = ks.iter().find(|(_, c)| c.kind() == "call_suffix")
        {
            let (mut args, is_subscript, trailing) = self.call_suffix(suffix);
            if !is_subscript
                && trailing.is_empty()
                && args.len() == 1
                && args.first().is_some_and(|a| a.label.is_none())
                && let Some(arg) = args.pop()
            {
                return Expr {
                    kind: ExprKind::Prefix {
                        op: spelling.to_owned(),
                        operand: Box::new(arg.value),
                    },
                    span,
                };
            }
            return Expr::error(span);
        }
        let callee_node = ks
            .iter()
            .find(|(_, c)| c.is_named() && c.kind() != "call_suffix")
            .map(|(_, c)| *c);
        let callee = match (given, callee_node) {
            (Some(g), _) => g,
            (None, Some(c)) => match self.literal_as_type(c) {
                Some(ty) => Expr {
                    kind: ExprKind::Type(ty),
                    span: span_of(c),
                },
                None => self.expr(c),
            },
            (None, None) => Expr::error(Span::new(span.start as usize, span.start as usize)),
        };
        let Some(&(_, suffix)) = ks.iter().find(|(_, c)| c.kind() == "call_suffix") else {
            return callee;
        };
        // `onSelect?(item)`: nothing is called when the function is nil.
        let callee = if ks.iter().any(|(_, c)| c.kind() == "?") {
            Expr {
                span: callee.span,
                kind: ExprKind::OptionalChain(Box::new(callee)),
            }
        } else {
            callee
        };
        if let Some(labels) = self.compound_labels(suffix) {
            return compound_reference(callee, &labels, span);
        }
        let (args, is_subscript, trailing) = self.call_suffix(suffix);
        if is_subscript {
            let sub = subscript(callee, args, span);
            if trailing.is_empty() {
                return sub;
            }
            return Expr {
                kind: ExprKind::Call(Box::new(Call {
                    callee: sub,
                    args: Vec::new(),
                    trailing,
                })),
                span,
            };
        }
        let has_parens = kids(suffix)
            .iter()
            .any(|(_, c)| c.kind() == "value_arguments");
        // `f(x) { … }` split by the grammar into `(f(x)) { … }` (in some declaration
        // contexts): Swift attaches trailing closures to the call itself.
        let mut callee = callee;
        if !has_parens
            && !trailing.is_empty()
            && let ExprKind::Call(inner) = &mut callee.kind
            && inner.trailing.is_empty()
        {
            inner.trailing = trailing;
            callee.span = span;
            return callee;
        }
        // `c ? a : b.f { … }` read by the grammar as `(c ? a : b.f) { … }`: the trailing
        // closure belongs to the last operand.
        if !has_parens
            && !trailing.is_empty()
            && callee_node.is_some_and(|c| c.kind() == "ternary_expression")
            && let ExprKind::Ternary { otherwise, .. } = &mut callee.kind
        {
            let last = std::mem::replace(otherwise.as_mut(), Expr::error(span));
            let last_span = Span::new(last.span.start as usize, span.end as usize);
            **otherwise = match last.kind {
                ExprKind::Call(mut inner) if inner.trailing.is_empty() => {
                    inner.trailing = trailing;
                    Expr {
                        kind: ExprKind::Call(inner),
                        span: last_span,
                    }
                }
                kind => Expr {
                    kind: ExprKind::Call(Box::new(Call {
                        callee: Expr {
                            kind,
                            span: last.span,
                        },
                        args,
                        trailing,
                    })),
                    span: last_span,
                },
            };
            callee.span = span;
            return callee;
        }
        Expr {
            kind: ExprKind::Call(Box::new(Call {
                callee,
                args,
                trailing,
            })),
            span,
        }
    }

    fn constructor(&mut self, node: Node<'_>, span: Span) -> Expr {
        let ks = kids(node);
        let ty = self.field_type(&ks, &["constructed_type"], span);
        let callee = type_as_callee(ty);
        let (args, trailing) = match ks.iter().find(|(_, c)| c.kind() == "constructor_suffix") {
            Some(&(_, s)) => {
                let (args, _, trailing) = self.call_suffix(s);
                (args, trailing)
            }
            None => (Vec::new(), Vec::new()),
        };
        Expr {
            kind: ExprKind::Call(Box::new(Call {
                callee,
                args,
                trailing,
            })),
            span,
        }
    }

    /// `[T]` / `[K: V]` literals used as types in `[String]()`.
    fn literal_as_type(&mut self, node: Node<'_>) -> Option<Type> {
        let looks_like_type = |lw: &Self, n: Node<'_>| -> bool {
            n.kind() == "simple_identifier"
                && lw
                    .text(n)
                    .trim()
                    .chars()
                    .next()
                    .is_some_and(char::is_uppercase)
        };
        let named: Vec<_> = kids(node)
            .into_iter()
            .filter(|(_, c)| c.is_named())
            .collect();
        match (node.kind(), named.as_slice()) {
            ("array_literal", [(_, elem)]) if looks_like_type(self, *elem) => Some(Type {
                kind: TypeKind::Array(Box::new(self.ty(*elem))),
                span: span_of(node),
            }),
            ("dictionary_literal", [(_, k), (_, v)])
                if looks_like_type(self, *k) && looks_like_type(self, *v) =>
            {
                Some(Type {
                    kind: TypeKind::Dictionary {
                        key: Box::new(self.ty(*k)),
                        value: Box::new(self.ty(*v)),
                    },
                    span: span_of(node),
                })
            }
            _ => None,
        }
    }

    /// Arguments, whether they are subscript brackets, and trailing closures of a call suffix.
    fn call_suffix(&mut self, node: Node<'_>) -> (Vec<Arg>, bool, Vec<TrailingClosure>) {
        let mut args = Vec::new();
        let mut is_subscript = false;
        let mut trailing = Vec::new();
        let mut label = None;
        for (field, c) in kids(node) {
            match c.kind() {
                "value_arguments" => {
                    is_subscript = kids(c).first().is_some_and(|(_, t)| is_tok(*t, "["));
                    args = self.value_arguments(c);
                }
                "lambda_literal" => trailing.push(TrailingClosure {
                    label: label.take(),
                    closure: self.closure(c),
                }),
                "simple_identifier" if field == Some("name") => label = Some(self.ident(c)),
                _ => {}
            }
        }
        (args, is_subscript, trailing)
    }

    /// The argument labels of a function named in full (`items(with:and:)`).
    fn compound_labels(&self, suffix: Node<'_>) -> Option<Vec<Ident>> {
        let (_, list) = kids(suffix)
            .into_iter()
            .find(|(_, c)| c.kind() == "value_arguments")?;
        let mut labels = Vec::new();
        for (_, a) in kids(list) {
            if a.kind() != "value_argument" {
                continue;
            }
            for (field, c) in kids(a) {
                if field == Some("reference_specifier") {
                    labels.push(self.ident(c));
                } else if c.is_named() {
                    return None;
                }
            }
        }
        (!labels.is_empty()).then_some(labels)
    }

    fn value_arguments(&mut self, node: Node<'_>) -> Vec<Arg> {
        kids(node)
            .iter()
            .filter(|(_, c)| c.kind() == "value_argument")
            .map(|(_, c)| self.value_argument(*c))
            .collect()
    }

    fn value_argument(&mut self, node: Node<'_>) -> Arg {
        let span = span_of(node);
        let mut label = None;
        let mut value = None;
        for (field, c) in kids(node) {
            match field {
                Some("name") => label = Some(self.label_ident(c)),
                Some("value") if c.is_named() => value = Some(self.expr(c)),
                Some("value") => {
                    // An operator passed as a function (`reduce(0, +)`) is a reference to it.
                    let op = self.text(c).trim();
                    let kind =
                        if !op.is_empty() && op.chars().all(|ch| "+-*/%<>=!&|^~?.".contains(ch)) {
                            ExprKind::Ident(op.to_owned())
                        } else {
                            ExprKind::Unsupported(c.kind().to_owned())
                        };
                    value = Some(Expr {
                        kind,
                        span: span_of(c),
                    });
                }
                _ => {}
            }
        }
        let value = value.unwrap_or_else(|| {
            if label.is_some() {
                self.unsupported(node, "A function reference by argument labels");
                Expr {
                    kind: ExprKind::Unsupported("value_argument".to_owned()),
                    span,
                }
            } else {
                Expr::error(span)
            }
        });
        Arg { label, value, span }
    }

    fn label_ident(&self, node: Node<'_>) -> Ident {
        Ident {
            name: strip_backticks(self.text(node).trim().trim_end_matches(':')).to_owned(),
            span: span_of(node),
        }
    }

    fn macro_expansion(&mut self, node: Node<'_>) -> MacroExpansion {
        let mut name = Ident {
            name: String::new(),
            span: span_of(node),
        };
        let mut generic_args = Vec::new();
        let mut args = Vec::new();
        let mut trailing = Vec::new();
        for (_, c) in kids(node) {
            match c.kind() {
                "simple_identifier" => name = self.ident(c),
                "type_parameters" => {
                    for (_, p) in kids(c) {
                        if p.kind() == "type_parameter"
                            && let Some(&(_, t)) = kids(p).iter().find(|(_, t)| t.is_named())
                        {
                            generic_args.push(self.ty(t));
                        }
                    }
                }
                "call_suffix" => {
                    let (a, _, t) = self.call_suffix(c);
                    args = a;
                    trailing = t;
                }
                _ => {}
            }
        }
        MacroExpansion {
            name,
            generic_args,
            args,
            trailing,
        }
    }

    fn identifier(&mut self, node: Node<'_>) -> ExprKind {
        let name = strip_backticks(self.text(node));
        if let Some(n) = name.strip_prefix('$').and_then(|n| n.parse::<u8>().ok()) {
            self.shorthand = self.shorthand.max(n.saturating_add(1));
        }
        ExprKind::Ident(name.to_owned())
    }

    fn closure(&mut self, node: Node<'_>) -> Closure {
        let span = span_of(node);
        let mut closure = Closure {
            attrs: Vec::new(),
            captures: Vec::new(),
            params: None,
            shorthand: 0,
            effects: Effects::default(),
            result: None,
            body: Vec::new(),
            span,
        };
        if !self.enter(node) {
            return closure;
        }
        let outer = std::mem::take(&mut self.shorthand);
        for (field, c) in kids(node) {
            match (field, c.kind()) {
                (_, "attribute") => closure.attrs.push(self.attribute(c)),
                (Some("captures"), _) => closure.captures = self.captures(c),
                (Some("type"), "lambda_function_type") => self.lambda_type(c, &mut closure),
                (_, "statements") => closure.body = self.statement_list(c),
                _ => {}
            }
        }
        self.leave();
        closure.shorthand = std::mem::replace(&mut self.shorthand, outer);
        closure
    }

    fn captures(&mut self, node: Node<'_>) -> Vec<Capture> {
        let mut out = Vec::new();
        for (_, item) in kids(node) {
            if item.kind() != "capture_list_item" {
                continue;
            }
            let mut ownership = None;
            let mut name = None;
            let mut value = None;
            for (field, c) in kids(item) {
                match (field, c.kind()) {
                    (_, "ownership_modifier") => ownership = Some(compact(self.text(c))),
                    (Some("name"), _) => name = Some(self.ident(c)),
                    (Some("value"), _) if c.is_named() => value = Some(self.expr(c)),
                    _ => {}
                }
            }
            if let Some(name) = name {
                out.push(Capture {
                    ownership,
                    name,
                    value,
                });
            }
        }
        out
    }

    fn lambda_type(&mut self, node: Node<'_>, closure: &mut Closure) {
        let mut after_arrow = false;
        for (_, c) in kids(node) {
            match c.kind() {
                "lambda_function_type_parameters" => {
                    closure.params = Some(
                        kids(c)
                            .iter()
                            .filter(|(_, p)| p.kind() == "lambda_parameter")
                            .map(|(_, p)| self.param(*p))
                            .collect(),
                    );
                }
                "->" => after_arrow = true,
                k if after_arrow && is_type_kind(k) => closure.result = Some(self.ty(c)),
                _ => self.effect(c, &mut closure.effects),
            }
        }
        if closure.params.is_none() {
            closure.params = Some(Vec::new());
        }
    }

    /// Records `async` / `throws` / `rethrows` / `throws(E)` into `effects`.
    fn effect(&mut self, node: Node<'_>, effects: &mut Effects) {
        match node.kind() {
            "async" if !node.is_named() => effects.is_async = true,
            "throws" => {
                effects.throws = Some(if self.text(node).trim() == "rethrows" {
                    Throws::Rethrows
                } else {
                    Throws::Untyped
                });
            }
            "throws_clause" => {
                let ks = kids(node);
                effects.throws = Some(match ks.iter().find(|(_, c)| is_type_kind(c.kind())) {
                    Some(&(_, t)) => Throws::Typed(Box::new(self.ty(t))),
                    None => Throws::Untyped,
                });
            }
            _ => {}
        }
    }

    // -- strings --------------------------------------------------------------------------------

    fn string_lit(&mut self, node: Node<'_>) -> StringLit {
        let mut pieces = Vec::new();
        let mut open: Option<Vec<Arg>> = None;
        for (field, c) in kids(node) {
            match c.kind() {
                "line_str_text" | "multi_line_str_text" | "raw_str_part" | "raw_str_end_part" => {
                    pieces.push(Piece::Raw(self.text(c).to_owned()));
                }
                "str_escaped_char" => {
                    let (text, continuation) = unescape(self.text(c));
                    pieces.push(Piece::Escaped(text, continuation));
                }
                "\\(" if !c.is_named() => open = Some(Vec::new()),
                "interpolated_expression" => {
                    let arg = self.interpolated(c);
                    match open.as_mut() {
                        Some(args) => args.push(arg),
                        None => pieces.push(Piece::Interp(vec![arg])),
                    }
                }
                ")" if !c.is_named() => {
                    if let Some(args) = open.take() {
                        pieces.push(Piece::Interp(args));
                    }
                }
                "raw_str_interpolation" => {
                    let args = kids(c)
                        .iter()
                        .filter(|(_, k)| k.kind() == "interpolated_expression")
                        .map(|(_, k)| self.interpolated(*k))
                        .collect();
                    pieces.push(Piece::Interp(args));
                }
                "\"" if field == Some("text") => pieces.push(Piece::Raw("\"".to_owned())),
                _ => {}
            }
        }
        if let Some(args) = open {
            pieces.push(Piece::Interp(args));
        }
        let kind = match node.kind() {
            "multi_line_string_literal" => StringKind::MultiLine,
            "raw_string_literal" => StringKind::Raw(strip_raw_delimiters(&mut pieces)),
            _ => StringKind::Line,
        };
        let multiline = match kind {
            StringKind::MultiLine => true,
            StringKind::Raw(_) => self
                .text(node)
                .trim_start_matches('#')
                .starts_with("\"\"\""),
            StringKind::Line => false,
        };
        if multiline {
            dedent(&mut pieces);
        }
        StringLit {
            segments: merge_pieces(pieces),
            kind,
        }
    }

    fn interpolated(&mut self, node: Node<'_>) -> Arg {
        let span = span_of(node);
        let mut label = None;
        let mut value = None;
        for (field, c) in kids(node) {
            match field {
                Some("name") => label = Some(self.label_ident(c)),
                Some("value") if c.is_named() => value = Some(self.expr(c)),
                _ => {}
            }
        }
        Arg {
            label,
            value: value.unwrap_or_else(|| Expr::error(span)),
            span,
        }
    }

    fn key_path(&mut self, node: Node<'_>) -> KeyPath {
        let mut root = None;
        let mut components = Vec::new();
        for (_, c) in kids(node) {
            match c.kind() {
                "type_identifier" | "array_type" | "dictionary_type" if root.is_none() => {
                    root = Some(self.ty(c));
                }
                "type_arguments" => {
                    let args: Vec<Type> = kids(c)
                        .iter()
                        .filter(|(_, t)| is_type_kind(t.kind()))
                        .map(|(_, t)| self.ty(*t))
                        .collect();
                    if let Some(Type {
                        kind: TypeKind::Named(components),
                        ..
                    }) = root.as_mut()
                        && let Some(last) = components.last_mut()
                    {
                        last.args = args;
                    }
                }
                "simple_identifier" => components.push(KeyPathComponent::Property(self.ident(c))),
                "bang" => components.push(KeyPathComponent::ForceUnwrap),
                "?" if !c.is_named() => components.push(KeyPathComponent::OptionalChain),
                "value_argument" => {
                    components.push(KeyPathComponent::Subscript(vec![self.value_argument(c)]));
                }
                _ => {}
            }
        }
        KeyPath { root, components }
    }

    // -- types ----------------------------------------------------------------------------------

    pub(crate) fn ty(&mut self, node: Node<'_>) -> Type {
        let span = span_of(node);
        if node.is_missing() || !self.enter(node) {
            return Type {
                kind: TypeKind::Error,
                span,
            };
        }
        let kind = self.type_kind(node, span);
        self.leave();
        Type { kind, span }
    }

    /// The first type in one of `fields` of `ks` (with a following `!` making it implicitly
    /// unwrapped), or an error type.
    fn field_type(&mut self, ks: &[Kid<'_>], fields: &[&str], fallback: Span) -> Type {
        let pos = ks
            .iter()
            .position(|(f, c)| f.is_some_and(|f| fields.contains(&f)) && is_type_kind(c.kind()));
        let Some(pos) = pos else {
            return Type {
                kind: TypeKind::Error,
                span: fallback,
            };
        };
        let Some(&(_, node)) = ks.get(pos) else {
            return Type {
                kind: TypeKind::Error,
                span: fallback,
            };
        };
        let ty = self.ty(node);
        match ks.get(pos + 1) {
            Some(&(_, bang)) if is_tok(bang, "!") => Type {
                span: ty.span.to(span_of(bang)),
                kind: TypeKind::ImplicitlyUnwrapped(Box::new(ty)),
            },
            _ => ty,
        }
    }

    fn type_kind(&mut self, node: Node<'_>, span: Span) -> TypeKind {
        let first_type = |lw: &mut Self, n: Node<'_>| -> Type {
            let ks = kids(n);
            match ks.iter().find(|(_, c)| is_type_kind(c.kind())) {
                Some(&(_, t)) => lw.ty(t),
                None => Type {
                    kind: TypeKind::Error,
                    span: span_of(n),
                },
            }
        };
        match node.kind() {
            "user_type" => self.user_type(node),
            "type_identifier" | "simple_identifier" => TypeKind::Named(vec![TypeComponent {
                name: self.ident(node),
                args: Vec::new(),
            }]),
            "identifier" => TypeKind::Named(
                kids(node)
                    .iter()
                    .filter(|(_, c)| c.kind() == "simple_identifier")
                    .map(|(_, c)| TypeComponent {
                        name: self.ident(*c),
                        args: Vec::new(),
                    })
                    .collect(),
            ),
            "array_type" => TypeKind::Array(Box::new(first_type(self, node))),
            "dictionary_type" => {
                let types: Vec<Node<'_>> = kids(node)
                    .iter()
                    .filter(|(_, c)| is_type_kind(c.kind()))
                    .map(|(_, c)| *c)
                    .collect();
                match types.as_slice() {
                    [k, v] => TypeKind::Dictionary {
                        key: Box::new(self.ty(*k)),
                        value: Box::new(self.ty(*v)),
                    },
                    _ => TypeKind::Error,
                }
            }
            "optional_type" => TypeKind::Optional(Box::new(first_type(self, node))),
            "tuple_type" => {
                let mut elems = self.tuple_type_elems(node);
                if elems.len() == 1
                    && elems.first().is_some_and(|e| e.label.is_none())
                    && let Some(elem) = elems.pop()
                {
                    return elem.ty.kind;
                }
                TypeKind::Tuple(elems)
            }
            "function_type" => {
                let mut params = Vec::new();
                let mut effects = Effects::default();
                let mut result = None;
                let mut after_arrow = false;
                for (field, c) in kids(node) {
                    match (field, c.kind()) {
                        (Some("params"), "tuple_type") => params = self.tuple_type_elems(c),
                        (_, "->") => after_arrow = true,
                        (_, k) if after_arrow && is_type_kind(k) => result = Some(self.ty(c)),
                        _ => self.effect(c, &mut effects),
                    }
                }
                TypeKind::Function {
                    params,
                    effects,
                    result: Box::new(result.unwrap_or(Type {
                        kind: TypeKind::Error,
                        span,
                    })),
                }
            }
            "opaque_type" => TypeKind::Opaque(Box::new(first_type(self, node))),
            "existential_type" => TypeKind::Existential(Box::new(first_type(self, node))),
            "metatype" => TypeKind::Metatype {
                base: Box::new(first_type(self, node)),
                is_protocol: self.text(node).trim_end().ends_with("Protocol"),
            },
            "protocol_composition_type" => TypeKind::Composition(
                kids(node)
                    .iter()
                    .filter(|(_, c)| is_type_kind(c.kind()))
                    .map(|(_, c)| self.ty(*c))
                    .collect(),
            ),
            "suppressed_constraint" => {
                match kids(node).iter().find(|(f, _)| *f == Some("suppressed")) {
                    Some(&(_, c)) => TypeKind::Suppressed(self.ident(c)),
                    None => TypeKind::Error,
                }
            }
            "type_pack_expansion" => TypeKind::PackExpansion(Box::new(first_type(self, node))),
            "type_parameter_pack" => TypeKind::PackElement(Box::new(first_type(self, node))),
            "ERROR" => TypeKind::Error,
            _ => {
                self.unsupported(node, "This type syntax");
                TypeKind::Error
            }
        }
    }

    fn user_type(&mut self, node: Node<'_>) -> TypeKind {
        let mut components: Vec<TypeComponent> = Vec::new();
        for (_, c) in kids(node) {
            match c.kind() {
                "type_identifier" | "simple_identifier" => components.push(TypeComponent {
                    name: self.ident(c),
                    args: Vec::new(),
                }),
                "type_arguments" => {
                    let args: Vec<Type> = kids(c)
                        .iter()
                        .filter(|(_, t)| is_type_kind(t.kind()))
                        .map(|(_, t)| self.ty(*t))
                        .collect();
                    if let Some(last) = components.last_mut() {
                        last.args = args;
                    }
                }
                _ => {}
            }
        }
        let is_meta = components.len() > 1
            && components.last().is_some_and(|c| {
                matches!(c.name.as_str(), "Type" | "Protocol") && c.args.is_empty()
            });
        if is_meta && let Some(last) = components.pop() {
            let base_span = components
                .first()
                .map(|c| c.name.span)
                .unwrap_or(last.name.span)
                .to(components.last().map_or(last.name.span, |c| c.name.span));
            return TypeKind::Metatype {
                base: Box::new(Type {
                    kind: TypeKind::Named(components),
                    span: base_span,
                }),
                is_protocol: last.name.name == "Protocol",
            };
        }
        if components.is_empty() {
            TypeKind::Error
        } else {
            TypeKind::Named(components)
        }
    }

    fn tuple_type_elems(&mut self, node: Node<'_>) -> Vec<TupleTypeElem> {
        let mut elems = Vec::new();
        for (_, item) in kids(node) {
            if item.kind() != "tuple_type_item" {
                continue;
            }
            let mut label = None;
            let mut ty = None;
            for (_, c) in kids(item) {
                match c.kind() {
                    "simple_identifier" if ty.is_none() => label = Some(self.ident(c)),
                    "wildcard_pattern" => {
                        label = Some(Ident {
                            name: "_".to_owned(),
                            span: span_of(c),
                        });
                    }
                    k if is_type_kind(k) => ty = Some(self.ty(c)),
                    _ => {}
                }
            }
            elems.push(TupleTypeElem {
                label,
                ty: ty.unwrap_or(Type {
                    kind: TypeKind::Error,
                    span: span_of(item),
                }),
                default: None,
            });
        }
        elems
    }

    // -- declarations ---------------------------------------------------------------------------

    pub(crate) fn decl(&mut self, node: Node<'_>) -> Decl {
        let span = span_of(node);
        if !self.enter(node) {
            return Decl {
                attrs: Vec::new(),
                modifiers: Vec::new(),
                kind: DeclKind::Error,
                span,
            };
        }
        let (attrs, modifiers) = self.attrs_and_modifiers(node);
        let kind = self.decl_kind(node);
        self.leave();
        Decl {
            attrs,
            modifiers,
            kind,
            span,
        }
    }

    fn attrs_and_modifiers(&mut self, node: Node<'_>) -> (Vec<Attribute>, Vec<String>) {
        let mut attrs = Vec::new();
        let mut modifiers = Vec::new();
        for (_, c) in kids(node) {
            // Attributes after `(` belong to a parameter (`init(@ViewBuilder content: …)`):
            // the grammar makes them children of the declaration; `signature` attaches them.
            if is_tok(c, "(") {
                break;
            }
            match c.kind() {
                "modifiers" => {
                    for (_, m) in kids(c) {
                        if m.kind() == "attribute" {
                            attrs.push(self.attribute(m));
                        } else if m.is_named() {
                            modifiers.push(compact(self.text(m)));
                        }
                    }
                }
                "attribute" => attrs.push(self.attribute(c)),
                k if is_modifier_kind(k) => modifiers.push(compact(self.text(c))),
                // `class func` / `class var` without other modifiers: a bare token of the
                // member declaration (not the `declaration_kind` of a type).
                "class"
                    if !c.is_named()
                        && node.kind() != "class_declaration"
                        && !modifiers.iter().any(|m| m == "class") =>
                {
                    modifiers.push("class".to_owned());
                }
                _ => {}
            }
        }
        (attrs, modifiers)
    }

    fn attribute(&mut self, node: Node<'_>) -> Attribute {
        let span = span_of(node);
        let ks = kids(node);
        let name = ks.iter().find(|(_, c)| c.kind() == "user_type").map_or(
            Ident {
                name: String::new(),
                span,
            },
            |&(_, c)| Ident {
                name: compact(self.text(c)),
                span: span_of(c),
            },
        );
        let open = ks.iter().position(|(_, c)| is_tok(*c, "("));
        let args = open.map(|open| {
            let close = ks
                .iter()
                .rposition(|(_, c)| is_tok(*c, ")"))
                .filter(|&c| c > open)
                .unwrap_or(ks.len());
            let inner = ks.get(open + 1..close).unwrap_or(&[]);
            inner
                .split(|(_, c)| is_tok(*c, ","))
                .filter(|g| !g.is_empty())
                .map(|group| self.attribute_arg(group, span))
                .collect()
        });
        Attribute { name, args, span }
    }

    fn attribute_arg(&mut self, group: &[Kid<'_>], fallback: Span) -> Arg {
        let span = kids_span(group, fallback);
        let labelled = group.len() >= 3
            && group
                .first()
                .is_some_and(|(_, c)| c.kind() == "simple_identifier")
            && group.get(1).is_some_and(|(_, c)| is_tok(*c, ":"));
        let (label, rest) = if labelled {
            (
                group.first().map(|&(_, c)| self.ident(c)),
                group.get(2..).unwrap_or(&[]),
            )
        } else {
            (None, group)
        };
        let value = match rest {
            [(_, only)] if only.is_named() => self.expr(*only),
            _ => Expr {
                kind: ExprKind::Unsupported("attribute_argument".to_owned()),
                span: kids_span(rest, span),
            },
        };
        Arg { label, value, span }
    }

    fn decl_kind(&mut self, node: Node<'_>) -> DeclKind {
        match node.kind() {
            "import_declaration" => DeclKind::Import(self.import(node)),
            "class_declaration" | "protocol_declaration" => match self.type_decl(node) {
                Some(t) => DeclKind::Type(t),
                None => DeclKind::Error,
            },
            "property_declaration" | "protocol_property_declaration" => {
                DeclKind::Var(self.var_decl(node))
            }
            "function_declaration" | "protocol_function_declaration" => match self.func(node) {
                Some(f) => DeclKind::Func(f),
                None => DeclKind::Error,
            },
            "init_declaration" => DeclKind::Init(self.init(node)),
            "deinit_declaration" => {
                let body = kids(node)
                    .iter()
                    .find(|(_, c)| c.kind() == "function_body")
                    .map(|(_, c)| *c);
                DeclKind::Deinit(body.map(|b| self.block_of(b)))
            }
            "subscript_declaration" => DeclKind::Subscript(self.subscript(node)),
            "typealias_declaration" => match self.typealias(node) {
                Some(t) => DeclKind::TypeAlias(t),
                None => DeclKind::Error,
            },
            "associatedtype_declaration" => match self.associatedtype(node) {
                Some(t) => DeclKind::AssociatedType(t),
                None => DeclKind::Error,
            },
            "operator_declaration" => DeclKind::Operator(self.operator(node)),
            "enum_entry" => DeclKind::EnumCase(self.enum_entry(node)),
            "diagnostic" => {
                let text = self.text(node).trim();
                let message = match (text.find('"'), text.rfind('"')) {
                    (Some(a), Some(b)) if b > a => text.get(a + 1..b).unwrap_or("").to_owned(),
                    _ => String::new(),
                };
                DeclKind::CompilerDiagnostic {
                    is_error: text.starts_with("#error"),
                    message,
                }
            }
            "macro_invocation" => DeclKind::Macro(self.macro_expansion(node)),
            "ERROR" => DeclKind::Error,
            kind @ ("precedence_group_declaration" | "macro_declaration") => {
                let what = if kind == "macro_declaration" {
                    "Macro declarations"
                } else {
                    "Precedence group declarations"
                };
                self.unsupported(node, what);
                DeclKind::Unsupported(kind.to_owned())
            }
            kind => {
                self.unsupported(node, "This declaration");
                DeclKind::Unsupported(kind.to_owned())
            }
        }
    }

    fn import(&mut self, node: Node<'_>) -> ImportDecl {
        let mut kind = None;
        let mut path = Vec::new();
        let mut seen_import = false;
        for (_, c) in kids(node) {
            if is_tok(c, "import") {
                seen_import = true;
            } else if seen_import && !c.is_named() {
                kind = Some(c.kind().to_owned());
            } else if c.kind() == "identifier" {
                path = kids(c)
                    .iter()
                    .filter(|(_, s)| s.kind() == "simple_identifier")
                    .map(|(_, s)| self.ident(*s))
                    .collect();
            }
        }
        ImportDecl { kind, path }
    }

    fn type_decl(&mut self, node: Node<'_>) -> Option<TypeDecl> {
        let mut kind = if node.kind() == "protocol_declaration" {
            TypeDeclKind::Protocol
        } else {
            TypeDeclKind::Struct
        };
        let mut name = None;
        let mut generics = Vec::new();
        let mut inherits = Vec::new();
        let mut requirements = Vec::new();
        let mut members = Vec::new();
        for (field, c) in kids(node) {
            match (field, c.kind()) {
                (Some("declaration_kind"), _) => {
                    kind = match self.text(c).trim() {
                        "class" => TypeDeclKind::Class,
                        "enum" => TypeDeclKind::Enum,
                        "actor" => TypeDeclKind::Actor,
                        "extension" => TypeDeclKind::Extension,
                        "protocol" => TypeDeclKind::Protocol,
                        _ => TypeDeclKind::Struct,
                    };
                }
                (Some("name"), _) if name.is_none() && !c.is_missing() => {
                    name = Some(self.type_decl_name(c));
                }
                (_, "type_parameters") => generics = self.generic_params(c, &mut requirements),
                (_, "inheritance_specifier") => {
                    if let Some(&(_, t)) = kids(c).iter().find(|(_, t)| t.is_named()) {
                        inherits.push(self.ty(t));
                    }
                }
                (_, "type_constraints") => requirements.extend(self.requirements(c)),
                (Some("body"), _) => members = self.member_list(c),
                _ => {}
            }
        }
        Some(TypeDecl {
            kind,
            name: name?,
            generics,
            inherits,
            requirements,
            members,
        })
    }

    /// A type declaration name: the identifier, or for an extension the dotted type name
    /// without generic arguments.
    fn type_decl_name(&mut self, node: Node<'_>) -> Ident {
        if node.kind() == "user_type" {
            let names: Vec<String> = kids(node)
                .iter()
                .filter(|(_, c)| c.kind() == "type_identifier")
                .map(|(_, c)| strip_backticks(self.text(*c)).to_owned())
                .collect();
            return Ident {
                name: names.join("."),
                span: span_of(node),
            };
        }
        self.ident(node)
    }

    fn generic_params(
        &mut self,
        node: Node<'_>,
        requirements: &mut Vec<Requirement>,
    ) -> Vec<GenericParam> {
        let mut out = Vec::new();
        for (_, c) in kids(node) {
            match c.kind() {
                "type_parameter" => {
                    let mut name = None;
                    let mut constraint = None;
                    let mut is_pack = false;
                    for (field, p) in kids(c) {
                        match (field, p.kind()) {
                            (_, "type_identifier") if name.is_none() => name = Some(self.ident(p)),
                            (_, "type_parameter_pack") => {
                                is_pack = true;
                                let inner = kids(p);
                                if let Some(&(_, t)) =
                                    inner.iter().find(|(_, t)| is_type_kind(t.kind()))
                                {
                                    name = Some(Ident {
                                        name: compact(self.text(t)),
                                        span: span_of(t),
                                    });
                                }
                            }
                            (Some("name"), k) if is_type_kind(k) => {
                                constraint = Some(self.ty(p));
                            }
                            _ => {}
                        }
                    }
                    if let Some(name) = name {
                        out.push(GenericParam {
                            name,
                            constraint,
                            is_pack,
                        });
                    }
                }
                "type_constraints" => requirements.extend(self.requirements(c)),
                _ => {}
            }
        }
        out
    }

    fn requirements(&mut self, node: Node<'_>) -> Vec<Requirement> {
        let mut out = Vec::new();
        for (_, tc) in kids(node) {
            if tc.kind() != "type_constraint" {
                continue;
            }
            for (_, c) in kids(tc) {
                let same_type = match c.kind() {
                    "inheritance_constraint" => false,
                    "equality_constraint" => true,
                    _ => continue,
                };
                let ks = kids(c);
                let subject_pos = ks.iter().position(|(f, _)| *f == Some("constrained_type"));
                let Some(subject_node) = subject_pos.and_then(|p| ks.get(p)).map(|(_, n)| *n)
                else {
                    continue;
                };
                let subject = self.ty(subject_node);
                let target = subject_pos
                    .and_then(|p| ks.get(p + 1..))
                    .and_then(|rest| rest.iter().find(|(_, t)| is_type_kind(t.kind())))
                    .map_or(
                        Type {
                            kind: TypeKind::Error,
                            span: span_of(c),
                        },
                        |&(_, t)| self.ty(t),
                    );
                out.push(Requirement {
                    subject,
                    kind: if same_type {
                        RequirementKind::SameType(target)
                    } else {
                        RequirementKind::Conforms(target)
                    },
                });
            }
        }
        out
    }

    fn var_decl(&mut self, node: Node<'_>) -> VarDecl {
        let mut mutability = Mutability::Var;
        let mut bindings: Vec<VarBinding> = Vec::new();
        for (field, c) in kids(node) {
            match (field, c.kind()) {
                (_, "value_binding_pattern") => mutability = self.mutability(c),
                (Some("name"), _) => {
                    let mut pattern = self.pattern(c, true);
                    if let PatternKind::ValueBinding {
                        mutability: m,
                        pattern: inner,
                    } = pattern.kind
                    {
                        // Protocol requirements put `var` inside the pattern.
                        mutability = m;
                        pattern = *inner;
                    }
                    bindings.push(VarBinding {
                        span: pattern.span,
                        pattern,
                        ty: None,
                        init: None,
                        accessors: Vec::new(),
                    });
                }
                (_, "type_annotation") => {
                    let ty = self.type_annotation(c);
                    if let Some(b) = bindings.last_mut() {
                        b.span = b.span.to(span_of(c));
                        b.ty = Some(ty);
                    }
                }
                (Some("value"), _) if c.is_named() => {
                    let value = self.expr(c);
                    if let Some(b) = bindings.last_mut() {
                        b.span = b.span.to(value.span);
                        b.init = Some(value);
                    }
                }
                (Some("computed_value"), _) => {
                    let accessors = self.computed_property(c);
                    if let Some(b) = bindings.last_mut() {
                        b.span = b.span.to(span_of(c));
                        b.accessors.extend(accessors);
                    }
                }
                (_, "willset_didset_block") => {
                    let accessors = self.observers(c);
                    if let Some(b) = bindings.last_mut() {
                        b.span = b.span.to(span_of(c));
                        b.accessors.extend(accessors);
                    }
                }
                (_, "protocol_property_requirements") => {
                    let mut accessors = Vec::new();
                    for (_, r) in kids(c) {
                        let kind = match r.kind() {
                            "getter_specifier" => AccessorKind::Get,
                            "setter_specifier" => AccessorKind::Set,
                            _ => continue,
                        };
                        let mut effects = Effects::default();
                        for (_, e) in kids(r) {
                            self.effect(e, &mut effects);
                        }
                        accessors.push(Accessor {
                            kind,
                            param: None,
                            effects,
                            body: None,
                            span: span_of(r),
                        });
                    }
                    if let Some(b) = bindings.last_mut() {
                        b.span = b.span.to(span_of(c));
                        b.accessors.extend(accessors);
                    }
                }
                _ => {}
            }
        }
        VarDecl {
            mutability,
            bindings,
        }
    }

    fn type_annotation(&mut self, node: Node<'_>) -> Type {
        let ks = kids(node);
        self.field_type(&ks, &["name", "type"], span_of(node))
    }

    fn computed_property(&mut self, node: Node<'_>) -> Vec<Accessor> {
        let ks = kids(node);
        let explicit = ks.iter().any(|(_, c)| {
            matches!(
                c.kind(),
                "computed_getter" | "computed_setter" | "computed_modify"
            )
        });
        if !explicit {
            return vec![Accessor {
                kind: AccessorKind::Get,
                param: None,
                effects: Effects::default(),
                body: Some(shared(&self.block_of(node))),
                span: span_of(node),
            }];
        }
        let mut out = Vec::new();
        for (_, c) in ks {
            let kind = match c.kind() {
                "computed_getter" => AccessorKind::Get,
                "computed_setter" => AccessorKind::Set,
                "computed_modify" => AccessorKind::Modify,
                _ => continue,
            };
            out.push(self.accessor(c, kind));
        }
        out
    }

    fn accessor(&mut self, node: Node<'_>, kind: AccessorKind) -> Accessor {
        let ks = kids(node);
        let mut param = None;
        let mut effects = Effects::default();
        for &(_, c) in &ks {
            match c.kind() {
                "simple_identifier" => param = Some(self.ident(c)),
                "getter_specifier" | "setter_specifier" | "modify_specifier" => {
                    for (_, e) in kids(c) {
                        self.effect(e, &mut effects);
                    }
                }
                _ => {}
            }
        }
        let has_body = ks
            .iter()
            .any(|(_, c)| is_tok(*c, "{") || c.kind() == "statements");
        Accessor {
            kind,
            param,
            effects,
            body: has_body.then(|| shared(&self.block_of(node))),
            span: span_of(node),
        }
    }

    fn observers(&mut self, node: Node<'_>) -> Vec<Accessor> {
        let mut out = Vec::new();
        for (_, c) in kids(node) {
            let kind = match c.kind() {
                "willset_clause" => AccessorKind::WillSet,
                "didset_clause" => AccessorKind::DidSet,
                _ => continue,
            };
            out.push(self.accessor(c, kind));
        }
        out
    }

    fn param(&mut self, node: Node<'_>) -> Param {
        let span = span_of(node);
        let mut external = None;
        let mut name: Option<Ident> = None;
        let mut ty: Option<Type> = None;
        let mut modifiers = Vec::new();
        let mut variadic = false;
        for (field, c) in kids(node) {
            match (field, c.kind()) {
                (Some("external_name"), _) => external = Some(self.ident(c)),
                (Some("name"), "simple_identifier") if name.is_none() => {
                    name = Some(self.ident(c));
                }
                (_, "self_expression") if name.is_none() => name = Some(self.ident(c)),
                (Some("name" | "type"), k) if is_type_kind(k) => ty = Some(self.ty(c)),
                (Some("type"), "!") => {
                    ty = ty.map(|t| Type {
                        span: t.span.to(span_of(c)),
                        kind: TypeKind::ImplicitlyUnwrapped(Box::new(t)),
                    });
                }
                (_, "parameter_modifiers") => {
                    for (_, m) in kids(c) {
                        if m.is_named() {
                            modifiers.push(compact(self.text(m)));
                        }
                    }
                }
                (_, "attribute") => modifiers.push(compact(self.text(c))),
                (_, "...") => variadic = true,
                _ => {}
            }
        }
        let name = match name {
            Some(n) => n,
            None => external.take().unwrap_or(Ident {
                name: String::new(),
                span,
            }),
        };
        Param {
            external,
            name,
            ty,
            modifiers,
            variadic,
            default: None,
            span,
        }
    }

    /// Shared walk of function-like declarations: parameters (with default values), effects,
    /// generics, requirements, result type after `->`, body.
    fn signature(&mut self, node: Node<'_>) -> Signature {
        let mut sig = Signature::default();
        let mut after_arrow = false;
        let mut in_params = false;
        let mut pending_attrs: Vec<String> = Vec::new();
        for (field, c) in kids(node) {
            if is_tok(c, "(") {
                in_params = true;
            } else if is_tok(c, ")") {
                in_params = false;
            }
            match (field, c.kind()) {
                (_, "->") => after_arrow = true,
                (Some("name"), k) if sig.name.is_none() && !after_arrow && !is_type_kind(k) => {
                    if !c.is_missing() {
                        sig.name = Some(self.ident(c));
                    }
                }
                (Some("name" | "return_type"), k) if after_arrow && is_type_kind(k) => {
                    sig.result = Some(self.ty(c));
                }
                (_, "type_parameters") => {
                    sig.generics = self.generic_params(c, &mut sig.requirements);
                }
                (_, "attribute") if in_params => pending_attrs.push(compact(self.text(c))),
                (_, "parameter") => {
                    let mut param = self.param(c);
                    if !pending_attrs.is_empty() {
                        pending_attrs.append(&mut param.modifiers);
                        param.modifiers = std::mem::take(&mut pending_attrs);
                    }
                    sig.params.push(param);
                }
                (Some("default_value"), _) if c.is_named() => {
                    let value = self.expr(c);
                    if let Some(p) = sig.params.last_mut() {
                        p.span = p.span.to(value.span);
                        p.default = Some(value);
                    }
                }
                (_, "type_constraints") => sig.requirements.extend(self.requirements(c)),
                (Some("body"), _) | (_, "function_body") => sig.body = Some(self.block_of(c)),
                (_, "statements") => {
                    sig.body = Some(Block {
                        stmts: self.statement_list(c),
                        span: span_of(c),
                    });
                }
                (_, "computed_property") => sig.accessors = self.computed_property(c),
                (_, "?") if !after_arrow => sig.failability = Failability::Optional,
                (_, "!" | "bang") if !after_arrow && sig.params.is_empty() => {
                    sig.failability = Failability::ImplicitlyUnwrapped;
                }
                _ => self.effect(c, &mut sig.effects),
            }
        }
        sig
    }

    fn func(&mut self, node: Node<'_>) -> Option<FuncDecl> {
        let sig = self.signature(node);
        Some(FuncDecl {
            name: sig.name?,
            generics: sig.generics,
            params: sig.params,
            effects: sig.effects,
            result: sig.result,
            requirements: sig.requirements,
            body: sig.body.as_ref().map(shared),
        })
    }

    fn init(&mut self, node: Node<'_>) -> InitDecl {
        let sig = self.signature(node);
        InitDecl {
            failability: sig.failability,
            generics: sig.generics,
            params: sig.params,
            effects: sig.effects,
            requirements: sig.requirements,
            body: sig.body.as_ref().map(shared),
        }
    }

    fn subscript(&mut self, node: Node<'_>) -> SubscriptDecl {
        let sig = self.signature(node);
        SubscriptDecl {
            generics: sig.generics,
            params: sig.params,
            result: sig.result,
            accessors: sig.accessors,
        }
    }

    fn typealias(&mut self, node: Node<'_>) -> Option<TypeAliasDecl> {
        let mut name = None;
        let mut generics = Vec::new();
        let mut ty = None;
        let mut after_eq = false;
        let mut requirements = Vec::new();
        for (field, c) in kids(node) {
            match (field, c.kind()) {
                (_, "=") => after_eq = true,
                (Some("name"), _) if !after_eq && name.is_none() => name = Some(self.ident(c)),
                (_, k) if after_eq && is_type_kind(k) && ty.is_none() => ty = Some(self.ty(c)),
                (_, "type_parameters") => generics = self.generic_params(c, &mut requirements),
                _ => {}
            }
        }
        let span = span_of(node);
        Some(TypeAliasDecl {
            name: name?,
            generics,
            ty: ty.unwrap_or(Type {
                kind: TypeKind::Error,
                span,
            }),
        })
    }

    fn associatedtype(&mut self, node: Node<'_>) -> Option<AssociatedTypeDecl> {
        let mut name = None;
        let mut inherits = Vec::new();
        let mut default = None;
        let mut state = 0u8; // 0: name, 1: after ':', 2: after '='
        for (field, c) in kids(node) {
            match (field, c.kind()) {
                (_, ":") if !c.is_named() => state = 1,
                (_, "=") if !c.is_named() => state = 2,
                (Some("name"), _) if state == 0 && name.is_none() => name = Some(self.ident(c)),
                (_, k) if is_type_kind(k) && state == 1 => inherits.push(self.ty(c)),
                (_, k) if is_type_kind(k) && state == 2 => default = Some(self.ty(c)),
                _ => {}
            }
        }
        Some(AssociatedTypeDecl {
            name: name?,
            inherits,
            default,
        })
    }

    fn operator(&mut self, node: Node<'_>) -> OperatorDecl {
        let mut fixity = String::new();
        let mut name = String::new();
        let mut group = None;
        let mut state = 0u8; // 0: before `operator`, 1: operator name, 2: after ':'
        for (_, c) in kids(node) {
            let text = self.text(c).trim();
            match state {
                0 if matches!(text, "prefix" | "infix" | "postfix") => fixity = text.to_owned(),
                0 if text == "operator" => state = 1,
                1 if text == ":" => state = 2,
                1 if name.is_empty() => name = text.to_owned(),
                2 if c.kind() == "simple_identifier" => group = Some(self.ident(c)),
                _ => {}
            }
        }
        OperatorDecl {
            fixity,
            name,
            group,
        }
    }

    fn enum_entry(&mut self, node: Node<'_>) -> Vec<EnumCaseElement> {
        let ks = kids(node);
        let is_indirect = ks.iter().any(|(_, c)| is_tok(*c, "indirect"));
        let mut out: Vec<EnumCaseElement> = Vec::new();
        for (field, c) in ks {
            match field {
                Some("name") => out.push(EnumCaseElement {
                    name: self.ident(c),
                    params: None,
                    raw_value: None,
                    is_indirect,
                    span: span_of(c),
                }),
                Some("raw_value") if c.is_named() => {
                    let value = self.expr(c);
                    if let Some(e) = out.last_mut() {
                        e.span = e.span.to(value.span);
                        e.raw_value = Some(value);
                    }
                }
                Some("data_contents") => {
                    let params = self.enum_params(c);
                    if let Some(e) = out.last_mut() {
                        e.span = e.span.to(span_of(c));
                        e.params = Some(params);
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn enum_params(&mut self, node: Node<'_>) -> Vec<TupleTypeElem> {
        let mut out: Vec<TupleTypeElem> = Vec::new();
        let mut label = None;
        let mut in_default = false;
        for (field, c) in kids(node) {
            if is_tok(c, ",") {
                in_default = false;
                label = None;
            } else if is_tok(c, "=") {
                in_default = true;
            } else if in_default {
                if c.is_named()
                    && let Some(e) = out.last_mut()
                {
                    e.default = Some(self.expr(c));
                }
            } else if field == Some("name") && is_type_kind(c.kind()) {
                out.push(TupleTypeElem {
                    label: label.take(),
                    ty: self.ty(c),
                    default: None,
                });
            } else if c.kind() == "simple_identifier" {
                // `image(_ image: Image)`: the first name is the label.
                if label.is_none() {
                    label = Some(self.ident(c));
                }
            } else if c.kind() == "wildcard_pattern" {
                label = Some(Ident {
                    name: "_".to_owned(),
                    span: span_of(c),
                });
            }
        }
        out
    }
}

/// The parts of a function-like declaration.
#[derive(Default)]
struct Signature {
    name: Option<Ident>,
    generics: Vec<GenericParam>,
    params: Vec<Param>,
    effects: Effects,
    result: Option<Type>,
    requirements: Vec<Requirement>,
    body: Option<Block>,
    accessors: Vec<Accessor>,
    failability: Failability,
}

// -- expression builders (fold key-path components) ---------------------------------------------

fn member(base: Expr, name: Ident, span: Span) -> Expr {
    match base.kind {
        ExprKind::KeyPath(mut kp) => {
            kp.components.push(KeyPathComponent::Property(name));
            Expr {
                kind: ExprKind::KeyPath(kp),
                span,
            }
        }
        kind => Expr {
            kind: ExprKind::Member {
                base: Box::new(Expr {
                    kind,
                    span: base.span,
                }),
                name,
            },
            span,
        },
    }
}

fn optional_chain(base: Expr, span: Span) -> Expr {
    match base.kind {
        ExprKind::KeyPath(mut kp) => {
            kp.components.push(KeyPathComponent::OptionalChain);
            Expr {
                kind: ExprKind::KeyPath(kp),
                span,
            }
        }
        kind => Expr {
            kind: ExprKind::OptionalChain(Box::new(Expr {
                kind,
                span: base.span,
            })),
            span,
        },
    }
}

fn force_unwrap(base: Expr, span: Span) -> Expr {
    match base.kind {
        ExprKind::KeyPath(mut kp) => {
            kp.components.push(KeyPathComponent::ForceUnwrap);
            Expr {
                kind: ExprKind::KeyPath(kp),
                span,
            }
        }
        kind => Expr {
            kind: ExprKind::ForceUnwrap(Box::new(Expr {
                kind,
                span: base.span,
            })),
            span,
        },
    }
}

fn subscript(base: Expr, args: Vec<Arg>, span: Span) -> Expr {
    match base.kind {
        ExprKind::KeyPath(mut kp) => {
            kp.components.push(KeyPathComponent::Subscript(args));
            Expr {
                kind: ExprKind::KeyPath(kp),
                span,
            }
        }
        kind => Expr {
            kind: ExprKind::Subscript {
                base: Box::new(Expr {
                    kind,
                    span: base.span,
                }),
                args,
            },
            span,
        },
    }
}

/// Turns the leftmost identifier of `.name…` into an implicit member expression.
fn reroot_implicit(expr: Expr, span: Span) -> Expr {
    let kind = match expr.kind {
        ExprKind::Ident(name) => ExprKind::ImplicitMember(Ident {
            name,
            span: expr.span,
        }),
        ExprKind::Member { base, name } => ExprKind::Member {
            base: Box::new(reroot_implicit(*base, span)),
            name,
        },
        ExprKind::Call(mut call) => {
            let callee = std::mem::replace(&mut call.callee, Expr::error(span));
            call.callee = reroot_implicit(callee, span);
            ExprKind::Call(call)
        }
        ExprKind::Subscript { base, args } => ExprKind::Subscript {
            base: Box::new(reroot_implicit(*base, span)),
            args,
        },
        ExprKind::OptionalChain(base) => {
            ExprKind::OptionalChain(Box::new(reroot_implicit(*base, span)))
        }
        ExprKind::ForceUnwrap(base) => {
            ExprKind::ForceUnwrap(Box::new(reroot_implicit(*base, span)))
        }
        other => other,
    };
    Expr {
        kind,
        span: if expr.span.start > span.start {
            span.to(expr.span)
        } else {
            expr.span
        },
    }
}

// -- string helpers -----------------------------------------------------------------------------

/// Processes one escape sequence; the flag is `true` for a line continuation (`\` + newline).
fn unescape(text: &str) -> (String, bool) {
    let body = text.strip_prefix('\\').unwrap_or(text);
    let out = match body {
        "n" => "\n".to_owned(),
        "t" => "\t".to_owned(),
        "r" => "\r".to_owned(),
        "0" => "\0".to_owned(),
        "\\" => "\\".to_owned(),
        "\"" => "\"".to_owned(),
        "'" => "'".to_owned(),
        _ if body.starts_with("u{") => {
            let hex = body.trim_start_matches("u{").trim_end_matches('}').trim();
            u32::from_str_radix(hex, 16)
                .ok()
                .and_then(char::from_u32)
                .unwrap_or('\u{FFFD}')
                .to_string()
        }
        _ if !body.is_empty() && body.chars().all(char::is_whitespace) && body.contains('\n') => {
            return (String::new(), true);
        }
        _ => text.to_owned(),
    };
    (out, false)
}

/// Removes the `#"` / `"#` (or `#"""` / `"""#`) delimiters of a raw string; returns the number
/// of `#`.
fn strip_raw_delimiters(pieces: &mut [Piece]) -> u8 {
    let mut hashes = 0u8;
    if let Some(Piece::Raw(first)) = pieces.first_mut() {
        let count = first.chars().take_while(|c| *c == '#').count();
        hashes = u8::try_from(count).unwrap_or(u8::MAX);
        let rest = first.get(count..).unwrap_or("");
        let rest = rest
            .strip_prefix("\"\"\"")
            .or_else(|| rest.strip_prefix('"'))
            .unwrap_or(rest);
        *first = rest.to_owned();
    }
    if let Some(Piece::Raw(last)) = pieces.last_mut() {
        let trimmed = last.trim_end_matches('#');
        let trimmed = trimmed
            .strip_suffix("\"\"\"")
            .or_else(|| trimmed.strip_suffix('"'))
            .unwrap_or(trimmed);
        *last = trimmed.to_owned();
    }
    hashes
}

/// Applies Swift's multi-line string rules: drop the line break after the opening delimiter
/// and before the closing one, and remove the closing delimiter's indentation from every line.
fn dedent(pieces: &mut [Piece]) {
    for piece in pieces.iter_mut() {
        if let Piece::Raw(text) = piece
            && text.contains('\r')
        {
            *text = text.replace("\r\n", "\n");
        }
    }
    if let Some(Piece::Raw(first)) = pieces.first_mut()
        && let Some(rest) = first.strip_prefix('\n')
    {
        *first = rest.to_owned();
    }
    let mut indent = String::new();
    if let Some(Piece::Raw(last)) = pieces.last_mut() {
        if let Some(pos) = last.rfind('\n') {
            let tail = last.get(pos + 1..).unwrap_or("");
            if tail.chars().all(|c| c == ' ' || c == '\t') {
                indent = tail.to_owned();
                last.truncate(pos);
            }
        } else if last.chars().all(|c| c == ' ' || c == '\t') {
            indent = std::mem::take(last);
        }
    }
    let mut at_line_start = true;
    for piece in pieces.iter_mut() {
        match piece {
            Piece::Raw(text) => {
                let mut out = String::with_capacity(text.len());
                for (i, line) in text.split('\n').enumerate() {
                    if i > 0 {
                        out.push('\n');
                    }
                    let strip = i > 0 || at_line_start;
                    out.push_str(if strip {
                        line.strip_prefix(indent.as_str()).unwrap_or(line)
                    } else {
                        line
                    });
                }
                at_line_start = text.ends_with('\n') || (text.is_empty() && at_line_start);
                *text = out;
            }
            Piece::Escaped(_, continuation) => at_line_start = *continuation,
            Piece::Interp(_) => at_line_start = false,
        }
    }
}

fn merge_pieces(pieces: Vec<Piece>) -> Vec<StringSegment> {
    let mut out: Vec<StringSegment> = Vec::new();
    for piece in pieces {
        let text = match piece {
            Piece::Raw(t) | Piece::Escaped(t, _) => t,
            Piece::Interp(args) => {
                out.push(StringSegment::Interpolation(args));
                continue;
            }
        };
        if text.is_empty() {
            continue;
        }
        if let Some(StringSegment::Text(prev)) = out.last_mut() {
            prev.push_str(&text);
        } else {
            out.push(StringSegment::Text(text));
        }
    }
    out
}

/// The callee of a constructor call. The grammar parses `Capsule()` either as a call of the
/// identifier `Capsule` or as a `constructor_expression`, depending on context; a plain dotted
/// name without generic arguments is lowered to the same `Ident` / `Member` chain in both
/// cases, so the AST does not depend on that choice. Other types (`Foo<Int>`, `[String]`) stay
/// [`ExprKind::Type`].
fn type_as_callee(ty: Type) -> Expr {
    if let TypeKind::Named(components) = &ty.kind
        && components.iter().all(|c| c.args.is_empty())
        && let Some((first, rest)) = components.split_first()
    {
        let mut expr = Expr {
            kind: ExprKind::Ident(first.name.name.clone()),
            span: first.name.span,
        };
        for c in rest {
            let span = expr.span.to(c.name.span);
            expr = Expr {
                kind: ExprKind::Member {
                    base: Box::new(expr),
                    name: c.name.clone(),
                },
                span,
            };
        }
        return expr;
    }
    Expr {
        span: ty.span,
        kind: ExprKind::Type(ty),
    }
}

/// Binary-operator CST kinds whose nesting the grammar gets wrong.
fn is_binary_kind(kind: &str) -> bool {
    matches!(
        kind,
        "additive_expression"
            | "multiplicative_expression"
            | "comparison_expression"
            | "equality_expression"
            | "conjunction_expression"
            | "disjunction_expression"
            | "bitwise_operation"
            | "infix_expression"
            | "nil_coalescing_expression"
    )
}

/// `try x`, `await x`: what follows `x` belongs to it.
fn is_effect(node: Node<'_>) -> bool {
    matches!(node.kind(), "try_expression" | "await_expression")
}

/// Postfix CST kinds: calls and subscripts, member access, `!` / `?`.
fn is_postfix_kind(kind: &str) -> bool {
    matches!(
        kind,
        "call_expression" | "navigation_expression" | "postfix_expression"
    )
}

/// The target of a postfix CST node.
fn postfix_target(node: Node<'_>) -> Option<Node<'_>> {
    let ks = kids(node);
    match node.kind() {
        "call_expression" => ks
            .iter()
            .find(|(_, c)| c.is_named() && c.kind() != "call_suffix")
            .map(|(_, c)| *c),
        "navigation_expression" | "postfix_expression" => ks
            .iter()
            .find(|(f, c)| *f == Some("target") && c.is_named())
            .map(|(_, c)| *c),
        _ => None,
    }
}

/// Swift precedence of a binary operator (higher binds tighter) and right associativity.
fn precedence(op: &str) -> (u8, bool) {
    match op {
        "<<" | ">>" | "&<<" | "&>>" => (10, false),
        "*" | "/" | "%" | "&*" | "&" => (9, false),
        "+" | "-" | "&+" | "&-" | "|" | "^" => (8, false),
        "..." | "..<" => (7, false),
        "??" => (5, true),
        "<" | "<=" | ">" | ">=" | "==" | "!=" | "===" | "!==" | "~=" => (4, false),
        "&&" => (3, false),
        "||" => (2, false),
        _ if is_compound_assignment(op) => (0, true),
        // Custom operators without a known group (DefaultPrecedence).
        _ => (4, false),
    }
}

/// Rebuilds a flattened chain `e0 op0 e1 op1 e2 …` with Swift precedence.
fn build_chain(exprs: Vec<Expr>, ops: Vec<String>) -> Option<Expr> {
    fn reduce(out: &mut Vec<Expr>, op: String) -> Option<()> {
        let rhs = out.pop()?;
        let lhs = out.pop()?;
        let span = lhs.span.to(rhs.span);
        out.push(binary_expr(&op, lhs, rhs, span));
        Some(())
    }
    let mut exprs = exprs.into_iter();
    let mut out = vec![exprs.next()?];
    let mut pending: Vec<(String, u8)> = Vec::new();
    for (op, e) in ops.into_iter().zip(exprs) {
        let (p, right) = precedence(&op);
        while let Some((_, top)) = pending.last() {
            if *top > p || (*top == p && !right) {
                let (o, _) = pending.pop()?;
                reduce(&mut out, o)?;
            } else {
                break;
            }
        }
        pending.push((op, p));
        out.push(e);
    }
    while let Some((o, _)) = pending.pop() {
        reduce(&mut out, o)?;
    }
    out.pop()
}

/// `Page` and `Product` as the type `Page<Product>`.
fn applied_type(lhs: &Expr, rhs: &Expr) -> Option<Type> {
    let mut base = type_of_expr(lhs)?;
    let arg = type_of_expr(rhs)?;
    match &mut base.kind {
        TypeKind::Named(parts) => parts.last_mut()?.args.push(arg),
        _ => return None,
    }
    base.span = lhs.span.to(rhs.span);
    Some(base)
}

/// An expression that spells a type: `Page`, `Catalog.Page`, `[Page]`.
fn type_of_expr(e: &Expr) -> Option<Type> {
    let named = |name: &Ident| TypeComponent {
        name: name.clone(),
        args: Vec::new(),
    };
    let kind = match &e.kind {
        ExprKind::Type(t) => return Some(t.clone()),
        ExprKind::Ident(n) if n.starts_with(char::is_uppercase) => {
            TypeKind::Named(vec![named(&Ident {
                name: n.clone(),
                span: e.span,
            })])
        }
        ExprKind::Member { base, name } if name.name.starts_with(char::is_uppercase) => {
            match type_of_expr(base)?.kind {
                TypeKind::Named(mut parts) => {
                    parts.push(named(name));
                    TypeKind::Named(parts)
                }
                _ => return None,
            }
        }
        ExprKind::Array(items) => match items.as_slice() {
            [item] => TypeKind::Array(Box::new(type_of_expr(item)?)),
            _ => return None,
        },
        _ => return None,
    };
    Some(Type { kind, span: e.span })
}

/// The bitwise and wrapping operators that assign.
fn is_compound_assignment(op: &str) -> bool {
    matches!(
        op,
        "&+=" | "&-=" | "&*=" | "<<=" | ">>=" | "&<<=" | "&>>=" | "^=" | "|=" | "&="
    )
}

/// `Box<Int>.size` reads as the comparisons `Box < Int > .size`, which mean nothing else in
/// Swift (comparisons do not chain): the member of a generic type.
fn join_generic_members(exprs: &mut Vec<Expr>, ops: &mut Vec<String>) {
    for i in 0..ops.len() {
        let (Some([open, close]), Some([base, arg, member])) =
            (ops.get(i..i + 2), exprs.get_mut(i..i + 3))
        else {
            return;
        };
        if open == "<"
            && close == ">"
            && let Some(ty) = applied_type(base, arg)
        {
            let ty = Expr {
                span: ty.span,
                kind: ExprKind::Type(ty),
            };
            if restore_base(member, &ty) {
                member.span = ty.span.to(member.span);
                exprs.drain(i..i + 2);
                ops.drain(i..i + 2);
            }
        }
    }
}

fn binary_expr(op: &str, lhs: Expr, rhs: Expr, span: Span) -> Expr {
    if is_compound_assignment(op) {
        // `hash &+= byte`: `hash = hash &+ byte`.
        let value = Expr {
            kind: ExprKind::Binary {
                op: BinaryOp::from_spelling(op.trim_end_matches('=')),
                lhs: Box::new(lhs.clone()),
                rhs: Box::new(rhs),
            },
            span,
        };
        return Expr {
            kind: ExprKind::Assign {
                op: AssignOp::Assign,
                target: Box::new(lhs),
                value: Box::new(value),
            },
            span,
        };
    }
    Expr {
        kind: ExprKind::Binary {
            op: BinaryOp::from_spelling(op),
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
        },
        span,
    }
}

/// `items(with:and:)` used as a value: the closure `{ a, b in items(with: a, and: b) }`.
fn compound_reference(callee: Expr, labels: &[Ident], span: Span) -> Expr {
    let names: Vec<Ident> = labels
        .iter()
        .enumerate()
        .map(|(i, l)| Ident {
            name: format!("_argument{i}"),
            span: l.span,
        })
        .collect();
    let args = labels
        .iter()
        .zip(&names)
        .map(|(l, n)| Arg {
            label: (l.name != "_").then(|| l.clone()),
            value: Expr {
                kind: ExprKind::Ident(n.name.clone()),
                span: n.span,
            },
            span: l.span,
        })
        .collect();
    let params = names
        .into_iter()
        .map(|name| Param {
            external: None,
            span: name.span,
            name,
            ty: None,
            modifiers: Vec::new(),
            variadic: false,
            default: None,
        })
        .collect();
    let call = Expr {
        kind: ExprKind::Call(Box::new(Call {
            callee,
            args,
            trailing: Vec::new(),
        })),
        span,
    };
    Expr {
        kind: ExprKind::Closure(Box::new(Closure {
            attrs: Vec::new(),
            captures: Vec::new(),
            params: Some(params),
            shorthand: 0,
            effects: Effects::default(),
            result: None,
            body: vec![Stmt {
                kind: StmtKind::Expr(call),
                span,
            }],
            span,
        })),
        span,
    }
}

/// Puts `base` back in front of the implicit member a chain starts with (`.items.count` →
/// `base.items.count`). `false` if there is none.
fn restore_base(e: &mut Expr, base: &Expr) -> bool {
    match &mut e.kind {
        ExprKind::ImplicitMember(name) => {
            let name = name.clone();
            e.kind = ExprKind::Member {
                base: Box::new(base.clone()),
                name,
            };
            true
        }
        ExprKind::Member { base: b, .. }
        | ExprKind::Subscript { base: b, .. }
        | ExprKind::OptionalChain(b)
        | ExprKind::ForceUnwrap(b) => restore_base(b, base),
        ExprKind::Call(c) => restore_base(&mut c.callee, base),
        ExprKind::Assign { target, .. } => restore_base(target, base),
        ExprKind::Binary { lhs, .. } => restore_base(lhs, base),
        _ => false,
    }
}

/// `true` if `e` is a postfix chain with a `?` link.
fn has_optional_link(e: &Expr) -> bool {
    let mut cur = e;
    loop {
        cur = match &cur.kind {
            ExprKind::OptionalChain(_) => return true,
            ExprKind::Member { base, .. }
            | ExprKind::Subscript { base, .. }
            | ExprKind::ForceUnwrap(base) => base,
            ExprKind::Call(call) => &call.callee,
            _ => return false,
        };
    }
}
