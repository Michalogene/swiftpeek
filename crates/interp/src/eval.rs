//! Expression evaluation.

use std::rc::Rc;

use swiftpeek_api::{StaticMember, Ty};
use swiftpeek_index::modules::stub_in;
use swiftpeek_syntax::Span;
use swiftpeek_syntax::ast::{
    self, Expr, ExprKind, KeyPathComponent, StringSegment, TryKind, TupleElem,
};

use crate::interp::{Ctx, Flow, Interp, R};
use crate::program::TypeDef;
use crate::value::{ClosureFn, Func, KeyPathValue, List, PathComp, RangeValue, TypeRef, Value};

/// `LocalizedStringKey`, `LocalizedStringResource`.
pub(crate) fn is_localized(ty: &Ty) -> bool {
    matches!(
        ty.unwrap_optional().name(),
        Some("LocalizedStringKey" | "LocalizedStringResource")
    )
}

/// Whether the text of a view written `e` is a localized one: a string literal, `.init(title)`,
/// or a choice between two of them. A `String` variable is shown as it is.
pub(crate) fn is_localized_text(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Str(_) => true,
        ExprKind::Tuple(elems) => {
            matches!(&elems[..], [TupleElem { label: None, value }] if is_localized_text(value))
        }
        ExprKind::Ternary {
            then, otherwise, ..
        } => is_localized_text(then) && is_localized_text(otherwise),
        ExprKind::Call(c) => {
            matches!(&c.callee.kind, ExprKind::ImplicitMember(name) if name.as_str() == "init")
        }
        _ => false,
    }
}

/// `true` for expressions that are links of a postfix chain (`a?.b(c)[d]!`).
fn is_chain(kind: &ExprKind) -> bool {
    matches!(
        kind,
        ExprKind::Member { .. }
            | ExprKind::Call(_)
            | ExprKind::Subscript { .. }
            | ExprKind::OptionalChain(_)
            | ExprKind::ForceUnwrap(_)
    )
}

/// `true` for a postfix chain rooted at an implicit member (`.red.opacity(0.5)`).
pub(crate) fn implicit_root(e: &Expr) -> bool {
    let mut cur = e;
    loop {
        cur = match &cur.kind {
            ExprKind::ImplicitMember(_) => return true,
            ExprKind::Member { base, .. }
            | ExprKind::Subscript { base, .. }
            | ExprKind::OptionalChain(base)
            | ExprKind::ForceUnwrap(base) => base,
            ExprKind::Call(c) => &c.callee,
            _ => return false,
        };
    }
}

/// Names of standard-library and Foundation types implemented by the interpreter.
pub(crate) const STD_TYPES: &[&str] = &[
    "Int",
    "Int8",
    "Int16",
    "Int32",
    "Int64",
    "UInt",
    "UInt8",
    "UInt16",
    "UInt32",
    "UInt64",
    "Double",
    "Float",
    "CGFloat",
    "Float32",
    "Float64",
    "TimeInterval",
    "Bool",
    "String",
    "Character",
    "UnicodeScalar",
    "Substring",
    "Array",
    "Dictionary",
    "Set",
    "Optional",
    "Range",
    "ClosedRange",
    "Date",
    "UUID",
    "Calendar",
    "IndexSet",
    "CharacterSet",
    "Never",
    "Void",
    "Any",
    "AnyObject",
    "Error",
    "Locale",
    "TimeZone",
    "DateComponents",
    "Task",
    "State",
    "StateObject",
    "ObservedObject",
    "Bindable",
    "Published",
    "Binding",
    "Double.pi",
    "DispatchQueue",
    "DispatchTime",
    "DispatchWallTime",
    "UserDefaults",
    "NumberFormatter",
    "DateFormatter",
    "Data",
    "Decimal",
    "NSNumber",
    "NSDecimalNumber",
    "NSString",
    "UTF8",
    "UTF16",
    "LocalizedStringResource",
    "AnyHashable",
    "ObjectIdentifier",
    "CaseIterable",
    "Identifiable",
    "Hashable",
    "Equatable",
    "Comparable",
    "Codable",
    "Sendable",
    "StringProtocol",
    "Sequence",
    "Collection",
    "Numeric",
];

/// Operators usable as function values.
const OPERATOR_NAMES: &[&str] = &[
    "+", "-", "*", "/", "%", "<", ">", "<=", ">=", "==", "!=", "&&", "||", "&", "|", "^", "<<",
    ">>", "max", "min",
];

impl Interp {
    /// Evaluates `e` with the contextual type `exp`.
    pub(crate) fn eval(&mut self, e: &Expr, ctx: &Ctx, exp: Option<&Ty>) -> R<Value> {
        self.enter(ctx.file, e.span)?;
        let r = if is_chain(&e.kind) {
            match self.eval_chain(e, ctx, exp) {
                Err(Flow::NilChain) => Ok(Value::Nil),
                r => r,
            }
        } else {
            self.eval_inner(e, ctx, exp)
        };
        self.leave();
        r
    }

    /// Evaluates a link of a postfix chain without catching `nil` short-circuits.
    pub(crate) fn eval_link(&mut self, e: &Expr, ctx: &Ctx, exp: Option<&Ty>) -> R<Value> {
        if !is_chain(&e.kind) {
            return self.eval(e, ctx, exp);
        }
        self.enter(ctx.file, e.span)?;
        let r = self.eval_chain(e, ctx, exp);
        self.leave();
        r
    }

    fn eval_chain(&mut self, e: &Expr, ctx: &Ctx, exp: Option<&Ty>) -> R<Value> {
        match &e.kind {
            ExprKind::Member { base, name } => {
                if matches!(base.kind, ExprKind::Super) {
                    return self.super_member(name.as_str(), e.span, ctx);
                }
                // `.fill.tertiary`: the base of an implicit-member chain is looked up in the
                // contextual type of the whole chain.
                let base_exp = if implicit_root(base) { exp } else { None };
                // `[Product].self`, `[String: Item.ID].self` parse as literals.
                if name.as_str() == "self"
                    && matches!(base.kind, ExprKind::Array(_) | ExprKind::Dict(_))
                    && let Some(ty) = crate::program::type_expr(base)
                {
                    return Ok(self.type_value(&ty, ctx));
                }
                if let Some(v) = self.module_member(base, name.as_str(), e.span, ctx)? {
                    return Ok(v);
                }
                let recv = self.eval_link(base, ctx, base_exp)?;
                self.get_member(&recv, name.as_str(), e.span, ctx, exp)
            }
            ExprKind::Call(call) => self.eval_call(call, e.span, ctx, exp),
            ExprKind::Subscript { base, args } => {
                let recv = self.eval_link(base, ctx, None)?;
                let index = self.subscript_args(args, &recv, None, ctx)?;
                self.subscript_get(&recv, &index, e.span, ctx)
            }
            ExprKind::OptionalChain(base) => {
                let v = self.eval_link(base, ctx, exp)?;
                if v.is_nil() {
                    Err(Flow::NilChain)
                } else {
                    Ok(v)
                }
            }
            ExprKind::ForceUnwrap(base) => {
                let v = self.eval_link(base, ctx, exp)?;
                if v.is_nil() {
                    Err(self.fault(
                        ctx.file,
                        e.span,
                        "runtime.fault",
                        "Unexpectedly found nil while unwrapping an Optional value.",
                    ))
                } else {
                    Ok(v)
                }
            }
            _ => self.eval_inner(e, ctx, exp),
        }
    }

    #[allow(clippy::too_many_lines)]
    fn eval_inner(&mut self, e: &Expr, ctx: &Ctx, exp: Option<&Ty>) -> R<Value> {
        let span = e.span;
        match &e.kind {
            ExprKind::Ident(name) => self.lookup_ident(name, span, ctx, exp),
            ExprKind::SelfRef => Ok(self.self_value(ctx)),
            ExprKind::Super => Ok(self.self_value(ctx)),
            ExprKind::Int(text) => self.int_literal(text, span, ctx, exp),
            ExprKind::Float(text) => Ok(Value::Double(parse_float(text).unwrap_or(f64::NAN))),
            ExprKind::Bool(b) => Ok(Value::Bool(*b)),
            ExprKind::Nil => Ok(Value::Nil),
            ExprKind::Str(lit) => self.eval_string(lit, span, ctx, exp.is_some_and(is_localized)),
            ExprKind::Regex(source) => self.regex_literal(source, span, ctx),
            // Objective-C selectors name a method; nothing calls it here.
            ExprKind::MagicLiteral(name) if name.starts_with("#selector") => {
                Ok(Value::native("Selector", "init", None, Vec::new()))
            }
            ExprKind::MagicLiteral(name) => Ok(self.magic_literal(name, span, ctx)),
            ExprKind::Array(items) => self.eval_array(items, span, ctx, exp),
            ExprKind::Dict(pairs) => self.eval_dict(pairs, span, ctx, exp),
            // An optional chain in parentheses.
            ExprKind::Tuple(elems) if let [TupleElem { label: None, value }] = &elems[..] => {
                self.eval(value, ctx, exp)
            }
            ExprKind::Tuple(elems) => {
                let tys: Option<&Vec<(Option<String>, Ty)>> = match exp.map(Ty::unwrap_optional) {
                    Some(Ty::Tuple(t)) if t.len() == elems.len() => Some(t),
                    _ => None,
                };
                let mut out = Vec::with_capacity(elems.len());
                for (i, el) in elems.iter().enumerate() {
                    let expected = tys.and_then(|t| t.get(i));
                    let v = self.eval(&el.value, ctx, expected.map(|(_, t)| t))?;
                    // `(symbol, color)` returned as `(symbol: String, color: Color)`.
                    let label = (el.label.as_ref().map(|l| l.as_str()))
                        .or_else(|| expected.and_then(|(l, _)| l.as_deref()));
                    out.push((label.map(Rc::from), v));
                }
                Ok(if out.is_empty() {
                    Value::Void
                } else {
                    Value::tuple(out)
                })
            }
            ExprKind::ImplicitMember(name) => self.eval_implicit(name.as_str(), span, ctx, exp),
            ExprKind::Closure(c) => Ok(self.eval_closure(c, ctx, false)),
            ExprKind::Prefix { op, operand } => self.eval_prefix(op, operand, span, ctx, exp),
            ExprKind::Postfix { op, operand } => {
                let _ = self.eval(operand, ctx, None)?;
                Ok(self.opaque(
                    ctx.file,
                    span,
                    "runtime.unsupported",
                    format!("Postfix operator `{op}` is not supported."),
                ))
            }
            ExprKind::InOut(inner) => self.eval(inner, ctx, exp),
            ExprKind::Binary { op, lhs, rhs } => self.eval_binary(op, lhs, rhs, span, ctx, exp),
            ExprKind::Assign { op, target, value } => {
                self.eval_assign(*op, target, value, span, ctx)?;
                Ok(Value::Void)
            }
            ExprKind::Ternary {
                cond,
                then,
                otherwise,
            } => {
                let c = self.eval(cond, ctx, Some(&Ty::named("Bool")))?;
                match c {
                    Value::Bool(true) => self.eval(then, ctx, exp),
                    Value::Bool(false) => self.eval(otherwise, ctx, exp),
                    Value::Opaque(_) => Ok(c),
                    other => Err(self.type_fault(ctx, cond.span, "Bool", &other)),
                }
            }
            ExprKind::Range { start, end, closed } => {
                let bound_ty = match exp.map(Ty::unwrap_optional) {
                    Some(Ty::Named { args, .. }) => args.first().cloned(),
                    _ => None,
                };
                let lower = match start {
                    Some(s) => Some(self.eval(s, ctx, bound_ty.as_ref())?),
                    None => None,
                };
                let lower_ty = lower.as_ref().and_then(crate::ops::ty_of_value);
                let upper = match end {
                    Some(s) => Some(self.eval(s, ctx, lower_ty.as_ref().or(bound_ty.as_ref()))?),
                    None => None,
                };
                let (lower, upper) = crate::ops::promote_bounds(lower, upper);
                Ok(Value::Range(Rc::new(RangeValue {
                    lower,
                    upper,
                    closed: *closed,
                })))
            }
            ExprKind::Cast { expr, kind, ty } => self.eval_cast(expr, *kind, ty, span, ctx),
            ExprKind::Is { expr, ty } => {
                let v = self.eval(expr, ctx, None)?;
                Ok(Value::Bool(self.value_is(
                    &v,
                    &self.concrete(Ty::from_ast(ty), ctx),
                    ctx,
                )))
            }
            ExprKind::Try { kind, expr } => match kind {
                TryKind::Plain => self.eval(expr, ctx, exp),
                TryKind::Optional => match self.eval(expr, ctx, exp) {
                    Err(Flow::Throw(_)) => Ok(Value::Nil),
                    r => r,
                },
                TryKind::Forced => match self.eval(expr, ctx, exp) {
                    Err(Flow::Throw(err)) => Err(self.fault(
                        ctx.file,
                        span,
                        "runtime.fault",
                        format!(
                            "'try!' expression unexpectedly raised an error: {}.",
                            crate::describe::description(&err)
                        ),
                    )),
                    r => r,
                },
            },
            ExprKind::Await(inner) => self.eval(inner, ctx, exp),
            ExprKind::KeyPath(kp) => self.eval_keypath(kp, ctx),
            ExprKind::Macro(m) => self.eval_macro(m, span, ctx),
            ExprKind::If(i) => self.eval_if_expr(i, ctx, exp),
            ExprKind::Switch(s) => self.eval_switch_expr(s, ctx, exp),
            ExprKind::Type(ty) => Ok(self.type_value(&Ty::from_ast(ty), ctx)),
            ExprKind::PackExpansion(inner) | ExprKind::PackElement(inner) => {
                self.eval(inner, ctx, exp)
            }
            ExprKind::Unsupported(kind) => Ok(self.opaque(
                ctx.file,
                span,
                "runtime.unsupported",
                format!("`{kind}` is not supported."),
            )),
            // The syntax error was reported by the parser.
            ExprKind::Error => Ok(Self::silent_opaque(ctx.file, span, "syntax error")),
            ExprKind::Member { .. }
            | ExprKind::Call(_)
            | ExprKind::Subscript { .. }
            | ExprKind::OptionalChain(_)
            | ExprKind::ForceUnwrap(_) => self.eval_chain(e, ctx, exp),
        }
    }

    /// A type mismatch fault.
    pub(crate) fn type_fault(&self, ctx: &Ctx, span: Span, expected: &str, got: &Value) -> Flow {
        self.fault(
            ctx.file,
            span,
            "runtime.type-mismatch",
            format!(
                "Expected a value of type {expected}, got {}.",
                got.type_name()
            ),
        )
    }

    /// `SwiftUI.Font`, `Swift.max`: a name of a system module written with the module.
    pub(crate) fn module_member(
        &mut self,
        base: &Expr,
        name: &str,
        span: Span,
        ctx: &Ctx,
    ) -> R<Option<Value>> {
        let ExprKind::Ident(module) = &base.kind else {
            return Ok(None);
        };
        if !is_system_module(module)
            || ctx.scope.lookup(module).is_some()
            || self.find_user_type(module, ctx).is_some()
        {
            return Ok(None);
        }
        // Looked up from outside any type of the project: nested homonyms do not count.
        let outside = self.file_ctx(ctx.file);
        if let Some(def) = self.prog.types.get(name)
            && !def.declared
        {
            return Ok(Some(Value::Type(TypeRef::Named(Rc::from(name)))));
        }
        if let Some(resolved) = self.api.resolve_name(name, None) {
            return Ok(Some(Value::Type(TypeRef::Named(Rc::from(resolved)))));
        }
        self.lookup_ident(name, span, &outside, None).map(Some)
    }

    /// `self` in the current context (the type itself in static code).
    pub(crate) fn self_value(&self, ctx: &Ctx) -> Value {
        if let Some((v, _)) = ctx.scope.lookup("self") {
            return v;
        }
        match &ctx.ty {
            Some(t) => Value::Type(TypeRef::User(Rc::clone(t))),
            None => Value::Void,
        }
    }

    fn int_literal(&mut self, text: &str, span: Span, ctx: &Ctx, exp: Option<&Ty>) -> R<Value> {
        let Some(n) = parse_int(text) else {
            // Too large for Int: a floating-point context may still take it.
            if exp.is_some_and(Ty::is_float) {
                return Ok(Value::Double(parse_float(text).unwrap_or(f64::INFINITY)));
            }
            if let Some(u) = parse_uint(text) {
                return Ok(Value::UInt(u));
            }
            return Err(self.fault(
                ctx.file,
                span,
                "runtime.fault",
                format!("Integer literal '{text}' overflows Int."),
            ));
        };
        if exp.is_some_and(Ty::is_float) {
            #[allow(clippy::cast_precision_loss)]
            return Ok(Value::Double(n as f64));
        }
        Ok(Value::Int(n))
    }

    fn magic_literal(&mut self, name: &str, span: Span, ctx: &Ctx) -> Value {
        let unit = self.prog.file(ctx.file);
        match name.trim_start_matches('#') {
            "file" | "fileID" | "filePath" => Value::str(unit.map_or("", |u| u.key.as_str())),
            "line" => Value::Int(unit.map_or(0, |u| i64::from(u.parsed.range(span).start.line))),
            "column" => {
                Value::Int(unit.map_or(0, |u| i64::from(u.parsed.range(span).start.column)))
            }
            "function" => Value::str(""),
            "dsohandle" => Value::Void,
            other => self.opaque(
                ctx.file,
                span,
                "runtime.unsupported",
                format!("`#{other}` is not supported."),
            ),
        }
    }

    /// A string literal. A `localized` one (`LocalizedStringKey`) is read as Markdown, writes its
    /// numbers for the reader (`12,345`) and keeps the texts it holds (`\(Text("4").bold())`).
    fn eval_string(
        &mut self,
        lit: &ast::StringLit,
        span: Span,
        ctx: &Ctx,
        localized: bool,
    ) -> R<Value> {
        let mut values: Vec<String> = Vec::new();
        let mut out = String::new();
        for seg in &lit.segments {
            match seg {
                StringSegment::Text(t) => out.push_str(t),
                StringSegment::Interpolation(args) if localized => {
                    let mut value = String::new();
                    if !self.localized_value(args, span, ctx, &mut value)? {
                        self.interpolate(args, span, ctx, &mut value)?;
                    }
                    self.check_str(out.len() + value.len(), ctx.file, span)?;
                    match crate::markdown::value_mark(values.len()) {
                        Some(mark) => {
                            out.push(mark);
                            values.push(value);
                        }
                        None => out.push_str(&value),
                    }
                }
                StringSegment::Interpolation(args) => {
                    self.interpolate(args, span, ctx, &mut out)?;
                    self.check_str(out.len(), ctx.file, span)?;
                }
            }
        }
        if localized {
            out = crate::markdown::localized(&out, &values);
            self.check_str(out.len(), ctx.file, span)?;
        }
        Ok(Value::str(&out))
    }

    /// An interpolation of a localized text that is not written as in a `String`: numbers, and
    /// what a `Text` shows by itself. `false`: it is written the same.
    fn localized_value(
        &mut self,
        args: &[ast::Arg],
        span: Span,
        ctx: &Ctx,
        out: &mut String,
    ) -> R<bool> {
        let label = |i: usize| {
            args.get(i)
                .and_then(|a| a.label.as_ref())
                .map(|l| l.name.as_str())
        };
        // `\(date, style: .relative)`, `\(timerInterval: start...end)`: `Text` has the same.
        if label(0) == Some("timerInterval") || label(1) == Some("style") {
            let args = args.iter().map(crate::call::CallArg::expr).collect();
            let text = self.native_call("Text", "init", None, args, span, ctx, None)?;
            match self.inline_text(&text) {
                Some(c) => out.push(c),
                None => out.push_str(crate::describe::UNKNOWN_TEXT),
            }
            return Ok(true);
        }
        if args.len() != 1 {
            return Ok(false);
        }
        let Some(first) = args.first() else {
            return Ok(false);
        };
        let v = self.eval(&first.value, ctx, None)?;
        if let Some(c) = self.inline_image(&v).or_else(|| self.inline_text(&v)) {
            out.push(c);
            return Ok(true);
        }
        match &v {
            Value::Opaque(_) => out.push_str(crate::describe::UNKNOWN_TEXT),
            Value::Int(_) => {
                out.push_str(&crate::foundation::format_number_default(self.locale(), &v))
            }
            // `%lf`.
            Value::Double(d) => {
                let d = crate::foundation::decimal(*d, 6, 6, true);
                out.push_str(&self.locale().number(&d));
            }
            _ => out.push_str(&self.describe(&v, ctx, span)?),
        }
        Ok(true)
    }

    /// An interpolation of a string literal.
    fn interpolate(&mut self, args: &[ast::Arg], span: Span, ctx: &Ctx, out: &mut String) -> R<()> {
        let Some(first) = args.first() else {
            return Ok(());
        };
        let v = self.eval(&first.value, ctx, None)?;
        if v.is_opaque() {
            // The rest of the text is still worth showing.
            out.push_str(crate::describe::UNKNOWN_TEXT);
            return Ok(());
        }
        if let Some(c) = self.inline_image(&v) {
            out.push(c);
            return Ok(());
        }
        let spec = args
            .iter()
            .skip(1)
            .find(|a| a.label.as_ref().is_some_and(|l| l.name == "specifier"));
        if let Some(spec) = spec {
            let fmt = self.eval(&spec.value, ctx, None)?;
            let fmt = match &fmt {
                Value::Str(s) => s.to_string(),
                _ => "%@".to_owned(),
            };
            out.push_str(&crate::format::sprintf(&fmt, &[v]));
        } else if let Some(fmt) = args
            .iter()
            .skip(1)
            .find(|a| a.label.as_ref().is_some_and(|l| l.name == "format"))
        {
            let style = self.eval(&fmt.value, ctx, Some(&Ty::named("FormatStyle")))?;
            out.push_str(&self.format_with_style(&v, &style));
        } else {
            out.push_str(&self.describe(&v, ctx, span)?);
        }
        Ok(())
    }

    /// The textual description of `v`, honouring a user `description` property.
    pub(crate) fn describe(&mut self, v: &Value, ctx: &Ctx, span: Span) -> R<String> {
        let def = match v {
            Value::Struct(s) => Some(Rc::clone(&s.ty)),
            Value::Object(o) => Some(Rc::clone(&o.ty)),
            Value::Enum(e) => Some(Rc::clone(&e.ty)),
            _ => None,
        };
        if let Some(def) = def
            && self.find_instance(&def, "description").is_some()
        {
            let d = self.get_member(v, "description", span, ctx, None)?;
            if let Value::Str(s) = d {
                return Ok(s.to_string());
            }
        }
        Ok(crate::describe::description(v))
    }

    /// `[.withFullDate, .withTimeZone]` of an option set: one value with the bits of all.
    fn eval_options(
        &mut self,
        items: &[Expr],
        def: &Rc<TypeDef>,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let ty = Ty::named(&def.name);
        let mut bits = 0;
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            let v = self.eval(item, ctx, Some(&ty))?;
            if let Value::Int(raw) = crate::codable::field(&v, "rawValue") {
                bits |= raw;
            }
            out.push(v);
        }
        if out.iter().any(|v| !matches!(v, Value::Struct(_))) {
            return Ok(Value::array(out));
        }
        let raw = crate::call::CallArg::labeled("rawValue", Value::Int(bits), span);
        self.construct_user(def, vec![raw], span, ctx)
    }

    fn eval_array(&mut self, items: &[Expr], span: Span, ctx: &Ctx, exp: Option<&Ty>) -> R<Value> {
        if let Some(Ty::Named { name, .. }) = exp.map(Ty::unwrap_optional)
            && name != "Set"
            && let Some(def) = self.find_user_type(name, ctx)
            && def.declared
            && def.conforms_to("OptionSet")
            && !def.is_protocol()
        {
            return self.eval_options(items, &def, span, ctx);
        }
        let alias = match exp.map(Ty::unwrap_optional) {
            Some(Ty::Named { name, .. }) => self
                .find_alias(name, ctx)
                .filter(|t| matches!(t, Ty::Array(_))),
            _ => None,
        };
        let (elem, is_set) = match alias.as_ref().or(exp).map(Ty::unwrap_optional) {
            Some(Ty::Array(t)) => (Some((**t).clone()), false),
            Some(Ty::Named { name, args }) if name == "Set" || name == "IndexSet" => {
                (args.first().cloned().or(Some(Ty::named("Int"))), true)
            }
            Some(Ty::Named { name, .. })
                if name.ends_with("Set") || name.ends_with("Components") =>
            {
                (
                    Some(Ty::Named {
                        name: name.clone(),
                        args: Vec::new(),
                    }),
                    false,
                )
            }
            _ => (None, false),
        };
        self.check_len(items.len(), ctx.file, span)?;
        let mut out = Vec::with_capacity(items.len());
        let mut inferred: Option<Ty> = elem;
        for item in items {
            let v = self.eval(item, ctx, inferred.as_ref())?;
            if inferred.is_none() {
                inferred = crate::ops::ty_of_value(&v);
            }
            out.push(v);
        }
        // `[1, 2.5]` is `[Double]`.
        if out.iter().any(|v| matches!(v, Value::Double(_))) {
            for v in &mut out {
                if let Value::Int(i) = v {
                    #[allow(clippy::cast_precision_loss)]
                    let d = *i as f64;
                    *v = Value::Double(d);
                }
            }
        }
        if is_set {
            let mut unique: Vec<Value> = Vec::with_capacity(out.len());
            for v in out {
                if !unique.iter().any(|u| crate::value::values_equal(u, &v)) {
                    unique.push(v);
                }
            }
            return Ok(Value::Set(Rc::new(List(unique))));
        }
        Ok(Value::array(out))
    }

    fn eval_dict(
        &mut self,
        pairs: &[(Expr, Expr)],
        span: Span,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        // `metadata: [:]` of type `Store.Metadata`, an alias of a dictionary.
        let alias = match exp.map(Ty::unwrap_optional) {
            Some(Ty::Named { name, .. }) => self.find_alias(name, ctx),
            _ => None,
        };
        let (kt, vt) = match alias.as_ref().or(exp).map(Ty::unwrap_optional) {
            Some(Ty::Dict(k, v)) => (Some((**k).clone()), Some((**v).clone())),
            _ => (None, None),
        };
        self.check_len(pairs.len(), ctx.file, span)?;
        let mut dict = crate::value::Dict::default();
        for (k, v) in pairs {
            let key = self.eval(k, ctx, kt.as_ref())?;
            let value = self.eval(v, ctx, vt.as_ref())?;
            dict.insert(key, value);
        }
        Ok(Value::Dict(Rc::new(dict)))
    }

    /// A closure value capturing the current scope.
    pub(crate) fn eval_closure(&mut self, c: &ast::Closure, ctx: &Ctx, builder: bool) -> Value {
        let code = self.closure_code(ctx.file, c);
        // Capture-list values are copied now (`[count] in`, `[x = y] in`); `self` keeps its
        // usual meaning (`[weak self]`).
        let env = if c.captures.iter().any(|cap| cap.name.as_str() != "self") {
            let scope = crate::value::Scope::child(&ctx.scope);
            for cap in c.captures.iter().filter(|cap| cap.name.as_str() != "self") {
                let v = match &cap.value {
                    Some(e) => self
                        .eval(e, ctx, None)
                        .unwrap_or_else(|_| Self::silent_opaque(ctx.file, e.span, "capture")),
                    None => match ctx.scope.lookup(cap.name.as_str()) {
                        Some((v, true)) => self
                            .binding_get(&v, ctx.file, cap.name.span)
                            .unwrap_or_else(|_| {
                                Self::silent_opaque(ctx.file, cap.name.span, "capture")
                            }),
                        Some((v, false)) => v,
                        // Globals, properties of `self`, statics.
                        None => self
                            .lookup_ident(cap.name.as_str(), cap.name.span, ctx, None)
                            .unwrap_or_else(|_| {
                                Self::silent_opaque(ctx.file, cap.name.span, "capture")
                            }),
                    },
                };
                scope.define(cap.name.as_str(), v);
            }
            scope
        } else {
            Rc::clone(&ctx.scope)
        };
        Value::Func(Rc::new(Func::Closure(ClosureFn {
            code,
            env,
            file: ctx.file,
            builder,
            self_ty: ctx.ty.clone(),
            result: None,
        })))
    }

    fn eval_keypath(&mut self, kp: &ast::KeyPath, ctx: &Ctx) -> R<Value> {
        let mut comps = Vec::new();
        for c in &kp.components {
            comps.push(match c {
                KeyPathComponent::Property(name) => PathComp::Member(Rc::from(name.as_str())),
                KeyPathComponent::OptionalChain => PathComp::Unwrap { forced: false },
                KeyPathComponent::ForceUnwrap => PathComp::Unwrap { forced: true },
                KeyPathComponent::Subscript(args) => {
                    let mut values = Vec::new();
                    for a in args {
                        values.push(self.eval(&a.value, ctx, None)?);
                    }
                    PathComp::Index(match values.len() {
                        1 => values.pop().unwrap_or(Value::Void),
                        _ => Value::array(values),
                    })
                }
            });
        }
        Ok(Value::KeyPath(Rc::new(KeyPathValue {
            root: kp
                .root
                .as_ref()
                .and_then(ast::Type::dotted_name)
                .map(|n| Rc::from(n.as_str())),
            comps,
        })))
    }

    fn eval_macro(&mut self, m: &ast::MacroExpansion, span: Span, ctx: &Ctx) -> R<Value> {
        match m.name.as_str() {
            "file" | "fileID" | "filePath" | "line" | "column" | "function" => {
                Ok(self.magic_literal(m.name.as_str(), span, ctx))
            }
            "Preview" => Ok(Value::Void),
            "warning" | "error" => Ok(Value::Void),
            // The checked literal of several macro packages (Foundation has none): the URL itself, not
            // an optional.
            "URL" => {
                let Some(arg) = m.args.first() else {
                    return Ok(Value::Nil);
                };
                let text = self.eval(&arg.value, ctx, Some(&Ty::named("String")))?;
                let args = vec![crate::call::CallArg::labeled("string", text, span)];
                self.construct_named_system("URL", args, span, ctx)
            }
            "Predicate" | "Expression" => {
                let Some(body) = m.trailing.first() else {
                    return Ok(Value::Nil);
                };
                let f = self.eval_closure(&body.closure, ctx, false);
                let model = m.generic_args.first().map(Ty::from_ast).or_else(|| {
                    let first = body.closure.params.as_ref()?.first()?;
                    first.ty.as_ref().map(Ty::from_ast)
                });
                let predicate = self.prelude_value("Predicate", vec![("", f)], span, ctx)?;
                Ok(match model {
                    Some(ty) => self.with_type(predicate, self.resolve_type(&ty, ctx)),
                    None => predicate,
                })
            }
            "colorLiteral" | "imageLiteral" | "fileLiteral" | "selector" | "keyPath" => Ok(self
                .opaque(
                    ctx.file,
                    span,
                    "runtime.unsupported",
                    format!("`#{}` is not supported.", m.name.name),
                )),
            other => Ok(self.opaque(
                ctx.file,
                span,
                "runtime.unsupported",
                format!("Macro `#{other}` is not supported."),
            )),
        }
    }

    fn eval_cast(
        &mut self,
        expr: &Expr,
        kind: ast::CastKind,
        ty: &ast::Type,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let target = self.concrete(Ty::from_ast(ty), ctx);
        let v = self.eval(expr, ctx, Some(&target))?;
        let v = crate::ops::coerce(v, &target);
        match kind {
            ast::CastKind::Plain => Ok(v),
            ast::CastKind::Optional => Ok(if self.value_is(&v, &target, ctx) {
                v
            } else {
                Value::Nil
            }),
            ast::CastKind::Forced => {
                if self.value_is(&v, &target, ctx) {
                    Ok(v)
                } else {
                    Err(self.fault(
                        ctx.file,
                        span,
                        "runtime.fault",
                        format!(
                            "Could not cast a value of type {} to {target}.",
                            v.type_name()
                        ),
                    ))
                }
            }
        }
    }

    /// `value is T`.
    pub(crate) fn value_is(&self, v: &Value, ty: &Ty, ctx: &Ctx) -> bool {
        match ty {
            Ty::Any => !v.is_nil(),
            Ty::Optional(inner) => v.is_nil() || self.value_is(v, inner, ctx),
            Ty::Array(_) => matches!(v, Value::Array(_)),
            Ty::Dict(..) => matches!(v, Value::Dict(_)),
            Ty::Tuple(_) => matches!(v, Value::Tuple(_)),
            Ty::Func { .. } => matches!(v, Value::Func(_)),
            Ty::Named { name, .. } => {
                let name = name.strip_prefix("Swift.").unwrap_or(name);
                match v {
                    Value::Int(_) => {
                        swiftpeek_api::is_int_name(name)
                            || is_numeric_protocol(name)
                            || name == "NSNumber"
                    }
                    Value::Double(_) => {
                        swiftpeek_api::is_float_name(name)
                            || is_numeric_protocol(name)
                            || name == "NSNumber"
                    }
                    Value::Decimal(_) => {
                        matches!(name, "Decimal" | "NSDecimalNumber" | "NSNumber")
                            || is_numeric_protocol(name)
                    }
                    Value::Data(_) => matches!(name, "Data" | "NSData" | "Hashable" | "Equatable"),
                    Value::Str(_) => matches!(
                        name,
                        "String"
                            | "NSString"
                            | "Character"
                            | "Substring"
                            | "StringProtocol"
                            | "Hashable"
                            | "Equatable"
                            | "Comparable"
                            | "CustomStringConvertible"
                    ),
                    Value::Bool(_) => {
                        matches!(name, "Bool" | "NSNumber" | "Hashable" | "Equatable")
                    }
                    Value::Array(_) => matches!(name, "Array" | "Sequence" | "Collection"),
                    Value::Set(_) => matches!(name, "Set" | "Sequence" | "Collection"),
                    Value::Dict(_) => matches!(name, "Dictionary" | "Sequence" | "Collection"),
                    Value::Date(_) => matches!(name, "Date" | "Comparable" | "Hashable"),
                    Value::Uuid(_) => matches!(name, "UUID" | "Hashable"),
                    Value::Struct(s) => self.type_matches(&s.ty, name, ctx),
                    Value::Object(o) => self.type_matches(&o.ty, name, ctx),
                    Value::Enum(e) => self.type_matches(&e.ty, name, ctx),
                    Value::Native(n) => &*n.ty == name || self.api.conforms_to(&n.ty, name),
                    Value::Binding(_) => name == "Binding",
                    Value::Range(r) => match (&r.lower, &r.upper) {
                        (Some(_), None) => name == "PartialRangeFrom",
                        (None, _) if r.closed => name == "PartialRangeThrough",
                        (None, _) => name == "PartialRangeUpTo",
                        _ if r.closed => name == "ClosedRange",
                        _ => name == "Range",
                    },
                    _ => false,
                }
            }
        }
    }

    fn type_matches(&self, def: &Rc<TypeDef>, name: &str, ctx: &Ctx) -> bool {
        if def.conforms_to(name) {
            return true;
        }
        if let Some(target) = self.find_user_type(name, ctx) {
            if Rc::ptr_eq(&target, def) || def.conforms_to(&target.name) {
                return true;
            }
            // Superclass chain.
            let mut current = def.superclass.clone();
            while let Some(s) = current {
                if *s == *target.name {
                    return true;
                }
                current = self.prog.types.get(&s).and_then(|t| t.superclass.clone());
            }
        }
        false
    }

    /// A type as a value.
    pub(crate) fn type_value(&self, ty: &Ty, ctx: &Ctx) -> Value {
        Value::Type(self.resolve_type(ty, ctx))
    }

    /// The type a generic parameter stands for in `ctx` (`value as? T`); other types as they
    /// are.
    pub(crate) fn concrete(&self, ty: Ty, ctx: &Ctx) -> Ty {
        fn of(t: &TypeRef, depth: u8) -> Ty {
            let arg = |a: &crate::value::AppliedType, i: usize| {
                let t = a.args.get(i).filter(|_| depth < 32);
                Box::new(t.map_or(Ty::Any, |t| of(t, depth + 1)))
            };
            match t {
                TypeRef::Applied(a) => match a.base.name() {
                    "Array" => Ty::Array(arg(a, 0)),
                    "Dictionary" => Ty::Dict(arg(a, 0), arg(a, 1)),
                    "Optional" => Ty::Optional(arg(a, 0)),
                    _ => of(&a.base, depth + 1),
                },
                t if t.name() == "Any" => Ty::Any,
                t => Ty::Named {
                    name: t.name().to_owned(),
                    args: Vec::new(),
                },
            }
        }
        if let Ty::Named { name, args } = &ty
            && args.is_empty()
            && self.prog.scoped_names.contains(name.as_str())
            && let Some((Value::Type(t), _)) = ctx.scope.lookup(name)
        {
            return of(&t, 0);
        }
        ty
    }

    /// `ty` written in `ctx`, resolved with its arguments.
    pub(crate) fn resolve_type(&self, ty: &Ty, ctx: &Ctx) -> TypeRef {
        let applied = |base: TypeRef, args: &[&Ty]| {
            TypeRef::Applied(Rc::new(crate::value::AppliedType {
                base,
                args: args.iter().map(|t| self.resolve_type(t, ctx)).collect(),
            }))
        };
        let named = |n: &str| TypeRef::Named(Rc::from(n));
        match ty {
            Ty::Named { name, args } => {
                let base = self.type_ref(name, ctx);
                let keeps = !args.is_empty()
                    && match &base {
                        TypeRef::User(_) => true,
                        TypeRef::Named(n) => {
                            matches!(&**n, "Array" | "Set" | "Dictionary" | "Optional")
                        }
                        TypeRef::Applied(_) => false,
                    };
                if keeps {
                    applied(base, &args.iter().collect::<Vec<_>>())
                } else {
                    base
                }
            }
            Ty::Array(t) => applied(named("Array"), &[&**t]),
            Ty::Dict(k, v) => applied(named("Dictionary"), &[&**k, &**v]),
            Ty::Optional(t) => applied(named("Optional"), &[&**t]),
            _ => named("Any"),
        }
    }

    /// Resolves a type name to a project type or a named (standard / registry) type.
    pub(crate) fn type_ref(&self, name: &str, ctx: &Ctx) -> TypeRef {
        // Generic parameters and local types, with their arguments.
        if self.prog.scoped_names.contains(name)
            && let Some((Value::Type(t), _)) = ctx.scope.lookup(name)
        {
            return t;
        }
        match self.find_user_type(name, ctx) {
            Some(def) if def.declared => TypeRef::User(def),
            _ => {
                match self.find_alias(name, ctx) {
                    Some(Ty::Named { name: target, args }) if target != name => {
                        return if args.is_empty() {
                            self.type_ref(&target, ctx)
                        } else {
                            self.resolve_type(&Ty::Named { name: target, args }, ctx)
                        };
                    }
                    // `typealias Catalog = [String: [Product]]`.
                    Some(ty @ (Ty::Array(_) | Ty::Dict(..) | Ty::Optional(_))) => {
                        return self.resolve_type(&ty, ctx);
                    }
                    _ => {}
                }
                let plain = strip_module(name);
                let resolved = self.api.resolve_name(plain, None).unwrap_or(plain);
                TypeRef::Named(Rc::from(resolved))
            }
        }
    }

    /// Finds a type of the project from a name written in `ctx` (nested types first).
    pub(crate) fn find_user_type(&self, name: &str, ctx: &Ctx) -> Option<Rc<TypeDef>> {
        let plain = strip_module(name);
        if plain.len() != name.len() {
            // `SwiftUI.Color` inside a type that declares its own `Color`.
            return self.prog.types.get(plain).filter(|t| !t.declared).cloned();
        }
        if name == "Self" {
            return match self.self_value(ctx) {
                Value::Struct(s) => Some(Rc::clone(&s.ty)),
                Value::Object(o) => Some(Rc::clone(&o.ty)),
                Value::Enum(e) => Some(Rc::clone(&e.ty)),
                _ => ctx.ty.clone(),
            };
        }
        // Local types and generic parameters are bound in the scope of the body.
        let (head, rest) = name
            .split_once('.')
            .map_or((name, None), |(h, r)| (h, Some(r)));
        if self.prog.scoped_names.contains(head)
            && let Some((Value::Type(t), _)) = ctx.scope.lookup(head)
            && let TypeRef::User(def) = t.base()
        {
            let def = Rc::clone(def);
            return match rest {
                None => Some(def),
                Some(rest) => {
                    let full = format!("{}.{rest}", def.name);
                    self.prog.types.get(full.as_str()).cloned()
                }
            };
        }
        let mut scope_ty = ctx.ty.clone();
        while let Some(t) = scope_ty {
            let nested = format!("{}.{name}", t.name);
            if let Some(found) = self.prog.types.get(nested.as_str()) {
                return Some(Rc::clone(found));
            }
            if let Some(Ty::Named { name: target, .. }) = self.prog.aliases.get(nested.as_str())
                && target != name
            {
                return self.find_user_type(&target.clone(), ctx);
            }
            scope_ty = t
                .parent
                .as_ref()
                .and_then(|p| self.prog.types.get(p).cloned());
        }
        if let Some(found) = self.prog.type_in(name, ctx.file) {
            return Some(Rc::clone(found));
        }
        if let Some(Ty::Named { name: target, .. }) = self.prog.alias_in(name, ctx.file)
            && target != name
        {
            return self
                .prog
                .type_in(strip_module(target), ctx.file)
                .or_else(|| self.without_module(target, ctx))
                .cloned();
        }
        self.without_module(name, ctx).cloned()
    }

    /// `PocketCastsServer.ThemeType`: the type `ThemeType` of another module of the project
    /// (every module is one program here), when nothing else is named like the module.
    fn without_module(&self, name: &str, ctx: &Ctx) -> Option<&Rc<TypeDef>> {
        let (module, rest) = name.split_once('.')?;
        if self.prog.type_in(module, ctx.file).is_some()
            || self.prog.alias_in(module, ctx.file).is_some()
            || self.api.get(module).is_some()
            || STD_TYPES.contains(&module)
        {
            return None;
        }
        self.prog.type_in(rest, ctx.file).filter(|t| t.declared)
    }

    /// The type alias `name` written in `ctx` (nested ones first).
    pub(crate) fn find_alias(&self, name: &str, ctx: &Ctx) -> Option<Ty> {
        let mut scope_ty = ctx.ty.clone();
        while let Some(t) = scope_ty {
            if let Some(ty) = self.prog.aliases.get(format!("{}.{name}", t.name).as_str()) {
                return Some(ty.clone());
            }
            scope_ty = t
                .parent
                .as_ref()
                .and_then(|p| self.prog.types.get(p).cloned());
        }
        self.prog.alias_in(name, ctx.file).cloned()
    }

    /// Resolves an identifier.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn lookup_ident(
        &mut self,
        name: &str,
        span: Span,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        if let Some((v, wrapped)) = ctx.scope.lookup(name) {
            return if wrapped {
                self.binding_get(&v, ctx.file, span)
            } else {
                Ok(v)
            };
        }
        let selfv = ctx.scope.lookup("self").map(|(v, _)| v);
        if let Some(rest) = name.strip_prefix('$') {
            if let Some((v, true)) = ctx.scope.lookup(rest) {
                return Ok(v);
            }
            if let Some(s) = &selfv
                && let Some(b) = self.projected_value(s, rest, span, ctx)?
            {
                return Ok(b);
            }
        }
        if let Some(rest) = name.strip_prefix('_')
            && let Some(s) = &selfv
            && let Some(raw) = self.raw_storage(s, rest)
        {
            return Ok(raw);
        }
        // Implicit `self`.
        if let Some(s) = &selfv {
            match s {
                Value::Type(t) => {
                    if let Some(v) = self.static_member(t, name, span, ctx, exp)? {
                        return Ok(v);
                    }
                }
                _ => {
                    if self.has_instance_member(s, name) {
                        return self.get_member(s, name, span, ctx, exp);
                    }
                    // `horizontalSizeClass` in an extension of `EnvironmentValues`.
                    if matches!(s, Value::Struct(s) if &*s.ty.name == "EnvironmentValues")
                        && let Some(v) = self.device_value(name)
                    {
                        return Ok(v);
                    }
                }
            }
        }
        // Static members and nested types of the enclosing types.
        let mut scope_ty = ctx.ty.clone();
        while let Some(t) = scope_ty {
            if (t.statics.contains_key(name) || t.case(name).is_some())
                && let Some(v) =
                    self.static_member(&TypeRef::User(Rc::clone(&t)), name, span, ctx, exp)?
            {
                return Ok(v);
            }
            scope_ty = t
                .parent
                .as_ref()
                .and_then(|p| self.prog.types.get(p).cloned());
        }
        if name == "Self"
            && let Some(def) = self.find_user_type("Self", ctx)
        {
            return Ok(Value::Type(TypeRef::User(def)));
        }
        // Project globals.
        if let Some(key) = self.prog.var_key(name, ctx.file) {
            return self.read_global(&key, span, ctx);
        }
        if let Some(defs) = self.prog.funcs.get(name) {
            return Ok(Value::Func(Rc::new(Func::User {
                defs: Rc::from(defs.clone().into_boxed_slice()),
                recv: None,
                env: None,
            })));
        }
        if let Some(def) = self.find_user_type(name, ctx)
            && def.declared
        {
            return Ok(Value::Type(TypeRef::User(def)));
        }
        if let Some(ty) = self.find_alias(name, ctx) {
            return Ok(self.type_value(&ty, ctx));
        }
        // Standard library, Foundation, registry.
        if OPERATOR_NAMES.contains(&name) && !name.chars().all(char::is_alphanumeric) {
            return Ok(Value::Func(Rc::new(Func::Operator(Rc::from(name)))));
        }
        if crate::stdlib::is_global_builtin(name) {
            return Ok(Value::Func(Rc::new(Func::Builtin {
                name: Rc::from(name),
                recv: None,
            })));
        }
        // The `CodingKeys` the compiler synthesizes for a type that does not declare them.
        if STD_TYPES.contains(&name) || name == "CodingKeys" {
            return Ok(Value::Type(TypeRef::Named(Rc::from(name))));
        }
        if let Some(resolved) = self.api.resolve_name(strip_module(name), None) {
            return Ok(Value::Type(TypeRef::Named(Rc::from(resolved))));
        }
        if !self.api.function(name).is_empty() {
            return Ok(Value::Func(Rc::new(Func::Native {
                ty: Rc::from(""),
                member: Rc::from(name),
                recv: None,
            })));
        }
        Ok(self.unknown_symbol(name, span, ctx))
    }

    /// A placeholder for an unknown name (stubbed module symbols get a better message).
    pub(crate) fn unknown_symbol(&mut self, name: &str, span: Span, ctx: &Ctx) -> Value {
        let imports = self
            .prog
            .file(ctx.file)
            .map(|u| u.imports.clone())
            .unwrap_or_default();
        for module in &imports {
            if let Some(stub) = stub_in(module, name) {
                let effect = match stub.kind {
                    swiftpeek_index::modules::StubKind::View => "it renders as a placeholder",
                    swiftpeek_index::modules::StubKind::Modifier => "it is ignored",
                    swiftpeek_index::modules::StubKind::Type
                    | swiftpeek_index::modules::StubKind::Attribute => {
                        "its values are inert and its calls do nothing"
                    }
                };
                return self.opaque(
                    ctx.file,
                    span,
                    "runtime.stubbed",
                    format!("`{name}` ({module}) is not supported; {effect}."),
                );
            }
        }
        self.opaque(
            ctx.file,
            span,
            "runtime.unknown-symbol",
            format!("Cannot find `{name}` in scope; it renders as a placeholder."),
        )
    }

    /// `.name` resolved against the contextual type.
    pub(crate) fn eval_implicit(
        &mut self,
        name: &str,
        span: Span,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        let calling = self.calling;
        if let Some(ty) = exp
            && let Some(v) = self.implicit_in(ty.unwrap_optional(), name, span, ctx)?
        {
            return Ok(v);
        }
        self.calling = false;
        if let Some(Ty::Named { name: n, .. }) = exp.map(Ty::unwrap_optional)
            && n == "SFSymbol"
            && let Some(v) = self.safe_symbol(name, span, ctx)?
        {
            return Ok(v);
        }
        // `converted(to: .miles)`: a unit of one of the subclasses of `Unit`.
        if let Some(Ty::Named { name: n, .. }) = exp.map(Ty::unwrap_optional)
            && matches!(n.as_str(), "Unit" | "Dimension")
            && let Some(def) = self
                .prog
                .types
                .values()
                .find(|t| {
                    t.superclass.as_deref() == Some("Dimension") && t.statics.contains_key(name)
                })
                .cloned()
            && let Some(v) = self.static_member(&TypeRef::User(def), name, span, ctx, None)?
        {
            return Ok(v);
        }
        if name == "none" {
            return Ok(Value::Nil);
        }
        if name == "some" {
            return Ok(Value::Func(Rc::new(Func::Builtin {
                name: Rc::from("Optional.some"),
                recv: None,
            })));
        }
        // `.now()` of `asyncAfter(deadline:)`: the call of a Foundation method gives no
        // contextual type.
        if name == "now"
            && let Some(v) = self.std_static("DispatchTime", name, span, ctx)?
            && exp.is_none()
        {
            return Ok(v);
        }
        // No usable context: a project enum or type with that static member, then the registry.
        // The types of the prelude stay out of it (`.medium` is not a `DateFormatter.Style`).
        let candidate = self
            .prog
            .types
            .values()
            .find(|t| {
                t.declared
                    && (!self.prog.is_prelude(t.file) || &*t.name == "Result")
                    && (t.case(name).is_some_and(|c| c.params.is_some() == calling)
                        || t.statics.get(name).is_some_and(|ms| {
                            ms.iter()
                                .any(|m| matches!(m, crate::program::Member::Method(_)) == calling)
                        }))
            })
            .filter(|_| !exp.is_some_and(|t| self.is_known_type(t, ctx)))
            .cloned();
        if let Some(def) = candidate
            && let Some(v) = self.static_member(&TypeRef::User(def), name, span, ctx, None)?
        {
            return Ok(v);
        }
        // `_selection = .constant(nil)`: the property is known by its value type.
        if name == "constant" && calling {
            return Ok(Value::Func(Rc::new(Func::Builtin {
                name: Rc::from("Binding.constant"),
                recv: None,
            })));
        }
        // `.seconds(3)` is not the case `seconds` of another type.
        let owner = self
            .api
            .types_with_static(name)
            .find(|t| t.has_static_call(name) == calling)
            .or_else(|| self.api.types_with_static(name).next())
            .map(|t| t.name.clone());
        if let Some(owner) = owner
            && let Some(v) = self.native_static(&owner, name)
        {
            return Ok(v);
        }
        if let Some(v) = self.asset_static(None, name) {
            return Ok(v);
        }
        let context = exp.map_or_else(|| "no contextual type".to_owned(), |t| format!("`{t}`"));
        Ok(self.opaque(
            ctx.file,
            span,
            "runtime.unknown-member",
            format!("Cannot resolve `.{name}` ({context}); it renders as a placeholder."),
        ))
    }

    /// `true` if `ty` is a type the engine knows every static member of (a project type, a
    /// registry or standard type): a name it does not have is not looked up elsewhere.
    fn is_known_type(&self, ty: &Ty, ctx: &Ctx) -> bool {
        let Some(name) = ty.unwrap_optional().name() else {
            return false;
        };
        let name = strip_module(name);
        STD_TYPES.contains(&name)
            || self.find_user_type(name, ctx).is_some_and(|t| t.declared)
            || self.api.resolve_name(name, None).is_some()
    }

    fn implicit_in(&mut self, ty: &Ty, name: &str, span: Span, ctx: &Ctx) -> R<Option<Value>> {
        let written = match ty {
            Ty::Named { name, .. } => name,
            // `let mails: [Mail] = .samples`.
            Ty::Array(_) => {
                let of_elements = self.prog.types.get(ty.to_string().as_str()).cloned();
                let of_all = self.prog.types.get("Array").cloned();
                for def in of_elements.into_iter().chain(of_all) {
                    if let Some(v) = self.user_static(&def, name, span, ctx)? {
                        return Ok(Some(v));
                    }
                }
                return Ok(None);
            }
            _ => return Ok(None),
        };
        let tn = strip_module(written);
        // `SwiftUI.Font` is never the project's own nested `Font`.
        let system = tn.len() != written.len();
        if let Some(def) = self.find_user_type(written, ctx)
            && let Some(v) = self.static_member(&TypeRef::User(def), name, span, ctx, None)?
        {
            return Ok(Some(v));
        }
        if !system
            && let Some(Ty::Named { name: target, .. }) = self.find_alias(tn, ctx)
            && target != tn
        {
            return self.implicit_in(&Ty::named(&target), name, span, ctx);
        }
        if let Some(v) = self.std_static(tn, name, span, ctx)? {
            return Ok(Some(v));
        }
        let Some(resolved) = self.api.resolve_name(tn, None).map(str::to_owned) else {
            // `UIColor(.brand)`: the asset symbols Xcode generates for UIKit types of the
            // prelude.
            return Ok(self.asset_static(Some(tn), name));
        };
        // Project extensions of registry types (`extension Color { static let brand … }`),
        // including conformers of an expected protocol.
        let ext: Vec<Rc<TypeDef>> = self
            .prog
            .types
            .values()
            .filter(|t| {
                !t.declared
                    && (*t.name == *resolved
                        || self.api.conforms_to(&t.name, &resolved)
                        // `extension ShapeStyle where Self == Color { static var brand … }`.
                        || self.api.conforms_to(&resolved, &t.name))
                    && t.statics.contains_key(name)
            })
            .cloned()
            .collect();
        for def in ext {
            if let Some(v) = self.user_static(&def, name, span, ctx)? {
                return Ok(Some(v));
            }
        }
        if let Some(v) = self.native_static(&resolved, name) {
            return Ok(Some(v));
        }
        Ok(None)
    }

    /// The value of a registry static member, if the registry has it.
    pub(crate) fn native_static(&self, ty: &str, name: &str) -> Option<Value> {
        let Some(member) = self.api.static_member(ty, name) else {
            return self.asset_static(Some(ty), name);
        };
        Some(match member {
            StaticMember::Case { owner, case } => {
                if case.params.is_some() {
                    Value::Func(Rc::new(Func::Native {
                        ty: Rc::from(owner),
                        member: Rc::from(name),
                        recv: None,
                    }))
                } else {
                    Value::native(owner, name, None, Vec::new())
                }
            }
            StaticMember::Property { owner, ty } => {
                let result = ty.unwrap_optional().name().unwrap_or(owner);
                Value::native(result, name, None, Vec::new())
            }
            StaticMember::Methods { owner, .. } => Value::Func(Rc::new(Func::Native {
                ty: Rc::from(owner),
                member: Rc::from(name),
                recv: None,
            })),
            StaticMember::Type(n) => Value::Type(TypeRef::Named(Rc::from(n))),
        })
    }

    /// `if` used as an expression: every branch yields its single expression.
    pub(crate) fn eval_if_expr(
        &mut self,
        i: &ast::IfStmt,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        let inner = ctx.child();
        if self.eval_conditions(&i.conditions, &inner)? {
            return self.eval_branch_value(&i.then.stmts, &inner, exp);
        }
        match &i.else_branch {
            Some(ast::ElseBranch::If(next)) => self.eval_if_expr(next, ctx, exp),
            Some(ast::ElseBranch::Block(b)) => self.eval_branch_value(&b.stmts, &ctx.child(), exp),
            None => Ok(Value::Void),
        }
    }

    /// `switch` used as an expression.
    pub(crate) fn eval_switch_expr(
        &mut self,
        s: &ast::SwitchStmt,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        let subject = self.eval(&s.subject, ctx, None)?;
        if subject.is_opaque() {
            // Already diagnosed: the switch is as unknown as its subject.
            return Ok(subject);
        }
        match self.select_case(s, &subject, ctx)? {
            Some((index, inner)) => {
                let body = s.cases.get(index).map_or(&[][..], |c| c.body.as_slice());
                self.eval_branch_value(body, &inner, exp)
            }
            None => Err(self.fault(
                ctx.file,
                s.span,
                "runtime.fault",
                format!(
                    "No case of the switch matches {}.",
                    crate::describe::debug_text(&subject)
                ),
            )),
        }
    }

    /// The value of a branch of an `if` / `switch` expression.
    pub(crate) fn eval_branch_value(
        &mut self,
        stmts: &[ast::Stmt],
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        match stmts {
            [single] => match &single.kind {
                ast::StmtKind::Expr(e) => self.eval(e, ctx, exp),
                ast::StmtKind::If(i) => self.eval_if_expr(i, ctx, exp),
                ast::StmtKind::Switch(s) => self.eval_switch_expr(s, ctx, exp),
                ast::StmtKind::Throw(e) => {
                    let v = self.eval(e, ctx, None)?;
                    Err(Flow::Throw(v))
                }
                _ => {
                    self.exec_stmts(stmts, ctx)?;
                    Ok(Value::Void)
                }
            },
            _ => {
                // `fatalError()` branches, or statements then a value (Swift 6 `then`): run
                // the statements, the last expression gives the value.
                let Some((last, init)) = stmts.split_last() else {
                    return Ok(Value::Void);
                };
                self.exec_stmts(init, ctx)?;
                match &last.kind {
                    ast::StmtKind::Expr(e) => self.eval(e, ctx, exp),
                    _ => {
                        self.exec_stmts(std::slice::from_ref(last), ctx)?;
                        Ok(Value::Void)
                    }
                }
            }
        }
    }

    /// `super.name` (methods are bound to `self`, looked up from the superclass).
    fn super_member(&mut self, name: &str, span: Span, ctx: &Ctx) -> R<Value> {
        let selfv = self.self_value(ctx);
        let sup = ctx
            .ty
            .as_ref()
            .and_then(|t| t.superclass.clone())
            .and_then(|s| self.prog.types.get(&s).cloned());
        let Some(sup) = sup else {
            return Ok(self.opaque(
                ctx.file,
                span,
                "runtime.unknown-member",
                format!("`super.{name}` has no superclass member."),
            ));
        };
        if let Some(members) = self.find_instance(&sup, name) {
            return self.member_value(&selfv, &sup, &members, name, span, ctx);
        }
        // Registry superclass methods (none modelled): ignore.
        Ok(Value::Func(Rc::new(Func::Builtin {
            name: Rc::from("noop"),
            recv: None,
        })))
    }
}

/// Removes `Swift.` / `SwiftUI.` / `Foundation.` prefixes.
pub(crate) fn strip_module(name: &str) -> &str {
    match name.split_once('.') {
        // `OSLog` is a module and a type.
        Some(("OSLog", "Category")) => name,
        Some((module, rest)) if is_system_module(module) => rest,
        _ => name,
    }
}

/// Modules whose types the registry and the standard library hold together.
pub(crate) fn is_system_module(name: &str) -> bool {
    matches!(
        name,
        "Swift"
            | "SwiftUI"
            | "SwiftUICore"
            | "Foundation"
            | "Observation"
            | "SwiftData"
            | "Combine"
            | "UIKit"
            | "CoreGraphics"
            | "CoreFoundation"
            | "Dispatch"
            | "OSLog"
            | "os"
            | "Synchronization"
            | "PhotosUI"
            | "Charts"
    )
}

fn is_numeric_protocol(name: &str) -> bool {
    matches!(
        name,
        "Numeric"
            | "BinaryInteger"
            | "FloatingPoint"
            | "BinaryFloatingPoint"
            | "Comparable"
            | "Equatable"
            | "Hashable"
            | "SignedNumeric"
            | "AdditiveArithmetic"
    )
}

/// Parses an integer literal as written (`42`, `0xFF`, `0b1010`, `0o17`, `1_000`).
#[must_use]
pub(crate) fn parse_int(text: &str) -> Option<i64> {
    let t: String = text.chars().filter(|c| *c != '_').collect();
    let (neg, t) = match t.strip_prefix('-') {
        Some(rest) => (true, rest.to_owned()),
        None => (false, t),
    };
    let v = if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        i64::from_str_radix(h, 16).ok()?
    } else if let Some(b) = t.strip_prefix("0b") {
        i64::from_str_radix(b, 2).ok()?
    } else if let Some(o) = t.strip_prefix("0o") {
        i64::from_str_radix(o, 8).ok()?
    } else {
        t.parse::<i64>().ok()?
    };
    Some(if neg { -v } else { v })
}

/// Parses an integer literal above `Int64.max` (`0x9E37_79B9_7F4A_7C15`).
fn parse_uint(text: &str) -> Option<u64> {
    let t: String = text.chars().filter(|c| *c != '_').collect();
    let radix = |prefix: &str, radix| {
        t.strip_prefix(prefix)
            .and_then(|d| u64::from_str_radix(d, radix).ok())
    };
    radix("0x", 16)
        .or_else(|| radix("0X", 16))
        .or_else(|| radix("0b", 2))
        .or_else(|| radix("0o", 8))
        .or_else(|| t.parse().ok())
}

/// Parses a floating-point literal as written (`3.14`, `1e-3`, `1_000.5`, `0x1p4`).
#[must_use]
pub(crate) fn parse_float(text: &str) -> Option<f64> {
    let t: String = text.chars().filter(|c| *c != '_').collect();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return parse_hex_float(hex);
    }
    t.parse::<f64>().ok()
}

/// A hexadecimal float without its `0x` prefix: `1.8p3` = 1.5 × 2³.
fn parse_hex_float(hex: &str) -> Option<f64> {
    let (mantissa, exp) = match hex.find(['p', 'P']) {
        Some(i) => (hex.get(..i)?, hex.get(i + 1..)?.parse::<i32>().ok()?),
        None => (hex, 0),
    };
    let (int_part, frac_part) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let mut value = 0.0f64;
    for c in int_part.chars() {
        value = value * 16.0 + f64::from(c.to_digit(16)?);
    }
    let mut scale = 1.0 / 16.0;
    for c in frac_part.chars() {
        value += f64::from(c.to_digit(16)?) * scale;
        scale /= 16.0;
    }
    Some(value * 2f64.powi(exp))
}
