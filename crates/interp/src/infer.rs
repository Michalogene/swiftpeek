//! Static types of simple expressions, without evaluating them.
//!
//! The interpreter types values, not expressions. A few forms need the type of something whose
//! value says nothing: the left side of `favicon ?? .empty` when it is `nil`, the receiver of
//! `phase == .done`, an argument that decides between two overloads. This module follows the
//! declarations (properties, functions, initializers) and answers `None` when it is unsure.

use std::rc::Rc;

use swiftpeek_api::Ty;
use swiftpeek_syntax::ast::{BinaryOp, Expr, ExprKind};

use crate::interp::{Ctx, Interp};
use crate::program::{Member, TypeDef};
use crate::value::{TypeRef, Value};

/// What a value of the function type `t` returns.
fn returned(t: Option<Ty>) -> Option<Ty> {
    match t?.unwrap_optional() {
        Ty::Func { result, .. } => Some((**result).clone()),
        _ => None,
    }
}

/// Nesting followed through initial values without a declared type.
const MAX_DEPTH: u8 = 6;

impl Interp {
    /// The declared type of `e`, when the declarations it names say it.
    pub(crate) fn static_type(&self, e: &Expr, ctx: &Ctx) -> Option<Ty> {
        self.type_at(e, ctx, 0)
    }

    fn type_at(&self, e: &Expr, ctx: &Ctx, depth: u8) -> Option<Ty> {
        if depth > MAX_DEPTH {
            return None;
        }
        let next = |e: &Expr| self.type_at(e, ctx, depth + 1);
        match &e.kind {
            ExprKind::Int(_) => Some(Ty::named("Int")),
            ExprKind::Float(_) => Some(Ty::named("Double")),
            ExprKind::Bool(_) | ExprKind::Is { .. } => Some(Ty::named("Bool")),
            ExprKind::Str(_) => Some(Ty::named("String")),
            ExprKind::SelfRef => ctx.ty.as_ref().map(|t| Ty::named(&t.name)),
            ExprKind::Ident(name) => self.ident_type(name, ctx, depth),
            ExprKind::OptionalChain(b) | ExprKind::ForceUnwrap(b) => {
                next(b).map(|t| t.unwrap_optional().clone())
            }
            ExprKind::Try { expr, .. } | ExprKind::Await(expr) => next(expr),
            ExprKind::Cast { ty, .. } => Some(Ty::from_ast(ty)),
            ExprKind::Ternary {
                then, otherwise, ..
            } => next(then).or_else(|| next(otherwise)),
            ExprKind::Binary { op, lhs, rhs } => match op {
                BinaryOp::Coalesce => next(lhs)
                    .map(|t| t.unwrap_optional().clone())
                    .or_else(|| next(rhs)),
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => {
                    match (next(lhs)?, next(rhs)) {
                        // `2 * width`: a literal takes the type of the other operand.
                        (l, Some(r)) if l.is_numeric() && r.is_float() => Some(r),
                        (l, _) => Some(l),
                    }
                }
                BinaryOp::Custom(_) => None,
                BinaryOp::BitAnd
                | BinaryOp::BitOr
                | BinaryOp::BitXor
                | BinaryOp::Shl
                | BinaryOp::Shr => next(lhs),
                _ => Some(Ty::named("Bool")),
            },
            ExprKind::Member { base, name } => {
                if let Some(def) = self.named_type(base, ctx) {
                    return self.static_member_type(&def, &name.name, depth);
                }
                let base = next(base)?;
                self.member_type(base.unwrap_optional(), &name.name, ctx, depth)
            }
            ExprKind::Subscript { base, args } => match (next(base)?, args.as_slice()) {
                (Ty::Array(t), [a]) if !matches!(a.value.kind, ExprKind::Range { .. }) => Some(*t),
                (Ty::Dict(_, v), [_]) => Some(Ty::Optional(v)),
                _ => None,
            },
            ExprKind::Call(call) => self.call_type(&call.callee, ctx, depth),
            _ => None,
        }
    }

    /// The type a call to `callee` returns.
    fn call_type(&self, callee: &Expr, ctx: &Ctx, depth: u8) -> Option<Ty> {
        if let Some(def) = self.named_type(callee, ctx) {
            return Some(Ty::named(&def.name));
        }
        // Overloads with different results say nothing.
        let result = |members: &[Member]| {
            let mut results = members.iter().filter_map(|m| match m {
                Member::Method(f) if f.generics.is_empty() => Some(f.result.clone()),
                _ => None,
            });
            let first = results.next()??;
            results.all(|r| r.as_ref() == Some(&first)).then_some(first)
        };
        match &callee.kind {
            ExprKind::Type(t) => Some(Ty::from_ast(t)),
            ExprKind::Ident(name) => {
                if ctx.scope.lookup(name).is_some() {
                    return returned(self.ident_type(name, ctx, depth));
                }
                if let Some(t) = ctx.ty.as_ref().and_then(|def| {
                    self.in_hierarchy(def, |d| {
                        d.members.get(name.as_str()).and_then(|m| result(m))
                    })
                }) {
                    return Some(t);
                }
                if let Some(f) = self.prog.funcs.get(name.as_str()).and_then(|f| f.first()) {
                    return f.generics.is_empty().then(|| f.result.clone()).flatten();
                }
                // `private let languageProvider: () -> String?`, called.
                if let Some(t) = returned(self.ident_type(name, ctx, depth + 1)) {
                    return Some(t);
                }
                name.starts_with(char::is_uppercase)
                    .then(|| Ty::named(name))
            }
            ExprKind::Member { base, name } => {
                if let Some(def) = self.named_type(base, ctx) {
                    if &*name.name == "init" {
                        return Some(Ty::named(&def.name));
                    }
                    return self
                        .in_hierarchy(&def, |d| {
                            d.statics.get(name.name.as_str()).and_then(|m| result(m))
                        })
                        .map(|t| own(t, &def));
                }
                let base = self.type_at(base, ctx, depth + 1)?;
                if name.name == "data" && base.unwrap_optional().name() == Some("String") {
                    // `json.data(using: .utf8)`.
                    return Some(Ty::Optional(Box::new(Ty::named("Data"))));
                }
                let def = self.find_user_type(base.unwrap_optional().name()?, ctx)?;
                self.in_hierarchy(&def, |d| {
                    d.members.get(name.name.as_str()).and_then(|m| result(m))
                })
                .map(|t| own(t, &def))
            }
            _ => None,
        }
    }

    /// The project type `e` names (`Palette`, `Design.Color`).
    fn named_type(&self, e: &Expr, ctx: &Ctx) -> Option<Rc<TypeDef>> {
        let name = dotted(e)?;
        if !name
            .rsplit('.')
            .next()
            .is_some_and(|n| n.starts_with(char::is_uppercase))
        {
            return None;
        }
        match ctx.scope.lookup(name.split('.').next().unwrap_or(&name)) {
            Some((Value::Type(t), _)) if !name.contains('.') => match t.base() {
                TypeRef::User(def) => Some(Rc::clone(def)),
                _ => self.find_user_type(&name, ctx).filter(|t| t.declared),
            },
            Some((Value::Type(_), _)) | None => {
                self.find_user_type(&name, ctx).filter(|t| t.declared)
            }
            Some(_) => None,
        }
    }

    fn ident_type(&self, name: &str, ctx: &Ctx, depth: u8) -> Option<Ty> {
        if let Some(t) = ctx.scope.declared_type(name) {
            return Some((*t).clone());
        }
        if let Some((v, _)) = ctx.scope.lookup(name) {
            return crate::ops::ty_of_value(&v);
        }
        let plain = name.strip_prefix('$').unwrap_or(name);
        if let Some(t) = ctx
            .ty
            .as_ref()
            .and_then(|def| self.property_type(def, plain, depth))
        {
            return Some(if plain.len() == name.len() {
                t
            } else {
                Ty::Named {
                    name: "Binding".to_owned(),
                    args: vec![t],
                }
            });
        }
        let key = self.prog.var_key(name, ctx.file)?;
        let var = self.prog.vars.get(&key)?;
        var.ty.clone().or_else(|| {
            let ctx = self.type_ctx(var.file, None);
            self.type_at(var.init.as_deref()?, &ctx, depth + 1)
        })
    }

    fn member_type(&self, base: &Ty, name: &str, ctx: &Ctx, depth: u8) -> Option<Ty> {
        match base {
            Ty::Array(_) | Ty::Dict(..) if name == "count" => Some(Ty::named("Int")),
            Ty::Array(t) if matches!(name, "first" | "last") => Some(Ty::Optional(t.clone())),
            Ty::Tuple(elems) => {
                let index = name.parse::<usize>().ok();
                elems
                    .iter()
                    .enumerate()
                    .find(|(i, (l, _))| Some(*i) == index || l.as_deref() == Some(name))
                    .map(|(_, (_, t))| t.clone())
            }
            Ty::Named { name: tn, .. } => {
                if let Some(def) = self.find_user_type(tn, ctx)
                    && let Some(t) = self.property_type(&def, name, depth)
                {
                    return Some(t);
                }
                self.api.property(tn, name).cloned()
            }
            _ => None,
        }
    }

    /// The type of instance property `name` of `def`.
    pub(crate) fn property_type(&self, def: &Rc<TypeDef>, name: &str, depth: u8) -> Option<Ty> {
        if let Some(p) = def.stored.iter().find(|p| &*p.name == name) {
            return p.ty.clone().or_else(|| {
                let owner = self.prog.types.get(&p.owner).cloned();
                let ctx = self.type_ctx(p.file, owner);
                self.type_at(p.init.as_deref()?, &ctx, depth + 1)
            });
        }
        self.in_hierarchy(def, |d| {
            d.members.get(name)?.iter().find_map(|m| match m {
                Member::Computed(c) => c.ty.clone(),
                _ => None,
            })
        })
        .map(|t| own(t, def))
        .or_else(|| match name {
            "rawValue" => def.raw_type.as_ref().map(|t| Ty::named(t)),
            _ => None,
        })
    }

    /// The type of static member or enum case `name` of `def`.
    fn static_member_type(&self, def: &Rc<TypeDef>, name: &str, depth: u8) -> Option<Ty> {
        if def.case(name).is_some() {
            return Some(Ty::named(&def.name));
        }
        match self.find_static_member(def, name)? {
            Member::StaticVar(v) => v.ty.clone().or_else(|| {
                let owner = self.prog.types.get(&v.owner).cloned();
                let ctx = self.type_ctx(v.file, owner);
                self.type_at(v.init.as_deref()?, &ctx, depth + 1)
            }),
            Member::Computed(c) => c.ty.clone(),
            _ => None,
        }
        .map(|t| own(t, def))
    }

    /// The first answer of `f` on `def`, its superclasses, then its protocols.
    fn in_hierarchy<T>(&self, def: &Rc<TypeDef>, f: impl Fn(&TypeDef) -> Option<T>) -> Option<T> {
        if let Some(t) = f(def) {
            return Some(t);
        }
        let mut sup = def.superclass.clone();
        while let Some(s) = sup {
            let t = self.prog.types.get(&s)?;
            if let Some(found) = f(t) {
                return Some(found);
            }
            sup = t.superclass.clone();
        }
        def.conformances
            .iter()
            .filter_map(|c| self.prog.types.get(c))
            .find_map(|t| f(t))
    }

    /// How well an argument of static type `arg` fits a parameter of type `param`, on the
    /// scale of the overload scores.
    pub(crate) fn type_score(&self, param: &Ty, arg: &Ty, ctx: &Ctx) -> i32 {
        let arg = arg.unwrap_optional();
        let param = param.unwrap_optional();
        match (param, arg) {
            (Ty::Named { name: p, .. }, Ty::Named { name: a, .. }) => {
                if p == a {
                    return 3;
                }
                let text =
                    |n: &str| matches!(n, "String" | "StringProtocol" | "Substring" | "Character");
                if text(p) && text(a) {
                    return 2;
                }
                if param.is_numeric() && arg.is_numeric() {
                    return if param.is_float() == arg.is_float() {
                        // `Int32` is close to `Int`, which wins if there is one.
                        2
                    } else {
                        -5
                    };
                }
                match (self.find_user_type(p, ctx), self.find_user_type(a, ctx)) {
                    (Some(p), Some(a)) if Rc::ptr_eq(&p, &a) || a.conforms_to(&p.name) => 3,
                    (Some(p), _) if p.declared && !p.is_protocol() && !p.is_class() => -5,
                    (_, Some(a)) if a.conforms_to(p) => 3,
                    (None, None) if self.api.conforms_to(a, p) => 2,
                    (None, None) if self.is_concrete(p) && self.is_concrete(a) => -5,
                    // A system type the project extends (`UIColor`) is not a number either.
                    (None, Some(d))
                        if !d.declared
                            && self.is_concrete(p)
                            && self
                                .api
                                .get(a)
                                .is_some_and(|t| t.kind != swiftpeek_api::TypeKind::Protocol) =>
                    {
                        -5
                    }
                    _ => 0,
                }
            }
            (Ty::Array(_), Ty::Array(_)) | (Ty::Dict(..), Ty::Dict(..)) => 2,
            (Ty::Func { .. } | Ty::Array(_) | Ty::Dict(..), Ty::Named { .. }) => -5,
            _ => 0,
        }
    }

    /// `true` for a standard type that only matches itself.
    pub(crate) fn is_concrete(&self, name: &str) -> bool {
        swiftpeek_api::is_int_name(name)
            || swiftpeek_api::is_float_name(name)
            || matches!(
                name,
                "String" | "Bool" | "Date" | "UUID" | "URL" | "Data" | "Decimal"
            )
            || self
                .api
                .get(name)
                .is_some_and(|t| t.kind != swiftpeek_api::TypeKind::Protocol)
    }

    /// `true` if `ty` is a struct, class or enum of the project that no literal makes.
    pub(crate) fn is_own_type(&self, ty: &Ty, ctx: &Ctx) -> bool {
        ty.unwrap_optional()
            .name()
            .and_then(|n| self.find_user_type(n, ctx))
            .is_some_and(|t| {
                t.declared
                    && !t.is_protocol()
                    && !t.inherits.iter().any(|i| i.starts_with("ExpressibleBy"))
            })
    }
}

/// `Self` in the signature of a member of `def`.
fn own(ty: Ty, def: &TypeDef) -> Ty {
    match ty {
        Ty::Named { name, args } if name == "Self" && args.is_empty() => Ty::named(&def.name),
        Ty::Optional(t) => Ty::Optional(Box::new(own(*t, def))),
        t => t,
    }
}

/// `A.B.C` written as an expression.
pub(crate) fn dotted(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Ident(n) => Some(n.clone()),
        ExprKind::Member { base, name } => Some(format!("{}.{}", dotted(base)?, name.name)),
        ExprKind::Type(t) => t.dotted_name(),
        _ => None,
    }
}

/// `true` for an argument whose value does not depend on the parameter it is passed to.
pub(crate) fn is_self_typed(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Ident(_) | ExprKind::SelfRef | ExprKind::Cast { .. } => true,
        ExprKind::Member { base, .. }
        | ExprKind::OptionalChain(base)
        | ExprKind::ForceUnwrap(base)
        | ExprKind::Subscript { base, .. } => is_self_typed(base),
        ExprKind::Call(call) => is_self_typed(&call.callee),
        ExprKind::Ternary {
            then, otherwise, ..
        } => is_self_typed(then) && is_self_typed(otherwise),
        ExprKind::Try { expr, .. } | ExprKind::Await(expr) => is_self_typed(expr),
        _ => false,
    }
}

/// `ty` with the named types `f` knows better replaced, or `None` if nothing changes.
pub(crate) fn map_named(ty: &Ty, f: &mut dyn FnMut(&str) -> Option<Ty>) -> Option<Ty> {
    /// Maps `t`, noting whether it changed.
    fn one(t: &Ty, f: &mut dyn FnMut(&str) -> Option<Ty>, changed: &mut bool) -> Ty {
        match map_named(t, f) {
            Some(t) => {
                *changed = true;
                t
            }
            None => t.clone(),
        }
    }
    let mut changed = false;
    let mapped = match ty {
        Ty::Any => return None,
        Ty::Named { name, args } => {
            let args: Vec<Ty> = args.iter().map(|a| one(a, f, &mut changed)).collect();
            match f(name) {
                Some(Ty::Named { name, args: own }) => {
                    changed = true;
                    Ty::Named {
                        name,
                        args: if args.is_empty() { own } else { args },
                    }
                }
                Some(t) => return Some(t),
                None => Ty::Named {
                    name: name.clone(),
                    args,
                },
            }
        }
        Ty::Optional(t) => Ty::Optional(Box::new(one(t, f, &mut changed))),
        Ty::Array(t) => Ty::Array(Box::new(one(t, f, &mut changed))),
        Ty::Dict(k, v) => Ty::Dict(
            Box::new(one(k, f, &mut changed)),
            Box::new(one(v, f, &mut changed)),
        ),
        Ty::Tuple(elems) => Ty::Tuple(
            elems
                .iter()
                .map(|(l, t)| (l.clone(), one(t, f, &mut changed)))
                .collect(),
        ),
        Ty::Func { params, result } => Ty::Func {
            params: params.iter().map(|t| one(t, f, &mut changed)).collect(),
            result: Box::new(one(result, f, &mut changed)),
        },
    };
    changed.then_some(mapped)
}
