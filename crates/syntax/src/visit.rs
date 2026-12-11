//! A read-only AST visitor.
//!
//! Override the `visit_*` methods you need and call the matching `walk_*` function to keep
//! descending. Recursion depth is bounded by [`crate::MAX_DEPTH`] because the lowering never
//! builds deeper trees.

use crate::ast::*;

/// Read-only AST visitor with default methods that visit every child.
pub trait Visitor {
    /// Visits a declaration.
    fn visit_decl(&mut self, decl: &Decl) {
        walk_decl(self, decl);
    }
    /// Visits a statement.
    fn visit_stmt(&mut self, stmt: &Stmt) {
        walk_stmt(self, stmt);
    }
    /// Visits an expression.
    fn visit_expr(&mut self, expr: &Expr) {
        walk_expr(self, expr);
    }
    /// Visits a pattern.
    fn visit_pattern(&mut self, pattern: &Pattern) {
        walk_pattern(self, pattern);
    }
    /// Visits a type.
    fn visit_type(&mut self, ty: &Type) {
        walk_type(self, ty);
    }
    /// Visits an attribute.
    fn visit_attribute(&mut self, attr: &Attribute) {
        for arg in attr.args.iter().flatten() {
            self.visit_expr(&arg.value);
        }
    }
}

/// Visits every top-level item of `file`.
pub fn walk_file<V: Visitor + ?Sized>(v: &mut V, file: &SourceFile) {
    for item in &file.items {
        v.visit_stmt(item);
    }
}

fn walk_block<V: Visitor + ?Sized>(v: &mut V, block: &Block) {
    for s in &block.stmts {
        v.visit_stmt(s);
    }
}

fn walk_generics<V: Visitor + ?Sized>(v: &mut V, generics: &[GenericParam], reqs: &[Requirement]) {
    for g in generics {
        if let Some(c) = &g.constraint {
            v.visit_type(c);
        }
    }
    for r in reqs {
        v.visit_type(&r.subject);
        match &r.kind {
            RequirementKind::Conforms(t) | RequirementKind::SameType(t) => v.visit_type(t),
        }
    }
}

fn walk_params<V: Visitor + ?Sized>(v: &mut V, params: &[Param]) {
    for p in params {
        if let Some(t) = &p.ty {
            v.visit_type(t);
        }
        if let Some(d) = &p.default {
            v.visit_expr(d);
        }
    }
}

fn walk_effects<V: Visitor + ?Sized>(v: &mut V, effects: &Effects) {
    if let Some(Throws::Typed(t)) = &effects.throws {
        v.visit_type(t);
    }
}

fn walk_accessors<V: Visitor + ?Sized>(v: &mut V, accessors: &[Accessor]) {
    for a in accessors {
        if let Some(b) = &a.body {
            walk_block(v, b);
        }
    }
}

/// Visits the children of a declaration.
pub fn walk_decl<V: Visitor + ?Sized>(v: &mut V, decl: &Decl) {
    for a in &decl.attrs {
        v.visit_attribute(a);
    }
    match &decl.kind {
        DeclKind::Type(t) => {
            walk_generics(v, &t.generics, &t.requirements);
            for i in &t.inherits {
                v.visit_type(i);
            }
            for m in &t.members {
                v.visit_decl(m);
            }
        }
        DeclKind::Var(var) => {
            for b in &var.bindings {
                v.visit_pattern(&b.pattern);
                if let Some(t) = &b.ty {
                    v.visit_type(t);
                }
                if let Some(e) = &b.init {
                    v.visit_expr(e);
                }
                walk_accessors(v, &b.accessors);
            }
        }
        DeclKind::Func(f) => {
            walk_generics(v, &f.generics, &f.requirements);
            walk_params(v, &f.params);
            walk_effects(v, &f.effects);
            if let Some(r) = &f.result {
                v.visit_type(r);
            }
            if let Some(b) = &f.body {
                walk_block(v, b);
            }
        }
        DeclKind::Init(i) => {
            walk_generics(v, &i.generics, &i.requirements);
            walk_params(v, &i.params);
            walk_effects(v, &i.effects);
            if let Some(b) = &i.body {
                walk_block(v, b);
            }
        }
        DeclKind::Deinit(Some(b)) => walk_block(v, b),
        DeclKind::Subscript(s) => {
            walk_generics(v, &s.generics, &[]);
            walk_params(v, &s.params);
            if let Some(r) = &s.result {
                v.visit_type(r);
            }
            walk_accessors(v, &s.accessors);
        }
        DeclKind::EnumCase(elems) => {
            for e in elems {
                for p in e.params.iter().flatten() {
                    v.visit_type(&p.ty);
                }
                if let Some(raw) = &e.raw_value {
                    v.visit_expr(raw);
                }
            }
        }
        DeclKind::TypeAlias(t) => {
            walk_generics(v, &t.generics, &[]);
            v.visit_type(&t.ty);
        }
        DeclKind::AssociatedType(t) => {
            for i in &t.inherits {
                v.visit_type(i);
            }
            if let Some(d) = &t.default {
                v.visit_type(d);
            }
        }
        DeclKind::Macro(m) => walk_macro(v, m),
        DeclKind::IfConfig(c) => {
            for clause in &c.clauses {
                for d in &clause.items {
                    v.visit_decl(d);
                }
            }
        }
        DeclKind::Import(_)
        | DeclKind::Deinit(None)
        | DeclKind::Operator(_)
        | DeclKind::CompilerDiagnostic { .. }
        | DeclKind::Unsupported(_)
        | DeclKind::Error => {}
    }
}

fn walk_conditions<V: Visitor + ?Sized>(v: &mut V, conds: &[Condition]) {
    for c in conds {
        match &c.kind {
            ConditionKind::Expr(e) => v.visit_expr(e),
            ConditionKind::OptionalBinding { ty, value, .. } => {
                if let Some(t) = ty {
                    v.visit_type(t);
                }
                if let Some(e) = value {
                    v.visit_expr(e);
                }
            }
            ConditionKind::Case { pattern, value } => {
                v.visit_pattern(pattern);
                v.visit_expr(value);
            }
            ConditionKind::Availability { .. } | ConditionKind::Error => {}
        }
    }
}

fn walk_if<V: Visitor + ?Sized>(v: &mut V, i: &IfStmt) {
    walk_conditions(v, &i.conditions);
    walk_block(v, &i.then);
    match &i.else_branch {
        Some(ElseBranch::If(next)) => walk_if(v, next),
        Some(ElseBranch::Block(b)) => walk_block(v, b),
        None => {}
    }
}

fn walk_switch<V: Visitor + ?Sized>(v: &mut V, s: &SwitchStmt) {
    v.visit_expr(&s.subject);
    for c in &s.cases {
        for p in &c.patterns {
            v.visit_pattern(p);
        }
        if let Some(g) = &c.guard_expr {
            v.visit_expr(g);
        }
        for st in &c.body {
            v.visit_stmt(st);
        }
    }
}

/// Visits the children of a statement.
pub fn walk_stmt<V: Visitor + ?Sized>(v: &mut V, stmt: &Stmt) {
    match &stmt.kind {
        StmtKind::Expr(e) | StmtKind::Throw(e) | StmtKind::Return(Some(e)) => v.visit_expr(e),
        StmtKind::Decl(d) => v.visit_decl(d),
        StmtKind::If(i) => walk_if(v, i),
        StmtKind::Guard(g) => {
            walk_conditions(v, &g.conditions);
            walk_block(v, &g.else_body);
        }
        StmtKind::Switch(s) => walk_switch(v, s),
        StmtKind::For(f) => {
            v.visit_pattern(&f.pattern);
            v.visit_expr(&f.sequence);
            if let Some(w) = &f.where_clause {
                v.visit_expr(w);
            }
            walk_block(v, &f.body);
        }
        StmtKind::While(w) => {
            walk_conditions(v, &w.conditions);
            walk_block(v, &w.body);
        }
        StmtKind::RepeatWhile(r) => {
            walk_block(v, &r.body);
            v.visit_expr(&r.condition);
        }
        StmtKind::Do(d) => {
            walk_block(v, &d.body);
            for c in &d.catches {
                if let Some(p) = &c.pattern {
                    v.visit_pattern(p);
                }
                if let Some(g) = &c.guard_expr {
                    v.visit_expr(g);
                }
                walk_block(v, &c.body);
            }
        }
        StmtKind::Defer(b) => walk_block(v, b),
        StmtKind::Labeled { stmt, .. } => v.visit_stmt(stmt),
        StmtKind::IfConfig(c) => {
            for clause in &c.clauses {
                for s in &clause.items {
                    v.visit_stmt(s);
                }
            }
        }
        StmtKind::Return(None)
        | StmtKind::Break(_)
        | StmtKind::Continue(_)
        | StmtKind::Fallthrough
        | StmtKind::Error => {}
    }
}

fn walk_args<V: Visitor + ?Sized>(v: &mut V, args: &[Arg]) {
    for a in args {
        v.visit_expr(&a.value);
    }
}

fn walk_closure<V: Visitor + ?Sized>(v: &mut V, c: &Closure) {
    for a in &c.attrs {
        v.visit_attribute(a);
    }
    for cap in &c.captures {
        if let Some(e) = &cap.value {
            v.visit_expr(e);
        }
    }
    if let Some(params) = &c.params {
        walk_params(v, params);
    }
    walk_effects(v, &c.effects);
    if let Some(r) = &c.result {
        v.visit_type(r);
    }
    for s in &c.body {
        v.visit_stmt(s);
    }
}

fn walk_macro<V: Visitor + ?Sized>(v: &mut V, m: &MacroExpansion) {
    for t in &m.generic_args {
        v.visit_type(t);
    }
    walk_args(v, &m.args);
    for t in &m.trailing {
        walk_closure(v, &t.closure);
    }
}

/// Visits the children of an expression.
pub fn walk_expr<V: Visitor + ?Sized>(v: &mut V, expr: &Expr) {
    match &expr.kind {
        ExprKind::Str(s) => {
            for seg in &s.segments {
                if let StringSegment::Interpolation(args) = seg {
                    walk_args(v, args);
                }
            }
        }
        ExprKind::Array(items) => {
            for i in items {
                v.visit_expr(i);
            }
        }
        ExprKind::Dict(pairs) => {
            for (k, val) in pairs {
                v.visit_expr(k);
                v.visit_expr(val);
            }
        }
        ExprKind::Tuple(elems) => {
            for e in elems {
                v.visit_expr(&e.value);
            }
        }
        ExprKind::Member { base, .. }
        | ExprKind::OptionalChain(base)
        | ExprKind::ForceUnwrap(base)
        | ExprKind::InOut(base)
        | ExprKind::Await(base)
        | ExprKind::PackExpansion(base)
        | ExprKind::PackElement(base)
        | ExprKind::Prefix { operand: base, .. }
        | ExprKind::Postfix { operand: base, .. }
        | ExprKind::Try { expr: base, .. } => v.visit_expr(base),
        ExprKind::Call(c) => {
            v.visit_expr(&c.callee);
            walk_args(v, &c.args);
            for t in &c.trailing {
                walk_closure(v, &t.closure);
            }
        }
        ExprKind::Subscript { base, args } => {
            v.visit_expr(base);
            walk_args(v, args);
        }
        ExprKind::Closure(c) => walk_closure(v, c),
        ExprKind::Binary { lhs, rhs, .. } => {
            v.visit_expr(lhs);
            v.visit_expr(rhs);
        }
        ExprKind::Assign { target, value, .. } => {
            v.visit_expr(target);
            v.visit_expr(value);
        }
        ExprKind::Ternary {
            cond,
            then,
            otherwise,
        } => {
            v.visit_expr(cond);
            v.visit_expr(then);
            v.visit_expr(otherwise);
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                v.visit_expr(s);
            }
            if let Some(e) = end {
                v.visit_expr(e);
            }
        }
        ExprKind::Cast { expr, ty, .. } | ExprKind::Is { expr, ty } => {
            v.visit_expr(expr);
            v.visit_type(ty);
        }
        ExprKind::KeyPath(kp) => {
            if let Some(root) = &kp.root {
                v.visit_type(root);
            }
            for c in &kp.components {
                if let KeyPathComponent::Subscript(args) = c {
                    walk_args(v, args);
                }
            }
        }
        ExprKind::Macro(m) => walk_macro(v, m),
        ExprKind::If(i) => walk_if(v, i),
        ExprKind::Switch(s) => walk_switch(v, s),
        ExprKind::Type(t) => v.visit_type(t),
        ExprKind::Ident(_)
        | ExprKind::SelfRef
        | ExprKind::Super
        | ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::Nil
        | ExprKind::Regex(_)
        | ExprKind::MagicLiteral(_)
        | ExprKind::ImplicitMember(_)
        | ExprKind::Unsupported(_)
        | ExprKind::Error => {}
    }
}

/// Visits the children of a pattern.
pub fn walk_pattern<V: Visitor + ?Sized>(v: &mut V, pattern: &Pattern) {
    match &pattern.kind {
        PatternKind::ValueBinding { pattern, .. } | PatternKind::Optional(pattern) => {
            v.visit_pattern(pattern);
        }
        PatternKind::Tuple(elems) => {
            for e in elems {
                v.visit_pattern(&e.pattern);
            }
        }
        PatternKind::EnumCase { parent, args, .. } => {
            if let Some(p) = parent {
                v.visit_expr(p);
            }
            for e in args.iter().flatten() {
                v.visit_pattern(&e.pattern);
            }
        }
        PatternKind::Is(t) => v.visit_type(t),
        PatternKind::Cast { pattern, ty } => {
            v.visit_pattern(pattern);
            v.visit_type(ty);
        }
        PatternKind::Expr(e) => v.visit_expr(e),
        PatternKind::Wildcard | PatternKind::Binding(_) | PatternKind::Error => {}
    }
}

/// Visits the children of a type.
pub fn walk_type<V: Visitor + ?Sized>(v: &mut V, ty: &Type) {
    match &ty.kind {
        TypeKind::Named(components) => {
            for c in components {
                for a in &c.args {
                    v.visit_type(a);
                }
            }
        }
        TypeKind::Optional(t)
        | TypeKind::ImplicitlyUnwrapped(t)
        | TypeKind::Array(t)
        | TypeKind::Opaque(t)
        | TypeKind::Existential(t)
        | TypeKind::PackExpansion(t)
        | TypeKind::PackElement(t) => v.visit_type(t),
        TypeKind::Metatype { base, .. } => v.visit_type(base),
        TypeKind::Dictionary { key, value } => {
            v.visit_type(key);
            v.visit_type(value);
        }
        TypeKind::Tuple(elems) => {
            for e in elems {
                v.visit_type(&e.ty);
            }
        }
        TypeKind::Function {
            params,
            effects,
            result,
        } => {
            for p in params {
                v.visit_type(&p.ty);
            }
            walk_effects(v, effects);
            v.visit_type(result);
        }
        TypeKind::Composition(parts) => {
            for p in parts {
                v.visit_type(p);
            }
        }
        TypeKind::Suppressed(_) | TypeKind::Error => {}
    }
}
