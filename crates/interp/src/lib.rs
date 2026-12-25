//! Tree-walking interpreter for the Swift subset UI code uses: values, environments, stdlib
//! and Foundation shims, and SwiftUI values as symbolic registry calls (ADR-0007).
//!
//! The entry points are [`Interp::run_file`] (script mode: top-level statements, `print`
//! output) and [`Interp::eval_preview`] (the body of a `#Preview` or `PreviewProvider`), and
//! the convenience functions [`run_script`] and [`evaluate_preview`]. Evaluation is total:
//! unsupported code and runtime traps become placeholder values plus diagnostics (`runtime.*`
//! codes, see `docs/diagnostics.md`), and fuel, call-depth, size and recursion limits keep it
//! bounded. Run it on a thread with [`swiftpeek_syntax::FRONTEND_STACK_SIZE`] bytes of stack
//! ([`on_large_stack`]).

#![forbid(unsafe_code)]

mod call;
pub mod canvas;
pub mod chars;
pub mod check;
mod codable;
mod data;
mod dates;
pub mod decimal;
mod describe;
mod environment;
mod eval;
mod format;
mod formatters;
mod foundation;
mod gc;
pub mod geometry;
mod host;
mod infer;
mod interp;
mod json;
pub mod locale;
pub mod markdown;
mod matching;
mod measure;
mod member;
mod native;
mod observe;
mod ops;
mod pattern;
mod place;
mod plist;
mod port;
pub mod program;
mod random;
mod regex;
mod stdlib;
mod stmt;
mod swiftdata;
mod tree;
mod uikit;
mod url;
pub mod value;

#[cfg(test)]
mod tests;

use std::rc::Rc;
use std::sync::Arc;

use swiftpeek_index::{Diagnostic, Preview, PreviewSource, ProjectIndex};
use swiftpeek_syntax::ast::{
    AccessorKind, Block, Closure, Decl, DeclKind, ElseBranch, Expr, ExprKind, IfStmt,
    MacroExpansion, Stmt, StmtKind,
};
use swiftpeek_syntax::visit::{self, Visitor};
use swiftpeek_syntax::{ParsedFile, Span};

pub use crate::dates::calendar_steps;
pub use crate::host::{EnvReads, HostRequest, Job, StateCells};
pub use crate::interp::{
    AssetSymbols, Config, Interp, Limits, ReadColor, ReadImage, ResourceReader, StyleReader,
};
pub use crate::port::same_shape;
pub use crate::program::{FileId, Program, warm_up};
pub use crate::value::Value;

use crate::interp::{Ctx, Flow, R};

/// Name of this crate, used by `swiftpeek --version --verbose` and diagnostics.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// The result of an evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evaluation {
    /// The evaluated view as a text tree (empty in script mode when nothing is a view).
    pub tree: String,
    /// Text printed with `print`.
    pub output: String,
    /// Runtime diagnostics.
    pub diagnostics: Vec<Diagnostic>,
    /// Evaluation steps.
    pub steps: u64,
}

/// Runs `f` on a thread with [`swiftpeek_syntax::FRONTEND_STACK_SIZE`] bytes of stack;
/// `None` if the thread could not be created or panicked.
pub fn on_large_stack<T: Send>(f: impl FnOnce() -> T + Send) -> Option<T> {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .name("swiftpeek-eval".to_owned())
            .stack_size(swiftpeek_syntax::FRONTEND_STACK_SIZE)
            .spawn_scoped(s, f)
            .ok()?
            .join()
            .ok()
    })
}

/// Runs the top-level statements of a single source file (script mode).
///
/// Call it on a large stack ([`on_large_stack`]).
#[must_use]
pub fn run_script(key: &str, source: &str, config: Config) -> Evaluation {
    let program = Rc::new(Program::from_source(key, source));
    let mut interp = Interp::new(program, config);
    let value = interp.run_file(0);
    let tree = if native::is_view(&interp, &value) {
        interp.render_tree(&value)
    } else {
        String::new()
    };
    interp.finish(tree)
}

/// Evaluates preview `n` of file `file_key` of `index` and renders it as a text tree; `None`
/// if there is no such preview.
///
/// Call it on a large stack ([`on_large_stack`]).
#[must_use]
pub fn evaluate_preview(
    index: &ProjectIndex,
    file_key: &str,
    n: usize,
    config: Config,
) -> Option<Evaluation> {
    let preview = index.previews_in(file_key).nth(n)?.preview.clone();
    let program = Rc::new(Program::from_index(index));
    let file = program.file_id(file_key)?;
    let mut interp = Interp::new(program, config);
    let value = interp.eval_preview(file, &preview);
    let tree = interp.render_tree(&value);
    Some(interp.finish(tree))
}

impl Interp {
    fn finish(&self, tree: String) -> Evaluation {
        Evaluation {
            tree,
            output: self.output().to_owned(),
            diagnostics: self.diagnostics(),
            steps: self.steps(),
        }
    }

    fn parsed(&self, file: FileId) -> Option<Arc<ParsedFile>> {
        self.prog.file(file).map(|u| Arc::clone(&u.parsed))
    }

    /// Runs the top-level statements of `file` in order (script mode) and returns the value of
    /// a top-level `return`, else `()`.
    pub fn run_file(&mut self, file: FileId) -> Value {
        let Some(parsed) = self.parsed(file) else {
            return Value::Void;
        };
        self.refuel();
        let ctx = Ctx {
            scope: Rc::clone(&self.root),
            file,
            ty: None,
            ret: None,
        };
        let span = Span::default();
        match self.exec_stmts(&parsed.ast.items, &ctx) {
            Ok(()) => Value::Void,
            Err(Flow::Return(v)) => v,
            Err(e) => {
                let r = Err(e);
                self.settle(r, file, span)
            }
        }
    }

    /// The body of the last evaluated preview again, when its `@Previewable` state changed
    /// since it ran.
    pub fn refresh_preview(&mut self) -> Option<Value> {
        let ctx = self.live_preview.as_ref()?.ctx.clone();
        let now = self.state_digest(&ctx);
        let live = self.live_preview.as_mut()?;
        if live.seen == now {
            return None;
        }
        live.seen = now;
        Some(self.run_live_preview())
    }

    fn run_live_preview(&mut self) -> Value {
        let Some(live) = &self.live_preview else {
            return Value::Void;
        };
        let (body, ctx, span) = (Rc::clone(&live.body), live.ctx.child(), live.span);
        let r = self.eval_builder(&body, &ctx);
        self.settle(r, ctx.file, span)
    }

    /// A digest of what the property wrappers declared in `ctx` hold.
    fn state_digest(&mut self, ctx: &Ctx) -> u64 {
        let mut h = std::hash::DefaultHasher::new();
        let mut budget = 20_000;
        for v in ctx.scope.wrapped() {
            self.digest(&v, 0, &mut budget, &mut h);
        }
        std::hash::Hasher::finish(&h)
    }

    fn digest(
        &mut self,
        v: &Value,
        depth: usize,
        budget: &mut u32,
        h: &mut std::hash::DefaultHasher,
    ) {
        use std::hash::Hash;
        if depth > 16 || *budget == 0 {
            return;
        }
        *budget -= 1;
        let fields: Vec<Value> = match v {
            Value::Binding(_) => vec![self.read_binding(v)],
            Value::Struct(s) => s.fields.clone(),
            Value::Object(o) => {
                o.id.hash(h);
                o.fields.try_borrow().map(|f| f.clone()).unwrap_or_default()
            }
            Value::Enum(e) => {
                e.case.hash(h);
                e.payload.iter().map(|(_, v)| v.clone()).collect()
            }
            Value::Array(l) | Value::Set(l) => {
                l.len().hash(h);
                l.iter().cloned().collect()
            }
            Value::Dict(d) => {
                d.entries.len().hash(h);
                d.entries
                    .iter()
                    .flat_map(|(k, v)| [k.clone(), v.clone()])
                    .collect()
            }
            other => {
                self.describe_value(other).hash(h);
                return;
            }
        };
        for f in &fields {
            self.digest(f, depth + 1, budget, h);
        }
    }

    /// Evaluates a preview of `file`: the `#Preview` closure (with `@Previewable` state) or the
    /// child expression of a `PreviewProvider`.
    pub fn eval_preview(&mut self, file: FileId, preview: &Preview) -> Value {
        let Some(parsed) = self.parsed(file) else {
            return Value::Void;
        };
        self.refuel();
        self.live_preview = None;
        let span = preview.body;
        if let PreviewSource::Provider { type_name, .. } = &preview.source {
            let mut provider = ProviderBody {
                type_name: type_name.rsplit('.').next().unwrap_or(type_name),
                target: span,
                found: None,
            };
            visit::walk_file(&mut provider, &parsed.ast);
            if let Some(body) = provider.found {
                let ty = self.prog.type_named(type_name).cloned();
                let ctx = self.type_ctx(file, ty).child();
                let r = self.eval_builder(&body, &ctx);
                return self.settle(r, file, span);
            }
        }
        let mut finder = Finder {
            target: preview.body,
            found: None,
        };
        visit::walk_file(&mut finder, &parsed.ast);
        match finder.found {
            Some(Found::Widget(w)) => {
                let ctx = self.file_ctx(file).child();
                let r = self.widget_preview(&w, &ctx, span);
                self.settle(r, file, span)
            }
            Some(Found::Closure(c)) => {
                let ctx = self.file_ctx(file).child();
                let previewable =
                    |s: &Stmt| matches!(&s.kind, StmtKind::Decl(d) if d.has_attr("Previewable"));
                let (state, body): (Vec<Stmt>, Vec<Stmt>) =
                    c.body.iter().cloned().partition(previewable);
                if !state.is_empty() {
                    // The macro makes a view of the body, with these declarations as its
                    // properties: the body runs again when they change.
                    let r = self.eval_builder(&state, &ctx);
                    self.settle(r, file, span);
                    let live = LivePreview {
                        body: Rc::new(body),
                        ctx,
                        span,
                        seen: 0,
                    };
                    let seen = self.state_digest(&live.ctx);
                    self.live_preview = Some(LivePreview { seen, ..live });
                    return self.run_live_preview();
                }
                let r = self.eval_builder(&c.body, &ctx);
                self.settle(r, file, span)
            }
            Some(Found::Expr(e)) => {
                let ctx = self.file_ctx(file).child();
                let r = self.eval(&e, &ctx, None);
                self.settle(r, file, span)
            }
            None => self.opaque(
                file,
                span,
                "runtime.unsupported",
                format!("The body of preview `{}` was not found.", preview.label),
            ),
        }
    }
}

/// A `#Preview` with `@Previewable` state: what runs again when that state changes.
#[derive(Debug)]
pub(crate) struct LivePreview {
    body: Rc<Vec<Stmt>>,
    ctx: Ctx,
    span: Span,
    seen: u64,
}

/// Finds the `previews` body of a `PreviewProvider` and reduces it to the preview at `target`.
struct ProviderBody<'n> {
    type_name: &'n str,
    target: Span,
    found: Option<Vec<Stmt>>,
}

impl Visitor for ProviderBody<'_> {
    fn visit_decl(&mut self, decl: &Decl) {
        if self.found.is_some() {
            return;
        }
        if let DeclKind::Type(t) = &decl.kind
            && t.name.name == self.type_name
            && contains(decl.span, self.target)
        {
            self.found = t.members.iter().find_map(|m| match &m.kind {
                DeclKind::Var(v) => v.bindings.iter().find_map(|b| {
                    let get = b.accessors.iter().find(|a| a.kind == AccessorKind::Get)?;
                    let body = get.body.as_ref()?;
                    contains(body.span, self.target).then(|| only(&body.stmts, self.target))
                }),
                _ => None,
            });
        }
        visit::walk_decl(self, decl);
    }
}

fn contains(outer: Span, inner: Span) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

/// `stmts` without the views around the one at `target`: declarations stay (the preview may
/// use them), and a `Group { … }` around it keeps its modifiers but not its other children.
fn only(stmts: &[Stmt], target: Span) -> Vec<Stmt> {
    let mut out = Vec::new();
    for s in stmts {
        if matches!(s.kind, StmtKind::Decl(_)) {
            out.push(s.clone());
            continue;
        }
        if !contains(s.span, target) {
            continue;
        }
        if let StmtKind::Expr(e) | StmtKind::Return(Some(e)) = &s.kind
            && e.span != target
            && let ExprKind::Call(call) = &e.kind
            && call.callee.as_ident().is_some()
            && let Some(t) = call.trailing.first()
        {
            // A `Group` without modifiers.
            out.extend(only(&t.closure.body, target));
            break;
        }
        let mut s = s.clone();
        match &mut s.kind {
            StmtKind::Expr(e) | StmtKind::Return(Some(e)) if e.span != target => {
                reduce_group(e, target);
            }
            StmtKind::If(i) if s.span != target => {
                let block = if contains(i.then.span, target) {
                    Some(&mut i.then)
                } else {
                    last_else(i)
                };
                if let Some(block) = block {
                    block.stmts = only(&block.stmts, target);
                }
            }
            StmtKind::IfConfig(c) => {
                for clause in &mut c.clauses {
                    if contains(clause.span, target) {
                        clause.items = only(&clause.items, target);
                    }
                }
            }
            _ => {}
        }
        out.push(s);
        break;
    }
    out
}

/// The final `else` block of an `if` chain.
fn last_else(i: &mut IfStmt) -> Option<&mut Block> {
    match i.else_branch.as_mut()? {
        ElseBranch::If(next) => last_else(next),
        ElseBranch::Block(b) => Some(b),
    }
}

/// Keeps only the child at `target` in the `Group { … }` at the base of a modifier chain.
fn reduce_group(e: &mut Expr, target: Span) {
    let call = match &mut e.kind {
        ExprKind::Member { base, .. } => return reduce_group(base, target),
        ExprKind::Call(call) => call,
        _ => return,
    };
    if let ExprKind::Member { base, .. } = &mut call.callee.kind {
        return reduce_group(base, target);
    }
    if let Some(t) = call.trailing.first_mut() {
        t.closure.body = only(&t.closure.body, target);
    }
}

enum Found {
    Closure(Box<Closure>),
    Expr(Box<Expr>),
    Widget(Box<WidgetPreview>),
}

/// `#Preview(as: .systemSmall) { MyWidget() } timeline: { entries }`.
struct WidgetPreview {
    widget: Closure,
    family: Expr,
    /// `using:`: the attributes of a Live Activity.
    attributes: Option<Expr>,
    /// `timeline:` or `contentStates:`.
    entries: Option<Closure>,
    /// `timelineProvider:`.
    provider: Option<Closure>,
}

impl Interp {
    /// The view of a widget for its first timeline entry.
    fn widget_preview(&mut self, w: &WidgetPreview, ctx: &Ctx, span: Span) -> R<Value> {
        let widget = self.eval_builder(&w.widget.body, ctx)?;
        let expected = swiftpeek_api::Ty::named("WidgetFamily");
        let family = self.eval(&w.family, ctx, Some(&expected))?;
        let attributes = match &w.attributes {
            Some(a) => self.eval(a, ctx, None)?,
            None => Value::Nil,
        };
        let entry = match (&w.entries, &w.provider) {
            (Some(entries), _) => {
                let scope = ctx.child();
                let mut first = Value::Nil;
                for s in &entries.body {
                    match &s.kind {
                        StmtKind::Expr(e) => {
                            first = self.eval(e, &scope, None)?;
                            break;
                        }
                        _ => {
                            self.exec_stmts(std::slice::from_ref(s), &scope)?;
                        }
                    }
                }
                first
            }
            (None, Some(provider)) => {
                let provider = self.eval_builder(&provider.body, ctx)?;
                let f = self.get_member(&provider, "placeholder", span, ctx, None)?;
                self.call_func(&f, vec![Value::Nil], span, ctx)?
            }
            _ => Value::Nil,
        };
        self.prelude_call(
            "_previewWidget",
            vec![widget, family, entry, attributes],
            span,
            ctx,
        )
    }
}

/// Finds the closure or expression whose span is `target`.
struct Finder {
    target: Span,
    found: Option<Found>,
}

impl Finder {
    fn check_macro(&mut self, m: &MacroExpansion) {
        let arg = |name: &str| {
            m.args
                .iter()
                .find(|a| a.label.as_ref().is_some_and(|l| l.name == name))
                .map(|a| a.value.clone())
        };
        let trailing = |name: &str| {
            m.trailing
                .iter()
                .find(|t| t.label.as_ref().is_some_and(|l| l.name == name))
                .map(|t| t.closure.clone())
        };
        if let (Some(family), Some(first)) = (arg("as"), m.trailing.first())
            && first.closure.span == self.target
        {
            self.found = Some(Found::Widget(Box::new(WidgetPreview {
                widget: first.closure.clone(),
                family,
                attributes: arg("using"),
                entries: trailing("timeline").or_else(|| trailing("contentStates")),
                provider: trailing("timelineProvider"),
            })));
            return;
        }
        for t in &m.trailing {
            if t.closure.span == self.target {
                self.found = Some(Found::Closure(Box::new(t.closure.clone())));
            }
        }
    }
}

impl Visitor for Finder {
    fn visit_decl(&mut self, decl: &Decl) {
        if self.found.is_some() {
            return;
        }
        if let DeclKind::Macro(m) = &decl.kind {
            self.check_macro(m);
        }
        visit::walk_decl(self, decl);
    }

    fn visit_expr(&mut self, expr: &Expr) {
        if self.found.is_some() {
            return;
        }
        match &expr.kind {
            ExprKind::Closure(c) if c.span == self.target => {
                self.found = Some(Found::Closure(c.clone()));
                return;
            }
            ExprKind::Macro(m) => self.check_macro(m),
            _ => {}
        }
        if self.found.is_none() && expr.span == self.target {
            self.found = Some(Found::Expr(Box::new(expr.clone())));
            return;
        }
        visit::walk_expr(self, expr);
    }
}
