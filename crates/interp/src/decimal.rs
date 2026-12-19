//! `Decimal`: base-10 numbers, so that `0.1 + 0.2 == 0.3` (ADR-0030).
//!
//! A value is `mantissa × 10^-scale`, normalized (no trailing zero in the mantissa, so equal
//! numbers are equal structures). Foundation keeps 38 significant digits; so does this one.
//! Every operation is total: results that do not fit are rounded to 38 digits, and what cannot
//! be represented at all (overflow, division by zero) is `None`, Foundation's `Decimal.nan`.

use std::cmp::Ordering;

/// Most significant digits of a mantissa.
const MAX_DIGITS: u32 = 38;
/// Largest scale (digits after the point).
const MAX_SCALE: i32 = 128;

/// A decimal number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Dec {
    mantissa: i128,
    scale: i32,
}

/// `10^n`, if it fits.
fn pow10(n: u32) -> Option<i128> {
    10i128.checked_pow(n)
}

/// Digits of `m`.
fn digits(m: i128) -> u32 {
    m.unsigned_abs().checked_ilog10().map_or(1, |d| d + 1)
}

/// `n / d` rounded half away from zero (`NSDecimalNumber`'s plain rounding).
fn div_round(n: i128, d: i128) -> i128 {
    let (q, r) = (n / d, n % d);
    if r.unsigned_abs() >= d.unsigned_abs().div_ceil(2) && r != 0 {
        q + if (n < 0) == (d < 0) { 1 } else { -1 }
    } else {
        q
    }
}

/// How [`Dec::round`] treats the dropped digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rounding {
    /// Half away from zero (`.plain`).
    Plain,
    /// Half to even (`.bankers`).
    Bankers,
    /// Towards positive infinity (`.up`).
    Up,
    /// Towards negative infinity (`.down`).
    Down,
}

impl Dec {
    /// Zero.
    pub const ZERO: Self = Self {
        mantissa: 0,
        scale: 0,
    };

    /// `mantissa × 10^-scale`, normalized; `None` when it is out of range.
    pub fn new(mantissa: i128, scale: i32) -> Option<Self> {
        let (mut m, mut s) = (mantissa, scale);
        if m == 0 {
            return Some(Self::ZERO);
        }
        while digits(m) > MAX_DIGITS || s > MAX_SCALE {
            m = div_round(m, 10);
            s = s.checked_sub(1)?;
            if m == 0 {
                return Some(Self::ZERO);
            }
        }
        while m % 10 == 0 {
            m /= 10;
            s = s.checked_sub(1)?;
        }
        (s >= -MAX_SCALE).then_some(Self {
            mantissa: m,
            scale: s,
        })
    }

    /// An integer.
    pub fn from_int(i: i64) -> Self {
        Self::new(i128::from(i), 0).unwrap_or(Self::ZERO)
    }

    /// The decimal a person reads in the shortest text of `d` (`0.1` is one tenth).
    pub fn from_f64(d: f64) -> Option<Self> {
        d.is_finite().then(|| format!("{d:e}"))?.parse().ok()
    }

    /// The nearest `Double`.
    pub fn to_f64(self) -> f64 {
        format!("{}e{}", self.mantissa, -self.scale)
            .parse()
            .unwrap_or(f64::NAN)
    }

    /// The integer part, if it fits an `Int`.
    pub fn to_int(self) -> Option<i64> {
        let t = match u32::try_from(self.scale) {
            Ok(s) => pow10(s).map_or(0, |p| self.mantissa / p),
            Err(_) => self
                .mantissa
                .checked_mul(pow10(self.scale.unsigned_abs())?)?,
        };
        i64::try_from(t).ok()
    }

    /// `true` if it is a whole number.
    pub fn is_integer(self) -> bool {
        self.scale <= 0
    }

    /// `true` below zero.
    pub fn is_zero(self) -> bool {
        self.mantissa == 0
    }

    /// `true` below zero.
    pub fn is_negative(self) -> bool {
        self.mantissa < 0
    }

    /// `-self`.
    pub fn negated(self) -> Self {
        Self {
            mantissa: -self.mantissa,
            scale: self.scale,
        }
    }

    /// Both mantissas at the same scale, dropping digits of the smaller one if they do not fit.
    fn align(self, other: Self) -> (i128, i128, i32) {
        let (a, b) = (self, other);
        if a.scale < b.scale {
            let (y, x, s) = b.align(a);
            return (x, y, s);
        }
        // `a` has more decimals: widen `b`.
        let diff = a.scale.abs_diff(b.scale);
        if let Some(y) = pow10(diff).and_then(|p| b.mantissa.checked_mul(p)) {
            return (a.mantissa, y, a.scale);
        }
        let room = MAX_DIGITS - digits(b.mantissa).min(MAX_DIGITS);
        let y = b.mantissa * pow10(room).unwrap_or(1);
        let x = pow10(diff - room).map_or(0, |p| div_round(a.mantissa, p));
        (x, y, b.scale + i32::try_from(room).unwrap_or(0))
    }

    /// `self + other`.
    pub fn checked_add(self, other: Self) -> Option<Self> {
        let (a, b, s) = self.align(other);
        match a.checked_add(b) {
            Some(m) => Self::new(m, s),
            None => Self::new(div_round(a, 10) + div_round(b, 10), s - 1),
        }
    }

    /// `self - other`.
    pub fn checked_sub(self, other: Self) -> Option<Self> {
        self.checked_add(other.negated())
    }

    /// `self × other`.
    pub fn checked_mul(self, other: Self) -> Option<Self> {
        let (mut a, mut b) = (self, other);
        loop {
            if let Some(m) = a.mantissa.checked_mul(b.mantissa) {
                return Self::new(m, a.scale.checked_add(b.scale)?);
            }
            // Drop the last digit of the longer factor.
            let long = if digits(a.mantissa) >= digits(b.mantissa) {
                &mut a
            } else {
                &mut b
            };
            long.mantissa = div_round(long.mantissa, 10);
            long.scale -= 1;
        }
    }

    /// `self ÷ other`, to 38 digits; `None` for a zero divisor.
    pub fn checked_div(self, other: Self) -> Option<Self> {
        if other.mantissa == 0 {
            return None;
        }
        let d = other.mantissa;
        let mut q = self.mantissa / d;
        let mut r = self.mantissa % d;
        let mut scale = self.scale - other.scale;
        while r != 0 && digits(q) < MAX_DIGITS && scale < MAX_SCALE {
            match r.checked_mul(10) {
                Some(x) => {
                    q = q * 10 + x / d;
                    r = x % d;
                }
                // A remainder of more than 37 digits: the digits left are below the precision
                // of the operands.
                None => break,
            }
            scale += 1;
        }
        if r != 0 && r.unsigned_abs() >= d.unsigned_abs().div_ceil(2) {
            q += if (self.mantissa < 0) == (d < 0) {
                1
            } else {
                -1
            };
        }
        Self::new(q, scale)
    }

    /// `self^n` for a non-negative exponent.
    pub fn pow(self, n: u32) -> Option<Self> {
        let mut out = Self::from_int(1);
        for _ in 0..n.min(1024) {
            out = out.checked_mul(self)?;
        }
        Some(out)
    }

    /// Rounded to `places` digits after the point (negative: tens, hundreds…).
    pub fn round(self, places: i32, how: Rounding) -> Self {
        let drop = self.scale.saturating_sub(places);
        let Some(drop) = u32::try_from(drop).ok().filter(|d| *d > 0) else {
            return self;
        };
        let Some(p) = pow10(drop) else {
            return Self::ZERO;
        };
        let (q, r) = (self.mantissa / p, self.mantissa % p);
        let m = match how {
            Rounding::Plain => div_round(self.mantissa, p),
            Rounding::Bankers if r.unsigned_abs() * 2 == p.unsigned_abs() => {
                q + if q % 2 == 0 { 0 } else { r.signum() }
            }
            Rounding::Bankers => div_round(self.mantissa, p),
            Rounding::Up => q + i128::from(r > 0),
            Rounding::Down => q - i128::from(r < 0),
        };
        Self::new(m, places).unwrap_or(Self::ZERO)
    }

    /// The absolute value with `min..=max` digits after the point (rounded half to even, like
    /// number formatters), and whether the number is negative.
    pub fn fixed(self, min: usize, max: usize) -> (String, bool) {
        let max = max.min(64);
        let r = self.round(i32::try_from(max).unwrap_or(64), Rounding::Bankers);
        let mut text = r.abs_text();
        let frac = text.split_once('.').map_or(0, |(_, f)| f.len());
        if frac == 0 && min > 0 {
            text.push('.');
        }
        for _ in frac..min.min(max) {
            text.push('0');
        }
        (text, r.mantissa < 0)
    }

    fn abs_text(self) -> String {
        let m = self.mantissa.unsigned_abs().to_string();
        match usize::try_from(self.scale) {
            Err(_) => {
                let zeros = usize::try_from(self.scale.unsigned_abs()).unwrap_or(0);
                format!("{m}{}", "0".repeat(zeros))
            }
            Ok(0) => m,
            Ok(s) => {
                let m = format!("{m:0>width$}", width = s + 1);
                let (int, frac) = m.split_at(m.len() - s);
                format!("{int}.{frac}")
            }
        }
    }
}

impl PartialOrd for Dec {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Dec {
    fn cmp(&self, other: &Self) -> Ordering {
        // Different signs first: aligning could round a tiny number to zero.
        let signs = self.mantissa.signum().cmp(&other.mantissa.signum());
        if signs != Ordering::Equal {
            return signs;
        }
        let (a, b, _) = self.align(*other);
        a.cmp(&b)
    }
}

impl std::fmt::Display for Dec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let sign = if self.mantissa < 0 { "-" } else { "" };
        write!(f, "{sign}{}", self.abs_text())
    }
}

/// The text is not a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotANumber;

impl std::str::FromStr for Dec {
    type Err = NotANumber;

    /// Parses `-12.50`, `1e3`, `1_000`; the whole text must be a number.
    fn from_str(text: &str) -> Result<Self, NotANumber> {
        let (body, exp) = match text.split_once(['e', 'E']) {
            Some((b, e)) => (b, e.parse::<i32>().map_err(|_| NotANumber)?),
            None => (text, 0),
        };
        let (neg, body) = match body.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, body.strip_prefix('+').unwrap_or(body)),
        };
        let (mut m, mut scale, mut seen, mut point) = (0i128, 0i32, false, false);
        for c in body.chars() {
            match c.to_digit(10) {
                Some(d) if c.is_ascii() => {
                    seen = true;
                    if digits(m) >= MAX_DIGITS {
                        // Digits past the precision only move the point.
                        scale -= i32::from(!point);
                    } else {
                        m = m * 10 + i128::from(d);
                        scale += i32::from(point);
                    }
                }
                _ if c == '.' && !point => point = true,
                _ if c == '_' && seen => {}
                _ => return Err(NotANumber),
            }
        }
        if !seen {
            return Err(NotANumber);
        }
        let scale = scale.checked_sub(exp).ok_or(NotANumber)?;
        Self::new(if neg { -m } else { m }, scale).ok_or(NotANumber)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Dec {
        s.parse().unwrap_or(Dec::ZERO)
    }

    #[test]
    fn arithmetic_is_exact() {
        assert_eq!(d("0.1").checked_add(d("0.2")), Some(d("0.3")));
        assert_eq!(d("19.99").checked_mul(d("3")), Some(d("59.97")));
        assert_eq!(d("10").checked_sub(d("10.00")), Some(Dec::ZERO));
        assert_eq!(d("1").checked_div(d("8")), Some(d("0.125")));
        assert_eq!(
            d("1").checked_div(d("3")).map(|x| x.to_string()).as_deref(),
            Some("0.33333333333333333333333333333333333333")
        );
        assert_eq!(
            d("2").checked_div(d("3")).map(|x| x.to_string()).as_deref(),
            Some("0.66666666666666666666666666666666666667")
        );
        assert_eq!(d("1").checked_div(Dec::ZERO), None);
        assert_eq!(d("1.5").pow(2), Some(d("2.25")));
    }

    #[test]
    fn text_and_numbers() {
        for s in ["0", "-12.5", "1000", "0.001", "123456789.987654321"] {
            assert_eq!(d(s).to_string(), s);
        }
        assert_eq!(d("1e3").to_string(), "1000");
        assert_eq!(d("12.500").to_string(), "12.5");
        assert_eq!(
            Dec::from_f64(44.95).map(|x| x.to_string()).as_deref(),
            Some("44.95")
        );
        assert_eq!(
            Dec::from_f64(1e-7).map(|x| x.to_string()).as_deref(),
            Some("0.0000001")
        );
        assert_eq!(Dec::from_f64(f64::NAN), None);
        assert!((d("44.95").to_f64() - 44.95).abs() < f64::EPSILON);
        assert_eq!(d("-7.9").to_int(), Some(-7));
        for bad in ["", "-", ".", "1.2.3", "12a", "1e", "e5"] {
            assert_eq!(bad.parse::<Dec>(), Err(NotANumber), "{bad}");
        }
    }

    #[test]
    fn rounding_and_order() {
        assert_eq!(d("2.345").round(2, Rounding::Plain), d("2.35"));
        assert_eq!(d("2.345").round(2, Rounding::Bankers), d("2.34"));
        assert_eq!(d("-2.341").round(2, Rounding::Up), d("-2.34"));
        assert_eq!(d("-2.341").round(2, Rounding::Down), d("-2.35"));
        assert_eq!(d("1250").round(-2, Rounding::Plain), d("1300"));
        assert_eq!(d("1234.5").fixed(2, 2), ("1234.50".to_owned(), false));
        assert_eq!(d("-0.001").fixed(2, 2), ("0.00".to_owned(), false));
        assert!(d("0.1") < d("0.11"));
        assert!(d("-1e-100") < Dec::ZERO);
        assert!(d("1e100") > d("3"));
    }

    #[test]
    fn extremes_never_panic() {
        let all = [
            d("99999999999999999999999999999999999999"),
            d("-99999999999999999999999999999999999999"),
            d("1e127"),
            d("1e-127"),
            d("0.12345678901234567890123456789012345678"),
            Dec::from_int(i64::MIN),
            Dec::ZERO,
        ];
        for a in all {
            for b in all {
                let _ = (
                    a.checked_add(b),
                    a.checked_sub(b),
                    a.checked_mul(b),
                    a.checked_div(b),
                    a.cmp(&b),
                );
                let _ = (
                    a.round(3, Rounding::Up),
                    a.to_int(),
                    a.to_f64(),
                    a.fixed(2, 4),
                );
            }
        }
    }
}
