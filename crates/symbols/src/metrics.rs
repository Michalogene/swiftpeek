//! SF Symbol layout metrics: the size SwiftUI gives `Image(systemName:)`, measured in the iOS
//! Simulator by the conformance harness (Stage 12b–12c, ADR-0019) and compiled by
//! `cargo xtask symbols` into `data/metrics.txt`. Numbers only: no Apple artwork or font data
//! is read or redistributed.
//!
//! A size is stored in ten-thousandths of the point size at the regular weight and the medium
//! scale; the other weights and scales multiply it by a factor fitted on a few symbols measured
//! in every configuration.

use std::sync::OnceLock;

/// The compiled table (see `xtask/src/symbols.rs`, `metrics_text`).
static TEXT: &str = include_str!("../data/metrics.txt");

/// Fixed-point unit of the stored values.
const UNIT: f32 = 10_000.0;

/// `Image.Scale`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scale {
    /// `.small`.
    Small,
    /// `.medium` (the default).
    Medium,
    /// `.large`.
    Large,
}

impl Scale {
    fn index(self) -> usize {
        match self {
            Self::Small => 0,
            Self::Medium => 1,
            Self::Large => 2,
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "small" => Self::Small,
            "medium" => Self::Medium,
            "large" => Self::Large,
            _ => return None,
        })
    }
}

/// The measured weights, as SwiftPeek's numeric font weights.
const WEIGHTS: [(&str, f32); 5] = [
    ("ultraLight", 100.0),
    ("regular", 400.0),
    ("semibold", 590.0),
    ("bold", 700.0),
    ("black", 900.0),
];

/// A symbol's size in units of the point size (regular weight, medium scale).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
    /// Baseline offset from the bottom of the frame.
    pub baseline: f32,
}

#[derive(Default)]
struct Table {
    rows: Vec<(&'static str, Metrics)>,
    /// `[weight][scale]` → (width factor, height factor).
    factors: [[(f32, f32); 3]; 5],
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| parse(TEXT))
}

/// Parses the table; malformed lines are skipped (a corrupt table reads as empty).
fn parse(text: &'static str) -> Table {
    let mut t = Table {
        rows: Vec::new(),
        factors: [[(1.0, 1.0); 3]; 5],
    };
    let int = |s: Option<&str>| -> Option<f32> {
        let v: i32 = s?.parse().ok()?;
        // Exact: the stored integers are far below 2^24.
        #[allow(clippy::cast_precision_loss)]
        Some(v as f32 / UNIT)
    };
    for line in text.lines() {
        let mut f = line.split_ascii_whitespace();
        match f.next() {
            Some("v") => {
                let w = f.next().and_then(|w| WEIGHTS.iter().position(|x| x.0 == w));
                let s = f.next().and_then(Scale::parse);
                let (Some(w), Some(s), Some(fw), Some(fh)) = (w, s, int(f.next()), int(f.next()))
                else {
                    continue;
                };
                if let Some(slot) = t.factors.get_mut(w).and_then(|r| r.get_mut(s.index())) {
                    *slot = (fw, fh);
                }
            }
            Some("s") => {
                let (Some(name), Some(width), Some(height), Some(baseline)) =
                    (f.next(), int(f.next()), int(f.next()), int(f.next()))
                else {
                    continue;
                };
                if width > 0.0 && height > 0.0 {
                    t.rows.push((
                        name,
                        Metrics {
                            width,
                            height,
                            baseline,
                        },
                    ));
                }
            }
            _ => {}
        }
    }
    t.rows.sort_by(|a, b| a.0.cmp(b.0));
    t.rows.dedup_by(|a, b| a.0 == b.0);
    t
}

/// The measured metrics of `name` (exact name only).
#[must_use]
pub fn metrics(name: &str) -> Option<Metrics> {
    let rows = &table().rows;
    rows.binary_search_by(|r| r.0.cmp(name))
        .ok()
        .and_then(|i| rows.get(i))
        .map(|r| r.1)
}

/// Number of measured names.
#[must_use]
pub fn metrics_count() -> usize {
    table().rows.len()
}

/// The size factor of a weight and scale relative to the regular weight and medium scale
/// (width, height). Weights between the measured ones are interpolated linearly.
#[must_use]
pub fn factor(weight: f32, scale: Scale) -> (f32, f32) {
    let f = &table().factors;
    let at = |i: usize| {
        f.get(i)
            .and_then(|r| r.get(scale.index()))
            .copied()
            .unwrap_or((1.0, 1.0))
    };
    let weight = if weight.is_finite() { weight } else { 400.0 };
    let last = WEIGHTS.len() - 1;
    let Some(hi) = WEIGHTS.iter().position(|w| weight <= w.1) else {
        return at(last);
    };
    if hi == 0 {
        return at(0);
    }
    let w = |i: usize| WEIGHTS.get(i).map_or(400.0, |x| x.1);
    let (w0, w1) = (w(hi - 1), w(hi));
    if w1 <= w0 {
        return at(hi);
    }
    let k = ((weight - w0) / (w1 - w0)).clamp(0.0, 1.0);
    let (a, b) = (at(hi - 1), at(hi));
    (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
}

/// SwiftUI's size of `Image(systemName: name)` at `point_size`, `weight` and `scale`, if the
/// name was measured.
#[must_use]
pub fn size(name: &str, point_size: f32, weight: f32, scale: Scale) -> Option<(f32, f32)> {
    let m = metrics(name)?;
    let (fw, fh) = factor(weight, scale);
    Some((m.width * fw * point_size, m.height * fh * point_size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rows_and_factors() {
        let t = parse(
            "# comment\nv bold large 15000 14000\ns b.sym 12000 10000 2000\ns a.sym 11000 \
             9000 1500\ns bad x y z\ns zero 0 0 0\nv nope small 1 1\n",
        );
        assert_eq!(t.rows.len(), 2);
        assert_eq!(t.rows[0].0, "a.sym");
        assert!((t.rows[0].1.width - 1.1).abs() < 1e-6);
        assert_eq!(t.factors[3][2], (1.5, 1.4));
        assert_eq!(t.factors[1][1], (1.0, 1.0));
    }

    #[test]
    fn committed_table_has_the_measured_names() {
        assert!(metrics_count() > 900, "{}", metrics_count());
        let Some(heart) = metrics("heart") else {
            panic!("heart is measured");
        };
        assert!(heart.width > heart.height && heart.baseline > 0.0);
        let (w, h) = factor(700.0, Scale::Large);
        assert!(w > 1.2 && h > 1.2, "{w} {h}");
        let (w, h) = factor(400.0, Scale::Small);
        assert!(w < 0.9 && h < 0.9, "{w} {h}");
        assert!(metrics("not.a.real.symbol").is_none());
        let Some((w, h)) = size("heart", 28.0, 700.0, Scale::Medium) else {
            panic!("heart has a size");
        };
        // iOS 18 Simulator, L26: a bold heart at the title size is 35.33 × 31.33 pt.
        assert!(
            (w - 35.33).abs() < 0.4 && (h - 31.33).abs() < 0.4,
            "{w} {h}"
        );
    }

    #[test]
    fn corrupt_text_reads_as_empty() {
        let t = parse("\u{0}garbage\ns\nv\n");
        assert!(t.rows.is_empty());
    }

    #[test]
    fn factors_interpolate_between_weights() {
        let (w, h) = factor(400.0, Scale::Medium);
        assert!((w - 1.0).abs() < 1e-3 && (h - 1.0).abs() < 1e-3, "{w} {h}");
        let a = factor(590.0, Scale::Medium);
        let b = factor(700.0, Scale::Medium);
        let mid = factor(645.0, Scale::Medium);
        assert!((mid.0 - (a.0 + b.0) / 2.0).abs() < 1e-4);
        assert_eq!(factor(f32::NAN, Scale::Large), factor(400.0, Scale::Large));
        assert_eq!(factor(2000.0, Scale::Small), factor(900.0, Scale::Small));
    }
}
