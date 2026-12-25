//! Statements, function bodies and result builders.

use std::rc::Rc;

use swiftpeek_api::Ty;
use swiftpeek_syntax::Span;
use swiftpeek_syntax::ast::{self, ConditionKind, Decl, DeclKind, Stmt, StmtKind};

use crate::interp::{Ctx, Flow, Interp, R};
use crate::program::Wrapper;
use crate::value::{Dict, Func, List, Str, Value};
use swiftpeek_syntax::ifconfig::active_clause;

/// A sequence being iterated by `for … in`.
pub(crate) enum Seq {
    /// Elements of an array or set.
    List(Rc<List>, usize),
    /// Key / value pairs of a dictionary.
    Pairs(Rc<Dict>, usize),
    /// Integers `next..end`.
    Ints { next: i64, end: i64 },
    /// Materialized values (characters of a string).
    Values(std::vec::IntoIter<Value>),
}

impl Seq {
    /// The next element.
    pub(crate) fn next_value(&mut self) -> Option<Value> {
        match self {
            Self::List(l, i) => {
                let v = l.get(*i).cloned();
                *i += 1;
                v
            }
            Self::Pairs(d, i) => {
                let v = d.entries.get(*i).map(|(k, v)| {
                    Value::tuple(vec![
                        (Some(Rc::from("key")), k.clone()),
                        (Some(Rc::from("value")), v.clone()),
                    ])
                });
                *i += 1;
                v
            }
            Self::Ints { next, end } => {
                if *next < *end {
                    let v = *next;
                    *next += 1;
                    Some(Value::Int(v))
                } else {
                    None
                }
            }
            Self::Values(it) => it.next(),
        }
    }
}

fn label_matches(flow_label: Option<&Str>, label: Option<&str>) -> bool {
    match flow_label {
        None => true,
        Some(l) => label == Some(&**l),
    }
}

impl Interp {
    /// Runs statements in `ctx` (with `defer` blocks run on every exit, last first).
    pub(crate) fn exec_stmts(&mut self, stmts: &[Stmt], ctx: &Ctx) -> R<()> {
        let mut defers: Vec<&ast::Block> = Vec::new();
        let mut result = Ok(());
        // A local function can be called above its declaration.
        for s in stmts.iter().skip(1) {
            if let StmtKind::Decl(d) = &s.kind
                && matches!(d.kind, DeclKind::Func(_))
            {
                result = result.and_then(|()| self.exec_decl(d, ctx));
            }
        }
        for s in stmts {
            if let StmtKind::Defer(b) = &s.kind {
                defers.push(b);
                continue;
            }
            if let Err(e) = self.exec_stmt(s, ctx) {
                result = Err(e);
                break;
            }
        }
        for b in defers.iter().rev() {
            let r = self.exec_stmts(&b.stmts, &ctx.child());
            if result.is_ok() {
                result = r;
            }
        }
        result
    }

    /// Runs a function body: a single expression is the result (implicit return).
    pub(crate) fn exec_body(&mut self, stmts: &[Stmt], ctx: &Ctx) -> R<Value> {
        let r = match stmts {
            [single] => match &single.kind {
                StmtKind::Expr(e) => {
                    let ret = ctx.ret.clone();
                    self.eval(e, ctx, ret.as_deref()).map(|v| match &ret {
                        Some(t) => crate::ops::coerce(v, t),
                        None => v,
                    })
                }
                StmtKind::If(i) => {
                    let ret = ctx.ret.clone();
                    self.eval_if_expr(i, ctx, ret.as_deref())
                }
                StmtKind::Switch(s) => {
                    let ret = ctx.ret.clone();
                    self.eval_switch_expr(s, ctx, ret.as_deref())
                }
                _ => self.exec_stmts(stmts, ctx).map(|()| Value::Void),
            },
            _ => self.exec_stmts(stmts, ctx).map(|()| Value::Void),
        };
        match r {
            Err(Flow::Return(v)) => Ok(match ctx.ret.as_deref() {
                Some(t) => crate::ops::coerce(v, t),
                None => v,
            }),
            other => other,
        }
    }

    #[allow(clippy::too_many_lines)]
    fn exec_stmt(&mut self, s: &Stmt, ctx: &Ctx) -> R<()> {
        self.tick(ctx.file, s.span)?;
        match &s.kind {
            StmtKind::Expr(e) => {
                self.eval(e, ctx, None)?;
                Ok(())
            }
            StmtKind::Decl(d) => self.exec_decl(d, ctx),
            StmtKind::Return(e) => {
                let v = match e {
                    Some(e) => {
                        let ret = ctx.ret.clone();
                        let v = self.eval(e, ctx, ret.as_deref())?;
                        match &ret {
                            Some(t) => crate::ops::coerce(v, t),
                            None => v,
                        }
                    }
                    None => Value::Void,
                };
                Err(Flow::Return(v))
            }
            StmtKind::Throw(e) => {
                let v = self.eval(e, ctx, None)?;
                Err(Flow::Throw(v))
            }
            StmtKind::Break(l) => Err(Flow::Break(l.as_ref().map(|l| Rc::from(l.as_str())))),
            StmtKind::Continue(l) => Err(Flow::Continue(l.as_ref().map(|l| Rc::from(l.as_str())))),
            StmtKind::Fallthrough => Err(Flow::Fallthrough),
            StmtKind::If(i) => self.exec_if(i, ctx),
            StmtKind::Guard(g) => {
                if self.eval_conditions(&g.conditions, ctx)? {
                    return Ok(());
                }
                self.exec_stmts(&g.else_body.stmts, &ctx.child())?;
                Err(self.fault(
                    ctx.file,
                    s.span,
                    "runtime.fault",
                    "The `else` of a `guard` must not fall through.",
                ))
            }
            StmtKind::Switch(sw) => self.exec_switch(sw, ctx, None),
            StmtKind::For(f) => self.exec_for(f, ctx, None),
            StmtKind::While(w) => self.exec_while(w, ctx, None),
            StmtKind::RepeatWhile(r) => self.exec_repeat(r, ctx, None),
            StmtKind::Do(d) => self.exec_do(d, ctx),
            StmtKind::Defer(b) => self.exec_stmts(&b.stmts, &ctx.child()),
            StmtKind::Labeled { label, stmt } => {
                let l = Some(label.as_str());
                let r = match &stmt.kind {
                    StmtKind::For(f) => self.exec_for(f, ctx, l),
                    StmtKind::While(w) => self.exec_while(w, ctx, l),
                    StmtKind::RepeatWhile(r) => self.exec_repeat(r, ctx, l),
                    StmtKind::Switch(sw) => self.exec_switch(sw, ctx, l),
                    _ => self.exec_stmt(stmt, ctx),
                };
                match r {
                    Err(Flow::Break(Some(b))) if &*b == label.as_str() => Ok(()),
                    other => other,
                }
            }
            StmtKind::IfConfig(c) => {
                let active = active_clause(c.clauses.iter().map(|c| c.condition.as_deref()));
                match active.and_then(|i| c.clauses.get(i)) {
                    Some(clause) => self.exec_stmts(&clause.items, ctx),
                    None => Ok(()),
                }
            }
            // The syntax error was reported by the parser.
            StmtKind::Error => Ok(()),
        }
    }

    fn exec_if(&mut self, i: &ast::IfStmt, ctx: &Ctx) -> R<()> {
        let inner = ctx.child();
        if self.eval_conditions(&i.conditions, &inner)? {
            return self.exec_stmts(&i.then.stmts, &inner);
        }
        match &i.else_branch {
            Some(ast::ElseBranch::If(next)) => self.exec_if(next, ctx),
            Some(ast::ElseBranch::Block(b)) => self.exec_stmts(&b.stmts, &ctx.child()),
            None => Ok(()),
        }
    }

    fn exec_switch(&mut self, sw: &ast::SwitchStmt, ctx: &Ctx, label: Option<&str>) -> R<()> {
        let subject = self.eval(&sw.subject, ctx, None)?;
        if subject.is_opaque() {
            return Ok(());
        }
        let Some((mut index, mut cctx)) = self.select_case(sw, &subject, ctx)? else {
            return Err(self.fault(
                ctx.file,
                sw.span,
                "runtime.fault",
                format!(
                    "No case of the switch matches {}.",
                    crate::describe::debug_text(&subject)
                ),
            ));
        };
        loop {
            let body = sw.cases.get(index).map_or(&[][..], |c| c.body.as_slice());
            match self.exec_stmts(body, &cctx) {
                Err(Flow::Fallthrough) => {
                    index += 1;
                    if index >= sw.cases.len() {
                        return Ok(());
                    }
                    cctx = ctx.child();
                }
                Err(Flow::Break(l)) if label_matches(l.as_ref(), label) => return Ok(()),
                other => return other,
            }
        }
    }

    /// The first case of `sw` matching `subject`, with its bindings.
    pub(crate) fn select_case(
        &mut self,
        sw: &ast::SwitchStmt,
        subject: &Value,
        ctx: &Ctx,
    ) -> R<Option<(usize, Ctx)>> {
        for (i, case) in sw.cases.iter().enumerate() {
            if case.is_default {
                return Ok(Some((i, ctx.child())));
            }
            for p in &case.patterns {
                let inner = ctx.child();
                if !self.match_pattern(p, subject, &inner, false)? {
                    continue;
                }
                if let Some(g) = &case.guard_expr {
                    let ok = self.eval(g, &inner, Some(&Ty::named("Bool")))?;
                    if !matches!(ok, Value::Bool(true)) {
                        continue;
                    }
                }
                return Ok(Some((i, inner)));
            }
        }
        Ok(None)
    }

    /// The elements a sequence of the project gives (`func next() -> Element?`). An endless
    /// one stops at a length no preview shows.
    pub(crate) fn iterated(&mut self, v: &Value, span: Span, ctx: &Ctx) -> R<Vec<Value>> {
        const LONGEST: usize = 10_000;
        let mut it = v.clone();
        if !self.has_member(&it, "next") {
            it = self.call_method(v, "makeIterator", Vec::new());
            if !self.has_member(&it, "next") {
                return match &it {
                    Value::Struct(_) | Value::Object(_) => Ok(Vec::new()),
                    other => crate::stdlib::elements(self, other, span, ctx),
                };
            }
        }
        let cell = Rc::new(std::cell::RefCell::new(it.clone()));
        let mut out = Vec::new();
        while out.len() < LONGEST {
            self.burn(1, ctx.file, span)?;
            let now = cell.borrow().clone();
            match self.call_mutating(&cell, now, "next", span, ctx)? {
                Value::Nil | Value::Opaque(_) => break,
                x => out.push(x),
            }
        }
        Ok(out)
    }

    /// The elements of a sequence.
    pub(crate) fn sequence(&mut self, v: &Value, span: Span, ctx: &Ctx) -> R<Seq> {
        Ok(match v {
            Value::Array(l) | Value::Set(l) => Seq::List(Rc::clone(l), 0),
            Value::Dict(d) => Seq::Pairs(Rc::clone(d), 0),
            Value::Data(d) => Seq::Values(
                d.iter()
                    .map(|b| Value::Int(i64::from(*b)))
                    .collect::<Vec<_>>()
                    .into_iter(),
            ),
            Value::Range(r) => match r.int_bounds() {
                Some((lo, hi)) if r.lower.is_some() && r.upper.is_some() => {
                    Seq::Ints { next: lo, end: hi }
                }
                _ => {
                    if let (Some(Value::Int(lo)), None) = (&r.lower, &r.upper) {
                        // `0...`: iterate until the loop stops (fuel bounds it).
                        Seq::Ints {
                            next: *lo,
                            end: i64::MAX,
                        }
                    } else {
                        return Err(self.fault(
                            ctx.file,
                            span,
                            "runtime.type-mismatch",
                            "Only integer ranges can be iterated.",
                        ));
                    }
                }
            },
            Value::Str(s) => Seq::Values(
                crate::chars::graphemes(s)
                    .into_iter()
                    .map(Value::str)
                    .collect::<Vec<_>>()
                    .into_iter(),
            ),
            Value::Opaque(_) | Value::Nil => Seq::Values(Vec::new().into_iter()),
            Value::Struct(_) | Value::Object(_)
                if self.has_member(v, "next") || self.has_member(v, "makeIterator") =>
            {
                Seq::Values(self.iterated(v, span, ctx)?.into_iter())
            }
            other => {
                return Err(self.fault(
                    ctx.file,
                    span,
                    "runtime.unsupported",
                    format!("Cannot iterate over a value of type {}.", other.type_name()),
                ));
            }
        })
    }

    fn exec_for(&mut self, f: &ast::ForStmt, ctx: &Ctx, label: Option<&str>) -> R<()> {
        let seq = self.eval(&f.sequence, ctx, None)?;
        let mut it = self.sequence(&seq, f.sequence.span, ctx)?;
        while let Some(item) = it.next_value() {
            self.tick(ctx.file, f.body.span)?;
            let inner = ctx.child();
            if !self.match_pattern(&f.pattern, &item, &inner, true)? {
                continue;
            }
            if let Some(w) = &f.where_clause {
                let ok = self.eval(w, &inner, Some(&Ty::named("Bool")))?;
                if !matches!(ok, Value::Bool(true)) {
                    continue;
                }
            }
            match self.exec_stmts(&f.body.stmts, &inner) {
                Ok(()) => {}
                Err(Flow::Break(l)) if label_matches(l.as_ref(), label) => break,
                Err(Flow::Continue(l)) if label_matches(l.as_ref(), label) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn exec_while(&mut self, w: &ast::WhileStmt, ctx: &Ctx, label: Option<&str>) -> R<()> {
        loop {
            self.tick(ctx.file, w.body.span)?;
            let inner = ctx.child();
            if !self.eval_conditions(&w.conditions, &inner)? {
                return Ok(());
            }
            match self.exec_stmts(&w.body.stmts, &inner) {
                Ok(()) => {}
                Err(Flow::Break(l)) if label_matches(l.as_ref(), label) => return Ok(()),
                Err(Flow::Continue(l)) if label_matches(l.as_ref(), label) => {}
                Err(e) => return Err(e),
            }
        }
    }

    fn exec_repeat(&mut self, r: &ast::RepeatWhileStmt, ctx: &Ctx, label: Option<&str>) -> R<()> {
        loop {
            self.tick(ctx.file, r.body.span)?;
            match self.exec_stmts(&r.body.stmts, &ctx.child()) {
                Ok(()) => {}
                Err(Flow::Break(l)) if label_matches(l.as_ref(), label) => return Ok(()),
                Err(Flow::Continue(l)) if label_matches(l.as_ref(), label) => {}
                Err(e) => return Err(e),
            }
            let c = self.eval(&r.condition, ctx, Some(&Ty::named("Bool")))?;
            if !matches!(c, Value::Bool(true)) {
                return Ok(());
            }
        }
    }

    fn exec_do(&mut self, d: &ast::DoStmt, ctx: &Ctx) -> R<()> {
        let r = self.exec_stmts(&d.body.stmts, &ctx.child());
        let Err(Flow::Throw(err)) = r else {
            return r;
        };
        for c in &d.catches {
            let inner = ctx.child();
            let matched = match &c.pattern {
                None => {
                    inner.scope.define("error", err.clone());
                    true
                }
                Some(p) => self.match_pattern(p, &err, &inner, true)?,
            };
            if !matched {
                continue;
            }
            if let Some(g) = &c.guard_expr {
                let ok = self.eval(g, &inner, Some(&Ty::named("Bool")))?;
                if !matches!(ok, Value::Bool(true)) {
                    continue;
                }
            }
            return self.exec_stmts(&c.body.stmts, &inner);
        }
        Err(Flow::Throw(err))
    }

    /// Evaluates `if` / `guard` / `while` conditions, binding names in `ctx.scope`.
    pub(crate) fn eval_conditions(&mut self, conds: &[ast::Condition], ctx: &Ctx) -> R<bool> {
        for c in conds {
            match &c.kind {
                ConditionKind::Expr(e) => match self.eval(e, ctx, Some(&Ty::named("Bool")))? {
                    Value::Bool(true) => {}
                    Value::Bool(false) | Value::Opaque(_) => return Ok(false),
                    other => return Err(self.type_fault(ctx, e.span, "Bool", &other)),
                },
                ConditionKind::OptionalBinding {
                    name, ty, value, ..
                } => {
                    let ty = ty.as_ref().map(|t| Ty::Optional(Box::new(Ty::from_ast(t))));
                    let v = match value {
                        Some(e) => self.eval(e, ctx, ty.as_ref())?,
                        None => self.lookup_ident(name.as_str(), c.span, ctx, None)?,
                    };
                    if v.is_nil() || v.is_opaque() {
                        return Ok(false);
                    }
                    let v = match &ty {
                        Some(t) => crate::ops::coerce(v, t),
                        None => v,
                    };
                    ctx.scope.define(name.as_str(), v);
                }
                ConditionKind::Case { pattern, value } => {
                    let v = self.eval(value, ctx, None)?;
                    if !self.match_pattern(pattern, &v, ctx, false)? {
                        return Ok(false);
                    }
                }
                ConditionKind::Availability { unavailable, .. } => {
                    if *unavailable {
                        return Ok(false);
                    }
                }
                ConditionKind::Error => return Ok(false),
            }
        }
        Ok(true)
    }

    /// A local declaration.
    pub(crate) fn exec_decl(&mut self, d: &Decl, ctx: &Ctx) -> R<()> {
        let top_level = Rc::ptr_eq(&ctx.scope, &self.root);
        match &d.kind {
            DeclKind::Var(v) => {
                let wrapper = d
                    .attrs
                    .iter()
                    .find_map(|a| Wrapper::from_attr(&a.name.name));
                for binding in &v.bindings {
                    if top_level
                        && let Some(name) = binding.pattern.binding_name()
                        && let Some(name) = self.prog.var_key(name, ctx.file)
                        && self
                            .prog
                            .vars
                            .get(&name)
                            .is_some_and(|g| g.file == ctx.file)
                    {
                        // A top-level variable is a lazily initialized global: initialize it
                        // now, in statement order (script mode).
                        if !binding.is_computed() {
                            self.read_global(&name, binding.span, ctx)?;
                        }
                        continue;
                    }
                    if binding.is_computed() {
                        if let Some(name) = binding.pattern.binding_name() {
                            let builder = d.has_attr("ViewBuilder");
                            let b = computed_local(ctx, binding, builder);
                            ctx.scope.define_wrapped(name, b);
                        }
                        continue;
                    }
                    let ty = crate::program::declared_type(binding);
                    let value = match &binding.init {
                        Some(e) => {
                            let v = self.eval(e, ctx, ty.as_ref())?;
                            match &ty {
                                Some(t) => crate::ops::coerce(v, t),
                                None => v,
                            }
                        }
                        None if matches!(ty, Some(Ty::Optional(_))) => Value::Nil,
                        None => Value::Void,
                    };
                    // `@Dependency(\.clock) var clock` in a function: what the wrapper holds.
                    if wrapper.is_none()
                        && let Some(attr) = d.attrs.iter().find(|a| {
                            self.find_user_type(&a.name.name, ctx)
                                .is_some_and(|t| t.declared && t.is_property_wrapper)
                        })
                    {
                        let optional = matches!(ty, Some(Ty::Optional(_)));
                        let given = (binding.init.is_some() || optional).then_some(value);
                        let storage =
                            self.wrapper_instance(attr, given, optional, binding.span, ctx)?;
                        let value = match storage {
                            Value::Struct(_) | Value::Object(_) | Value::Enum(_) => {
                                self.get_member(&storage, "wrappedValue", binding.span, ctx, None)?
                            }
                            other => other,
                        };
                        if let Some(name) = binding.pattern.binding_name() {
                            ctx.scope.define(name, value);
                        }
                        continue;
                    }
                    match (wrapper, binding.pattern.binding_name()) {
                        (Some(w), Some(name)) if w.is_cell() => {
                            ctx.scope
                                .define_wrapped(name, crate::call::wrap_initial(Some(w), value));
                        }
                        (None, Some(name)) if ty.is_some() => {
                            ctx.scope.define_typed(name, value, ty.map(Rc::new));
                        }
                        _ => {
                            if !self.match_pattern(&binding.pattern, &value, ctx, true)? {
                                return Err(self.fault(
                                    ctx.file,
                                    binding.span,
                                    "runtime.fault",
                                    "The value does not match the pattern.",
                                ));
                            }
                        }
                    }
                }
                Ok(())
            }
            DeclKind::Func(f) => {
                if top_level && self.prog.funcs.contains_key(f.name.as_str()) {
                    return Ok(());
                }
                let mut defs = vec![crate::program::local_func_def(ctx.file, d, f)];
                // Overloads: `func next(delay:)` then `func next(percentage:)` in one body.
                if let Some((Value::Func(first), _)) = ctx.scope.take_here(f.name.as_str())
                    && let Func::User {
                        defs: first,
                        recv: None,
                        ..
                    } = &*first
                {
                    defs.splice(0..0, first.iter().cloned());
                }
                ctx.scope.define(
                    f.name.as_str(),
                    Value::Func(Rc::new(Func::User {
                        defs: Rc::from(defs.into_boxed_slice()),
                        recv: None,
                        env: Some(Rc::clone(&ctx.scope)),
                    })),
                );
                Ok(())
            }
            DeclKind::Type(t) => {
                if !top_level && let Some(def) = self.prog.local_type(ctx.file, d.span.start) {
                    let def = Value::Type(crate::value::TypeRef::User(Rc::clone(def)));
                    ctx.scope.define(t.name.as_str(), def);
                }
                Ok(())
            }
            DeclKind::TypeAlias(a) => {
                if !top_level {
                    let ty = self.resolve_type(&Ty::from_ast(&a.ty), ctx);
                    ctx.scope.define(a.name.as_str(), Value::Type(ty));
                }
                Ok(())
            }
            DeclKind::IfConfig(c) => {
                let active = active_clause(c.clauses.iter().map(|c| c.condition.as_deref()));
                if let Some(clause) = active.and_then(|i| c.clauses.get(i)) {
                    for d in &clause.items {
                        self.exec_decl(d, ctx)?;
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    // -----------------------------------------------------------------------------------------
    // Result builders
    // -----------------------------------------------------------------------------------------

    /// Evaluates statements with `@ViewBuilder` semantics: every expression statement is a
    /// child; `if` / `switch` select content; a fault in one child becomes a placeholder child.
    pub(crate) fn eval_builder(&mut self, stmts: &[Stmt], ctx: &Ctx) -> R<Value> {
        let mut children = Vec::new();
        for s in stmts {
            match self.build_stmt(s, ctx, &mut children) {
                Ok(()) | Err(Flow::NilChain) => {}
                Err(Flow::Fault(f)) => {
                    let p = self.report_fault(&f);
                    children.push(p);
                }
                Err(Flow::Return(v)) => return Ok(v),
                Err(e) => return Err(e),
            }
        }
        Ok(combine(children))
    }

    fn build_stmt(&mut self, s: &Stmt, ctx: &Ctx, children: &mut Vec<Value>) -> R<()> {
        self.tick(ctx.file, s.span)?;
        match &s.kind {
            StmtKind::Expr(e) => {
                let v = self.eval(e, ctx, None)?;
                if !matches!(v, Value::Void) {
                    children.push(v);
                }
                Ok(())
            }
            StmtKind::If(i) => {
                let v = self.build_if(i, ctx)?;
                children.push(v);
                Ok(())
            }
            StmtKind::Switch(sw) => {
                let subject = self.eval(&sw.subject, ctx, None)?;
                if subject.is_opaque() {
                    children.push(subject);
                    return Ok(());
                }
                let v = match self.select_case(sw, &subject, ctx)? {
                    Some((i, inner)) => {
                        let body = sw.cases.get(i).map_or(&[][..], |c| c.body.as_slice());
                        let content = self.eval_builder(body, &inner)?;
                        conditional(i64::try_from(i).unwrap_or(0), content)
                    }
                    None => {
                        return Err(self.fault(
                            ctx.file,
                            sw.span,
                            "runtime.fault",
                            "No case of the switch matches.",
                        ));
                    }
                };
                children.push(v);
                Ok(())
            }
            StmtKind::For(f) => {
                let seq = self.eval(&f.sequence, ctx, None)?;
                let mut it = self.sequence(&seq, f.sequence.span, ctx)?;
                let mut items = Vec::new();
                while let Some(item) = it.next_value() {
                    let inner = ctx.child();
                    if !self.match_pattern(&f.pattern, &item, &inner, true)? {
                        continue;
                    }
                    items.push(self.eval_builder(&f.body.stmts, &inner)?);
                }
                children.push(Value::native(
                    "ForEach",
                    "array",
                    None,
                    vec![(Rc::from("children"), Value::array(items))],
                ));
                Ok(())
            }
            StmtKind::IfConfig(c) => {
                let active = active_clause(c.clauses.iter().map(|c| c.condition.as_deref()));
                if let Some(clause) = active.and_then(|i| c.clauses.get(i)) {
                    for s in &clause.items {
                        self.build_stmt(s, ctx, children)?;
                    }
                }
                Ok(())
            }
            _ => self.exec_stmt(s, ctx),
        }
    }

    fn build_if(&mut self, i: &ast::IfStmt, ctx: &Ctx) -> R<Value> {
        let inner = ctx.child();
        if self.eval_conditions(&i.conditions, &inner)? {
            let content = self.eval_builder(&i.then.stmts, &inner)?;
            return Ok(conditional(0, content));
        }
        match &i.else_branch {
            Some(ast::ElseBranch::If(next)) => {
                let content = self.build_if(next, ctx)?;
                Ok(conditional(1, content))
            }
            Some(ast::ElseBranch::Block(b)) => {
                let content = self.eval_builder(&b.stmts, &ctx.child())?;
                Ok(conditional(1, content))
            }
            None => Ok(conditional(1, empty_view())),
        }
    }
}

/// The binding behind a local computed variable (`var total: Int { … }` in a body): reads
/// run the getter in the scope of the declaration, writes run the setter.
fn computed_local(ctx: &Ctx, binding: &ast::VarBinding, builder: bool) -> Value {
    let accessor = |kind: ast::AccessorKind, params: Option<Vec<ast::Param>>| {
        let found = binding.accessors.iter().find(|a| a.kind == kind);
        let params = params.map(|mut ps| {
            if let (Some(p), Some(name)) = (ps.first_mut(), found.and_then(|a| a.param.as_ref())) {
                p.name = name.clone();
            }
            ps
        });
        let is_get = kind == ast::AccessorKind::Get;
        let code = ast::Closure {
            attrs: Vec::new(),
            captures: Vec::new(),
            params,
            shorthand: 0,
            effects: ast::Effects::default(),
            result: binding.ty.clone().filter(|_| is_get),
            body: found
                .and_then(|a| a.body.as_ref())
                .map(|b| b.stmts.clone())
                .unwrap_or_default(),
            span: found.map_or(binding.span, |a| a.span),
        };
        Value::Func(Rc::new(Func::Closure(crate::value::ClosureFn {
            code: Rc::new(code),
            env: Rc::clone(&ctx.scope),
            file: ctx.file,
            builder: builder && is_get,
            self_ty: ctx.ty.clone(),
            result: None,
        })))
    };
    let new_value = ast::Param {
        external: None,
        name: ast::Ident {
            name: "newValue".to_owned(),
            span: binding.span,
        },
        ty: None,
        modifiers: Vec::new(),
        variadic: false,
        default: None,
        span: binding.span,
    };
    Value::Binding(Rc::new(crate::value::BindingValue::Custom {
        get: accessor(ast::AccessorKind::Get, Some(Vec::new())),
        set: accessor(ast::AccessorKind::Set, Some(vec![new_value])),
    }))
}

/// `EmptyView()`.
pub(crate) fn empty_view() -> Value {
    Value::native("EmptyView", "init", None, Vec::new())
}

fn conditional(branch: i64, content: Value) -> Value {
    Value::native(
        "_ConditionalContent",
        "if",
        None,
        vec![
            (Rc::from("branch"), Value::Int(branch)),
            (Rc::from("content"), content),
        ],
    )
}

/// Combines builder children: nothing, one view, or a `TupleView`.
pub(crate) fn combine(mut children: Vec<Value>) -> Value {
    match children.len() {
        0 => empty_view(),
        1 => children.pop().unwrap_or_else(empty_view),
        _ => Value::native(
            "TupleView",
            "init",
            None,
            vec![(Rc::from("children"), Value::array(children))],
        ),
    }
}
