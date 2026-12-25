//! The text side of Foundation's formatters (ADR-0030).
//!
//! `NumberFormatter`, `DateFormatter`, `RelativeDateTimeFormatter`… are Swift classes of the
//! prelude: they hold the options and call the functions below, which know the locales.

use std::rc::Rc;

use swiftpeek_syntax::Span;

use crate::decimal::{Dec, Rounding};
use crate::foundation;
use crate::interp::{Ctx, Interp, R};
use crate::locale::Locale;
use crate::ops::as_f64;
use crate::stdlib::Args;
use crate::value::Value;

/// The internal functions of this module the prelude calls.
pub(crate) const BUILTINS: &[&str] = &[
    "_formatDate",
    "_qrCode",
    "_formatDateStyles",
    "_parseDate",
    "_dateTemplate",
    "_isoDate",
    "_parseISO",
    "_formatDecimal",
    "_formatMoney",
    "_formatPercent",
    "_parseNumber",
    "_spellOut",
    "_ordinal",
    "_formatBytes",
    "_relativeTime",
    "_listText",
    "_roundDecimal",
    "_formatMeasurement",
    "_formatStyled",
];

fn text(v: Option<&Value>) -> &str {
    match v {
        Some(Value::Str(s)) => s,
        _ => "",
    }
}

fn int(v: Option<&Value>) -> Option<usize> {
    match v {
        Some(Value::Int(i)) => Some(usize::try_from(*i).unwrap_or(0).min(64)),
        _ => None,
    }
}

fn date(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Date(d)) => Some(*d),
        _ => None,
    }
}

fn flag(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Bool(true)))
}

/// Calls one of [`BUILTINS`]; a missing or wrong argument gives `nil`.
pub(crate) fn call(
    interp: &mut Interp,
    name: &str,
    args: &Args,
    span: Span,
    ctx: &Ctx,
) -> R<Value> {
    let a = |i: usize| args.get(i).map(|(_, v)| v);
    let session = interp.config.locale;
    let locale = |i: usize| match text(a(i)) {
        "" => session,
        // `en_US_POSIX`, the locale of fixed formats, writes like `en_US`.
        id if id.starts_with("en_US") => &crate::locale::EN_US,
        id => crate::locale::by_id(id).unwrap_or(&crate::locale::EN_US),
    };
    let out = match name {
        "_formatDate" => {
            date(a(0)).map(|t| Value::str(&crate::dates::format_pattern(locale(2), t, text(a(1)))))
        }
        "_qrCode" => match a(0) {
            Some(Value::Data(d)) => Some(Value::str(&foundation::qr_code(d, text(a(1))))),
            _ => None,
        },
        "_formatDateStyles" => {
            date(a(0)).map(|t| Value::str(&date_styles(locale(3), t, text(a(1)), text(a(2)))))
        }
        "_parseDate" => {
            crate::dates::parse_pattern(locale(2), text(a(0)), text(a(1))).map(Value::Date)
        }
        "_dateTemplate" => Some(Value::str(&crate::dates::from_template(
            locale(1),
            text(a(0)),
        ))),
        "_isoDate" => date(a(0)).map(|t| Value::str(&iso(t, flag(a(1))))),
        "_parseISO" => crate::dates::parse_iso8601(text(a(0)), flag(a(1))).map(Value::Date),
        "_formatDecimal" => a(0).map(|v| {
            let n = number(
                v,
                false,
                int(a(2)).unwrap_or(0),
                int(a(3)).unwrap_or(6),
                flag(a(4)),
            );
            let n = with_int_digits(&n, int(a(1)).unwrap_or(0));
            Value::str(&locale(5).number(&n))
        }),
        "_formatMoney" => a(0).map(|v| {
            let code = match text(a(1)) {
                "" => "USD",
                c => c,
            };
            let (known, digits) = currency_symbol(code);
            let symbol = match text(a(2)) {
                "" => known,
                s => s,
            };
            let (min, max) = (int(a(3)).unwrap_or(digits), int(a(4)).unwrap_or(digits));
            let n = number(v, false, min, max.max(min), flag(a(5)));
            let body = n.strip_prefix('-');
            Value::str(&locale(6).currency(body.is_some(), symbol, body.unwrap_or(&n)))
        }),
        "_formatPercent" => a(0).map(|v| {
            let n = number(
                v,
                true,
                int(a(1)).unwrap_or(0),
                int(a(2)).unwrap_or(0),
                true,
            );
            Value::str(&locale(3).percent(&format!("{n}%")))
        }),
        "_parseNumber" => parse_number(locale(1), text(a(0))),
        "_spellOut" => a(0).and_then(as_f64).map(|x| Value::str(&spell_out(x))),
        "_ordinal" => match a(0) {
            Some(Value::Int(i)) => Some(Value::str(&ordinal(*i))),
            _ => None,
        },
        "_formatBytes" => a(0)
            .and_then(as_f64)
            .map(|n| Value::str(&session.number(&bytes(n, text(a(1)))))),
        "_relativeTime" => match (date(a(0)), date(a(1))) {
            (Some(t), Some(now)) => Some(Value::str(&relative(t, now, flag(a(2)), text(a(3))))),
            _ => None,
        },
        "_listText" => {
            let items = match a(0) {
                Some(v) => crate::stdlib::elements(interp, v, span, ctx)?,
                None => Vec::new(),
            };
            let mut words = Vec::with_capacity(items.len());
            for v in &items {
                words.push(interp.describe(v, ctx, span)?);
            }
            Some(Value::str(&list(&words, text(a(1)))))
        }
        "_formatMeasurement" => a(0).map(|v| {
            let options = crate::measure::Options {
                width: text(a(2)),
                as_provided: flag(a(3)),
                hides_scale: false,
                digits: int(a(4)).zip(int(a(5))),
            };
            Value::str(&crate::measure::write(session, v, text(a(1)), options))
        }),
        "_formatStyled" => match (a(0), a(1)) {
            (Some(v), Some(style)) => Some(Value::str(&interp.format_with_style(v, style))),
            _ => None,
        },
        "_roundDecimal" => match (a(0), a(1)) {
            (Some(v), Some(Value::Int(places))) => {
                let how = match text(a(2)) {
                    "up" => Rounding::Up,
                    "down" => Rounding::Down,
                    "bankers" => Rounding::Bankers,
                    _ => Rounding::Plain,
                };
                let places = i32::try_from(*places).unwrap_or(0);
                dec(v).map(|d| Value::decimal(d.round(places, how)))
            }
            _ => None,
        },
        _ => None,
    };
    Ok(out.unwrap_or(Value::Nil))
}

fn dec(v: &Value) -> Option<Dec> {
    match v {
        Value::Decimal(d) => Some(**d),
        Value::Int(i) => Some(Dec::from_int(*i)),
        Value::Double(d) => Dec::from_f64(*d),
        _ => None,
    }
}

/// The digits after the point a number style asks for (`.number.precision(.fractionLength(1))`).
fn fraction_digits(style: &Value) -> Option<(usize, usize)> {
    let Value::Native(n) = style else {
        return None;
    };
    if &*n.member != "precision" {
        return n.recv.as_ref().and_then(fraction_digits);
    }
    let Some((_, Value::Native(p))) = n.args.first() else {
        return None;
    };
    match p.args.first().map(|(_, v)| v) {
        Some(Value::Range(r)) => {
            let (lo, hi) = r.int_bounds()?;
            let at = |i: i64| usize::try_from(i).ok();
            Some((at(lo)?, at(hi - 1)?))
        }
        n => int(n).map(|n| (n, n)),
    }
}

/// `v` (times 100 for a percentage) with `min..=max` digits after the point, as `en_US`
/// writes it. A `Decimal` is exact.
pub(crate) fn number(v: &Value, percent: bool, min: usize, max: usize, grouping: bool) -> String {
    let Value::Decimal(d) = v else {
        let x = as_f64(v).unwrap_or(0.0);
        let x = if percent { x * 100.0 } else { x };
        return foundation::decimal(x, min, max, grouping);
    };
    let scaled = if percent {
        d.checked_mul(Dec::from_int(100)).unwrap_or(**d)
    } else {
        **d
    };
    let (body, negative) = scaled.fixed(min, max);
    let (int, frac) = body
        .split_once('.')
        .map_or((&*body, None), |(i, f)| (i, Some(f)));
    let int = if grouping {
        foundation::group(int)
    } else {
        int.to_owned()
    };
    let sign = if negative { "-" } else { "" };
    match frac {
        Some(f) => format!("{sign}{int}.{f}"),
        None => format!("{sign}{int}"),
    }
}

/// `minimumIntegerDigits`: zeros before the number.
fn with_int_digits(n: &str, min: usize) -> String {
    let (sign, body) = n.strip_prefix('-').map_or(("", n), |b| ("-", b));
    let int = body.split('.').next().unwrap_or(body);
    let have = int.chars().filter(char::is_ascii_digit).count();
    // `.5` of a formatter that asks for no integer digit keeps its zero, like `%g`.
    format!("{sign}{}{body}", "0".repeat(min.saturating_sub(have)))
}

/// The symbol and the number of decimals of a currency; its code when it has no symbol.
pub(crate) fn currency_symbol(code: &str) -> (&str, usize) {
    match code {
        "USD" => ("$", 2),
        "EUR" => ("€", 2),
        "GBP" => ("£", 2),
        "JPY" => ("¥", 0),
        "CNY" => ("CN¥", 2),
        "INR" => ("₹", 2),
        "CAD" => ("CA$", 2),
        "AUD" => ("A$", 2),
        "NZD" => ("NZ$", 2),
        "MXN" => ("MX$", 2),
        "BRL" => ("R$", 2),
        "KRW" => ("₩", 0),
        "ILS" => ("₪", 2),
        "VND" => ("₫", 0),
        "HKD" => ("HK$", 2),
        "TWD" => ("NT$", 2),
        other => (other, 2),
    }
}

fn parse_number(locale: &Locale, s: &str) -> Option<Value> {
    // The separators of the locale are read off a formatted number.
    let sample = locale.number("1,234,567.5");
    let ascii = |s: &str| -> String {
        s.chars()
            .map(|c| {
                c.to_digit(10)
                    .and_then(|d| char::from_digit(d, 10))
                    .unwrap_or(c)
            })
            .collect()
    };
    let sample = ascii(&sample);
    let seps: Vec<char> = sample.chars().filter(|c| !c.is_ascii_digit()).collect();
    let point = seps.last().copied().unwrap_or('.');
    let clean: String = ascii(s)
        .chars()
        .filter_map(|c| match c {
            c if c == point => Some('.'),
            c if c.is_ascii_digit() || c == '-' => Some(c),
            c if seps.contains(&c) || c.is_whitespace() || "$€£¥%".contains(c) => None,
            _ => Some('?'),
        })
        .collect();
    if let Ok(i) = clean.parse::<i64>() {
        return Some(Value::Int(i));
    }
    let x = clean.parse::<f64>().ok()?;
    x.is_finite().then_some(Value::Double(x))
}

/// `DateFormatter` with `dateStyle` and `timeStyle`.
fn date_styles(locale: &Locale, t: f64, date: &str, time: &str) -> String {
    let d = match date {
        "short" => Some("numeric"),
        "medium" => Some("abbreviated"),
        "long" => Some("long"),
        "full" => Some("complete"),
        _ => None,
    };
    let tm = match time {
        "short" => Some("shortened"),
        "medium" => Some("standard"),
        "long" | "full" => Some("complete"),
        _ => None,
    };
    let s = foundation::format_date_in(locale, t, d, tm);
    // `dateStyle = .short` has two digits for the year in the US.
    if date == "short" && locale.id == crate::locale::EN_US.id {
        let year = foundation::component_of(t, "year");
        return s.replacen(
            &format!("/{year}"),
            &format!("/{:02}", year.rem_euclid(100)),
            1,
        );
    }
    s
}

fn iso(t: f64, fraction: bool) -> String {
    let s = foundation::iso8601(t);
    if !fraction {
        return s;
    }
    let ms = ((t - t.floor()) * 1000.0).floor();
    format!("{}.{ms:03}Z", s.trim_end_matches('Z'))
}

const ONES: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

fn word(list: &[&'static str], i: u64) -> &'static str {
    usize::try_from(i)
        .ok()
        .and_then(|i| list.get(i))
        .copied()
        .unwrap_or("")
}

fn spell_int(n: u64) -> String {
    match n {
        0..20 => word(&ONES, n).to_owned(),
        20..100 => {
            let tens = word(&TENS, n / 10);
            match n % 10 {
                0 => tens.to_owned(),
                r => format!("{tens}-{}", word(&ONES, r)),
            }
        }
        _ => {
            let (unit, name) = match n {
                100..1_000 => (100, "hundred"),
                1_000..1_000_000 => (1_000, "thousand"),
                1_000_000..1_000_000_000 => (1_000_000, "million"),
                _ => (1_000_000_000, "billion"),
            };
            let head = format!("{} {name}", spell_int(n / unit));
            match n % unit {
                0 => head,
                r => format!("{head} {}", spell_int(r)),
            }
        }
    }
}

/// `NumberFormatter.Style.spellOut` in English.
fn spell_out(x: f64) -> String {
    if !x.is_finite() || x.abs() >= 1e15 {
        return foundation::decimal(x, 0, 3, true);
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let int = x.abs().trunc() as u64;
    let mut s = spell_int(int);
    let text = foundation::decimal(x.abs(), 0, 6, false);
    if let Some((_, frac)) = text.split_once('.') {
        s.push_str(" point");
        for d in frac.chars().filter_map(|c| c.to_digit(10)) {
            s.push(' ');
            s.push_str(word(&ONES, u64::from(d)));
        }
    }
    if x < 0.0 { format!("minus {s}") } else { s }
}

fn ordinal(i: i64) -> String {
    let n = i.unsigned_abs();
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    let sign = if i < 0 { "-" } else { "" };
    format!("{sign}{}{suffix}", foundation::group(&n.to_string()))
}

/// `ByteCountFormatter`: `file` and `decimal` count by 1000, `memory` and `binary` by 1024.
///
/// The format style writes `kB`; the older formatter (a style ending in `KB`) writes `KB`.
pub(crate) fn bytes(n: f64, style: &str) -> String {
    if let Some(style) = style.strip_suffix("KB") {
        return bytes(n, style).replace("kB", "KB");
    }
    let base: f64 = if matches!(style, "memory" | "binary") {
        1024.0
    } else {
        1000.0
    };
    let x = n.abs();
    let sign = if n < 0.0 { "-" } else { "" };
    if x == 0.0 {
        return "Zero kB".to_owned();
    }
    if x < base {
        let unit = if x == 1.0 { "byte" } else { "bytes" };
        return format!("{sign}{} {unit}", foundation::decimal(x, 0, 0, true));
    }
    let units = [("kB", 0), ("MB", 1), ("GB", 2), ("TB", 2), ("PB", 2)];
    let mut v = x / base;
    let mut last = ("kB", 0);
    for (i, unit) in units.into_iter().enumerate() {
        last = unit;
        // 999.6 kB rounds up to 1 MB.
        if v < base - 0.5 || i + 1 == units.len() {
            break;
        }
        v /= base;
    }
    format!(
        "{sign}{} {}",
        foundation::decimal(v, 0, last.1, true),
        last.0
    )
}

/// `1 hr, 35 min`, `2 days, 7 hr`, `42 sec`: the two largest units.
fn two_units(t: f64, now: f64) -> String {
    let (from, to) = if t < now { (t, now) } else { (now, t) };
    let mut parts = Vec::new();
    let mut at = from;
    let mut left = (to - from).round();
    for (unit, short) in [("year", "yr"), ("month", "mo")] {
        let n = foundation::difference(from, to, unit).unsigned_abs();
        if n > 0 && parts.is_empty() {
            parts.push(format!("{n} {short}"));
            #[allow(clippy::cast_precision_loss)]
            let days = n as f64 * if unit == "year" { 365.2425 } else { 30.436_875 };
            at += days * 86_400.0;
            left = (to - at).max(0.0);
        }
    }
    let units = [
        (604_800.0, "wk"),
        (86_400.0, "day"),
        (3600.0, "hr"),
        (60.0, "min"),
        (1.0, "sec"),
    ];
    for (size, name) in units {
        let n = (left / size).floor();
        // Only the unit right below the first one is written.
        if parts.len() == 1 || n > 0.0 {
            if n > 0.0 {
                let s = if name == "day" && n > 1.0 { "s" } else { "" };
                parts.push(format!("{n} {name}{s}"));
            }
            left -= n * size;
            if parts.len() > 1 || n <= 0.0 {
                break;
            }
        }
    }
    if parts.is_empty() {
        return "0 sec".to_owned();
    }
    parts.join(", ")
}

/// `1:35:00`, `0:42`.
pub(crate) fn clock(secs: f64) -> String {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let s = secs.max(0.0).floor() as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// `RelativeDateTimeFormatter`: `t` seen from `now`, in English.
pub(crate) fn relative(t: f64, now: f64, named: bool, style: &str) -> String {
    let delta = t - now;
    let past = delta < 0.0;
    let secs = delta.abs().round();
    let diff = |unit: &str| foundation::difference(now, t, unit).unsigned_abs();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let by = |unit: f64| (secs / unit).floor() as u64;
    let (n, unit) = match () {
        () if diff("year") > 0 => (diff("year"), "year"),
        () if diff("month") > 0 => (diff("month"), "month"),
        () if secs >= 604_800.0 => (by(604_800.0), "week"),
        () if secs >= 86_400.0 => (by(86_400.0), "day"),
        () if secs >= 3600.0 => (by(3600.0), "hour"),
        () if secs >= 60.0 => (by(60.0), "minute"),
        () => (by(1.0), "second"),
    };
    if named {
        let name = match (unit, n, past) {
            ("second", 0, _) => Some("now"),
            ("day", 1, true) => Some("yesterday"),
            ("day", 1, false) => Some("tomorrow"),
            ("week", 1, true) => Some("last week"),
            ("week", 1, false) => Some("next week"),
            ("month", 1, true) => Some("last month"),
            ("month", 1, false) => Some("next month"),
            ("year", 1, true) => Some("last year"),
            ("year", 1, false) => Some("next year"),
            _ => None,
        };
        if let Some(name) = name {
            return name.to_owned();
        }
    }
    let count = if style == "spellOut" {
        spell_int(n)
    } else {
        foundation::group(&n.to_string())
    };
    let short = matches!(style, "abbreviated" | "short" | "narrow");
    let unit = match (unit, short) {
        ("year", true) => "yr.",
        ("month", true) => "mo.",
        ("week", true) => "wk.",
        ("day", true) if n == 1 => "day",
        ("day", true) => "days",
        ("hour", true) => "hr.",
        ("minute", true) => "min.",
        (_, true) => "sec.",
        (u, false) if n == 1 => u,
        ("year", _) => "years",
        ("month", _) => "months",
        ("week", _) => "weeks",
        ("day", _) => "days",
        ("hour", _) => "hours",
        ("minute", _) => "minutes",
        _ => "seconds",
    };
    if past {
        format!("{count} {unit} ago")
    } else {
        format!("in {count} {unit}")
    }
}

/// `a, b, and c` (`ListFormatter`, `.list(type:)`).
pub(crate) fn list(items: &[String], kind: &str) -> String {
    let word = if kind == "or" { "or" } else { "and" };
    match items {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} {word} {b}"),
        [head @ .., last] => format!("{}, {word} {last}", head.join(", ")),
    }
}

impl Interp {
    /// The format styles that are not about one number or the fields of a date: `.relative`,
    /// `.list`, `.byteCount`; `None` for another style.
    pub(crate) fn special_style(
        &self,
        v: &Value,
        base: &str,
        args: &[(String, Value)],
        of_text: bool,
    ) -> Option<String> {
        let option = |label: &str| {
            args.iter()
                .find(|(l, _)| l == label)
                .and_then(|(_, v)| match v {
                    Value::Native(n) => Some(n.member.to_string()),
                    _ => None,
                })
        };
        match (base, v) {
            // `Text(_:style:)`: the time left or gone, whichever way.
            ("relative", Value::Date(t)) if of_text => Some(two_units(*t, self.now())),
            ("timer", Value::Date(t)) if of_text => Some(clock((t - self.now()).abs())),
            ("offset", Value::Date(t)) if of_text => {
                let words = relative(*t, self.now(), false, "full");
                let words = words.trim_start_matches("in ").trim_end_matches(" ago");
                // The offset of now from the date: a date to come is `−1 hour`.
                let sign = if *t < self.now() { '+' } else { '\u{2212}' };
                Some(format!("{sign}{words}"))
            }
            ("relative", Value::Date(t)) => {
                let named = option("presentation").as_deref() == Some("named");
                let style = option("unitsStyle").unwrap_or_default();
                Some(relative(*t, self.now(), named, &style))
            }
            ("byteCount", _) => {
                let style = option("style").unwrap_or_default();
                as_f64(v).map(|n| self.config.locale.number(&bytes(n, &style)))
            }
            ("list", Value::Array(l) | Value::Set(l)) => {
                let member = args
                    .iter()
                    .find(|(l, _)| l == "memberStyle")
                    .map(|(_, v)| v);
                let words: Vec<String> = l
                    .iter()
                    .map(|x| match member {
                        Some(style) => self.format_with_style(x, style),
                        None => crate::describe::description(x),
                    })
                    .collect();
                Some(list(&words, &option("type").unwrap_or_default()))
            }
            ("measurement", _) => {
                let (n, symbol) = crate::measure::parts(v)?;
                let text = |label: &str| option(label).unwrap_or_default();
                Some(crate::measure::write(
                    self.config.locale,
                    &n,
                    &symbol,
                    crate::measure::Options {
                        width: &text("width"),
                        as_provided: text("usage") == "asProvided",
                        hides_scale: args
                            .iter()
                            .any(|(l, v)| l == "hidesScaleName" && matches!(v, Value::Bool(true))),
                        digits: args
                            .iter()
                            .find(|(l, _)| l == "numberFormatStyle")
                            .and_then(|(_, v)| fraction_digits(v)),
                    },
                ))
            }
            ("units" | "time", Value::Native(n)) if &*n.ty == "Duration" => {
                let secs = foundation::duration_seconds(v)?;
                let args = args.iter().map(|(k, v)| (Rc::from(k.as_str()), v.clone()));
                let style = Value::native("DurationFormatStyle", base, None, args.collect());
                Some(self.format_duration(secs, Some(&style)))
            }
            _ => None,
        }
    }

    /// `Duration.formatted(…)`: `1:02:03` (`.time(pattern:)`) or `1 hr, 2 min` (`.units(…)`).
    pub(crate) fn format_duration(&self, secs: f64, style: Option<&Value>) -> String {
        let total = secs.abs().round();
        #[allow(clippy::cast_possible_truncation)]
        let total_i = if total.is_finite() { total as i64 } else { 0 };
        let (h, m, s) = (total_i / 3600, total_i / 60 % 60, total_i % 60);
        let sign = if secs < 0.0 && total_i > 0 { "-" } else { "" };
        let native = match style {
            Some(Value::Native(n)) => Some(Rc::clone(n)),
            _ => None,
        };
        let text = match native.as_ref().map(|n| &*n.member) {
            Some("units") => native
                .as_ref()
                .map_or_else(String::new, |n| duration_units(secs.abs(), n)),
            Some("time") => {
                let pattern = match native.as_ref().and_then(|n| n.args.first()) {
                    Some((_, Value::Native(p))) => Some(Rc::clone(p)),
                    _ => None,
                };
                // `padMinuteToLength: 2`: "02:05".
                let pad = pattern
                    .as_ref()
                    .and_then(|p| {
                        p.arg("padMinuteToLength")
                            .or_else(|| p.arg("padHourToLength"))
                    })
                    .and_then(as_f64)
                    .unwrap_or(1.0)
                    .clamp(1.0, 9.0);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let pad = pad as usize;
                match pattern.as_ref().map_or("", |p| &*p.member) {
                    "minuteSecond" => format!("{:0pad$}:{s:02}", h * 60 + m),
                    "hourMinute" => {
                        // Rounded to the minute.
                        let minutes = (total_i + 30) / 60;
                        format!("{:0pad$}:{:02}", minutes / 60, minutes % 60)
                    }
                    _ => format!("{h:0pad$}:{m:02}:{s:02}"),
                }
            }
            _ => format!("{h}:{m:02}:{s:02}"),
        };
        self.config.locale.digits(&format!("{sign}{text}"))
    }
}

/// `.units(allowed:width:maximumUnitCount:zeroValueUnits:fractionalPart:)` in English.
fn duration_units(secs: f64, style: &crate::value::NativeValue) -> String {
    const UNITS: [(&str, f64, &str, &str, &str); 8] = [
        ("weeks", 604_800.0, "week", "wk", "w"),
        ("days", 86400.0, "day", "day", "d"),
        ("hours", 3600.0, "hour", "hr", "h"),
        ("minutes", 60.0, "minute", "min", "m"),
        ("seconds", 1.0, "second", "sec", "s"),
        ("milliseconds", 1e-3, "millisecond", "ms", "ms"),
        ("microseconds", 1e-6, "microsecond", "μs", "μs"),
        ("nanoseconds", 1e-9, "nanosecond", "ns", "ns"),
    ];
    let member = |v: &Value| match v {
        Value::Native(n) => n.member.to_string(),
        _ => String::new(),
    };
    let named = |label: &str| style.arg(label).map(member).unwrap_or_default();
    let count = |v: Option<&Value>| match v {
        Some(Value::Int(n)) => usize::try_from(*n).ok(),
        _ => None,
    };
    let allowed: Vec<String> = match style.arg("allowed") {
        Some(Value::Set(l) | Value::Array(l)) if !l.is_empty() => l.iter().map(member).collect(),
        _ => ["hours", "minutes", "seconds"].map(str::to_owned).to_vec(),
    };
    let mut units: Vec<_> = UNITS
        .iter()
        .filter(|u| allowed.iter().any(|a| a == u.0))
        .collect();
    if units.is_empty() {
        units = UNITS.iter().skip(2).take(3).collect();
    }
    // The first non-zero unit starts the count of `maximumUnitCount`.
    let first = units
        .iter()
        .position(|u| secs >= u.1)
        .unwrap_or(units.len() - 1);
    if let Some(max) = count(style.arg("maximumUnitCount")).filter(|m| *m > 0) {
        units.truncate((first + max).min(units.len()));
    }
    let digits = match style.arg("fractionalPart") {
        Some(Value::Native(n)) if &*n.member == "show" => count(n.arg("length")).unwrap_or(0),
        _ => 0,
    }
    .min(9);
    let show_zeros = named("zeroValueUnits") == "show";
    let width = named("width");
    // The whole duration in the smallest unit, rounded as it is written.
    let last = units.last().map_or(1.0, |u| u.1);
    let scale = 10f64.powi(i32::try_from(digits).unwrap_or(0));
    let mut rest = (secs / last * scale).round_ties_even();
    let mut parts = Vec::new();
    for (i, u) in units.iter().enumerate() {
        let step = (u.1 / last * scale).round().max(1.0);
        let is_last = i + 1 == units.len();
        let n = if is_last {
            rest / scale
        } else {
            (rest / step).floor()
        };
        if !is_last {
            rest -= n * step;
        }
        if n == 0.0 && !show_zeros && !(is_last && parts.is_empty()) {
            continue;
        }
        let number = format!("{n:.*}", if is_last { digits } else { 0 });
        let one = number == "1";
        parts.push(match width.as_str() {
            "wide" => format!("{number} {}{}", u.2, if one { "" } else { "s" }),
            "narrow" => format!("{number}{}", u.4),
            _ if matches!(u.3, "wk" | "day") && !one => format!("{number} {}s", u.3),
            _ => format!("{number} {}", u.3),
        });
    }
    parts.join(match width.as_str() {
        "narrow" | "condensedAbbreviated" => " ",
        _ => ", ",
    })
}

/// A value the number parser may return for a `Double` (tests).
#[cfg(test)]
fn double(v: Option<Value>) -> Option<f64> {
    v.as_ref().and_then(as_f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: f64 = 1_749_462_060.0;

    #[test]
    fn relative_dates() {
        let f = |d: f64| relative(NOW + d, NOW, false, "full");
        assert_eq!(f(7200.0), "in 2 hours");
        assert_eq!(f(-3600.0), "1 hour ago");
        assert_eq!(f(0.0), "in 0 seconds");
        assert_eq!(f(-86_400.0 * 10.0), "1 week ago");
        assert_eq!(f(-86_400.0 * 400.0), "1 year ago");
        assert_eq!(relative(NOW - 86_400.0, NOW, true, ""), "yesterday");
        assert_eq!(relative(NOW - 300.0, NOW, true, "short"), "5 min. ago");
        assert_eq!(relative(NOW, NOW, true, ""), "now");
    }

    #[test]
    fn numbers_in_words_and_bytes() {
        assert_eq!(spell_out(342.0), "three hundred forty-two");
        assert_eq!(spell_out(-1.5), "minus one point five");
        assert_eq!(ordinal(1), "1st");
        assert_eq!(ordinal(112), "112th");
        assert_eq!(ordinal(1023), "1,023rd");
        assert_eq!(bytes(0.0, "file"), "Zero kB");
        assert_eq!(bytes(1.0, "file"), "1 byte");
        assert_eq!(bytes(1_500_000.0, "file"), "1.5 MB");
        assert_eq!(bytes(1_048_576.0, "memory"), "1 MB");
        assert_eq!(bytes(999_900.0, "file"), "1 MB");
    }

    #[test]
    fn decimals_are_exact() {
        let d = |m, s| Value::decimal(Dec::new(m, s).unwrap_or(Dec::ZERO));
        assert_eq!(
            number(&d(123_456_789, 2), false, 2, 2, true),
            "1,234,567.89"
        );
        assert_eq!(number(&d(-5, 1), false, 2, 2, true), "-0.50");
        assert_eq!(number(&d(125, 3), true, 0, 1, true), "12.5");
        assert_eq!(with_int_digits("7", 2), "07");
    }

    #[test]
    fn numbers_are_parsed_in_the_locale() {
        let fr = crate::locale::by_id("fr_FR").unwrap_or(&crate::locale::EN_US);
        assert_eq!(
            double(parse_number(&crate::locale::EN_US, "1,234.5")),
            Some(1234.5)
        );
        assert_eq!(double(parse_number(fr, "1 234,5")), Some(1234.5));
        assert_eq!(
            double(parse_number(&crate::locale::EN_US, "$12")),
            Some(12.0)
        );
        assert!(parse_number(&crate::locale::EN_US, "abc").is_none());
    }

    #[test]
    fn lists() {
        let l = |s: &[&str], k| list(&s.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>(), k);
        assert_eq!(l(&["a", "b", "c"], "and"), "a, b, and c");
        assert_eq!(l(&["a", "b"], "or"), "a or b");
    }
}
