//! `Data` (ADR-0030): bytes, base64, and the members UI code uses.

use std::rc::Rc;

use swiftpeek_syntax::Span;

use crate::interp::{Ctx, Interp, R};
use crate::stdlib::Args;
use crate::value::Value;

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Methods of `Data`; the sequence methods are those of an array of its bytes.
pub(crate) const METHODS: &[&str] = &[
    "base64EncodedString",
    "base64EncodedData",
    "write",
    "append",
    "map",
    "filter",
    "reduce",
    "forEach",
    "contains",
    "prefix",
    "suffix",
    "dropFirst",
    "dropLast",
    "subdata",
    "enumerated",
];

/// `bytes` in base64.
pub(crate) fn to_base64(bytes: &[u8]) -> String {
    let digit = |n: u32| {
        ALPHABET
            .get((n & 63) as usize)
            .map_or('=', |b| char::from(*b))
    };
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let at = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let n = (at(0) << 16) | (at(1) << 8) | at(2);
        out.push(digit(n >> 18));
        out.push(digit(n >> 12));
        out.push(if chunk.len() > 1 { digit(n >> 6) } else { '=' });
        out.push(if chunk.len() > 2 { digit(n) } else { '=' });
    }
    out
}

/// The bytes of a base64 text, `None` if it is malformed.
pub(crate) fn from_base64(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let body = text.trim_end_matches('=');
    if text.len() - body.len() > 2 {
        return None;
    }
    let mut out = Vec::with_capacity(body.len() / 4 * 3 + 2);
    let (mut acc, mut bits) = (0u32, 0u32);
    for b in body.bytes() {
        let v = ALPHABET.iter().position(|a| *a == b)?;
        acc = (acc << 6) | u32::try_from(v).ok()?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xff).ok()?);
        }
    }
    Some(out)
}

/// The bytes of a value that stands for bytes: `Data`, `"…".utf8`, `[UInt8]`.
pub(crate) fn bytes_of(v: &Value) -> Option<Vec<u8>> {
    match v {
        Value::Data(d) => Some(d.to_vec()),
        Value::Str(s) => Some(s.as_bytes().to_vec()),
        Value::Array(l) => l
            .iter()
            .map(|x| match x {
                Value::Int(i) => u8::try_from(*i).ok(),
                _ => None,
            })
            .collect(),
        Value::Nil | Value::Void => Some(Vec::new()),
        _ => None,
    }
}

/// The bytes as an array of integers.
pub(crate) fn elements(d: &[u8]) -> Value {
    Value::array(d.iter().map(|b| Value::Int(i64::from(*b))).collect())
}

/// Properties of `Data`.
pub(crate) fn property(d: &Rc<[u8]>, name: &str) -> Option<Value> {
    let len = || i64::try_from(d.len()).unwrap_or(i64::MAX);
    let byte = |b: Option<&u8>| b.map_or(Value::Nil, |b| Value::Int(i64::from(*b)));
    Some(match name {
        "count" | "endIndex" => Value::Int(len()),
        "startIndex" => Value::Int(0),
        "isEmpty" => Value::Bool(d.is_empty()),
        "first" => byte(d.first()),
        "last" => byte(d.last()),
        "description" => Value::str(&description(d)),
        _ => return None,
    })
}

/// `42 bytes`.
pub(crate) fn description(d: &[u8]) -> String {
    match d.len() {
        1 => "1 byte".to_owned(),
        n => format!("{n} bytes"),
    }
}

/// Non-mutating methods of `Data`.
pub(crate) fn call(
    interp: &mut Interp,
    d: &Rc<[u8]>,
    method: &str,
    args: Args,
    span: Span,
    ctx: &Ctx,
) -> R<Value> {
    Ok(match method {
        "base64EncodedString" => Value::str(&to_base64(d)),
        "base64EncodedData" => Value::data(to_base64(d).as_bytes()),
        // Nothing is written to the disk.
        "write" => Value::Void,
        "subdata" | "prefix" | "suffix" | "dropFirst" | "dropLast" => {
            let method = if method == "subdata" {
                let Some((_, Value::Range(r))) = args.first() else {
                    return Ok(Value::Data(Rc::clone(d)));
                };
                let (lo, hi) = r.int_bounds().unwrap_or((0, 0));
                let at = |i: i64| usize::try_from(i).unwrap_or(usize::MAX);
                return Ok(d.get(at(lo)..at(hi)).map_or(Value::Nil, Value::data));
            } else {
                method
            };
            let part = crate::stdlib::seq_method(interp, &elements(d), method, args, span, ctx)?;
            bytes_of(&part).map_or(Value::Nil, |b| Value::data(&b))
        }
        _ => return crate::stdlib::seq_method(interp, &elements(d), method, args, span, ctx),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64() {
        for (plain, text) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(to_base64(plain.as_bytes()), text);
            assert_eq!(from_base64(text).as_deref(), Some(plain.as_bytes()));
        }
        for bad in ["Zg=", "Z", "Zm9*", "===="] {
            assert_eq!(from_base64(bad), None, "{bad}");
        }
    }
}
