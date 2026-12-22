//! Regex literals (`/^\d+$/`, `#/…/#`): the tree-sitter grammar reads the ones that start like
//! an operator (`/^`, `/=`, `/"`) as operators, which breaks the statement around them. Their
//! content is replaced by letters, byte for byte, before parsing; the AST keeps the original
//! text.

/// Deepest nesting of string interpolations that is looked at.
const MAX_NESTING: usize = 32;

/// Words an expression can follow.
const KEYWORDS: &[&str] = &[
    "return", "try", "await", "in", "case", "where", "throw", "if", "guard", "while", "else", "do",
    "switch", "consume", "copy",
];

/// `source` with the content of its regex literals replaced, or `None` when there is none. The
/// result has the same length.
pub(crate) fn resolve(source: &str) -> Option<String> {
    let b = source.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while let Some(&c) = b.get(i) {
        let next = b.get(i + 1).copied();
        i = match (c, next) {
            (b'/', Some(b'/')) => line_end(b, i),
            (b'/', Some(b'*')) => comment_end(b, i),
            (b'"', _) => string_end(b, i, 0, 0),
            (b'#', _) => {
                let hashes = count(b, i, b'#');
                match b.get(i + hashes) {
                    Some(b'"') => string_end(b, i + hashes, hashes, 0),
                    Some(b'/') if !matches!(b.get(i + hashes + 1), Some(b'/' | b'*')) => {
                        match extended_end(b, i + hashes + 1, hashes) {
                            Some(end) => {
                                spans.push(i + hashes + 1..end);
                                end + 1 + hashes
                            }
                            None => i + hashes + 1,
                        }
                    }
                    _ => i + hashes,
                }
            }
            (b'/', _) if is_prefix(source, i) => match bare_end(b, i + 1) {
                Some(end) => {
                    spans.push(i + 1..end);
                    end + 1
                }
                None => i + 1,
            },
            _ => i + 1,
        };
    }
    if spans.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(source.len());
    let mut at = 0;
    for r in spans {
        out.push_str(source.get(at..r.start)?);
        out.extend(std::iter::repeat_n('a', r.len()));
        at = r.end;
    }
    out.push_str(source.get(at..)?);
    Some(out)
}

fn count(b: &[u8], from: usize, c: u8) -> usize {
    b.iter().skip(from).take_while(|x| **x == c).count()
}

fn line_end(b: &[u8], from: usize) -> usize {
    b.iter()
        .skip(from)
        .position(|c| *c == b'\n')
        .map_or(b.len(), |n| from + n)
}

/// The end of a `/* … */` comment (they nest).
fn comment_end(b: &[u8], from: usize) -> usize {
    let mut depth = 0usize;
    let mut i = from;
    while i < b.len() {
        match (b.get(i), b.get(i + 1)) {
            (Some(b'/'), Some(b'*')) => {
                depth += 1;
                i += 2;
            }
            (Some(b'*'), Some(b'/')) => {
                depth -= 1;
                i += 2;
                if depth == 0 {
                    return i;
                }
            }
            _ => i += 1,
        }
    }
    b.len()
}

/// The end of a string literal whose first quote is at `from`, after `hashes` `#`.
fn string_end(b: &[u8], from: usize, hashes: usize, depth: usize) -> usize {
    let quotes = if b.get(from..from + 3) == Some(b"\"\"\"") {
        3
    } else {
        1
    };
    let mut i = from + quotes;
    while let Some(&c) = b.get(i) {
        match c {
            b'"' if count(b, i, b'"') >= quotes && count(b, i + quotes, b'#') >= hashes => {
                return i + quotes + hashes;
            }
            b'\n' if quotes == 1 => return i,
            b'\\' if count(b, i + 1, b'#') >= hashes => {
                let at = i + 1 + hashes;
                i = if b.get(at) == Some(&b'(') && depth < MAX_NESTING {
                    interpolation_end(b, at, depth + 1)
                } else {
                    at + 1
                };
            }
            _ => i += 1,
        }
    }
    b.len()
}

/// The end of an interpolation whose `(` is at `from`.
fn interpolation_end(b: &[u8], from: usize, depth: usize) -> usize {
    let mut open = 0usize;
    let mut i = from;
    while let Some(&c) = b.get(i) {
        match c {
            b'(' => open += 1,
            b')' => {
                open -= 1;
                if open == 0 {
                    return i + 1;
                }
            }
            b'"' => {
                i = string_end(b, i, 0, depth);
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    b.len()
}

/// `true` when a `/` at `i` can start a literal: it is a prefix, not an operator between two
/// values.
fn is_prefix(source: &str, i: usize) -> bool {
    let b = source.as_bytes();
    if matches!(b.get(i + 1), None | Some(b' ' | b'\t' | b'\n' | b'\r')) {
        return false;
    }
    match i.checked_sub(1).and_then(|p| b.get(p)) {
        None | Some(b'(' | b'[' | b'{' | b',' | b':' | b';' | b'!') => true,
        Some(b'\n' | b'\r') => true,
        // After a value, `x /2` is a division written badly.
        Some(b' ' | b'\t') => {
            let line = source.get(..i).unwrap_or("").rsplit('\n').next();
            let before = line.unwrap_or("").trim_end();
            let word = before
                .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
                .next()
                .unwrap_or("");
            if word.is_empty() {
                !before.ends_with([')', ']', '"'])
            } else {
                KEYWORDS.contains(&word)
            }
        }
        Some(_) => false,
    }
}

/// The closing `/` of a literal whose content starts at `from`: on the same line, not after a
/// space, with balanced parentheses.
fn bare_end(b: &[u8], from: usize) -> Option<usize> {
    let mut open = 0usize;
    let mut in_set = false;
    let mut i = from;
    loop {
        match *b.get(i)? {
            b'\n' | b'\r' => return None,
            b'\\' => i += 1,
            b'[' => in_set = true,
            b']' => in_set = false,
            b'(' if !in_set => open += 1,
            b')' if !in_set => open = open.checked_sub(1)?,
            b'/' => {
                let spaced = matches!(b.get(i.wrapping_sub(1)), Some(b' ' | b'\t'));
                return (open == 0 && i > from && !spaced).then_some(i);
            }
            _ => {}
        }
        i += 1;
    }
}

/// The closing `/` of `#/…/#`.
fn extended_end(b: &[u8], from: usize, hashes: usize) -> Option<usize> {
    let multiline = matches!(b.get(from), Some(b'\n' | b'\r'));
    let mut i = from;
    loop {
        match *b.get(i)? {
            b'\n' if !multiline => return None,
            b'\\' => i += 1,
            b'/' if count(b, i + 1, b'#') >= hashes => return Some(i),
            _ => {}
        }
        i += 1;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::resolve;

    #[test]
    fn literals_are_masked() {
        for (source, expected) in [
            ("a(/^\\d/)", "a(/aaa/)"),
            ("try? /^[^\\/]+$/.f", "try? /aaaaaaaa/.f"),
            ("#/a/b/# x", "#/aaa/# x"),
            ("let r = #/\n a\n/#", "let r = #/aaaa/#"),
            ("f(/é/)", "f(/aa/)"),
        ] {
            let out = resolve(source).unwrap();
            assert_eq!(out, expected);
            assert_eq!(out.len(), source.len());
        }
    }

    #[test]
    fn divisions_comments_and_strings_are_left_alone() {
        for source in [
            "a / b / c",
            "a/b/c",
            "f(x /2, y: z/2)",
            "(a + b) / 2 // half /x/",
            "\"/a/ \\(x ? \"/b/\" : y) /c/\"",
            "/* /a/ /* */ /b/ */",
            "#\"/a/\"# + \"\"\"\n /x/\n\"\"\"",
            "f(/a\n)",
            "reduce(0, /) + (/)",
            "\"\\(",
            "#/",
            "/",
        ] {
            assert_eq!(resolve(source), None, "{source}");
        }
    }
}
