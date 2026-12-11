//! Deterministic S-expression dump of the AST, for snapshots and `swiftpeek parse --ast`.
//!
//! Declarations and control-flow statements carry their `@line:column`; types are printed in
//! Swift spelling; lists that fit in [`WIDTH`] columns stay on one line.

use crate::ast::*;
use crate::{LineIndex, Span};

const WIDTH: usize = 100;

enum S {
    Atom(String),
    List(Vec<S>),
}

fn atom(s: impl Into<String>) -> S {
    S::Atom(s.into())
}

/// Renders `s`; returns the text and whether it spans several lines.
fn render(s: &S) -> (String, bool) {
    match s {
        S::Atom(a) => (a.clone(), false),
        S::List(items) => {
            let parts: Vec<(String, bool)> = items.iter().map(render).collect();
            let flat_len: usize = parts.iter().map(|(p, _)| p.len() + 1).sum::<usize>() + 1;
            if parts.iter().all(|(_, multi)| !multi) && flat_len <= WIDTH {
                let joined: Vec<&str> = parts.iter().map(|(p, _)| p.as_str()).collect();
                return (format!("({})", joined.join(" ")), false);
            }
            // Head: leading atoms on the first line; the rest indented below.
            let mut out = String::from("(");
            let mut iter = items.iter().zip(&parts).peekable();
            let mut first = true;
            while let Some((S::Atom(_), (text, _))) = iter.peek() {
                if !first {
                    out.push(' ');
                }
                out.push_str(text);
                first = false;
                iter.next();
            }
            for (_, (text, _)) in iter {
                out.push_str("\n  ");
                out.push_str(&text.replace('\n', "\n  "));
            }
            out.push(')');
            (out, true)
        }
    }
}

struct Printer<'a> {
    source: &'a str,
    lines: &'a LineIndex,
}

/// Dumps `file` as an indented S-expression.
pub(crate) fn dump(file: &SourceFile, source: &str, lines: &LineIndex) -> String {
    let p = Printer { source, lines };
    let mut out = String::new();
    for item in &file.items {
        out.push_str(&render(&p.stmt(item)).0);
        out.push('\n');
    }
    out
}

impl Printer<'_> {
    fn pos(&self, span: Span) -> S {
        atom(format!(
            "@{}",
            self.lines.position(self.source, span.start as usize)
        ))
    }

    // -- declarations ---------------------------------------------------------------------------

    fn decl(&self, d: &Decl) -> S {
        let mut v = Vec::new();
        let head = |v: &mut Vec<S>, kw: &str, name: Option<&str>| {
            v.push(atom(kw));
            if let Some(n) = name {
                v.push(atom(n));
            }
        };
        match &d.kind {
            DeclKind::Import(i) => {
                head(&mut v, "import", i.kind.as_deref());
                let path: Vec<&str> = i.path.iter().map(Ident::as_str).collect();
                v.push(atom(path.join(".")));
            }
            DeclKind::Type(t) => {
                head(&mut v, t.kind.keyword(), Some(t.name.as_str()));
                self.generics(&mut v, &t.generics);
            }
            DeclKind::Var(var) => head(&mut v, var.mutability.keyword(), None),
            DeclKind::Func(f) => head(&mut v, "func", Some(f.name.as_str())),
            DeclKind::Init(i) => head(
                &mut v,
                match i.failability {
                    Failability::None => "init",
                    Failability::Optional => "init?",
                    Failability::ImplicitlyUnwrapped => "init!",
                },
                None,
            ),
            DeclKind::Deinit(_) => head(&mut v, "deinit", None),
            DeclKind::Subscript(_) => head(&mut v, "subscript", None),
            DeclKind::EnumCase(_) => head(&mut v, "case", None),
            DeclKind::TypeAlias(t) => head(&mut v, "typealias", Some(t.name.as_str())),
            DeclKind::AssociatedType(t) => head(&mut v, "associatedtype", Some(t.name.as_str())),
            DeclKind::Operator(o) => {
                head(&mut v, "operator", None);
                v.push(atom(&o.fixity));
                v.push(atom(&o.name));
            }
            DeclKind::Macro(m) => return self.macro_expansion(m, Some(self.pos(d.span))),
            DeclKind::IfConfig(c) => return self.if_config(c, d.span, |p, x| p.decl(x)),
            DeclKind::CompilerDiagnostic { is_error, message } => {
                head(&mut v, if *is_error { "#error" } else { "#warning" }, None);
                v.push(atom(format!("{message:?}")));
            }
            DeclKind::Unsupported(kind) => head(&mut v, "unsupported-decl", Some(kind)),
            DeclKind::Error => head(&mut v, "<error-decl>", None),
        }
        v.push(self.pos(d.span));
        for a in &d.attrs {
            v.push(self.attribute(a));
        }
        for m in &d.modifiers {
            v.push(atom(m));
        }
        match &d.kind {
            DeclKind::Type(t) => {
                if !t.inherits.is_empty() {
                    let mut list = vec![atom(":")];
                    list.extend(t.inherits.iter().map(|ty| atom(type_str(ty))));
                    v.push(S::List(list));
                }
                self.requirements(&mut v, &t.requirements);
                v.extend(t.members.iter().map(|m| self.decl(m)));
            }
            DeclKind::Var(var) => {
                for (i, b) in var.bindings.iter().enumerate() {
                    if i > 0 {
                        v.push(atom(","));
                    }
                    v.push(self.pattern(&b.pattern));
                    if let Some(ty) = &b.ty {
                        v.push(atom(":"));
                        v.push(atom(type_str(ty)));
                    }
                    if let Some(init) = &b.init {
                        v.push(atom("="));
                        v.push(self.expr(init));
                    }
                    v.extend(b.accessors.iter().map(|a| self.accessor(a)));
                }
            }
            DeclKind::Func(f) => {
                self.generics(&mut v, &f.generics);
                v.push(self.params(&f.params));
                self.effects(&mut v, &f.effects);
                if let Some(r) = &f.result {
                    v.push(atom("->"));
                    v.push(atom(type_str(r)));
                }
                self.requirements(&mut v, &f.requirements);
                if let Some(body) = &f.body {
                    v.push(self.block("body", body));
                }
            }
            DeclKind::Init(i) => {
                self.generics(&mut v, &i.generics);
                v.push(self.params(&i.params));
                self.effects(&mut v, &i.effects);
                self.requirements(&mut v, &i.requirements);
                if let Some(body) = &i.body {
                    v.push(self.block("body", body));
                }
            }
            DeclKind::Deinit(Some(body)) => v.push(self.block("body", body)),
            DeclKind::Subscript(s) => {
                self.generics(&mut v, &s.generics);
                v.push(self.params(&s.params));
                if let Some(r) = &s.result {
                    v.push(atom("->"));
                    v.push(atom(type_str(r)));
                }
                v.extend(s.accessors.iter().map(|a| self.accessor(a)));
            }
            DeclKind::EnumCase(elems) => {
                for e in elems {
                    let mut item = vec![atom(e.name.as_str())];
                    if e.is_indirect {
                        item.push(atom("indirect"));
                    }
                    if let Some(params) = &e.params {
                        item.push(tuple_type_list(params));
                    }
                    if let Some(raw) = &e.raw_value {
                        item.push(atom("="));
                        item.push(self.expr(raw));
                    }
                    v.push(S::List(item));
                }
            }
            DeclKind::TypeAlias(t) => {
                self.generics(&mut v, &t.generics);
                v.push(atom("="));
                v.push(atom(type_str(&t.ty)));
            }
            DeclKind::AssociatedType(t) => {
                if !t.inherits.is_empty() {
                    let mut list = vec![atom(":")];
                    list.extend(t.inherits.iter().map(|ty| atom(type_str(ty))));
                    v.push(S::List(list));
                }
                if let Some(def) = &t.default {
                    v.push(atom("="));
                    v.push(atom(type_str(def)));
                }
            }
            DeclKind::Operator(o) => {
                if let Some(g) = &o.group {
                    v.push(atom(":"));
                    v.push(atom(g.as_str()));
                }
            }
            _ => {}
        }
        S::List(v)
    }

    fn attribute(&self, a: &Attribute) -> S {
        let name = format!("@{}", a.name.name);
        match &a.args {
            None => atom(name),
            Some(args) => {
                let mut v = vec![atom(name)];
                v.extend(args.iter().map(|arg| self.arg(arg)));
                S::List(v)
            }
        }
    }

    fn generics(&self, v: &mut Vec<S>, generics: &[GenericParam]) {
        if generics.is_empty() {
            return;
        }
        let parts: Vec<String> = generics
            .iter()
            .map(|g| {
                let mut s = if g.is_pack {
                    format!("each {}", g.name.name)
                } else {
                    g.name.name.clone()
                };
                if let Some(c) = &g.constraint {
                    s.push_str(": ");
                    s.push_str(&type_str(c));
                }
                s
            })
            .collect();
        v.push(atom(format!("<{}>", parts.join(", "))));
    }

    fn requirements(&self, v: &mut Vec<S>, reqs: &[Requirement]) {
        if reqs.is_empty() {
            return;
        }
        let mut list = vec![atom("where")];
        for r in reqs {
            let (op, target) = match &r.kind {
                RequirementKind::Conforms(t) => (":", t),
                RequirementKind::SameType(t) => ("==", t),
            };
            list.push(atom(format!(
                "{} {op} {}",
                type_str(&r.subject),
                type_str(target)
            )));
        }
        v.push(S::List(list));
    }

    fn effects(&self, v: &mut Vec<S>, e: &Effects) {
        if e.is_async {
            v.push(atom("async"));
        }
        match &e.throws {
            Some(Throws::Untyped) => v.push(atom("throws")),
            Some(Throws::Rethrows) => v.push(atom("rethrows")),
            Some(Throws::Typed(t)) => v.push(atom(format!("throws({})", type_str(t)))),
            None => {}
        }
    }

    fn params(&self, params: &[Param]) -> S {
        let mut v = vec![atom("params")];
        for p in params {
            let mut item = Vec::new();
            if let Some(ext) = &p.external {
                item.push(atom(ext.as_str()));
            }
            item.push(atom(p.name.as_str()));
            for m in &p.modifiers {
                item.push(atom(m));
            }
            if let Some(ty) = &p.ty {
                item.push(atom(":"));
                item.push(atom(type_str(ty)));
            }
            if p.variadic {
                item.push(atom("..."));
            }
            if let Some(def) = &p.default {
                item.push(atom("="));
                item.push(self.expr(def));
            }
            v.push(S::List(item));
        }
        S::List(v)
    }

    fn accessor(&self, a: &Accessor) -> S {
        let mut v = vec![atom(a.kind.keyword())];
        if let Some(p) = &a.param {
            v.push(atom(p.as_str()));
        }
        self.effects(&mut v, &a.effects);
        if let Some(body) = &a.body {
            v.extend(body.stmts.iter().map(|s| self.stmt(s)));
        } else {
            v.push(atom("<requirement>"));
        }
        S::List(v)
    }

    fn if_config<T>(&self, c: &IfConfig<T>, span: Span, item: fn(&Self, &T) -> S) -> S {
        let mut v = vec![atom("#if"), self.pos(span)];
        for clause in &c.clauses {
            let mut cl = vec![atom(match &clause.condition {
                Some(cond) => format!("{cond:?}"),
                None => "#else".to_owned(),
            })];
            cl.extend(clause.items.iter().map(|x| item(self, x)));
            v.push(S::List(cl));
        }
        S::List(v)
    }

    // -- statements -----------------------------------------------------------------------------

    fn block(&self, head: &str, b: &Block) -> S {
        let mut v = vec![atom(head)];
        v.extend(b.stmts.iter().map(|s| self.stmt(s)));
        S::List(v)
    }

    fn stmts(&self, head: &str, stmts: &[Stmt]) -> S {
        let mut v = vec![atom(head)];
        v.extend(stmts.iter().map(|s| self.stmt(s)));
        S::List(v)
    }

    fn stmt(&self, s: &Stmt) -> S {
        let pos = self.pos(s.span);
        match &s.kind {
            StmtKind::Expr(e) => self.expr(e),
            StmtKind::Decl(d) => self.decl(d),
            StmtKind::Return(e) => {
                let mut v = vec![atom("return")];
                if let Some(e) = e {
                    v.push(self.expr(e));
                }
                S::List(v)
            }
            StmtKind::Throw(e) => S::List(vec![atom("throw"), self.expr(e)]),
            StmtKind::Break(l) => label_stmt("break", l.as_ref()),
            StmtKind::Continue(l) => label_stmt("continue", l.as_ref()),
            StmtKind::Fallthrough => atom("fallthrough"),
            StmtKind::If(i) => self.if_stmt(i),
            StmtKind::Guard(g) => {
                let mut v = vec![atom("guard"), pos];
                v.push(self.conditions(&g.conditions));
                v.push(self.block("else", &g.else_body));
                S::List(v)
            }
            StmtKind::Switch(sw) => self.switch(sw),
            StmtKind::For(f) => {
                let mut v = vec![atom("for"), pos];
                if f.is_try {
                    v.push(atom("try"));
                }
                if f.is_await {
                    v.push(atom("await"));
                }
                v.push(self.pattern(&f.pattern));
                v.push(S::List(vec![atom("in"), self.expr(&f.sequence)]));
                if let Some(w) = &f.where_clause {
                    v.push(S::List(vec![atom("where"), self.expr(w)]));
                }
                v.push(self.block("do", &f.body));
                S::List(v)
            }
            StmtKind::While(w) => {
                let mut v = vec![atom("while"), pos];
                v.push(self.conditions(&w.conditions));
                v.push(self.block("do", &w.body));
                S::List(v)
            }
            StmtKind::RepeatWhile(r) => S::List(vec![
                atom("repeat"),
                pos,
                self.block("do", &r.body),
                S::List(vec![atom("while"), self.expr(&r.condition)]),
            ]),
            StmtKind::Do(d) => {
                let mut v = vec![atom("do"), pos, self.block("body", &d.body)];
                for c in &d.catches {
                    let mut cv = vec![atom("catch")];
                    if let Some(p) = &c.pattern {
                        cv.push(self.pattern(p));
                    }
                    if let Some(g) = &c.guard_expr {
                        cv.push(S::List(vec![atom("where"), self.expr(g)]));
                    }
                    cv.extend(c.body.stmts.iter().map(|s| self.stmt(s)));
                    v.push(S::List(cv));
                }
                S::List(v)
            }
            StmtKind::Defer(b) => {
                let mut v = vec![atom("defer"), pos];
                v.extend(b.stmts.iter().map(|s| self.stmt(s)));
                S::List(v)
            }
            StmtKind::Labeled { label, stmt } => {
                S::List(vec![atom(format!("{}:", label.name)), self.stmt(stmt)])
            }
            StmtKind::IfConfig(c) => self.if_config(c, s.span, |p, x| p.stmt(x)),
            StmtKind::Error => S::List(vec![atom("<error-stmt>"), pos]),
        }
    }

    fn if_stmt(&self, i: &IfStmt) -> S {
        let mut v = vec![atom("if"), self.pos(i.span)];
        v.push(self.conditions(&i.conditions));
        v.push(self.block("then", &i.then));
        match &i.else_branch {
            Some(ElseBranch::If(next)) => v.push(S::List(vec![atom("else"), self.if_stmt(next)])),
            Some(ElseBranch::Block(b)) => v.push(self.block("else", b)),
            None => {}
        }
        S::List(v)
    }

    fn switch(&self, sw: &SwitchStmt) -> S {
        let mut v = vec![atom("switch"), self.pos(sw.span), self.expr(&sw.subject)];
        for c in &sw.cases {
            let mut cv = Vec::new();
            if c.is_default {
                cv.push(atom(if c.is_unknown {
                    "@unknown-default"
                } else {
                    "default"
                }));
            } else {
                cv.push(atom("case"));
                cv.extend(c.patterns.iter().map(|p| self.pattern(p)));
            }
            if let Some(g) = &c.guard_expr {
                cv.push(S::List(vec![atom("where"), self.expr(g)]));
            }
            cv.push(self.stmts("do", &c.body));
            v.push(S::List(cv));
        }
        S::List(v)
    }

    fn conditions(&self, conds: &[Condition]) -> S {
        let mut v = vec![atom("cond")];
        for c in conds {
            v.push(match &c.kind {
                ConditionKind::Expr(e) => self.expr(e),
                ConditionKind::OptionalBinding {
                    mutability,
                    name,
                    ty,
                    value,
                } => {
                    let mut b = vec![
                        atom(format!("{}?", mutability.keyword())),
                        atom(name.as_str()),
                    ];
                    if let Some(ty) = ty {
                        b.push(atom(":"));
                        b.push(atom(type_str(ty)));
                    }
                    if let Some(value) = value {
                        b.push(atom("="));
                        b.push(self.expr(value));
                    }
                    S::List(b)
                }
                ConditionKind::Case { pattern, value } => S::List(vec![
                    atom("case"),
                    self.pattern(pattern),
                    atom("="),
                    self.expr(value),
                ]),
                ConditionKind::Availability { unavailable, specs } => {
                    let mut b = vec![atom(if *unavailable {
                        "#unavailable"
                    } else {
                        "#available"
                    })];
                    b.extend(specs.iter().map(|s| atom(format!("{s:?}"))));
                    S::List(b)
                }
                ConditionKind::Error => atom("<error-cond>"),
            });
        }
        S::List(v)
    }

    // -- expressions ----------------------------------------------------------------------------

    fn arg(&self, a: &Arg) -> S {
        match &a.label {
            Some(l) => S::List(vec![atom(format!("{}:", l.name)), self.expr(&a.value)]),
            None => self.expr(&a.value),
        }
    }

    fn trailing(&self, t: &TrailingClosure) -> S {
        let mut v = vec![atom(match &t.label {
            Some(l) => format!("trailing {}:", l.name),
            None => "trailing".to_owned(),
        })];
        v.push(self.closure(&t.closure));
        S::List(v)
    }

    fn closure(&self, c: &Closure) -> S {
        let mut v = vec![atom("closure")];
        for a in &c.attrs {
            v.push(self.attribute(a));
        }
        if !c.captures.is_empty() {
            let mut cv = vec![atom("capture")];
            for cap in &c.captures {
                let mut item = Vec::new();
                if let Some(o) = &cap.ownership {
                    item.push(atom(o));
                }
                item.push(atom(cap.name.as_str()));
                if let Some(value) = &cap.value {
                    item.push(atom("="));
                    item.push(self.expr(value));
                }
                cv.push(S::List(item));
            }
            v.push(S::List(cv));
        }
        if let Some(params) = &c.params {
            v.push(self.params(params));
        }
        self.effects(&mut v, &c.effects);
        if let Some(r) = &c.result {
            v.push(atom("->"));
            v.push(atom(type_str(r)));
        }
        v.extend(c.body.iter().map(|s| self.stmt(s)));
        S::List(v)
    }

    fn macro_expansion(&self, m: &MacroExpansion, pos: Option<S>) -> S {
        let mut v = vec![atom(format!("#{}", m.name.name))];
        if let Some(pos) = pos {
            v.push(pos);
        }
        if !m.generic_args.is_empty() {
            let args: Vec<String> = m.generic_args.iter().map(type_str).collect();
            v.push(atom(format!("<{}>", args.join(", "))));
        }
        v.extend(m.args.iter().map(|a| self.arg(a)));
        v.extend(m.trailing.iter().map(|t| self.trailing(t)));
        S::List(v)
    }

    fn expr(&self, e: &Expr) -> S {
        let list = |items: Vec<S>| S::List(items);
        match &e.kind {
            ExprKind::Ident(n) => atom(n),
            ExprKind::SelfRef => atom("self"),
            ExprKind::Super => atom("super"),
            ExprKind::Int(t) | ExprKind::Float(t) | ExprKind::MagicLiteral(t) => atom(t),
            ExprKind::Bool(b) => atom(b.to_string()),
            ExprKind::Nil => atom("nil"),
            ExprKind::Str(s) => self.string(s),
            ExprKind::Regex(r) => list(vec![atom("regex"), atom(format!("{r:?}"))]),
            ExprKind::Array(items) => {
                let mut v = vec![atom("array")];
                v.extend(items.iter().map(|x| self.expr(x)));
                list(v)
            }
            ExprKind::Dict(pairs) => {
                let mut v = vec![atom("dict")];
                v.extend(
                    pairs
                        .iter()
                        .map(|(k, val)| list(vec![self.expr(k), self.expr(val)])),
                );
                list(v)
            }
            ExprKind::Tuple(elems) => {
                let mut v = vec![atom("tuple")];
                v.extend(elems.iter().map(|el| match &el.label {
                    Some(l) => list(vec![atom(format!("{}:", l.name)), self.expr(&el.value)]),
                    None => self.expr(&el.value),
                }));
                list(v)
            }
            ExprKind::Member { base, name } => {
                list(vec![atom("."), self.expr(base), atom(name.as_str())])
            }
            ExprKind::ImplicitMember(n) => atom(format!(".{}", n.name)),
            ExprKind::OptionalChain(b) => list(vec![atom("?"), self.expr(b)]),
            ExprKind::ForceUnwrap(b) => list(vec![atom("!"), self.expr(b)]),
            ExprKind::Call(c) => {
                let mut v = vec![atom("call"), self.expr(&c.callee)];
                v.extend(c.args.iter().map(|a| self.arg(a)));
                v.extend(c.trailing.iter().map(|t| self.trailing(t)));
                list(v)
            }
            ExprKind::Subscript { base, args } => {
                let mut v = vec![atom("subscript"), self.expr(base)];
                v.extend(args.iter().map(|a| self.arg(a)));
                list(v)
            }
            ExprKind::Closure(c) => self.closure(c),
            ExprKind::Prefix { op, operand } => {
                list(vec![atom(format!("prefix{op}")), self.expr(operand)])
            }
            ExprKind::Postfix { op, operand } => {
                list(vec![atom(format!("postfix{op}")), self.expr(operand)])
            }
            ExprKind::InOut(x) => list(vec![atom("&"), self.expr(x)]),
            ExprKind::Binary { op, lhs, rhs } => {
                list(vec![atom(op.as_str()), self.expr(lhs), self.expr(rhs)])
            }
            ExprKind::Assign { op, target, value } => {
                list(vec![atom(op.as_str()), self.expr(target), self.expr(value)])
            }
            ExprKind::Ternary {
                cond,
                then,
                otherwise,
            } => list(vec![
                atom("?:"),
                self.expr(cond),
                self.expr(then),
                self.expr(otherwise),
            ]),
            ExprKind::Range { start, end, closed } => list(vec![
                atom(if *closed { "..." } else { "..<" }),
                start.as_ref().map_or_else(|| atom("_"), |x| self.expr(x)),
                end.as_ref().map_or_else(|| atom("_"), |x| self.expr(x)),
            ]),
            ExprKind::Cast { expr, kind, ty } => list(vec![
                atom(match kind {
                    CastKind::Plain => "as",
                    CastKind::Optional => "as?",
                    CastKind::Forced => "as!",
                }),
                self.expr(expr),
                atom(type_str(ty)),
            ]),
            ExprKind::Is { expr, ty } => {
                list(vec![atom("is"), self.expr(expr), atom(type_str(ty))])
            }
            ExprKind::Try { kind, expr } => list(vec![
                atom(match kind {
                    TryKind::Plain => "try",
                    TryKind::Optional => "try?",
                    TryKind::Forced => "try!",
                }),
                self.expr(expr),
            ]),
            ExprKind::Await(x) => list(vec![atom("await"), self.expr(x)]),
            ExprKind::KeyPath(kp) => self.key_path(kp),
            ExprKind::Macro(m) => self.macro_expansion(m, None),
            ExprKind::If(i) => self.if_stmt(i),
            ExprKind::Switch(s) => self.switch(s),
            ExprKind::Type(t) => list(vec![atom("type"), atom(type_str(t))]),
            ExprKind::PackExpansion(x) => list(vec![atom("repeat"), self.expr(x)]),
            ExprKind::PackElement(x) => list(vec![atom("each"), self.expr(x)]),
            ExprKind::Unsupported(kind) => list(vec![atom("unsupported"), atom(kind)]),
            ExprKind::Error => atom("<error>"),
        }
    }

    fn key_path(&self, kp: &KeyPath) -> S {
        let mut s = String::from("\\");
        if let Some(root) = &kp.root {
            s.push_str(&type_str(root));
        }
        let mut subscripts = Vec::new();
        for c in &kp.components {
            match c {
                KeyPathComponent::Property(n) => {
                    s.push('.');
                    s.push_str(&n.name);
                }
                KeyPathComponent::OptionalChain => s.push('?'),
                KeyPathComponent::ForceUnwrap => s.push('!'),
                KeyPathComponent::Subscript(args) => {
                    s.push_str("[…]");
                    subscripts.extend(args.iter().map(|a| self.arg(a)));
                }
            }
        }
        if subscripts.is_empty() {
            atom(s)
        } else {
            let mut v = vec![atom(s)];
            v.extend(subscripts);
            S::List(v)
        }
    }

    fn string(&self, s: &StringLit) -> S {
        let kind = match s.kind {
            StringKind::Line => None,
            StringKind::MultiLine => Some("\"\"\"".to_owned()),
            StringKind::Raw(n) => Some(format!("raw#{n}")),
        };
        if let (Some(text), None) = (s.as_plain(), &kind) {
            return atom(format!("{text:?}"));
        }
        let mut v = vec![atom("str")];
        if let Some(kind) = kind {
            v.push(atom(kind));
        }
        for seg in &s.segments {
            v.push(match seg {
                StringSegment::Text(t) => atom(format!("{t:?}")),
                StringSegment::Interpolation(args) => {
                    let mut iv = vec![atom("\\")];
                    iv.extend(args.iter().map(|a| self.arg(a)));
                    S::List(iv)
                }
            });
        }
        S::List(v)
    }

    // -- patterns -------------------------------------------------------------------------------

    fn pattern(&self, p: &Pattern) -> S {
        match &p.kind {
            PatternKind::Wildcard => atom("_"),
            PatternKind::Binding(n) => atom(n.as_str()),
            PatternKind::ValueBinding {
                mutability,
                pattern,
            } => S::List(vec![atom(mutability.keyword()), self.pattern(pattern)]),
            PatternKind::Tuple(elems) => {
                let mut v = vec![atom("tuple")];
                v.extend(elems.iter().map(|e| self.tuple_pattern_elem(e)));
                S::List(v)
            }
            PatternKind::EnumCase { parent, name, args } => {
                let mut v = vec![atom(format!(".{}", name.name))];
                if let Some(parent) = parent {
                    v.push(S::List(vec![atom("of"), self.expr(parent)]));
                }
                if let Some(args) = args {
                    v.extend(args.iter().map(|e| self.tuple_pattern_elem(e)));
                }
                S::List(v)
            }
            PatternKind::Optional(inner) => S::List(vec![atom("?"), self.pattern(inner)]),
            PatternKind::Is(t) => S::List(vec![atom("is"), atom(type_str(t))]),
            PatternKind::Cast { pattern, ty } => {
                S::List(vec![atom("as"), self.pattern(pattern), atom(type_str(ty))])
            }
            PatternKind::Expr(e) => S::List(vec![atom("~="), self.expr(e)]),
            PatternKind::Error => atom("<error-pattern>"),
        }
    }

    fn tuple_pattern_elem(&self, e: &TuplePatternElem) -> S {
        match &e.label {
            Some(l) => S::List(vec![atom(format!("{}:", l.name)), self.pattern(&e.pattern)]),
            None => self.pattern(&e.pattern),
        }
    }
}

fn label_stmt(kw: &str, label: Option<&Ident>) -> S {
    match label {
        Some(l) => S::List(vec![atom(kw), atom(l.as_str())]),
        None => atom(kw),
    }
}

fn tuple_type_list(elems: &[TupleTypeElem]) -> S {
    S::List(
        elems
            .iter()
            .map(|e| {
                atom(match &e.label {
                    Some(l) => format!("{}: {}", l.name, type_str(&e.ty)),
                    None => type_str(&e.ty),
                })
            })
            .collect(),
    )
}

fn tuple_type_str(elems: &[TupleTypeElem]) -> String {
    let parts: Vec<String> = elems
        .iter()
        .map(|e| match &e.label {
            Some(l) => format!("{}: {}", l.name, type_str(&e.ty)),
            None => type_str(&e.ty),
        })
        .collect();
    format!("({})", parts.join(", "))
}

/// A type in Swift spelling.
pub(crate) fn type_str(t: &Type) -> String {
    match &t.kind {
        TypeKind::Named(components) => components
            .iter()
            .map(|c| {
                if c.args.is_empty() {
                    c.name.name.clone()
                } else {
                    let args: Vec<String> = c.args.iter().map(type_str).collect();
                    format!("{}<{}>", c.name.name, args.join(", "))
                }
            })
            .collect::<Vec<_>>()
            .join("."),
        TypeKind::Optional(inner) => format!("{}?", type_str(inner)),
        TypeKind::ImplicitlyUnwrapped(inner) => format!("{}!", type_str(inner)),
        TypeKind::Array(inner) => format!("[{}]", type_str(inner)),
        TypeKind::Dictionary { key, value } => format!("[{}: {}]", type_str(key), type_str(value)),
        TypeKind::Tuple(elems) => tuple_type_str(elems),
        TypeKind::Function {
            params,
            effects,
            result,
        } => {
            let mut s = tuple_type_str(params);
            if effects.is_async {
                s.push_str(" async");
            }
            match &effects.throws {
                Some(Throws::Untyped) => s.push_str(" throws"),
                Some(Throws::Rethrows) => s.push_str(" rethrows"),
                Some(Throws::Typed(t)) => s.push_str(&format!(" throws({})", type_str(t))),
                None => {}
            }
            format!("{s} -> {}", type_str(result))
        }
        TypeKind::Opaque(inner) => format!("some {}", type_str(inner)),
        TypeKind::Existential(inner) => format!("any {}", type_str(inner)),
        TypeKind::Composition(parts) => parts.iter().map(type_str).collect::<Vec<_>>().join(" & "),
        TypeKind::Metatype { base, is_protocol } => format!(
            "{}.{}",
            type_str(base),
            if *is_protocol { "Protocol" } else { "Type" }
        ),
        TypeKind::Suppressed(n) => format!("~{}", n.name),
        TypeKind::PackExpansion(inner) => format!("repeat {}", type_str(inner)),
        TypeKind::PackElement(inner) => format!("each {}", type_str(inner)),
        TypeKind::Error => "<error-type>".to_owned(),
    }
}
