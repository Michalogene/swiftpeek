//! Regular expressions (ADR-0033): `/…/` literals, `Regex("…")`, `NSRegularExpression` and
//! `.regularExpression`. A pattern compiles to a small program run by a backtracking machine
//! with an explicit stack and a step budget, so no pattern can overflow the stack or hang.
//!
//! Text is matched by `Character` (like Swift's `Regex`): positions are `String.Index` values.

use std::rc::Rc;

/// Steps one search may take.
const MAX_STEPS: u64 = 1_000_000;
/// Instructions of a compiled pattern (`{1000}` repeats are expanded).
const MAX_PROGRAM: usize = 20_000;
/// Nested groups.
const MAX_DEPTH: usize = 100;

/// Options of a pattern.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Flags {
    pub ignore_case: bool,
    pub multiline: bool,
    pub dot_all: bool,
    pub extended: bool,
    /// The whole pattern is plain text.
    pub literal: bool,
}

impl Flags {
    /// The options of letters `imsxq`.
    pub(crate) fn of(letters: &str) -> Self {
        let mut f = Self::default();
        for c in letters.chars() {
            f.set(c, true);
        }
        f
    }

    fn set(&mut self, c: char, on: bool) -> bool {
        match c {
            'i' => self.ignore_case = on,
            'm' => self.multiline = on,
            's' => self.dot_all = on,
            'x' => self.extended = on,
            'q' => self.literal = on,
            _ => return false,
        }
        true
    }
}

#[derive(Clone, Debug)]
enum Item {
    Range(char, char),
    Digit,
    Word,
    Space,
    Blank,
    Property(Rc<str>),
    Set(Set),
    /// Both sides (`&&`).
    Both(Box<(Set, Set)>),
}

#[derive(Clone, Debug, Default)]
struct Set {
    negated: bool,
    items: Vec<Item>,
}

#[derive(Clone, Copy, Debug)]
enum Assert {
    TextStart,
    TextEnd,
    /// The end, or before the last newline (`\Z`, and `$` without `m`).
    LastLineEnd,
    LineStart,
    LineEnd,
    Boundary(bool),
}

#[derive(Debug)]
enum Node {
    Empty,
    Literal(Rc<str>, bool),
    Any(bool),
    Set(Rc<Set>, bool),
    Assert(Assert),
    Group(usize, Box<Node>),
    Cat(Vec<Node>),
    Alt(Vec<Node>),
    Repeat {
        node: Box<Node>,
        min: usize,
        max: Option<usize>,
        greedy: bool,
    },
    Look {
        node: Box<Node>,
        behind: bool,
        negated: bool,
    },
    Atomic(Box<Node>),
    Back(usize, bool),
}

#[derive(Debug)]
enum Inst {
    Literal(Rc<str>, bool),
    Any(bool),
    Set(Rc<Set>, bool),
    Assert(Assert),
    Save(usize),
    /// Tries the first target, then the second.
    Split(usize, usize),
    Jump(usize),
    /// Leaves the loop when the iteration matched nothing.
    Progress(usize, usize),
    /// A group matched on its own up to its `End`; goes on after `next`.
    Look {
        behind: bool,
        negated: bool,
        next: usize,
    },
    Atomic(usize),
    Back(usize, bool),
    End,
}

/// A compiled pattern.
#[derive(Debug)]
pub(crate) struct Regex {
    program: Vec<Inst>,
    /// Names of the groups; the first one is the whole match.
    pub groups: Vec<Option<Rc<str>>>,
    slots: usize,
}

/// Positions of the groups of a match (`None`: the group took no part).
pub(crate) type Groups = Vec<Option<(usize, usize)>>;

/// Where a match may start and end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Anchor {
    /// Anywhere.
    None,
    /// At the start position.
    Start,
    /// From the start position to the end of the text.
    Whole,
}

struct Parser<'a> {
    text: Vec<&'a str>,
    at: usize,
    flags: Flags,
    groups: Vec<Option<Rc<str>>>,
    depth: usize,
}

type P<T> = Result<T, String>;

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a str> {
        self.text.get(self.at).copied()
    }

    fn eat(&mut self, s: &str) -> bool {
        let n = s.chars().count();
        let same = self
            .text
            .get(self.at..self.at + n)
            .is_some_and(|t| t.iter().copied().eq(s.split("").filter(|c| !c.is_empty())));
        if same {
            self.at += n;
        }
        same
    }

    fn next(&mut self) -> P<&'a str> {
        let c = self.peek().ok_or("the pattern ends too early")?;
        self.at += 1;
        Ok(c)
    }

    /// The text before `end`, which is consumed.
    fn until(&mut self, end: &str) -> P<String> {
        let mut out = String::new();
        while !self.eat(end) {
            out.push_str(self.next()?);
        }
        Ok(out)
    }

    fn skip_comments(&mut self) {
        while self.flags.extended {
            match self.peek() {
                Some(c) if c.trim().is_empty() => self.at += 1,
                Some("#") => {
                    while self.peek().is_some_and(|c| !c.contains('\n')) {
                        self.at += 1;
                    }
                }
                _ => break,
            }
        }
    }

    fn alternatives(&mut self) -> P<Node> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("groups are nested too deeply".into());
        }
        let flags = self.flags;
        let mut all = vec![self.sequence()?];
        while self.eat("|") {
            all.push(self.sequence()?);
        }
        self.flags = flags;
        self.depth -= 1;
        Ok(match all.len() {
            1 => all.pop().unwrap_or(Node::Empty),
            _ => Node::Alt(all),
        })
    }

    fn sequence(&mut self) -> P<Node> {
        let mut out = Vec::new();
        loop {
            self.skip_comments();
            match self.peek() {
                None | Some("|" | ")") => break,
                _ => {}
            }
            let Some(node) = self.atom()? else { continue };
            out.push(self.repeated(node)?);
        }
        Ok(Node::Cat(out))
    }

    fn repeated(&mut self, node: Node) -> P<Node> {
        self.skip_comments();
        let (min, max) = match self.peek() {
            Some("*") => (0, None),
            Some("+") => (1, None),
            Some("?") => (0, Some(1)),
            Some("{") => match self.bounds()? {
                Some(b) => b,
                None => return Ok(node),
            },
            _ => return Ok(node),
        };
        self.at += 1;
        let greedy = !self.eat("?");
        let possessive = greedy && self.eat("+");
        let node = Node::Repeat {
            node: Box::new(node),
            min,
            max,
            greedy,
        };
        Ok(if possessive {
            Node::Atomic(Box::new(node))
        } else {
            node
        })
    }

    /// `{2}`, `{2,}`, `{2,5}`, `{,5}`: stops on the brace. `None`: a literal brace.
    fn bounds(&mut self) -> P<Option<(usize, Option<usize>)>> {
        let start = self.at;
        self.at += 1;
        let mut text = String::new();
        while let Some(c) = self.peek() {
            if c == "}" {
                break;
            }
            text.push_str(c);
            self.at += 1;
        }
        let number = |s: &str| s.trim().parse::<usize>().ok();
        let bounds = match text.split_once(',') {
            _ if self.peek().is_none() => None,
            None => number(&text).map(|n| (n, Some(n))),
            Some((a, b)) => match (number(a), number(b)) {
                (Some(a), None) if b.trim().is_empty() => Some((a, None)),
                (Some(a), Some(b)) => Some((a, Some(b))),
                (None, Some(b)) if a.trim().is_empty() => Some((0, Some(b))),
                _ => None,
            },
        };
        match bounds {
            Some((a, Some(b))) if a > b => Err(format!("the range {{{text}}} is empty")),
            Some(b) => Ok(Some(b)),
            None => {
                self.at = start;
                Ok(None)
            }
        }
    }

    /// One element; `None` for `(?i)` and comments.
    fn atom(&mut self) -> P<Option<Node>> {
        let icase = self.flags.ignore_case;
        let c = self.next()?;
        Ok(Some(match c {
            "." => Node::Any(self.flags.dot_all),
            "^" if self.flags.multiline => Node::Assert(Assert::LineStart),
            "^" => Node::Assert(Assert::TextStart),
            "$" if self.flags.multiline => Node::Assert(Assert::LineEnd),
            "$" => Node::Assert(Assert::LastLineEnd),
            "[" => Node::Set(Rc::new(self.set()?), icase),
            "(" => return self.group(),
            "*" | "+" | "?" => return Err(format!("nothing to repeat before `{c}`")),
            "\\" => return self.escape().map(Some),
            _ => Node::Literal(Rc::from(c), icase),
        }))
    }

    fn group(&mut self) -> P<Option<Node>> {
        let flags = self.flags;
        let node = if self.eat("?") {
            if self.eat("#") {
                self.until(")")?;
                return Ok(None);
            }
            let look = [
                ("=", false, false),
                ("!", false, true),
                ("<=", true, false),
                ("<!", true, true),
            ]
            .into_iter()
            .find(|(s, ..)| self.eat(s));
            if let Some((_, behind, negated)) = look {
                Node::Look {
                    node: Box::new(self.alternatives()?),
                    behind,
                    negated,
                }
            } else if self.eat(">") {
                Node::Atomic(Box::new(self.alternatives()?))
            } else if self.eat("<") || self.eat("P<") {
                let name = self.until(">")?;
                self.capture(Some(Rc::from(name.as_str())))?
            } else {
                let mut on = true;
                loop {
                    match self.next()? {
                        "-" => on = false,
                        ":" => break,
                        // The rest of the enclosing group.
                        ")" => return Ok(None),
                        c => {
                            let c = c.chars().next().unwrap_or(' ');
                            if !self.flags.set(c, on) {
                                return Err(format!("unknown group `(?{c}`"));
                            }
                        }
                    }
                }
                self.alternatives()?
            }
        } else {
            self.capture(None)?
        };
        if !self.eat(")") {
            return Err("a group is not closed".into());
        }
        self.flags = flags;
        Ok(Some(node))
    }

    fn capture(&mut self, name: Option<Rc<str>>) -> P<Node> {
        let index = self.groups.len();
        self.groups.push(name);
        Ok(Node::Group(index, Box::new(self.alternatives()?)))
    }

    fn escape(&mut self) -> P<Node> {
        let icase = self.flags.ignore_case;
        let c = self.next()?;
        Ok(match c {
            "b" => Node::Assert(Assert::Boundary(true)),
            "B" => Node::Assert(Assert::Boundary(false)),
            "A" => Node::Assert(Assert::TextStart),
            "z" => Node::Assert(Assert::TextEnd),
            "Z" => Node::Assert(Assert::LastLineEnd),
            "X" => Node::Any(true),
            "N" => Node::Any(false),
            "Q" => {
                let text = self.until("\\E")?;
                Node::Cat(
                    crate::chars::graphemes(&text)
                        .into_iter()
                        .map(|c| Node::Literal(Rc::from(c), icase))
                        .collect(),
                )
            }
            "k" => {
                let end = if self.eat("<") { ">" } else { "}" };
                if end == "}" && !self.eat("{") {
                    return Err("`\\k` needs a group name".into());
                }
                let name = self.until(end)?;
                let i = self.groups.iter().position(|g| g.as_deref() == Some(&name));
                Node::Back(i.ok_or(format!("no group is named `{name}`"))?, icase)
            }
            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" => {
                let i: usize = c.parse().unwrap_or(0);
                if i >= self.groups.len() {
                    return Err(format!("there is no group {i}"));
                }
                Node::Back(i, icase)
            }
            _ => match self.escaped_item(c)? {
                (Item::Range(a, _), false) => {
                    let mut buffer = [0; 4];
                    Node::Literal(Rc::from(&*a.encode_utf8(&mut buffer)), icase)
                }
                (item, negated) => Node::Set(
                    Rc::new(Set {
                        negated,
                        items: vec![item],
                    }),
                    icase,
                ),
            },
        })
    }

    /// What `\c` stands for, in a set or not, and whether it is the opposite.
    fn escaped_item(&mut self, c: &str) -> P<(Item, bool)> {
        let one = |c: char| (Item::Range(c, c), false);
        Ok(match c {
            "d" => (Item::Digit, false),
            "D" => (Item::Digit, true),
            "w" => (Item::Word, false),
            "W" => (Item::Word, true),
            "s" => (Item::Space, false),
            "S" => (Item::Space, true),
            "h" => (Item::Blank, false),
            "H" => (Item::Blank, true),
            "v" | "R" => (Item::Range('\n', '\r'), false),
            "n" => one('\n'),
            "r" => one('\r'),
            "t" => one('\t'),
            "f" => one('\u{c}'),
            "a" => one('\u{7}'),
            "e" => one('\u{1b}'),
            "0" => one('\0'),
            "x" | "u" | "U" => {
                let hex = if self.eat("{") {
                    self.until("}")?
                } else {
                    let n = match c {
                        "x" => 2,
                        "u" => 4,
                        _ => 8,
                    };
                    let mut hex = String::new();
                    for _ in 0..n {
                        hex.push_str(self.next()?);
                    }
                    hex
                };
                let c = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32);
                one(c.ok_or(format!("`{hex}` is not a character"))?)
            }
            "p" | "P" => {
                if !self.eat("{") {
                    return Err("`\\p` needs a property in braces".into());
                }
                let name = self.until("}")?;
                let (name, not) = match name.strip_prefix('^') {
                    Some(n) => (n.to_owned(), true),
                    None => (name, false),
                };
                (property(&name)?, (c == "P") != not)
            }
            _ => match c.chars().next() {
                Some(x) if x.is_ascii_alphanumeric() => {
                    return Err(format!("unknown escape `\\{x}`"));
                }
                Some(x) => one(x),
                None => return Err("the pattern ends too early".into()),
            },
        })
    }

    /// A set after its `[`.
    fn set(&mut self) -> P<Set> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("sets are nested too deeply".into());
        }
        let mut set = Set {
            negated: self.eat("^"),
            items: Vec::new(),
        };
        let mut first = true;
        loop {
            if self.eat("&&") {
                let left = Set {
                    negated: false,
                    items: std::mem::take(&mut set.items),
                };
                let right = self.set()?;
                set.items.push(Item::Both(Box::new((left, right))));
                break;
            }
            let c = self.next()?;
            let item = match c {
                "]" if !first => break,
                "[" if self.eat(":") => {
                    let name = self.until(":]")?;
                    match name.strip_prefix('^') {
                        Some(n) => Item::Set(Set {
                            negated: true,
                            items: vec![property(n)?],
                        }),
                        None => property(&name)?,
                    }
                }
                "[" => Item::Set(self.set()?),
                "\\" => {
                    let e = self.next()?;
                    if e == "b" {
                        Item::Range('\u{8}', '\u{8}')
                    } else {
                        match self.escaped_item(e)? {
                            (item, false) => item,
                            (item, true) => Item::Set(Set {
                                negated: true,
                                items: vec![item],
                            }),
                        }
                    }
                }
                _ if self.flags.extended && c.trim().is_empty() => continue,
                _ => {
                    let mut out = c.chars().map(|c| Item::Range(c, c));
                    let item = out.next().ok_or("the pattern ends too early")?;
                    set.items.extend(out);
                    item
                }
            };
            first = false;
            // `a-z`; a dash before `]` is a dash.
            if let Item::Range(from, _) = item
                && self.peek() == Some("-")
                && !matches!(self.text.get(self.at + 1), None | Some(&("]" | "[")))
            {
                self.at += 1;
                let c = self.next()?;
                let to = if c == "\\" {
                    let e = self.next()?;
                    match self.escaped_item(e)? {
                        (Item::Range(to, _), false) => to,
                        _ => return Err("a range needs a character at each end".into()),
                    }
                } else {
                    c.chars().next().unwrap_or(from)
                };
                if to < from {
                    return Err(format!("the range {from}-{to} is reversed"));
                }
                set.items.push(Item::Range(from, to));
                continue;
            }
            set.items.push(item);
        }
        self.depth -= 1;
        Ok(set)
    }
}

/// A Unicode property or a POSIX class.
fn property(name: &str) -> P<Item> {
    let name = name.rsplit('=').next().unwrap_or(name);
    let key: String = name
        .chars()
        .filter(|c| !matches!(c, '_' | ' ' | '-'))
        .collect::<String>()
        .to_ascii_lowercase();
    let known = matches!(
        key.as_str(),
        "l" | "letter"
            | "alphabetic"
            | "alpha"
            | "lu"
            | "uppercase"
            | "uppercaseletter"
            | "upper"
            | "ll"
            | "lowercase"
            | "lowercaseletter"
            | "lower"
            | "n"
            | "nd"
            | "number"
            | "digit"
            | "decimalnumber"
            | "alnum"
            | "p"
            | "punct"
            | "punctuation"
            | "s"
            | "symbol"
            | "z"
            | "zs"
            | "space"
            | "whitespace"
            | "blank"
            | "xdigit"
            | "hexdigit"
            | "ascii"
            | "emoji"
            | "emojipresentation"
            | "han"
            | "hiragana"
            | "katakana"
            | "latin"
            | "greek"
            | "cyrillic"
            | "arabic"
            | "hebrew"
            | "hangul"
            | "any"
    );
    if known {
        Ok(Item::Property(Rc::from(key.as_str())))
    } else {
        Err(format!("unknown character property `{name}`"))
    }
}

fn has_property(c: char, name: &str) -> bool {
    let code = u32::from(c);
    match name {
        "l" | "letter" | "alphabetic" | "alpha" => c.is_alphabetic(),
        "lu" | "uppercase" | "uppercaseletter" | "upper" => c.is_uppercase(),
        "ll" | "lowercase" | "lowercaseletter" | "lower" => c.is_lowercase(),
        "n" | "nd" | "number" | "digit" | "decimalnumber" => c.is_numeric(),
        "alnum" => c.is_alphanumeric(),
        "p" | "punct" | "punctuation" => {
            (c.is_ascii_punctuation() && !is_symbol(c))
                || matches!(code, 0xA1 | 0xA7 | 0xAB | 0xB6 | 0xB7 | 0xBB | 0xBF)
                || matches!(code, 0x2010..=0x2027 | 0x2030..=0x205E | 0x3001..=0x3003 | 0x3008..=0x3011)
        }
        "s" | "symbol" => is_symbol(c),
        "z" | "zs" | "space" | "whitespace" => c.is_whitespace(),
        "blank" => is_blank(c),
        "xdigit" | "hexdigit" => c.is_ascii_hexdigit(),
        "ascii" => c.is_ascii(),
        "emoji" | "emojipresentation" => {
            matches!(code, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B50 | 0x2B55)
        }
        "han" => {
            matches!(code, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x323AF)
        }
        "hiragana" => matches!(code, 0x3041..=0x309F),
        "katakana" => matches!(code, 0x30A0..=0x30FF),
        "latin" => c.is_alphabetic() && (code < 0x250 || matches!(code, 0x1E00..=0x1EFF)),
        "greek" => matches!(code, 0x370..=0x3FF | 0x1F00..=0x1FFF),
        "cyrillic" => matches!(code, 0x400..=0x52F),
        "arabic" => matches!(code, 0x600..=0x6FF | 0x750..=0x77F),
        "hebrew" => matches!(code, 0x590..=0x5FF),
        "hangul" => matches!(code, 0x1100..=0x11FF | 0xAC00..=0xD7A3),
        _ => true,
    }
}

fn is_symbol(c: char) -> bool {
    matches!(c, '$' | '+' | '<' | '=' | '>' | '^' | '`' | '|' | '~')
        || matches!(u32::from(c), 0xA2..=0xA6 | 0xA8..=0xA9 | 0xAC | 0xAE..=0xB1 | 0xB4 | 0xD7 | 0xF7
            | 0x20A0..=0x20C0 | 0x2100..=0x2BFF | 0x1F000..=0x1FAFF)
}

fn is_blank(c: char) -> bool {
    c == '\t' || (c.is_whitespace() && !matches!(u32::from(c), 0xA..=0xD | 0x85 | 0x2028 | 0x2029))
}

fn is_newline(s: &str) -> bool {
    matches!(
        s,
        "\n" | "\r" | "\r\n" | "\u{b}" | "\u{c}" | "\u{85}" | "\u{2028}" | "\u{2029}"
    )
}

fn is_word(s: &str) -> bool {
    s.chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric() || c == '_')
}

impl Set {
    /// Whether the character `s` (of scalars `first`, …) is in the set.
    fn has(&self, s: &str, first: char) -> bool {
        self.negated
            != self.items.iter().any(|i| match i {
                Item::Range(a, b) => (*a..=*b).contains(&first) && s.len() == first.len_utf8(),
                Item::Digit => first.is_ascii_digit(),
                Item::Word => is_word(s),
                Item::Space => first.is_whitespace(),
                Item::Blank => is_blank(first),
                Item::Property(p) => has_property(first, p),
                Item::Set(set) => set.has(s, first),
                Item::Both(b) => b.0.has(s, first) && b.1.has(s, first),
            })
    }

    fn matches(&self, s: &str, icase: bool) -> bool {
        let Some(first) = s.chars().next() else {
            return false;
        };
        if self.has(s, first) {
            return true;
        }
        icase && {
            let (lower, upper) = (s.to_lowercase(), s.to_uppercase());
            [lower, upper]
                .iter()
                .any(|x| x.chars().next().is_some_and(|c| self.has(x, c)))
        }
    }
}

struct Compiler {
    program: Vec<Inst>,
    slots: usize,
}

impl Compiler {
    fn push(&mut self, i: Inst) -> P<usize> {
        if self.program.len() >= MAX_PROGRAM {
            return Err("the pattern is too large".into());
        }
        self.program.push(i);
        Ok(self.program.len() - 1)
    }

    fn set(&mut self, at: usize, i: Inst) {
        if let Some(slot) = self.program.get_mut(at) {
            *slot = i;
        }
    }

    fn here(&self) -> usize {
        self.program.len()
    }

    fn split(&mut self, at: usize, body: usize, exit: usize, greedy: bool) {
        self.set(
            at,
            if greedy {
                Inst::Split(body, exit)
            } else {
                Inst::Split(exit, body)
            },
        );
    }

    fn node(&mut self, n: &Node) -> P<()> {
        match n {
            Node::Empty => {}
            Node::Literal(c, i) => {
                self.push(Inst::Literal(Rc::clone(c), *i))?;
            }
            Node::Any(all) => {
                self.push(Inst::Any(*all))?;
            }
            Node::Set(s, i) => {
                self.push(Inst::Set(Rc::clone(s), *i))?;
            }
            Node::Assert(a) => {
                self.push(Inst::Assert(*a))?;
            }
            Node::Back(g, i) => {
                self.push(Inst::Back(*g, *i))?;
            }
            Node::Group(i, n) => {
                self.push(Inst::Save(i * 2))?;
                self.node(n)?;
                self.push(Inst::Save(i * 2 + 1))?;
            }
            Node::Cat(all) => {
                for n in all {
                    self.node(n)?;
                }
            }
            Node::Alt(all) => {
                let mut ends = Vec::new();
                for (i, n) in all.iter().enumerate() {
                    if i + 1 == all.len() {
                        self.node(n)?;
                        break;
                    }
                    let split = self.push(Inst::End)?;
                    self.node(n)?;
                    ends.push(self.push(Inst::End)?);
                    let next = self.here();
                    self.set(split, Inst::Split(split + 1, next));
                }
                let end = self.here();
                for e in ends {
                    self.set(e, Inst::Jump(end));
                }
            }
            Node::Look {
                node,
                behind,
                negated,
            } => {
                let at = self.push(Inst::End)?;
                self.node(node)?;
                self.push(Inst::End)?;
                let next = self.here();
                self.set(
                    at,
                    Inst::Look {
                        behind: *behind,
                        negated: *negated,
                        next,
                    },
                );
            }
            Node::Atomic(node) => {
                let at = self.push(Inst::End)?;
                self.node(node)?;
                self.push(Inst::End)?;
                let next = self.here();
                self.set(at, Inst::Atomic(next));
            }
            Node::Repeat {
                node,
                min,
                max,
                greedy,
            } => {
                for _ in 0..*min {
                    let before = self.here();
                    self.node(node)?;
                    if self.here() == before {
                        return Ok(());
                    }
                }
                if let Some(max) = max {
                    let mut exits = Vec::new();
                    for _ in *min..*max {
                        let split = self.push(Inst::End)?;
                        self.node(node)?;
                        if self.here() == split + 1 {
                            break;
                        }
                        exits.push(split);
                    }
                    let end = self.here();
                    for e in exits {
                        self.split(e, e + 1, end, *greedy);
                    }
                } else {
                    let slot = self.slots;
                    self.slots += 1;
                    let split = self.push(Inst::End)?;
                    self.push(Inst::Save(slot))?;
                    self.node(node)?;
                    let end = self.here() + 2;
                    self.push(Inst::Progress(slot, end))?;
                    self.push(Inst::Jump(split))?;
                    self.split(split, split + 1, end, *greedy);
                }
            }
        }
        Ok(())
    }
}

/// The state of a search.
struct Machine<'t> {
    text: &'t [&'t str],
    slots: Vec<Option<usize>>,
    steps: u64,
}

impl Regex {
    /// Compiles `pattern`.
    pub(crate) fn new(pattern: &str, flags: Flags) -> Result<Self, String> {
        let mut p = Parser {
            text: crate::chars::graphemes(pattern),
            at: 0,
            flags,
            groups: vec![None],
            depth: 0,
        };
        let node = if flags.literal {
            Node::Cat(
                p.text
                    .iter()
                    .map(|c| Node::Literal(Rc::from(*c), flags.ignore_case))
                    .collect(),
            )
        } else {
            let node = p.alternatives()?;
            if p.peek().is_some() {
                return Err("a `)` closes nothing".into());
            }
            node
        };
        let mut c = Compiler {
            program: Vec::new(),
            slots: p.groups.len() * 2,
        };
        c.node(&node)?;
        c.push(Inst::End)?;
        Ok(Self {
            program: c.program,
            groups: p.groups,
            slots: c.slots,
        })
    }

    /// The first match of `text` from `from`; the steps taken are added to `steps`.
    /// `Err`: the search takes too long.
    pub(crate) fn find(
        &self,
        text: &[&str],
        from: usize,
        anchor: Anchor,
        steps: &mut u64,
    ) -> Result<Option<Groups>, String> {
        let mut m = Machine {
            text,
            slots: Vec::new(),
            steps: 0,
        };
        let last = if anchor == Anchor::None {
            text.len()
        } else {
            from
        };
        let must_end = (anchor == Anchor::Whole).then_some(text.len());
        let mut found = Ok(None);
        for start in from..=last {
            m.slots.clear();
            m.slots.resize(self.slots, None);
            match self.run(&mut m, 0, start, must_end) {
                Ok(Some(end)) => {
                    let groups = (0..self.groups.len()).map(|i| {
                        if i == 0 {
                            return Some((start, end));
                        }
                        let slot = |i: usize| m.slots.get(i).copied().flatten();
                        Some((slot(i * 2)?, slot(i * 2 + 1)?))
                    });
                    found = Ok(Some(groups.collect()));
                    break;
                }
                Ok(None) => {}
                Err(e) => {
                    found = Err(e);
                    break;
                }
            }
        }
        *steps += m.steps;
        found
    }

    /// Runs the program from `pc` at `pos` until an `End` (at `must_end` if given): the
    /// position reached.
    fn run(
        &self,
        m: &mut Machine<'_>,
        pc: usize,
        pos: usize,
        must_end: Option<usize>,
    ) -> Result<Option<usize>, String> {
        let (mut pc, mut pos) = (pc, pos);
        // Alternatives left to try, and the slots to put back before trying them.
        let mut stack: Vec<(usize, usize, usize)> = Vec::new();
        let mut undo: Vec<(usize, Option<usize>)> = Vec::new();
        loop {
            m.steps += 1;
            if m.steps > MAX_STEPS {
                return Err("the regular expression takes too long on this text".into());
            }
            let next = match self.program.get(pc) {
                None | Some(Inst::End) => {
                    if must_end.is_none_or(|e| e == pos) {
                        return Ok(Some(pos));
                    }
                    None
                }
                Some(Inst::Literal(c, icase)) => m
                    .text
                    .get(pos)
                    .filter(|t| ***t == **c || (*icase && t.to_lowercase() == c.to_lowercase()))
                    .map(|_| (pc + 1, pos + 1)),
                Some(Inst::Any(all)) => m
                    .text
                    .get(pos)
                    .filter(|t| *all || !is_newline(t))
                    .map(|_| (pc + 1, pos + 1)),
                Some(Inst::Set(s, icase)) => m
                    .text
                    .get(pos)
                    .filter(|t| s.matches(t, *icase))
                    .map(|_| (pc + 1, pos + 1)),
                Some(Inst::Assert(a)) => a.holds(m.text, pos).then_some((pc + 1, pos)),
                Some(Inst::Save(slot)) => {
                    if let Some(s) = m.slots.get_mut(*slot) {
                        undo.push((*slot, *s));
                        *s = Some(pos);
                    }
                    Some((pc + 1, pos))
                }
                Some(Inst::Split(a, b)) => {
                    stack.push((*b, pos, undo.len()));
                    Some((*a, pos))
                }
                Some(Inst::Jump(to)) => Some((*to, pos)),
                Some(Inst::Progress(slot, exit)) => {
                    if m.slots.get(*slot).copied().flatten() == Some(pos) {
                        Some((*exit, pos))
                    } else {
                        Some((pc + 1, pos))
                    }
                }
                Some(Inst::Back(g, icase)) => {
                    let slot = |i: usize| m.slots.get(i).copied().flatten();
                    slot(g * 2)
                        .zip(slot(g * 2 + 1))
                        .and_then(|(a, b)| m.text.get(a..b))
                        .filter(|said| {
                            m.text.get(pos..pos + said.len()).is_some_and(|t| {
                                t.iter().zip(*said).all(|(x, y)| {
                                    x == y || (*icase && x.to_lowercase() == y.to_lowercase())
                                })
                            })
                        })
                        .map(|said| (pc + 1, pos + said.len()))
                }
                Some(Inst::Atomic(next)) => {
                    let saved = m.slots.clone();
                    let end = self.run(m, pc + 1, pos, None)?;
                    undo.extend(changes(&saved, &m.slots));
                    end.map(|e| (*next, e))
                }
                Some(Inst::Look {
                    behind,
                    negated,
                    next,
                }) => {
                    let saved = m.slots.clone();
                    let mut hit = false;
                    if *behind {
                        for start in (0..=pos).rev() {
                            if self.run(m, pc + 1, start, Some(pos))?.is_some() {
                                hit = true;
                                break;
                            }
                        }
                    } else {
                        hit = self.run(m, pc + 1, pos, None)?.is_some();
                    }
                    if hit && !negated {
                        undo.extend(changes(&saved, &m.slots));
                    } else {
                        m.slots = saved;
                    }
                    (hit != *negated).then_some((*next, pos))
                }
            };
            if let Some(n) = next {
                (pc, pos) = n;
                continue;
            }
            let Some((back_pc, back_pos, len)) = stack.pop() else {
                for (slot, old) in undo.drain(..).rev() {
                    if let Some(s) = m.slots.get_mut(slot) {
                        *s = old;
                    }
                }
                return Ok(None);
            };
            for (slot, old) in undo.drain(len..).rev() {
                if let Some(s) = m.slots.get_mut(slot) {
                    *s = old;
                }
            }
            (pc, pos) = (back_pc, back_pos);
        }
    }
}

/// The slots that changed, with their old value.
fn changes(old: &[Option<usize>], new: &[Option<usize>]) -> Vec<(usize, Option<usize>)> {
    old.iter()
        .zip(new)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, _))| (i, *a))
        .collect()
}

impl Assert {
    fn holds(self, text: &[&str], pos: usize) -> bool {
        let before = pos.checked_sub(1).and_then(|i| text.get(i));
        let after = text.get(pos);
        match self {
            Self::TextStart => pos == 0,
            Self::TextEnd => after.is_none(),
            Self::LastLineEnd => {
                after.is_none() || (pos + 1 == text.len() && after.is_some_and(|c| is_newline(c)))
            }
            Self::LineStart => before.is_none_or(|c| is_newline(c)),
            Self::LineEnd => after.is_none_or(|c| is_newline(c)),
            Self::Boundary(on) => {
                on == (before.is_some_and(|c| is_word(c)) != after.is_some_and(|c| is_word(c)))
            }
        }
    }
}

/// The pattern and the flags of a literal as written: `/…/`, `#/…/#` (several lines: `x`).
pub(crate) fn literal(source: &str) -> (String, &'static str) {
    let hashes = source.chars().take_while(|c| *c == '#').count();
    let inner = source
        .get(hashes + 1..source.len().saturating_sub(hashes + 1))
        .unwrap_or("");
    if inner.starts_with(['\n', '\r']) {
        return (inner.trim().to_owned(), "x");
    }
    if hashes == 0 {
        return (inner.replace("\\/", "/"), "");
    }
    (inner.to_owned(), "")
}

/// `template` with `$1`, `${1}` and `\$` replaced by the groups.
pub(crate) fn expand(template: &str, text: &[&str], groups: &Groups) -> String {
    let mut out = String::new();
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next()),
            '$' if chars.peek().is_some_and(char::is_ascii_digit) => {
                let mut i = 0;
                while let Some(d) = chars.peek().and_then(|c| c.to_digit(10)) {
                    let next = i * 10 + d as usize;
                    if i > 0 && next >= groups.len() {
                        break;
                    }
                    i = next;
                    chars.next();
                }
                if let Some(Some((a, b))) = groups.get(i) {
                    out.push_str(&text.get(*a..*b).unwrap_or_default().concat());
                }
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn search(pattern: &str, flags: &str, text: &str, anchor: Anchor) -> Option<Vec<String>> {
        let r = Regex::new(pattern, Flags::of(flags)).unwrap();
        let t = crate::chars::graphemes(text);
        let g = r.find(&t, 0, anchor, &mut 0).unwrap()?;
        Some(
            g.iter()
                .map(|g| g.map_or("-".to_owned(), |(a, b)| t[a..b].concat()))
                .collect(),
        )
    }

    fn first(pattern: &str, text: &str) -> String {
        search(pattern, "", text, Anchor::None).map_or("none".into(), |g| g.join(","))
    }

    #[test]
    fn patterns_match() {
        for (pattern, text, expected) in [
            ("a+b", "xaab", "aab"),
            ("a+?", "aaa", "a"),
            ("(a|ab)(c|bcd)(d*)", "abcd", "abcd,a,bcd,"),
            (
                "(\\d{3})-(\\d{4})",
                "call 555-1234 now",
                "555-1234,555,1234",
            ),
            (
                "[^@\\s]+@[^@\\s]+\\.[^@\\s]+",
                "to a.b@c.org !",
                "a.b@c.org",
            ),
            ("^\\w+$", "one two", "none"),
            ("\\bfoo\\b", "a foo b", "foo"),
            ("(?i)HELLO", "say hello", "hello"),
            ("(?<y>\\d+)-\\k<y>", "12-13 14-14", "14-14,14"),
            ("(a)|(b)", "b", "b,-,b"),
            ("(?=.*\\d)(?=.*[a-z]).{4,}", "ab1d", "ab1d"),
            ("(?<=\\$)\\d+", "cost $42", "42"),
            ("(?<!\\$)\\b\\d+", "$42 17", "17"),
            ("(a*)*b", "aaab", "aaab,"),
            ("(?:a|b)*+c", "ababc", "ababc"),
            ("[a-z&&[^aeiou]]+", "aeixyz", "xyz"),
            ("[[:alpha:]_-]+", "12 a_-b", "a_-b"),
            ("\\p{Lu}\\p{Ll}+", "le Monde", "Monde"),
            ("x{,2}y", "xxxy", "xxy"),
            ("a{x", "a{x", "a{x"),
            ("\\u{1F600}|é", "café", "é"),
            (".", "👨‍👩‍👧!", "👨‍👩‍👧"),
            ("\\Qa.b\\E", "aab a.b", "a.b"),
        ] {
            assert_eq!(first(pattern, text), expected, "{pattern}");
        }
        assert!(search("[a-z0-9._]{3,20}", "", "lea.m", Anchor::Whole).is_some());
        assert!(search("[a-z0-9._]{3,20}", "", "Lea", Anchor::Whole).is_none());
        assert!(search("a|ab", "", "ab", Anchor::Whole).is_some());
        assert!(search("b", "", "ab", Anchor::Start).is_none());
        assert!(search("^b$", "m", "a\nb\nc", Anchor::None).is_some());
        assert!(search(" a  b # two", "x", "ab", Anchor::Whole).is_some());
    }

    #[test]
    fn broken_patterns_are_errors() {
        for p in [
            "(",
            ")",
            "*a",
            "[a",
            "a{3,1}",
            "\\",
            "(?<n",
            "\\k<n>",
            "[z-a]",
            "\\p{Zorg}",
            "\\1",
        ] {
            assert!(Regex::new(p, Flags::default()).is_err(), "{p}");
        }
        assert!(Regex::new(&"(".repeat(5000), Flags::default()).is_err());
        assert!(Regex::new("((a{1000}){1000}){1000}", Flags::default()).is_err());
    }

    #[test]
    fn a_search_is_bounded() {
        let r = Regex::new("(a+)+$", Flags::default()).unwrap();
        let text = "a".repeat(60) + "b";
        let t = crate::chars::graphemes(&text);
        let mut steps = 0;
        assert!(r.find(&t, 0, Anchor::None, &mut steps).is_err());
        assert!(steps <= MAX_STEPS + 1);
    }

    #[test]
    fn literals_and_templates() {
        assert_eq!(literal("/a\\/b/"), ("a/b".into(), ""));
        assert_eq!(literal("#/a/b/#"), ("a/b".into(), ""));
        assert_eq!(literal("#/\n  a # x\n  b\n/#"), ("a # x\n  b".into(), "x"));
        let t = ["a", "b", "c"];
        let g = vec![Some((0, 3)), Some((1, 2))];
        assert_eq!(expand("<$1$0>\\$1$9", &t, &g), "<babc>$1");
    }
}
