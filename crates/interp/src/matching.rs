//! Where Swift code meets [`crate::regex`]: `Regex` values, the string methods that take one,
//! and the functions behind `NSRegularExpression`.

use std::rc::Rc;

use swiftpeek_syntax::Span;

use crate::interp::{Ctx, Interp, R};
use crate::regex::{Anchor, Flags, Groups, Regex, expand};
use crate::stdlib::{Args, range};
use crate::value::{Str, Tuple, Value};

/// The internal functions of this module the prelude calls.
pub(crate) const BUILTINS: &[&str] = &["_regexError", "_regexFind", "_regexExpand"];

/// Compiled patterns kept.
const MAX_CACHED: usize = 64;

/// String methods that accept a `Regex`.
const METHODS: &[&str] = &[
    "contains",
    "starts",
    "wholeMatch",
    "firstMatch",
    "prefixMatch",
    "matches",
    "ranges",
    "firstRange",
    "replacing",
    "split",
    "trimmingPrefix",
];

/// A pattern to look for: a `Regex`, or a string with `CompareOptions`.
struct Pattern {
    text: Str,
    flags: Str,
    /// Its groups have no static type (`Regex(string)`): the output is an `AnyRegexOutput`.
    untyped: bool,
}

fn text_of(v: Option<&Value>) -> Str {
    match v {
        Some(Value::Str(s)) => Rc::clone(s),
        _ => Rc::from(""),
    }
}

fn index(i: usize) -> i64 {
    i64::try_from(i).unwrap_or(i64::MAX)
}

fn span_value((a, b): (usize, usize)) -> Value {
    range(index(a), index(b))
}

/// The pattern of a `Regex` value.
fn pattern_of(v: &Value) -> Option<Pattern> {
    match v {
        Value::Struct(s) if &*s.ty.name == "Regex" => Some(Pattern {
            text: text_of(s.fields.first()),
            flags: text_of(s.fields.get(1)),
            untyped: matches!(s.fields.get(2), Some(Value::Bool(true))),
        }),
        _ => None,
    }
}

/// `true` if `v` is the option `name` (bit `bit`), or a set that has it.
fn has_option(v: &Value, name: &str, bit: i64) -> bool {
    match v {
        Value::Native(n) => &*n.member == name,
        Value::Array(l) | Value::Set(l) => l.iter().any(|x| has_option(x, name, bit)),
        Value::Struct(s) => matches!(s.fields.first(), Some(Value::Int(i)) if i & bit != 0),
        _ => false,
    }
}

impl Interp {
    /// The value of a regex literal.
    pub(crate) fn regex_literal(&mut self, source: &str, span: Span, ctx: &Ctx) -> R<Value> {
        let (pattern, flags) = crate::regex::literal(source);
        if let Err(e) = &*self.compiled(&pattern, flags) {
            let message = format!("This regular expression cannot be read: {e}.");
            return Ok(self.opaque(ctx.file, span, "runtime.unsupported", message));
        }
        let args = vec![
            ("_pattern", Value::str(&pattern)),
            ("_flags", Value::str(flags)),
        ];
        self.prelude_value("Regex", args, span, ctx)
    }

    fn compiled(&mut self, pattern: &str, flags: &str) -> Rc<Result<Regex, String>> {
        let key = (Str::from(pattern), Str::from(flags));
        if let Some(r) = self.regexes.get(&key) {
            return Rc::clone(r);
        }
        if self.regexes.len() >= MAX_CACHED {
            self.regexes.clear();
        }
        let r = Rc::new(Regex::new(pattern, Flags::of(flags)));
        self.regexes.insert(key, Rc::clone(&r));
        r
    }

    /// The next match of a pattern, whose cost counts as evaluation steps.
    fn find(
        &mut self,
        regex: &Rc<Result<Regex, String>>,
        text: &[&str],
        from: usize,
        anchor: Anchor,
        (span, ctx): (Span, &Ctx),
    ) -> R<Option<Groups>> {
        let Ok(r) = &**regex else { return Ok(None) };
        let mut steps = 0;
        let found = r.find(text, from, anchor, &mut steps);
        self.burn(usize::try_from(steps / 8).unwrap_or(0), ctx.file, span)?;
        found.map_err(|e| self.fault(ctx.file, span, "runtime.fuel", format!("Gave up: {e}.")))
    }

    /// Every match of a pattern, up to `limit`.
    fn find_all(
        &mut self,
        regex: &Rc<Result<Regex, String>>,
        text: &[&str],
        (from, limit): (usize, usize),
        at: (Span, &Ctx),
    ) -> R<Vec<Groups>> {
        let mut out = Vec::new();
        let mut from = from;
        while from <= text.len() && out.len() < limit {
            let Some(g) = self.find(regex, text, from, Anchor::None, at)? else {
                break;
            };
            let (a, b) = g.first().copied().flatten().unwrap_or((from, from));
            from = if b == a { b + 1 } else { b };
            out.push(g);
        }
        Ok(out)
    }

    /// Calls one of [`BUILTINS`].
    pub(crate) fn regex_builtin(
        &mut self,
        name: &str,
        args: &Args,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let arg = |i: usize| args.get(i).map(|(_, v)| v);
        let int = |i: usize| match arg(i) {
            Some(Value::Int(n)) => usize::try_from(*n).unwrap_or(0),
            _ => 0,
        };
        Ok(match name {
            "_regexError" => match &*self.compiled(&text_of(arg(0)), &text_of(arg(1))) {
                Ok(_) => Value::Nil,
                Err(e) => Value::str(e),
            },
            // The groups of the matches in `[from, to)`: `[[[start, end]?]]`.
            "_regexFind" => {
                let regex = self.compiled(&text_of(arg(0)), &text_of(arg(1)));
                let text = text_of(arg(2));
                let mut chars = crate::chars::graphemes(&text);
                chars.truncate(int(4));
                let limit = int(5);
                let all = self.find_all(&regex, &chars, (int(3), limit), (span, ctx))?;
                let pair = |(a, b)| Value::array(vec![Value::Int(index(a)), Value::Int(index(b))]);
                Value::array(
                    all.into_iter()
                        .map(|g| {
                            Value::array(
                                g.into_iter().map(|s| s.map_or(Value::Nil, pair)).collect(),
                            )
                        })
                        .collect(),
                )
            }
            _ => {
                let text = text_of(arg(1));
                let groups: Groups = match arg(2) {
                    Some(Value::Array(l)) => l
                        .iter()
                        .map(|v| match v {
                            Value::Array(p) => match (p.first(), p.get(1)) {
                                (Some(Value::Int(a)), Some(Value::Int(b))) => {
                                    Some((usize::try_from(*a).ok()?, usize::try_from(*b).ok()?))
                                }
                                _ => None,
                            },
                            _ => None,
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                let out = expand(&text_of(arg(0)), &crate::chars::graphemes(&text), &groups);
                self.check_str(out.len(), ctx.file, span)?;
                Value::str(&out)
            }
        })
    }

    /// A `Regex.Match`.
    fn match_value(
        &mut self,
        regex: &Rc<Result<Regex, String>>,
        untyped: bool,
        text: &[&str],
        groups: &Groups,
        (span, ctx): (Span, &Ctx),
    ) -> R<Value> {
        let names: Vec<Option<Str>> = match &**regex {
            Ok(r) => r.groups.clone(),
            Err(_) => Vec::new(),
        };
        let said = |g: &Option<(usize, usize)>| {
            g.and_then(|(a, b)| text.get(a..b))
                .map_or(Value::Nil, |t| Value::str(&t.concat()))
        };
        let whole = groups.first().copied().flatten().unwrap_or((0, 0));
        let output = if untyped {
            let mut elements = Vec::with_capacity(groups.len());
            for (g, name) in groups.iter().zip(&names) {
                let args = vec![
                    ("substring", said(g)),
                    ("range", g.map_or(Value::Nil, span_value)),
                    (
                        "name",
                        name.as_ref()
                            .map_or(Value::Nil, |n| Value::Str(Rc::clone(n))),
                    ),
                ];
                elements.push(self.prelude_value("_RegexElement", args, span, ctx)?);
            }
            let args = vec![("_elements", Value::array(elements))];
            self.prelude_value("AnyRegexOutput", args, span, ctx)?
        } else if groups.len() < 2 {
            groups.first().map_or(Value::Nil, said)
        } else {
            Value::Tuple(Rc::new(Tuple(
                groups
                    .iter()
                    .zip(names)
                    .map(|(g, name)| (name, said(g)))
                    .collect(),
            )))
        };
        let args = vec![("output", output), ("range", span_value(whole))];
        self.prelude_value("_RegexMatch", args, span, ctx)
    }

    /// The part `name` (`.1`, `.year`) of a match: its output is read through it.
    pub(crate) fn match_member(recv: &Value, name: &str) -> Option<Value> {
        let Value::Struct(s) = recv else { return None };
        if &*s.ty.name != "_RegexMatch" {
            return None;
        }
        match s.fields.first()? {
            Value::Tuple(t) => t.element(name).cloned(),
            whole if name == "0" => Some(whole.clone()),
            _ => None,
        }
    }

    /// A string method called with a `Regex`, or with the options of `CompareOptions` that
    /// need one. `None`: another overload.
    pub(crate) fn regex_method(
        &mut self,
        s: &str,
        method: &str,
        args: &Args,
        span: Span,
        ctx: &Ctx,
    ) -> R<Option<Value>> {
        if matches!(method, "range" | "replacingOccurrences") {
            return self.compare_method(s, method, args, span, ctx);
        }
        if !METHODS.contains(&method) {
            return Ok(None);
        }
        let Some(p) = args.iter().take(2).find_map(|(_, v)| pattern_of(v)) else {
            // `"abc".firstMatch(of: "b")`, `ranges(of: "b")`: plain text.
            let plain = matches!(
                method,
                "firstRange" | "ranges" | "wholeMatch" | "firstMatch"
            );
            let Some(Value::Str(text)) = args.first().map(|(_, v)| v).filter(|_| plain) else {
                return Ok(None);
            };
            let p = Pattern {
                text: Rc::clone(text),
                flags: Rc::from("q"),
                untyped: false,
            };
            return self
                .pattern_method(s, method, &p, args, span, ctx)
                .map(Some);
        };
        self.pattern_method(s, method, &p, args, span, ctx)
            .map(Some)
    }

    fn pattern_method(
        &mut self,
        s: &str,
        method: &str,
        p: &Pattern,
        args: &Args,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let at = (span, ctx);
        let regex = self.compiled(&p.text, &p.flags);
        let text = crate::chars::graphemes(s);
        let label = |l: &str| {
            args.iter()
                .find(|(x, _)| x.as_deref() == Some(l))
                .map(|(_, v)| v)
        };
        let limit = |l: &str| match label(l) {
            Some(Value::Int(n)) => usize::try_from(*n).unwrap_or(0),
            _ => usize::MAX,
        };
        let slice = |a: usize, b: usize| Value::str(&text.get(a..b).unwrap_or_default().concat());
        let anchor = match method {
            "wholeMatch" => Anchor::Whole,
            "prefixMatch" | "starts" | "trimmingPrefix" => Anchor::Start,
            _ => Anchor::None,
        };
        Ok(match method {
            "matches" | "ranges" => {
                let all = self.find_all(&regex, &text, (0, usize::MAX), at)?;
                let mut out = Vec::with_capacity(all.len());
                for g in &all {
                    out.push(if method == "ranges" {
                        span_value(g.first().copied().flatten().unwrap_or((0, 0)))
                    } else {
                        self.match_value(&regex, p.untyped, &text, g, at)?
                    });
                }
                Value::array(out)
            }
            "replacing" => {
                let all = self.find_all(&regex, &text, (0, limit("maxReplacements")), at)?;
                let with = label("with")
                    .or_else(|| args.last().map(|(_, v)| v))
                    .cloned();
                let mut out = String::new();
                let mut done = 0;
                for g in &all {
                    let (a, b) = g.first().copied().flatten().unwrap_or((0, 0));
                    out.push_str(&text.get(done..a).unwrap_or_default().concat());
                    done = b;
                    match &with {
                        Some(f @ Value::Func(_)) => {
                            let m = self.match_value(&regex, p.untyped, &text, g, at)?;
                            let v = self.call_func(f, vec![m], span, ctx)?;
                            out.push_str(&crate::describe::description(&v));
                        }
                        Some(v) => out.push_str(&crate::describe::description(v)),
                        None => {}
                    }
                    self.check_str(out.len(), ctx.file, span)?;
                }
                out.push_str(&text.get(done..).unwrap_or_default().concat());
                Value::str(&out)
            }
            "split" => {
                let all = self.find_all(&regex, &text, (0, limit("maxSplits")), at)?;
                let omit = !matches!(label("omittingEmptySubsequences"), Some(Value::Bool(false)));
                let mut out = Vec::new();
                let mut done = 0;
                let cuts = all.iter().filter_map(|g| g.first().copied().flatten());
                for (a, b) in cuts.chain([(text.len(), text.len())]) {
                    if a > done || !omit {
                        out.push(slice(done, a));
                    }
                    done = b;
                }
                Value::array(out)
            }
            _ => {
                let found = self.find(&regex, &text, 0, anchor, at)?;
                let whole = found.as_ref().and_then(|g| g.first().copied().flatten());
                match (method, found) {
                    ("contains" | "starts", g) => Value::Bool(g.is_some()),
                    ("trimmingPrefix", _) => slice(whole.map_or(0, |(_, b)| b), text.len()),
                    ("firstRange", _) => whole.map_or(Value::Nil, span_value),
                    (_, None) => Value::Nil,
                    (_, Some(g)) => self.match_value(&regex, p.untyped, &text, &g, at)?,
                }
            }
        })
    }

    /// `range(of:options:range:)` and `replacingOccurrences(of:with:options:range:)` with
    /// options or a range.
    fn compare_method(
        &mut self,
        s: &str,
        method: &str,
        args: &Args,
        span: Span,
        ctx: &Ctx,
    ) -> R<Option<Value>> {
        let label = |l: &str| {
            args.iter()
                .find(|(x, _)| x.as_deref() == Some(l))
                .map(|(_, v)| v)
        };
        let bounds = match label("range") {
            Some(Value::Range(r)) => r.int_bounds(),
            _ => None,
        };
        let has = |name: &str, bit| label("options").is_some_and(|v| has_option(v, name, bit));
        let is_regex = has("regularExpression", 1024);
        let ignore_case = has("caseInsensitive", 1);
        let backwards = has("backwards", 4);
        let anchored = has("anchored", 8);
        if !(is_regex || ignore_case || backwards || anchored || bounds.is_some()) {
            return Ok(None);
        }
        let mut flags = String::new();
        if !is_regex {
            flags.push('q');
        }
        if ignore_case {
            flags.push('i');
        }
        let pattern = text_of(args.first().map(|(_, v)| v));
        if pattern.is_empty() {
            return Ok(None);
        }
        let regex = self.compiled(&pattern, &flags);
        let all_text = crate::chars::graphemes(s);
        let clamp = |i: i64| usize::try_from(i).unwrap_or(0).min(all_text.len());
        let (from, to) = bounds.map_or((0, all_text.len()), |(a, b)| (clamp(a), clamp(b)));
        let text = all_text.get(..to).unwrap_or_default();
        let limit = if method == "range" && !backwards {
            1
        } else {
            usize::MAX
        };
        let mut all = self.find_all(&regex, text, (from, limit), (span, ctx))?;
        if anchored {
            all.retain(|g| match g.first().copied().flatten() {
                Some((_, b)) if backwards => b == to,
                Some((a, _)) => a == from,
                None => false,
            });
        }
        if method == "range" {
            let last = all.last().and_then(|g| g.first().copied().flatten());
            return Ok(Some(last.map_or(Value::Nil, span_value)));
        }
        let with = label("with").map_or_else(String::new, crate::describe::description);
        let mut out = String::new();
        let mut done = 0;
        for g in &all {
            let (a, b) = g.first().copied().flatten().unwrap_or((0, 0));
            out.push_str(&all_text.get(done..a).unwrap_or_default().concat());
            done = b;
            if is_regex {
                out.push_str(&expand(&with, &all_text, g));
            } else {
                out.push_str(&with);
            }
            self.check_str(out.len(), ctx.file, span)?;
        }
        out.push_str(&all_text.get(done..).unwrap_or_default().concat());
        Ok(Some(Value::str(&out)))
    }
}
