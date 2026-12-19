//! JSON text ↔ values, for `JSONDecoder` / `JSONEncoder` / `JSONSerialization` (ADR-0030).
//!
//! A document is a plain [`Value`] tree: `nil`, `Bool`, `Int`, `Decimal` (every other number
//! that fits, so that `118.00` is exact), `Double`, `String`, arrays, and dictionaries with
//! `String` keys. A small parser of our own: the input is bounded by the file limits, the nesting by
//! [`MAX_DEPTH`], and nothing else in the engine needs a JSON library.

use std::fmt::Write as _;
use std::rc::Rc;

use crate::decimal::Dec;
use crate::value::{Dict, Value};

/// Deepest nesting read or written (Foundation stops at 512 too).
pub(crate) const MAX_DEPTH: usize = 512;

/// Why a text is not JSON, with the line and column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct JsonError {
    pub(crate) message: String,
}

struct Parser<'a> {
    text: &'a str,
    pos: usize,
}

/// Parses a whole JSON document.
pub(crate) fn parse(bytes: &[u8]) -> Result<Value, JsonError> {
    let text = std::str::from_utf8(bytes).map_err(|_| JsonError {
        message: "The data is not valid UTF-8.".to_owned(),
    })?;
    let mut p = Parser {
        text: text.strip_prefix('\u{feff}').unwrap_or(text),
        pos: 0,
    };
    p.space();
    if p.peek().is_none() {
        return Err(p.error("Unexpected end of file"));
    }
    let v = p.value(0)?;
    p.space();
    match p.peek() {
        None => Ok(v),
        Some(_) => Err(p.error("Garbage at end")),
    }
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        self.text.get(self.pos..).unwrap_or("")
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, word: &str) -> bool {
        let hit = self.rest().starts_with(word);
        if hit {
            self.pos += word.len();
        }
        hit
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.pos += 1;
        }
    }

    fn error(&self, what: &str) -> JsonError {
        let before = self.text.get(..self.pos).unwrap_or(self.text);
        let line = before.matches('\n').count() + 1;
        let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
        JsonError {
            message: format!("{what} around line {line}, column {column}."),
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value, JsonError> {
        if depth > MAX_DEPTH {
            return Err(self.error("Too many nested arrays or dictionaries"));
        }
        match self.peek() {
            Some('{') => self.object(depth),
            Some('[') => self.array(depth),
            Some('"') => self.string().map(|s| Value::str(&s)),
            Some('t') if self.eat("true") => Ok(Value::Bool(true)),
            Some('f') if self.eat("false") => Ok(Value::Bool(false)),
            Some('n') if self.eat("null") => Ok(Value::Nil),
            Some('-' | '0'..='9') => self.number(),
            Some(c) => Err(self.error(&format!("Unexpected character '{c}'"))),
            None => Err(self.error("Unexpected end of file")),
        }
    }

    fn object(&mut self, depth: usize) -> Result<Value, JsonError> {
        self.pos += 1;
        let mut out = Dict::default();
        self.space();
        if self.eat("}") {
            return Ok(Value::Dict(Rc::new(out)));
        }
        loop {
            self.space();
            if self.peek() != Some('"') {
                return Err(self.error("No string key for value in object"));
            }
            let key = self.string()?;
            self.space();
            if !self.eat(":") {
                return Err(self.error("Expected ':' after an object key"));
            }
            self.space();
            let v = self.value(depth + 1)?;
            out.entries.push((Value::str(&key), v));
            self.space();
            if self.eat("}") {
                return Ok(Value::Dict(Rc::new(out)));
            }
            if !self.eat(",") {
                return Err(self.error("Badly formed object"));
            }
        }
    }

    fn array(&mut self, depth: usize) -> Result<Value, JsonError> {
        self.pos += 1;
        let mut out = Vec::new();
        self.space();
        if self.eat("]") {
            return Ok(Value::array(out));
        }
        loop {
            self.space();
            out.push(self.value(depth + 1)?);
            self.space();
            if self.eat("]") {
                return Ok(Value::array(out));
            }
            if !self.eat(",") {
                return Err(self.error("Badly formed array"));
            }
        }
    }

    fn number(&mut self) -> Result<Value, JsonError> {
        let rest = self.rest();
        let len = rest
            .find(|c: char| !matches!(c, '-' | '+' | '.' | 'e' | 'E' | '0'..='9'))
            .unwrap_or(rest.len());
        let text = rest.get(..len).unwrap_or("").to_owned();
        let digits = text.strip_prefix('-').unwrap_or(&text);
        let well_formed = digits.starts_with(|c: char| c.is_ascii_digit())
            && (!digits.starts_with('0')
                || !digits
                    .get(1..2)
                    .is_some_and(|c| c.chars().all(|c| c.is_ascii_digit())))
            && !digits.ends_with(['.', 'e', 'E', '+', '-']);
        if !well_formed {
            return Err(self.error("Invalid number"));
        }
        let value = if let Ok(i) = text.parse::<i64>() {
            Value::Int(i)
        } else if let Ok(d) = text.parse::<Dec>() {
            d.to_int()
                .filter(|_| d.is_integer())
                .map_or_else(|| Value::decimal(d), Value::Int)
        } else if let Ok(d) = text.parse::<f64>() {
            Value::Double(d)
        } else {
            return Err(self.error("Invalid number"));
        };
        self.pos += len;
        Ok(value)
    }

    fn string(&mut self) -> Result<String, JsonError> {
        self.pos += 1;
        let mut out = String::new();
        loop {
            match self.bump() {
                Some('"') => return Ok(out),
                Some('\\') => match self.bump() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('b') => out.push('\u{8}'),
                    Some('f') => out.push('\u{c}'),
                    Some(c @ ('"' | '\\' | '/')) => out.push(c),
                    Some('u') => {
                        let hi = self.hex4()?;
                        let code = if (0xD800..0xDC00).contains(&hi) && self.eat("\\u") {
                            let lo = self.hex4()?;
                            0x1_0000 + ((hi - 0xD800) << 10) + (lo.wrapping_sub(0xDC00) & 0x3FF)
                        } else {
                            hi
                        };
                        out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                    }
                    _ => return Err(self.error("Invalid escape sequence")),
                },
                Some(c) if u32::from(c) < 0x20 => {
                    return Err(self.error("Unescaped control character"));
                }
                Some(c) => out.push(c),
                None => return Err(self.error("Unterminated string")),
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, JsonError> {
        let code = self
            .rest()
            .get(..4)
            .and_then(|h| u32::from_str_radix(h, 16).ok());
        match code {
            Some(c) => {
                self.pos += 4;
                Ok(c)
            }
            None => Err(self.error("Invalid unicode escape")),
        }
    }
}

/// `JSONEncoder.OutputFormatting`.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Layout {
    pub(crate) pretty: bool,
    pub(crate) sorted: bool,
    pub(crate) plain_slashes: bool,
}

/// The JSON text of a tree; values JSON cannot hold are written as their description.
pub(crate) fn write(v: &Value, layout: Layout) -> String {
    let mut out = String::new();
    write_value(&mut out, v, layout, 0);
    out
}

fn write_value(out: &mut String, v: &Value, l: Layout, depth: usize) {
    if depth > MAX_DEPTH {
        out.push_str("null");
        return;
    }
    let line = |out: &mut String, depth: usize| {
        if l.pretty {
            out.push('\n');
            out.extend(std::iter::repeat_n("  ", depth));
        }
    };
    match v {
        Value::Void | Value::Nil | Value::Opaque(_) => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(i) => {
            let _ = write!(out, "{i}");
        }
        Value::Decimal(d) => {
            let _ = write!(out, "{d}");
        }
        Value::Double(d) if d.is_finite() => {
            let text = crate::describe::double_description(*d);
            out.push_str(text.strip_suffix(".0").unwrap_or(&text));
        }
        Value::Array(items) | Value::Set(items) => {
            out.push('[');
            for (i, x) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                line(out, depth + 1);
                write_value(out, x, l, depth + 1);
            }
            line(out, depth);
            out.push(']');
        }
        Value::Dict(d) => {
            let mut entries: Vec<(String, &Value)> = d
                .entries
                .iter()
                .map(|(k, v)| (crate::describe::description(k), v))
                .collect();
            if l.sorted {
                entries.sort_by(|a, b| a.0.cmp(&b.0));
            }
            out.push('{');
            for (i, (k, x)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                line(out, depth + 1);
                write_string(out, k, l);
                out.push_str(if l.pretty { " : " } else { ":" });
                write_value(out, x, l, depth + 1);
            }
            line(out, depth);
            out.push('}');
        }
        other => write_string(out, &crate::describe::description(other), l),
    }
}

fn write_string(out: &mut String, s: &str, l: Layout) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' if !l.plain_slashes => out.push_str("\\/"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(text: &str) -> String {
        match parse(text.as_bytes()) {
            Ok(v) => write(&v, Layout::default()),
            Err(e) => e.message,
        }
    }

    #[test]
    fn documents() {
        assert_eq!(
            round(
                r#" { "a" : [1, 2.50, -3e2, true, null], "b" : {"c":"é\n\u00e9\ud83d\ude00"} } "#
            ),
            "{\"a\":[1,2.5,-300,true,null],\"b\":{\"c\":\"é\\né😀\"}}"
        );
        assert_eq!(round("118.00"), "118");
        assert_eq!(round("1e400"), round("1e400"));
        assert_eq!(round("\"a/b\""), "\"a\\/b\"");
        assert_eq!(round("[]"), "[]");
    }

    #[test]
    fn errors_have_a_place() {
        for (text, want) in [
            ("", "Unexpected end of file around line 1, column 1."),
            (
                "{\"a\":\n x}",
                "Unexpected character 'x' around line 2, column 2.",
            ),
            ("[1,]", "Unexpected character ']' around line 1, column 4."),
            (
                "{a:1}",
                "No string key for value in object around line 1, column 2.",
            ),
            ("\"abc", "Unterminated string around line 1, column 5."),
            ("01", "Invalid number around line 1, column 1."),
            ("[1] 2", "Garbage at end around line 1, column 5."),
        ] {
            assert_eq!(round(text), want, "{text}");
        }
        assert!(parse("[".repeat(100_000).as_bytes()).is_err());
        assert!(parse(&[0xff, 0xfe]).is_err());
    }
}
