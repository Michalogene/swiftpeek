//! `URL` values: a registry native whose argument is its text (`URL(string:)`) or its path
//! (`URL(fileURLWithPath:)`), with the parts and the derived URLs UI code reads.

use std::rc::Rc;

use crate::stdlib::Args;
use crate::value::{NativeValue, Value};

const METHODS: &[&str] = &[
    "path",
    "host",
    "query",
    "appendingPathComponent",
    "appendingPathExtension",
    "appending",
    "deletingLastPathComponent",
    "deletingPathExtension",
    "startAccessingSecurityScopedResource",
    "stopAccessingSecurityScopedResource",
    "checkResourceIsReachable",
    "formatted",
];

/// `true` if a `URL` has the member `name`.
pub(crate) fn has_member(n: &NativeValue, name: &str) -> bool {
    is_method(name) || property(n, name).is_some()
}

/// `true` if `name` is called (`url.appending(path:)`), not read.
pub(crate) fn is_method(name: &str) -> bool {
    METHODS.contains(&name)
}

/// A `URL` with this text, `nil` (`None`) if it cannot be one.
pub(crate) fn from_string(s: &str) -> Option<Value> {
    if s.is_empty() || s.starts_with(':') {
        return None;
    }
    Some(make(s))
}

fn make(text: &str) -> Value {
    Value::native(
        "URL",
        "init",
        None,
        vec![(Rc::from("string"), Value::str(text))],
    )
}

/// The text of a `URL` value.
pub(crate) fn absolute(n: &NativeValue) -> String {
    let text = |name: &str| match n.arg(name) {
        Some(Value::Str(s)) => Some(s.to_string()),
        _ => None,
    };
    if let Some(s) = text("absoluteString") {
        return s;
    }
    if let Some(p) = ["path", "fileURLWithPath", "filePath"]
        .iter()
        .find_map(|l| text(l))
    {
        return format!(
            "file://{}{}",
            if p.starts_with('/') { "" } else { "/" },
            encode(&p, "/")
        );
    }
    let s = text("string").unwrap_or_default();
    match n.arg("relativeTo") {
        Some(Value::Native(base)) if !s.contains("://") => join(&absolute(base), &s),
        _ => s,
    }
}

/// `relative` against the URL `base`.
fn join(base: &str, relative: &str) -> String {
    let p = split(base);
    let path = if relative.starts_with('/') {
        relative.to_owned()
    } else {
        let dir = p.path.rsplit_once('/').map_or("", |(d, _)| d);
        format!("{dir}/{relative}")
    };
    format!("{}{path}", p.origin)
}

#[derive(Debug, Default)]
struct Parts<'a> {
    /// `https://user@host:80`.
    origin: &'a str,
    scheme: Option<&'a str>,
    user: Option<&'a str>,
    host: Option<&'a str>,
    port: Option<&'a str>,
    path: &'a str,
    query: Option<&'a str>,
    fragment: Option<&'a str>,
}

fn split(text: &str) -> Parts<'_> {
    let mut p = Parts::default();
    let (rest, fragment) = text
        .split_once('#')
        .map_or((text, None), |(r, f)| (r, Some(f)));
    p.fragment = fragment;
    let (rest, query) = rest
        .split_once('?')
        .map_or((rest, None), |(r, q)| (r, Some(q)));
    p.query = query;
    let Some((scheme, after)) = rest.split_once(':').filter(|(s, _)| {
        s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    }) else {
        p.path = rest;
        return p;
    };
    p.scheme = Some(scheme);
    let Some(authority) = after.strip_prefix("//") else {
        p.path = after;
        p.origin = rest.get(..scheme.len() + 1).unwrap_or("");
        return p;
    };
    let end = authority.find('/').unwrap_or(authority.len());
    let (authority, path) = authority.split_at(end);
    p.path = path;
    p.origin = rest.get(..rest.len() - path.len()).unwrap_or("");
    let (user, host) = authority
        .rsplit_once('@')
        .map_or((None, authority), |(u, h)| (Some(u), h));
    p.user = user;
    let (host, port) = host
        .rsplit_once(':')
        .map_or((host, None), |(h, port)| (h, Some(port)));
    p.host = Some(host).filter(|h| !h.is_empty());
    p.port = port;
    p
}

/// `true` for a character a URL part keeps as it is.
fn plain(c: char, extra: &str) -> bool {
    c.is_ascii_alphanumeric() || "-._~!$&'()*+,;=:@".contains(c) || extra.contains(c)
}

/// `text` percent-encoded, the characters of `extra` kept.
pub(crate) fn encode(text: &str, extra: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if plain(c, extra) {
            out.push(c);
        } else {
            for b in c.encode_utf8(&mut [0u8; 4]).bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

/// `text` without its percent escapes, `None` if they are not valid.
pub(crate) fn decode(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        if b != b'%' {
            out.push(b);
            continue;
        }
        let hex = [bytes.next()?, bytes.next()?];
        let hex = std::str::from_utf8(&hex).ok()?;
        out.push(u8::from_str_radix(hex, 16).ok()?);
    }
    String::from_utf8(out).ok()
}

/// A property of a `URL`, or the result of a method called without arguments.
pub(crate) fn property(n: &NativeValue, name: &str) -> Option<Value> {
    let text = absolute(n);
    let p = split(&text);
    let path = decode(p.path).unwrap_or_else(|| p.path.to_owned());
    let path = match path.strip_suffix('/') {
        Some(s) if !s.is_empty() => s.to_owned(),
        _ => path,
    };
    let last = path.rsplit('/').next().unwrap_or("").to_owned();
    let optional = |s: Option<&str>| s.map_or(Value::Nil, Value::str);
    Some(match name {
        "absoluteString" | "relativeString" | "description" => Value::str(&text),
        "absoluteURL" | "standardized" | "standardizedFileURL" => make(&text),
        "path" | "relativePath" => Value::str(&path),
        "scheme" => optional(p.scheme),
        "host" => optional(p.host),
        "user" => optional(p.user),
        "query" => optional(p.query),
        "fragment" => optional(p.fragment),
        "port" => p
            .port
            .and_then(|s| s.parse::<i64>().ok())
            .map_or(Value::Nil, Value::Int),
        "lastPathComponent" => Value::str(if last.is_empty() && path == "/" {
            "/"
        } else {
            &last
        }),
        "pathExtension" => Value::str(extension(&last)),
        "pathComponents" => {
            let mut out = Vec::new();
            if path.starts_with('/') {
                out.push(Value::str("/"));
            }
            out.extend(path.split('/').filter(|s| !s.is_empty()).map(Value::str));
            Value::array(out)
        }
        "isFileURL" => Value::Bool(p.scheme == Some("file")),
        "hasDirectoryPath" => Value::Bool(p.path.ends_with('/')),
        _ => return None,
    })
}

fn extension(file: &str) -> &str {
    match file.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext,
        _ => "",
    }
}

/// A method of `URL`.
pub(crate) fn call(n: &NativeValue, method: &str, args: &Args) -> Value {
    let text = absolute(n);
    let p = split(&text);
    let arg = |label: Option<&str>| {
        args.iter()
            .find(|(l, _)| l.as_deref() == label)
            .map(|(_, v)| crate::describe::description(v))
    };
    let tail = || {
        let query = p.query.map(|q| format!("?{q}")).unwrap_or_default();
        let fragment = p.fragment.map(|f| format!("#{f}")).unwrap_or_default();
        format!("{query}{fragment}")
    };
    let append = |part: &str| {
        let base = p.path.trim_end_matches('/');
        let part = encode(part.trim_start_matches('/'), "/");
        make(&format!("{}{base}/{part}{}", p.origin, tail()))
    };
    match method {
        "appendingPathComponent" => append(&arg(None).unwrap_or_default()),
        "appending" => {
            if let Some(part) = arg(Some("path")).or_else(|| arg(Some("component"))) {
                return append(&part);
            }
            let Some((_, Value::Array(items))) = args
                .iter()
                .find(|(l, _)| l.as_deref() == Some("queryItems"))
            else {
                return make(&text);
            };
            let mut query: Vec<String> = p.query.map(str::to_owned).into_iter().collect();
            query.extend(items.iter().map(query_item));
            make(&format!("{}{}?{}", p.origin, p.path, query.join("&")))
        }
        "appendingPathExtension" => make(&format!(
            "{}{}.{}{}",
            p.origin,
            p.path,
            arg(None).unwrap_or_default(),
            tail()
        )),
        "deletingLastPathComponent" => {
            let dir = p.path.trim_end_matches('/').rsplit_once('/');
            make(&format!("{}{}/", p.origin, dir.map_or("", |(d, _)| d)))
        }
        "deletingPathExtension" => {
            let last = p.path.rsplit('/').next().unwrap_or("");
            let ext = extension(last);
            let cut = if ext.is_empty() { 0 } else { ext.len() + 1 };
            let path = p.path.get(..p.path.len() - cut).unwrap_or(p.path);
            make(&format!("{}{path}{}", p.origin, tail()))
        }
        "startAccessingSecurityScopedResource" => Value::Bool(true),
        "stopAccessingSecurityScopedResource" => Value::Void,
        "checkResourceIsReachable" => Value::Bool(false),
        "formatted" => Value::str(&text),
        other => property(n, other).unwrap_or(Value::Nil),
    }
}

/// `name=value` of a `URLQueryItem`.
fn query_item(v: &Value) -> String {
    let part = |n: &str| crate::codable::field(v, n);
    let text =
        |v: &Value| encode(&crate::describe::description(v), "/?").replace(['&', '+', '='], "");
    match part("value") {
        Value::Nil => text(&part("name")),
        value => format!("{}={}", text(&part("name")), text(&value)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(url: &str, name: &str) -> String {
        match from_string(url) {
            Some(Value::Native(n)) => {
                crate::describe::debug_text(&property(&n, name).unwrap_or(Value::Void))
            }
            _ => "no url".to_owned(),
        }
    }

    #[test]
    fn parts() {
        const U: &str = "https://me@example.com:8080/a%20b/photo.large.png?size=2&q#top";
        for (name, want) in [
            ("scheme", "\"https\""),
            ("host", "\"example.com\""),
            ("port", "8080"),
            ("user", "\"me\""),
            ("path", "\"/a b/photo.large.png\""),
            ("query", "\"size=2&q\""),
            ("fragment", "\"top\""),
            ("lastPathComponent", "\"photo.large.png\""),
            ("pathExtension", "\"png\""),
            ("pathComponents", "[\"/\", \"a b\", \"photo.large.png\"]"),
            ("isFileURL", "false"),
        ] {
            assert_eq!(read(U, name), want, "{name}");
        }
        assert_eq!(read("mailto:a@b.c", "scheme"), "\"mailto\"");
        assert_eq!(read("example.com/x", "host"), "nil");
        assert_eq!(read("", "host"), "no url");
    }

    #[test]
    fn derived() {
        let Some(Value::Native(n)) = from_string("https://example.com/api/v1?k=1") else {
            unreachable!("a valid URL");
        };
        let text = |v: Value| match v {
            Value::Native(n) => absolute(&n),
            v => crate::describe::description(&v),
        };
        let one = |l: Option<&str>, s: &str| vec![(l.map(Rc::from), Value::str(s))];
        assert_eq!(
            text(call(&n, "appending", &one(Some("path"), "items/é"))),
            "https://example.com/api/v1/items/%C3%A9?k=1"
        );
        assert_eq!(
            text(call(&n, "deletingLastPathComponent", &Vec::new())),
            "https://example.com/api/"
        );
        assert_eq!(decode("a%20b").as_deref(), Some("a b"));
        assert_eq!(decode("a%2"), None);
    }
}
