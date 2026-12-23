//! Operators on built-in values: arithmetic with Swift's overflow traps, comparisons,
//! numeric promotion and coercion to an expected type.

use std::cmp::Ordering;
use std::rc::Rc;

use swiftpeek_api::Ty;
use swiftpeek_syntax::Span;
use swiftpeek_syntax::ast::{self, BinaryOp, Expr};

use crate::decimal::Dec;
use crate::interp::{Ctx, Flow, Interp, R};
use crate::value::{Str, Value, values_equal};

/// The static type of a value, as far as contextual typing needs it.
pub(crate) fn ty_of_value(v: &Value) -> Option<Ty> {
    Some(match v {
        Value::Int(_) => Ty::named("Int"),
        Value::UInt(_) => Ty::named("UInt64"),
        Value::Double(_) => Ty::named("Double"),
        Value::Str(_) => Ty::named("String"),
        Value::Bool(_) => Ty::named("Bool"),
        Value::Date(_) => Ty::named("Date"),
        Value::Uuid(_) => Ty::named("UUID"),
        Value::Decimal(_) => Ty::named("Decimal"),
        Value::Data(_) => Ty::named("Data"),
        Value::Struct(s) => Ty::named(&s.ty.name),
        Value::Object(o) => Ty::named(&o.ty.name),
        Value::Enum(e) => Ty::named(&e.ty.name),
        Value::Native(n) => Ty::named(&n.ty),
        Value::Array(a) => Ty::Array(Box::new(a.first().and_then(ty_of_value).unwrap_or(Ty::Any))),
        _ => return None,
    })
}

/// Makes range bounds the same numeric kind (`0...1.5` is a `ClosedRange<Double>`).
pub(crate) fn promote_bounds(
    lower: Option<Value>,
    upper: Option<Value>,
) -> (Option<Value>, Option<Value>) {
    match (lower, upper) {
        (Some(Value::Int(a)), Some(Value::Double(b))) => {
            (Some(Value::Double(to_f64(a))), Some(Value::Double(b)))
        }
        (Some(Value::Double(a)), Some(Value::Int(b))) => {
            (Some(Value::Double(a)), Some(Value::Double(to_f64(b))))
        }
        other => other,
    }
}

/// Converts an integer to a double.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn to_f64(i: i64) -> f64 {
    i as f64
}

/// Coerces a value to an expected type where Swift's literal typing would have produced it
/// (`let x: Double = 1`, `[1, 2] as [CGFloat]`) or a tuple conversion would have relabelled
/// it (`($0, xs)` returned as `[(day: Date, events: [Event])]`).
pub(crate) fn coerce(v: Value, ty: &Ty) -> Value {
    if !needs_coercion(&v, ty) {
        return v;
    }
    match (v, ty.unwrap_optional()) {
        (Value::Int(i), t) if t.is_float() => Value::Double(to_f64(i)),
        (v @ (Value::Int(_) | Value::UInt(_)), Ty::Named { name, .. })
            if int_width(name).is_some() =>
        {
            fit_int(&v, name).unwrap_or(v)
        }
        (Value::Int(i), _) => Value::decimal(Dec::from_int(i)),
        (Value::Double(d), _) => Value::decimal(Dec::from_f64(d).unwrap_or(Dec::ZERO)),
        (Value::Array(a), Ty::Array(elem)) => {
            Value::array(a.iter().map(|v| coerce(v.clone(), elem)).collect())
        }
        (Value::Tuple(t), Ty::Tuple(tys)) => Value::tuple(
            t.0.iter()
                .zip(tys)
                .map(|((label, v), (want, ety))| {
                    let label = label.clone().or_else(|| want.as_deref().map(Str::from));
                    (label, coerce(v.clone(), ety))
                })
                .collect(),
        ),
        (v, _) => v,
    }
}

/// Whether [`coerce`] would change `v` for `ty` (cheap check that avoids copying collections).
fn needs_coercion(v: &Value, ty: &Ty) -> bool {
    match (v, ty.unwrap_optional()) {
        (Value::Int(i), Ty::Named { name, .. })
            if int_width(name).is_some_and(|(bits, signed)| !fits(*i, bits, signed)) =>
        {
            true
        }
        (Value::UInt(_), Ty::Named { name, .. }) => {
            int_width(name).is_some_and(|w| w != (64, false))
        }
        (Value::Int(_), t) => t.is_float() || is_decimal(t),
        (Value::Double(_), t) => is_decimal(t),
        (Value::Array(a), Ty::Array(elem)) => a.iter().any(|v| needs_coercion(v, elem)),
        (Value::Tuple(t), Ty::Tuple(tys)) => {
            t.0.len() == tys.len()
                && t.0.iter().zip(tys).any(|((label, v), (want, ety))| {
                    (label.is_none() && want.is_some()) || needs_coercion(v, ety)
                })
        }
        _ => false,
    }
}

/// Bits and signedness of a fixed-width integer type, except `Int` and `Int64`, the width of
/// [`Value::Int`].
fn int_width(name: &str) -> Option<(u32, bool)> {
    Some(match name {
        "UInt" | "UInt64" => (64, false),
        "UInt32" => (32, false),
        "UInt16" => (16, false),
        "UInt8" => (8, false),
        "Int32" => (32, true),
        "Int16" => (16, true),
        "Int8" => (8, true),
        _ => return None,
    })
}

fn fits(i: i64, bits: u32, signed: bool) -> bool {
    match (bits, signed) {
        (64, false) => i >= 0,
        (b, false) => i >= 0 && i < 1 << b,
        (b, true) => i >= -(1 << (b - 1)) && i < 1 << (b - 1),
    }
}

/// The low bits of an integer as a value of the type `name`: values do not carry their width,
/// so the result of a wrapping operation takes it where it is stored (`hash: UInt32`).
pub(crate) fn fit_int(v: &Value, name: &str) -> Option<Value> {
    let raw = bits(v)?;
    let Some((width, signed)) = int_width(name) else {
        return Some(Value::Int(raw.cast_signed()));
    };
    if width == 64 {
        return Some(unsigned(raw));
    }
    let low = (raw & ((1 << width) - 1)).cast_signed();
    Some(Value::Int(if signed && low >= 1 << (width - 1) {
        low - (1 << width)
    } else {
        low
    }))
}

/// `T.max` of an integer type.
pub(crate) fn int_max(name: &str) -> Value {
    match int_width(name) {
        None => Value::Int(i64::MAX),
        Some((64, _)) => Value::UInt(u64::MAX),
        Some((bits, signed)) => Value::Int((1 << (bits - u32::from(signed))) - 1),
    }
}

/// `T.min` of an integer type.
pub(crate) fn int_min(name: &str) -> Value {
    Value::Int(match int_width(name) {
        None => i64::MIN,
        Some((_, false)) => 0,
        Some((bits, true)) => -(1 << (bits - 1)),
    })
}

/// The 64 bits of an integer.
pub(crate) fn bits(v: &Value) -> Option<u64> {
    match v {
        Value::Int(i) => Some(i.cast_unsigned()),
        Value::UInt(u) => Some(*u),
        _ => None,
    }
}

/// An unsigned integer: [`Value::Int`] while it fits.
pub(crate) fn unsigned(u: u64) -> Value {
    i64::try_from(u).map_or(Value::UInt(u), Value::Int)
}

/// Arithmetic with an integer above `Int64.max`: 64-bit unsigned, `None` on overflow or for
/// other operands.
fn unsigned_op(op: &BinaryOp, l: &Value, r: &Value) -> Option<Value> {
    if !matches!(l, Value::UInt(_)) && !matches!(r, Value::UInt(_)) {
        return None;
    }
    let (a, b) = (bits(l)?, bits(r)?);
    // The amount of a shift is a small integer, never the wide operand.
    let shift = u32::try_from(b).ok();
    Some(unsigned(match op {
        BinaryOp::Add => a.checked_add(b)?,
        BinaryOp::Sub => a.checked_sub(b)?,
        BinaryOp::Mul => a.checked_mul(b)?,
        BinaryOp::Div => a.checked_div(b)?,
        BinaryOp::Rem => a.checked_rem(b)?,
        BinaryOp::BitAnd => a & b,
        BinaryOp::BitOr => a | b,
        BinaryOp::BitXor => a ^ b,
        BinaryOp::Shl => shift.and_then(|s| a.checked_shl(s)).unwrap_or(0),
        BinaryOp::Shr => shift.and_then(|s| a.checked_shr(s)).unwrap_or(0),
        BinaryOp::Custom(name) => match name.as_str() {
            "&+" => a.wrapping_add(b),
            "&-" => a.wrapping_sub(b),
            "&*" => a.wrapping_mul(b),
            _ => return None,
        },
        _ => return None,
    }))
}

fn is_decimal(t: &Ty) -> bool {
    matches!(t, Ty::Named { name, .. } if name == "Decimal" || name == "Foundation.Decimal")
}

/// A number as a `Decimal`, when one of two operands is one.
fn as_decimal(v: &Value) -> Option<Dec> {
    match v {
        Value::Decimal(d) => Some(**d),
        Value::Int(i) => Some(Dec::from_int(*i)),
        Value::Double(d) => Dec::from_f64(*d),
        Value::UInt(u) => u.to_string().parse().ok(),
        _ => None,
    }
}

/// The numeric value of a number.
pub(crate) fn as_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Int(i) => Some(to_f64(*i)),
        #[allow(clippy::cast_precision_loss)]
        Value::UInt(u) => Some(*u as f64),
        Value::Double(d) => Some(*d),
        Value::Decimal(d) => Some(d.to_f64()),
        _ => None,
    }
}

/// `DynamicTypeSize` and `ContentSizeCategory` members, smallest first (both orders agree).
const SIZE_CATEGORIES: [(&str, &str); 12] = [
    ("xSmall", "extraSmall"),
    ("small", "small"),
    ("medium", "medium"),
    ("large", "large"),
    ("xLarge", "extraLarge"),
    ("xxLarge", "extraExtraLarge"),
    ("xxxLarge", "extraExtraExtraLarge"),
    ("accessibility1", "accessibilityMedium"),
    ("accessibility2", "accessibilityLarge"),
    ("accessibility3", "accessibilityExtraLarge"),
    ("accessibility4", "accessibilityExtraExtraLarge"),
    ("accessibility5", "accessibilityExtraExtraExtraLarge"),
];

/// The rank of a Dynamic Type size value (`.xxLarge`, `ContentSizeCategory.extraLarge`).
pub(crate) fn size_category_rank(n: &crate::value::NativeValue) -> Option<usize> {
    if n.recv.is_some() || !n.args.is_empty() {
        return None;
    }
    let m: &str = &n.member;
    match &*n.ty {
        "DynamicTypeSize" => SIZE_CATEGORIES.iter().position(|c| c.0 == m),
        "ContentSizeCategory" => SIZE_CATEGORIES.iter().position(|c| c.1 == m),
        _ => None,
    }
}

/// Ordering of two built-in values (numbers, strings, booleans, dates, tuples, arrays,
/// enum cases by declaration order). `None` when they are not comparable.
pub(crate) fn compare(a: &Value, b: &Value) -> Option<Ordering> {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => Some(x.cmp(y)),
        (Value::UInt(x), Value::UInt(y)) => Some(x.cmp(y)),
        (Value::UInt(_), Value::Int(_)) => Some(Ordering::Greater),
        (Value::Int(_), Value::UInt(_)) => Some(Ordering::Less),
        (Value::Str(x), Value::Str(y)) => Some(x.cmp(y)),
        (Value::Bool(x), Value::Bool(y)) => Some(x.cmp(y)),
        (Value::Date(x), Value::Date(y)) => x.partial_cmp(y),
        (Value::Uuid(x), Value::Uuid(y)) => Some(x.cmp(y)),
        (Value::Tuple(x), Value::Tuple(y)) => {
            for ((_, v), (_, w)) in x.0.iter().zip(&y.0) {
                match compare(v, w)? {
                    Ordering::Equal => {}
                    o => return Some(o),
                }
            }
            Some(x.0.len().cmp(&y.0.len()))
        }
        (Value::Array(x), Value::Array(y)) => {
            for (v, w) in x.iter().zip(y.iter()) {
                match compare(v, w)? {
                    Ordering::Equal => {}
                    o => return Some(o),
                }
            }
            Some(x.len().cmp(&y.len()))
        }
        (Value::Enum(x), Value::Enum(y)) if x.ty.name == y.ty.name => {
            let i = x.ty.cases.iter().position(|c| c.name == x.case)?;
            let j = y.ty.cases.iter().position(|c| c.name == y.case)?;
            match i.cmp(&j) {
                Ordering::Equal => {
                    for ((_, v), (_, w)) in x.payload.iter().zip(&y.payload) {
                        match compare(v, w)? {
                            Ordering::Equal => {}
                            o => return Some(o),
                        }
                    }
                    Some(Ordering::Equal)
                }
                o => Some(o),
            }
        }
        (Value::Nil, Value::Nil) => Some(Ordering::Equal),
        (Value::Native(x), Value::Native(y)) => {
            let i = size_category_rank(x)?;
            let j = size_category_rank(y)?;
            Some(i.cmp(&j))
        }
        (Value::Decimal(_), _) | (_, Value::Decimal(_)) => {
            Some(as_decimal(a)?.cmp(&as_decimal(b)?))
        }
        _ => {
            let x = as_f64(a)?;
            let y = as_f64(b)?;
            x.partial_cmp(&y)
        }
    }
}

impl Interp {
    /// `lhs op rhs`.
    pub(crate) fn eval_binary(
        &mut self,
        op: &BinaryOp,
        lhs: &Expr,
        rhs: &Expr,
        span: Span,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        match op {
            BinaryOp::And | BinaryOp::Or => {
                let bool_ty = Ty::named("Bool");
                let l = self.eval(lhs, ctx, Some(&bool_ty))?;
                let lb = match l {
                    Value::Bool(b) => b,
                    Value::Opaque(_) => return Ok(l),
                    other => return Err(self.type_fault(ctx, lhs.span, "Bool", &other)),
                };
                if (*op == BinaryOp::And) != lb {
                    return Ok(Value::Bool(lb));
                }
                let r = self.eval(rhs, ctx, Some(&bool_ty))?;
                match r {
                    Value::Bool(_) | Value::Opaque(_) => Ok(r),
                    other => Err(self.type_fault(ctx, rhs.span, "Bool", &other)),
                }
            }
            BinaryOp::Coalesce => {
                let opt = exp.map(|t| Ty::Optional(Box::new(t.clone())));
                let l = self.eval(lhs, ctx, opt.as_ref())?;
                if l.is_nil() {
                    let lt = exp
                        .filter(|t| !matches!(t, Ty::Any))
                        .cloned()
                        .or_else(|| self.static_type(lhs, ctx))
                        .map(|t| t.unwrap_optional().clone());
                    self.eval(rhs, ctx, lt.as_ref())
                } else {
                    Ok(l)
                }
            }
            _ => {
                // Operand types: the contextual type for arithmetic, else the other operand's.
                let arith = matches!(
                    op,
                    BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem
                );
                let lexp = if arith {
                    exp.filter(|t| t.is_numeric())
                } else {
                    None
                };
                let l = self.eval(lhs, ctx, lexp)?;
                // Only literals take the contextual type: in `Double(index % 6)` the 6 is an
                // `Int`, like `index`.
                let lty = if is_literal(lhs) {
                    lexp.cloned().or_else(|| ty_of_value(&l))
                } else {
                    ty_of_value(&l)
                        .or_else(|| lexp.cloned())
                        .or_else(|| self.static_type(lhs, ctx))
                };
                let r = self.eval(rhs, ctx, lty.as_ref())?;
                let (l, r) = match (l, r) {
                    // `2 * count` where the context made the literal a floating-point number.
                    (Value::Double(_), r @ Value::Int(_))
                        if is_literal(lhs) && !is_literal(rhs) =>
                    {
                        (self.eval(lhs, ctx, None)?, r)
                    }
                    // `count * 2.5` where `count` was inferred from an integer literal.
                    (Value::Int(a), Value::Double(b)) if is_literal(lhs) => {
                        (Value::Double(to_f64(a)), Value::Double(b))
                    }
                    (Value::Double(a), Value::Int(b)) if is_literal(rhs) => {
                        (Value::Double(a), Value::Double(to_f64(b)))
                    }
                    pair => pair,
                };
                self.binary_values(op, l, r, span, ctx)
            }
        }
    }

    /// Applies a binary operator to evaluated operands (also used for `reduce(0, +)`).
    pub(crate) fn binary_values(
        &mut self,
        op: &BinaryOp,
        l: Value,
        r: Value,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        if l.is_opaque() {
            return Ok(l);
        }
        if r.is_opaque() {
            return Ok(r);
        }
        // User operators (`static func ==`, `static func +`, global `func <`).
        if let Some(v) = self.user_operator(op.as_str(), &l, &r, span, ctx)? {
            return Ok(v);
        }
        let file = ctx.file;
        let overflow = |interp: &Self| {
            interp.fault(
                file,
                span,
                "runtime.fault",
                format!("Arithmetic overflow in `{}`.", op.as_str()),
            )
        };
        if let Some(v) = unsigned_op(op, &l, &r) {
            return Ok(v);
        }
        Ok(match op {
            BinaryOp::Eq => Value::Bool(self.equal(&l, &r, span, ctx)?),
            BinaryOp::Ne => Value::Bool(!self.equal(&l, &r, span, ctx)?),
            BinaryOp::Identical => Value::Bool(identical(&l, &r)),
            BinaryOp::NotIdentical => Value::Bool(!identical(&l, &r)),
            BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
                let Some(o) = self.order(&l, &r, span, ctx)? else {
                    return Err(self.fault(
                        file,
                        span,
                        "runtime.type-mismatch",
                        format!("Cannot compare {} with {}.", l.type_name(), r.type_name()),
                    ));
                };
                Value::Bool(match op {
                    BinaryOp::Lt => o == Ordering::Less,
                    BinaryOp::Le => o != Ordering::Greater,
                    BinaryOp::Gt => o == Ordering::Greater,
                    _ => o != Ordering::Less,
                })
            }
            BinaryOp::Add => match (&l, &r) {
                (Value::Int(a), Value::Int(b)) => {
                    Value::Int(a.checked_add(*b).ok_or_else(|| overflow(self))?)
                }
                (Value::Str(a), Value::Str(b)) => {
                    self.check_str(a.len() + b.len(), file, span)?;
                    let mut s = String::with_capacity(a.len() + b.len());
                    s.push_str(a);
                    s.push_str(b);
                    Value::str(&s)
                }
                (Value::Array(a), Value::Array(b)) => {
                    self.check_len(a.len() + b.len(), file, span)?;
                    let mut out = a.0.clone();
                    out.extend(b.iter().cloned());
                    Value::array(out)
                }
                (Value::Data(a), Value::Data(b)) => {
                    self.check_str(a.len() + b.len(), file, span)?;
                    Value::data(&[&**a, &**b].concat())
                }
                (Value::Date(d), x) | (x, Value::Date(d)) if as_f64(x).is_some() => {
                    Value::Date(d + as_f64(x).unwrap_or(0.0))
                }
                (Value::Native(a), Value::Native(_)) if &*a.ty == "Text" => Value::native(
                    "Text",
                    "+",
                    Some(l.clone()),
                    vec![(Rc::from("rhs"), r.clone())],
                ),
                _ => self.float_op(op, &l, &r, span, ctx)?,
            },
            BinaryOp::Sub => match (&l, &r) {
                (Value::Int(a), Value::Int(b)) => {
                    Value::Int(a.checked_sub(*b).ok_or_else(|| overflow(self))?)
                }
                (Value::Date(a), Value::Date(b)) => Value::Double(a - b),
                (Value::Date(d), x) if as_f64(x).is_some() => {
                    Value::Date(d - as_f64(x).unwrap_or(0.0))
                }
                _ => self.float_op(op, &l, &r, span, ctx)?,
            },
            BinaryOp::Mul => match (&l, &r) {
                (Value::Int(a), Value::Int(b)) => {
                    Value::Int(a.checked_mul(*b).ok_or_else(|| overflow(self))?)
                }
                _ => self.float_op(op, &l, &r, span, ctx)?,
            },
            BinaryOp::Div => match (&l, &r) {
                (Value::Int(_), Value::Int(0)) => {
                    return Err(self.fault(file, span, "runtime.fault", "Division by zero."));
                }
                (Value::Int(a), Value::Int(b)) => {
                    Value::Int(a.checked_div(*b).ok_or_else(|| overflow(self))?)
                }
                _ => self.float_op(op, &l, &r, span, ctx)?,
            },
            BinaryOp::Rem => match (&l, &r) {
                (Value::Int(_), Value::Int(0)) => {
                    return Err(self.fault(
                        file,
                        span,
                        "runtime.fault",
                        "Division by zero in remainder operation.",
                    ));
                }
                (Value::Int(a), Value::Int(b)) => {
                    Value::Int(a.checked_rem(*b).ok_or_else(|| overflow(self))?)
                }
                _ => {
                    return Err(self.fault(
                        file,
                        span,
                        "runtime.type-mismatch",
                        format!(
                            "`%` is unavailable for {}: use truncatingRemainder(dividingBy:).",
                            l.type_name()
                        ),
                    ));
                }
            },
            BinaryOp::BitAnd
            | BinaryOp::BitOr
            | BinaryOp::BitXor
            | BinaryOp::Shl
            | BinaryOp::Shr => match (&l, &r) {
                (Value::Int(a), Value::Int(b)) => Value::Int(match op {
                    BinaryOp::BitAnd => a & b,
                    BinaryOp::BitOr => a | b,
                    BinaryOp::BitXor => a ^ b,
                    BinaryOp::Shl => shift_left(*a, *b),
                    _ => shift_right(*a, *b),
                }),
                (Value::Set(_), _) | (_, Value::Set(_)) => {
                    return Err(self.fault(
                        file,
                        span,
                        "runtime.unsupported",
                        "Set operators are not supported.",
                    ));
                }
                _ => return Err(self.mismatch(op, &l, &r, span, ctx)),
            },
            BinaryOp::Custom(name) => match (name.as_str(), &l, &r) {
                ("&+", Value::Int(a), Value::Int(b)) => Value::Int(a.wrapping_add(*b)),
                ("&-", Value::Int(a), Value::Int(b)) => Value::Int(a.wrapping_sub(*b)),
                ("&*", Value::Int(a), Value::Int(b)) => Value::Int(a.wrapping_mul(*b)),
                ("~=", pattern, value) => {
                    Value::Bool(self.pattern_match_value(pattern, value, span, ctx)?)
                }
                ("..<" | "...", _, _) => Value::Range(Rc::new(crate::value::RangeValue {
                    lower: Some(l.clone()),
                    upper: Some(r.clone()),
                    closed: name == "...",
                })),
                _ => {
                    return Err(self.fault(
                        file,
                        span,
                        "runtime.unsupported",
                        format!(
                            "Operator `{name}` is not supported for {} and {}.",
                            l.type_name(),
                            r.type_name()
                        ),
                    ));
                }
            },
            BinaryOp::And | BinaryOp::Or => Value::Bool(
                matches!((&l, &r), (Value::Bool(true), Value::Bool(true)))
                    || (*op == BinaryOp::Or
                        && (matches!(l, Value::Bool(true)) || matches!(r, Value::Bool(true)))),
            ),
            BinaryOp::Coalesce => {
                if l.is_nil() {
                    r
                } else {
                    l
                }
            }
        })
    }

    fn float_op(&mut self, op: &BinaryOp, l: &Value, r: &Value, span: Span, ctx: &Ctx) -> R<Value> {
        use crate::foundation::{duration_seconds, is_duration};
        // `.now() + .milliseconds(300)` is a time, `.seconds(1) * 2` a duration.
        let durations = (is_duration(l), is_duration(r));
        if (durations.0 || durations.1)
            && let (Some(a), Some(b)) = (duration_seconds(l), duration_seconds(r))
        {
            let v = match op {
                BinaryOp::Add => a + b,
                BinaryOp::Sub => a - b,
                BinaryOp::Mul => a * b,
                _ => a / b,
            };
            let of_time = matches!(op, BinaryOp::Add | BinaryOp::Sub);
            if of_time == (durations.0 && durations.1) && (of_time || durations.0 != durations.1) {
                let arg = vec![(Rc::from("seconds"), Value::Double(v))];
                return Ok(Value::native("Duration", "seconds", None, arg));
            }
            return Ok(Value::Double(v));
        }
        let (Some(a), Some(b)) = (as_f64(l), as_f64(r)) else {
            return Err(self.mismatch(op, l, r, span, ctx));
        };
        if matches!(l, Value::Decimal(_)) || matches!(r, Value::Decimal(_)) {
            let (Some(a), Some(b)) = (as_decimal(l), as_decimal(r)) else {
                return Err(self.mismatch(op, l, r, span, ctx));
            };
            let v = match op {
                BinaryOp::Add => a.checked_add(b),
                BinaryOp::Sub => a.checked_sub(b),
                BinaryOp::Mul => a.checked_mul(b),
                _ => a.checked_div(b),
            };
            return match v {
                Some(d) => Ok(Value::decimal(d)),
                // `Decimal.nan`.
                None => Ok(Value::Double(f64::NAN)),
            };
        }
        Ok(Value::Double(match op {
            BinaryOp::Add => a + b,
            BinaryOp::Sub => a - b,
            BinaryOp::Mul => a * b,
            _ => a / b,
        }))
    }

    fn mismatch(&self, op: &BinaryOp, l: &Value, r: &Value, span: Span, ctx: &Ctx) -> Flow {
        self.fault(
            ctx.file,
            span,
            "runtime.type-mismatch",
            format!(
                "Binary operator `{}` cannot be applied to {} and {}.",
                op.as_str(),
                l.type_name(),
                r.type_name()
            ),
        )
    }

    /// Equality, honouring user `==`.
    pub(crate) fn equal(&mut self, a: &Value, b: &Value, span: Span, ctx: &Ctx) -> R<bool> {
        if let Some(v) = self.user_operator("==", a, b, span, ctx)? {
            return Ok(matches!(v, Value::Bool(true)));
        }
        Ok(values_equal(a, b))
    }

    /// Ordering, honouring user `<`.
    pub(crate) fn order(
        &mut self,
        a: &Value,
        b: &Value,
        span: Span,
        ctx: &Ctx,
    ) -> R<Option<Ordering>> {
        if (is_user(a) || is_user(b))
            && let Some(lt) = self.user_operator("<", a, b, span, ctx)?
        {
            if matches!(lt, Value::Bool(true)) {
                return Ok(Some(Ordering::Less));
            }
            let gt = self.user_operator("<", b, a, span, ctx)?;
            return Ok(Some(if matches!(gt, Some(Value::Bool(true))) {
                Ordering::Greater
            } else {
                Ordering::Equal
            }));
        }
        Ok(compare(a, b))
    }

    /// Calls a user-defined operator implementation for these operands, if one exists.
    pub(crate) fn user_operator(
        &mut self,
        op: &str,
        a: &Value,
        b: &Value,
        span: Span,
        ctx: &Ctx,
    ) -> R<Option<Value>> {
        for v in [a, b] {
            let def = match v {
                Value::Struct(s) => Rc::clone(&s.ty),
                Value::Object(o) => Rc::clone(&o.ty),
                Value::Enum(e) => Rc::clone(&e.ty),
                // `extension CGPoint { static func + … }` in the project.
                Value::Native(n) => match self.prog.types.get(&*n.ty) {
                    Some(def) => Rc::clone(def),
                    None => continue,
                },
                _ => continue,
            };
            if let Some(func) = self.find_static_method(&def, op) {
                let f = Value::Func(Rc::new(crate::value::Func::User {
                    defs: func,
                    recv: Some(Value::Type(crate::value::TypeRef::User(def))),
                    env: None,
                }));
                return self
                    .call_func(&f, vec![a.clone(), b.clone()], span, ctx)
                    .map(Some);
            }
        }
        if let Some(defs) = self.prog.funcs.get(op).cloned()
            && (is_user(a) || is_user(b))
        {
            let f = Value::Func(Rc::new(crate::value::Func::User {
                defs: Rc::from(defs.into_boxed_slice()),
                recv: None,
                env: None,
            }));
            return self
                .call_func(&f, vec![a.clone(), b.clone()], span, ctx)
                .map(Some);
        }
        Ok(None)
    }

    /// Prefix operators.
    pub(crate) fn eval_prefix(
        &mut self,
        op: &str,
        operand: &Expr,
        span: Span,
        ctx: &Ctx,
        exp: Option<&Ty>,
    ) -> R<Value> {
        // `-5` with a floating-point context.
        let v = self.eval(operand, ctx, exp)?;
        if v.is_opaque() {
            return Ok(v);
        }
        match (op, &v) {
            ("-", Value::Int(i)) => i.checked_neg().map(Value::Int).ok_or_else(|| {
                self.fault(
                    ctx.file,
                    span,
                    "runtime.fault",
                    "Arithmetic overflow in `-`.",
                )
            }),
            ("-", Value::Double(d)) => Ok(Value::Double(-d)),
            ("-", Value::Decimal(d)) => Ok(Value::decimal(d.negated())),
            ("+", Value::Int(_) | Value::UInt(_) | Value::Double(_) | Value::Decimal(_)) => Ok(v),
            ("!", Value::Bool(b)) => Ok(Value::Bool(!b)),
            ("~", Value::Int(i)) => Ok(Value::Int(!i)),
            ("~", Value::UInt(u)) => Ok(unsigned(!u)),
            ("..<" | "...", _) => Ok(Value::Range(Rc::new(crate::value::RangeValue {
                lower: None,
                upper: Some(v.clone()),
                closed: op == "...",
            }))),
            _ => {
                let def = match &v {
                    Value::Struct(s) => Some(Rc::clone(&s.ty)),
                    Value::Enum(e) => Some(Rc::clone(&e.ty)),
                    // `-angle`: an extension of a registry type.
                    Value::Native(n) => self.prog.types.get(&*n.ty).cloned(),
                    _ => None,
                };
                if let Some(def) = def
                    && let Some(func) = self.find_static_method(&def, op)
                {
                    let f = Value::Func(Rc::new(crate::value::Func::User {
                        defs: func,
                        recv: Some(Value::Type(crate::value::TypeRef::User(def))),
                        env: None,
                    }));
                    return self.call_func(&f, vec![v], span, ctx);
                }
                Err(self.fault(
                    ctx.file,
                    span,
                    "runtime.type-mismatch",
                    format!(
                        "Prefix operator `{op}` cannot be applied to {}.",
                        v.type_name()
                    ),
                ))
            }
        }
    }

    /// `pattern ~= value` for expression patterns.
    pub(crate) fn pattern_match_value(
        &mut self,
        pattern: &Value,
        value: &Value,
        span: Span,
        ctx: &Ctx,
    ) -> R<bool> {
        match pattern {
            Value::Range(r) => Ok(range_contains(r, value)),
            _ => self.equal(pattern, value, span, ctx),
        }
    }
}

/// `true` if `value` lies in the range.
pub(crate) fn range_contains(r: &crate::value::RangeValue, value: &Value) -> bool {
    let lower_ok = r
        .lower
        .as_ref()
        .is_none_or(|lo| compare(lo, value).is_some_and(|o| o != Ordering::Greater));
    let upper_ok = r.upper.as_ref().is_none_or(|hi| {
        compare(value, hi).is_some_and(|o| {
            if r.closed {
                o != Ordering::Greater
            } else {
                o == Ordering::Less
            }
        })
    });
    lower_ok && upper_ok
}

fn identical(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => Rc::ptr_eq(x, y),
        (Value::Nil, Value::Nil) => true,
        _ => false,
    }
}

fn is_user(v: &Value) -> bool {
    matches!(v, Value::Struct(_) | Value::Object(_) | Value::Enum(_))
}

/// An integer literal, or arithmetic between integer literals: it takes whatever numeric type
/// the context wants.
fn is_literal(e: &Expr) -> bool {
    match &e.kind {
        ast::ExprKind::Int(_) => true,
        ast::ExprKind::Prefix { operand, .. } => is_literal(operand),
        ast::ExprKind::Tuple(elems) => match elems.as_slice() {
            [only] => only.label.is_none() && is_literal(&only.value),
            _ => false,
        },
        ast::ExprKind::Binary { op, lhs, rhs } => {
            matches!(
                op,
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem
            ) && is_literal(lhs)
                && is_literal(rhs)
        }
        _ => false,
    }
}

fn shift_left(a: i64, b: i64) -> i64 {
    match u32::try_from(b) {
        Ok(s) if s < 64 => a.wrapping_shl(s),
        Ok(_) => 0,
        Err(_) => shift_right(a, b.saturating_neg()),
    }
}

fn shift_right(a: i64, b: i64) -> i64 {
    match u32::try_from(b) {
        Ok(s) if s < 64 => a >> s,
        Ok(_) => {
            if a < 0 {
                -1
            } else {
                0
            }
        }
        Err(_) => shift_left(a, b.saturating_neg()),
    }
}
