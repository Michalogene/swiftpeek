//! Calls: callee resolution, overload selection by labels and argument hints, argument
//! binding with contextual types, user functions and closures, initializers (explicit,
//! memberwise, class, enum), enum case constructors, mutating methods and `inout` write-back.

use std::rc::Rc;

use swiftpeek_api::{ArgShape, ParamSpec, Ty, match_call};
use swiftpeek_syntax::Span;
use swiftpeek_syntax::ast::{self, BinaryOp, Expr, ExprKind, TypeDeclKind};

use crate::interp::{Ctx, Flow, Interp, R};
use crate::place::Place;
use crate::program::{FuncDef, InitDef, TypeDef, Wrapper};
use crate::value::{
    BindingValue, ClosureFn, EnumValue, Func, Object, Scope, Str, StructValue, TypeRef, Value,
};

/// Where an argument comes from.
#[derive(Debug)]
pub(crate) enum ArgSrc<'a> {
    /// An expression of the call site.
    Expr(&'a Expr),
    /// A trailing closure.
    Closure(&'a ast::Closure),
    /// An already evaluated value (calls made by the runtime or the standard library).
    Value(Value),
}

/// One argument of a call.
#[derive(Debug)]
pub(crate) struct CallArg<'a> {
    pub(crate) label: Option<Str>,
    pub(crate) src: ArgSrc<'a>,
    pub(crate) trailing: bool,
    pub(crate) span: Span,
}

impl CallArg<'_> {
    /// A positional, already evaluated argument.
    pub(crate) fn value(v: Value, span: Span) -> CallArg<'static> {
        CallArg {
            label: None,
            src: ArgSrc::Value(v),
            trailing: false,
            span,
        }
    }

    /// A labelled, already evaluated argument.
    pub(crate) fn labeled(label: &str, v: Value, span: Span) -> CallArg<'static> {
        CallArg {
            label: Some(Rc::from(label)),
            src: ArgSrc::Value(v),
            trailing: false,
            span,
        }
    }
}

/// Arguments bound to parameters.
#[derive(Debug, Default)]
pub(crate) struct Bound {
    /// One entry per parameter (`None`: use the default value).
    pub(crate) values: Vec<Option<Value>>,
    /// `inout` parameters and the places their final values are written back to.
    pub(crate) inouts: Vec<(usize, Place)>,
    /// Generic parameters the call site determines (`T` of `load(…) -> T` from the type the
    /// result is assigned to), as type values.
    pub(crate) generics: Vec<(Str, Value)>,
}

impl<'a> CallArg<'a> {
    /// An argument as written.
    pub(crate) fn expr(a: &'a ast::Arg) -> Self {
        CallArg {
            label: a.label.as_ref().map(|l| Rc::from(l.as_str())),
            src: ArgSrc::Expr(&a.value),
            trailing: false,
            span: a.span,
        }
    }
}

/// The arguments of a call expression.
pub(crate) fn call_args(call: &ast::Call) -> Vec<CallArg<'_>> {
    let mut out: Vec<CallArg<'_>> = call.args.iter().map(CallArg::expr).collect();
    for t in &call.trailing {
        out.push(CallArg {
            label: t.label.as_ref().map(|l| Rc::from(l.as_str())),
            src: ArgSrc::Closure(&t.closure),
            trailing: true,
            span: t.closure.span,
        });
    }
    out
}

fn shapes<'a>(args: &'a [CallArg<'_>]) -> Vec<ArgShape<'a>> {
    args.iter()
        .map(|a| ArgShape {
            label: a.label.as_deref(),
            trailing: a.trailing,
        })
        .collect()
}

/// Whether the closure written `code` names `$1` itself, not only in a closure inside
/// (`{ $0.value.sorted { $0 > $1 } }`).
fn takes_two(code: &str) -> bool {
    if !code.contains("$1") {
        return false;
    }
    // Per open brace: whether it opens a closure inside.
    let mut open: Vec<bool> = Vec::new();
    let mut from = 0;
    for (i, c) in code.char_indices() {
        match c {
            '{' => {
                let before = code.get(from..i).unwrap_or_default().trim();
                let word = before
                    .split(|c: char| !c.is_alphanumeric())
                    .next()
                    .unwrap_or_default();
                let statement = matches!(
                    word,
                    "if" | "else"
                        | "guard"
                        | "for"
                        | "while"
                        | "switch"
                        | "do"
                        | "repeat"
                        | "catch"
                );
                open.push(!open.is_empty() && !statement);
                from = i + 1;
            }
            '}' => {
                open.pop();
                from = i + 1;
            }
            '\n' | ';' => from = i + 1,
            '$' if !open.contains(&true) && code.get(i..).is_some_and(|s| s.starts_with("$1")) => {
                return true;
            }
            _ => {}
        }
    }
    false
}

/// `true` for an operator name (`==`, `<`, `+`).
fn is_operator_name(name: &str) -> bool {
    !name.is_empty() && !name.chars().any(|c| c.is_alphanumeric() || c == '_')
}

/// The type of the mark a `lazy var` holds until its first access.
const LAZY: &str = "_Lazy";

/// `$name` or `model.$name`: a value made for the property, not a variable (`assign(to: &$x)`).
fn is_projection(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Ident(n) => {
            n.starts_with('$') && !n[1..].starts_with(|c: char| c.is_ascii_digit())
        }
        ExprKind::Member { name, .. } => name.as_str().starts_with('$'),
        _ => false,
    }
}

impl Interp {
    /// Evaluates a call expression.
    pub(crate) fn eval_call(
        &mut self,
        call: &ast::Call,
        span: Span,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        let args = call_args(call);
        let callee = &call.callee;
        match &callee.kind {
            ExprKind::Ident(name) => self.call_ident(name, callee.span, args, span, ctx, exp),
            ExprKind::Member { base, name } => match (&base.kind, name.as_str()) {
                (ExprKind::Super, member) => self.call_super(member, args, span, ctx),
                (ExprKind::SelfRef, "init") => self.delegate_init(args, span, ctx),
                (_, "init") => {
                    let t = self.eval_link(base, ctx, None)?;
                    self.call_value(&t, args, span, ctx, exp)
                }
                _ => self.call_member(base, name.as_str(), args, span, ctx, exp),
            },
            // `[String: Item.ID]()`, `[Item.ID]()` with qualified names parse as literals.
            ExprKind::Array(items)
                if args.iter().all(|a| a.label.is_some())
                    && matches!(items.as_slice(), [t] if self.names_type(t, ctx)) =>
            {
                self.construct_collection("Array", args, span, ctx)
            }
            ExprKind::Dict(pairs)
                if matches!(pairs.as_slice(), [(k, v)]
                    if self.names_type(k, ctx) && self.names_type(v, ctx)) =>
            {
                self.construct_collection("Dictionary", args, span, ctx)
            }
            ExprKind::ImplicitMember(name) => {
                if name.as_str() == "init" {
                    let Some(ty) = exp else {
                        return Ok(self.opaque(
                            ctx.file,
                            span,
                            "runtime.unknown-member",
                            "Cannot resolve `.init` without a contextual type.".into(),
                        ));
                    };
                    let t = self.type_value(ty.unwrap_optional(), ctx);
                    // `_model = .init(wrappedValue: Model())`: the storage of a property
                    // wrapper holds the wrapped value.
                    if let [only] = args.as_slice()
                        && matches!(only.label.as_deref(), Some("wrappedValue" | "initialValue"))
                        && !self.has_labelled_init(&t, only.label.as_deref())
                    {
                        let mut args = args;
                        return match args.pop().map(|a| a.src) {
                            Some(ArgSrc::Expr(e)) => self.eval(e, ctx, Some(ty)),
                            Some(ArgSrc::Value(v)) => Ok(v),
                            Some(ArgSrc::Closure(c)) => Ok(self.eval_closure(c, ctx, false)),
                            None => Ok(Value::Void),
                        };
                    }
                    return self.call_value(&t, args, span, ctx, exp);
                }
                self.calling = true;
                let f = self.eval_implicit(name.as_str(), callee.span, ctx, exp);
                self.calling = false;
                let f = f?;
                // `.rect(cornerRadius: 8)` where `Shape`: the static property `rect` was
                // found first and its value is a `Rectangle`, which has no such method; the
                // method belongs to the protocol.
                if let Value::Native(n) = &f
                    && n.recv.is_none()
                    && n.args.is_empty()
                    && !args.is_empty()
                    && self.api.static_methods(&n.ty, &n.member).is_empty()
                    && let Some(Ty::Named { name: tn, .. }) = exp.map(Ty::unwrap_optional)
                    && let Some(owner) = self
                        .api
                        .resolve_name(crate::eval::strip_module(tn), None)
                        .and_then(|t| self.api.static_method_owner(t, name.as_str()))
                        .map(Rc::<str>::from)
                {
                    return self.native_call(&owner, name.as_str(), None, args, span, ctx, exp);
                }
                self.call_value(&f, args, span, ctx, exp)
            }
            ExprKind::Type(ty) => {
                let t = self.type_value(&Ty::from_ast(ty), ctx);
                // `[String]()`, `[Int: String]()`.
                match &ty.kind {
                    ast::TypeKind::Array(_) => {
                        return self.construct_collection("Array", args, span, ctx);
                    }
                    ast::TypeKind::Dictionary { .. } => {
                        return self.construct_collection("Dictionary", args, span, ctx);
                    }
                    _ => {}
                }
                // `Publishers.Merge<A, B>(a, b)`: a generic type made by a static function.
                if let Value::Type(TypeRef::Named(name)) = &t
                    && let Some((owner, member)) = name.rsplit_once('.')
                    && let Some(def) = self.find_user_type(owner, ctx)
                    && def.statics.contains_key(member)
                    && let Some(f) =
                        self.static_member(&TypeRef::User(def), member, span, ctx, None)?
                {
                    return self.call_value(&f, args, span, ctx, exp);
                }
                self.call_value(&t, args, span, ctx, exp)
            }
            _ => {
                let f = self.eval_link(callee, ctx, None)?;
                // `let color: Color = { switch kind { case .hot: return .red … } }()`.
                if let ExprKind::Closure(_) = &callee.kind
                    && let Value::Func(func) = &f
                    && let Func::Closure(c) = &**func
                {
                    return self.call_closure_places(c, args, span, ctx, exp);
                }
                self.call_value(&f, args, span, ctx, exp)
            }
        }
    }

    /// `true` if type `t` has an initializer whose first label is `label`.
    fn has_labelled_init(&self, t: &Value, label: Option<&str>) -> bool {
        let Value::Type(t) = t else { return false };
        match t.base() {
            TypeRef::User(def) => def.inits.iter().any(|i| {
                i.params
                    .first()
                    .is_some_and(|p| p.label.as_deref() == label)
            }),
            TypeRef::Named(n) => self.api.inits(n).iter().any(|i| {
                i.params
                    .first()
                    .is_some_and(|p| p.label.as_deref() == label)
            }),
            TypeRef::Applied(_) => false,
        }
    }

    /// `true` if `e` is written like a type (`Item.ID`, `[Int]`): a chain of capitalized names
    /// that names no variable.
    fn names_type(&self, e: &Expr, ctx: &Ctx) -> bool {
        match &e.kind {
            ExprKind::Type(_) => true,
            ExprKind::Array(items) => matches!(items.as_slice(), [t] if self.names_type(t, ctx)),
            _ => crate::infer::dotted(e).is_some_and(|n| {
                n.rsplit('.')
                    .next()
                    .is_some_and(|l| l.starts_with(char::is_uppercase))
                    && ctx
                        .scope
                        .lookup(n.split('.').next().unwrap_or(&n))
                        .is_none_or(|(v, _)| matches!(v, Value::Type(_)))
            }),
        }
    }

    fn construct_collection(
        &mut self,
        name: &str,
        args: Vec<CallArg<'_>>,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        self.call_value(
            &Value::Type(TypeRef::Named(Rc::from(name))),
            args,
            span,
            ctx,
            None,
        )
    }

    fn call_ident(
        &mut self,
        name: &str,
        callee_span: Span,
        args: Vec<CallArg<'_>>,
        span: Span,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        if let Some((v, wrapped)) = ctx.scope.lookup(name) {
            let f = if wrapped {
                self.binding_get(&v, ctx.file, span)?
            } else {
                v
            };
            return self.call_value(&f, args, span, ctx, exp);
        }
        if let Some(scope) = ctx.scope.holder("self")
            && let Some((selfv, _)) = scope.lookup("self")
        {
            match &selfv {
                Value::Type(t) => {
                    let t = t.clone();
                    self.calling = true;
                    let f = self.static_member(&t, name, callee_span, ctx, exp);
                    self.calling = false;
                    if let Some(f) = f? {
                        return self.call_value(&f, args, span, ctx, exp);
                    }
                }
                _ if self.has_instance_member(&selfv, name) => {
                    let place = Place {
                        root: crate::place::Root::Var {
                            scope,
                            name: Rc::from("self"),
                            wrapped: false,
                        },
                        path: Vec::new(),
                    };
                    return self.call_on(Some(place), selfv, name, args, span, ctx, exp);
                }
                _ => {}
            }
        }
        let f = self.lookup_ident(name, callee_span, ctx, None)?;
        self.call_value(&f, args, span, ctx, exp)
    }

    fn call_member(
        &mut self,
        base: &Expr,
        name: &str,
        args: Vec<CallArg<'_>>,
        span: Span,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        if let Some(f) = self.module_member(base, name, span, ctx)? {
            return self.call_value(&f, args, span, ctx, exp);
        }
        let place = self.place_of(base, ctx)?;
        // `(0..<9).map { .init($0) }.sorted { … }` has the type of what it sorts.
        let same_type = matches!(name, "sorted" | "filter" | "reversed" | "shuffled")
            && matches!(base.kind, ExprKind::Call(_));
        let base_exp = if same_type || crate::eval::implicit_root(base) {
            exp
        } else {
            None
        };
        let recv = match &place {
            Some(p) => self.read_place(p, span, ctx)?,
            None => self.eval_link(base, ctx, base_exp)?,
        };
        // `provider().map { … }` on an optional result (a place knows its own type).
        if place.is_none()
            && matches!(name, "map" | "flatMap")
            && matches!(
                recv,
                Value::Str(_)
                    | Value::Array(_)
                    | Value::Set(_)
                    | Value::Dict(_)
                    | Value::Range(_)
                    | Value::Data(_)
            )
            && matches!(self.static_type(base, ctx), Some(Ty::Optional(_)))
        {
            return self.optional_map(recv, args, span, ctx);
        }
        if matches!(name, "map" | "flatMap")
            && matches!(
                recv,
                Value::Str(_) | Value::Array(_) | Value::Set(_) | Value::Dict(_) | Value::Data(_)
            )
            && self.is_end_of_collection(base, place.as_ref(), span, ctx)?
        {
            return self.optional_map(recv, args, span, ctx);
        }
        // Statics through `Type.member(…)` have no place to mutate.
        let place = if matches!(recv, Value::Type(_)) {
            None
        } else {
            place
        };
        self.call_on(place, recv, name, args, span, ctx, exp)
    }

    /// `true` for a function type or an alias of one (`typealias Row = () -> Text`).
    fn is_function_type(&self, ty: &Ty, ctx: &Ctx) -> bool {
        match ty.unwrap_optional() {
            Ty::Func { .. } => true,
            Ty::Named { name, .. } => (self.prog.alias_in(name, ctx.file))
                .is_some_and(|t| matches!(t.unwrap_optional(), Ty::Func { .. })),
            _ => false,
        }
    }

    /// `let items: [Item] = rows.map { .init(name: $0) }`: the closure makes `Item`s.
    fn closure_result(
        &mut self,
        name: &str,
        args: &mut [CallArg<'_>],
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) {
        let Some(Ty::Array(element)) = exp.map(Ty::unwrap_optional) else {
            return;
        };
        let result = match name {
            "map" | "compactMap" => (**element).clone(),
            "flatMap" => Ty::Array(element.clone()),
            _ => return,
        };
        let [only] = args else { return };
        let c = match only.src {
            ArgSrc::Closure(c) => c,
            ArgSrc::Expr(Expr {
                kind: ExprKind::Closure(c),
                ..
            }) => c,
            _ => return,
        };
        let f = self.eval_closure(c, ctx, false);
        if let Value::Func(f) = &f
            && let Func::Closure(f) = &**f
        {
            let f = ClosureFn {
                result: Some(Rc::new(result)),
                code: Rc::clone(&f.code),
                env: Rc::clone(&f.env),
                file: f.file,
                builder: f.builder,
                self_ty: f.self_ty.clone(),
            };
            only.src = ArgSrc::Value(Value::Func(Rc::new(Func::Closure(f))));
        }
    }

    /// Calls the member `name` of `recv`, mutating it at `place` when the method is mutating.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn call_on(
        &mut self,
        place: Option<Place>,
        recv: Value,
        name: &str,
        args: Vec<CallArg<'_>>,
        span: Span,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        if recv.is_opaque() {
            // A view modifier applied to something unsupported (`Map { … }.frame(height: 220)`)
            // is kept: the placeholder gets the size, shape and decorations of the real view.
            if !self.api.methods("View", name).is_empty() {
                return self.native_call("View", name, Some(recv), args, span, ctx, exp);
            }
            return Ok(recv);
        }
        if let Value::Type(t) = &recv {
            return self.call_static(t, name, args, span, ctx, exp);
        }
        // `Countdown(from: 3).map { … }`: a sequence of the project has the methods of any
        // sequence.
        if matches!(&recv, Value::Struct(_) | Value::Object(_))
            && !matches!(name, "next" | "makeIterator")
            && crate::stdlib::is_sequence_method(name)
            && !self.has_member(&recv, name)
            && self.conforms_to(&recv, "Sequence")
        {
            let items = Value::array(self.iterated(&recv, span, ctx)?);
            return self.call_on(None, items, name, args, span, ctx, exp);
        }
        if matches!(name, "map" | "flatMap")
            && self.is_optional_map(place.as_ref(), &recv, name, span, ctx)
        {
            return self.optional_map(recv, args, span, ctx);
        }
        if recv.is_nil() && self.extension_members(&recv, name).is_none() {
            return Err(self.fault(
                ctx.file,
                span,
                "runtime.fault",
                format!("Unexpectedly found nil while calling `{name}`."),
            ));
        }
        let mut args = args;
        self.closure_result(name, &mut args, ctx, exp);
        self.coding_key_args(&recv, &mut args, ctx)?;
        let mut callee = self.method_of(&recv, name, span, ctx)?;
        if let Some(system) = self.system_version(&callee, &args) {
            callee = system;
        }
        if let Value::Func(f) = &callee {
            match &**f {
                Func::User {
                    defs,
                    recv: Some(bound_self),
                    env,
                } => {
                    let defs = Rc::clone(defs);
                    self.args_of_a_value(&defs, &mut args, ctx)?;
                    let own = crate::ops::ty_of_value(&recv);
                    let (def, bound) =
                        self.prepare_user(&defs, args, own.as_ref(), span, ctx, exp)?;
                    if def.is_mutating
                        && !matches!(recv, Value::Object(_))
                        && let Some(place) = place
                    {
                        let mut bound = Some(bound);
                        return self.modify_place(&place, span, ctx, &mut |interp, slot| {
                            let selfv = std::mem::replace(slot, Value::Void);
                            let (r, scope) = interp.invoke_user(
                                &def,
                                Some(selfv),
                                None,
                                bound.take().unwrap_or_default(),
                                span,
                                ctx,
                            );
                            *slot = scope.take_here("self").map_or(Value::Void, |(v, _)| v);
                            r
                        });
                    }
                    let (r, _) = self.invoke_user(
                        &def,
                        Some(bound_self.clone()),
                        env.clone(),
                        bound,
                        span,
                        ctx,
                    );
                    return r;
                }
                Func::Builtin { name: b, .. } if crate::stdlib::is_mutating(b) => {
                    let b = Rc::clone(b);
                    let element = self.element_type(place.as_ref(), &recv, span, ctx);
                    let generator = self.generator_cell(name, &mut args, ctx)?;
                    let values = self.eval_builtin_args(args, &recv, name, element, ctx)?;
                    let r = match place {
                        Some(p) => {
                            let mut values = Some(values);
                            self.modify_place(&p, span, ctx, &mut |interp, slot| {
                                crate::stdlib::call_mut(
                                    interp,
                                    &b,
                                    slot,
                                    values.take().unwrap_or_default(),
                                    span,
                                    ctx,
                                )
                            })
                        }
                        None => {
                            let mut tmp = recv.clone();
                            crate::stdlib::call_mut(self, &b, &mut tmp, values, span, ctx)
                        }
                    };
                    self.write_generator(generator, span, ctx)?;
                    return r;
                }
                _ => {}
            }
        }
        self.call_value(&callee, args, span, ctx, exp)
    }

    /// Whether `recv.map` / `recv.flatMap` is `Optional.map` (optionals are flattened,
    /// ADR-0007): the receiver is `nil`, is not a collection and has no such method, or is a
    /// collection stored in a place declared optional (`let s: String?`).
    fn is_optional_map(
        &mut self,
        place: Option<&Place>,
        recv: &Value,
        name: &str,
        span: Span,
        ctx: &Ctx,
    ) -> bool {
        match recv {
            Value::Nil => true,
            Value::Str(_)
            | Value::Array(_)
            | Value::Set(_)
            | Value::Dict(_)
            | Value::Range(_)
            | Value::Data(_) => place
                .and_then(|p| self.place_type(p, span, ctx))
                .is_some_and(|t| matches!(t, Ty::Optional(_))),
            Value::Struct(s) => self.find_instance(&s.ty, name).is_none(),
            Value::Object(o) => self.find_instance(&o.ty, name).is_none(),
            Value::Enum(e) => self.find_instance(&e.ty, name).is_none(),
            Value::Int(_)
            | Value::Double(_)
            | Value::Bool(_)
            | Value::Date(_)
            | Value::Uuid(_)
            | Value::Decimal(_)
            | Value::Tuple(_) => true,
            // `url.flatMap { … }`: a system value without such a method of its own.
            Value::Native(n) => self.api.methods(&n.ty, name).is_empty(),
            _ => false,
        }
    }

    /// `word.first`, `rows.last`, `rows.first(where:)`…: an optional element of a collection,
    /// whose own type may be a collection too (`word.first.map(String.init)`).
    fn is_end_of_collection(
        &mut self,
        base: &Expr,
        place: Option<&Place>,
        span: Span,
        ctx: &Ctx,
    ) -> R<bool> {
        let (member, called) = match &base.kind {
            ExprKind::Call(call) => (&call.callee.kind, true),
            kind => (kind, false),
        };
        let ExprKind::Member { base: owner, name } = member else {
            return Ok(false);
        };
        let optional = match name.name.as_str() {
            "first" | "last" => true,
            "min" | "max" | "randomElement" | "popLast" | "popFirst" => called,
            _ => false,
        };
        if !optional {
            return Ok(false);
        }
        let owner = match place {
            // Evaluating `rows.popLast()` twice would remove two rows.
            _ if called => return Ok(true),
            Some(p) if !p.path.is_empty() => {
                let mut p = p.clone();
                p.path.pop();
                self.read_place(&p, span, ctx)?
            }
            _ => self.eval_link(owner, ctx, None)?,
        };
        Ok(matches!(
            owner,
            Value::Str(_) | Value::Array(_) | Value::Set(_) | Value::Range(_)
        ))
    }

    /// `Optional.map` / `Optional.flatMap`: `nil` stays `nil`, else the transform's result.
    fn optional_map(
        &mut self,
        recv: Value,
        args: Vec<CallArg<'_>>,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let values = self.eval_plain_args(args, ctx)?;
        if recv.is_nil() {
            return Ok(Value::Nil);
        }
        match values.into_iter().next() {
            Some(f) => self.call_func(&f, vec![recv], span, ctx),
            None => Ok(recv),
        }
    }

    /// `Type.name(…)`.
    fn call_static(
        &mut self,
        t: &TypeRef,
        name: &str,
        args: Vec<CallArg<'_>>,
        span: Span,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        if name == "init" {
            return self.construct(t, args, span, ctx, exp);
        }
        self.calling = true;
        let f = self.static_member(t, name, span, ctx, exp);
        self.calling = false;
        match f? {
            Some(f) => self.call_value(&f, args, span, ctx, exp),
            None => Ok(self.opaque(
                ctx.file,
                span,
                "runtime.unknown-member",
                format!(
                    "Type `{}` has no member `{name}`; it renders as a placeholder.",
                    t.name()
                ),
            )),
        }
    }

    /// Calls a callable value.
    pub(crate) fn call_value(
        &mut self,
        f: &Value,
        args: Vec<CallArg<'_>>,
        span: Span,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        match f {
            Value::Func(func) => match &**func {
                Func::Closure(c) => self.call_closure_places(c, args, span, ctx, None),
                Func::User { defs, recv, env } => {
                    if let Some(system) = self.system_version(f, &args) {
                        return self.call_value(&system, args, span, ctx, exp);
                    }
                    let defs = Rc::clone(defs);
                    let mut args = args;
                    self.args_of_a_value(&defs, &mut args, ctx)?;
                    let (def, bound) = self.prepare_user(&defs, args, None, span, ctx, exp)?;
                    let (r, _) =
                        self.invoke_user(&def, recv.clone(), env.clone(), bound, span, ctx);
                    r
                }
                Func::Case { ty, case } => self.construct_case(ty, case, args, span, ctx),
                Func::Builtin { name, recv } => {
                    let recv_v = recv.clone().unwrap_or(Value::Void);
                    let mut args = args;
                    let generator = self.generator_cell(name, &mut args, ctx)?;
                    let values = self.eval_builtin_args(args, &recv_v, name, None, ctx)?;
                    let r = crate::stdlib::call(self, name, recv.as_ref(), values, span, ctx, exp);
                    self.write_generator(generator, span, ctx)?;
                    r
                }
                Func::Operator(op) => {
                    let mut args = args;
                    self.eval_implicit_operands(&mut args, ctx)?;
                    let values = self.eval_plain_args(args, ctx)?;
                    let mut it = values.into_iter();
                    match (it.next(), it.next()) {
                        (Some(a), Some(b)) => match op.as_ref() {
                            "max" | "min" => {
                                let o = self.order(&a, &b, span, ctx)?;
                                let a_less = o == Some(std::cmp::Ordering::Less);
                                Ok(if (op.as_ref() == "max") == a_less {
                                    b
                                } else {
                                    a
                                })
                            }
                            "&&" => Ok(Value::Bool(matches!(
                                (a, b),
                                (Value::Bool(true), Value::Bool(true))
                            ))),
                            "||" => Ok(Value::Bool(
                                matches!(a, Value::Bool(true)) || matches!(b, Value::Bool(true)),
                            )),
                            _ => self.binary_values(&BinaryOp::from_spelling(op), a, b, span, ctx),
                        },
                        _ => Err(self.fault(
                            ctx.file,
                            span,
                            "runtime.type-mismatch",
                            format!("Operator `{op}` needs two operands."),
                        )),
                    }
                }
                Func::KeyPath(kp) => {
                    let values = self.eval_plain_args(args, ctx)?;
                    let v = values.into_iter().next().unwrap_or(Value::Void);
                    self.apply_keypath(&v, kp, span, ctx)
                }
                Func::Native { ty, member, recv } => {
                    let (ty, member, recv) = (Rc::clone(ty), Rc::clone(member), recv.clone());
                    self.native_call(&ty, &member, recv, args, span, ctx, exp)
                }
            },
            Value::KeyPath(kp) => {
                let values = self.eval_plain_args(args, ctx)?;
                let v = values.into_iter().next().unwrap_or(Value::Void);
                let kp = Rc::clone(kp);
                self.apply_keypath(&v, &kp, span, ctx)
            }
            Value::Type(t) => self.construct(t, args, span, ctx, exp),
            Value::Native(n)
                if matches!(
                    &*n.ty,
                    "HStackLayout" | "VStackLayout" | "ZStackLayout" | "GridLayout" | "AnyLayout"
                ) =>
            {
                // `layout { … }` of a built-in layout (`AnyLayout(HStackLayout())`).
                let ty = Rc::clone(&n.ty);
                self.native_call(&ty, "callAsFunction", Some(f.clone()), args, span, ctx, exp)
            }
            Value::Native(n)
                if n.recv.is_none()
                    && n.args.is_empty()
                    && !self.api.static_methods(&n.ty, &n.member).is_empty() =>
            {
                // `.easeInOut(duration: 0.3)`: the static property `easeInOut` was found first;
                // called, it is the static method of the same name.
                let (ty, member) = (Rc::clone(&n.ty), Rc::clone(&n.member));
                self.native_call(&ty, &member, None, args, span, ctx, exp)
            }
            Value::Native(n) => {
                // `dismiss()`, `openURL(url)`: requests the runtime handles after the action.
                let values = self.eval_plain_args(args, ctx)?;
                match &*n.ty {
                    "DismissAction" => self.requests.push(crate::host::HostRequest::Dismiss),
                    // `OpenURLAction { url in … }` handles the URL itself.
                    "OpenURLAction" if n.recv.is_none() && n.arg("handler").is_some() => {
                        if let Some(handler) = n.arg("handler").cloned() {
                            let call: Vec<CallArg<'_>> = values
                                .into_iter()
                                .take(1)
                                .map(|v| CallArg::value(v, span))
                                .collect();
                            self.call_value(&handler, call, span, ctx, None)?;
                        }
                    }
                    "OpenURLAction" => {
                        let url = values
                            .first()
                            .map(crate::describe::description)
                            .unwrap_or_default();
                        self.requests.push(crate::host::HostRequest::OpenUrl(url));
                    }
                    _ => {}
                }
                Ok(Value::Void)
            }
            Value::Opaque(_) => Ok(f.clone()),
            Value::Struct(_) | Value::Object(_) | Value::Enum(_)
                if self.has_instance_member(f, "callAsFunction") =>
            {
                self.call_on(None, f.clone(), "callAsFunction", args, span, ctx, exp)
            }
            Value::Struct(s) if s.ty.conforms_to("Layout") => {
                let layout = f.clone();
                self.layout_view(layout, args, span, ctx)
            }
            other => Err(self.fault(
                ctx.file,
                span,
                "runtime.type-mismatch",
                format!("Value of type {} is not callable.", other.type_name()),
            )),
        }
    }

    /// Calls a closure; the `&x` arguments are variables it writes to (`body(&value)`).
    fn call_closure_places(
        &mut self,
        c: &ClosureFn,
        mut args: Vec<CallArg<'_>>,
        span: Span,
        ctx: &Ctx,
        result: Option<&Ty>,
    ) -> R<Value> {
        let mut written = Vec::new();
        for (i, a) in args.iter_mut().enumerate() {
            if let Some((place, cell)) = self.inout_cell(a, ctx)? {
                written.push((i, place, cell));
            }
        }
        let values = self.eval_plain_args(args, ctx)?;
        let inout: Vec<usize> = written.iter().map(|(i, _, _)| *i).collect();
        let r = self.invoke_closure_with(c, values, &inout, span, result)?;
        for (_, place, cell) in written {
            let v = cell.borrow().clone();
            self.assign_place(&place, v, span, ctx)?;
        }
        Ok(r)
    }

    /// Replaces an `&x` argument by a cell with the value of `x`, to write back after the call.
    pub(crate) fn inout_cell(
        &mut self,
        a: &mut CallArg<'_>,
        ctx: &Ctx,
    ) -> R<Option<(Place, Rc<std::cell::RefCell<Value>>)>> {
        if let ArgSrc::Expr(e) = a.src
            && let ExprKind::InOut(inner) = &e.kind
            && let Some(place) = self.place_of(inner, ctx)?
        {
            let v = self.read_place(&place, a.span, ctx)?;
            let cell = Rc::new(std::cell::RefCell::new(v));
            let binding = BindingValue::Cell(Rc::clone(&cell));
            a.src = ArgSrc::Value(Value::Binding(Rc::new(binding)));
            return Ok(Some((place, cell)));
        }
        Ok(None)
    }

    /// A function used as a value has no labels: `let row = row(for:style:)`, then
    /// `row(event, .compact)`. The arguments of such a call are evaluated here, which lets them
    /// match the parameters by position.
    fn args_of_a_value(
        &mut self,
        defs: &[Rc<FuncDef>],
        args: &mut [CallArg<'_>],
        ctx: &Ctx,
    ) -> R<()> {
        if let [def] = defs
            && def.params.len() == args.len()
            && args.iter().all(|a| a.label.is_none())
            && def.params.iter().any(|p| p.label.is_some())
        {
            for (a, p) in args.iter_mut().zip(&def.params) {
                if let ArgSrc::Expr(e) = a.src
                    && !matches!(e.kind, ExprKind::InOut(_))
                {
                    a.src = ArgSrc::Value(self.eval(e, ctx, Some(&p.ty))?);
                }
            }
        }
        Ok(())
    }

    /// Calls a method without arguments of the value in `cell`, which it may change.
    pub(crate) fn call_mutating(
        &mut self,
        cell: &Rc<std::cell::RefCell<Value>>,
        value: Value,
        name: &str,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let scope = Scope::child(&ctx.scope);
        scope.define("$generator", value.clone());
        let place = Place {
            root: crate::place::Root::Var {
                scope: Rc::clone(&scope),
                name: Rc::from("$generator"),
                wrapped: false,
            },
            path: Vec::new(),
        };
        let r = self.call_on(
            Some(place.clone()),
            value,
            name,
            Vec::new(),
            span,
            ctx,
            None,
        );
        *cell.borrow_mut() = self.read_place(&place, span, ctx)?;
        r
    }

    /// Calls a function value with positional, evaluated arguments.
    pub(crate) fn call_func(
        &mut self,
        f: &Value,
        args: Vec<Value>,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let args = match spread(f, &args) {
            Some(parts) => parts,
            None => args,
        };
        let args = args.into_iter().map(|v| CallArg::value(v, span)).collect();
        self.call_value(f, args, span, ctx, None)
    }

    /// Evaluates an argument, which keeps its value for the rest of the call.
    pub(crate) fn eval_arg_value(&mut self, a: &mut CallArg<'_>, ctx: &Ctx) -> R<Value> {
        let v = match &a.src {
            ArgSrc::Value(v) => return Ok(v.clone()),
            ArgSrc::Closure(c) => self.eval_closure(c, ctx, false),
            ArgSrc::Expr(e) => self.eval(e, ctx, None)?,
        };
        a.src = ArgSrc::Value(v.clone());
        Ok(v)
    }

    /// `max(.zero, height)`: the operands of a generic function share their type, which the
    /// ones that say it give to `.zero`.
    fn eval_implicit_operands(&mut self, args: &mut [CallArg<'_>], ctx: &Ctx) -> R<()> {
        let implicit = |a: &CallArg<'_>| matches!(a.src, ArgSrc::Expr(e) if matches!(e.kind, ExprKind::ImplicitMember(_)));
        if !args.iter().any(implicit) {
            return Ok(());
        }
        let mut ty = None;
        for a in args.iter_mut().filter(|a| !implicit(a)) {
            let v = self.eval_arg_value(a, ctx)?;
            ty = ty.or_else(|| crate::ops::ty_of_value(&v));
        }
        for a in args.iter_mut() {
            if let ArgSrc::Expr(e) = a.src {
                a.src = ArgSrc::Value(self.eval(e, ctx, ty.as_ref())?);
            }
        }
        Ok(())
    }

    /// Evaluates arguments without parameter information (closures, builtins).
    pub(crate) fn eval_plain_args(&mut self, args: Vec<CallArg<'_>>, ctx: &Ctx) -> R<Vec<Value>> {
        let mut out = Vec::with_capacity(args.len());
        for a in args {
            out.push(match a.src {
                ArgSrc::Value(v) => v,
                ArgSrc::Closure(c) => self.eval_closure(c, ctx, false),
                ArgSrc::Expr(e) => match &e.kind {
                    ExprKind::InOut(inner) => self.eval(inner, ctx, None)?,
                    _ => self.eval(e, ctx, None)?,
                },
            });
        }
        Ok(out)
    }

    /// Evaluates the arguments of a standard-library call, with element types as hints.
    fn eval_builtin_args(
        &mut self,
        args: Vec<CallArg<'_>>,
        recv: &Value,
        method: &str,
        element: Option<Ty>,
        ctx: &Ctx,
    ) -> R<Vec<(Option<Str>, Value)>> {
        // `Double.random(in: 0...(2 * .pi))`.
        let double_range = method == "Double.random";
        let method = method.rsplit('.').next().unwrap_or(method);
        let mut args = args;
        if matches!((recv, method), (Value::Void, "min" | "max")) {
            self.eval_implicit_operands(&mut args, ctx)?;
        }
        let hint = match recv {
            _ if element.is_some() => element,
            Value::Array(a) | Value::Set(a) => a.first().and_then(crate::ops::ty_of_value),
            Value::Dict(d) => d
                .entries
                .first()
                .and_then(|(_, v)| crate::ops::ty_of_value(v)),
            Value::Double(_) => Some(Ty::named("Double")),
            _ => None,
        };
        let mut out = Vec::with_capacity(args.len());
        for (index, a) in args.into_iter().enumerate() {
            // `trimmingCharacters(in: .whitespaces)`, `components(separatedBy: .newlines)`.
            let set_hint = matches!(recv, Value::Str(_))
                && matches!(a.label.as_deref(), Some("in" | "separatedBy"))
                && matches!(&a.src, ArgSrc::Expr(e) if matches!(e.kind, ExprKind::ImplicitMember(_)));
            // `calendar.component(.day, from:)`, `dateComponents([.day], from:to:)`.
            let calendar_hint = match (recv, &a.src) {
                (Value::Native(n), ArgSrc::Expr(_)) if &*n.ty == "Calendar" => {
                    calendar_hint(method, index, a.label.as_deref())
                }
                // `prefix(_ maxLength: Int)`, `remove(at:)`, `insert(_:at:)`.
                (
                    Value::Array(_) | Value::Set(_) | Value::Str(_) | Value::Dict(_),
                    ArgSrc::Expr(_),
                ) if matches!(
                    (method, a.label.as_deref()),
                    (
                        "prefix"
                            | "suffix"
                            | "dropFirst"
                            | "dropLast"
                            | "removeFirst"
                            | "removeLast",
                        None
                    ) | (_, Some("at" | "offsetBy" | "maxLength"))
                ) =>
                {
                    Some(Ty::named("Int"))
                }
                _ => None,
            };
            let text_hint = match (recv, a.label.as_deref()) {
                (_, Some("in")) if double_range => {
                    let ty = Ty::Named {
                        name: "ClosedRange".into(),
                        args: vec![Ty::named("Double")],
                    };
                    let v = match a.src {
                        ArgSrc::Expr(e) => self.eval(e, ctx, Some(&ty))?,
                        ArgSrc::Value(v) => v,
                        ArgSrc::Closure(c) => self.eval_closure(c, ctx, false),
                    };
                    out.push((a.label, v));
                    continue;
                }
                (Value::Str(_), Some("using" | "encoding")) => Some("String.Encoding"),
                (Value::Str(_), Some("withAllowedCharacters")) => Some("CharacterSet"),
                (Value::Str(_), Some("options")) => Some("String.CompareOptions"),
                (Value::Data(_), Some("options")) if method == "write" => {
                    Some("Data.WritingOptions")
                }
                (Value::Data(_), Some("options")) => Some("Data.Base64EncodingOptions"),
                (_, None) if method == "formatted" => Some("FormatStyle"),
                (_, Some("nanoseconds")) if method == "sleep" => Some("UInt64"),
                _ => None,
            };
            let hint = if let Some(name) = text_hint {
                Some(Ty::named(name))
            } else if set_hint {
                Some(Ty::named("CharacterSet"))
            } else if calendar_hint.is_some() {
                calendar_hint
            } else {
                hint.clone()
            };
            let v = match a.src {
                ArgSrc::Value(v) => v,
                ArgSrc::Closure(c) => self.eval_closure(c, ctx, false),
                ArgSrc::Expr(e) => match &e.kind {
                    ExprKind::InOut(inner) => self.eval(inner, ctx, None)?,
                    ExprKind::Closure(c) => self.eval_closure(c, ctx, false),
                    _ => {
                        let v = self.eval(e, ctx, hint.as_ref())?;
                        match &hint {
                            Some(t) => crate::ops::coerce(v, t),
                            None => v,
                        }
                    }
                },
            };
            out.push((a.label, v));
        }
        Ok(out)
    }

    /// The system's function of the same name when a project extension of a system type
    /// declares none that takes these arguments: `.spring(response:)` next to
    /// `extension Animation { static func spring(_ duration: Double) }`.
    fn system_version(&self, f: &Value, args: &[CallArg<'_>]) -> Option<Value> {
        let Value::Func(func) = f else {
            return None;
        };
        let Func::User {
            defs,
            recv: Some(recv),
            ..
        } = &**func
        else {
            return None;
        };
        let first = defs.first()?;
        let owner = self.prog.types.get(first.owner.as_ref()?)?;
        if owner.declared {
            return None;
        }
        let sh = shapes(args);
        if defs.iter().any(|d| match_call(&d.params, &sh).is_some()) {
            return None;
        }
        match recv {
            Value::Type(t) => self.native_static(t.name(), &first.name),
            Value::Native(n) => (!self.api.methods(&n.ty, &first.name).is_empty()).then(|| {
                Value::Func(Rc::new(Func::Native {
                    ty: Rc::clone(&n.ty),
                    member: Rc::clone(&first.name),
                    recv: Some(recv.clone()),
                }))
            }),
            // A view of the project: `extension View { func padding(if: Bool) }`.
            Value::Struct(s) if s.ty.is_view => (!self.api.methods("View", &first.name).is_empty())
                .then(|| {
                    Value::Func(Rc::new(Func::Native {
                        ty: Rc::from("View"),
                        member: Rc::clone(&first.name),
                        recv: Some(recv.clone()),
                    }))
                }),
            _ => crate::stdlib::method_name(recv, &first.name).map(|m| {
                Value::Func(Rc::new(Func::Builtin {
                    name: Rc::from(m.as_str()),
                    recv: Some(recv.clone()),
                }))
            }),
        }
    }

    /// Chooses among user overloads and binds the arguments.
    pub(crate) fn prepare_user(
        &mut self,
        defs: &Rc<[Rc<FuncDef>]>,
        args: Vec<CallArg<'_>>,
        own: Option<&Ty>,
        span: Span,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<(Rc<FuncDef>, Bound)> {
        // Helpers declared by several files (`private extension View`): the caller's first.
        let mut ordered: Vec<Rc<FuncDef>> = defs.to_vec();
        if ordered.len() > 1 {
            ordered.sort_by_key(|d| d.file != ctx.file);
        }
        let defs = &ordered;
        let candidates: Vec<&[ParamSpec]> = defs.iter().map(|d| d.params.as_slice()).collect();
        let positional = defs.first().is_some_and(|d| is_operator_name(&d.name));
        match self.choose(&candidates, &args, positional, ctx) {
            Some((i, slots)) => {
                let Some(def) = defs.get(i).cloned() else {
                    return Err(self.fault(ctx.file, span, "runtime.fault", "Overload vanished."));
                };
                // `func contains(_ other: Self)`: `Self` is the receiver's type.
                let of_self = |p: &ParamSpec| p.ty.name() == Some("Self");
                let mut bound = match own {
                    Some(own) if def.params.iter().any(of_self) => {
                        let mut params = def.params.clone();
                        for p in params.iter_mut().filter(|p| of_self(p)) {
                            p.ty = own.clone();
                        }
                        self.bind_args(&params, &slots, args, ctx, false)?
                    }
                    _ => self.bind_args(&def.params, &slots, args, ctx, false)?,
                };
                if !def.generics.is_empty() {
                    let decl = &def.decl;
                    let result = decl.result.as_ref();
                    bound.generics =
                        self.infer_generics(&def.generics, &decl.params, result, &bound, exp, ctx);
                }
                Ok((def, bound))
            }
            None => {
                let name = defs
                    .first()
                    .map_or_else(String::new, |d| d.name.to_string());
                let labels: Vec<String> = args
                    .iter()
                    .map(|a| format!("{}:", a.label.as_deref().unwrap_or("_")))
                    .collect();
                Err(self.fault(
                    ctx.file,
                    span,
                    "runtime.type-mismatch",
                    format!(
                        "No overload of `{name}` takes the arguments ({}).",
                        labels.join("")
                    ),
                ))
            }
        }
    }

    /// The generic parameters of `def` known at this call: passed as a metatype
    /// (`decode(_ type: T.Type)`), the type of an argument, or the type the result must have.
    fn infer_generics(
        &self,
        generics: &[Str],
        params: &[ast::Param],
        result: Option<&ast::Type>,
        bound: &Bound,
        exp: Option<&Ty>,
        ctx: &Ctx,
    ) -> Vec<(Str, Value)> {
        let mut out = Vec::new();
        for g in generics {
            let named = |t: &ast::Type| t.dotted_name().as_deref() == Some(&**g);
            let mut found = None;
            for (p, v) in params.iter().zip(&bound.values) {
                let (Some(ty), Some(v)) = (&p.ty, v) else {
                    continue;
                };
                match (&ty.kind, v) {
                    (ast::TypeKind::Metatype { base, .. }, Value::Type(_)) if named(base) => {
                        found = Some(v.clone());
                    }
                    _ if found.is_none() && named(ty) => {
                        found = match v {
                            Value::Struct(s) => Some(TypeRef::User(Rc::clone(&s.ty))),
                            Value::Object(o) => Some(TypeRef::User(Rc::clone(&o.ty))),
                            Value::Enum(e) => Some(TypeRef::User(Rc::clone(&e.ty))),
                            _ => None,
                        }
                        .map(Value::Type);
                    }
                    _ => {}
                }
            }
            if found.is_none()
                && let (Some(result), Some(exp)) = (result, exp)
                && let Some(ty) = unify(result, exp, g)
            {
                found = Some(self.type_value(&ty, ctx));
            }
            if let Some(v) = found {
                out.push((Rc::clone(g), v));
            }
        }
        out
    }

    /// The declared element type of the collection at `place` (`items.append(.init(…))` on an
    /// empty array).
    fn element_type(
        &mut self,
        place: Option<&Place>,
        recv: &Value,
        span: Span,
        ctx: &Ctx,
    ) -> Option<Ty> {
        let empty = match recv {
            // A tuple does not know the labels of the type it is appended to.
            Value::Array(l) => matches!(l.first(), None | Some(Value::Tuple(_))),
            Value::Set(l) => l.is_empty(),
            _ => false,
        };
        if !empty {
            return None;
        }
        match self.place_type(place?, span, ctx)? {
            Ty::Array(t) => Some(*t),
            Ty::Optional(t) => match *t {
                Ty::Array(t) => Some(*t),
                _ => None,
            },
            Ty::Named { name, args } if name == "Set" => args.into_iter().next(),
            _ => None,
        }
    }

    /// Picks the best parameter list for the arguments: `(index, slots)`.
    pub(crate) fn choose(
        &mut self,
        candidates: &[&[ParamSpec]],
        args: &[CallArg<'_>],
        positional: bool,
        ctx: &Ctx,
    ) -> Option<(usize, Vec<Vec<usize>>)> {
        let sh = shapes(args);
        let several = candidates.len() > 1;
        let mut best: Option<(i32, usize, Vec<Vec<usize>>)> = None;
        for (i, params) in candidates.iter().enumerate() {
            let slots = match match_call(params, &sh) {
                Some(s) => s,
                None if positional
                    || args
                        .iter()
                        .all(|a| matches!(a.src, ArgSrc::Value(_)) && a.label.is_none()) =>
                {
                    // Runtime calls pass positional values: bind them in order.
                    if params.len() < args.len() && !params.iter().any(|p| p.variadic) {
                        continue;
                    }
                    let mut slots: Vec<Vec<usize>> = vec![Vec::new(); params.len()];
                    let mut ok = true;
                    for (ai, slot) in (0..args.len()).zip(slots.iter_mut()) {
                        slot.push(ai);
                    }
                    for (p, s) in params.iter().zip(&slots) {
                        if s.is_empty() && !p.is_optional() {
                            ok = false;
                        }
                    }
                    if !ok {
                        continue;
                    }
                    slots
                }
                None => continue,
            };
            let score = if several {
                self.score(params, &slots, args, ctx)
            } else {
                0
            };
            if best.as_ref().is_none_or(|(s, _, _)| score > *s) {
                best = Some((score, i, slots));
            }
        }
        best.map(|(_, i, s)| (i, s))
    }

    fn score(
        &mut self,
        params: &[ParamSpec],
        slots: &[Vec<usize>],
        args: &[CallArg<'_>],
        ctx: &Ctx,
    ) -> i32 {
        let mut total = 0;
        for (p, idxs) in params.iter().zip(slots) {
            for &ai in idxs {
                if let Some(a) = args.get(ai) {
                    total += self.arg_score(p, a, ctx);
                }
            }
            // Prefer overloads that use fewer defaults.
            if idxs.is_empty() {
                total -= 1;
            }
        }
        total
    }

    fn arg_score(&mut self, p: &ParamSpec, a: &CallArg<'_>, ctx: &Ctx) -> i32 {
        // `on ? 1 : 0.85` fits what both of its branches fit.
        if let ArgSrc::Expr(e) = &a.src
            && let ExprKind::Ternary {
                then, otherwise, ..
            } = &e.kind
        {
            let mut branch = |e| {
                let a = CallArg {
                    label: a.label.clone(),
                    src: ArgSrc::Expr(e),
                    trailing: false,
                    span: a.span,
                };
                self.arg_score(p, &a, ctx)
            };
            return branch(then).min(branch(otherwise));
        }
        let ty = match p.ty.unwrap_optional() {
            Ty::Func { result, .. } if p.autoclosure => result.unwrap_optional(),
            ty => ty,
        };
        let closure_params = |c: &ast::Closure| c.params.as_ref().map(Vec::len);
        // A trailing closure never stands for an untyped value when an overload declares a
        // closure (`AxisValueLabel { … }`, not `AxisValueLabel(format:)`).
        if a.trailing && matches!(ty, Ty::Any) && !p.builder {
            return -50;
        }
        match &a.src {
            ArgSrc::Closure(c) => closure_score(p, closure_params(c)),
            ArgSrc::Value(Value::Type(_)) if self.is_own_type(ty, ctx) => -5,
            ArgSrc::Value(v) => value_score(self, ty, v),
            ArgSrc::Expr(e) => match &e.kind {
                ExprKind::Closure(c) => closure_score(p, closure_params(c)),
                ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Str(_) | ExprKind::Bool(_)
                    if self.is_own_type(ty, ctx) =>
                {
                    -5
                }
                ExprKind::Int(_) => {
                    if matches!(ty, Ty::Any) {
                        0
                    } else if ty.is_numeric() {
                        3
                    } else if ty
                        .name()
                        .is_some_and(|n| matches!(n, "String" | "LocalizedStringKey" | "Bool"))
                    {
                        -10
                    } else {
                        0
                    }
                }
                ExprKind::Float(_) => {
                    if ty.is_float() {
                        3
                    } else if ty.name().is_some_and(swiftpeek_api::is_int_name) {
                        -10
                    } else {
                        0
                    }
                }
                ExprKind::Str(lit) => match ty.name() {
                    Some(
                        "String" | "LocalizedStringKey" | "StringProtocol" | "Substring"
                        | "Character",
                    ) => 3,
                    // `Text("…")` should prefer the localized-key overload over the verbatim one.
                    Some("LocalizedStringResource") => 1,
                    Some(n) if n.ends_with("Key") || n == "S" => 2,
                    Some(n)
                        if swiftpeek_api::is_int_name(n)
                            || swiftpeek_api::is_float_name(n)
                            || n == "Bool" =>
                    {
                        -10
                    }
                    Some("Date" | "Image" | "Binding" | "Color") => -10,
                    _ => {
                        let _ = lit;
                        0
                    }
                },
                ExprKind::Bool(_) => match ty.name() {
                    Some("Bool") => 3,
                    Some(n) if n == "String" || swiftpeek_api::is_int_name(n) => -10,
                    _ => 0,
                },
                ExprKind::ImplicitMember(name) => {
                    if matches!(ty, Ty::Any) || ty.is_function() {
                        return if ty.is_function() { -10 } else { 0 };
                    }
                    if self.implicit_exists(ty, name.as_str(), ctx) {
                        3
                    } else {
                        -5
                    }
                }
                // `\.name` is a key path, or a function from its root.
                ExprKind::KeyPath(_) => match ty {
                    Ty::Any => 0,
                    Ty::Func { .. } => 1,
                    _ if ty.name().is_some_and(|n| n.ends_with("KeyPath")) => 3,
                    _ => -10,
                },
                // `Item.self`: a type is no instance of a class or struct of the project.
                ExprKind::Member { name, .. }
                    if name.as_str() == "self" && self.is_own_type(ty, ctx) =>
                {
                    -5
                }
                // `.system(size: 12).bold()`, `.red.opacity(0.5)`.
                ExprKind::Call(_) | ExprKind::Member { .. } => match implicit_chain_root(e) {
                    Some(_) if matches!(ty, Ty::Any) => 0,
                    Some(name) if self.implicit_exists(ty, name, ctx) => 3,
                    Some(_) => -5,
                    None => self.static_score(ty, e, ctx),
                },
                ExprKind::Ident(name) => match ctx.scope.lookup(name) {
                    Some((v, false)) if v.is_nil() => self.static_score(ty, e, ctx),
                    Some((Value::Type(_), _)) if self.is_own_type(ty, ctx) => -5,
                    Some((v, false)) => value_score(self, ty, &v),
                    _ => {
                        // `$binding` arguments.
                        if name.starts_with('$') {
                            match ty.name() {
                                Some("Binding") => 3,
                                Some(_) => -2,
                                None => 0,
                            }
                        } else {
                            self.static_score(ty, e, ctx)
                        }
                    }
                },
                _ => self.static_score(ty, e, ctx),
            },
        }
    }

    fn static_score(&self, param: &Ty, e: &Expr, ctx: &Ctx) -> i32 {
        self.static_type(e, ctx)
            .map_or(0, |t| self.type_score(param, &t, ctx))
    }

    /// `true` if `.name` resolves against `ty` (used to choose overloads).
    fn implicit_exists(&self, ty: &Ty, name: &str, ctx: &Ctx) -> bool {
        let Some(n) = ty.name() else {
            return false;
        };
        if let Some(def) = self.find_user_type(n, ctx) {
            if def.case(name).is_some()
                || self.find_static_member(&def, name).is_some()
                || self
                    .prog
                    .types
                    .contains_key(format!("{}.{name}", def.name).as_str())
            {
                return true;
            }
            if def.declared {
                return false;
            }
        }
        if crate::stdlib::std_static_exists(n, name) {
            return true;
        }
        self.api.static_member(n, name).is_some()
    }

    /// Binds arguments to parameters, evaluating them with the parameter types as context.
    pub(crate) fn bind_args(
        &mut self,
        params: &[ParamSpec],
        slots: &[Vec<usize>],
        args: Vec<CallArg<'_>>,
        ctx: &Ctx,
        eager_builders: bool,
    ) -> R<Bound> {
        let mut args: Vec<Option<CallArg<'_>>> = args.into_iter().map(Some).collect();
        let mut bound = Bound::default();
        for (pi, (p, idxs)) in params.iter().zip(slots).enumerate() {
            if idxs.is_empty() {
                bound.values.push(None);
                continue;
            }
            if p.variadic {
                let mut items = Vec::with_capacity(idxs.len());
                for &ai in idxs {
                    if let Some(a) = args.get_mut(ai).and_then(Option::take) {
                        items.push(self.eval_arg(a, p, ctx, eager_builders)?);
                    }
                }
                bound.values.push(Some(Value::array(items)));
                continue;
            }
            let Some(a) = idxs
                .first()
                .and_then(|&ai| args.get_mut(ai))
                .and_then(Option::take)
            else {
                bound.values.push(None);
                continue;
            };
            if let ArgSrc::Expr(e) = &a.src
                && let ExprKind::InOut(inner) = &e.kind
                && !is_projection(inner)
                && let Some(place) = self.place_of(inner, ctx)?
            {
                let v = self.read_place(&place, a.span, ctx)?;
                bound.values.push(Some(v));
                bound.inouts.push((pi, place));
                continue;
            }
            bound
                .values
                .push(Some(self.eval_arg(a, p, ctx, eager_builders)?));
        }
        Ok(bound)
    }

    fn eval_arg(&mut self, a: CallArg<'_>, p: &ParamSpec, ctx: &Ctx, eager: bool) -> R<Value> {
        if p.autoclosure
            && let Ty::Func { result, .. } = p.ty.unwrap_optional()
        {
            return self.autoclosure(a, result, ctx);
        }
        match a.src {
            ArgSrc::Value(v) => Ok(v),
            ArgSrc::Closure(c) => self.closure_arg(c, p, ctx, eager),
            ArgSrc::Expr(e) => match &e.kind {
                ExprKind::Closure(c) => self.closure_arg(c, p, ctx, eager),
                ExprKind::InOut(inner) => self.eval(inner, ctx, Some(&p.ty)),
                _ => {
                    let v = self.eval(e, ctx, Some(&p.ty))?;
                    Ok(crate::ops::coerce(v, &p.ty))
                }
            },
        }
    }

    /// The closure an argument of an `@autoclosure` parameter stands for.
    fn autoclosure(&mut self, a: CallArg<'_>, result: &Ty, ctx: &Ctx) -> R<Value> {
        const VALUE: &str = "_autoclosure";
        let (body, scope, span) = match a.src {
            // `.empty` needs the type of the parameter to be found.
            ArgSrc::Expr(e) if implicit_chain_root(e).is_none() => {
                (e.clone(), Rc::clone(&ctx.scope), e.span)
            }
            src => {
                let v = match src {
                    ArgSrc::Value(v) => v,
                    ArgSrc::Closure(c) => self.eval_closure(c, ctx, false),
                    ArgSrc::Expr(e) => self.eval(e, ctx, Some(result))?,
                };
                let scope = Scope::child(&ctx.scope);
                scope.define(VALUE, crate::ops::coerce(v, result));
                let body = Expr {
                    kind: ExprKind::Ident(VALUE.to_owned()),
                    span: a.span,
                };
                (body, scope, a.span)
            }
        };
        let code = ast::Closure {
            attrs: Vec::new(),
            captures: Vec::new(),
            params: None,
            shorthand: 0,
            effects: ast::Effects::default(),
            result: None,
            body: vec![ast::Stmt {
                kind: ast::StmtKind::Expr(body),
                span,
            }],
            span,
        };
        Ok(Value::Func(Rc::new(Func::Closure(ClosureFn {
            code: Rc::new(code),
            env: scope,
            file: ctx.file,
            builder: false,
            self_ty: ctx.ty.clone(),
            result: None,
        }))))
    }

    fn closure_arg(&mut self, c: &ast::Closure, p: &ParamSpec, ctx: &Ctx, eager: bool) -> R<Value> {
        let f = self.eval_closure(c, ctx, p.builder);
        if eager && p.builder && c.params.as_ref().is_none_or(Vec::is_empty) && c.shorthand == 0 {
            // Container initializers run their content closure immediately (like SwiftUI).
            return self.call_func(&f, Vec::new(), c.span, ctx);
        }
        Ok(f)
    }

    /// Runs a user function or method. Returns the result and the call scope (for `self`
    /// and `inout` write-back by the caller).
    pub(crate) fn invoke_user(
        &mut self,
        def: &Rc<FuncDef>,
        recv: Option<Value>,
        env: Option<Rc<Scope>>,
        bound: Bound,
        span: Span,
        caller: &Ctx,
    ) -> (R<Value>, Rc<Scope>) {
        let owner = def
            .owner
            .as_ref()
            .and_then(|o| self.prog.types.get(o).cloned());
        let parent = env.unwrap_or_else(|| Rc::clone(&self.root));
        let scope = Scope::child(&parent);
        let ty = owner.or_else(|| self_type_of(&scope));
        if let Some(r) = recv {
            scope.define("self", r);
        }
        for (name, ty) in &bound.generics {
            scope.define(name, ty.clone());
        }
        let ctx = Ctx {
            scope: Rc::clone(&scope),
            file: def.file,
            ty,
            ret: def.result.clone().map(Rc::new),
        };
        if let Err(e) = self.enter_call(def.file, span) {
            return (Err(e), scope);
        }
        let r = self.run_function(def, bound.values, &ctx);
        self.leave_call();
        for (pi, place) in &bound.inouts {
            if let Some(p) = def.params.get(*pi)
                && let Some((v, _)) = scope.lookup(&p.name)
                && let Err(e) = self.assign_place(place, v, span, caller)
            {
                return (Err(e), scope);
            }
        }
        (r, scope)
    }

    fn run_function(&mut self, def: &FuncDef, values: Vec<Option<Value>>, ctx: &Ctx) -> R<Value> {
        self.bind_params(&def.params, &def.decl.params, values, ctx)?;
        let Some(body) = &def.decl.body else {
            return Ok(Value::Void);
        };
        let r = if def.builder {
            self.eval_builder(&body.stmts, ctx)
        } else {
            self.exec_body(&body.stmts, ctx)
        }?;
        Ok(match &def.result {
            Some(t) => crate::ops::coerce(r, t),
            None => r,
        })
    }

    /// Defines parameters in `ctx.scope`, evaluating default values where needed.
    fn bind_params(
        &mut self,
        specs: &[ParamSpec],
        decls: &[ast::Param],
        values: Vec<Option<Value>>,
        ctx: &Ctx,
    ) -> R<()> {
        for (i, (p, v)) in specs.iter().zip(values).enumerate() {
            let v = match v {
                Some(v) => crate::ops::coerce(v, &p.ty),
                None => match decls.get(i).and_then(|d| d.default.as_ref()) {
                    Some(d) => {
                        let v = self.eval(d, ctx, Some(&p.ty))?;
                        crate::ops::coerce(v, &p.ty)
                    }
                    None if p.variadic => Value::array(Vec::new()),
                    None => Value::Nil,
                },
            };
            if p.name != "_" {
                ctx.scope.define(&p.name, v);
            }
        }
        Ok(())
    }

    /// Runs a closure with positional arguments; the parameters `inout` are read and written
    /// through the bindings passed for them (`updating($state) { value, state, _ in state = value }`).
    pub(crate) fn invoke_closure_with(
        &mut self,
        c: &ClosureFn,
        mut args: Vec<Value>,
        inout: &[usize],
        span: Span,
        result: Option<&Ty>,
    ) -> R<Value> {
        self.enter_call(c.file, span)?;
        let scope = Scope::child(&c.env);
        let code = Rc::clone(&c.code);
        match &code.params {
            Some(params) => {
                if params.len() > 1
                    && args.len() == 1
                    && let Some(Value::Tuple(t)) = args.first()
                    && t.0.len() == params.len()
                {
                    let t = Rc::clone(t);
                    args = t.0.iter().map(|(_, v)| v.clone()).collect();
                }
                for (i, p) in params.iter().enumerate() {
                    let v = args.get(i).cloned().unwrap_or(Value::Void);
                    let v = match &p.ty {
                        Some(t) => crate::ops::coerce(v, &Ty::from_ast(t)),
                        None => v,
                    };
                    if inout.contains(&i) && matches!(v, Value::Binding(_)) {
                        if p.name.name != "_" {
                            scope.define_wrapped(p.name.as_str(), v);
                        }
                    } else if let Some(plain) = p.name.name.strip_prefix('$') {
                        // `ForEach($items) { $item in … }`: `item` reads through the binding.
                        match v {
                            Value::Binding(_) => scope.define_wrapped(plain, v),
                            other => scope.define(plain, other),
                        }
                    } else if p.name.name != "_" {
                        scope.define(p.name.as_str(), v);
                    }
                }
            }
            None => {
                if args.len() == 1
                    && let Some(Value::Tuple(t)) = args.first()
                    && t.0.len() > 1
                    && self
                        .prog
                        .file(c.file)
                        .is_some_and(|u| takes_two(u.parsed.text(code.span)))
                {
                    let t = Rc::clone(t);
                    args = t.0.iter().map(|(_, v)| v.clone()).collect();
                }
                for (i, v) in args.into_iter().enumerate() {
                    if inout.contains(&i) && matches!(v, Value::Binding(_)) {
                        scope.define_wrapped(&format!("${i}"), v);
                    } else {
                        scope.define(&format!("${i}"), v);
                    }
                }
            }
        }
        let ctx = Ctx {
            scope,
            file: c.file,
            ty: c.self_ty.clone(),
            ret: match &code.result {
                Some(t) => Some(Rc::new(Ty::from_ast(t))),
                None => c.result.clone().or_else(|| result.cloned().map(Rc::new)),
            },
        };
        let r = if c.builder {
            self.eval_builder(&code.body, &ctx)
        } else {
            self.exec_body(&code.body, &ctx)
        };
        self.leave_call();
        r
    }

    // -----------------------------------------------------------------------------------------
    // Initializers
    // -----------------------------------------------------------------------------------------

    /// `T(…)`: constructs a value of a project, standard or registry type.
    pub(crate) fn construct(
        &mut self,
        t: &TypeRef,
        args: Vec<CallArg<'_>>,
        span: Span,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        let mut args = args;
        if let Some(v) = self.synthesized_codable(t, &mut args, span, ctx)? {
            return Ok(v);
        }
        match t.base() {
            TypeRef::User(def) if def.declared => {
                let def = Rc::clone(def);
                let v = self.construct_user(&def, args, span, ctx)?;
                // `FetchDescriptor<Item>()` fetches items.
                Ok(match t.args().first() {
                    Some(ty) if self.prog.is_prelude(def.file) => self.with_type(v, ty.clone()),
                    _ => v,
                })
            }
            _ => {
                let name: Str = Rc::from(t.name());
                // Initializers declared in project extensions (`extension Color { init(hex:) }`).
                if let Some(def) = self.prog.types.get(&name).cloned()
                    && !def.inits.is_empty()
                {
                    let mut args = args;
                    if let Some((i, slots)) = self.choose_extension(&def, &mut args, ctx)?
                        && let Some(init) = def.inits.get(i).cloned()
                    {
                        let bound = self.bind_args(&init.params, &slots, args, ctx, false)?;
                        return self.run_init(&def, &init, bound, None, span);
                    }
                    return self.construct_system(&name, args, span, ctx, exp);
                }
                self.construct_system(&name, args, span, ctx, exp)
            }
        }
    }

    /// The initializer of a project extension of a system type that takes `args`. The system's
    /// own initializers are candidates too, so the argument types must fit: `Text("a")` is not
    /// `extension Text { init(_ item: InlineItem) }`.
    #[allow(clippy::type_complexity)]
    fn choose_extension(
        &mut self,
        def: &Rc<TypeDef>,
        args: &mut [CallArg<'_>],
        ctx: &Ctx,
    ) -> R<Option<(usize, Vec<Vec<usize>>)>> {
        let sh = shapes(args);
        if !def
            .inits
            .iter()
            .any(|i| match_call(&i.params, &sh).is_some())
        {
            return Ok(None);
        }
        for a in args.iter_mut() {
            if let ArgSrc::Expr(e) = a.src
                && crate::infer::is_self_typed(e)
                && self.static_type(e, ctx).is_none()
            {
                a.src = ArgSrc::Value(self.eval(e, ctx, None)?);
            }
        }
        let params: Vec<&[ParamSpec]> = def.inits.iter().map(|i| i.params.as_slice()).collect();
        let Some((i, slots)) = self.choose(&params, args, false, ctx) else {
            return Ok(None);
        };
        let system = crate::stdlib::constructs(&def.name) || !self.api.inits(&def.name).is_empty();
        let fits = def.inits.get(i).is_some_and(|init| {
            init.params.iter().zip(&slots).all(|(p, idxs)| {
                idxs.iter()
                    .all(|&ai| args.get(ai).is_none_or(|a| self.arg_score(p, a, ctx) > -5))
            })
        });
        Ok((fits || !system).then_some((i, slots)))
    }

    /// `URL(string:)` and others, from the name of the type.
    pub(crate) fn construct_named_system(
        &mut self,
        name: &str,
        args: Vec<CallArg<'_>>,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let ty = self.type_value(&Ty::named(name), ctx);
        self.call_value(&ty, args, span, ctx, None)
    }

    /// A value of a standard or registry type.
    fn construct_system(
        &mut self,
        name: &Str,
        args: Vec<CallArg<'_>>,
        span: Span,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        if crate::stdlib::constructs(name) {
            let mut args = args;
            // `columns: Array(repeating: .init(.flexible()), count: 3)`.
            if &**name == "Array"
                && let Some(Ty::Array(element)) = exp.map(Ty::unwrap_optional)
                && let Some(first) = args.first_mut()
                && first.label.as_deref() == Some("repeating")
                && let ArgSrc::Expr(e) = first.src
            {
                first.src = ArgSrc::Value(self.eval(e, ctx, Some(element))?);
            }
            return crate::stdlib::construct(self, name, args, span, ctx);
        }
        if self.api.get(name).is_none() {
            return Ok(self.unknown_symbol(name, span, ctx));
        }
        if args.last().is_some_and(|a| a.trailing)
            && !self.api.methods(name, "callAsFunction").is_empty()
        {
            // `HStackLayout(spacing: 4) { … }`: the initializer, then `callAsFunction` with
            // the trailing closure.
            let inits = self.api.inits(name).to_vec();
            let candidates: Vec<&[ParamSpec]> = inits.iter().map(|s| s.params.as_slice()).collect();
            if self.choose(&candidates, &args, false, ctx).is_none() {
                let mut args = args;
                let content = args.pop();
                let layout = self.native_call(name, "init", None, args, span, ctx, exp)?;
                return self.native_call(
                    name,
                    "callAsFunction",
                    Some(layout),
                    content.into_iter().collect(),
                    span,
                    ctx,
                    exp,
                );
            }
        }
        self.native_call(name, "init", None, args, span, ctx, exp)
    }

    /// `layout { content }` of a user `Layout`: a `_LayoutView` the runtime lays out with the
    /// layout's `sizeThatFits` / `placeSubviews`.
    fn layout_view(
        &mut self,
        layout: Value,
        args: Vec<CallArg<'_>>,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let param = ParamSpec {
            builder: true,
            ..ParamSpec::new(None, "content", Ty::named("View"))
        };
        let mut content = Value::Void;
        if let Some(a) = args.into_iter().last() {
            content = self.eval_arg(a, &param, ctx, false)?;
        }
        Ok(Value::native_at(
            "_LayoutView",
            "callAsFunction",
            Some(layout),
            vec![(Rc::from("content"), content)],
            (ctx.file, span),
        ))
    }

    pub(crate) fn construct_user(
        &mut self,
        def: &Rc<TypeDef>,
        args: Vec<CallArg<'_>>,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        if def.is_protocol() {
            return Ok(self.opaque(
                ctx.file,
                span,
                "runtime.type-mismatch",
                format!("Protocol `{}` cannot be instantiated.", def.name),
            ));
        }
        // `Options()`: the empty option set.
        let mut args = args;
        if args.is_empty() && def.conforms_to("OptionSet") && def.inits.is_empty() {
            args.push(CallArg::labeled("rawValue", Value::Int(0), span));
        }
        // Candidate initializers: explicit ones (inherited by classes that declare none),
        // then the memberwise / default initializer.
        let (inits, implicit) = self.explicit_inits(def);
        let synthesized = self.synthesized_init(def, implicit);
        let mut candidates: Vec<&[ParamSpec]> = inits.iter().map(|i| i.params.as_slice()).collect();
        if let Some(s) = &synthesized {
            candidates.push(s.as_slice());
        }
        let chosen = self.choose(&candidates, &args, false, ctx);
        if chosen.is_none() && def.conforms_to("Layout") && args.last().is_some_and(|a| a.trailing)
        {
            // `FlowLayout(spacing: 6) { … }`: the layout, then its content.
            if let Some(content) = args.pop() {
                let layout = self.construct_user(def, args, span, ctx)?;
                return self.layout_view(layout, vec![content], span, ctx);
            }
            return Ok(Value::Void);
        }
        // A model named like a system type (`struct List` of a data package): what it does not
        // take means the system's (`List { … }`).
        if chosen.is_none() {
            let plain = def.name.rsplit('.').next().unwrap_or(&def.name);
            if !self.api.inits(plain).is_empty() {
                return self.construct_system(&Rc::from(plain), args, span, ctx, None);
            }
        }
        let Some((i, slots)) = chosen else {
            let labels: Vec<String> = args
                .iter()
                .map(|a| format!("{}:", a.label.as_deref().unwrap_or("_")))
                .collect();
            return Err(self.fault(
                ctx.file,
                span,
                "runtime.type-mismatch",
                format!(
                    "No initializer of `{}` takes the arguments ({}).",
                    def.name,
                    labels.join("")
                ),
            ));
        };
        if let Some(init) = inits.get(i).cloned() {
            let bound = self.bind_args(&init.params, &slots, args, ctx, false)?;
            return self.run_init(def, &init, bound, None, span);
        }
        let params = synthesized.unwrap_or_default();
        let mut bound = self.bind_args(&params, &slots, args, ctx, false)?;
        if def.kind == TypeDeclKind::Struct {
            // `@ViewBuilder var content: Content`: the property holds what the closure builds.
            for (p, v) in params.iter().zip(&mut bound.values) {
                if p.builder
                    && let Some(f @ Value::Func(_)) = v
                    && self.is_lazy_builder(f)
                    && !self.is_function_type(&p.ty, ctx)
                {
                    *v = Some(self.call_func(f, Vec::new(), span, ctx)?);
                }
            }
        }
        if def.kind == TypeDeclKind::Enum {
            return self.enum_from_raw(def, bound.values.into_iter().next().flatten(), span);
        }
        self.memberwise(def, &params, bound, span)
    }

    /// The initializers `def` declares and inherits, and `true` if it also has the implicit
    /// `init()` of a class whose body, like those above it, declares none.
    fn explicit_inits(&self, def: &TypeDef) -> (Vec<Rc<InitDef>>, bool) {
        let mut inits: Vec<Rc<InitDef>> = def.inits.clone();
        let mut implicit = def.is_class() && !def.own_inits;
        let mut sup = def.superclass.clone().filter(|_| implicit);
        while let Some(t) = sup.and_then(|s| self.prog.types.get(&s).cloned()) {
            inits.extend(t.inits.iter().cloned());
            if t.own_inits {
                implicit = false;
                break;
            }
            sup = t.superclass.clone();
        }
        (inits, implicit)
    }

    /// The memberwise initializer of a struct, the default initializer of a class, or
    /// `init?(rawValue:)` of an enum with raw values.
    fn synthesized_init(&self, def: &TypeDef, implicit: bool) -> Option<Vec<ParamSpec>> {
        match def.kind {
            TypeDeclKind::Struct if def.memberwise => Some(
                def.stored
                    .iter()
                    .filter(|p| {
                        !(p.is_let && p.init.is_some())
                            && !p.wrapper.is_some_and(Wrapper::outside_memberwise)
                    })
                    .map(|p| {
                        let ty = match p.wrapper {
                            Some(Wrapper::Binding) => Ty::Named {
                                name: "Binding".into(),
                                args: p.ty.iter().cloned().collect(),
                            },
                            _ => p.ty.clone().unwrap_or(Ty::Any),
                        };
                        let optional = p.init.is_some()
                            || (!p.is_let && matches!(p.ty, Some(Ty::Optional(_))))
                            // `@Dependency(\.clock) var clock`: the wrapper has its value.
                            || (p.wrapper == Some(Wrapper::Custom)
                                && (p.wrapper_attr.as_ref())
                                    .and_then(|a| a.args.as_ref())
                                    .is_some_and(|a| !a.is_empty()));
                        let mut spec = ParamSpec::new(Some(&p.name), &p.name, ty);
                        if optional {
                            spec.default = Some("default".into());
                        }
                        // `@ViewBuilder var content: Content` takes `() -> Content`.
                        spec.builder = p.builder;
                        spec
                    })
                    .collect(),
            ),
            TypeDeclKind::Class | TypeDeclKind::Actor if implicit => Some(Vec::new()),
            TypeDeclKind::Enum if def.raw_type.is_some() => {
                let ty = def.raw_type.as_deref().map_or(Ty::Any, Ty::named);
                Some(vec![ParamSpec::new(Some("rawValue"), "rawValue", ty)])
            }
            _ => None,
        }
    }

    pub(crate) fn enum_from_raw(
        &mut self,
        def: &Rc<TypeDef>,
        raw: Option<Value>,
        span: Span,
    ) -> R<Value> {
        let Some(raw) = raw else {
            return Ok(Value::Nil);
        };
        for case in &def.cases {
            if case.params.is_some() {
                continue;
            }
            let v = EnumValue {
                ty: Rc::clone(def),
                case: Rc::clone(&case.name),
                payload: Vec::new(),
            };
            let rv = self.raw_value(&v, span)?;
            if crate::value::values_equal(&rv, &raw) {
                return Ok(Value::Enum(Rc::new(v)));
            }
        }
        Ok(Value::Nil)
    }

    /// A new instance with every stored property at its initial value.
    pub(crate) fn instantiate(&mut self, def: &Rc<TypeDef>, span: Span) -> R<Value> {
        let mut fields = Vec::with_capacity(def.stored.len());
        for prop in &def.stored {
            let owner = self
                .prog
                .types
                .get(&prop.owner)
                .cloned()
                .or_else(|| Some(Rc::clone(def)));
            let ctx = self.type_ctx(prop.file, owner);
            let initial = match prop.wrapper {
                Some(Wrapper::Environment) => self.environment_value(prop, &ctx),
                // Injected by the runtime from `.environmentObject(_:)` when the view is built.
                Some(Wrapper::EnvironmentObject) => match prop.ty.as_ref().and_then(Ty::name) {
                    Some(name) => crate::host::env_object_marker(name),
                    None => self.opaque(
                        prop.file,
                        prop.span,
                        "runtime.unsupported",
                        format!(
                            "`@EnvironmentObject var {}` has no declared type; it renders as a placeholder.",
                            prop.name
                        ),
                    ),
                },
                Some(Wrapper::Namespace) => Value::native("Namespace.ID", "init", None, Vec::new()),
                // The runtime runs the query when the view is built.
                Some(Wrapper::Query) => {
                    fields.push(self.custom_storage(prop, None, span)?);
                    continue;
                }
                _ if prop.lazy => Value::native(LAZY, "init", None, Vec::new()),
                _ => match &prop.init {
                    Some(e) => {
                        let v = self.eval(e, &ctx, prop.ty.as_ref())?;
                        match &prop.ty {
                            Some(t) => crate::ops::coerce(v, t),
                            None => v,
                        }
                    }
                    None if matches!(prop.ty, Some(Ty::Optional(_))) && !prop.is_let => Value::Nil,
                    None if prop.other_attrs.iter().any(|a| a.name.name == "NSManaged") => {
                        self.managed_zero(prop, &ctx)?
                    }
                    None => Value::Void,
                },
            };
            if prop.wrapper == Some(Wrapper::Custom) {
                let given = prop.init.is_some() || matches!(prop.ty, Some(Ty::Optional(_)));
                fields.push(self.custom_storage(prop, given.then_some(initial), span)?);
                continue;
            }
            fields.push(wrap_initial(prop.wrapper, initial));
        }
        if def.is_class() {
            let id = self.next_object;
            self.next_object += 1;
            Ok(Value::Object(Rc::new(Object {
                ty: Rc::clone(def),
                id,
                fields: std::cell::RefCell::new(fields),
            })))
        } else {
            Ok(Value::Struct(Rc::new(StructValue {
                ty: Rc::clone(def),
                fields,
            })))
        }
    }

    /// What an `@NSManaged` attribute nobody set reads as: the zero of its type.
    fn managed_zero(&mut self, prop: &crate::program::StoredProp, ctx: &Ctx) -> R<Value> {
        let name = prop.ty.as_ref().and_then(Ty::name).unwrap_or_default();
        let zero = match name {
            "Bool" => Value::Bool(false),
            "String" => Value::str(""),
            "Double" | "Float" | "CGFloat" | "TimeInterval" => Value::Double(0.0),
            n if n.starts_with("Int") || n.starts_with("UInt") => Value::Int(0),
            "Date" | "UUID" | "Data" | "Set" | "NSSet" | "NSOrderedSet" => {
                let t = self.type_ref(name, ctx);
                return self.construct(&t, Vec::new(), prop.span, ctx, None);
            }
            _ => Value::Nil,
        };
        Ok(zero)
    }

    /// Evaluates the initial value of the lazy property `i` of `recv` if nothing has yet; an
    /// object keeps it.
    pub(crate) fn lazy_value(&mut self, recv: &Value, i: usize, span: Span) -> R<Option<Value>> {
        let (def, field) = match recv {
            Value::Struct(s) => (&s.ty, s.fields.get(i).cloned()),
            Value::Object(o) => (
                &o.ty,
                o.fields.try_borrow().ok().and_then(|f| f.get(i).cloned()),
            ),
            _ => return Ok(None),
        };
        let Some(prop) = def.stored.get(i).filter(|p| p.lazy).cloned() else {
            return Ok(None);
        };
        if !matches!(&field, Some(Value::Native(n)) if &*n.ty == LAZY) {
            return Ok(None);
        }
        let Some(init) = &prop.init else {
            return Ok(None);
        };
        let owner = self.prog.types.get(&prop.owner).cloned();
        let ctx = self.type_ctx(prop.file, owner.or_else(|| Some(Rc::clone(def))));
        ctx.scope.define("self", recv.clone());
        self.enter_call(prop.file, span)?;
        let r = self.eval(init, &ctx, prop.ty.as_ref());
        self.leave_call();
        let v = match &prop.ty {
            Some(t) => crate::ops::coerce(r?, t),
            None => r?,
        };
        if let Value::Object(o) = recv
            && let Ok(mut fields) = o.fields.try_borrow_mut()
            && let Some(slot) = fields.get_mut(i)
        {
            *slot = v.clone();
        }
        Ok(Some(v))
    }

    /// The storage of a property with a project property wrapper: the wrapper built from the
    /// initial value and the attribute's arguments, or `()` while `init` has not assigned it.
    pub(crate) fn custom_storage(
        &mut self,
        prop: &crate::program::StoredProp,
        initial: Option<Value>,
        span: Span,
    ) -> R<Value> {
        let Some(attr) = prop.wrapper_attr.clone() else {
            return Ok(initial.unwrap_or(Value::Void));
        };
        let owner = self.prog.types.get(&prop.owner).cloned();
        let ctx = self.type_ctx(prop.file, owner);
        let optional = matches!(prop.ty, Some(Ty::Optional(_)));
        self.wrapper_instance(&attr, initial, optional, span, &ctx)
    }

    /// `@Wrapper(args) var x = initial`: the wrapper value.
    pub(crate) fn wrapper_instance(
        &mut self,
        attr: &ast::Attribute,
        initial: Option<Value>,
        optional: bool,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let Some(def) = self.find_user_type(&attr.name.name, ctx) else {
            return Ok(initial.unwrap_or(Value::Void));
        };
        // Already the wrapper (`_x = Clamped(…)`).
        if let Some(Value::Struct(s)) = &initial
            && Rc::ptr_eq(&s.ty, &def)
        {
            return Ok(initial.unwrap_or(Value::Void));
        }
        let synthesized = self.synthesized_init(&def, !def.own_inits);
        let label = def
            .inits
            .iter()
            .map(|i| i.params.as_slice())
            .chain(synthesized.iter().map(Vec::as_slice))
            .flatten()
            .filter_map(|p| p.label.as_deref())
            .find(|l| matches!(*l, "wrappedValue" | "initialValue"));
        let has_args = attr.args.as_ref().is_some_and(|a| !a.is_empty());
        let mut args: Vec<CallArg<'_>> = Vec::new();
        match (initial, label) {
            // `nil` is implied for an optional: the wrapper may not take it.
            (Some(v), Some(label)) if !(v.is_nil() && optional && has_args) => {
                args.push(CallArg::labeled(label, v, span));
            }
            (None, Some(_)) if !has_args && !optional => return Ok(Value::Void),
            _ => {}
        }
        for a in attr.args.iter().flatten() {
            args.push(CallArg {
                label: a.label.as_ref().map(|l| Rc::from(l.as_str())),
                src: ArgSrc::Expr(&a.value),
                trailing: false,
                span: a.span,
            });
        }
        self.construct_user(&def, args, span, ctx)
    }

    fn memberwise(
        &mut self,
        def: &Rc<TypeDef>,
        params: &[ParamSpec],
        bound: Bound,
        span: Span,
    ) -> R<Value> {
        let mut v = self.instantiate(def, span)?;
        for (p, value) in params.iter().zip(bound.values) {
            let Some(value) = value else {
                continue;
            };
            let Some(i) = def.field_index(&p.name) else {
                continue;
            };
            let prop = def.stored.get(i);
            let stored = match prop {
                Some(p) if p.wrapper == Some(Wrapper::Custom) => {
                    self.custom_storage(&Rc::clone(p), Some(value), span)?
                }
                _ => wrap_initial(prop.and_then(|s| s.wrapper), value),
            };
            match &mut v {
                Value::Struct(s) => {
                    if let Some(slot) = Rc::make_mut(s).fields.get_mut(i) {
                        *slot = stored;
                    }
                }
                Value::Object(o) => {
                    if let Ok(mut f) = o.fields.try_borrow_mut()
                        && let Some(slot) = f.get_mut(i)
                    {
                        *slot = stored;
                    }
                }
                _ => {}
            }
        }
        Ok(v)
    }

    /// Runs an explicit initializer. `existing` is the instance for `super.init` calls.
    fn run_init(
        &mut self,
        def: &Rc<TypeDef>,
        init: &Rc<InitDef>,
        bound: Bound,
        existing: Option<Value>,
        span: Span,
    ) -> R<Value> {
        let selfv = match existing {
            Some(v) => v,
            None if def.kind == TypeDeclKind::Enum || !def.declared => Value::Void,
            None => self.instantiate(def, span)?,
        };
        let owner = self
            .prog
            .types
            .get(&init.owner)
            .cloned()
            .or_else(|| Some(Rc::clone(def)));
        let ctx = self.type_ctx(init.file, owner);
        ctx.scope.define("self", selfv);
        ctx.scope.define(INITIALIZER, Value::Void);
        // `init<T: Entity>(entity: T.Type)`.
        let generics: Vec<Str> = init
            .decl
            .generics
            .iter()
            .map(|g| Rc::from(g.name.as_str()))
            .collect();
        for (name, ty) in
            self.infer_generics(&generics, &init.decl.params, None, &bound, None, &ctx)
        {
            ctx.scope.define(&name, ty);
        }
        self.enter_call(init.file, span)?;
        let r = self
            .bind_params(&init.params, &init.decl.params, bound.values, &ctx)
            .and_then(|()| match &init.decl.body {
                Some(b) => self.exec_stmts(&b.stmts, &ctx).map(|()| Value::Void),
                None => Ok(Value::Void),
            });
        self.leave_call();
        match r {
            Ok(_) => {}
            Err(Flow::Return(v))
                if v.is_nil() && init.decl.failability != ast::Failability::None =>
            {
                return Ok(Value::Nil);
            }
            Err(Flow::Return(_)) => {}
            Err(e) => return Err(e),
        }
        Ok(ctx.scope.take_here("self").map_or(Value::Void, |(v, _)| v))
    }

    /// `super.init(…)` and `super.method(…)`.
    fn call_super(
        &mut self,
        name: &str,
        args: Vec<CallArg<'_>>,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let sup = ctx
            .ty
            .as_ref()
            .and_then(|t| t.superclass.clone())
            .and_then(|s| self.prog.types.get(&s).cloned());
        let Some(sup) = sup else {
            // `super.init()` of a registry superclass (`NSObject`, `ObservableObject`): no-op.
            let _ = self.eval_plain_args(args, ctx)?;
            return Ok(Value::Void);
        };
        let selfv = self.self_value(ctx);
        if name == "init" {
            let mut args = args;
            if let Some(v) = self.decoder_argument(&mut args, ctx)?
                && !self.has_decoder_init(&sup)
            {
                let mut selfv = selfv;
                self.decode_super(&sup, &mut selfv, &v, span, ctx)?;
                return Ok(Value::Void);
            }
            let (inits, implicit) = self.explicit_inits(&sup);
            if inits.is_empty() || (implicit && args.is_empty()) {
                return Ok(Value::Void);
            }
            let params: Vec<&[ParamSpec]> = inits.iter().map(|i| i.params.as_slice()).collect();
            let Some((i, slots)) = self.choose(&params, &args, false, ctx) else {
                return Err(self.fault(
                    ctx.file,
                    span,
                    "runtime.type-mismatch",
                    "No superclass initializer matches.",
                ));
            };
            let Some(init) = inits.get(i).cloned() else {
                return Ok(Value::Void);
            };
            let bound = self.bind_args(&init.params, &slots, args, ctx, false)?;
            self.run_init(&sup, &init, bound, Some(selfv), span)?;
            return Ok(Value::Void);
        }
        let f = self.get_member_from(&selfv, &sup, name, span, ctx)?;
        self.call_value(&f, args, span, ctx, None)
    }

    fn get_member_from(
        &mut self,
        selfv: &Value,
        def: &Rc<TypeDef>,
        name: &str,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        match self.find_instance(def, name) {
            Some(members) => self.member_value(selfv, def, &members, name, span, ctx),
            // `super.encode(to: encoder)`.
            None if name == "encode" => Ok(Value::Func(Rc::new(Func::Builtin {
                name: Rc::from(format!("Coding.encode:{}", def.name).as_str()),
                recv: Some(selfv.clone()),
            }))),
            None => Ok(Value::Func(Rc::new(Func::Builtin {
                name: Rc::from("noop"),
                recv: None,
            }))),
        }
    }

    /// `self.init(…)` (delegating initializer).
    fn delegate_init(&mut self, args: Vec<CallArg<'_>>, span: Span, ctx: &Ctx) -> R<Value> {
        let t = match &ctx.ty {
            // A convenience initializer inherited by the class being made.
            Some(def)
                if def.is_class()
                    && let Value::Object(o) = self.self_value(ctx) =>
            {
                TypeRef::User(Rc::clone(&o.ty))
            }
            Some(def) if def.declared => TypeRef::User(Rc::clone(def)),
            Some(def) => TypeRef::Named(Rc::clone(&def.name)),
            None => {
                return Err(self.fault(
                    ctx.file,
                    span,
                    "runtime.fault",
                    "`self.init` outside a type.",
                ));
            }
        };
        let v = self.construct(&t, args, span, ctx, None)?;
        match ctx.scope.holder("self") {
            Some(scope) => {
                scope.assign_here("self", v);
            }
            None => ctx.scope.define("self", v),
        }
        Ok(Value::Void)
    }

    fn construct_case(
        &mut self,
        ty: &Rc<TypeDef>,
        case: &Str,
        args: Vec<CallArg<'_>>,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let def = ty.case(case).cloned();
        let params = def
            .as_ref()
            .and_then(|c| c.params.clone())
            .unwrap_or_default();
        let Some((_, slots)) = self.choose(&[params.as_slice()], &args, true, ctx) else {
            return Err(self.fault(
                ctx.file,
                span,
                "runtime.type-mismatch",
                format!("Wrong arguments for `{}.{case}`.", ty.name),
            ));
        };
        let bound = self.bind_args(&params, &slots, args, ctx, false)?;
        let mut payload = Vec::with_capacity(params.len());
        for (i, (p, v)) in params.iter().zip(bound.values).enumerate() {
            let v = match v {
                Some(v) => v,
                None => {
                    let default = def.as_ref().and_then(|c| c.defaults.get(i).cloned());
                    match (default.flatten(), &def) {
                        (Some(e), Some(c)) => {
                            let cctx = self.type_ctx(c.file, Some(Rc::clone(ty)));
                            let v = self.eval(&e, &cctx, Some(&p.ty))?;
                            crate::ops::coerce(v, &p.ty)
                        }
                        _ => Value::Nil,
                    }
                }
            };
            payload.push((p.label.as_deref().map(Rc::from), v));
        }
        Ok(Value::Enum(Rc::new(EnumValue {
            ty: Rc::clone(ty),
            case: Rc::clone(case),
            payload,
        })))
    }
}

/// Defined in the scope of a running initializer.
pub(crate) const INITIALIZER: &str = "$init";

/// The storage of a stored property with a property wrapper.
pub(crate) fn wrap_initial(wrapper: Option<Wrapper>, v: Value) -> Value {
    match wrapper {
        Some(w) if w.is_cell() => match v {
            Value::Binding(_) => v,
            other => {
                if w == Wrapper::Binding {
                    Value::Binding(Rc::new(BindingValue::Constant(other)))
                } else {
                    Value::Binding(Rc::new(BindingValue::Cell(Rc::new(
                        std::cell::RefCell::new(other),
                    ))))
                }
            }
        },
        _ => v,
    }
}

/// What `name` stands for when the generic result type `pattern` must be `ty`
/// (`[T]` against `[Item]` gives `Item`).
fn unify(pattern: &ast::Type, ty: &Ty, name: &str) -> Option<Ty> {
    if pattern.dotted_name().as_deref() == Some(name) {
        return match ty.unwrap_optional() {
            Ty::Any => None,
            t => Some(t.clone()),
        };
    }
    match (&pattern.kind, ty) {
        (ast::TypeKind::Optional(p), _) => unify(p, ty.unwrap_optional(), name),
        (_, Ty::Optional(t)) => unify(pattern, t, name),
        (ast::TypeKind::Array(p), Ty::Array(t)) => unify(p, t, name),
        (ast::TypeKind::Dictionary { key, value }, Ty::Dict(k, v)) => {
            unify(key, k, name).or_else(|| unify(value, v, name))
        }
        (ast::TypeKind::Named(parts), Ty::Named { args, .. }) => parts
            .last()?
            .args
            .iter()
            .zip(args)
            .find_map(|(p, t)| unify(p, t, name)),
        _ => None,
    }
}

/// The implicit member a postfix chain starts from (`.red` of `.red.opacity(0.5)`).
fn implicit_chain_root(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::ImplicitMember(name) => Some(name.as_str()),
        ExprKind::Member { base, .. } => implicit_chain_root(base),
        ExprKind::Call(call) => implicit_chain_root(&call.callee),
        _ => None,
    }
}

/// The type a `Calendar` method expects for an argument.
fn calendar_hint(method: &str, index: usize, label: Option<&str>) -> Option<Ty> {
    let component = || Ty::named("Calendar.Component");
    Some(match (method, label) {
        (
            "isDateInToday" | "isDateInYesterday" | "isDateInTomorrow" | "isDateInWeekend"
            | "isDate" | "compare",
            None,
        )
        | (_, Some("for" | "from" | "to" | "inSameDayAs" | "equalTo" | "startDate" | "after")) => {
            Ty::named("Date")
        }
        ("date", Some("of")) => Ty::named("Date"),
        ("dateComponents", None) => Ty::Array(Box::new(component())),
        (_, Some("byAdding" | "of" | "in" | "toGranularity" | "bySetting")) => component(),
        ("component", None) if index == 0 => component(),
        (_, Some("value")) => Ty::named("Int"),
        _ => return None,
    })
}

fn self_type_of(scope: &Rc<Scope>) -> Option<Rc<TypeDef>> {
    match scope.lookup("self")?.0 {
        Value::Struct(s) => Some(Rc::clone(&s.ty)),
        Value::Object(o) => Some(Rc::clone(&o.ty)),
        Value::Enum(e) => Some(Rc::clone(&e.ty)),
        Value::Type(TypeRef::User(t)) => Some(t),
        _ => None,
    }
}

fn closure_score(p: &ParamSpec, count: Option<usize>) -> i32 {
    let ty = p.ty.unwrap_optional();
    match ty {
        Ty::Func { params, .. } => match count {
            Some(n) if n == params.len() => 3,
            Some(_) => -3,
            None => 1,
        },
        Ty::Any => 0,
        _ if p.builder => 2,
        _ => -10,
    }
}

fn value_score(interp: &Interp, ty: &Ty, v: &Value) -> i32 {
    let Some(name) = ty.name() else {
        return match (ty, v) {
            (Ty::Array(_), Value::Array(_)) | (Ty::Dict(..), Value::Dict(_)) => 2,
            (Ty::Func { .. }, Value::Func(_)) => 2,
            (Ty::Any, _) => 0,
            (Ty::Array(_) | Ty::Dict(..) | Ty::Func { .. }, _) => -5,
            _ => 0,
        };
    };
    match v {
        Value::Int(_) if swiftpeek_api::is_int_name(name) => 3,
        Value::Int(_) | Value::Double(_) if swiftpeek_api::is_float_name(name) => 2,
        Value::Str(_)
            if matches!(
                name,
                "String" | "StringProtocol" | "LocalizedStringKey" | "Substring" | "Character"
            ) =>
        {
            3
        }
        Value::Bool(_) if name == "Bool" => 3,
        Value::Date(_) if name == "Date" => 3,
        Value::Decimal(_) if name == "Decimal" => 3,
        Value::Data(_) if name == "Data" => 3,
        Value::Uuid(_) if name == "UUID" => 3,
        Value::Binding(_) if name == "Binding" => 3,
        Value::Struct(s) if *s.ty.name == *name || s.ty.conforms_to(name) => 3,
        Value::Object(o) if *o.ty.name == *name || o.ty.conforms_to(name) => 3,
        Value::Enum(e) if *e.ty.name == *name || e.ty.conforms_to(name) => 3,
        Value::Native(n) if *n.ty == *name || interp.api.conforms_to(&n.ty, name) => 3,
        // A registry value (`UIColor`, `Font`) is never a number, a string or a flag:
        // `Color(uiColor)` is not `extension Color { init(_ hex: UInt32) }`.
        Value::Native(_)
            if swiftpeek_api::is_int_name(name)
                || swiftpeek_api::is_float_name(name)
                || matches!(name, "String" | "Bool") =>
        {
            -5
        }
        Value::Native(_) if interp.api.get(name).is_some() => 0,
        Value::Int(_)
        | Value::Double(_)
        | Value::Str(_)
        | Value::Bool(_)
        | Value::Binding(_)
        | Value::Native(_)
        | Value::Decimal(_)
        | Value::Data(_)
        | Value::Date(_) => {
            if interp
                .api
                .get(name)
                .is_some_and(|t| t.kind == swiftpeek_api::TypeKind::Protocol)
            {
                0
            } else {
                -5
            }
        }
        _ => 0,
    }
}

/// `items.enumerated().map(row)`: a pair given to a function of two parameters is its arguments.
fn spread(f: &Value, args: &[Value]) -> Option<Vec<Value>> {
    let (Value::Func(func), [Value::Tuple(t)]) = (f, args) else {
        return None;
    };
    let Func::User { defs, .. } = &**func else {
        return None;
    };
    let takes = |n: usize| defs.iter().any(|d| d.params.len() == n);
    (!takes(1) && takes(t.0.len())).then(|| t.0.iter().map(|(_, v)| v.clone()).collect())
}

#[cfg(test)]
mod tests {
    use super::takes_two;

    #[test]
    fn a_closure_inside_keeps_its_arguments() {
        for (code, two) in [
            ("{ $0 + $1 }", true),
            ("{ $0.value.sorted { $0 > $1 } }", false),
            ("{ if $0 { return $1 } else { return 2 } }", true),
            ("{ (a: $0.sorted { $0 < $1 }, b: $1) }", true),
            ("{ $0.map { $0 } }", false),
        ] {
            assert_eq!(takes_two(code), two, "{code}");
        }
    }
}
