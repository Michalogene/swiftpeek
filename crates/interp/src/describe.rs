//! Swift-like textual descriptions of values (`String(describing:)`, interpolation, `print`).

use std::fmt::Write as _;

use crate::value::{PathComp, Value};

/// What a text the engine could not compute shows.
pub(crate) const UNKNOWN_TEXT: &str = "…";

/// `String(describing: v)` / `"\(v)"` (without user `description` overrides).
#[must_use]
pub(crate) fn description(v: &Value) -> String {
    // A `URL` reads as its text; inside another value it stays recognizable.
    if let Value::Native(n) = v
        && &*n.ty == "URL"
        && n.recv.is_none()
    {
        return crate::url::absolute(n);
    }
    let mut out = String::new();
    write_value(&mut out, v, false, 0);
    out
}

/// `String(reflecting: v)`: strings are quoted.
#[must_use]
pub(crate) fn debug_text(v: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, v, true, 0);
    out
}

/// Swift's `Double.description`: shortest round-trip digits, `.0` for integral values,
/// exponent notation below 1e-4 and from 2^53 (`1e+16`).
#[must_use]
pub(crate) fn double_description(x: f64) -> String {
    if x.is_nan() {
        return "nan".to_owned();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf" } else { "-inf" }.to_owned();
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0.0" } else { "0.0" }.to_owned();
    }
    let abs = x.abs();
    if (1e-4..1e16).contains(&abs) {
        let s = format!("{x}");
        if s.contains('.') { s } else { format!("{s}.0") }
    } else {
        // Rust gives `1e16` / `1.5e-5`; Swift writes `1e+16` / `1.5e-05`.
        let s = format!("{x:e}");
        match s.split_once('e') {
            Some((mantissa, exp)) => {
                let (sign, digits) = match exp.strip_prefix('-') {
                    Some(d) => ('-', d),
                    None => ('+', exp),
                };
                let digits = if digits.len() < 2 {
                    format!("0{digits}")
                } else {
                    digits.to_owned()
                };
                format!("{mantissa}e{sign}{digits}")
            }
            None => s,
        }
    }
}

const MAX_DEPTH: usize = 32;

fn write_value(out: &mut String, v: &Value, quoted: bool, depth: usize) {
    if depth > MAX_DEPTH {
        out.push('…');
        return;
    }
    let d = depth + 1;
    match v {
        Value::Void => out.push_str("()"),
        Value::Nil => out.push_str("nil"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(i) => {
            let _ = write!(out, "{i}");
        }
        Value::UInt(u) => {
            let _ = write!(out, "{u}");
        }
        Value::Double(x) => out.push_str(&double_description(*x)),
        Value::Decimal(x) => {
            let _ = write!(out, "{x}");
        }
        Value::Data(x) => out.push_str(&crate::data::description(x)),
        Value::Str(s) => {
            if quoted {
                out.push('"');
                for c in s.chars() {
                    match c {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '\n' => out.push_str("\\n"),
                        '\t' => out.push_str("\\t"),
                        c => out.push(c),
                    }
                }
                out.push('"');
            } else {
                out.push_str(s);
            }
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_value(out, item, true, d);
            }
            out.push(']');
        }
        Value::Set(items) => {
            out.push_str("Set([");
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_value(out, item, true, d);
            }
            out.push_str("])");
        }
        Value::Dict(dict) => {
            if dict.entries.is_empty() {
                out.push_str("[:]");
                return;
            }
            out.push('[');
            for (i, (k, val)) in dict.entries.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_value(out, k, true, d);
                out.push_str(": ");
                write_value(out, val, true, d);
            }
            out.push(']');
        }
        Value::Tuple(t) => {
            out.push('(');
            for (i, (label, val)) in t.0.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                if let Some(l) = label {
                    let _ = write!(out, "{l}: ");
                }
                write_value(out, val, true, d);
            }
            out.push(')');
        }
        Value::Range(r) => {
            if let Some(lo) = &r.lower {
                write_value(out, lo, quoted, d);
            }
            out.push_str(if r.closed { "..." } else { "..<" });
            if let Some(hi) = &r.upper {
                write_value(out, hi, quoted, d);
            }
        }
        Value::Struct(s) => {
            out.push_str(&s.ty.short);
            out.push('(');
            for (i, (prop, val)) in s.ty.stored.iter().zip(&s.fields).enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                let _ = write!(out, "{}: ", prop.name);
                write_value(out, val, true, d);
            }
            out.push(')');
        }
        Value::Object(o) => out.push_str(&o.ty.short),
        Value::Enum(e) => {
            out.push_str(&e.case);
            if !e.payload.is_empty() {
                out.push('(');
                for (i, (label, val)) in e.payload.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    if let Some(l) = label {
                        let _ = write!(out, "{l}: ");
                    }
                    write_value(out, val, true, d);
                }
                out.push(')');
            }
        }
        Value::Func(_) => out.push_str("(Function)"),
        Value::Type(t) => out.push_str(&crate::codable::type_text(t)),
        Value::KeyPath(k) => {
            out.push('\\');
            if let Some(root) = &k.root {
                out.push_str(root);
            }
            for c in &k.comps {
                match c {
                    PathComp::Member(m) => {
                        let _ = write!(out, ".{m}");
                    }
                    PathComp::Index(i) => {
                        out.push('[');
                        write_value(out, i, true, d);
                        out.push(']');
                    }
                    PathComp::Unwrap { forced } => out.push(if *forced { '!' } else { '?' }),
                }
            }
        }
        Value::Binding(_) => out.push_str("Binding"),
        Value::Native(n) => {
            if let Some(recv) = &n.recv {
                write_value(out, recv, true, d);
                let _ = write!(out, ".{}", n.member);
            } else if &*n.member == "init" {
                out.push_str(&n.ty);
            } else {
                let _ = write!(out, "{}.{}", n.ty, n.member);
            }
            if !n.args.is_empty() || &*n.member == "init" {
                out.push('(');
                for (i, (name, val)) in n.args.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    if !name.starts_with('_') && !name.chars().all(|c| c.is_ascii_digit()) {
                        let _ = write!(out, "{name}: ");
                    }
                    write_value(out, val, true, d);
                }
                out.push(')');
            }
        }
        Value::Date(t) => out.push_str(&crate::foundation::iso_date(*t)),
        Value::Uuid(n) => out.push_str(&crate::foundation::uuid_string(**n)),
        // The diagnostic says why; a message is never shown as text of the screen.
        Value::Opaque(_) => out.push_str(UNKNOWN_TEXT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doubles_print_like_swift() {
        for (x, s) in [
            (3.0, "3.0"),
            (0.1, "0.1"),
            (2.5, "2.5"),
            (-1.25, "-1.25"),
            (1e16, "1e+16"),
            (1.5e-5, "1.5e-05"),
            (0.0001, "0.0001"),
            (123_456_789.0, "123456789.0"),
            (f64::INFINITY, "inf"),
            (-0.0, "-0.0"),
        ] {
            assert_eq!(double_description(x), s);
        }
    }
}
