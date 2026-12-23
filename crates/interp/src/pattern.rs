//! Pattern matching (`switch` cases, `if case`, `for case`, `catch`, destructuring `let`).

use swiftpeek_api::Ty;
use swiftpeek_syntax::ast::{Expr, ExprKind, Ident, Pattern, PatternKind, TuplePatternElem};

use crate::interp::{Ctx, Interp, R};
use crate::value::Value;

impl Interp {
    /// Matches `v` against `p`, defining bound names in `ctx.scope`. `bind` is set inside
    /// `let` / `var` patterns (bare names bind instead of comparing).
    pub(crate) fn match_pattern(
        &mut self,
        p: &Pattern,
        v: &Value,
        ctx: &Ctx,
        bind: bool,
    ) -> R<bool> {
        match &p.kind {
            PatternKind::Wildcard => Ok(true),
            PatternKind::Binding(name) => {
                if bind
                    || ctx.scope.lookup(name.as_str()).is_none()
                        && !self.has_static_context(name.as_str(), ctx)
                {
                    ctx.scope.define(name.as_str(), v.clone());
                    return Ok(true);
                }
                let pv = self.lookup_ident(
                    name.as_str(),
                    name.span,
                    ctx,
                    crate::ops::ty_of_value(v).as_ref(),
                )?;
                self.pattern_match_value(&pv, v, p.span, ctx)
            }
            PatternKind::ValueBinding { pattern, .. } => self.match_pattern(pattern, v, ctx, true),
            PatternKind::Tuple(elems) => {
                let items: Vec<Value> = match v {
                    Value::Tuple(t) => t.0.iter().map(|(_, x)| x.clone()).collect(),
                    _ if elems.len() == 1 => vec![v.clone()],
                    // `let (a, b) = unknown()`: both are unknown.
                    Value::Opaque(_) if bind => vec![v.clone(); elems.len()],
                    _ => return Ok(false),
                };
                self.match_elems(elems, &items, ctx, bind)
            }
            PatternKind::EnumCase { parent, name, args } => {
                self.match_case(parent.as_deref(), name, args.as_deref(), v, ctx, bind)
            }
            PatternKind::Optional(inner) => {
                if v.is_nil() {
                    Ok(false)
                } else {
                    self.match_pattern(inner, v, ctx, bind)
                }
            }
            PatternKind::Is(ty) => Ok(self.value_is(v, &self.concrete(Ty::from_ast(ty), ctx), ctx)),
            PatternKind::Cast { pattern, ty } => {
                let t = self.concrete(Ty::from_ast(ty), ctx);
                if !self.value_is(v, &t, ctx) {
                    return Ok(false);
                }
                let v = crate::ops::coerce(v.clone(), &t);
                self.match_pattern(pattern, &v, ctx, bind)
            }
            PatternKind::Expr(e) => self.match_expr_pattern(e, v, ctx),
            PatternKind::Error => Ok(false),
        }
    }

    /// `true` when `name` names a static member reachable from the context (`case red:` inside
    /// an enum).
    fn has_static_context(&self, name: &str, ctx: &Ctx) -> bool {
        ctx.ty
            .as_ref()
            .is_some_and(|t| t.case(name).is_some() || t.statics.contains_key(name))
    }

    fn match_expr_pattern(&mut self, e: &Expr, v: &Value, ctx: &Ctx) -> R<bool> {
        // `case .red:` where the parser produced an expression.
        if let ExprKind::ImplicitMember(name) = &e.kind {
            return self.match_case(None, name, None, v, ctx, false);
        }
        let exp = crate::ops::ty_of_value(v);
        let pv = self.eval(e, ctx, exp.as_ref())?;
        if pv.is_opaque() || v.is_opaque() {
            return Ok(false);
        }
        self.pattern_match_value(&pv, v, e.span, ctx)
    }

    fn match_elems(
        &mut self,
        elems: &[TuplePatternElem],
        items: &[Value],
        ctx: &Ctx,
        bind: bool,
    ) -> R<bool> {
        if elems.len() != items.len() {
            return Ok(false);
        }
        for (el, item) in elems.iter().zip(items) {
            if !self.match_pattern(&el.pattern, item, ctx, bind)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn match_case(
        &mut self,
        parent: Option<&Expr>,
        name: &Ident,
        args: Option<&[TuplePatternElem]>,
        v: &Value,
        ctx: &Ctx,
        bind: bool,
    ) -> R<bool> {
        let name_str = name.as_str();
        match v {
            Value::Enum(e) => {
                if &*e.case != name_str {
                    return Ok(false);
                }
                let Some(args) = args else {
                    return Ok(true);
                };
                let payload: Vec<Value> = e.payload.iter().map(|(_, x)| x.clone()).collect();
                if args.len() == payload.len() {
                    return self.match_elems(args, &payload, ctx, bind);
                }
                // `case .point(let p)` binds the whole payload as a tuple.
                if let [single] = args {
                    let tuple = Value::tuple(e.payload.clone());
                    return self.match_pattern(&single.pattern, &tuple, ctx, bind);
                }
                Ok(false)
            }
            Value::Opaque(_) => Ok(false),
            _ if name_str == "none" && args.is_none() => Ok(v.is_nil()),
            _ if name_str == "some" => {
                if v.is_nil() {
                    return Ok(false);
                }
                match args {
                    Some([single]) => self.match_pattern(&single.pattern, v, ctx, bind),
                    _ => Ok(true),
                }
            }
            Value::Native(n) if n.recv.is_none() && args.is_none() && &*n.member == name_str => {
                Ok(true)
            }
            _ => {
                // A static member compared with `==` (`case .zero:` for a struct, `Color.red`).
                let exp = crate::ops::ty_of_value(v);
                let pv = match parent {
                    Some(p) => {
                        let base = self.eval(p, ctx, None)?;
                        self.get_member(&base, name_str, name.span, ctx, None)?
                    }
                    None => match exp {
                        Some(t) => self.eval_implicit(name_str, name.span, ctx, Some(&t))?,
                        None => return Ok(false),
                    },
                };
                if pv.is_opaque() {
                    return Ok(false);
                }
                self.pattern_match_value(&pv, v, name.span, ctx)
            }
        }
    }
}
