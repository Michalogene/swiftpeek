//! Active `#if` clause selection: SwiftPeek previews an iOS device in a debug build.
//!
//! True: `os(iOS)`, `DEBUG`, `targetEnvironment(simulator)`, `arch(arm64)`, `canImport(M)` for
//! Apple modules, `swift(>=X)` / `compiler(>=X)` up to 6.2, `true`. Anything else is false;
//! a condition that cannot be parsed is false.

use crate::modules::{ModuleSupport, module_info};

/// The Swift language version SwiftPeek pretends to be.
const SWIFT_VERSION: [u32; 3] = [6, 2, 0];

/// Index of the active clause of an `#if` chain whose clauses have `conditions` (`None` for
/// `#else`), or `None` when no clause is active.
#[must_use]
pub fn active_clause<'a>(conditions: impl Iterator<Item = Option<&'a str>>) -> Option<usize> {
    for (i, cond) in conditions.enumerate() {
        match cond {
            None => return Some(i),
            Some(c) if is_active(c) => return Some(i),
            Some(_) => {}
        }
    }
    None
}

/// Evaluates one `#if` condition.
#[must_use]
pub fn is_active(condition: &str) -> bool {
    let condition = condition.split("//").next().unwrap_or_default();
    let tokens = tokenize(condition);
    let mut parser = Parser { tokens, pos: 0 };
    let value = parser.or();
    value
        .filter(|_| parser.pos == parser.tokens.len())
        .unwrap_or(false)
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Ident(String),
    Version(String),
    LParen,
    RParen,
    Not,
    And,
    Or,
    Ge,
    Lt,
    Comma,
    Other,
}

fn tokenize(s: &str) -> Vec<Tok> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        match c {
            c if c.is_whitespace() => i += 1,
            '(' => {
                out.push(Tok::LParen);
                i += 1;
            }
            ')' => {
                out.push(Tok::RParen);
                i += 1;
            }
            ',' => {
                out.push(Tok::Comma);
                i += 1;
            }
            '!' => {
                out.push(Tok::Not);
                i += 1;
            }
            '&' if chars.get(i + 1) == Some(&'&') => {
                out.push(Tok::And);
                i += 2;
            }
            '|' if chars.get(i + 1) == Some(&'|') => {
                out.push(Tok::Or);
                i += 2;
            }
            '>' if chars.get(i + 1) == Some(&'=') => {
                out.push(Tok::Ge);
                i += 2;
            }
            '<' => {
                out.push(Tok::Lt);
                i += 1;
            }
            c if c.is_ascii_digit() => {
                let start = i;
                while chars
                    .get(i)
                    .is_some_and(|c| c.is_ascii_digit() || *c == '.')
                {
                    i += 1;
                }
                out.push(Tok::Version(
                    chars.get(start..i).unwrap_or(&[]).iter().collect(),
                ));
            }
            c if c.is_alphanumeric() || c == '_' => {
                let start = i;
                while chars
                    .get(i)
                    .is_some_and(|c| c.is_alphanumeric() || *c == '_' || *c == '.')
                {
                    i += 1;
                }
                out.push(Tok::Ident(
                    chars.get(start..i).unwrap_or(&[]).iter().collect(),
                ));
            }
            _ => {
                out.push(Tok::Other);
                i += 1;
            }
        }
    }
    out
}

struct Parser {
    tokens: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.pos)
    }

    fn eat(&mut self, t: &Tok) -> bool {
        if self.peek() == Some(t) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn or(&mut self) -> Option<bool> {
        let mut v = self.and()?;
        while self.eat(&Tok::Or) {
            let rhs = self.and()?;
            v = v || rhs;
        }
        Some(v)
    }

    fn and(&mut self) -> Option<bool> {
        let mut v = self.unary()?;
        while self.eat(&Tok::And) {
            let rhs = self.unary()?;
            v = v && rhs;
        }
        Some(v)
    }

    fn unary(&mut self) -> Option<bool> {
        if self.eat(&Tok::Not) {
            return self.unary().map(|v| !v);
        }
        self.primary()
    }

    fn primary(&mut self) -> Option<bool> {
        if self.eat(&Tok::LParen) {
            let v = self.or()?;
            return self.eat(&Tok::RParen).then_some(v);
        }
        let Some(Tok::Ident(name)) = self.peek().cloned() else {
            return None;
        };
        self.pos += 1;
        if !self.eat(&Tok::LParen) {
            return Some(matches!(name.as_str(), "DEBUG" | "true"));
        }
        // A platform condition: collect its arguments up to `)`.
        let mut args = Vec::new();
        let mut cmp = None;
        while let Some(t) = self.peek().cloned() {
            self.pos += 1;
            match t {
                Tok::RParen => {
                    return Some(platform(&name, &args, cmp));
                }
                Tok::Ident(a) | Tok::Version(a) => args.push(a),
                Tok::Ge => cmp = Some(true),
                Tok::Lt => cmp = Some(false),
                Tok::Comma => {}
                _ => return None,
            }
        }
        None
    }
}

fn platform(name: &str, args: &[String], ge: Option<bool>) -> bool {
    let first = args.first().map_or("", String::as_str);
    match name {
        "os" => first == "iOS",
        "arch" => first == "arm64",
        "targetEnvironment" => first == "simulator",
        "canImport" => {
            let module = first.split('.').next().unwrap_or("");
            module_info(module).support != ModuleSupport::Unknown
                || matches!(
                    module,
                    "Darwin" | "os" | "OSLog" | "CoreGraphics" | "QuartzCore" | "UIKit" | "Swift"
                )
        }
        "swift" | "compiler" => {
            let wanted = parse_version(first);
            match ge {
                Some(true) => SWIFT_VERSION >= wanted,
                Some(false) => SWIFT_VERSION < wanted,
                None => false,
            }
        }
        "hasFeature" | "hasAttribute" => true,
        _ => false,
    }
}

fn parse_version(s: &str) -> [u32; 3] {
    let mut out = [0; 3];
    for (slot, part) in out.iter_mut().zip(s.split('.')) {
        *slot = part.parse().unwrap_or(0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions() {
        for (cond, expected) in [
            ("DEBUG", true),
            ("os(iOS)", true),
            ("os(macOS)", false),
            ("!os(macOS)", true),
            ("os(iOS) || os(macOS)", true),
            ("os(iOS) && !DEBUG", false),
            ("canImport(UIKit)", true),
            ("canImport(SwiftUI)", true),
            ("canImport(Kingfisher)", false),
            ("targetEnvironment(simulator)", true),
            ("swift(>=5.9)", true),
            ("swift(>=7)", false),
            ("compiler(<6.0)", false),
            ("arch(x86_64)", false),
            ("(DEBUG && os(iOS)) || false", true),
            ("os(iOS) // phones", true),
            ("RELEASE", false),
            ("os(", false),
            ("", false),
        ] {
            assert_eq!(is_active(cond), expected, "{cond}");
        }
    }

    #[test]
    fn clause_selection() {
        assert_eq!(
            active_clause([Some("os(macOS)"), Some("os(iOS)"), None].into_iter()),
            Some(1)
        );
        assert_eq!(
            active_clause([Some("os(macOS)"), None].into_iter()),
            Some(1)
        );
        assert_eq!(active_clause([Some("os(macOS)")].into_iter()), None);
    }
}
