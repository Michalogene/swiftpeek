//! Regex literals (`/^\d+$/`, `#/…/#`): the tree-sitter grammar reads the ones that start like
//! an operator (`/^`, `/=`, `/"`) as operators, which breaks the statement around them. Their
//! content is replaced by letters, byte for byte, before parsing; the AST keeps the original
//! text.
//!
//! The same pass joins a labeled trailing closure to the closure before it: Swift lets its
//! label start a line (`}` then `label: {`), the grammar does not. And it puts parentheses
//! around a condition that contains a trailing closure (`if a.filter { … }.count == 0 {`): the
//! grammar reads that closure as the body of the `if`.

/// Deepest nesting of string interpolations that is looked at.
const MAX_NESTING: usize = 32;

/// Words an expression can follow.
const KEYWORDS: &[&str] = &[
    "return", "try", "await", "in", "case", "where", "throw", "if", "guard", "while", "else", "do",
    "switch", "consume", "copy",
];

/// `source` with the content of its regex literals replaced, its labeled trailing closures
/// joined and its conditions with a trailing closure parenthesized, or `None` when there is
/// none. The result has the same length.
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
                                spans.push((i + hashes + 1..end, 'a'));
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
                    spans.push((i + 1..end, 'a'));
                    end + 1
                }
                None => i + 1,
            },
            (b'}', _) => match label_after(b, i + 1) {
                Some(label) => {
                    spans.push((i + 1..label, ' '));
                    label
                }
                None => i + 1,
            },
            (b'i' | b'w', _) => match keyword_end(b, i) {
                Some(end) => {
                    if let Some((open, close)) = closure_condition(b, end) {
                        spans.push((open..open + 1, '('));
                        spans.push((close..close + 1, ')'));
                    }
                    end
                }
                None => i + 1,
            },
            _ => i + 1,
        };
    }
    if spans.is_empty() {
        return None;
    }
    spans.sort_by_key(|(r, _)| r.start);
    let mut out = String::with_capacity(source.len());
    let mut at = 0;
    for (r, c) in spans {
        out.push_str(source.get(at..r.start)?);
        out.extend(std::iter::repeat_n(c, r.len()));
        at = r.end;
    }
    out.push_str(source.get(at..)?);
    Some(out)
}

fn is_blank(c: Option<&u8>) -> bool {
    matches!(c, Some(b' ' | b'\t'))
}

/// The end of the `if` or `while` that starts at `i`, when it is a keyword before a condition.
fn keyword_end(b: &[u8], i: usize) -> Option<usize> {
    let end = [&b"if"[..], b"while"]
        .iter()
        .find(|k| b.get(i..i + k.len()) == Some(**k))
        .map(|k| i + k.len())?;
    let before = i.checked_sub(1).and_then(|p| b.get(p));
    let word = before.is_some_and(|c| {
        c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'#' | b'`') || !c.is_ascii()
    });
    (!word && is_blank(b.get(end))).then_some(end)
}

/// The blanks to replace by parentheses around the last clause of the condition that starts at
/// `from`, when that clause contains a trailing closure. A closure is told from the body the way
/// Swift does it: by what follows its `}`.
fn closure_condition(b: &[u8], from: usize) -> Option<(usize, usize)> {
    let mut open = 0usize;
    let mut start = from;
    let mut closure = false;
    let mut i = from;
    loop {
        match (*b.get(i)?, b.get(i + 1)) {
            (b'/', Some(b'/')) => i = line_end(b, i),
            (b'/', Some(b'*')) => i = comment_end(b, i),
            (b'"', _) => i = string_end(b, i, 0, 0),
            (b'{', _) => {
                let end = block_end(b, i)?;
                if open > 0 {
                    i = end;
                } else if continues(b, end) {
                    closure = true;
                    i = end;
                } else {
                    let close = i.checked_sub(1)?;
                    let blanks = is_blank(b.get(start)) && is_blank(b.get(close));
                    return (closure && blanks && start < close).then_some((start, close));
                }
            }
            (b'}' | b';', _) => return None,
            (b'(' | b'[', _) => {
                open += 1;
                i += 1;
            }
            (b')' | b']', _) => {
                open = open.checked_sub(1)?;
                i += 1;
            }
            (b',', _) if open == 0 => {
                start = last_blank(b, i + 1);
                closure = false;
                i = start;
            }
            // `let x = value`: only the value is an expression.
            (b' ', Some(b'=')) if open == 0 && is_blank(b.get(i + 2)) => {
                start = i + 2;
                i += 2;
            }
            _ => i += 1,
        }
    }
}

/// The last blank of the white space at `from`, or `from`.
fn last_blank(b: &[u8], from: usize) -> usize {
    let blanks = (b.iter().skip(from))
        .take_while(|c| c.is_ascii_whitespace())
        .count();
    from + blanks.saturating_sub(1)
}

/// The end of the block whose `{` is at `from`.
fn block_end(b: &[u8], from: usize) -> Option<usize> {
    let mut open = 0usize;
    let mut i = from;
    loop {
        match (*b.get(i)?, b.get(i + 1)) {
            (b'/', Some(b'/')) => i = line_end(b, i),
            (b'/', Some(b'*')) => i = comment_end(b, i),
            (b'"', _) => i = string_end(b, i, 0, 0),
            (b'{', _) => {
                open += 1;
                i += 1;
            }
            (b'}', _) => {
                open -= 1;
                i += 1;
                if open == 0 {
                    return Some(i);
                }
            }
            _ => i += 1,
        }
    }
}

/// `true` when the condition goes on after the `}` that ends at `end`, on the same line.
fn continues(b: &[u8], end: usize) -> bool {
    let i = end + b.iter().skip(end).take_while(|c| is_blank(Some(c))).count();
    let word = |w: &[u8]| {
        b.get(i..i + w.len()) == Some(w) && b.get(i + w.len()).is_some_and(u8::is_ascii_whitespace)
    };
    match (b.get(i), b.get(i + 1)) {
        (Some(b'/'), Some(b'/' | b'*')) => false,
        (Some(c), _) => b"{,.([?!:=<>&|+-*/%".contains(c) || word(b"is") || word(b"as"),
        _ => false,
    }
}

/// The start of a trailing closure label on a later line than `from`, the end of a closure:
/// a word, `:` and `{`, with nothing but blanks and comments before it.
fn label_after(b: &[u8], from: usize) -> Option<usize> {
    let mut i = from;
    let mut lines = false;
    loop {
        match (b.get(i)?, b.get(i + 1)) {
            (b'\n', _) => {
                lines = true;
                i += 1;
            }
            (b' ' | b'\t' | b'\r', _) => i += 1,
            (b'/', Some(b'/')) => i = line_end(b, i),
            (b'/', Some(b'*')) => i = comment_end(b, i),
            _ => break,
        }
    }
    let label = i;
    let word = (b.iter().skip(i))
        .take_while(|c| c.is_ascii_alphanumeric() || **c == b'_')
        .count();
    let name = b.get(label..label + word)?;
    if !lines || word == 0 || name.first()?.is_ascii_digit() || name == b"default" {
        return None;
    }
    i += word;
    let blanks = |from: usize| {
        let blank = |c: &&u8| matches!(c, b' ' | b'\t');
        from + b.iter().skip(from).take_while(blank).count()
    };
    i = blanks(i);
    if b.get(i) != Some(&b':') {
        return None;
    }
    (b.get(blanks(i + 1)) == Some(&b'{')).then_some(label)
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
    fn labeled_closures_are_joined() {
        let source = "Section { a } // rows\n  footer: { b }\n\nlabel: { c }.x()";
        let joined = "Section { a }           footer: { b }  label: { c }.x()";
        assert_eq!(resolve(source).as_deref(), Some(joined));
        for other in [
            "f { a }\nouter: for x in y { }",
            "switch x { case 1: f { }\ndefault: { }() }",
            "f { a } label: { b }",
            "let s = \"}\nlabel: {\"",
        ] {
            assert_eq!(resolve(other), None, "{other}");
        }
    }

    #[test]
    fn conditions_with_a_closure_get_parentheses() {
        for (source, expected) in [
            (
                "if a.filter{ $0 }.count == 0 {",
                "if(a.filter{ $0 }.count == 0){",
            ),
            ("} else if a.b { $0 } { c }", "} else if(a.b { $0 }){ c }"),
            ("if let x = a.b { $0 } { c }", "if let x =(a.b { $0 }){ c }"),
            ("if a, b { \"}\" } { c }", "if a,(b { \"}\" }){ c }"),
            ("if a,\n   b { { 1 } } { c }", "if a,\n  (b { { 1 } }){ c }"),
            ("while a { $0 } > 0 { b }", "while(a { $0 } > 0){ b }"),
            (
                "if a { if b { 1 } { 2 } } { c }",
                "if(a { if(b { 1 }){ 2 } }){ c }",
            ),
        ] {
            let source = format!("{source} }}");
            let expected = format!("{expected} }}");
            assert_eq!(resolve(&source).as_deref(), Some(&*expected));
        }
        for other in [
            "if a { b }",
            "if a { b } else { c }",
            "if a { b }\n.c()",
            "if a(b { c }) { d }",
            "if a { b } // {",
            "x.if { a } { b }",
            "#if a { b } { c }",
            "if a { b",
            "if a { b }{ c",
            "if",
            "while ",
        ] {
            assert_eq!(resolve(other), None, "{other}");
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
