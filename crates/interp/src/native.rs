//! Registry values: SwiftUI views, modifiers, colors, fonts and styles are evaluated to
//! symbolic [`NativeValue`](crate::value::NativeValue)s by matching calls against the API
//! registry; `@Environment` values get deterministic defaults.

use std::rc::Rc;

use swiftpeek_api::{FuncSpec, ParamSpec, StaticMember, Ty};
use swiftpeek_syntax::Span;

use crate::call::{ArgSrc, CallArg};
use crate::interp::{Ctx, Interp, R};
use crate::value::{Func, NativeValue, Str, Value};

/// Registry types that are views even though they are not registry view types themselves.
fn is_view_ty(interp: &Interp, ty: &str) -> bool {
    matches!(
        ty,
        "View" | "TupleView" | "_ConditionalContent" | "EmptyView" | "AnyView" | "some View"
    ) || interp.api.is_view(ty)
}

/// `true` if `v` is a view value.
pub(crate) fn is_view(interp: &Interp, v: &Value) -> bool {
    match v {
        Value::Native(n) => is_view_ty(interp, &n.ty),
        Value::Struct(s) => s.ty.is_view,
        Value::Object(o) => o.ty.is_view,
        Value::Enum(e) => e.ty.is_view,
        _ => false,
    }
}

/// `true` for a parameter whose text a view shows (a title, the content of a `Text`), not a
/// name or an identifier.
fn is_shown_text(ty: &str, p: &ParamSpec) -> bool {
    p.label.is_none()
        && !matches!(ty, "Image" | "Color" | "AsyncImage" | "Font" | "URL")
        && matches!(
            p.ty.unwrap_optional().name(),
            Some("String" | "StringProtocol" | "LocalizedStringKey" | "LocalizedStringResource")
        )
}

/// Modifiers of `View` whose text is a localized one when it is a literal.
fn shows_text(member: &str) -> bool {
    matches!(
        member,
        "navigationTitle"
            | "navigationSubtitle"
            | "navigationBarTitle"
            | "alert"
            | "confirmationDialog"
            | "badge"
            | "help"
            | "accessibilityLabel"
            | "accessibilityHint"
            | "accessibilityValue"
    )
}

/// `houseFill` → `house.fill`, `_1Circle` → `1.circle` (the names of SFSafeSymbols).
fn dotted_symbol(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    let mut last: Option<char> = None;
    for c in name.trim_start_matches('_').chars() {
        let word = c.is_uppercase()
            || last.is_some_and(|l| l.is_ascii_digit() != c.is_ascii_digit() && !l.is_uppercase());
        if word && last.is_some() {
            out.push('.');
        }
        out.extend(c.to_lowercase());
        last = Some(c);
    }
    out
}

impl Interp {
    /// `SFSymbol.houseFill`, when the project does not declare `SFSymbol` itself.
    pub(crate) fn safe_symbol(&mut self, name: &str, span: Span, ctx: &Ctx) -> R<Option<Value>> {
        let Some(def) = self.prog.type_named("SFSymbol").cloned() else {
            return Ok(None);
        };
        if !self.prog.is_prelude(def.file)
            || !name.starts_with(['_']) && !name.starts_with(char::is_lowercase)
        {
            return Ok(None);
        }
        let raw = CallArg::labeled("rawValue", Value::str(&dotted_symbol(name)), span);
        self.construct(
            &crate::value::TypeRef::User(def),
            vec![raw],
            span,
            ctx,
            None,
        )
        .map(Some)
    }

    /// `systemSymbol: .houseFill` (SFSafeSymbols) as the `systemName:` or `systemImage:` it
    /// stands for.
    fn symbol_arguments<'a>(&mut self, args: Vec<CallArg<'a>>, ctx: &Ctx) -> R<Vec<CallArg<'a>>> {
        if !args
            .iter()
            .any(|a| a.label.as_deref() == Some("systemSymbol"))
        {
            return Ok(args);
        }
        let first = args
            .first()
            .is_some_and(|a| a.label.as_deref() == Some("systemSymbol"));
        let symbol = Ty::named("SFSymbol");
        let mut out = Vec::with_capacity(args.len());
        for mut a in args {
            if a.label.as_deref() == Some("systemSymbol")
                && let ArgSrc::Expr(e) = a.src
            {
                let v = self.eval(e, ctx, Some(&symbol))?;
                let raw = match &v {
                    Value::Struct(s) if &*s.ty.name == "SFSymbol" => s.fields.first().cloned(),
                    _ => None,
                };
                a.src = ArgSrc::Value(raw.unwrap_or(v));
                a.label = Some(Rc::from(if first { "systemName" } else { "systemImage" }));
            }
            out.push(a);
        }
        Ok(out)
    }

    /// Calls a registry initializer, function, method, modifier or static method.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn native_call(
        &mut self,
        ty: &str,
        member: &str,
        recv: Option<Value>,
        args: Vec<CallArg<'_>>,
        span: Span,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        let _ = exp;
        let args = self.symbol_arguments(args, ctx)?;
        if ty.is_empty() && matches!(member, "withAnimation" | "withTransaction") {
            let values = self.eval_plain_args(args, ctx)?;
            return match values
                .into_iter()
                .rev()
                .find(|v| matches!(v, Value::Func(_)))
            {
                Some(f) => self.call_func(&f, Vec::new(), span, ctx),
                None => Ok(Value::Void),
            };
        }
        if member == "modifier"
            && let Some(view) = recv.as_ref().filter(|r| is_view(self, r))
        {
            // `.modifier(CardModifier())`: the modifier's `body(content:)` applied to the view.
            let view = view.clone();
            let mut values = self.eval_plain_args(args, ctx)?;
            if values.len() == 1
                && let Some(m) = values.pop()
                && matches!(m, Value::Struct(_) | Value::Object(_) | Value::Enum(_))
            {
                // One that keeps state or reads the environment waits for its place in the
                // tree; the others are only code.
                if m.keeps_state() {
                    let args = vec![(Str::from("modifier"), m)];
                    return Ok(Value::Native(Rc::new(NativeValue {
                        ty: Rc::from("View"),
                        member: Rc::from("modifier"),
                        recv: Some(view),
                        args,
                        site: Some((ctx.file, span)),
                    })));
                }
                let content = CallArg::labeled("content", view, span);
                return self.call_on(None, m, "body", vec![content], span, ctx, None);
            }
            return Ok(view);
        }
        // iOS 17: `Circle().fill(.white).stroke(.blue, lineWidth: 2)`, a styled shape is styled
        // again.
        let styles = |m: &str| matches!(m, "fill" | "stroke" | "strokeBorder");
        let ty = match &recv {
            Some(Value::Native(r)) if styles(member) && styles(&r.member) => "Shape",
            _ => ty,
        };
        let specs: Vec<FuncSpec> = if ty.is_empty() {
            self.api.function(member).to_vec()
        } else if member == "init" {
            self.api.inits(ty).to_vec()
        } else if recv.is_some() {
            self.api.methods(ty, member).into_iter().cloned().collect()
        } else {
            match self.api.static_member(ty, member) {
                Some(StaticMember::Methods { funcs, .. }) => funcs.to_vec(),
                Some(StaticMember::Case { owner, case }) => vec![FuncSpec {
                    name: member.to_owned(),
                    params: case.params.clone().unwrap_or_default(),
                    result: Some(Ty::named(owner)),
                    is_static: true,
                    is_mutating: false,
                }],
                // A static property called like a method: the static method of the same name.
                _ => self.api.static_methods(ty, member).to_vec(),
            }
        };
        let recv_is_view = recv.as_ref().is_some_and(|r| is_view(self, r));
        if specs.is_empty()
            && recv_is_view
            && ty != "View"
            && !self.api.methods("View", member).is_empty()
        {
            // Views the registry has no entry for (`if` content, tuples): `View`'s modifiers.
            return self.native_call("View", member, recv, args, span, ctx, exp);
        }
        if specs.is_empty()
            && member == "init"
            && let Some(name) = self.api.style_name(ty)
        {
            // `InsetGroupedListStyle()`, `SwitchToggleStyle(tint: .red)`: `.insetGrouped`…
            let labels: Vec<Str> = (args.iter())
                .map(|a| a.label.clone().unwrap_or_else(|| Rc::from("")))
                .collect();
            let color = Ty::named("Color");
            let mut values = Vec::with_capacity(args.len());
            for a in args {
                values.push(match a.src {
                    ArgSrc::Value(v) => v,
                    ArgSrc::Closure(c) => self.eval_closure(c, ctx, false),
                    ArgSrc::Expr(e) => self.eval(e, ctx, Some(&color))?,
                });
            }
            let args = labels.into_iter().zip(values).collect();
            return Ok(Value::native(ty, &name, None, args));
        }
        if specs.is_empty() {
            return Ok(self.unknown_native(ty, member, recv, recv_is_view, span, ctx));
        }
        let candidates: Vec<&[ParamSpec]> = specs.iter().map(|s| s.params.as_slice()).collect();
        let Some((i, slots)) = self.choose(&candidates, &args, false, ctx) else {
            let labels: Vec<String> = args
                .iter()
                .map(|a| format!("{}:", a.label.as_deref().unwrap_or("_")))
                .collect();
            let what = if member == "init" {
                ty.to_owned()
            } else {
                format!("{ty}.{member}")
            };
            let message = format!(
                "No overload of `{what}` takes the arguments ({}); it renders as a placeholder.",
                labels.join("")
            );
            // The project declares a method of that name on the type or on `View`
            // (`Text("a").font(size: 12, style: .body)`).
            if let Some(r) = &recv
                && let Some(Value::Func(f)) = self.extension_member(r, member, span, ctx)?
                && matches!(*f, Func::User { .. })
            {
                return self.call_value(&Value::Func(f), args, span, ctx, exp);
            }
            if recv_is_view {
                // An unsupported modifier is ignored: the view keeps rendering.
                self.warn(ctx.file, span, "runtime.unknown-modifier", message);
                return Ok(recv.unwrap_or(Value::Void));
            }
            return Ok(self.opaque(ctx.file, span, "runtime.unknown-member", message));
        };
        let Some(spec) = specs.get(i) else {
            return Ok(Value::Void);
        };
        // `Text("**Hi** \(name)")`: a literal is a `LocalizedStringKey`, whatever the overload.
        let shows = if member == "init" {
            ty == "Tab" || is_view_ty(self, ty)
        } else {
            recv_is_view && shows_text(member)
        };
        let mut params = std::borrow::Cow::Borrowed(&spec.params);
        for (i, (p, slot)) in spec.params.iter().zip(&slots).enumerate() {
            let arg = slot.first().and_then(|&a| args.get(a));
            if shows
                && is_shown_text(ty, p)
                && let Some(ArgSrc::Expr(e)) = arg.map(|a| &a.src)
                && crate::eval::is_localized_text(e)
                && let Some(p) = params.to_mut().get_mut(i)
            {
                p.ty = Ty::named("LocalizedStringKey");
            }
        }
        let bound = self.bind_args(&params, &slots, args, ctx, member == "init")?;
        let mut out: Vec<(Str, Value)> = Vec::new();
        for (p, v) in spec.params.iter().zip(bound.values) {
            if let Some(v) = v {
                // `Button(strings.save)`: an unknown title is still a title.
                let v = if v.is_opaque() && is_shown_text(ty, p) {
                    Value::str(crate::describe::UNKNOWN_TEXT)
                } else {
                    v
                };
                out.push((Rc::from(p.name.as_str()), v));
            }
        }
        if let Some(v) = self.geometry_call(ty, member, recv.as_ref(), &out) {
            return Ok(v);
        }
        if ty == "UIColor"
            && let Some(provider) = out
                .iter()
                .find(|(k, _)| &**k == "dynamicProvider")
                .map(|(_, v)| v.clone())
        {
            out = self.dynamic_color(&provider);
        }
        let result: String = if member == "init" {
            self.api.resolve_name(ty, None).unwrap_or(ty).to_owned()
        } else {
            match &spec.result {
                None if ty == "ScrollViewProxy" => {
                    let arg = |k: &str| out.iter().find(|(n, _)| &**n == k).map(|(_, v)| v);
                    if let Some(id) = arg("id").filter(|v| !matches!(v, Value::Nil)).cloned() {
                        let anchor = arg("anchor").and_then(crate::geometry::unit_point_of);
                        let id = self.identity_key(&id);
                        let reader = match &recv {
                            Some(Value::Native(n)) => match n.arg("reader") {
                                Some(Value::Str(r)) => Some(r.to_string()),
                                _ => None,
                            },
                            _ => None,
                        };
                        self.requests.push(crate::host::HostRequest::ScrollTo {
                            id,
                            anchor,
                            reader,
                        });
                    }
                    return Ok(Value::Void);
                }
                None => {
                    // Void methods (`impactOccurred()`, `dismiss()`) have no effect at
                    // evaluation time.
                    return Ok(Value::Void);
                }
                Some(t) => match t.unwrap_optional() {
                    Ty::Named { name, .. } if name == "Self" => recv
                        .as_ref()
                        .and_then(|r| match r {
                            Value::Native(n) => Some(n.ty.to_string()),
                            _ => None,
                        })
                        .unwrap_or_else(|| ty.to_owned()),
                    Ty::Named { name, .. } => self
                        .api
                        .resolve_name(name, Some(ty))
                        .unwrap_or(name)
                        .to_owned(),
                    _ => ty.to_owned(),
                },
            }
        };
        Ok(Value::native_at(
            &result,
            member,
            recv,
            out,
            (ctx.file, span),
        ))
    }

    fn unknown_native(
        &mut self,
        ty: &str,
        member: &str,
        recv: Option<Value>,
        recv_is_view: bool,
        span: Span,
        ctx: &Ctx,
    ) -> Value {
        if recv_is_view {
            // A modifier of an unsupported module the file imports (`.modelContainer` of
            // SwiftData): known, harmless, ignored.
            let imports = self
                .prog
                .file(ctx.file)
                .map(|u| u.imports.clone())
                .unwrap_or_default();
            let stub = imports.iter().find(|m| {
                swiftpeek_index::modules::stub_in(m, member)
                    .is_some_and(|s| s.kind == swiftpeek_index::modules::StubKind::Modifier)
            });
            if let Some(module) = stub {
                self.diag(
                    ctx.file,
                    span,
                    "runtime.stubbed",
                    swiftpeek_index::Severity::Info,
                    format!(
                        "Modifier `.{member}` ({module}) has no effect in SwiftPeek; it is ignored."
                    ),
                );
            } else {
                self.warn(
                    ctx.file,
                    span,
                    "runtime.unknown-modifier",
                    format!("Modifier `.{member}` is not supported yet; it is ignored."),
                );
            }
            return recv.unwrap_or(Value::Void);
        }
        let what = if member == "init" {
            ty.to_owned()
        } else if ty.is_empty() {
            member.to_owned()
        } else {
            format!("{ty}.{member}")
        };
        self.opaque(
            ctx.file,
            span,
            "runtime.unknown-member",
            format!("`{what}` is not supported yet; it renders as a placeholder."),
        )
    }

    /// `native.name`.
    pub(crate) fn native_member(
        &mut self,
        recv: &Value,
        name: &str,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let Value::Native(n) = recv else {
            return Ok(Value::Void);
        };
        let ty = n.ty.to_string();
        // `ImageResource.Fountain.terracotta`: a namespaced asset folder.
        if ty == crate::interp::ASSET_NAMESPACE {
            let owner = match n.arg("ty") {
                Some(Value::Str(t)) if !t.is_empty() => Some(t.to_string()),
                _ => None,
            };
            if let Some(Value::Str(path)) = n.arg("path")
                && let Some(v) = self.asset_static(owner.as_deref(), &format!("{path}.{name}"))
            {
                return Ok(v);
            }
        }
        if ty == "URL" && n.recv.is_none() {
            if let Some(v) = self.extension_member(recv, name, span, ctx)? {
                return Ok(v);
            }
            if let Some(v) = crate::url::property(n, name) {
                return Ok(v);
            }
            if crate::url::is_method(name) {
                return Ok(url_method(recv, name));
            }
        }
        if crate::foundation::is_foundation_native(&ty) {
            // `extension Bundle { func decode(…) }`.
            if let Some(v) = self.extension_member(recv, name, span, ctx)? {
                return Ok(v);
            }
            if let Some(m) = crate::stdlib::method_name(recv, name)
                && crate::foundation::is_method(&ty, name)
            {
                return Ok(Value::Func(Rc::new(Func::Builtin {
                    name: Rc::from(m.as_str()),
                    recv: Some(recv.clone()),
                })));
            }
            return crate::foundation::call(self, &ty, name, Some(recv), Vec::new(), span, ctx);
        }
        if let Some(v) =
            crate::geometry::member(n, name).or_else(|| self.styled_member(n, recv, name))
        {
            return Ok(v);
        }
        if matches!(name, "isAccessibilitySize" | "isAccessibilityCategory")
            && let Some(rank) = crate::ops::size_category_rank(n)
        {
            // accessibility1 / accessibilityMedium and larger.
            return Ok(Value::Bool(rank >= 7));
        }
        // Stored properties of value types built by the runtime or the program
        // (`CGSize(width:height:).width`, `GeometryProxy.size`).
        if n.member.as_ref() == "init"
            && let Some(a) = n.arg(name)
            && self.api.methods(&ty, name).is_empty()
        {
            return Ok(a.clone());
        }
        if let Some(t) = self.api.property(&ty, name) {
            let result = match t.unwrap_optional() {
                Ty::Named { name: tn, .. } => self
                    .api
                    .resolve_name(tn, Some(&ty))
                    .unwrap_or(tn)
                    .to_owned(),
                _ => ty.clone(),
            };
            return Ok(Value::native(&result, name, Some(recv.clone()), Vec::new()));
        }
        if !self.api.methods(&ty, name).is_empty() {
            return Ok(Value::Func(Rc::new(Func::Native {
                ty: Rc::from(ty.as_str()),
                member: Rc::from(name),
                recv: Some(recv.clone()),
            })));
        }
        if let Some(v) = self.extension_member(recv, name, span, ctx)? {
            return Ok(v);
        }
        if is_view_ty(self, &ty) {
            // Unknown modifier: `native_call` reports it and keeps the view.
            return Ok(Value::Func(Rc::new(Func::Native {
                ty: Rc::from(ty.as_str()),
                member: Rc::from(name),
                recv: Some(recv.clone()),
            })));
        }
        if name == "description" {
            return Ok(Value::str(&crate::describe::description(recv)));
        }
        // `style.timeZone` of a `Date.FormatStyle`: the last one set.
        if &*n.ty == "DateFormatStyle" && matches!(name, "timeZone" | "locale" | "calendar") {
            let mut style = Some(n);
            while let Some(s) = style {
                if &*s.member == name
                    && let Some((_, v)) = s.args.first()
                {
                    return Ok(v.clone());
                }
                style = match &s.recv {
                    Some(Value::Native(r)) => Some(r),
                    _ => None,
                };
            }
            let owner = match name {
                "timeZone" => "TimeZone",
                "locale" => "Locale",
                _ => "Calendar",
            };
            return Ok(Value::native(owner, "current", None, Vec::new()));
        }
        Ok(self.opaque(
            ctx.file,
            span,
            "runtime.unknown-member",
            format!("`{ty}` has no member `{name}`; it renders as a placeholder."),
        ))
    }

    /// Registry members of user types through their registry conformances (`CounterView()
    /// .padding()`, a custom `ShapeStyle`).
    pub(crate) fn conformance_native(
        &self,
        recv: &Value,
        conformances: &[Str],
        is_view: bool,
        name: &str,
    ) -> Option<Value> {
        for c in conformances {
            if self.api.get(c).is_some() && !self.api.methods(c, name).is_empty() {
                return Some(Value::Func(Rc::new(Func::Native {
                    ty: Rc::clone(c),
                    member: Rc::from(name),
                    recv: Some(recv.clone()),
                })));
            }
        }
        is_view.then(|| {
            Value::Func(Rc::new(Func::Native {
                ty: Rc::from("View"),
                member: Rc::from(name),
                recv: Some(recv.clone()),
            }))
        })
    }
}

/// `url.path()`: a method even where a property has the same name.
pub(crate) fn url_method(recv: &Value, name: &str) -> Value {
    Value::Func(Rc::new(Func::Builtin {
        name: Rc::from(format!("URL.{name}")),
        recv: Some(recv.clone()),
    }))
}
