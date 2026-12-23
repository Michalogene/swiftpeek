//! Date patterns (`yyyy-MM-dd HH:mm`, Unicode TR 35) written and read, and ISO 8601. Dates are
//! UTC, Gregorian; names and digits come from the [`Locale`].

use crate::foundation::{Parts, days_from_civil, days_in_month, parts};
use crate::locale::Locale;
use crate::ops::to_f64;

/// A piece of a pattern: a field with its repeat count, or text.
enum Piece {
    Field(char, usize),
    Text(String),
}

fn pieces(pattern: &str) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut text = String::new();
    let mut it = pattern.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\'' {
            if it.peek() == Some(&'\'') {
                it.next();
                text.push('\'');
                continue;
            }
            while let Some(q) = it.next() {
                if q == '\'' {
                    if it.peek() != Some(&'\'') {
                        break;
                    }
                    it.next();
                }
                text.push(q);
            }
        } else if c.is_ascii_alphabetic() {
            if !text.is_empty() {
                out.push(Piece::Text(std::mem::take(&mut text)));
            }
            let mut n = 1;
            while it.peek() == Some(&c) {
                it.next();
                n += 1;
            }
            out.push(Piece::Field(c, n));
        } else {
            text.push(c);
        }
    }
    if !text.is_empty() {
        out.push(Piece::Text(text));
    }
    out
}

fn name<'a>(list: &[&'a str], one_based: i64) -> &'a str {
    usize::try_from(one_based - 1)
        .ok()
        .and_then(|i| list.get(i).copied())
        .unwrap_or("")
}

fn first_char(s: &str) -> String {
    s.chars().take(1).collect()
}

fn hour12(h: i64) -> i64 {
    match h % 12 {
        0 => 12,
        h => h,
    }
}

/// `t` written with a date pattern.
pub(crate) fn format_pattern(locale: &Locale, t: f64, pattern: &str) -> String {
    let p = parts(t);
    let mut out = String::new();
    for piece in pieces(pattern) {
        match piece {
            Piece::Text(s) => out.push_str(&s),
            Piece::Field(c, n) => out.push_str(&write_field(locale, t, &p, c, n)),
        }
    }
    out
}

fn write_field(locale: &Locale, t: f64, p: &Parts, c: char, n: usize) -> String {
    let num = |v: i64| locale.digits(&format!("{v:0n$}"));
    let months = |short| name(locale.month_names(short), p.month).to_owned();
    let weekdays = |short| name(locale.weekday_names(short), p.weekday).to_owned();
    match c {
        'y' | 'u' | 'Y' if n == 2 => locale.digits(&format!("{:02}", p.year.rem_euclid(100))),
        'y' | 'u' | 'Y' => num(p.year),
        'M' | 'L' => match n {
            1 | 2 => num(p.month),
            3 => months(true),
            4 => months(false),
            _ => first_char(&months(false)),
        },
        'Q' | 'q' => match n {
            1 | 2 => num((p.month - 1) / 3 + 1),
            3 => format!("Q{}", (p.month - 1) / 3 + 1),
            _ => format!(
                "{} quarter",
                name(&["1st", "2nd", "3rd", "4th"], (p.month - 1) / 3 + 1)
            ),
        },
        'd' => num(p.day),
        'D' => num(day_of_year(p)),
        'w' => num((day_of_year(p) + 6) / 7),
        'E' | 'e' | 'c' => match (c, n) {
            ('e' | 'c', 1 | 2) => num(p.weekday),
            (_, 4) => weekdays(false),
            (_, 5) => first_char(&weekdays(false)),
            (_, 6) => weekdays(false).chars().take(2).collect(),
            _ => weekdays(true),
        },
        'a' | 'b' | 'B' => {
            let (am, pm) = locale.am_pm();
            if p.hour < 12 { am } else { pm }.to_owned()
        }
        'h' => num(hour12(p.hour)),
        'H' => num(p.hour),
        'K' => num(p.hour % 12),
        'k' => num(if p.hour == 0 { 24 } else { p.hour }),
        'm' => num(p.minute),
        's' => num(p.second),
        'S' => {
            let digits = format!("{:.6}", t - t.floor());
            let digits: String = digits
                .chars()
                .skip(2)
                .chain(std::iter::repeat('0'))
                .take(n.min(20))
                .collect();
            locale.digits(&digits)
        }
        'Z' if n == 5 => "Z".to_owned(),
        'Z' if n == 4 => "GMT".to_owned(),
        'Z' => "+0000".to_owned(),
        'X' => "Z".to_owned(),
        'x' if n == 1 => "+00".to_owned(),
        'x' if n == 3 || n == 5 => "+00:00".to_owned(),
        'x' => "+0000".to_owned(),
        'z' | 'v' | 'V' | 'O' => if n >= 4 { "Greenwich Mean Time" } else { "GMT" }.to_owned(),
        'G' => if n == 4 { "Anno Domini" } else { "AD" }.to_owned(),
        _ => String::new(),
    }
}

fn day_of_year(p: &Parts) -> i64 {
    days_from_civil(p.year, p.month, p.day) - days_from_civil(p.year, 1, 1) + 1
}

/// What a text to read has given so far.
struct Reader<'a> {
    rest: &'a str,
}

impl Reader<'_> {
    /// Reads an integer of at most `max` digits.
    fn int(&mut self, max: usize) -> Option<i64> {
        let len = self
            .rest
            .chars()
            .take(max)
            .take_while(char::is_ascii_digit)
            .count();
        let v = self.rest.get(..len)?.parse().ok()?;
        self.rest = self.rest.get(len..)?;
        Some(v)
    }

    fn eat(&mut self, s: &str) -> bool {
        match self.rest.strip_prefix(s) {
            Some(r) => {
                self.rest = r;
                true
            }
            None => false,
        }
    }

    /// Reads one of `names` (any case), the longest first: its one-based place.
    fn name(&mut self, names: &[&str]) -> Option<i64> {
        let mut best: Option<(usize, usize)> = None;
        for (i, n) in names.iter().enumerate() {
            let head = self.rest.get(..n.len());
            if head.is_some_and(|h| h.to_lowercase() == n.to_lowercase())
                && best.is_none_or(|(_, len)| n.len() > len)
            {
                best = Some((i, n.len()));
            }
        }
        let (i, len) = best?;
        self.rest = self.rest.get(len..)?;
        i64::try_from(i + 1).ok()
    }

    /// `Z`, `GMT`, `+02:00`, `+0200`, `+02`: seconds from UTC.
    fn offset(&mut self) -> Option<i64> {
        for zero in ["Z", "GMT", "UTC"] {
            if self.eat(zero) {
                return Some(0);
            }
        }
        let sign = if self.eat("+") {
            1
        } else if self.eat("-") {
            -1
        } else {
            return None;
        };
        let h = self.int(2)?;
        let m = if self.eat(":") || self.rest.starts_with(|c: char| c.is_ascii_digit()) {
            self.int(2)?
        } else {
            0
        };
        Some(sign * (h * 3600 + m * 60))
    }
}

/// The fields of a date being read, with Foundation's defaults (January 1, 2000, midnight).
struct Fields {
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    fraction: f64,
    pm: Option<bool>,
    offset: i64,
}

impl Fields {
    fn new() -> Self {
        Self {
            year: 2000,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0,
            fraction: 0.0,
            pm: None,
            offset: 0,
        }
    }

    fn date(&self) -> Option<f64> {
        let hour = match self.pm {
            Some(pm) if self.hour <= 12 => self.hour % 12 + if pm { 12 } else { 0 },
            _ => self.hour,
        };
        let valid = (1..=12).contains(&self.month)
            && (1..=days_in_month(self.year, self.month)).contains(&self.day)
            && (0..=24).contains(&hour)
            && (0..60).contains(&self.minute)
            && (0..=60).contains(&self.second)
            && (-9999..=99_999).contains(&self.year);
        if !valid {
            return None;
        }
        let days = days_from_civil(self.year, self.month, self.day);
        let secs = days * 86_400 + hour * 3600 + self.minute * 60 + self.second - self.offset;
        Some(to_f64(secs) + self.fraction)
    }
}

/// Reads `text` with a date pattern; `None` if it does not match.
pub(crate) fn parse_pattern(locale: &Locale, text: &str, pattern: &str) -> Option<f64> {
    let mut r = Reader { rest: text };
    let mut f = Fields::new();
    let all = pieces(pattern);
    for (i, piece) in all.iter().enumerate() {
        // `yyyyMMdd`: adjacent numeric fields take exactly their width.
        let adjacent = matches!(all.get(i + 1), Some(Piece::Field(..)));
        match piece {
            Piece::Text(s) => {
                if s.trim().is_empty() {
                    r.rest = r.rest.trim_start();
                } else if !r.eat(s) {
                    // Any space matches any space (`9:41 AM` with a narrow one).
                    r.rest = r.rest.trim_start();
                    if !r.eat(s.trim()) {
                        return None;
                    }
                    r.rest = r.rest.trim_start();
                }
            }
            Piece::Field(c, n) => {
                let width = if adjacent { *n } else { 20 };
                read_field(locale, &mut r, &mut f, *c, *n, width)?;
            }
        }
    }
    if !r.rest.trim().is_empty() {
        return None;
    }
    f.date()
}

fn read_field(
    locale: &Locale,
    r: &mut Reader<'_>,
    f: &mut Fields,
    c: char,
    n: usize,
    width: usize,
) -> Option<()> {
    match c {
        'y' | 'u' | 'Y' => {
            let before = r.rest.len();
            let y = r.int(width.max(n))?;
            // `yy`: the hundred years around 2000.
            let short = n == 2 && before - r.rest.len() <= 2;
            f.year = match y {
                y if short && y < 50 => 2000 + y,
                y if short => 1900 + y,
                y => y,
            };
        }
        'M' | 'L' if n <= 2 => f.month = r.int(width.min(2))?,
        'M' | 'L' => {
            f.month = r
                .name(locale.month_names(false))
                .or_else(|| r.name(locale.month_names(true)))?;
        }
        'd' => f.day = r.int(width.min(2))?,
        'H' | 'k' => f.hour = r.int(width.min(2))?,
        'h' | 'K' => {
            f.hour = r.int(width.min(2))?;
            if f.hour > 12 {
                return None;
            }
            f.pm = f.pm.or(Some(false));
        }
        'm' => f.minute = r.int(width.min(2))?,
        's' => f.second = r.int(width.min(2))?,
        'S' => {
            let before = r.rest;
            let v = r.int(width.min(9))?;
            let digits = i32::try_from(before.len() - r.rest.len()).ok()?;
            f.fraction = to_f64(v) / 10f64.powi(digits);
        }
        'a' | 'b' | 'B' => {
            r.rest = r.rest.trim_start();
            let (am, pm) = locale.am_pm();
            f.pm = Some(r.name(&[am, pm, "AM", "PM"])? % 2 == 0);
        }
        'E' | 'e' | 'c' => {
            r.name(locale.weekday_names(false))
                .or_else(|| r.name(locale.weekday_names(true)))?;
        }
        'Z' | 'X' | 'x' | 'z' | 'v' | 'V' | 'O' => f.offset = r.offset()?,
        'G' => {
            r.name(&["AD", "BC"])?;
        }
        _ => {}
    }
    Some(())
}

/// Reads an ISO 8601 date and time (`2025-06-09T09:41:00Z`), or a date alone when
/// `lenient`; fractions of a second are read when they are there.
pub(crate) fn parse_iso8601(text: &str, lenient: bool) -> Option<f64> {
    let mut r = Reader { rest: text };
    let mut f = Fields::new();
    f.year = r.int(4)?;
    r.eat("-");
    f.month = r.int(2)?;
    r.eat("-");
    f.day = r.int(2)?;
    if r.rest.is_empty() && lenient {
        return f.date();
    }
    if !r.eat("T") && !r.eat(" ") {
        return None;
    }
    f.hour = r.int(2)?;
    r.eat(":");
    f.minute = r.int(2)?;
    r.eat(":");
    f.second = r.int(2)?;
    if r.eat(".") {
        read_field(&crate::locale::EN_US, &mut r, &mut f, 'S', 1, 9)?;
    }
    if !(r.rest.is_empty() && lenient) {
        f.offset = r.offset()?;
    }
    r.rest.is_empty().then(|| f.date()).flatten()
}

/// `setLocalizedDateFormatFromTemplate("MMMd")`: the fields of the template in the order of
/// the locale.
pub(crate) fn from_template(locale: &Locale, template: &str) -> String {
    let fields: Vec<(char, usize)> = pieces(template)
        .into_iter()
        .filter_map(|p| match p {
            Piece::Field(c, n) => Some((c, n)),
            Piece::Text(_) => None,
        })
        .collect();
    let get = |cs: &str| {
        fields
            .iter()
            .find(|(c, _)| cs.contains(*c))
            .map(|(c, n)| String::from(*c).repeat(*n))
    };
    let (year, month, day) = (get("yuY"), get("ML"), get("d"));
    let numeric = month.as_deref().is_none_or(|m| m.len() <= 2);
    let day_first = locale.day_first();
    let date: Vec<String> = match (numeric, day_first) {
        (true, false) => [month, day, year].into_iter().flatten().collect(),
        (true, true) | (false, true) => [day, month, year].into_iter().flatten().collect(),
        (false, false) => {
            let md: Vec<String> = [month, day].into_iter().flatten().collect();
            let md = md.join(" ");
            let comma = md.contains('d') && year.is_some();
            vec![match year {
                Some(y) if comma => format!("{md}, {y}"),
                Some(y) => format!("{md} {y}"),
                None => md,
            }]
        }
    };
    let mut out = date.join(if numeric { "/" } else { " " });
    if let Some(w) = get("Eec") {
        out = match out.is_empty() {
            true => w,
            false if day_first && !numeric => format!("{w} {out}"),
            false => format!("{w}, {out}"),
        };
    }
    let h24 = locale.is_24_hour();
    let hour = fields
        .iter()
        .find(|(c, _)| "hHjkK".contains(*c))
        .map(|(c, n)| match c {
            'j' if h24 => "HH".to_owned(),
            'j' => "h".repeat(*n),
            c => String::from(*c).repeat(*n),
        });
    let twelve = hour.as_deref().is_some_and(|h| h.starts_with(['h', 'K']));
    let two = |s: String| if s.len() < 2 { s.repeat(2) } else { s };
    let time: Vec<String> = [hour, get("m").map(two), get("s").map(two)]
        .into_iter()
        .flatten()
        .collect();
    let mut time = time.join(":");
    if twelve {
        time.push_str("\u{202f}a");
    }
    match (out.is_empty(), time.is_empty()) {
        (false, false) => format!("{out}, {time}"),
        (false, true) => out,
        _ => time,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locale::{EN_US, by_id};

    const NOW: f64 = 1_749_462_060.0;

    #[test]
    fn patterns() {
        for (pattern, want) in [
            ("yyyy-MM-dd HH:mm:ss", "2025-06-09 09:41:00"),
            ("EEEE, MMM d", "Monday, Jun 9"),
            ("EEE d MMMM yy", "Mon 9 June 25"),
            ("h:mm a", "9:41 AM"),
            ("yyyy-MM-dd'T'HH:mm:ssZ", "2025-06-09T09:41:00+0000"),
            ("HH 'o''clock'", "09 o'clock"),
            ("MMMMM/EEEEE/D/Q", "J/M/160/2"),
            ("ss.SSS", "00.000"),
        ] {
            assert_eq!(format_pattern(&EN_US, NOW, pattern), want, "{pattern}");
        }
        let fr = by_id("fr_FR").unwrap_or(&EN_US);
        assert_eq!(format_pattern(fr, NOW, "EEEE d MMMM"), "lundi 9 juin");
    }

    #[test]
    fn reading() {
        for (pattern, text, want) in [
            (
                "yyyy-MM-dd",
                "2025-06-09",
                Some("2025-06-09 00:00:00 +0000"),
            ),
            ("yyyyMMdd", "20250609", Some("2025-06-09 00:00:00 +0000")),
            (
                "MMM d, yyyy h:mm a",
                "Jun 9, 2025 5:07 PM",
                Some("2025-06-09 17:07:00 +0000"),
            ),
            ("dd/MM/yy", "01/02/98", Some("1998-02-01 00:00:00 +0000")),
            ("HH:mm", "07:30", Some("2000-01-01 07:30:00 +0000")),
            (
                "yyyy-MM-dd'T'HH:mm:ssZZZZZ",
                "2025-06-09T09:41:00+02:00",
                Some("2025-06-09 07:41:00 +0000"),
            ),
            ("yyyy-MM-dd", "2025-13-09", None),
            ("yyyy-MM-dd", "2025-02-30", None),
            ("yyyy-MM-dd", "June 9", None),
            ("yyyy", "2025 x", None),
        ] {
            let got = parse_pattern(&EN_US, text, pattern).map(crate::foundation::iso_date);
            assert_eq!(got.as_deref(), want, "{pattern} {text}");
        }
    }

    #[test]
    fn iso() {
        assert_eq!(parse_iso8601("2025-06-09T09:41:00Z", false), Some(NOW));
        assert_eq!(
            parse_iso8601("2025-06-09T09:41:00.500Z", false),
            Some(NOW + 0.5)
        );
        assert_eq!(parse_iso8601("2025-06-09T11:41:00+02:00", false), Some(NOW));
        assert_eq!(parse_iso8601("2025-06-09", false), None);
        assert!(parse_iso8601("2025-06-09", true).is_some());
        assert_eq!(parse_iso8601("yesterday", true), None);
        assert_eq!(parse_iso8601("é", true), None);
    }

    #[test]
    fn templates() {
        for (template, want) in [
            ("MMMd", "MMM d"),
            ("yMMMMd", "MMMM d, y"),
            ("EEEEMMMd", "EEEE, MMM d"),
            ("Md", "M/d"),
            ("jmm", "h:mm\u{202f}a"),
            ("yMMM", "MMM y"),
            ("MMMdjm", "MMM d, h:mm\u{202f}a"),
        ] {
            assert_eq!(from_template(&EN_US, template), want, "{template}");
        }
        let fr = by_id("fr_FR").unwrap_or(&EN_US);
        assert_eq!(from_template(fr, "EEEEMMMMdjm"), "EEEE d MMMM, HH:mm");
    }
}

/// The starts of every `count` calendar `unit`s between the dates `lo` and `hi` (seconds since
/// 1970, UTC), at most `max`: the marks of an axis of dates. Hours, months and years fall on
/// multiples (`0, 6, 12, 18` h; January, April…), days and weeks go from the first one.
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub fn calendar_steps(lo: f64, hi: f64, unit: &str, count: i64, max: usize) -> Vec<f64> {
    let mut out = Vec::new();
    // Dates of the years 0 to 4000: the calendar arithmetic below cannot overflow.
    if !(lo >= -62_200_000_000.0 && hi <= 64_100_000_000.0 && lo <= hi) {
        return out;
    }
    let count = count.clamp(1, 10_000);
    let months = match unit {
        "month" => Some(count),
        "quarter" => Some(3 * count),
        "year" => Some(12 * count),
        _ => None,
    };
    if let Some(step) = months {
        let p = parts(lo);
        let mut m = (p.year * 12 + p.month - 1).div_euclid(step) * step;
        while out.len() < max {
            let day = days_from_civil(m.div_euclid(12), m.rem_euclid(12) + 1, 1);
            let t = day as f64 * 86_400.0;
            if t > hi {
                break;
            }
            if t >= lo {
                out.push(t);
            }
            m += step;
        }
        return out;
    }
    let (one, multiples) = match unit {
        "second" => (1.0, true),
        "minute" => (60.0, true),
        "hour" => (3600.0, true),
        "weekOfYear" | "weekOfMonth" | "yearForWeekOfYear" => (7.0 * 86_400.0, false),
        _ => (86_400.0, false),
    };
    let step = one * count as f64;
    // 1970-01-01 is a Thursday: weeks start on the Sunday before.
    let origin = if one > 86_400.0 { -4.0 * 86_400.0 } else { 0.0 };
    let grain = if multiples { step } else { one };
    let first = ((lo - origin) / grain).ceil() * grain + origin;
    let mut i = 0.0;
    while out.len() < max && first + i * step <= hi {
        out.push(first + i * step);
        i += 1.0;
    }
    out
}

#[cfg(test)]
mod step_tests {
    use super::calendar_steps;

    const DAY: f64 = 86_400.0;
    /// 2025-06-15 00:00 UTC, a Sunday.
    const JUNE_15: f64 = 1_749_945_600.0;

    #[test]
    fn marks_fall_on_the_calendar() {
        let days = |v: Vec<f64>| -> Vec<f64> { v.iter().map(|t| (t - JUNE_15) / DAY).collect() };
        let six = JUNE_15 + 6.0 * DAY;
        assert_eq!(
            days(calendar_steps(JUNE_15, six, "day", 2, 50)),
            [0.0, 2.0, 4.0, 6.0]
        );
        let later = calendar_steps(JUNE_15 + 3600.0, six, "day", 2, 50);
        assert_eq!(days(later), [1.0, 3.0, 5.0]);
        let hours = calendar_steps(JUNE_15 + 7.0 * 3600.0, JUNE_15 + DAY, "hour", 6, 50);
        assert_eq!(days(hours), [0.5, 0.75, 1.0]);
        let weeks = calendar_steps(JUNE_15 + DAY, JUNE_15 + 20.0 * DAY, "weekOfYear", 1, 50);
        assert_eq!(days(weeks), [7.0, 14.0]);
        // July and October 1st.
        let quarters = calendar_steps(JUNE_15, JUNE_15 + 120.0 * DAY, "month", 3, 50);
        assert_eq!(days(quarters), [16.0, 108.0]);
        assert_eq!(calendar_steps(0.0, 1e9, "second", 1, 50).len(), 50);
        assert!(calendar_steps(f64::NAN, 1.0, "day", 1, 50).is_empty());
        assert!(calendar_steps(0.0, 1e300, "year", 1, 50).is_empty());
    }
}
