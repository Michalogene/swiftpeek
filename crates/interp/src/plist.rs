//! XML property lists → values, for `PropertyListDecoder` and `PropertyListSerialization` (ADR-0030).
//!
//! The tree is the one of [`crate::json`], plus `Date` and `Data` values. Binary property lists are not
//! read. Anything malformed is an error, never a guess.

use crate::json::MAX_DEPTH;
use crate::value::{Dict, Value};

/// `true` if `bytes` look like an XML property list (what `PropertyListEncoder` writes here is JSON).
pub(crate) fn is_xml(bytes: &[u8]) -> bool {
    let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    text.trim_ascii_start().starts_with(b"<")
}

/// The value of an XML property list, `None` if it is not one.
pub(crate) fn parse(bytes: &[u8]) -> Option<Value> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut r = Reader {
        rest: text.trim_start_matches('\u{feff}'),
    };
    let first = r.tag()?;
    if first.name != "plist" || first.close {
        return None;
    }
    let tag = r.tag()?;
    let v = r.value(&tag, 0)?;
    r.end("plist")?;
    Some(v)
}

struct Reader<'a> {
    rest: &'a str,
}

struct Tag<'a> {
    name: &'a str,
    /// `</name>`.
    close: bool,
    /// `<name/>`.
    empty: bool,
}

impl<'a> Reader<'a> {
    /// The next element tag, after white space, comments and declarations.
    fn tag(&mut self) -> Option<Tag<'a>> {
        loop {
            self.rest = self.rest.trim_start();
            if let Some(after) = self.rest.strip_prefix("<!--") {
                self.rest = after.split_once("-->")?.1;
                continue;
            }
            let (inside, after) = self.rest.strip_prefix('<')?.split_once('>')?;
            self.rest = after;
            if inside.starts_with(['?', '!']) {
                continue;
            }
            let close = inside.starts_with('/');
            let empty = inside.ends_with('/');
            let name = inside.trim_matches('/').split_whitespace().next()?;
            return Some(Tag { name, close, empty });
        }
    }

    fn end(&mut self, name: &str) -> Option<()> {
        let t = self.tag()?;
        (t.close && t.name == name).then_some(())
    }

    /// The text up to the closing tag of `name`.
    fn text(&mut self, tag: &Tag<'_>) -> Option<String> {
        if tag.empty {
            return Some(String::new());
        }
        let mut out = String::new();
        loop {
            let i = self.rest.find('<')?;
            let (text, after) = self.rest.split_at_checked(i)?;
            unescape(text, &mut out)?;
            self.rest = after;
            if let Some(cdata) = after.strip_prefix("<![CDATA[") {
                let (raw, after) = cdata.split_once("]]>")?;
                out.push_str(raw);
                self.rest = after;
                continue;
            }
            self.end(tag.name)?;
            return Some(out);
        }
    }

    /// The next element inside `tag`, `None` (inside) after its closing tag.
    #[allow(clippy::option_option)]
    fn child(&mut self, tag: &Tag<'_>) -> Option<Option<Tag<'a>>> {
        if tag.empty {
            return Some(None);
        }
        let t = self.tag()?;
        match t.close {
            true => (t.name == tag.name).then_some(None),
            false => Some(Some(t)),
        }
    }

    fn value(&mut self, tag: &Tag<'_>, depth: usize) -> Option<Value> {
        if tag.close || depth > MAX_DEPTH {
            return None;
        }
        Some(match tag.name {
            "true" | "false" => {
                if !tag.empty {
                    self.end(tag.name)?;
                }
                Value::Bool(tag.name == "true")
            }
            "string" => Value::str(&self.text(tag)?),
            "integer" => Value::Int(self.text(tag)?.trim().parse().ok()?),
            "real" => Value::Double(self.text(tag)?.trim().parse().ok()?),
            "date" => Value::Date(crate::dates::parse_iso8601(self.text(tag)?.trim(), true)?),
            "data" => {
                let text: String = self.text(tag)?.split_whitespace().collect();
                Value::data(&crate::data::from_base64(&text)?)
            }
            "array" => {
                let mut items = Vec::new();
                while let Some(t) = self.child(tag)? {
                    items.push(self.value(&t, depth + 1)?);
                }
                Value::array(items)
            }
            "dict" => {
                let mut d = Dict::default();
                while let Some(t) = self.child(tag)? {
                    (t.name == "key").then_some(())?;
                    let key = self.text(&t)?;
                    let t = self.tag()?;
                    let v = self.value(&t, depth + 1)?;
                    d.insert(Value::str(&key), v);
                }
                Value::Dict(std::rc::Rc::new(d))
            }
            _ => return None,
        })
    }
}

/// Appends `text` to `out` without its XML entities.
fn unescape(text: &str, out: &mut String) -> Option<()> {
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        let (entity, after) = after.split_once(';')?;
        out.push(match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            e => {
                let code = e.strip_prefix('#')?;
                let n = match code.strip_prefix('x') {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => code.parse().ok()?,
                };
                char::from_u32(n)?
            }
        });
        rest = after;
    }
    out.push_str(rest);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Option<String> {
        parse(s.as_bytes()).map(|v| crate::describe::description(&v))
    }

    #[test]
    fn reads_every_element() {
        let s = "<?xml version=\"1.0\"?><!DOCTYPE plist PUBLIC \"a\" \"b\"><plist version=\"1.0\"><!-- c --><dict>\
                 <key>a</key><array><string>x &amp; &#65;<![CDATA[<b>]]></string><integer>-3</integer><real>1.5</real></array>\
                 <key>t</key><true/><key>e</key><array/><key>s</key><string/></dict></plist>";
        assert_eq!(
            text(s).as_deref(),
            Some("[\"a\": [\"x & A<b>\", -3, 1.5], \"t\": true, \"e\": [], \"s\": \"\"]")
        );
    }

    #[test]
    fn rejects_what_is_malformed() {
        for s in [
            "",
            "<plist>",
            "<plist><dict></plist>",
            "<plist><dict><string>a</string></dict></plist>",
            "<plist><string>&nope;</string></plist>",
            "<plist><string>é",
            "<a></a>",
        ] {
            assert!(text(s).is_none(), "{s}");
        }
        let deep = format!("<plist>{}", "<array>".repeat(5000));
        assert!(text(&deep).is_none());
    }
}
