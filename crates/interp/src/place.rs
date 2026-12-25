//! Places (lvalues): assignment, compound assignment, mutating calls and `inout` arguments.
//!
//! A place is a root (a variable, a global, a static, or a temporary) and a path of member /
//! subscript / unwrap steps. Mutation takes the root value out of its storage, walks the path
//! with `Rc::make_mut` (copy-on-write), applies the change and puts the value back. When the
//! path crosses a reference (a class instance or a `@State` / `@Binding` cell), the mutation
//! starts there instead, so value types above it are never copied.

use std::rc::Rc;

use swiftpeek_api::Ty;
use swiftpeek_syntax::Span;
use swiftpeek_syntax::ast::{AccessorKind, AssignOp, Expr, ExprKind};

use crate::interp::{Ctx, Flow, Interp, R};
use crate::program::{Member, TypeDef};
use crate::value::{BindingValue, PathComp, Scope, Str, TypeRef, Value};

/// Where a place starts.
#[derive(Debug, Clone)]
pub(crate) enum Root {
    /// A variable of a scope (`wrapped`: a property-wrapper local whose value is a binding).
    Var {
        scope: Rc<Scope>,
        name: Str,
        wrapped: bool,
    },
    /// A global variable.
    Global(Str),
    /// A static stored or computed property.
    Static { ty: Rc<TypeDef>, name: Str },
    /// A temporary (the result of a call): only reference-typed parts can be mutated.
    Temp(Value),
}

/// An lvalue.
#[derive(Debug, Clone)]
pub(crate) struct Place {
    pub(crate) root: Root,
    pub(crate) path: Vec<PathComp>,
}

/// A reference found along a path: mutation can start there.
enum Shortcut {
    /// A class instance at path position `.1` (the rest of the path applies to it).
    Object(Value, usize),
    /// A binding cell whose target the path from `.1` on applies to.
    Cell(Rc<BindingValue>, usize),
}

impl Interp {
    /// The place denoted by `e`, or `None` when `e` is not addressable at all.
    pub(crate) fn place_of(&mut self, e: &Expr, ctx: &Ctx) -> R<Option<Place>> {
        if crate::eval::implicit_root(e) {
            return Ok(None);
        }
        match &e.kind {
            ExprKind::Ident(name) => Ok(self.ident_place(name, ctx)),
            ExprKind::SelfRef => Ok(ctx.scope.holder("self").map(|scope| Place {
                root: Root::Var {
                    scope,
                    name: Rc::from("self"),
                    wrapped: false,
                },
                path: Vec::new(),
            })),
            ExprKind::Member { base, name } => {
                if let ExprKind::Type(_) | ExprKind::Ident(_) = &base.kind
                    && let Some(def) = self.static_base(base, ctx)
                {
                    return Ok(Some(Place {
                        root: Root::Static {
                            ty: def,
                            name: Rc::from(name.as_str()),
                        },
                        path: Vec::new(),
                    }));
                }
                let mut place = self.base_place(base, ctx)?;
                place.path.push(PathComp::Member(Rc::from(name.as_str())));
                Ok(Some(place))
            }
            ExprKind::Subscript { base, args } => {
                let mut place = self.base_place(base, ctx)?;
                let recv = self.read_place(&place, e.span, ctx)?;
                // `attributes[.font] = …` in a dictionary that is still empty.
                let declared = match (&recv, args.first().map(|a| &a.value.kind)) {
                    (Value::Dict(d), Some(ExprKind::ImplicitMember(_))) if d.entries.is_empty() => {
                        self.place_type(&place, e.span, ctx)
                    }
                    _ => None,
                };
                let index = self.subscript_args(args, &recv, declared, ctx)?;
                // `value[keyPath: \.a.b]` is the place `value.a.b`.
                match crate::member::key_path_index(&index) {
                    Some(kp) => place.path.extend(kp.comps.iter().cloned()),
                    None => place.path.push(PathComp::Index(index)),
                }
                Ok(Some(place))
            }
            ExprKind::OptionalChain(base) => {
                let mut place = self.base_place(base, ctx)?;
                place.path.push(PathComp::Unwrap { forced: false });
                Ok(Some(place))
            }
            ExprKind::ForceUnwrap(base) => {
                let mut place = self.base_place(base, ctx)?;
                place.path.push(PathComp::Unwrap { forced: true });
                Ok(Some(place))
            }
            ExprKind::InOut(inner) => self.place_of(inner, ctx),
            _ => Ok(None),
        }
    }

    fn base_place(&mut self, base: &Expr, ctx: &Ctx) -> R<Place> {
        match self.place_of(base, ctx)? {
            Some(p) => Ok(p),
            None => {
                let v = self.eval_link(base, ctx, None)?;
                Ok(Place {
                    root: Root::Temp(v),
                    path: Vec::new(),
                })
            }
        }
    }

    /// `Type.member` where `Type` names a project type.
    fn static_base(&self, base: &Expr, ctx: &Ctx) -> Option<Rc<TypeDef>> {
        let name = match &base.kind {
            ExprKind::Ident(n) => {
                if ctx.scope.lookup(n).is_some() {
                    return None;
                }
                n.clone()
            }
            ExprKind::Type(t) => t.dotted_name()?,
            _ => return None,
        };
        if name == "Self" {
            return self.find_user_type("Self", ctx);
        }
        let selfv = ctx.scope.lookup("self").map(|(v, _)| v);
        if let Some(s) = &selfv
            && !matches!(s, Value::Type(_))
            && self.has_instance_member(s, &name)
        {
            return None;
        }
        self.find_user_type(&name, ctx)
    }

    /// The variable `name` (local, `self` member, static, global); `None` for anything else
    /// (types, functions), which is then evaluated as a temporary.
    /// `true` if `name` is a static member, a case or a nested type of `def`.
    fn has_static(&self, def: &Rc<TypeDef>, name: &str) -> bool {
        def.case(name).is_some()
            || name == "allCases"
            || self.find_static_member(def, name).is_some()
            || self.find_static_method(def, name).is_some()
            || self
                .prog
                .types
                .contains_key(format!("{}.{name}", def.name).as_str())
    }

    fn ident_place(&mut self, name: &str, ctx: &Ctx) -> Option<Place> {
        if let Some(scope) = ctx.scope.holder(name) {
            let wrapped = scope.lookup(name).is_some_and(|(_, w)| w);
            return Some(Place {
                root: Root::Var {
                    scope,
                    name: Rc::from(name),
                    wrapped,
                },
                path: Vec::new(),
            });
        }
        if let Some(scope) = ctx.scope.holder("self") {
            let selfv = scope.lookup("self").map(|(v, _)| v);
            match &selfv {
                // Another name (`Notification` in `static let a = Notification.Name("a")`)
                // is looked up further out.
                Some(Value::Type(TypeRef::User(def))) if self.has_static(def, name) => {
                    return Some(Place {
                        root: Root::Static {
                            ty: Rc::clone(def),
                            name: Rc::from(name),
                        },
                        path: Vec::new(),
                    });
                }
                Some(s) if self.has_instance_member(s, name) || name.starts_with('_') => {
                    return Some(Place {
                        root: Root::Var {
                            scope,
                            name: Rc::from("self"),
                            wrapped: false,
                        },
                        path: vec![PathComp::Member(Rc::from(name))],
                    });
                }
                _ => {}
            }
        }
        let mut scope_ty = ctx.ty.clone();
        while let Some(t) = scope_ty {
            if t.statics.contains_key(name) {
                return Some(Place {
                    root: Root::Static {
                        ty: t,
                        name: Rc::from(name),
                    },
                    path: Vec::new(),
                });
            }
            scope_ty = t
                .parent
                .as_ref()
                .and_then(|p| self.prog.types.get(p).cloned());
        }
        if let Some(key) = self.prog.var_key(name, ctx.file) {
            return Some(Place {
                root: Root::Global(key),
                path: Vec::new(),
            });
        }
        None
    }

    /// The current value of the root (bindings of wrapped variables dereferenced).
    fn root_value(&mut self, root: &Root, span: Span, ctx: &Ctx) -> R<Value> {
        match root {
            Root::Var {
                scope,
                name,
                wrapped,
            } => {
                let v = scope.lookup(name).map_or(Value::Void, |(v, _)| v);
                if *wrapped {
                    self.binding_get(&v, ctx.file, span)
                } else {
                    Ok(v)
                }
            }
            Root::Global(name) => self.read_global(name, span, ctx),
            Root::Static { ty, name } => {
                if let Some(v) = self.user_static(ty, name, span, ctx)? {
                    return Ok(v);
                }
                // Synthesized statics (`allCases`) and nested types.
                let t = TypeRef::User(Rc::clone(ty));
                Ok(self
                    .static_member(&t, name, span, ctx, None)?
                    .unwrap_or_else(|| Self::silent_opaque(ctx.file, span, "unknown static")))
            }
            Root::Temp(v) => Ok(v.clone()),
        }
    }

    /// Reads a place.
    pub(crate) fn read_place(&mut self, place: &Place, span: Span, ctx: &Ctx) -> R<Value> {
        let mut v = self.root_value(&place.root, span, ctx)?;
        for step in &place.path {
            v = self.read_step(&v, step, span, ctx)?;
        }
        Ok(v)
    }

    fn read_step(&mut self, v: &Value, step: &PathComp, span: Span, ctx: &Ctx) -> R<Value> {
        match step {
            PathComp::Member(name) => self.get_member(v, name, span, ctx, None),
            PathComp::Index(index) => self.subscript_get(v, index, span, ctx),
            PathComp::Unwrap { forced } => {
                if v.is_nil() {
                    if *forced {
                        Err(self.fault(
                            ctx.file,
                            span,
                            "runtime.fault",
                            "Unexpectedly found nil while unwrapping an Optional value.",
                        ))
                    } else {
                        Err(Flow::NilChain)
                    }
                } else {
                    Ok(v.clone())
                }
            }
        }
    }

    /// Assigns `value` to a place.
    pub(crate) fn assign_place(
        &mut self,
        place: &Place,
        value: Value,
        span: Span,
        ctx: &Ctx,
    ) -> R<()> {
        let mut value = Some(value);
        self.modify_place(place, span, ctx, &mut |_, slot| {
            *slot = value.take().unwrap_or(Value::Void);
            Ok(Value::Void)
        })?;
        Ok(())
    }

    /// Applies `f` to the value stored at `place`.
    pub(crate) fn modify_place(
        &mut self,
        place: &Place,
        span: Span,
        ctx: &Ctx,
        f: &mut dyn FnMut(&mut Interp, &mut Value) -> R<Value>,
    ) -> R<Value> {
        // Start from the deepest reference on the path when there is one.
        if !place.path.is_empty()
            && let Some(shortcut) = self.find_shortcut(place, span, ctx)
        {
            return match shortcut {
                Shortcut::Object(mut obj, i) => {
                    let rest = place.path.get(i..).unwrap_or_default();
                    self.modify_at(&mut obj, rest, span, ctx, f)
                }
                Shortcut::Cell(b, i) => {
                    let rest = place.path.get(i..).unwrap_or_default();
                    self.binding_modify(&b, rest, span, ctx, f)
                }
            };
        }
        match &place.root {
            Root::Var {
                scope,
                name,
                wrapped,
            } => {
                if *wrapped {
                    let b = scope.lookup(name).map(|(v, _)| v);
                    return match b {
                        Some(Value::Binding(b)) => {
                            self.binding_modify(&b, &place.path, span, ctx, f)
                        }
                        _ => Err(self.fault(
                            ctx.file,
                            span,
                            "runtime.fault",
                            "Wrapped variable without storage.",
                        )),
                    };
                }
                let Some((mut v, _)) = scope.take_here(name) else {
                    return Err(self.fault(
                        ctx.file,
                        span,
                        "runtime.fault",
                        format!("Cannot assign to `{name}`."),
                    ));
                };
                let r = self.modify_at(&mut v, &place.path, span, ctx, f);
                scope.assign_here(name, v);
                r
            }
            Root::Global(name) => {
                let mut v = self.read_global(name, span, ctx)?;
                let computed = self.prog.vars.get(name).and_then(|g| g.computed.clone());
                if let Some(c) = computed {
                    let r = self.modify_at(&mut v, &place.path, span, ctx, f)?;
                    self.call_setter(&c, Value::Void, v, span)?;
                    return Ok(r);
                }
                // Drop the cached copy so that the value is uniquely owned while mutated.
                self.globals.remove(name);
                let r = self.modify_at(&mut v, &place.path, span, ctx, f);
                self.globals.insert(Rc::clone(name), v);
                r
            }
            Root::Static { ty, name } => self.modify_static(ty, name, &place.path, span, ctx, f),
            Root::Temp(v) => {
                let mut v = v.clone();
                self.modify_at(&mut v, &place.path, span, ctx, f)
            }
        }
    }

    fn find_shortcut(&mut self, place: &Place, span: Span, ctx: &Ctx) -> Option<Shortcut> {
        let mut cur = match &place.root {
            Root::Var {
                scope,
                name,
                wrapped,
            } => {
                let v = scope.lookup(name)?.0;
                if *wrapped {
                    return match v {
                        Value::Binding(b) => Some(Shortcut::Cell(b, 0)),
                        _ => None,
                    };
                }
                v
            }
            Root::Temp(v) => v.clone(),
            Root::Global(name) => self.globals.get(name)?.clone(),
            Root::Static { ty, name } => self
                .statics
                .get(&(Rc::clone(&ty.name), Rc::clone(name)))?
                .clone(),
        };
        let mut found = None;
        for (i, step) in place.path.iter().enumerate() {
            match &cur {
                Value::Object(_) => found = Some(Shortcut::Object(cur.clone(), i)),
                Value::Binding(b) => found = Some(Shortcut::Cell(Rc::clone(b), i)),
                _ => {}
            }
            let next = match (step, &cur) {
                (PathComp::Member(name), Value::Struct(s)) => {
                    let (field, raw) = field_of(&s.ty, name);
                    let idx = field?;
                    let prop = s.ty.stored.get(idx)?;
                    if !raw && prop.wrapper == Some(crate::program::Wrapper::Custom) {
                        break;
                    }
                    if prop.lazy {
                        break;
                    }
                    let v = s.fields.get(idx)?.clone();
                    if !raw
                        && prop.wrapper.is_some_and(crate::program::Wrapper::is_cell)
                        && let Value::Binding(b) = &v
                    {
                        found = Some(Shortcut::Cell(Rc::clone(b), i + 1));
                        // Values behind the cell are reached through the binding.
                        match self.binding_get(&v, ctx.file, span) {
                            Ok(inner) => inner,
                            Err(_) => break,
                        }
                    } else {
                        v
                    }
                }
                (PathComp::Member(name), Value::Object(o)) => {
                    let (field, raw) = field_of(&o.ty, name);
                    let idx = field?;
                    let prop = o.ty.stored.get(idx)?;
                    if !raw && prop.wrapper == Some(crate::program::Wrapper::Custom) {
                        break;
                    }
                    if prop.lazy && self.lazy_value(&cur, idx, span).is_err() {
                        break;
                    }
                    let v = o.fields.try_borrow().ok()?.get(idx)?.clone();
                    if !raw
                        && prop.wrapper.is_some_and(crate::program::Wrapper::is_cell)
                        && let Value::Binding(b) = &v
                    {
                        found = Some(Shortcut::Cell(Rc::clone(b), i + 1));
                        match self.binding_get(&v, ctx.file, span) {
                            Ok(inner) => inner,
                            Err(_) => break,
                        }
                    } else {
                        v
                    }
                }
                (PathComp::Member(name), Value::Tuple(t)) => t.element(name)?.clone(),
                (PathComp::Index(Value::Int(i)), Value::Array(a)) => {
                    a.get(usize::try_from(*i).ok()?)?.clone()
                }
                (PathComp::Index(k), Value::Dict(d)) => match d.get(k) {
                    Some(v) => v.clone(),
                    None => break,
                },
                (PathComp::Unwrap { .. }, v) if !v.is_nil() => v.clone(),
                _ => break,
            };
            cur = next;
        }
        // A reference as the very last value is not a shortcut: the place itself is assigned.
        match found {
            Some(Shortcut::Object(_, i)) if i >= place.path.len() => None,
            other => other,
        }
    }

    fn modify_static(
        &mut self,
        ty: &Rc<TypeDef>,
        name: &Str,
        path: &[PathComp],
        span: Span,
        ctx: &Ctx,
        f: &mut dyn FnMut(&mut Interp, &mut Value) -> R<Value>,
    ) -> R<Value> {
        let member = self.find_static_member(ty, name);
        match member {
            Some(Member::StaticVar(def)) => {
                let mut v = self
                    .user_static(ty, name, span, ctx)?
                    .unwrap_or(Value::Void);
                let key = self.static_key(&def);
                self.statics.remove(&key);
                let r = self.modify_at(&mut v, path, span, ctx, f);
                self.statics.insert(key, v);
                r
            }
            Some(Member::Computed(def)) => {
                let selfv = Value::Type(TypeRef::User(Rc::clone(ty)));
                let mut v = self.call_getter(&def, &selfv, span)?;
                let r = self.modify_at(&mut v, path, span, ctx, f)?;
                self.call_setter(&def, selfv, v, span)?;
                Ok(r)
            }
            _ => Err(self.fault(
                ctx.file,
                span,
                "runtime.fault",
                format!("Cannot assign to `{}.{name}`.", ty.name),
            )),
        }
    }

    /// Walks `path` inside `v` and applies `f` at its end.
    pub(crate) fn modify_at(
        &mut self,
        v: &mut Value,
        path: &[PathComp],
        span: Span,
        ctx: &Ctx,
        f: &mut dyn FnMut(&mut Interp, &mut Value) -> R<Value>,
    ) -> R<Value> {
        let Some((step, rest)) = path.split_first() else {
            return f(self, v);
        };
        self.tick(ctx.file, span)?;
        match step {
            PathComp::Unwrap { forced } => {
                if v.is_nil() {
                    if *forced {
                        Err(self.fault(
                            ctx.file,
                            span,
                            "runtime.fault",
                            "Unexpectedly found nil while unwrapping an Optional value.",
                        ))
                    } else {
                        Err(Flow::NilChain)
                    }
                } else if let Value::Binding(b) = v {
                    let b = Rc::clone(b);
                    self.binding_modify(&b, rest, span, ctx, f)
                } else {
                    self.modify_at(v, rest, span, ctx, f)
                }
            }
            PathComp::Member(name) => self.modify_member(v, name, rest, span, ctx, f),
            PathComp::Index(index) => self.modify_index(v, index, rest, span, ctx, f),
        }
    }

    #[allow(clippy::too_many_lines)]
    fn modify_member(
        &mut self,
        v: &mut Value,
        name: &Str,
        rest: &[PathComp],
        span: Span,
        ctx: &Ctx,
        f: &mut dyn FnMut(&mut Interp, &mut Value) -> R<Value>,
    ) -> R<Value> {
        match v {
            Value::Binding(b) => {
                let b = Rc::clone(b);
                if &**name == "wrappedValue" {
                    return self.binding_modify(&b, rest, span, ctx, f);
                }
                let mut path = vec![PathComp::Member(Rc::clone(name))];
                path.extend(rest.iter().cloned());
                self.binding_modify(&b, &path, span, ctx, f)
            }
            Value::Struct(s) => {
                let def = Rc::clone(&s.ty);
                let (field, raw) = field_of(&def, name);
                if let Some(i) = field {
                    let prop = def.stored.get(i).cloned();
                    let recv = Value::Struct(Rc::clone(s));
                    let first = self.lazy_value(&recv, i, span)?;
                    drop(recv);
                    if let (Some(x), Some(slot)) = (first, Rc::make_mut(s).fields.get_mut(i)) {
                        *slot = x;
                    }
                    if !raw
                        && prop
                            .as_ref()
                            .and_then(|p| p.wrapper)
                            .is_some_and(crate::program::Wrapper::is_cell)
                        && let Some(Value::Binding(b)) = s.fields.get(i)
                    {
                        let b = Rc::clone(b);
                        return self.binding_modify(&b, rest, span, ctx, f);
                    }
                    let old = prop
                        .as_ref()
                        .filter(|p| p.observers.is_some())
                        .and_then(|_| s.fields.get(i).cloned());
                    let st = Rc::make_mut(s);
                    let Some(slot) = st.fields.get_mut(i) else {
                        return Err(self.fault(
                            ctx.file,
                            span,
                            "runtime.fault",
                            "Corrupt struct value.",
                        ));
                    };
                    let custom = prop
                        .as_ref()
                        .filter(|p| !raw && p.wrapper == Some(crate::program::Wrapper::Custom));
                    let r = match custom {
                        Some(p) => self.modify_custom(slot, p, rest, span, ctx, f)?,
                        None => self.modify_at(slot, rest, span, ctx, f)?,
                    };
                    if let (Some(prop), Some(old)) = (prop, old) {
                        self.run_observers(v, &prop, old, ctx)?;
                    }
                    return Ok(r);
                }
                self.modify_computed(v, &def, name, rest, span, ctx, f)
            }
            Value::Object(o) => {
                let obj = Rc::clone(o);
                let (field, raw) = field_of(&obj.ty, name);
                if let Some(i) = field {
                    let prop = obj.ty.stored.get(i).cloned();
                    if !rest.is_empty() {
                        self.lazy_value(v, i, span)?;
                    }
                    let current = obj.fields.try_borrow().ok().and_then(|f| f.get(i).cloned());
                    if !raw
                        && prop
                            .as_ref()
                            .and_then(|p| p.wrapper)
                            .is_some_and(crate::program::Wrapper::is_cell)
                        && let Some(Value::Binding(b)) = &current
                    {
                        return self.binding_modify(b, rest, span, ctx, f);
                    }
                    let published = prop.as_ref().is_some_and(|p| {
                        p.wrapper == Some(crate::program::Wrapper::Published)
                            && self.is_observed(&obj, &p.name)
                    });
                    let before = current.clone().filter(|_| published);
                    let related = current.clone().filter(|_| obj.ty.is_model);
                    let old = prop.as_ref().filter(|p| p.observers.is_some()).and(current);
                    let mut slot = match obj.fields.try_borrow_mut() {
                        Ok(mut fields) => match fields.get_mut(i) {
                            Some(x) => std::mem::replace(x, Value::Void),
                            None => Value::Void,
                        },
                        Err(_) => {
                            return Err(self.fault(
                                ctx.file,
                                span,
                                "runtime.fault",
                                "Object is busy.",
                            ));
                        }
                    };
                    let custom = prop
                        .as_ref()
                        .filter(|p| !raw && p.wrapper == Some(crate::program::Wrapper::Custom));
                    let r = match custom {
                        Some(p) => self.modify_custom(&mut slot, p, rest, span, ctx, f),
                        None => self.modify_at(&mut slot, rest, span, ctx, f),
                    };
                    // The subscribers hear of the new value while the old one is still there.
                    let mut sent = Ok(());
                    if let (Some(before), Some(p)) = (before, &prop) {
                        if let Ok(mut fields) = obj.fields.try_borrow_mut()
                            && let Some(x) = fields.get_mut(i)
                        {
                            *x = before;
                        }
                        if r.is_ok() {
                            sent = self.publish(&obj, &p.name, &slot, span, ctx);
                        }
                    }
                    if let Ok(mut fields) = obj.fields.try_borrow_mut()
                        && let Some(x) = fields.get_mut(i)
                    {
                        *x = slot;
                    }
                    if let Some(old) = related {
                        self.relate(&obj, i, &old);
                    }
                    let r = r?;
                    sent?;
                    if let (Some(prop), Some(old)) = (prop, old) {
                        let mut selfv = Value::Object(Rc::clone(&obj));
                        self.run_observers(&mut selfv, &prop, old, ctx)?;
                    }
                    return Ok(r);
                }
                let def = Rc::clone(&obj.ty);
                self.modify_computed(v, &def, name, rest, span, ctx, f)
            }
            Value::Tuple(t) => {
                let t = Rc::make_mut(t);
                // `components.hour = 7`.
                if t.lacks_date_field(name) {
                    t.0.push((Some(Rc::clone(name)), Value::Nil));
                }
                match t.element_mut(name) {
                    Some(slot) => self.modify_at(slot, rest, span, ctx, f),
                    None => Err(self.fault(
                        ctx.file,
                        span,
                        "runtime.unknown-member",
                        format!("Tuple has no element `{name}`."),
                    )),
                }
            }
            Value::Enum(e) => {
                let def = Rc::clone(&e.ty);
                self.modify_computed(v, &def, name, rest, span, ctx, f)
            }
            Value::Nil => Err(self.fault(
                ctx.file,
                span,
                "runtime.fault",
                format!("Cannot assign to `{name}` of nil."),
            )),
            Value::Opaque(_) => Ok(Value::Void),
            other => {
                // `size.width += 4`, `rect.origin = .zero`: read, change, rebuild.
                if let Some(mut part) = crate::geometry::part(other, name) {
                    let r = self.modify_at(&mut part, rest, span, ctx, f)?;
                    if let Some(changed) = crate::geometry::with_part(other, name, &part) {
                        *other = changed;
                        return Ok(r);
                    }
                }
                // `calendar.timeZone = zone`: the settings of a calendar are its arguments.
                if let Value::Native(n) = &*other
                    && &*n.ty == "Calendar"
                    && crate::foundation::is_calendar_setting(name)
                {
                    let base = other.clone();
                    let mut part = self.get_member(&base, name, span, ctx, None)?;
                    let r = self.modify_at(&mut part, rest, span, ctx, f)?;
                    if let Value::Native(n) = other {
                        let n = Rc::make_mut(n);
                        n.args.retain(|(k, _)| k != name);
                        n.args.push((Rc::clone(name), part));
                    }
                    return Ok(r);
                }
                // `style.timeZone = zone` is `style = style.timeZone(zone)`.
                if let Value::Native(n) = &*other
                    && rest.is_empty()
                    && &*n.ty == "DateFormatStyle"
                    && matches!(
                        &**name,
                        "calendar" | "timeZone" | "locale" | "capitalizationContext"
                    )
                {
                    let ty = n.ty.to_string();
                    let mut part = Value::Nil;
                    let r = self.modify_at(&mut part, rest, span, ctx, f)?;
                    let args = vec![(Rc::from(""), part)];
                    *other = Value::native(&ty, name, Some(other.clone()), args);
                    return Ok(r);
                }
                // `items.first!.name = …`: an object behind a property that is only read is
                // changed itself, nothing is written back.
                if !rest.is_empty()
                    && let Ok(mut part) = {
                        let base = other.clone();
                        self.get_member(&base, name, span, ctx, None)
                    }
                    && matches!(&part, Value::Object(_))
                {
                    return self.modify_at(&mut part, rest, span, ctx, f);
                }
                // Other built-in values (`range.lowerBound`) cannot be changed in place.
                let ty = other.type_name();
                Err(self.fault(
                    ctx.file,
                    span,
                    "runtime.unsupported",
                    format!("Cannot assign to property `{name}` of {ty}."),
                ))
            }
        }
    }

    /// Modifies the `wrappedValue` of a project property wrapper; the first assignment in an
    /// initializer (`self.level = 5` without a default) creates the wrapper.
    #[allow(clippy::too_many_arguments)]
    fn modify_custom(
        &mut self,
        slot: &mut Value,
        prop: &crate::program::StoredProp,
        rest: &[PathComp],
        span: Span,
        ctx: &Ctx,
        f: &mut dyn FnMut(&mut Interp, &mut Value) -> R<Value>,
    ) -> R<Value> {
        if matches!(slot, Value::Void) {
            let mut v = Value::Void;
            let r = self.modify_at(&mut v, rest, span, ctx, f)?;
            *slot = self.custom_storage(prop, Some(v), span)?;
            return Ok(r);
        }
        if !matches!(slot, Value::Struct(_) | Value::Object(_) | Value::Enum(_)) {
            return self.modify_at(slot, rest, span, ctx, f);
        }
        self.modify_member(slot, &Rc::from("wrappedValue"), rest, span, ctx, f)
    }

    #[allow(clippy::too_many_arguments)]
    fn modify_computed(
        &mut self,
        v: &mut Value,
        def: &Rc<TypeDef>,
        name: &Str,
        rest: &[PathComp],
        span: Span,
        ctx: &Ctx,
        f: &mut dyn FnMut(&mut Interp, &mut Value) -> R<Value>,
    ) -> R<Value> {
        let members = self.find_instance(def, name);
        let computed = members.as_ref().and_then(|ms| {
            ms.iter().find_map(|m| match m {
                Member::Computed(c) => Some(Rc::clone(c)),
                _ => None,
            })
        });
        let Some(computed) = computed else {
            if self.prog.is_prelude(def.file) {
                // A property of the system that the prelude does not have yet.
                self.opaque(
                    ctx.file,
                    span,
                    "runtime.unknown-member",
                    format!(
                        "`{}` has no member `{name}` yet; setting it has no effect.",
                        def.name
                    ),
                );
                let mut ignored = Value::Void;
                return self.modify_at(&mut ignored, rest, span, ctx, f);
            }
            return Err(self.fault(
                ctx.file,
                span,
                "runtime.unknown-member",
                format!("`{}` has no assignable member `{name}`.", def.name),
            ));
        };
        let mut cur = self.call_getter(&computed, v, span)?;
        let r = self.modify_at(&mut cur, rest, span, ctx, f)?;
        // `context.name = "a"` through a get-only `var context: Context { … }`: the object
        // changed, not the property.
        let has_setter = computed
            .binding
            .accessors
            .iter()
            .any(|a| a.kind == AccessorKind::Set);
        if !rest.is_empty()
            && !has_setter
            && matches!(cur, Value::Object(_) | Value::Opaque(_) | Value::Native(_))
        {
            return Ok(r);
        }
        let selfv = std::mem::replace(v, Value::Void);
        let new_self = self.call_setter(&computed, selfv, cur, span);
        match new_self {
            Ok(s) => {
                *v = s;
                Ok(r)
            }
            Err(e) => Err(e),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn modify_index(
        &mut self,
        v: &mut Value,
        index: &Value,
        rest: &[PathComp],
        span: Span,
        ctx: &Ctx,
        f: &mut dyn FnMut(&mut Interp, &mut Value) -> R<Value>,
    ) -> R<Value> {
        match v {
            Value::Array(a) => {
                let Value::Int(i) = index else {
                    return Err(self.fault(
                        ctx.file,
                        span,
                        "runtime.unsupported",
                        "Only integer subscripts of arrays can be assigned.",
                    ));
                };
                let len = a.len();
                let Some(idx) = usize::try_from(*i).ok().filter(|i| *i < len) else {
                    return Err(self.fault(
                        ctx.file,
                        span,
                        "runtime.fault",
                        format!("Index {i} out of range (count {len})."),
                    ));
                };
                let list = Rc::make_mut(a);
                match list.get_mut(idx) {
                    Some(slot) => self.modify_at(slot, rest, span, ctx, f),
                    None => Err(self.fault(ctx.file, span, "runtime.fault", "Index out of range.")),
                }
            }
            Value::Dict(d) => {
                let (key, default) = dict_key(index);
                let dict = Rc::make_mut(d);
                let mut cur = match dict.find(&key).and_then(|i| dict.entries.get_mut(i)) {
                    Some((_, slot)) => std::mem::replace(slot, Value::Void),
                    None => default.unwrap_or(Value::Nil),
                };
                let r = self.modify_at(&mut cur, rest, span, ctx, f);
                // Re-borrow: `f` may not touch this dictionary (it is out of its storage).
                if let Value::Dict(d) = v {
                    let dict = Rc::make_mut(d);
                    if cur.is_nil() {
                        dict.remove(&key);
                    } else {
                        dict.insert(key, cur);
                    }
                }
                r
            }
            Value::Struct(_) | Value::Object(_) => {
                let def = match v {
                    Value::Struct(s) => Rc::clone(&s.ty),
                    Value::Object(o) => Rc::clone(&o.ty),
                    _ => return Ok(Value::Void),
                };
                let mut cur = self.subscript_get(v, index, span, ctx)?;
                let r = self.modify_at(&mut cur, rest, span, ctx, f)?;
                let selfv = std::mem::replace(v, Value::Void);
                let new_self = self.user_subscript_set(&def, selfv, index, cur, span, ctx);
                match new_self {
                    Ok(s) => {
                        *v = s;
                        Ok(r)
                    }
                    Err(e) => Err(e),
                }
            }
            Value::Binding(b) => {
                let b = Rc::clone(b);
                let mut path = vec![PathComp::Index(index.clone())];
                path.extend(rest.iter().cloned());
                self.binding_modify(&b, &path, span, ctx, f)
            }
            Value::Opaque(_) => Ok(Value::Void),
            other => {
                let ty = other.type_name();
                Err(self.fault(
                    ctx.file,
                    span,
                    "runtime.unsupported",
                    format!("Cannot assign through a subscript of {ty}."),
                ))
            }
        }
    }

    /// Applies `f` to the value behind a binding, then the rest of the path.
    pub(crate) fn binding_modify(
        &mut self,
        b: &Rc<BindingValue>,
        path: &[PathComp],
        span: Span,
        ctx: &Ctx,
        f: &mut dyn FnMut(&mut Interp, &mut Value) -> R<Value>,
    ) -> R<Value> {
        match &**b {
            BindingValue::Cell(cell) => {
                // Like `@State` (get, mutate, set), the stored value stays readable while it
                // is modified: a closure of the mutation (`items.removeAll { $0.id == item.id }`
                // with `item` a binding into `items`) reads the old value.
                let mut cur = match cell.try_borrow() {
                    Ok(slot) => slot.clone(),
                    Err(_) => {
                        return Err(self.fault(
                            ctx.file,
                            span,
                            "runtime.fault",
                            "State storage is busy.",
                        ));
                    }
                };
                let r = self.modify_at(&mut cur, path, span, ctx, f);
                if let Ok(mut slot) = cell.try_borrow_mut() {
                    *slot = cur;
                }
                r
            }
            BindingValue::Constant(v) => {
                let mut cur = v.clone();
                self.modify_at(&mut cur, path, span, ctx, f)
            }
            BindingValue::Custom { get, set } => {
                let mut cur = self.call_func(get, Vec::new(), span, ctx)?;
                let r = self.modify_at(&mut cur, path, span, ctx, f)?;
                self.call_func(set, vec![cur], span, ctx)?;
                Ok(r)
            }
            BindingValue::Project { base, path: prefix } => {
                let mut full = prefix.clone();
                full.extend(path.iter().cloned());
                self.binding_modify(base, &full, span, ctx, f)
            }
        }
    }

    /// The value behind a binding (`Binding.wrappedValue`).
    pub(crate) fn binding_get(
        &mut self,
        v: &Value,
        file: crate::program::FileId,
        span: Span,
    ) -> R<Value> {
        let Value::Binding(b) = v else {
            return Ok(v.clone());
        };
        match &**b {
            BindingValue::Cell(cell) => Ok(cell.try_borrow().map_or(Value::Void, |c| c.clone())),
            BindingValue::Constant(v) => Ok(v.clone()),
            BindingValue::Custom { get, .. } => {
                let ctx = self.file_ctx(file);
                let get = get.clone();
                self.call_func(&get, Vec::new(), span, &ctx)
            }
            BindingValue::Project { base, path } => {
                let ctx = self.file_ctx(file);
                let mut cur = self.binding_get(&Value::Binding(Rc::clone(base)), file, span)?;
                for step in path {
                    cur = match self.read_step(&cur, step, span, &ctx) {
                        Ok(v) => v,
                        Err(Flow::NilChain) => return Ok(Value::Nil),
                        Err(e) => return Err(e),
                    };
                }
                Ok(cur)
            }
        }
    }

    /// `target op= value` / `target = value`.
    pub(crate) fn eval_assign(
        &mut self,
        op: AssignOp,
        target: &Expr,
        value: &Expr,
        span: Span,
        ctx: &Ctx,
    ) -> R<()> {
        // `_ = expr`.
        if target.as_ident() == Some("_") {
            self.eval(value, ctx, None)?;
            return Ok(());
        }
        // `(a, b) = (b, a)`.
        if let ExprKind::Tuple(elems) = &target.kind
            && op == AssignOp::Assign
        {
            let v = self.eval(value, ctx, None)?;
            let Value::Tuple(t) = &v else {
                return Err(self.type_fault(ctx, value.span, "tuple", &v));
            };
            for (el, (_, item)) in elems.iter().zip(&t.0) {
                if el.value.as_ident() == Some("_") {
                    continue;
                }
                if let Some(place) = self.place_of(&el.value, ctx)? {
                    self.assign_place(&place, item.clone(), span, ctx)?;
                }
            }
            return Ok(());
        }
        let Some(place) = self.place_of(target, ctx)? else {
            self.eval(value, ctx, None)?;
            return Err(self.fault(
                ctx.file,
                target.span,
                "runtime.fault",
                "Cannot assign to this expression.",
            ));
        };
        let expected = match self.place_type(&place, span, ctx) {
            // `date += 60`, `date -= .random(in: 0...60)`.
            Some(t) if op != AssignOp::Assign && t.unwrap_optional().name() == Some("Date") => {
                Some(Ty::named("Double"))
            }
            // `self = .other` in an enum or a struct.
            None if matches!(target.kind, ExprKind::SelfRef) => {
                ctx.ty.as_ref().map(|t| Ty::named(&t.name))
            }
            t => t,
        };
        let rhs = self.eval(value, ctx, expected.as_ref())?;
        let rhs = match &expected {
            Some(t) => crate::ops::coerce(rhs, t),
            None => rhs,
        };
        match op.binary() {
            None => self.assign_place(&place, rhs, span, ctx),
            Some(bin) => {
                let mut rhs = Some(rhs);
                self.modify_place(&place, span, ctx, &mut |interp, slot| {
                    let old = std::mem::replace(slot, Value::Void);
                    let r = rhs.take().unwrap_or(Value::Void);
                    // `x += 1` on a Double variable.
                    let r = match (&old, r) {
                        (Value::Double(_), Value::Int(i)) => Value::Double(crate::ops::to_f64(i)),
                        (_, r) => r,
                    };
                    match interp.binary_values(&bin, old.clone(), r, span, ctx) {
                        Ok(v) => {
                            *slot = v;
                            Ok(Value::Void)
                        }
                        Err(e) => {
                            *slot = old;
                            Err(e)
                        }
                    }
                })?;
                Ok(())
            }
        }
    }

    /// The type a place holds (declared property type, else the current value's type).
    pub(crate) fn place_type(&mut self, place: &Place, span: Span, ctx: &Ctx) -> Option<Ty> {
        let declared = match (place.path.split_last(), &place.root) {
            (Some((PathComp::Member(name), init)), root) => {
                let parent = Place {
                    root: root.clone(),
                    path: init.to_vec(),
                };
                let def = match self.read_place(&parent, span, ctx) {
                    Ok(Value::Struct(s)) => Some(Rc::clone(&s.ty)),
                    Ok(Value::Object(o)) => Some(Rc::clone(&o.ty)),
                    _ => None,
                };
                def.and_then(|d| {
                    let name = name.strip_prefix('_').unwrap_or(name);
                    d.stored
                        .iter()
                        .find(|p| &*p.name == name)
                        .and_then(|p| p.ty.clone())
                        .or_else(|| {
                            self.find_instance(&d, name)?.iter().find_map(|m| match m {
                                Member::Computed(def) => def.ty.clone(),
                                _ => None,
                            })
                        })
                })
            }
            (None, Root::Static { ty, name }) => match self.find_static_member(ty, name) {
                Some(Member::StaticVar(def)) => def.ty.clone(),
                Some(Member::Computed(def)) => def.ty.clone(),
                _ => None,
            },
            (None, Root::Var { scope, name, .. }) => {
                scope.declared_type(name).map(|t| (*t).clone())
            }
            (None, Root::Global(name)) => self.prog.vars.get(name).and_then(|g| g.ty.clone()),
            _ => None,
        };
        if declared.is_some() {
            return declared;
        }
        match self.read_place(place, span, ctx) {
            Ok(v) => crate::ops::ty_of_value(&v),
            Err(_) => None,
        }
    }

    /// Runs `didSet` / `willSet` after a stored property changed.
    fn run_observers(
        &mut self,
        selfv: &mut Value,
        prop: &crate::program::StoredProp,
        old: Value,
        ctx: &Ctx,
    ) -> R<()> {
        let Some(binding) = prop.observers.clone() else {
            return Ok(());
        };
        // An initializer sets the properties of its own type without telling the observers.
        if ctx.ty.as_ref().is_some_and(|t| t.name == prop.owner)
            && ctx.scope.holder(crate::call::INITIALIZER).is_some()
        {
            return Ok(());
        }
        // A property assigned by its own observer does not run the observer again.
        let id = match selfv {
            Value::Object(o) => o.id,
            _ => 0,
        };
        let key = (Rc::clone(&prop.owner), Rc::clone(&prop.name), id);
        if !self.observing.insert(key.clone()) {
            return Ok(());
        }
        let r = self.run_observers_of(selfv, prop, &binding, old);
        self.observing.remove(&key);
        r
    }

    fn run_observers_of(
        &mut self,
        selfv: &mut Value,
        prop: &crate::program::StoredProp,
        binding: &swiftpeek_syntax::ast::VarBinding,
        old: Value,
    ) -> R<()> {
        let new = match selfv {
            Value::Struct(s) => {
                s.ty.field_index(&prop.name)
                    .and_then(|i| s.fields.get(i).cloned())
            }
            Value::Object(o) => {
                o.ty.field_index(&prop.name)
                    .and_then(|i| o.fields.try_borrow().ok().and_then(|f| f.get(i).cloned()))
            }
            _ => None,
        }
        .unwrap_or(Value::Void);
        let def = match selfv {
            Value::Struct(s) => Rc::clone(&s.ty),
            Value::Object(o) => Rc::clone(&o.ty),
            _ => return Ok(()),
        };
        for accessor in &binding.accessors {
            let (param, value) = match accessor.kind {
                AccessorKind::WillSet => ("newValue", new.clone()),
                AccessorKind::DidSet => ("oldValue", old.clone()),
                _ => continue,
            };
            let Some(body) = &accessor.body else {
                continue;
            };
            let ctx = self.type_ctx(prop.file, Some(Rc::clone(&def)));
            ctx.scope
                .define("self", std::mem::replace(selfv, Value::Void));
            let name = accessor.param.as_ref().map_or(param, |p| p.as_str());
            ctx.scope.define(name, value);
            let r = self.exec_body(&body.stmts, &ctx);
            *selfv = ctx.scope.take_here("self").map_or(Value::Void, |(v, _)| v);
            match r {
                Ok(_) | Err(Flow::Return(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}

/// The stored field named `name` (or `_name`, the raw storage): `(index, raw)`.
pub(crate) fn field_of(def: &TypeDef, name: &str) -> (Option<usize>, bool) {
    if let Some(i) = def.field_index(name) {
        return (Some(i), false);
    }
    if let Some(rest) = name.strip_prefix('_')
        && let Some(i) = def.field_index(rest)
        && def.stored.get(i).is_some_and(|p| p.wrapper.is_some())
    {
        return (Some(i), true);
    }
    (None, false)
}

/// A dictionary subscript argument: the key and the `default:` value.
pub(crate) fn dict_key(index: &Value) -> (Value, Option<Value>) {
    if let Value::Tuple(t) = index
        && let [(None, key), (Some(label), default)] = t.0.as_slice()
        && &**label == "default"
    {
        return (key.clone(), Some(default.clone()));
    }
    (index.clone(), None)
}
