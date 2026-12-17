//! A small, total XML reader for SVG files: elements, attributes, text and CDATA; comments,
//! processing instructions and the DOCTYPE are skipped. Malformed markup never fails: an
//! unclosed element ends at the end of the input, a stray end tag closes the nearest open
//! element of that name or is ignored.

/// An element.
#[derive(Debug, Clone, Default)]
pub(crate) struct Element {
    /// Local name (any `prefix:` removed).
    pub(crate) name: String,
    /// Attributes (local names), in document order.
    pub(crate) attrs: Vec<(String, String)>,
    /// Child elements.
    pub(crate) children: Vec<usize>,
    /// Character data directly inside (text and CDATA).
    pub(crate) text: String,
}

impl Element {
    pub(crate) fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// A parsed document: element 0 is a synthetic root holding the top-level elements.
#[derive(Debug, Clone)]
pub(crate) struct Document {
    pub(crate) elements: Vec<Element>,
}

/// Most elements read.
const MAX_ELEMENTS: usize = 200_000;
/// Deepest nesting kept (deeper elements are attached to the deepest kept one).
const MAX_DEPTH: usize = 128;
/// Most text kept per element.
const MAX_TEXT: usize = 256 * 1024;

impl Document {
    pub(crate) fn element(&self, i: usize) -> Option<&Element> {
        self.elements.get(i)
    }

    /// The first top-level element.
    #[cfg(test)]
    pub(crate) fn root(&self) -> Option<usize> {
        self.elements.first()?.children.first().copied()
    }

    pub(crate) fn parse(input: &str) -> Self {
        let mut elements = vec![Element::default()];
        let mut stack: Vec<usize> = vec![0];
        let bytes = input.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes.get(i) != Some(&b'<') {
                let end = find(bytes, i, b"<").unwrap_or(bytes.len());
                let text = input.get(i..end).unwrap_or("");
                if let Some(top) = stack.last().and_then(|&t| elements.get_mut(t))
                    && top.text.len() < MAX_TEXT
                {
                    top.text.push_str(&decode(text));
                }
                i = end;
                continue;
            }
            let rest = bytes.get(i..).unwrap_or(&[]);
            if rest.starts_with(b"<!--") {
                i = find(bytes, i + 4, b"-->").map_or(bytes.len(), |e| e + 3);
            } else if rest.starts_with(b"<![CDATA[") {
                let end = find(bytes, i + 9, b"]]>").unwrap_or(bytes.len());
                let text = input.get(i + 9..end).unwrap_or("");
                if let Some(top) = stack.last().and_then(|&t| elements.get_mut(t))
                    && top.text.len() < MAX_TEXT
                {
                    top.text.push_str(text);
                }
                i = (end + 3).min(bytes.len());
            } else if rest.starts_with(b"<?") {
                i = find(bytes, i + 2, b"?>").map_or(bytes.len(), |e| e + 2);
            } else if rest.starts_with(b"<!") {
                i = skip_declaration(bytes, i + 2);
            } else if rest.starts_with(b"</") {
                let end = find(bytes, i, b">").unwrap_or(bytes.len());
                let name = local(input.get(i + 2..end).unwrap_or("").trim());
                if let Some(pos) = stack
                    .iter()
                    .rposition(|&e| e != 0 && elements.get(e).is_some_and(|el| el.name == name))
                {
                    stack.truncate(pos.max(1));
                }
                i = (end + 1).min(bytes.len());
            } else {
                let (tag, end, self_closing) = read_tag(input, i + 1);
                i = end;
                let Some(tag) = tag else { continue };
                if elements.len() >= MAX_ELEMENTS {
                    continue;
                }
                let id = elements.len();
                let parent = stack.last().copied().unwrap_or(0);
                elements.push(tag);
                if let Some(p) = elements.get_mut(parent) {
                    p.children.push(id);
                }
                if !self_closing && stack.len() < MAX_DEPTH {
                    stack.push(id);
                }
            }
        }
        Self { elements }
    }
}

fn find(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || from >= bytes.len() {
        return None;
    }
    bytes
        .get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// Skips `<!DOCTYPE … [ … ]>` (with an internal subset) or another declaration.
fn skip_declaration(bytes: &[u8], mut i: usize) -> usize {
    let mut depth = 0i32;
    while let Some(&b) = bytes.get(i) {
        match b {
            b'[' => depth += 1,
            b']' => depth -= 1,
            b'>' if depth <= 0 => return i + 1,
            _ => {}
        }
        i += 1;
    }
    bytes.len()
}

/// Reads a start tag from just after `<`: the element, the index after `>`, self-closing.
fn read_tag(input: &str, start: usize) -> (Option<Element>, usize, bool) {
    let bytes = input.as_bytes();
    let mut i = start;
    while bytes
        .get(i)
        .is_some_and(|b| !b.is_ascii_whitespace() && *b != b'>' && *b != b'/')
    {
        i += 1;
    }
    let name = local(input.get(start..i).unwrap_or(""));
    let mut el = Element {
        name,
        ..Element::default()
    };
    loop {
        while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        match bytes.get(i) {
            None => return (valid(el), bytes.len(), true),
            Some(b'>') => return (valid(el), i + 1, false),
            Some(b'/') => {
                let end = find(bytes, i, b">").map_or(bytes.len(), |e| e + 1);
                return (valid(el), end, true);
            }
            Some(_) => {}
        }
        let key_start = i;
        while bytes
            .get(i)
            .is_some_and(|b| !b.is_ascii_whitespace() && !matches!(b, b'=' | b'>' | b'/'))
        {
            i += 1;
        }
        let key = local(input.get(key_start..i).unwrap_or(""));
        while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        if bytes.get(i) != Some(&b'=') {
            if i == key_start {
                i += 1;
            }
            continue;
        }
        i += 1;
        while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        let value = match bytes.get(i) {
            Some(&q @ (b'"' | b'\'')) => {
                let end = find(bytes, i + 1, &[q]).unwrap_or(bytes.len());
                let v = input.get(i + 1..end).unwrap_or("");
                i = (end + 1).min(bytes.len());
                v
            }
            _ => {
                let s = i;
                while bytes
                    .get(i)
                    .is_some_and(|b| !b.is_ascii_whitespace() && *b != b'>')
                {
                    i += 1;
                }
                input.get(s..i).unwrap_or("")
            }
        };
        if !key.is_empty() && el.attrs.len() < 256 {
            el.attrs.push((key, decode(value)));
        }
    }
}

fn valid(el: Element) -> Option<Element> {
    (!el.name.is_empty()).then_some(el)
}

/// The local part of a qualified name (`xlink:href` → `href`, `svg:path` → `path`).
fn local(name: &str) -> String {
    name.rsplit(':').next().unwrap_or(name).to_owned()
}

/// Decodes the predefined and numeric character references.
pub(crate) fn decode(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(rest.get(..amp).unwrap_or(""));
        let after = rest.get(amp + 1..).unwrap_or("");
        let Some(semi) = after.find(';').filter(|&p| p <= 10) else {
            out.push('&');
            rest = after;
            continue;
        };
        let entity = after.get(..semi).unwrap_or("");
        let ch = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match ch {
            Some(c) => out.push(c),
            None => {
                // Unknown entity (a DOCTYPE one): dropped.
            }
        }
        rest = after.get(semi + 1..).unwrap_or("");
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;

    #[test]
    fn reads_elements_attributes_and_text() {
        let d = Document::parse(
            r##"<?xml version="1.0"?><!DOCTYPE svg [ <!ENTITY ns "x"> ]>
            <!-- c --><svg:svg width='10' xlink:href="#a&amp;b"><g><path d="M0 0"/></g>
            <style><![CDATA[.a{fill:red}]]></style></svg:svg>"##,
        );
        let root = d.element(d.root().unwrap()).unwrap();
        assert_eq!(root.name, "svg");
        assert_eq!(root.attr("width"), Some("10"));
        assert_eq!(root.attr("href"), Some("#a&b"));
        assert_eq!(root.children.len(), 2);
        let g = d.element(root.children[0]).unwrap();
        assert_eq!(d.element(g.children[0]).unwrap().attr("d"), Some("M0 0"));
        assert_eq!(d.element(root.children[1]).unwrap().text, ".a{fill:red}");
    }

    #[test]
    fn malformed_markup_is_total() {
        for s in [
            "",
            "<",
            "<<<>>>",
            "<svg",
            "<svg a=",
            "<svg a='",
            "</g>",
            "<a><b></a></b>",
            "<!--",
            "<![CDATA[",
            "<?",
            "<!DOCTYPE [[[",
            "&#xFFFFFFFF; &#; &",
            "<a b c=d/>",
        ] {
            let _ = Document::parse(s);
        }
        assert_eq!(decode("&#x41;&#66;&unknown;&amp"), "AB&amp");
    }
}
