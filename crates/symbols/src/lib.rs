//! SF Symbol names drawn with free glyphs (ARCHITECTURE §4.7, ADR-0009).
//!
//! Apple's SF Symbols cannot be redistributed. This crate embeds a mapping from SF Symbol names
//! (`heart.fill`, `chevron.right`, `person.crop.circle`…) to outlines from permissive icon sets —
//! Phosphor (MIT) and Lucide (ISC) — compiled ahead of time by `cargo xtask symbols` from
//! `mapping.txt` and the SVG files in `assets/symbols/` into `data/symbols.bin`. At run time a
//! glyph is a list of path elements in unit coordinates of its square box: the renderer only
//! scales and fills it (non-zero rule), with no SVG parsing or trigonometry.
//!
//! Lookups never fail loudly: corrupt data reads as an empty table, an unknown name falls back
//! to the closest mapped prefix ([`Match::Approximate`]) or to nothing.

#![forbid(unsafe_code)]

use std::sync::OnceLock;

mod metrics;

pub use metrics::{Metrics, Scale, factor, metrics, metrics_count, size};

/// Name of this crate, used by `swiftpeek --version --verbose` and diagnostics.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// The compiled table (see `xtask/src/symbols.rs` for the layout).
static DATA: &[u8] = include_bytes!("../data/symbols.bin");

/// Quantization of the stored coordinates.
const QUANT: f32 = 4096.0;

/// The icon set a glyph comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Phosphor Icons 2.1.1 (MIT).
    Phosphor,
    /// Lucide 1.91.0 (ISC).
    Lucide,
}

/// A path element in unit coordinates of the glyph box (0…1, y down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum El {
    /// Start a subpath.
    MoveTo(f32, f32),
    /// Line.
    LineTo(f32, f32),
    /// Quadratic Bézier: control, end.
    QuadTo(f32, f32, f32, f32),
    /// Cubic Bézier: control 1, control 2, end.
    CurveTo(f32, f32, f32, f32, f32, f32),
    /// Close the subpath.
    Close,
}

/// A glyph: its path data, decoded on demand.
#[derive(Debug, Clone, Copy)]
pub struct Glyph {
    ops: &'static [u8],
}

impl Glyph {
    /// The path elements (stops at the first malformed byte).
    pub fn elements(&self) -> impl Iterator<Item = El> + '_ {
        let mut at = 0usize;
        let ops = self.ops;
        std::iter::from_fn(move || {
            let op = *ops.get(at)?;
            at += 1;
            let mut coord = || -> Option<f32> {
                let b = ops.get(at..at + 2)?;
                at += 2;
                let v = i16::from_le_bytes([*b.first()?, *b.get(1)?]);
                Some(f32::from(v) / QUANT)
            };
            Some(match op {
                0 => El::MoveTo(coord()?, coord()?),
                1 => El::LineTo(coord()?, coord()?),
                2 => El::QuadTo(coord()?, coord()?, coord()?, coord()?),
                3 => El::CurveTo(coord()?, coord()?, coord()?, coord()?, coord()?, coord()?),
                4 => El::Close,
                _ => return None,
            })
        })
    }

    /// Size of the encoded path in bytes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// `true` for a glyph without path data.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }
}

/// How a name was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    /// The name itself is mapped.
    Exact,
    /// A shorter related name was used (`bell.badge.circle` drawn as `bell`).
    Approximate(&'static str),
}

/// A resolved symbol.
#[derive(Debug, Clone, Copy)]
pub struct Symbol {
    /// The glyph.
    pub glyph: Glyph,
    /// How the name was found.
    pub matched: Match,
    /// Where the glyph comes from.
    pub source: Source,
    /// The shape around the glyph, when the name asks for one the icon sets do not have
    /// (`airplane.circle.fill`).
    pub enclosure: Option<Enclosure>,
}

/// A circle or a square around a glyph.
#[derive(Debug, Clone, Copy)]
pub struct Enclosure {
    /// The shape, in the same unit square.
    pub glyph: Glyph,
    /// The shape is filled and the symbol is cut out of it.
    pub filled: bool,
}

struct Row {
    name: &'static str,
    regular: u16,
    bold: u16,
    source: Source,
}

#[derive(Default)]
struct Table {
    glyphs: Vec<&'static [u8]>,
    rows: Vec<Row>,
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| parse(DATA).unwrap_or_default())
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*d.get(at)?, *d.get(at + 1)?]))
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *d.get(at)?,
        *d.get(at + 1)?,
        *d.get(at + 2)?,
        *d.get(at + 3)?,
    ]))
}

fn parse(d: &'static [u8]) -> Option<Table> {
    if d.get(..4)? != b"SPSY" || u16_at(d, 4)? != 1 {
        return None;
    }
    let g = usize::from(u16_at(d, 6)?);
    let n = usize::from(u16_at(d, 8)?);
    let mut at = 10;
    let mut spans = Vec::with_capacity(g);
    for _ in 0..g {
        let off = usize::try_from(u32_at(d, at)?).ok()?;
        let len = usize::try_from(u32_at(d, at + 4)?).ok()?;
        spans.push((off, len));
        at += 8;
    }
    let mut rows = Vec::with_capacity(n);
    for _ in 0..n {
        let len = usize::from(*d.get(at)?);
        let name = std::str::from_utf8(d.get(at + 1..at + 1 + len)?).ok()?;
        at += 1 + len;
        let regular = u16_at(d, at)?;
        let bold = u16_at(d, at + 2)?;
        let source = match d.get(at + 4)? {
            0 => Source::Phosphor,
            _ => Source::Lucide,
        };
        at += 5;
        if usize::from(regular) >= g || usize::from(bold) >= g {
            return None;
        }
        rows.push(Row {
            name,
            regular,
            bold,
            source,
        });
    }
    let ops = d.get(at..)?;
    let glyphs = spans
        .into_iter()
        .map(|(off, len)| ops.get(off..off.checked_add(len)?))
        .collect::<Option<Vec<_>>>()?;
    Some(Table { glyphs, rows })
}

fn find(name: &str) -> Option<&'static Row> {
    let rows = &table().rows;
    rows.binary_search_by(|r| r.name.cmp(name))
        .ok()
        .and_then(|i| rows.get(i))
}

fn glyph_of(row: &Row, bold: bool) -> Option<Glyph> {
    let id = if bold { row.bold } else { row.regular };
    table().glyphs.get(usize::from(id)).map(|ops| Glyph { ops })
}

/// Looks `name` up; `bold` picks the heavier weight (semibold and above). Unknown names try
/// the outline without `.fill`, then shorter prefixes (`person.crop.circle.badge.plus` →
/// `person.crop.circle`), reported as [`Match::Approximate`].
#[must_use]
pub fn resolve(name: &str, bold: bool) -> Option<Symbol> {
    if let Some(row) = find(name) {
        return Some(Symbol {
            glyph: glyph_of(row, bold)?,
            matched: Match::Exact,
            source: row.source,
            enclosure: None,
        });
    }
    let (base, fill) = match name.strip_suffix(".fill") {
        Some(b) => (b, true),
        None => (name, false),
    };
    if let Some((inner, shape)) = base.rsplit_once('.')
        && matches!(shape, "circle" | "square")
        && let Some(row) =
            (fill.then(|| find(&format!("{inner}.fill"))).flatten()).or_else(|| find(inner))
        && let Some(around) = find(&if fill {
            format!("{shape}.fill")
        } else {
            shape.to_owned()
        })
    {
        return Some(Symbol {
            glyph: glyph_of(row, true)?,
            matched: Match::Exact,
            source: row.source,
            enclosure: Some(Enclosure {
                glyph: glyph_of(around, bold)?,
                filled: fill,
            }),
        });
    }
    let parts: Vec<&str> = base.split('.').collect();
    let mut candidates: Vec<String> = Vec::new();
    if fill {
        candidates.push(base.to_owned());
    }
    for k in (1..parts.len()).rev() {
        let prefix = parts.get(..k).map(|p| p.join(".")).unwrap_or_default();
        if fill {
            candidates.push(format!("{prefix}.fill"));
        }
        candidates.push(prefix);
    }
    candidates.into_iter().find_map(|c| {
        let row = find(&c)?;
        Some(Symbol {
            glyph: glyph_of(row, bold)?,
            matched: Match::Approximate(row.name),
            source: row.source,
            enclosure: None,
        })
    })
}

/// `true` if `name` itself is mapped.
#[must_use]
pub fn contains(name: &str) -> bool {
    find(name).is_some()
}

/// Every mapped name, sorted, with its icon set.
pub fn names() -> impl Iterator<Item = (&'static str, Source)> {
    table().rows.iter().map(|r| (r.name, r.source))
}

/// Number of mapped names.
#[must_use]
pub fn count() -> usize {
    table().rows.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_is_prefixed() {
        assert!(CRATE_NAME.starts_with("swiftpeek-"));
    }

    #[test]
    fn table_parses_with_hundreds_of_names() {
        assert!(count() >= 400, "{}", count());
        let names: Vec<&str> = names().map(|n| n.0).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        assert_eq!(names, sorted);
    }

    #[test]
    fn every_glyph_decodes_inside_its_box() {
        for (name, _) in names() {
            for bold in [false, true] {
                let s = resolve(name, bold);
                let Some(s) = s else {
                    panic!("{name} does not resolve");
                };
                assert_eq!(s.matched, Match::Exact);
                let els: Vec<El> = s.glyph.elements().collect();
                assert!(els.len() > 1, "{name}");
                assert!(matches!(els.first(), Some(El::MoveTo(..))), "{name}");
                for el in els {
                    let pts: Vec<f32> = match el {
                        El::MoveTo(x, y) | El::LineTo(x, y) => vec![x, y],
                        El::QuadTo(a, b, c, d) => vec![a, b, c, d],
                        El::CurveTo(a, b, c, d, e, f) => vec![a, b, c, d, e, f],
                        El::Close => vec![],
                    };
                    for v in pts {
                        assert!((-0.1..=1.1).contains(&v), "{name}: {v}");
                    }
                }
            }
        }
    }

    #[test]
    fn common_names_and_variants_resolve() {
        for name in [
            "heart",
            "heart.fill",
            "chevron.right",
            "xmark.circle.fill",
            "person.crop.circle.fill",
            "square.and.arrow.up",
            "magnifyingglass",
            "gearshape",
            "star.fill",
            "trash",
            "plus.circle.fill",
            "bell.slash",
        ] {
            assert!(contains(name), "{name}");
        }
        let fill = resolve("heart.fill", false).map(|s| s.glyph.len());
        let outline = resolve("heart", false).map(|s| s.glyph.len());
        assert_ne!(fill, outline);
        let regular = resolve("heart", false).map(|s| s.glyph.ops.as_ptr());
        let bold = resolve("heart", true).map(|s| s.glyph.ops.as_ptr());
        assert_ne!(regular, bold);
    }

    #[test]
    fn unknown_names_fall_back_to_prefixes() {
        let s = resolve("person.crop.circle.badge.questionmark.fill", false);
        assert_eq!(
            s.map(|s| s.matched),
            Some(Match::Approximate("person.crop.circle.fill"))
        );
        let s = resolve("bell.badge.waveform", false);
        assert_eq!(s.map(|s| s.matched), Some(Match::Approximate("bell.badge")));
        assert!(resolve("zzz.unknown", false).is_none());
        assert!(resolve("", false).is_none());
    }

    #[test]
    fn corrupt_data_reads_as_empty() {
        assert!(parse(b"").is_none());
        assert!(parse(b"SPSY\x02\x00").is_none());
        assert!(parse(b"SPSY\x01\x00\x05\x00\x00\x00").is_none());
    }
}
