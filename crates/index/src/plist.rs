//! A total reader for old-style (OpenStep) property lists, the format of Xcode's
//! `project.pbxproj`: `{ key = value; }` dictionaries, `( a, b, )` arrays, quoted and bare
//! strings, `<hex>` data, `/* */` and `//` comments. Broken input yields what was read so far,
//! never a panic.

use std::collections::BTreeMap;

/// Deepest nesting read (Xcode writes 3–4 levels).
const MAX_DEPTH: usize = 64;

/// A property list value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plist {
    /// A string (quoted or bare).
    Str(String),
    /// `( … )`.
    Array(Vec<Plist>),
    /// `{ … }`.
    Dict(BTreeMap<String, Plist>),
    /// `<0fbd…>`.
    Data(Vec<u8>),
}

impl Plist {
    /// The string, if this is one.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s),
            _ => None,
        }
    }

    /// The elements, if this is an array (empty otherwise).
    #[must_use]
    pub fn items(&self) -> &[Self] {
        match self {
            Self::Array(a) => a,
            _ => &[],
        }
    }

    /// The value at `key`, if this is a dictionary that has it.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Self> {
        match self {
            Self::Dict(d) => d.get(key),
            _ => None,
        }
    }

    /// The string at `key`.
    #[must_use]
    pub fn str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Self::as_str)
    }

    /// The strings of the array at `key` (non-strings skipped).
    #[must_use]
    pub fn strs(&self, key: &str) -> Vec<&str> {
        self.get(key)
            .map_or(&[][..], Self::items)
            .iter()
            .filter_map(Self::as_str)
            .collect()
    }
}

/// Parses an old-style property list. `None` when the text does not start with a value.
#[must_use]
pub fn parse(text: &str) -> Option<Plist> {
    let mut r = Reader {
        s: text.as_bytes(),
        at: 0,
    };
    r.value(0)
}

struct Reader<'a> {
    s: &'a [u8],
    at: usize,
}

fn bare(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$' | b'+' | b'/' | b':' | b'.' | b'-')
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.at).copied()
    }

    fn skip_space(&mut self) {
        loop {
            match self.peek() {
                Some(c) if c.is_ascii_whitespace() => self.at += 1,
                Some(b'/') if self.s.get(self.at + 1) == Some(&b'*') => {
                    self.at += 2;
                    while self.at < self.s.len()
                        && !(self.s.get(self.at) == Some(&b'*')
                            && self.s.get(self.at + 1) == Some(&b'/'))
                    {
                        self.at += 1;
                    }
                    self.at = (self.at + 2).min(self.s.len());
                }
                Some(b'/') if self.s.get(self.at + 1) == Some(&b'/') => {
                    while self.peek().is_some_and(|c| c != b'\n') {
                        self.at += 1;
                    }
                }
                _ => return,
            }
        }
    }

    fn value(&mut self, depth: usize) -> Option<Plist> {
        self.skip_space();
        if depth > MAX_DEPTH {
            return None;
        }
        match self.peek()? {
            b'{' => {
                self.at += 1;
                let mut map = BTreeMap::new();
                loop {
                    self.skip_space();
                    match self.peek() {
                        None => break,
                        Some(b'}') => {
                            self.at += 1;
                            break;
                        }
                        Some(b';') => {
                            self.at += 1;
                            continue;
                        }
                        _ => {}
                    }
                    let Some(key) = self.string() else {
                        // Not a key: skip one byte so the loop always advances.
                        self.at += 1;
                        continue;
                    };
                    self.skip_space();
                    if self.peek() != Some(b'=') {
                        continue;
                    }
                    self.at += 1;
                    let Some(v) = self.value(depth + 1) else {
                        break;
                    };
                    map.entry(key).or_insert(v);
                    self.skip_space();
                    if self.peek() == Some(b';') {
                        self.at += 1;
                    }
                }
                Some(Plist::Dict(map))
            }
            b'(' => {
                self.at += 1;
                let mut items = Vec::new();
                loop {
                    self.skip_space();
                    match self.peek() {
                        None => break,
                        Some(b')') => {
                            self.at += 1;
                            break;
                        }
                        Some(b',') => {
                            self.at += 1;
                            continue;
                        }
                        _ => {}
                    }
                    let before = self.at;
                    match self.value(depth + 1) {
                        Some(v) => items.push(v),
                        None if self.at == before => self.at += 1,
                        None => {}
                    }
                }
                Some(Plist::Array(items))
            }
            b'<' => {
                self.at += 1;
                let mut bytes = Vec::new();
                let mut half: Option<u8> = None;
                while let Some(c) = self.peek() {
                    self.at += 1;
                    if c == b'>' {
                        break;
                    }
                    let Some(d) = (c as char).to_digit(16) else {
                        continue;
                    };
                    #[allow(clippy::cast_possible_truncation)]
                    let d = d as u8;
                    match half.take() {
                        Some(h) => bytes.push(h << 4 | d),
                        None => half = Some(d),
                    }
                }
                Some(Plist::Data(bytes))
            }
            _ => self.string().map(Plist::Str),
        }
    }

    fn string(&mut self) -> Option<String> {
        self.skip_space();
        match self.peek()? {
            q @ (b'"' | b'\'') => {
                self.at += 1;
                let mut out: Vec<u8> = Vec::new();
                while let Some(c) = self.peek() {
                    self.at += 1;
                    if c == q {
                        break;
                    }
                    if c != b'\\' {
                        out.push(c);
                        continue;
                    }
                    let Some(e) = self.peek() else {
                        break;
                    };
                    self.at += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'a' => out.push(7),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'v' => out.push(11),
                        b'U' | b'u' => {
                            let mut code = 0u32;
                            for _ in 0..4 {
                                match self.peek().and_then(|c| (c as char).to_digit(16)) {
                                    Some(d) => {
                                        code = code * 16 + d;
                                        self.at += 1;
                                    }
                                    None => break,
                                }
                            }
                            let ch = char::from_u32(code).unwrap_or('\u{fffd}');
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        }
                        b'0'..=b'7' => {
                            let mut code = u32::from(e - b'0');
                            for _ in 0..2 {
                                match self.peek() {
                                    Some(d @ b'0'..=b'7') => {
                                        code = code * 8 + u32::from(d - b'0');
                                        self.at += 1;
                                    }
                                    _ => break,
                                }
                            }
                            out.push(u8::try_from(code & 0xff).unwrap_or(b'?'));
                        }
                        other => out.push(other),
                    }
                }
                Some(String::from_utf8_lossy(&out).into_owned())
            }
            c if bare(c) => {
                let start = self.at;
                while self.peek().is_some_and(bare) {
                    self.at += 1;
                }
                let bytes = self.s.get(start..self.at).unwrap_or_default();
                Some(String::from_utf8_lossy(bytes).into_owned())
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_pbxproj_shape() {
        let text = r#"// !$*UTF8*$!
{
	archiveVersion = 1;
	objects = {
/* Begin PBXFileReference section */
		A1 /* Home.swift */ = {isa = PBXFileReference; path = "Home View.swift"; sourceTree = "<group>"; };
		A2 = {isa = PBXGroup; children = (A1, /* c */ A3, ); name = "Say \"hi\"\n\U00e9"; };
		A3 = {data = <0fBd 1>; list = (); };
	};
	rootObject = R;
}"#;
        let p = parse(text).unwrap();
        assert_eq!(p.str("archiveVersion"), Some("1"));
        let objects = p.get("objects").unwrap();
        assert_eq!(
            objects.get("A1").unwrap().str("path"),
            Some("Home View.swift")
        );
        let g = objects.get("A2").unwrap();
        assert_eq!(g.strs("children"), ["A1", "A3"]);
        assert_eq!(g.str("name"), Some("Say \"hi\"\n\u{e9}"));
        assert_eq!(
            objects.get("A3").unwrap().get("data"),
            Some(&Plist::Data(vec![0x0f, 0xbd]))
        );
        assert_eq!(p.str("rootObject"), Some("R"));
    }

    #[test]
    fn broken_input_never_panics() {
        for text in [
            "",
            "{",
            "(",
            "{a=",
            "{a=(",
            "\"abc",
            "{a = \"\\",
            "<<<",
            "{=;=;}",
            "(,,,)",
            "{ a b c }",
            "/*",
            "//",
            "{a=\"\\U12\";}",
            "\u{0}\u{ff}",
        ] {
            let _ = parse(text);
        }
        let deep = "(".repeat(10_000);
        let _ = parse(&deep);
        let deep = "{a=".repeat(10_000);
        let _ = parse(&deep);
    }
}
