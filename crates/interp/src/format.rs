//! `printf`-style formatting for `String(format:)` and `\(x, specifier: "%.1f")`.

use crate::describe::{description, double_description};
use crate::value::Value;

/// Formats `args` with the C format string `fmt` (`%d %i %ld %lld %u %f %e %g %@ %s %x %X %o
/// %c %%`, flags `-+ 0#`, width, precision, `%1$@` positions).
#[must_use]
pub(crate) fn sprintf(fmt: &str, args: &[Value]) -> String {
    let chars: Vec<char> = fmt.chars().collect();
    let mut out = String::new();
    let mut next = 0usize;
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        i += 1;
        if c != '%' {
            out.push(c);
            continue;
        }
        if chars.get(i) == Some(&'%') {
            out.push('%');
            i += 1;
            continue;
        }
        // Positional `%2$@`.
        let start = i;
        let mut position = None;
        while chars.get(i).is_some_and(char::is_ascii_digit) {
            i += 1;
        }
        if chars.get(i) == Some(&'$') && i > start {
            let n: String = chars.get(start..i).unwrap_or(&[]).iter().collect();
            position = n.parse::<usize>().ok().map(|n| n.saturating_sub(1));
            i += 1;
        } else {
            i = start;
        }
        let mut left = false;
        let mut plus = false;
        let mut zero = false;
        let mut space = false;
        while let Some(&f) = chars.get(i) {
            match f {
                '-' => left = true,
                '+' => plus = true,
                '0' => zero = true,
                ' ' => space = true,
                '#' => {}
                _ => break,
            }
            i += 1;
        }
        let mut width = 0usize;
        while let Some(d) = chars.get(i).and_then(|c| c.to_digit(10)) {
            width = width
                .saturating_mul(10)
                .saturating_add(d as usize)
                .min(1000);
            i += 1;
        }
        let mut precision = None;
        if chars.get(i) == Some(&'.') {
            i += 1;
            let mut p = 0usize;
            while let Some(d) = chars.get(i).and_then(|c| c.to_digit(10)) {
                p = p.saturating_mul(10).saturating_add(d as usize).min(100);
                i += 1;
            }
            precision = Some(p);
        }
        while chars
            .get(i)
            .is_some_and(|c| matches!(c, 'l' | 'h' | 'q' | 'L' | 'z' | 't' | 'j'))
        {
            i += 1;
        }
        let Some(&conv) = chars.get(i) else {
            break;
        };
        i += 1;
        let index = position.unwrap_or_else(|| {
            let n = next;
            next += 1;
            n
        });
        let arg = args.get(index).cloned().unwrap_or(Value::Int(0));
        let mut body = match conv {
            'd' | 'i' | 'u' => {
                let n = as_int(&arg);
                let mut s = n.unsigned_abs().to_string();
                if let Some(p) = precision {
                    while s.len() < p {
                        s.insert(0, '0');
                    }
                }
                sign(n < 0, plus, space, s)
            }
            'f' | 'F' => {
                let x = as_f64(&arg);
                let s = format!("{:.*}", precision.unwrap_or(6), x.abs());
                sign(x.is_sign_negative() && x != 0.0, plus, space, s)
            }
            'e' | 'E' => {
                let x = as_f64(&arg);
                let s = c_exp(x.abs(), precision.unwrap_or(6));
                let s = if conv == 'E' { s.to_uppercase() } else { s };
                sign(x < 0.0, plus, space, s)
            }
            'g' | 'G' => {
                let x = as_f64(&arg);
                sign(
                    x < 0.0,
                    plus,
                    space,
                    c_general(x.abs(), precision.unwrap_or(6)),
                )
            }
            'x' => format!("{:x}", as_int(&arg)),
            'X' => format!("{:X}", as_int(&arg)),
            'o' => format!("{:o}", as_int(&arg)),
            'c' => u32::try_from(as_int(&arg))
                .ok()
                .and_then(char::from_u32)
                .map(String::from)
                .unwrap_or_default(),
            '@' | 's' => {
                let s = description(&arg);
                match precision {
                    Some(p) => s.chars().take(p).collect(),
                    None => s,
                }
            }
            other => {
                // Unknown conversion: keep it verbatim.
                format!("%{other}")
            }
        };
        let len = body.chars().count();
        if len < width {
            let pad = width - len;
            if left {
                body.push_str(&" ".repeat(pad));
            } else if zero
                && matches!(
                    conv,
                    'd' | 'i' | 'u' | 'x' | 'X' | 'o' | 'f' | 'F' | 'e' | 'E' | 'g' | 'G'
                )
            {
                let (sign_part, digits) = match body.chars().next() {
                    Some(c @ ('-' | '+' | ' ')) => {
                        (c.to_string(), body.get(1..).unwrap_or("").to_owned())
                    }
                    _ => (String::new(), body.clone()),
                };
                body = format!("{sign_part}{}{digits}", "0".repeat(pad));
            } else {
                body = format!("{}{body}", " ".repeat(pad));
            }
        }
        out.push_str(&body);
    }
    out
}

fn sign(negative: bool, plus: bool, space: bool, s: String) -> String {
    if negative {
        format!("-{s}")
    } else if plus {
        format!("+{s}")
    } else if space {
        format!(" {s}")
    } else {
        s
    }
}

#[allow(clippy::cast_possible_truncation)]
fn as_int(v: &Value) -> i64 {
    match v {
        Value::Int(i) => *i,
        Value::Double(x) if x.is_finite() => *x as i64,
        Value::Bool(b) => i64::from(*b),
        _ => 0,
    }
}

#[allow(clippy::cast_precision_loss)]
fn as_f64(v: &Value) -> f64 {
    match v {
        Value::Int(i) => *i as f64,
        Value::Double(x) => *x,
        _ => 0.0,
    }
}

/// C-style `%e`: `1.500000e+03`.
fn c_exp(x: f64, precision: usize) -> String {
    if !x.is_finite() {
        return double_description(x);
    }
    let s = format!("{x:.precision$e}");
    match s.split_once('e') {
        Some((m, e)) => {
            let (sign, digits) = match e.strip_prefix('-') {
                Some(d) => ('-', d),
                None => ('+', e),
            };
            format!("{m}e{sign}{digits:0>2}")
        }
        None => s,
    }
}

/// C-style `%g`.
#[allow(clippy::cast_possible_truncation)]
fn c_general(x: f64, precision: usize) -> String {
    if !x.is_finite() {
        return double_description(x);
    }
    let p = precision.max(1);
    if x == 0.0 {
        return "0".to_owned();
    }
    let exp = x.log10().floor() as i64;
    let p_i = i64::try_from(p).unwrap_or(6);
    if exp < -4 || exp >= p_i {
        let s = c_exp(x, p - 1);
        trim_exp_zeros(&s)
    } else {
        let decimals = usize::try_from(p_i - 1 - exp).unwrap_or(0);
        trim_zeros(&format!("{x:.decimals$}"))
    }
}

fn trim_zeros(s: &str) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        s.to_owned()
    }
}

fn trim_exp_zeros(s: &str) -> String {
    match s.split_once('e') {
        Some((m, e)) => format!("{}e{e}", trim_zeros(m)),
        None => s.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(fmt: &str, args: &[Value]) -> String {
        sprintf(fmt, args)
    }

    #[test]
    fn conversions() {
        assert_eq!(f("%.1f", &[Value::Double(2.04159)]), "2.0");
        assert_eq!(f("%.2f%%", &[Value::Double(12.5)]), "12.50%");
        assert_eq!(f("%d items", &[Value::Int(3)]), "3 items");
        assert_eq!(f("%03d", &[Value::Int(7)]), "007");
        assert_eq!(f("%5.1f|", &[Value::Double(-2.25)]), " -2.2|");
        assert_eq!(f("%-4d|", &[Value::Int(5)]), "5   |");
        assert_eq!(f("%@ and %@", &[Value::str("a"), Value::Int(2)]), "a and 2");
        assert_eq!(f("%2$@ %1$@", &[Value::str("a"), Value::str("b")]), "b a");
        assert_eq!(f("%x", &[Value::Int(255)]), "ff");
        assert_eq!(f("%e", &[Value::Double(1500.0)]), "1.500000e+03");
        assert_eq!(f("%g", &[Value::Double(0.5)]), "0.5");
        assert_eq!(f("%lld", &[Value::Int(-42)]), "-42");
        assert_eq!(f("%+d", &[Value::Int(4)]), "+4");
        assert_eq!(f("100%", &[]), "100");
        assert_eq!(f("%d", &[]), "0");
        assert_eq!(f("%.0f", &[Value::Int(2)]), "2");
    }
}
