//! Inline Markdown, as `Text` shows it in a `LocalizedStringKey` and `AttributedString(markdown:)`
//! reads it (ADR-0037): emphasis, code, strikethrough, links, escapes, automatic links, and the
//! grammar agreement `^[2 message](inflect: true)`.
//!
//! The rest of the engine sees a localized text as a string. Its styled parts are told by *marks*:
//! private-use characters that change the style of what follows ([`marked`], [`styles`],
//! [`unmarked`]). Only localized texts have marks, and a program cannot read those as strings.

/// `**bold**`.
pub const BOLD: u8 = 1;
/// `*italic*`.
pub const ITALIC: u8 = 2;
/// `` `code` ``.
pub const CODE: u8 = 4;
/// `~~strikethrough~~`.
pub const STRIKE: u8 = 8;
/// `[text](url)`.
pub const LINK: u8 = 16;

/// The first mark (plane 16, private use): mark `MARKS + s` starts the style `s`.
const MARKS: u32 = 0x10_F800;
/// The first character that stands for an interpolated value while a text is read.
const VALUES: u32 = 0x10_E000;
/// Interpolated values of one text that keep their place in the Markdown around them.
const MAX_VALUES: usize = 0x1000;
/// Longer texts are shown as they are.
const MAX_LEN: usize = 64 * 1024;
/// Links in links in links…
const MAX_DEPTH: usize = 8;

/// A part of a text with one style.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Piece {
    /// The text, without Markdown.
    pub text: String,
    /// [`BOLD`], [`ITALIC`], [`CODE`], [`STRIKE`], [`LINK`].
    pub style: u8,
    /// The address of a link.
    pub link: Option<String>,
    /// Inside `^[…](inflect: true)`, with the number of that group (from 1).
    inflect: usize,
}

/// The character that stands for interpolated value `i` in the text given to [`localized`].
pub(crate) fn value_mark(i: usize) -> Option<char> {
    (i < MAX_VALUES)
        .then(|| u32::try_from(i).ok())
        .flatten()
        .and_then(|i| char::from_u32(VALUES + i))
}

/// The marked string of a localized text: `text` read as Markdown, then its [`value_mark`]s
/// replaced by `values` (whose own `*` and `_` are only characters, as on iOS).
pub(crate) fn localized(text: &str, values: &[String]) -> String {
    let has_markdown = text.len() <= MAX_LEN
        && text.chars().any(|c| {
            matches!(
                c,
                '*' | '_' | '`' | '~' | '[' | '\\' | '<' | '@' | ':' | '!'
            )
        })
        || text.contains("www.");
    let mut pieces = if has_markdown {
        parse(text)
    } else {
        vec![Piece {
            text: text.to_owned(),
            ..Piece::default()
        }]
    };
    if !values.is_empty() {
        for p in &mut pieces {
            p.text = with_values(&p.text, values);
        }
    }
    inflect(&mut pieces);
    marked(&pieces)
}

fn with_values(text: &str, values: &[String]) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let value = u32::from(c)
            .checked_sub(VALUES)
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| values.get(i));
        match value {
            Some(v) => out.push_str(v),
            None => out.push(c),
        }
    }
    out
}

/// `pieces` as one string with marks.
#[must_use]
pub fn marked(pieces: &[Piece]) -> String {
    let mut out = String::new();
    let mut style = 0;
    for p in pieces.iter().filter(|p| !p.text.is_empty()) {
        if p.style != style {
            out.extend(char::from_u32(MARKS + u32::from(p.style)));
            style = p.style;
        }
        out.push_str(&p.text);
    }
    if style != 0 {
        out.extend(char::from_u32(MARKS));
    }
    out
}

fn mark(c: char) -> Option<u8> {
    u32::from(c)
        .checked_sub(MARKS)
        .and_then(|s| u8::try_from(s).ok())
        .filter(|s| *s < 32)
}

/// The parts of a marked string: `(text, style)`.
#[must_use]
pub fn styles(s: &str) -> Vec<(&str, u8)> {
    let mut out = Vec::new();
    let (mut from, mut style) = (0, 0);
    for (i, c) in s.char_indices() {
        if let Some(next) = mark(c) {
            out.extend(s.get(from..i).filter(|t| !t.is_empty()).map(|t| (t, style)));
            from = i + c.len_utf8();
            style = next;
        }
    }
    out.extend(s.get(from..).filter(|t| !t.is_empty()).map(|t| (t, style)));
    out
}

/// Whether `s` has marks.
#[must_use]
pub fn is_marked(s: &str) -> bool {
    !s.is_ascii() && s.chars().any(|c| mark(c).is_some())
}

/// `s` without its marks.
#[must_use]
pub fn unmarked(s: &str) -> String {
    if is_marked(s) {
        s.chars().filter(|c| mark(*c).is_none()).collect()
    } else {
        s.to_owned()
    }
}

/// The parts of a text with inline Markdown only, its line breaks kept.
pub(crate) fn parse_inline(text: &str) -> Vec<Piece> {
    let mut out = parse(text);
    inflect(&mut out);
    out
}

/// The blocks of `AttributedString(markdown:)` with the full syntax, one after the other without a
/// line between them, as `Text` draws them.
pub(crate) fn parse_blocks(text: &str) -> Vec<Piece> {
    let mut blocks: Vec<String> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            open = false;
            continue;
        }
        let (content, starts) = block_content(line);
        match blocks.last_mut() {
            Some(block) if open && !starts => {
                block.push(' ');
                block.push_str(content);
            }
            _ => blocks.push(content.to_owned()),
        }
        open = !line.starts_with('#');
    }
    let mut out: Vec<Piece> = blocks.iter().flat_map(|b| parse(b)).collect();
    inflect(&mut out);
    out
}

/// A line without the mark of its heading, list item or quote, and whether it had one.
fn block_content(line: &str) -> (&str, bool) {
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&hashes)
        && let Some(rest) = line.get(hashes..).and_then(|r| r.strip_prefix(' '))
    {
        return (rest.trim(), true);
    }
    for bullet in ["- ", "* ", "+ ", "> "] {
        if let Some(rest) = line.strip_prefix(bullet) {
            return (rest.trim(), true);
        }
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0
        && digits < 10
        && let Some(rest) = line.get(digits..).and_then(|r| r.strip_prefix(". "))
    {
        return (rest.trim(), true);
    }
    (line, false)
}

/// Reads inline Markdown.
#[must_use]
pub fn parse(text: &str) -> Vec<Piece> {
    let chars: Vec<char> = text.chars().collect();
    let mut groups = 0;
    let mut out: Vec<Piece> = Vec::new();
    for p in inline(&chars, 0, &mut groups) {
        match out.last_mut() {
            Some(last)
                if (last.style, &last.link, last.inflect) == (p.style, &p.link, p.inflect) =>
            {
                last.text.push_str(&p.text);
            }
            _ if p.text.is_empty() => {}
            _ => out.push(p),
        }
    }
    out
}

/// A run of `*`, `_` or `~` that may start or end an emphasis.
#[derive(Debug, Clone, Copy)]
struct Delimiter {
    mark: char,
    count: usize,
    opens: bool,
    closes: bool,
}

#[derive(Debug, Default)]
struct Item {
    piece: Piece,
    delimiter: Option<Delimiter>,
}

fn is_punctuation(c: char) -> bool {
    c.is_ascii_punctuation() || matches!(c, '\u{2010}'..='\u{2027}' | '\u{2030}'..='\u{205E}')
}

fn inline(c: &[char], depth: usize, groups: &mut usize) -> Vec<Piece> {
    let mut items: Vec<Item> = Vec::new();
    let mut text = String::new();
    let mut i = 0;
    while let Some(&ch) = c.get(i) {
        let next = c.get(i + 1).copied();
        let before = i.checked_sub(1).and_then(|j| c.get(j)).copied();
        let mut found: Option<(Vec<Item>, usize)> = None;
        match ch {
            '\\' if next.is_some_and(|n| n.is_ascii_punctuation()) => {
                text.extend(next);
                i += 2;
                continue;
            }
            '`' => found = code_span(c, i),
            '*' | '_' | '~' => {
                let count = c.iter().skip(i).take_while(|x| **x == ch).count();
                let after = c.get(i + count).copied();
                let item = Item {
                    delimiter: Some(delimiter(ch, count, before, after)),
                    ..Item::default()
                };
                found = Some((vec![item], count));
            }
            '[' | '^' | '!' if depth < MAX_DEPTH && (ch == '[' || next == Some('[')) => {
                found = bracket(c, i, depth, groups);
            }
            '<' => {
                let end = c.iter().skip(i).position(|x| *x == '>');
                let inside: String = end
                    .and_then(|e| c.get(i + 1..i + e))
                    .map(|s| s.iter().collect())
                    .unwrap_or_default();
                let spaced = inside.contains(char::is_whitespace);
                if !spaced && (inside.contains("://") || is_email(&inside)) {
                    found = Some((vec![link_item(&inside)], inside.chars().count() + 2));
                }
            }
            _ if before.is_none_or(|b| b.is_whitespace() || matches!(b, '*' | '_' | '~' | '(')) => {
                if let Some(address) = bare_link(c.get(i..).unwrap_or_default()) {
                    found = Some((vec![link_item(&address)], address.chars().count()));
                }
            }
            _ => {}
        }
        match found {
            Some((new, n)) => {
                push_text(&mut items, &mut text);
                items.extend(new);
                i += n.max(1);
            }
            None => {
                text.push(ch);
                i += 1;
            }
        }
    }
    push_text(&mut items, &mut text);
    emphasize(&mut items);
    items
        .into_iter()
        .map(|item| match item.delimiter {
            Some(d) => Piece {
                text: d.mark.to_string().repeat(d.count),
                ..item.piece
            },
            None => item.piece,
        })
        .collect()
}

fn push_text(items: &mut Vec<Item>, text: &mut String) {
    if !text.is_empty() {
        items.push(Item {
            piece: Piece {
                text: std::mem::take(text),
                ..Piece::default()
            },
            delimiter: None,
        });
    }
}

/// What a run of marks between two characters can do (CommonMark "flanking").
fn delimiter(mark: char, count: usize, before: Option<char>, after: Option<char>) -> Delimiter {
    let space = |c: Option<char>| c.is_none_or(char::is_whitespace);
    let punctuation = |c: Option<char>| c.is_some_and(is_punctuation);
    let left = !space(after) && (!punctuation(after) || space(before) || punctuation(before));
    let right = !space(before) && (!punctuation(before) || space(after) || punctuation(after));
    let (opens, closes) = match mark {
        // Not inside a word: `snake_case_name`.
        '_' => (
            left && (!right || punctuation(before)),
            right && (!left || punctuation(after)),
        ),
        '~' if count > 2 => (false, false),
        _ => (left, right),
    };
    Delimiter {
        mark,
        count,
        opens,
        closes,
    }
}

/// Pairs the delimiters and gives their style to what is between them.
fn emphasize(items: &mut [Item]) {
    let mut at = 0;
    while at < items.len() {
        let Some(closer) = items
            .get(at)
            .and_then(|i| i.delimiter)
            .filter(|d| d.closes && d.count > 0)
        else {
            at += 1;
            continue;
        };
        let opener = items.iter().take(at).rposition(|i| {
            i.delimiter.is_some_and(|o| {
                let thirds = (o.closes || closer.opens)
                    && (o.count + closer.count).is_multiple_of(3)
                    && !(o.count.is_multiple_of(3) && closer.count.is_multiple_of(3));
                o.mark == closer.mark
                    && o.opens
                    && o.count > 0
                    && if o.mark == '~' {
                        o.count == closer.count
                    } else {
                        !thirds
                    }
            })
        });
        let Some(from) = opener else {
            at += 1;
            continue;
        };
        let open_count = items
            .get(from)
            .and_then(|i| i.delimiter)
            .map_or(0, |d| d.count);
        let (used, style) = if closer.mark == '~' {
            (closer.count, STRIKE)
        } else if open_count >= 2 && closer.count >= 2 {
            (2, BOLD)
        } else {
            (1, ITALIC)
        };
        for item in items.iter_mut().take(at).skip(from + 1) {
            item.piece.style |= style;
            // Marks left alone inside are only characters.
            if let Some(d) = &mut item.delimiter {
                (d.opens, d.closes) = (false, false);
            }
        }
        for i in [from, at] {
            if let Some(d) = items.get_mut(i).and_then(|i| i.delimiter.as_mut()) {
                d.count -= used.min(d.count);
            }
        }
    }
}

/// `` `code` `` at `i`, and its length.
fn code_span(c: &[char], i: usize) -> Option<(Vec<Item>, usize)> {
    let ticks = |from: usize| c.iter().skip(from).take_while(|x| **x == '`').count();
    let n = ticks(i);
    let mut j = i + n;
    while j < c.len() {
        let m = ticks(j);
        if m == n {
            let inside = c.get(i + n..j)?;
            let blank = inside.iter().all(|x| *x == ' ');
            let inside = match inside {
                [' ', rest @ .., ' '] if !blank => rest,
                all => all,
            };
            let piece = Piece {
                text: inside.iter().collect(),
                style: CODE,
                ..Piece::default()
            };
            return Some((
                vec![Item {
                    piece,
                    delimiter: None,
                }],
                j + n - i,
            ));
        }
        j += m.max(1);
    }
    // No end: the marks are characters.
    Some((
        vec![Item {
            piece: Piece {
                text: "`".repeat(n),
                ..Piece::default()
            },
            delimiter: None,
        }],
        n,
    ))
}

/// `[text](address)`, `![text](address)` or `^[text](attribute: value)` at `i`, and its length.
fn bracket(c: &[char], i: usize, depth: usize, groups: &mut usize) -> Option<(Vec<Item>, usize)> {
    let kind = *c.get(i)?;
    let open = if kind == '[' { i } else { i + 1 };
    let close = matching(c, open, '[', ']')?;
    if c.get(close + 1) != Some(&'(') {
        return None;
    }
    let end = matching(c, close + 1, '(', ')')?;
    let target: String = c.get(close + 2..end)?.iter().collect();
    let mut inside = inline(c.get(open + 1..close)?, depth + 1, groups);
    match kind {
        '^' => {
            if !target.contains(':') {
                return None;
            }
            if target.replace(' ', "").contains("inflect:true") {
                *groups += 1;
                for p in &mut inside {
                    p.inflect = *groups;
                }
            }
        }
        '[' => {
            // `(address "title")`
            let address = target.split_whitespace().next().unwrap_or("");
            let address = address.trim_start_matches('<').trim_end_matches('>');
            for p in &mut inside {
                p.style |= LINK;
                p.link = Some(address.to_owned());
            }
        }
        _ => {}
    }
    let items = inside
        .into_iter()
        .map(|piece| Item {
            piece,
            delimiter: None,
        })
        .collect();
    Some((items, end + 1 - i))
}

/// The end of the bracket that opens at `from`.
fn matching(c: &[char], from: usize, open: char, close: char) -> Option<usize> {
    let mut level = 0usize;
    let mut j = from;
    while let Some(&x) = c.get(j) {
        if x == '\\' {
            j += 1;
        } else if x == open {
            level += 1;
        } else if x == close {
            level = level.checked_sub(1)?;
            if level == 0 {
                return Some(j);
            }
        } else if x == '\n' && open == '(' {
            return None;
        }
        j += 1;
    }
    None
}

fn link_item(address: &str) -> Item {
    Item {
        piece: Piece {
            text: address.to_owned(),
            style: LINK,
            link: Some(if is_email(address) {
                format!("mailto:{address}")
            } else {
                address.to_owned()
            }),
            inflect: 0,
        },
        delimiter: None,
    }
}

fn is_email(s: &str) -> bool {
    let name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+');
    s.split_once('@').is_some_and(|(user, host)| {
        !user.is_empty()
            && user.chars().all(name)
            && host.split('.').count() > 1
            && host
                .split('.')
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
    })
}

/// An address written without marks at the start of `c` (`https://swift.org`, `me@mail.com`).
fn bare_link(c: &[char]) -> Option<String> {
    let first = *c.first()?;
    if !first.is_ascii_alphanumeric() {
        return None;
    }
    let mut word: String = c
        .iter()
        .take_while(|x| !x.is_whitespace() && **x != '<')
        .collect();
    // The punctuation of the sentence around it.
    while let Some(last) = word.chars().last() {
        let unbalanced = last == ')' && word.matches(')').count() > word.matches('(').count();
        if unbalanced
            || matches!(
                last,
                '?' | '!' | '.' | ',' | ':' | '*' | '_' | '~' | '\'' | '"' | ';'
            )
        {
            word.pop();
        } else {
            break;
        }
    }
    let host = ["https://", "http://"]
        .iter()
        .find_map(|p| word.strip_prefix(p))
        .or_else(|| word.starts_with("www.").then_some(word.as_str()));
    let is_url = host.is_some_and(|h| {
        let host = h.split(['/', '?', '#', ':']).next().unwrap_or("");
        host.contains('.') && !host.starts_with('.') && !host.ends_with('.')
    });
    (is_url || is_email(&word)).then_some(word)
}

/// `^[3 message](inflect: true)`: "3 messages" (English; other languages keep the text).
fn inflect(pieces: &mut [Piece]) {
    let last = pieces.iter().map(|p| p.inflect).max().unwrap_or(0);
    for group in 1..=last {
        let text: String = pieces
            .iter()
            .filter(|p| p.inflect == group)
            .map(|p| p.text.as_str())
            .collect();
        let number = text
            .split(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | ',' | '-'))
            .find(|w| w.contains(|c: char| c.is_ascii_digit()));
        if number.is_none_or(|n| n == "1") {
            continue;
        }
        if let Some(p) = pieces
            .iter_mut()
            .rev()
            .find(|p| p.inflect == group && p.text.contains(char::is_alphabetic))
        {
            let end = p.text.trim_end_matches(|c: char| !c.is_alphabetic()).len();
            let (words, rest) = p.text.split_at(end);
            // "3 cups of tea": the noun is before "of".
            let (words, of) = words
                .find(" of ")
                .map_or((words, ""), |at| words.split_at(at));
            let start = words.rfind(|c: char| !c.is_alphabetic()).map_or(0, |at| {
                at + words
                    .get(at..)
                    .and_then(|w| w.chars().next())
                    .map_or(1, char::len_utf8)
            });
            let (head, noun) = words.split_at(start);
            p.text = format!("{head}{}{of}{rest}", plural(noun));
        }
    }
}

/// The plural of an English noun.
fn plural(noun: &str) -> String {
    const IRREGULAR: &[(&str, &str)] = &[
        ("person", "people"),
        ("child", "children"),
        ("man", "men"),
        ("woman", "women"),
        ("foot", "feet"),
        ("tooth", "teeth"),
        ("mouse", "mice"),
        ("goose", "geese"),
        ("leaf", "leaves"),
        ("life", "lives"),
        ("half", "halves"),
        ("knife", "knives"),
        ("shelf", "shelves"),
        ("potato", "potatoes"),
        ("tomato", "tomatoes"),
        ("fish", "fish"),
        ("sheep", "sheep"),
        ("series", "series"),
    ];
    let lower = noun.to_lowercase();
    if let Some((one, many)) = IRREGULAR.iter().find(|(one, _)| *one == lower) {
        // The case of the first letter stays.
        let same = one.chars().next() == noun.chars().next();
        let mut c = many.chars();
        return match c.next() {
            Some(first) if !same => first.to_uppercase().chain(c).collect(),
            _ => (*many).to_owned(),
        };
    }
    let ends = |s: &str| lower.ends_with(s);
    if noun.is_empty() {
        String::new()
    } else if ends("s") || ends("x") || ends("z") || ends("ch") || ends("sh") {
        format!("{noun}es")
    } else if ends("y") && !["ay", "ey", "oy", "uy"].iter().any(|v| ends(v)) {
        format!("{}ies", noun.get(..noun.len() - 1).unwrap_or(noun))
    } else {
        format!("{noun}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` with its styled parts as `{letters:part}`.
    fn read(text: &str) -> String {
        show(&parse(text))
    }

    fn show(pieces: &[Piece]) -> String {
        let mut out = String::new();
        for p in pieces {
            if p.style == 0 {
                out.push_str(&p.text);
                continue;
            }
            let names: String = [
                (BOLD, 'b'),
                (ITALIC, 'i'),
                (CODE, 'c'),
                (STRIKE, 's'),
                (LINK, 'l'),
            ]
            .iter()
            .filter(|(s, _)| p.style & s != 0)
            .map(|(_, n)| *n)
            .collect();
            out.push_str(&format!("{{{names}:{}}}", p.text));
        }
        out
    }

    #[test]
    fn emphasis_follows_commonmark() {
        for (text, expected) in [
            ("a **b** c", "a {b:b} c"),
            ("a *b* _c_ __d__", "a {i:b} {i:c} {b:d}"),
            ("***both***", "{bi:both}"),
            ("**bold *and italic***", "{b:bold }{bi:and italic}"),
            ("~~old~~ new ~once~", "{s:old} new {s:once}"),
            ("`let x = a*b*c`", "{c:let x = a*b*c}"),
            ("``a ` b``", "{c:a ` b}"),
            // Not Markdown.
            ("2 * 3 * 4", "2 * 3 * 4"),
            ("snake_case_name", "snake_case_name"),
            ("5 ** 2", "5 ** 2"),
            ("** not bold **", "** not bold **"),
            ("**open", "**open"),
            ("a ` b", "a ` b"),
            ("~~~a~~~", "~~~a~~~"),
            ("\\*stars\\*", "*stars*"),
            ("[draft] (later)", "[draft] (later)"),
            ("a[0](b", "a[0](b"),
            ("", ""),
        ] {
            assert_eq!(read(text), expected, "{text}");
        }
    }

    #[test]
    fn links() {
        for (text, expected) in [
            (
                "See [the **docs**](https://a.b/c_d_e).",
                "See {l:the }{bl:docs}.",
            ),
            (
                "https://swift.org/a_b_c, then",
                "{l:https://swift.org/a_b_c}, then",
            ),
            ("Write to me@mail.com!", "Write to {l:me@mail.com}!"),
            ("<https://a.b>", "{l:https://a.b}"),
            ("(www.a.b)", "({l:www.a.b})"),
            ("![photo](a.png)", "photo"),
            // No host, no address.
            (
                "http://localhost @me a@b 10:30",
                "http://localhost @me a@b 10:30",
            ),
        ] {
            assert_eq!(read(text), expected, "{text}");
        }
        let link = parse("[a](https://a.b \"title\")");
        assert_eq!(link[0].link.as_deref(), Some("https://a.b"));
        assert_eq!(
            parse("me@mail.com")[0].link.as_deref(),
            Some("mailto:me@mail.com")
        );
    }

    #[test]
    fn values_are_not_markdown() {
        let v = |i| value_mark(i).unwrap();
        let text = format!("**{}** and {}", v(0), v(1));
        let out = localized(&text, &["2*3*4".to_owned(), "**x**".to_owned()]);
        assert_eq!(styles(&out), [("2*3*4", BOLD), (" and **x**", 0)]);
        assert_eq!(unmarked(&out), "2*3*4 and **x**");
        assert!(!is_marked(&localized("plain", &[])));
    }

    #[test]
    fn numbers_agree() {
        let one = |n: &str, noun: &str| {
            let text = format!("^[{} {noun}](inflect: true)", value_mark(0).unwrap());
            localized(&text, &[n.to_owned()])
        };
        for (n, noun, expected) in [
            ("1", "message", "1 message"),
            ("0", "message", "0 messages"),
            ("2", "unread message", "2 unread messages"),
            ("3", "Person", "3 People"),
            ("3", "box", "3 boxes"),
            ("3", "city", "3 cities"),
            ("3", "day", "3 days"),
            ("3", "cup of tea", "3 cups of tea"),
        ] {
            assert_eq!(one(n, noun), expected);
        }
    }

    #[test]
    fn blocks_follow_each_other() {
        let text = "# Title\nOne\ntwo\n\n- **a**\n- b\n1. c";
        assert_eq!(show(&parse_blocks(text)), "TitleOne two{b:a}bc");
    }

    #[test]
    fn hostile_text_ends() {
        for text in [
            "[".repeat(5000),
            "*a_".repeat(3000),
            "[a](".repeat(2000),
            "`".repeat(3000),
            "^[1 x](inflect: true)".repeat(200),
        ] {
            let _ = parse(&text);
        }
    }
}
