//! Member access: stored and computed properties, methods (also from superclasses, protocol
//! extensions and extensions of built-in and registry types), statics, lazy globals,
//! subscripts and property-wrapper projections.

use std::rc::Rc;

use swiftpeek_api::Ty;
use swiftpeek_syntax::Span;
use swiftpeek_syntax::ast::{AccessorKind, Arg};

use crate::interp::{Ctx, Interp, R};
use crate::place::{dict_key, field_of};
use crate::program::{ComputedDef, FuncDef, Member, SubscriptDef, TypeDef, Wrapper};
use crate::value::{BindingValue, EnumValue, Func, PathComp, TypeRef, Value};

impl Interp {
    /// `recv.name` (property read; methods give bound function values).
    pub(crate) fn get_member(
        &mut self,
        recv: &Value,
        name: &str,
        span: Span,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        match recv {
            Value::Opaque(_) => Ok(recv.clone()),
            Value::Type(t) => {
                if let Some(v) = self.static_member(t, name, span, ctx, exp)? {
                    return Ok(v);
                }
                // `Order.ID.self`: the associated type of `Identifiable` is the type of `id`.
                if name == "ID"
                    && let TypeRef::User(def) = t.base()
                    && let Some(ty) = self.property_type(def, "id", 0)
                {
                    return Ok(self.type_value(&ty, ctx));
                }
                if t.name() == "SFSymbol"
                    && let Some(v) = self.safe_symbol(name, span, ctx)?
                {
                    return Ok(v);
                }
                // `AppInfo.version` in `extension Store.AppInfo`: the enclosing scopes of an
                // extension do not include the type it extends, so a top-level `AppInfo` is
                // meant.
                if let TypeRef::User(def) = t.base()
                    && let Some((_, last)) = def.name.rsplit_once('.')
                    && let Some(top) = self.prog.type_in(last, ctx.file).cloned()
                    && !Rc::ptr_eq(&top, def)
                    && let Some(v) =
                        self.static_member(&TypeRef::User(top), name, span, ctx, exp)?
                {
                    return Ok(v);
                }
                Ok(self.opaque(
                    ctx.file,
                    span,
                    "runtime.unknown-member",
                    format!(
                        "Type `{}` has no member `{name}`; it renders as a placeholder.",
                        t.name()
                    ),
                ))
            }
            Value::Struct(_) | Value::Object(_) | Value::Enum(_) => {
                self.user_member(recv, name, span, ctx)
            }
            Value::Binding(b) => match name {
                "wrappedValue" => self.binding_get(recv, ctx.file, span),
                "projectedValue" => Ok(recv.clone()),
                "animation" | "transaction" => Ok(Value::Func(Rc::new(Func::Builtin {
                    name: Rc::from("Binding.animation"),
                    recv: Some(recv.clone()),
                }))),
                _ => Ok(Value::Binding(Rc::new(BindingValue::Project {
                    base: Rc::clone(b),
                    path: vec![PathComp::Member(Rc::from(name))],
                }))),
            },
            Value::Tuple(t) => match t.element(name) {
                Some(v) => Ok(v.clone()),
                None if t.lacks_date_field(name) => Ok(Value::Nil),
                None => self.builtin_member(recv, name, span, ctx),
            },
            Value::Native(_) => self.native_member(recv, name, span, ctx),
            _ => self.builtin_member(recv, name, span, ctx),
        }
    }

    fn builtin_member(&mut self, recv: &Value, name: &str, span: Span, ctx: &Ctx) -> R<Value> {
        // `items.count` next to `extension Sequence { func count(where:) }`.
        if self
            .extension_members(recv, name)
            .is_some_and(|(_, ms)| ms.iter().all(|m| matches!(m, Member::Method(_))))
            && let Some(v) = self.std_property(recv, name, span, ctx)?
        {
            return Ok(v);
        }
        if let Some(v) = self.extension_member(recv, name, span, ctx)? {
            return Ok(v);
        }
        if let Some(v) = self.std_property(recv, name, span, ctx)? {
            return Ok(v);
        }
        if let Some(builtin) = crate::stdlib::method_name(recv, name) {
            return Ok(Value::Func(Rc::new(Func::Builtin {
                name: Rc::from(builtin),
                recv: Some(recv.clone()),
            })));
        }
        if recv.is_nil() {
            return Err(self.fault(
                ctx.file,
                span,
                "runtime.fault",
                format!("Unexpectedly found nil while reading `{name}`."),
            ));
        }
        Ok(self.opaque(
            ctx.file,
            span,
            "runtime.unknown-member",
            format!(
                "Value of type {} has no member `{name}`; it renders as a placeholder.",
                recv.type_name()
            ),
        ))
    }

    /// Members added by project extensions of built-in or registry types
    /// (`extension String { var trimmed: String {…} }`, `extension View { func card() … }`).
    pub(crate) fn extension_member(
        &mut self,
        recv: &Value,
        name: &str,
        span: Span,
        ctx: &Ctx,
    ) -> R<Option<Value>> {
        let Some((def, members)) = self.extension_members(recv, name) else {
            return Ok(None);
        };
        self.member_value(recv, &def, &members, name, span, ctx)
            .map(Some)
    }

    pub(crate) fn extension_members(
        &self,
        recv: &Value,
        name: &str,
    ) -> Option<(Rc<TypeDef>, Vec<Member>)> {
        // `extension Optional where Wrapped == String { var orEmpty: String }`: optionals are
        // flattened, any value may be one.
        let names = self.type_names_of(recv);
        for ty in names.iter().map(String::as_str).chain(["Optional"]) {
            if let Some(def) = self.prog.types.get(ty)
                && !def.declared
                && let Some(ms) = def.members.get(name)
            {
                return Some((Rc::clone(def), ms.clone()));
            }
        }
        None
    }

    /// The names a built-in or registry value answers to, most specific first.
    fn type_names_of(&self, v: &Value) -> Vec<String> {
        let names: &[&str] = match v {
            Value::Int(_) => &[
                "Int",
                "BinaryInteger",
                "SignedInteger",
                "Numeric",
                "Comparable",
                "Equatable",
                "Hashable",
            ],
            Value::Double(_) => &[
                "Double",
                "CGFloat",
                "BinaryFloatingPoint",
                "FloatingPoint",
                "Numeric",
                "Comparable",
                "Equatable",
                "Hashable",
            ],
            Value::Str(_) => &[
                "String",
                "StringProtocol",
                "Substring",
                "Character",
                "Collection",
                "Sequence",
                "Comparable",
                "Equatable",
                "Hashable",
            ],
            Value::Bool(_) => &["Bool", "Equatable", "Hashable"],
            Value::Array(_) => &["Array", "RandomAccessCollection", "Collection", "Sequence"],
            Value::Set(_) => &["Set", "Collection", "Sequence"],
            Value::Dict(_) => &["Dictionary", "Collection", "Sequence"],
            Value::Date(_) => &["Date", "Comparable", "Equatable", "Hashable"],
            Value::Decimal(_) => &["Decimal", "Numeric", "Comparable", "Equatable", "Hashable"],
            Value::Data(_) => &["Data", "DataProtocol", "Collection", "Sequence"],
            Value::Uuid(_) => &["UUID", "Hashable"],
            Value::Range(_) => &["Range", "ClosedRange", "Collection", "Sequence"],
            Value::Native(n) => {
                let mut names: Vec<String> = self
                    .api
                    .ancestors(&n.ty)
                    .iter()
                    .map(|s| (*s).to_owned())
                    .collect();
                if names.is_empty() && crate::native::is_view(self, v) {
                    names.push("View".to_owned());
                }
                return names;
            }
            _ => &[],
        };
        names.iter().map(|s| (*s).to_owned()).collect()
    }

    fn user_member(&mut self, recv: &Value, name: &str, span: Span, ctx: &Ctx) -> R<Value> {
        let def = match recv {
            Value::Struct(s) => Rc::clone(&s.ty),
            Value::Object(o) => Rc::clone(&o.ty),
            Value::Enum(e) => Rc::clone(&e.ty),
            _ => return Ok(Value::Void),
        };
        if let (Some(i), raw) = field_of(&def, name) {
            let v = match recv {
                Value::Struct(s) => s.fields.get(i).cloned(),
                Value::Object(o) => o.fields.try_borrow().ok().and_then(|f| f.get(i).cloned()),
                _ => None,
            }
            .unwrap_or(Value::Void);
            if let Some(v) = self.lazy_value(recv, i, span)? {
                return Ok(v);
            }
            let wrapper = def.stored.get(i).and_then(|p| p.wrapper);
            if !raw && wrapper.is_some_and(Wrapper::is_cell) {
                return self.binding_get(&v, ctx.file, span);
            }
            if !raw
                && matches!(wrapper, Some(Wrapper::Custom | Wrapper::Query))
                && matches!(v, Value::Struct(_) | Value::Object(_) | Value::Enum(_))
            {
                return self.get_member(&v, "wrappedValue", span, ctx, None);
            }
            return Ok(v);
        }
        if let Some(rest) = name.strip_prefix('$')
            && let Some(b) = self.projected_value(recv, rest, span, ctx)?
        {
            return Ok(b);
        }
        if let Some(mut members) = self.find_instance(&def, name) {
            // `var items` next to `func items(with:)`: a name without a call is the property.
            if members.iter().any(|m| matches!(m, Member::Computed(_))) {
                members.retain(|m| !matches!(m, Member::Method(_)));
            }
            return self.member_value(recv, &def, &members, name, span, ctx);
        }
        if let Value::Object(o) = recv {
            if self.synthesizes_will_change(recv, name) {
                return self.publisher_of(o, name, span, ctx);
            }
            if let Some(v) = self.model_member(o, name, span, ctx)? {
                return Ok(v);
            }
        }
        // A key of SwiftUI read by an extension of the project (`horizontalSizeClass`).
        if &*def.name == "EnvironmentValues"
            && let Some(v) = self.device_value(name)
        {
            return Ok(v);
        }
        if let Value::Enum(e) = recv {
            match name {
                "rawValue" => return self.raw_value(e, span),
                "hashValue" => {
                    let i =
                        e.ty.cases
                            .iter()
                            .position(|c| c.name == e.case)
                            .unwrap_or(0);
                    return Ok(Value::Int(i64::try_from(i).unwrap_or(0)));
                }
                _ => {}
            }
        }
        if let Some(v) = self.extension_member(recv, name, span, ctx)? {
            return Ok(v);
        }
        if let Some(v) = self.conformance_native(recv, &def.conformances, def.is_view, name) {
            return Ok(v);
        }
        if let Some(v) = Self::match_member(recv, name) {
            return Ok(v);
        }
        match name {
            "self" => return Ok(recv.clone()),
            "description" | "debugDescription" => {
                return Ok(Value::str(&crate::describe::description(recv)));
            }
            "hashValue" => return Ok(Value::Int(0)),
            "localizedDescription" => return self.localized_description(recv, span, ctx),
            // `value.encode(to: encoder)` of a type whose encoding is synthesized.
            "encode" => {
                return Ok(Value::Func(Rc::new(Func::Builtin {
                    name: Rc::from("Coding.encode"),
                    recv: Some(recv.clone()),
                })));
            }
            _ => {}
        }
        Ok(self.opaque(
            ctx.file,
            span,
            "runtime.unknown-member",
            format!(
                "`{}` has no member `{name}`; it renders as a placeholder.",
                def.name
            ),
        ))
    }

    /// The title of an alert for `error`.
    pub fn error_description(&mut self, error: &Value) -> String {
        let ctx = self.file_ctx(crate::program::FileId::default());
        match self.localized_description(error, Span::default(), &ctx) {
            Ok(Value::Str(s)) => s.to_string(),
            _ => String::new(),
        }
    }

    /// `error.localizedDescription`: the `errorDescription` of a `LocalizedError`, else
    /// Foundation's text for an error that says nothing.
    fn localized_description(&mut self, recv: &Value, span: Span, ctx: &Ctx) -> R<Value> {
        let def = match recv {
            Value::Struct(s) => Rc::clone(&s.ty),
            Value::Object(o) => Rc::clone(&o.ty),
            Value::Enum(e) => Rc::clone(&e.ty),
            _ => return Ok(Value::Nil),
        };
        if self.find_instance(&def, "errorDescription").is_some()
            || def.field_index("errorDescription").is_some()
        {
            let v = self.get_member(recv, "errorDescription", span, ctx, None)?;
            if !v.is_nil() {
                return Ok(v);
            }
        }
        let code = match recv {
            Value::Enum(e) => {
                e.ty.cases
                    .iter()
                    .position(|c| c.name == e.case)
                    .unwrap_or(0)
            }
            _ => 1,
        };
        Ok(Value::str(&format!(
            "The operation couldn’t be completed. (Preview.{} error {code}.)",
            def.name
        )))
    }

    /// `true` if `v` has an instance member `name` (used for implicit `self`).
    pub(crate) fn has_instance_member(&self, v: &Value, name: &str) -> bool {
        let def = match v {
            Value::Struct(s) => Rc::clone(&s.ty),
            Value::Object(o) => Rc::clone(&o.ty),
            Value::Enum(e) => Rc::clone(&e.ty),
            Value::Type(_) | Value::Void | Value::Opaque(_) => return false,
            Value::Native(n) => {
                // Implicit `self` in `extension View { func card() -> some View { modifier(…) } }`.
                return self.extension_members(v, name).is_some()
                    || (&*n.ty == "URL" && crate::url::has_member(n, name))
                    // `minX`, `width` in `extension CGRect { … }`.
                    || crate::geometry::member(n, name).is_some()
                    || !self.api.methods(&n.ty, name).is_empty()
                    || self.api.property(&n.ty, name).is_some()
                    || (crate::native::is_view(self, v)
                        && !self.api.methods("View", name).is_empty());
            }
            other => {
                return self.extension_members(other, name).is_some()
                    || crate::stdlib::has_member(other, name);
            }
        };
        if field_of(&def, name).0.is_some() || self.find_instance(&def, name).is_some() {
            return true;
        }
        if def
            .conformances
            .iter()
            .any(|c| !self.api.methods(c, name).is_empty())
            || (def.is_view && !self.api.methods("View", name).is_empty())
        {
            return true;
        }
        if let Some(rest) = name.strip_prefix('$') {
            return def.field_index(rest).is_some();
        }
        (matches!(v, Value::Enum(_)) && name == "rawValue")
            || self.synthesizes_will_change(v, name)
            || matches!(v, Value::Object(o) if crate::swiftdata::is_model_member(o, name))
    }

    /// Instance members named `name`: the type's own, then its superclasses', then default
    /// implementations from protocol extensions (and extensions of registry protocols).
    pub(crate) fn find_instance(&self, def: &Rc<TypeDef>, name: &str) -> Option<Vec<Member>> {
        if let Some(ms) = def.members.get(name) {
            return Some(ms.clone());
        }
        let mut sup = def.superclass.clone();
        while let Some(s) = sup {
            let t = self.prog.types.get(&s)?;
            if let Some(ms) = t.members.get(name) {
                return Some(ms.clone());
            }
            sup = t.superclass.clone();
        }
        for c in &def.conformances {
            if let Some(t) = self.prog.types.get(c)
                && let Some(ms) = t.members.get(name)
            {
                return Some(ms.clone());
            }
        }
        None
    }

    /// The value of instance members of `def` for receiver `selfv`.
    pub(crate) fn member_value(
        &mut self,
        selfv: &Value,
        def: &Rc<TypeDef>,
        members: &[Member],
        name: &str,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let methods: Vec<Rc<FuncDef>> = members
            .iter()
            .filter_map(|m| match m {
                Member::Method(f) => Some(Rc::clone(f)),
                _ => None,
            })
            .collect();
        if !methods.is_empty() {
            return Ok(Value::Func(Rc::new(Func::User {
                defs: Rc::from(methods.into_boxed_slice()),
                recv: Some(selfv.clone()),
                env: None,
            })));
        }
        // Several files may declare a private helper of the same name: the caller's file wins.
        let computed = || {
            members.iter().filter_map(|m| match m {
                Member::Computed(c) => Some(c),
                _ => None,
            })
        };
        if let Some(c) = computed()
            .find(|c| c.file == ctx.file)
            .or_else(|| computed().next())
        {
            return self.call_getter(c, selfv, span);
        }
        Ok(self.opaque(
            ctx.file,
            span,
            "runtime.unknown-member",
            format!("`{}.{name}` cannot be read.", def.name),
        ))
    }

    /// Runs the getter of a computed property with `self` bound to `selfv`.
    pub(crate) fn call_getter(&mut self, c: &ComputedDef, selfv: &Value, span: Span) -> R<Value> {
        let Some(body) = c
            .binding
            .accessors
            .iter()
            .find(|a| a.kind == AccessorKind::Get)
            .and_then(|a| a.body.as_ref())
        else {
            return Ok(Self::silent_opaque(c.file, span, "no getter"));
        };
        let owner = self.prog.types.get(&c.owner).cloned();
        let mut ctx = self.type_ctx(c.file, owner);
        ctx.ret = c.ty.clone().map(Rc::new);
        if !matches!(selfv, Value::Void) {
            ctx.scope.define("self", selfv.clone());
        }
        self.enter_call(c.file, span)?;
        let r = if c.builder {
            self.eval_builder(&body.stmts, &ctx)
        } else {
            self.exec_body(&body.stmts, &ctx)
        };
        self.leave_call();
        r
    }

    /// Runs the setter of a computed property; returns the (possibly mutated) `self`.
    pub(crate) fn call_setter(
        &mut self,
        c: &ComputedDef,
        selfv: Value,
        newv: Value,
        span: Span,
    ) -> R<Value> {
        let Some(set) = c
            .binding
            .accessors
            .iter()
            .find(|a| a.kind == AccessorKind::Set)
        else {
            return Err(self.fault(
                c.file,
                span,
                "runtime.fault",
                format!("Cannot assign to get-only property `{}`.", c.name),
            ));
        };
        let Some(body) = &set.body else {
            return Ok(selfv);
        };
        let owner = self.prog.types.get(&c.owner).cloned();
        let ctx = self.type_ctx(c.file, owner);
        ctx.scope.define("self", selfv);
        let pname = set.param.as_ref().map_or("newValue", |p| p.as_str());
        ctx.scope.define(pname, newv);
        self.enter_call(c.file, span)?;
        let r = self.exec_body(&body.stmts, &ctx);
        self.leave_call();
        r?;
        Ok(ctx.scope.take_here("self").map_or(Value::Void, |(v, _)| v))
    }

    /// `$name` of a value: the projected value of its property wrapper.
    pub(crate) fn projected_value(
        &mut self,
        selfv: &Value,
        name: &str,
        span: Span,
        ctx: &Ctx,
    ) -> R<Option<Value>> {
        let (def, field) = match selfv {
            Value::Struct(s) => (
                Rc::clone(&s.ty),
                s.ty.field_index(name)
                    .and_then(|i| s.fields.get(i).cloned()),
            ),
            Value::Object(o) => (
                Rc::clone(&o.ty),
                o.ty.field_index(name)
                    .and_then(|i| o.fields.try_borrow().ok().and_then(|f| f.get(i).cloned())),
            ),
            _ => return Ok(None),
        };
        let Some(field) = field else {
            return Ok(None);
        };
        let wrapper = def
            .stored
            .iter()
            .find(|p| &*p.name == name)
            .and_then(|p| p.wrapper);
        Ok(match (wrapper, field) {
            (Some(w), v @ Value::Binding(_)) if w.is_cell() => Some(v),
            (
                Some(
                    Wrapper::ObservedObject
                    | Wrapper::StateObject
                    | Wrapper::EnvironmentObject
                    | Wrapper::Bindable,
                ),
                v,
            ) => Some(Value::Binding(Rc::new(BindingValue::Constant(v)))),
            (Some(Wrapper::Published), v) => Some(match selfv {
                Value::Object(o) => self.publisher_of(o, name, span, ctx)?,
                _ => v,
            }),
            (Some(Wrapper::Custom), v)
                if matches!(v, Value::Struct(_) | Value::Object(_) | Value::Enum(_)) =>
            {
                if !self.has_instance_member(&v, "projectedValue") {
                    return Ok(None);
                }
                Some(self.get_member(&v, "projectedValue", span, ctx, None)?)
            }
            (Some(_), v) => Some(v),
            (None, _) => None,
        })
    }

    /// `_name`: the raw storage of a wrapped property.
    pub(crate) fn raw_storage(&self, selfv: &Value, name: &str) -> Option<Value> {
        match selfv {
            Value::Struct(s) => {
                let i = s.ty.field_index(name)?;
                s.ty.stored.get(i)?.wrapper?;
                s.fields.get(i).cloned()
            }
            Value::Object(o) => {
                let i = o.ty.field_index(name)?;
                o.ty.stored.get(i)?.wrapper?;
                o.fields.try_borrow().ok()?.get(i).cloned()
            }
            _ => None,
        }
    }

    /// The raw value of an enum case (`String` names, auto-incremented `Int`s).
    pub(crate) fn raw_value(&mut self, e: &EnumValue, span: Span) -> R<Value> {
        let def = Rc::clone(&e.ty);
        let raw_ty = def.raw_type.clone();
        let mut next_int: i64 = 0;
        for case in &def.cases {
            let explicit = match &case.raw {
                Some(expr) => {
                    let ctx = self.type_ctx(case.file, Some(Rc::clone(&def)));
                    let ty = raw_ty.as_deref().map(Ty::named);
                    Some(self.eval(expr, &ctx, ty.as_ref())?)
                }
                None => None,
            };
            let value = match (explicit, raw_ty.as_deref()) {
                (Some(Value::Int(i)), _) => {
                    next_int = i.saturating_add(1);
                    Value::Int(i)
                }
                (Some(v), _) => v,
                (None, Some("String" | "Character")) => Value::str(&case.name),
                (None, Some(t)) if swiftpeek_api::is_float_name(t) => {
                    let v = Value::Double(crate::ops::to_f64(next_int));
                    next_int = next_int.saturating_add(1);
                    v
                }
                (None, _) => {
                    let v = Value::Int(next_int);
                    next_int = next_int.saturating_add(1);
                    v
                }
            };
            if case.name == e.case {
                return Ok(value);
            }
        }
        Err(self.fault(
            def.file,
            span,
            "runtime.unknown-member",
            format!("`{}` has no raw values.", def.name),
        ))
    }

    /// Static members of user types, Swift standard types and registry types.
    pub(crate) fn static_member(
        &mut self,
        t: &TypeRef,
        name: &str,
        span: Span,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Option<Value>> {
        let _ = exp;
        // `Int.self`, and `String.init` used as a function value (calling a type constructs).
        if matches!(name, "self" | "Type" | "init") {
            return Ok(Some(Value::Type(t.clone())));
        }
        // `[Mail].samples`.
        if let (TypeRef::Named(base), [element]) = (t.base(), t.args())
            && &**base == "Array"
            && let Some(def) = (self.prog.types)
                .get(format!("[{}]", element.name()).as_str())
                .cloned()
            && let Some(v) = self.user_static(&def, name, span, ctx)?
        {
            return Ok(Some(v));
        }
        match t.base() {
            TypeRef::User(def) => {
                if let Some(v) = self.user_static(def, name, span, ctx)? {
                    return Ok(Some(v));
                }
                if name == "allCases" && def.kind == swiftpeek_syntax::ast::TypeDeclKind::Enum {
                    let cases = def
                        .cases
                        .iter()
                        .filter(|c| c.params.is_none())
                        .map(|c| {
                            Value::Enum(Rc::new(EnumValue {
                                ty: Rc::clone(def),
                                case: Rc::clone(&c.name),
                                payload: Vec::new(),
                            }))
                        })
                        .collect();
                    return Ok(Some(Value::array(cases)));
                }
                let nested = format!("{}.{name}", def.name);
                if let Some(n) = self.prog.types.get(nested.as_str()) {
                    return Ok(Some(Value::Type(TypeRef::User(Rc::clone(n)))));
                }
                if let Some(ty) = self.prog.aliases.get(nested.as_str()).cloned() {
                    return Ok(Some(self.type_value(&ty, ctx)));
                }
                if !def.declared {
                    if let Some(v) = self.std_static(&def.name, name, span, ctx)? {
                        return Ok(Some(v));
                    }
                    if let Some(v) = self.native_static(&def.name, name) {
                        return Ok(Some(v));
                    }
                    return self.protocol_static(&def.name, name, span, ctx);
                }
                Ok(None)
            }
            TypeRef::Named(n) => {
                if let Some(def) = self.prog.types.get(&**n).cloned()
                    && let Some(v) = self.user_static(&def, name, span, ctx)?
                {
                    return Ok(Some(v));
                }
                let nested = format!("{n}.{name}");
                if let Some(def) = self.prog.types.get(nested.as_str()) {
                    return Ok(Some(Value::Type(TypeRef::User(Rc::clone(def)))));
                }
                // `String.LocalizationValue("…")`: an alias declared in an extension.
                if let Some(ty) = self.prog.aliases.get(nested.as_str()).cloned() {
                    return Ok(Some(self.type_value(&ty, ctx)));
                }
                if let Some(v) = self.std_static(n, name, span, ctx)? {
                    return Ok(Some(v));
                }
                if let Some(v) = self.native_static(n, name) {
                    return Ok(Some(v));
                }
                self.protocol_static(n, name, span, ctx)
            }
            TypeRef::Applied(_) => Ok(None),
        }
    }

    /// `Color.brand` declared by `extension ShapeStyle where Self == Color`: a static of a
    /// protocol the system type `ty` conforms to.
    fn protocol_static(&mut self, ty: &str, name: &str, span: Span, ctx: &Ctx) -> R<Option<Value>> {
        let defs: Vec<Rc<TypeDef>> = self
            .api
            .ancestors(ty)
            .into_iter()
            .skip(1)
            .filter_map(|a| self.prog.types.get(a))
            .filter(|d| !d.declared && d.statics.contains_key(name))
            .cloned()
            .collect();
        for def in defs {
            if let Some(v) = self.user_static(&def, name, span, ctx)? {
                return Ok(Some(v));
            }
        }
        Ok(None)
    }

    /// A static member declared in the project for `def` (or an extension of it).
    pub(crate) fn user_static(
        &mut self,
        def: &Rc<TypeDef>,
        name: &str,
        span: Span,
        ctx: &Ctx,
    ) -> R<Option<Value>> {
        if let Some(case) = def.case(name) {
            return Ok(Some(if case.params.is_some() {
                Value::Func(Rc::new(Func::Case {
                    ty: Rc::clone(def),
                    case: Rc::clone(&case.name),
                }))
            } else {
                Value::Enum(Rc::new(EnumValue {
                    ty: Rc::clone(def),
                    case: Rc::clone(&case.name),
                    payload: Vec::new(),
                }))
            }));
        }
        // `static var primary` next to `static func primary(fill:)`: a call means the function.
        if std::mem::take(&mut self.calling)
            && let Some(defs) = self.find_static_method(def, name)
        {
            return Ok(Some(Value::Func(Rc::new(Func::User {
                defs,
                recv: Some(Value::Type(TypeRef::User(Rc::clone(def)))),
                env: None,
            }))));
        }
        // An extension of a system type: the private statics of other files do not count.
        let member = match def.statics.get(name) {
            Some(all) if !def.declared => {
                let seen: Vec<Member> = (all.iter())
                    .filter(|m| m.file() == ctx.file || !self.is_private_member(def, name, m))
                    .cloned()
                    .collect();
                value_first(&seen).cloned()
            }
            _ => self.find_static_member(def, name),
        };
        let Some(member) = member else {
            return Ok(None);
        };
        match member {
            Member::StaticVar(v) => {
                let key = self.static_key(&v);
                if let Some(cached) = self.statics.get(&key) {
                    return Ok(Some(cached.clone()));
                }
                if !self.statics_busy.insert(key.clone()) {
                    return Err(self.fault(
                        v.file,
                        span,
                        "runtime.recursion",
                        format!("Static property `{name}` depends on itself."),
                    ));
                }
                let owner = self.prog.types.get(&v.owner).cloned();
                let sctx = self.type_ctx(v.file, owner.clone());
                if let Some(o) = owner {
                    sctx.scope.define("self", Value::Type(TypeRef::User(o)));
                }
                let wrapper = v
                    .attrs
                    .iter()
                    .find(|a| {
                        self.find_user_type(&a.name.name, &sctx)
                            .is_some_and(|t| t.declared && t.is_property_wrapper)
                    })
                    .map(Rc::clone);
                let r = match &v.init {
                    _ if wrapper.is_some() => self.static_wrapped(&v, wrapper.as_deref(), &sctx),
                    Some(e) => {
                        let ty = v.ty.clone();
                        self.eval(e, &sctx, ty.as_ref()).map(|x| match &ty {
                            Some(t) => crate::ops::coerce(x, t),
                            None => x,
                        })
                    }
                    None => Ok(Value::Nil),
                };
                self.statics_busy.remove(&key);
                let value = r?;
                self.statics.insert(key, value.clone());
                let _ = ctx;
                Ok(Some(value))
            }
            Member::Computed(c) => {
                let selfv = Value::Type(TypeRef::User(Rc::clone(def)));
                self.call_getter(&c, &selfv, span).map(Some)
            }
            Member::Method(_) => {
                let defs = self
                    .find_static_method(def, name)
                    .unwrap_or_else(|| Rc::from(Vec::new()));
                Ok(Some(Value::Func(Rc::new(Func::User {
                    defs,
                    recv: Some(Value::Type(TypeRef::User(Rc::clone(def)))),
                    env: None,
                }))))
            }
            Member::Subscript(_) => Ok(None),
        }
    }

    /// The initial value of a static property with a project property wrapper
    /// (`@Setting("key") static var isOn = true`): what `wrappedValue` reads.
    fn static_wrapped(
        &mut self,
        v: &crate::program::StaticVarDef,
        attr: Option<&swiftpeek_syntax::ast::Attribute>,
        ctx: &Ctx,
    ) -> R<Value> {
        let initial = match &v.init {
            Some(e) => Some(self.eval(e, ctx, v.ty.as_ref())?),
            None => None,
        };
        let Some(attr) = attr else {
            return Ok(initial.unwrap_or(Value::Nil));
        };
        let optional = matches!(v.ty, Some(Ty::Optional(_)));
        let storage = self.wrapper_instance(attr, initial, optional, v.span, ctx)?;
        match storage {
            Value::Struct(_) | Value::Object(_) | Value::Enum(_) => {
                self.get_member(&storage, "wrappedValue", v.span, ctx, None)
            }
            other => Ok(other),
        }
    }

    fn is_private_member(&self, def: &TypeDef, name: &str, m: &Member) -> bool {
        self.prog
            .is_private_static(&def.name, &Rc::from(name), m.file())
    }

    /// Where the value of a static is kept. Two files may each have a private one of the same
    /// name on the same system type.
    pub(crate) fn static_key(
        &self,
        v: &crate::program::StaticVarDef,
    ) -> (crate::value::Str, crate::value::Str) {
        let name = if self.prog.is_private_static(&v.owner, &v.name, v.file) {
            Rc::from(format!("{}\u{1}{}", v.name, v.file))
        } else {
            Rc::clone(&v.name)
        };
        (Rc::clone(&v.owner), name)
    }

    /// The static member `name` of `def` or of a protocol it conforms to.
    pub(crate) fn find_static_member(&self, def: &Rc<TypeDef>, name: &str) -> Option<Member> {
        if let Some(m) = def.statics.get(name).and_then(|ms| value_first(ms)) {
            return Some(m.clone());
        }
        let mut sup = def.superclass.clone();
        while let Some(s) = sup {
            let t = self.prog.types.get(&s)?;
            if let Some(m) = t.statics.get(name).and_then(|ms| value_first(ms)) {
                return Some(m.clone());
            }
            sup = t.superclass.clone();
        }
        for c in &def.conformances {
            if let Some(m) = self
                .prog
                .types
                .get(c)
                .and_then(|t| t.statics.get(name))
                .and_then(|ms| value_first(ms))
                .filter(|m| self.applies_to(def, m))
            {
                return Some(m.clone());
            }
        }
        None
    }

    /// `false` for a static of a protocol extension that is of another concrete type than
    /// `def`: `extension ShapeStyle where Self == Color { static var brand: Color }` gives
    /// nothing to `Color.Resolved`, another `ShapeStyle`.
    fn applies_to(&self, def: &TypeDef, m: &Member) -> bool {
        let ty = match m {
            Member::Computed(c) => c.ty.as_ref(),
            Member::StaticVar(v) => v.ty.as_ref(),
            Member::Method(_) | Member::Subscript(_) => None,
        };
        let Some(Ty::Named { name, .. }) = ty.map(Ty::unwrap_optional) else {
            return true;
        };
        let name = crate::eval::strip_module(name);
        if name == "Self" || name == &*def.name {
            return true;
        }
        let other_type = self.is_concrete(name)
            || self
                .prog
                .types
                .get(name)
                .is_some_and(|t| t.declared && !t.is_protocol());
        !other_type
    }

    /// Static methods named `name` (operators included) of `def` and its protocols.
    pub(crate) fn find_static_method(
        &self,
        def: &Rc<TypeDef>,
        name: &str,
    ) -> Option<Rc<[Rc<FuncDef>]>> {
        let collect = |t: &TypeDef| -> Vec<Rc<FuncDef>> {
            t.statics
                .get(name)
                .map(|ms| {
                    ms.iter()
                        .filter_map(|m| match m {
                            Member::Method(f) => Some(Rc::clone(f)),
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let own = collect(def);
        if !own.is_empty() {
            return Some(Rc::from(own.into_boxed_slice()));
        }
        let mut sup = def.superclass.clone();
        while let Some(s) = sup {
            let t = self.prog.types.get(&s)?;
            let found = collect(t);
            if !found.is_empty() {
                return Some(Rc::from(found.into_boxed_slice()));
            }
            sup = t.superclass.clone();
        }
        for c in &def.conformances {
            if let Some(t) = self.prog.types.get(c) {
                let found = collect(t);
                if !found.is_empty() {
                    return Some(Rc::from(found.into_boxed_slice()));
                }
            }
        }
        None
    }

    /// Reads a global variable (lazily initialized, like Swift globals).
    pub(crate) fn read_global(&mut self, name: &str, span: Span, ctx: &Ctx) -> R<Value> {
        if let Some(v) = self.globals.get(name) {
            return Ok(v.clone());
        }
        let Some(var) = self.prog.vars.get(name).cloned() else {
            return Ok(self.unknown_symbol(name, span, ctx));
        };
        if let Some(c) = &var.computed {
            return self.call_getter(c, &Value::Void, span);
        }
        if !self.globals_busy.insert(Rc::clone(&var.name)) {
            return Err(self.fault(
                var.file,
                span,
                "runtime.recursion",
                format!("Global `{name}` depends on itself."),
            ));
        }
        let gctx = self.file_ctx(var.file);
        let r = match &var.init {
            Some(e) => {
                let ty = var.ty.clone();
                self.eval(e, &gctx, ty.as_ref()).map(|x| match &ty {
                    Some(t) => crate::ops::coerce(x, t),
                    None => x,
                })
            }
            None => Ok(Value::Nil),
        };
        self.globals_busy.remove(&var.name);
        let v = r?;
        self.globals.insert(Rc::clone(&var.name), v.clone());
        Ok(v)
    }

    /// Evaluates subscript arguments: one unlabelled value, or a labelled tuple.
    pub(crate) fn subscript_args(
        &mut self,
        args: &[Arg],
        recv: &Value,
        declared: Option<Ty>,
        ctx: &Ctx,
    ) -> R<Value> {
        let key_ty = match recv {
            _ if let Some(Ty::Dict(key, _)) = declared.as_ref().map(Ty::unwrap_optional) => {
                Some((**key).clone())
            }
            Value::Dict(d) => d
                .entries
                .first()
                .and_then(|(k, _)| crate::ops::ty_of_value(k)),
            Value::Array(_) | Value::Str(_) => Some(Ty::named("Int")),
            _ => None,
        };
        let mut values = Vec::with_capacity(args.len());
        for (i, a) in args.iter().enumerate() {
            let exp = if i == 0 { key_ty.as_ref() } else { None };
            let v = self.eval(&a.value, ctx, exp)?;
            values.push((a.label.as_ref().map(|l| Rc::from(l.as_str())), v));
        }
        Ok(match values.as_slice() {
            [(None, _)] => values.pop().map_or(Value::Void, |(_, v)| v),
            _ => Value::tuple(values),
        })
    }

    /// `recv[index]`.
    pub(crate) fn subscript_get(
        &mut self,
        recv: &Value,
        index: &Value,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        if let Some(kp) = key_path_index(index) {
            let f = Value::Func(Rc::new(Func::KeyPath(kp)));
            return self.call_func(&f, vec![recv.clone()], span, ctx);
        }
        // `extension Collection { subscript(safe index: Index) -> Element? }`.
        if let Value::Tuple(_) = index
            && !matches!(recv, Value::Opaque(_) | Value::Binding(_))
            && let Some((def, members)) = self.extension_members(recv, "subscript")
            && let Some(sub) = subscript_for(&members, index).filter(|s| takes(s, index))
        {
            return self.run_subscript(&sub, &def, recv, index, span, ctx);
        }
        match recv {
            Value::Opaque(_) => Ok(recv.clone()),
            Value::Binding(b) => Ok(Value::Binding(Rc::new(BindingValue::Project {
                base: Rc::clone(b),
                path: vec![PathComp::Index(index.clone())],
            }))),
            Value::Dict(d) => {
                let (key, default) = dict_key(index);
                Ok(d.get(&key).cloned().or(default).unwrap_or(Value::Nil))
            }
            Value::Struct(_) | Value::Object(_) | Value::Enum(_) => {
                self.user_subscript_get(recv, index, span, ctx)
            }
            _ => crate::stdlib::subscript(self, recv, index, span, ctx),
        }
    }

    fn user_subscript(&self, def: &Rc<TypeDef>, index: &Value) -> Option<Rc<SubscriptDef>> {
        subscript_for(&self.find_instance(def, "subscript")?, index)
    }

    fn user_subscript_get(
        &mut self,
        recv: &Value,
        index: &Value,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let def = match recv {
            Value::Struct(s) => Rc::clone(&s.ty),
            Value::Object(o) => Rc::clone(&o.ty),
            Value::Enum(e) => Rc::clone(&e.ty),
            _ => return Ok(Value::Void),
        };
        let Some(sub) = self.user_subscript(&def, index) else {
            return Ok(self.opaque(
                ctx.file,
                span,
                "runtime.unknown-member",
                format!("`{}` has no subscript.", def.name),
            ));
        };
        self.run_subscript(&sub, &def, recv, index, span, ctx)
    }

    fn run_subscript(
        &mut self,
        sub: &SubscriptDef,
        def: &Rc<TypeDef>,
        recv: &Value,
        index: &Value,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let Some(body) = sub
            .decl
            .accessors
            .iter()
            .find(|a| a.kind == AccessorKind::Get)
            .and_then(|a| a.body.as_ref())
        else {
            return Ok(Self::silent_opaque(
                ctx.file,
                span,
                "subscript without getter",
            ));
        };
        let sctx = self.subscript_ctx(sub, def, recv.clone(), index);
        self.enter_call(sub.file, span)?;
        let r = self.exec_body(&body.stmts, &sctx);
        self.leave_call();
        r
    }

    /// Runs a user subscript setter; returns the new `self`.
    pub(crate) fn user_subscript_set(
        &mut self,
        def: &Rc<TypeDef>,
        selfv: Value,
        index: &Value,
        newv: Value,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let Some(sub) = self.user_subscript(def, index) else {
            return Err(self.fault(
                ctx.file,
                span,
                "runtime.fault",
                "No subscript to assign through.",
            ));
        };
        let Some(set) = sub
            .decl
            .accessors
            .iter()
            .find(|a| a.kind == AccessorKind::Set)
        else {
            return Err(self.fault(
                ctx.file,
                span,
                "runtime.fault",
                "Cannot assign through a get-only subscript.",
            ));
        };
        let Some(body) = &set.body else {
            return Ok(selfv);
        };
        let sctx = self.subscript_ctx(&sub, def, selfv, index);
        let pname = set.param.as_ref().map_or("newValue", |p| p.as_str());
        sctx.scope.define(pname, newv);
        self.enter_call(sub.file, span)?;
        let r = self.exec_body(&body.stmts, &sctx);
        self.leave_call();
        r?;
        Ok(sctx.scope.take_here("self").map_or(Value::Void, |(v, _)| v))
    }

    fn subscript_ctx(
        &self,
        sub: &SubscriptDef,
        def: &Rc<TypeDef>,
        selfv: Value,
        index: &Value,
    ) -> Ctx {
        let mut sctx = self.type_ctx(sub.file, Some(Rc::clone(def)));
        sctx.ret = sub.decl.result.as_ref().map(|t| Rc::new(Ty::from_ast(t)));
        sctx.scope.define("self", selfv);
        let values: Vec<Value> = match (index, sub.params.len()) {
            (Value::Tuple(t), n) if t.0.len() == n => t.0.iter().map(|(_, v)| v.clone()).collect(),
            (v, _) => vec![v.clone()],
        };
        for (p, v) in sub.params.iter().zip(values) {
            sctx.scope.define(&p.name, v);
        }
        sctx
    }

    /// Enters a function call (call-depth limit).
    pub(crate) fn enter_call(&mut self, file: crate::program::FileId, span: Span) -> R<()> {
        if self.calls >= self.config.limits.max_calls {
            return Err(self.fault(
                file,
                span,
                "runtime.recursion",
                "Too many nested calls (unbounded recursion?); the view renders as a placeholder.",
            ));
        }
        self.calls += 1;
        Ok(())
    }

    /// Leaves a function call.
    pub(crate) fn leave_call(&mut self) {
        self.calls = self.calls.saturating_sub(1);
    }

    /// Resolves the callee of `recv.name(…)`: methods first, then properties holding closures.
    pub(crate) fn method_of(
        &mut self,
        recv: &Value,
        name: &str,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        match recv {
            Value::Struct(_) | Value::Object(_) | Value::Enum(_) => {
                let def = match recv {
                    Value::Struct(s) => Rc::clone(&s.ty),
                    Value::Object(o) => Rc::clone(&o.ty),
                    Value::Enum(e) => Rc::clone(&e.ty),
                    _ => return Ok(Value::Void),
                };
                if let Some(members) = self.find_instance(&def, name) {
                    if field_of(&def, name).0.is_none() {
                        return self.member_value(recv, &def, &members, name, span, ctx);
                    }
                    // `var items: [Item]` and `func items(in:)` share a base name (different
                    // full names in Swift): a call goes to the method, unless the stored value
                    // is itself a closure.
                    if members.iter().any(|m| matches!(m, Member::Method(_))) {
                        let stored = self.get_member(recv, name, span, ctx, None)?;
                        if matches!(stored, Value::Func(_)) {
                            return Ok(stored);
                        }
                        return self.member_value(recv, &def, &members, name, span, ctx);
                    }
                }
                self.get_member(recv, name, span, ctx, None)
            }
            Value::Native(n)
                if &*n.ty == "URL"
                    && n.recv.is_none()
                    && crate::url::is_method(name)
                    && self.extension_members(recv, name).is_none() =>
            {
                Ok(crate::native::url_method(recv, name))
            }
            Value::Native(_) | Value::Type(_) | Value::Binding(_) | Value::Opaque(_) => {
                self.get_member(recv, name, span, ctx, None)
            }
            _ => {
                if let Some(v) = self.extension_member(recv, name, span, ctx)? {
                    return Ok(v);
                }
                if let Some(builtin) = crate::stdlib::method_name(recv, name) {
                    return Ok(Value::Func(Rc::new(Func::Builtin {
                        name: Rc::from(builtin),
                        recv: Some(recv.clone()),
                    })));
                }
                self.get_member(recv, name, span, ctx, None)
            }
        }
    }

    /// Reads a key path from a value.
    pub(crate) fn apply_keypath(
        &mut self,
        v: &Value,
        kp: &crate::value::KeyPathValue,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let mut cur = v.clone();
        for c in &kp.comps {
            cur = match c {
                PathComp::Member(name) if &**name == "self" => cur,
                PathComp::Member(name) => self.get_member(&cur, name, span, ctx, None)?,
                PathComp::Index(i) => self.subscript_get(&cur, i, span, ctx)?,
                PathComp::Unwrap { forced } => {
                    if cur.is_nil() {
                        if *forced {
                            return Err(self.fault(
                                ctx.file,
                                span,
                                "runtime.fault",
                                "Unexpectedly found nil while unwrapping an Optional value.",
                            ));
                        }
                        return Ok(Value::Nil);
                    }
                    cur
                }
            };
        }
        Ok(cur)
    }
}

/// The key path of a `[keyPath: kp]` subscript index.
pub(crate) fn key_path_index(index: &Value) -> Option<Rc<crate::value::KeyPathValue>> {
    match index {
        Value::Tuple(t) => match t.0.as_slice() {
            [(Some(label), Value::KeyPath(kp))] if &**label == "keyPath" => Some(Rc::clone(kp)),
            _ => None,
        },
        _ => None,
    }
}

/// The subscript of `members` written for the labels of `index`, else the first one.
fn subscript_for(members: &[Member], index: &Value) -> Option<Rc<SubscriptDef>> {
    let mut all = members.iter().filter_map(|m| match m {
        Member::Subscript(s) => Some(s),
        _ => None,
    });
    all.clone()
        .find(|s| takes(s, index))
        .or_else(|| all.next())
        .map(Rc::clone)
}

/// `true` if `sub` takes the argument labels of `index`. A label is part of a call only when
/// the parameter writes it (`subscript(safe index: Int)`, not `subscript(index: Int)`).
fn takes(sub: &SubscriptDef, index: &Value) -> bool {
    let params = &sub.decl.params;
    let label = |p: &swiftpeek_syntax::ast::Param| {
        p.external
            .as_ref()
            .map(|l| l.name.clone())
            .filter(|l| l != "_")
    };
    match index {
        Value::Tuple(t) if t.0.len() == params.len() => params
            .iter()
            .zip(&t.0)
            .all(|(p, (l, _))| label(p).as_deref() == l.as_deref()),
        Value::Tuple(_) => false,
        _ => matches!(params.as_slice(), [p] if label(p).is_none()),
    }
}

/// The member a name without a call means: `var white` next to `func white(brightness:)`.
fn value_first(members: &[Member]) -> Option<&Member> {
    members
        .iter()
        .find(|m| !matches!(m, Member::Method(_)))
        .or_else(|| members.first())
}
