//! Fonts, shaping, line breaking and the iOS Dynamic Type table.
//!
//! Text is shaped and broken into lines by `parley` (ADR-0003) with fonts registered
//! explicitly from memory — never from the system — so layout is a pure function of the text,
//! the [`FontSpec`] and the width. The bundled face is **Inter 4** (variable `wght` + `opsz`,
//! SIL OFL 1.1, `assets/fonts/inter/`), the closest free match for SF Pro: its optical-size
//! axis follows the point size like SF Pro Text / Display. Italic is synthesized (a skew the
//! renderer applies) until an italic face is vendored.
//!
//! [`TextSystem::layout`] returns a [`TextLayout`]: the size of the text, its baselines and
//! positioned glyph runs ready for the rasterizer.
//!
//! Vertical metrics follow SF Pro, not Inter, because SwiftUI's frames depend on them
//! (measured in the iOS Simulator, Stage 11b): a line is [`SF_LINE_HEIGHT`] × size high with
//! its baseline [`SF_ASCENT`] × size below its top; lines are [`FontSpec::line_height`] apart
//! (the Dynamic Type leading, or the line height itself for `Font.system(size:)`); the last
//! line gets no leading, so `height = (n − 1) × pitch + line height`. The caller rounds the
//! height up to the device pixel.

#![forbid(unsafe_code)]

mod dynamic_type;
mod project;

use std::collections::HashMap;
use std::sync::Arc;

use parley::fontique::{Blob, Collection, CollectionOptions, SourceCache};
use parley::layout::BreakReason;
use parley::{
    FontContext, FontFamily, FontFeatures, FontStyle, FontVariations, FontWeight, Layout,
    LayoutContext, LineHeight, OverflowWrap, PositionedLayoutItem, StyleProperty,
};

pub use crate::dynamic_type::{
    DynamicTypeSize, TextStyle, inter_tracking, scaled_value, style_spec, style_spec_at,
    tracking_for_size,
};
pub use crate::project::{FaceId, FontTable, MAX_FACES, MAX_FONT_BYTES, ProjectFace};
pub use parley::FontData;

/// Name of this crate, used by `swiftpeek --version --verbose` and diagnostics.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Inter 4.1 variable (roman), SIL OFL 1.1 — see `assets/fonts/inter/LICENSE.txt`.
pub static INTER_VARIABLE: &[u8] = include_bytes!("../../../assets/fonts/inter/InterVariable.ttf");

/// Family name of the bundled face.
pub const INTER_FAMILY: &str = "Inter Variable";

/// Noto Sans Arabic (weight axis, Arabic block), SIL OFL 1.1 — see
/// `assets/fonts/noto/README.md`. The fallback for Arabic text and digits (Stage 13b).
pub static NOTO_SANS_ARABIC: &[u8] =
    include_bytes!("../../../assets/fonts/noto/NotoSansArabic-Subset.ttf");

/// Noto Sans Hebrew (weight axis, Hebrew block), SIL OFL 1.1. The fallback for Hebrew text.
pub static NOTO_SANS_HEBREW: &[u8] =
    include_bytes!("../../../assets/fonts/noto/NotoSansHebrew-Subset.ttf");

/// The families text is set in, in fallback order: Inter, then the right-to-left scripts.
const FAMILIES: &str = "\"Inter Variable\", \"Noto Sans Arabic\", \"Noto Sans Hebrew\"";

/// SF Pro's ascender per point of size (1950 / 2048 em, `UIFont.ascender`).
pub const SF_ASCENT: f32 = 1950.0 / 2048.0;

/// SF Pro's line height per point of size ((1950 + 494) / 2048 em, `UIFont.lineHeight`).
pub const SF_LINE_HEIGHT: f32 = (1950.0 + 494.0) / 2048.0;

/// Line height per point of size of a one-line `UILabel` set in Arabic script, where UIKit adds
/// the line metrics of the SF Arabic fallback. Deduced from the large title of
/// `L38_RightToLeft` on six simulators (iOS 18.6 and 26.2): its label grows by 5.67 pt at 3× and
/// 5.5 pt at 2×, so the line of 34 pt is between 46.0 and 46.33 pt high. A SwiftUI `Text` does
/// not grow: its Arabic lines are [`SF_LINE_HEIGHT`] high, as recorded in the same fixture.
pub const SF_ARABIC_LABEL_LINE_HEIGHT: f32 = 46.2 / 34.0;

/// Whether `text` has a character of the Arabic script blocks, which SF Pro leaves to SF Arabic.
#[must_use]
pub fn has_arabic_script(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c,
            '\u{0600}'..='\u{06FF}'
            | '\u{0750}'..='\u{077F}'
            | '\u{0870}'..='\u{08FF}'
            | '\u{FB50}'..='\u{FDFF}'
            | '\u{FE70}'..='\u{FEFC}')
    })
}

/// Longest text laid out (longer strings are cut, the layout stays bounded).
pub const MAX_TEXT_BYTES: usize = 64 * 1024;

/// A font design (`Font.Design`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Design {
    /// SF Pro → Inter.
    #[default]
    Default,
    /// SF Pro Rounded → Inter until a rounded face is bundled.
    Rounded,
    /// New York → Inter until a serif face is bundled.
    Serif,
    /// SF Mono → Inter with tabular figures until a monospaced face is bundled.
    Monospaced,
}

/// A resolved font: what SwiftUI's `Font` and the text modifiers boil down to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontSpec {
    /// Point size.
    pub size: f32,
    /// Weight, 100 (ultra light) … 900 (black).
    pub weight: f32,
    /// Design.
    pub design: Design,
    /// Italic (synthesized).
    pub italic: bool,
    /// Extra space between letters, in points (Dynamic Type tracking + `.tracking`/`.kerning`).
    pub tracking: f32,
    /// Distance between consecutive baselines in points (the Dynamic Type leading; `None`:
    /// the SF line height, as for `Font.system(size:)`). The last line is never followed by
    /// this leading.
    pub line_height: Option<f32>,
    /// Extra space between lines (`.lineSpacing(_:)`), in points.
    pub line_spacing: f32,
    /// Tabular figures (`.monospacedDigit()`).
    pub monospaced_digits: bool,
    /// A face of the project's fonts ([`TextSystem::set_project_fonts`], `Font.custom`):
    /// its family replaces the bundled one (which stays the fallback), with no SF
    /// calibration and the face's own line metrics. `None`: the bundled faces.
    pub face: Option<FaceId>,
}

impl Default for FontSpec {
    fn default() -> Self {
        style_spec(TextStyle::Body)
    }
}

impl FontSpec {
    fn key(&self) -> [u32; 8] {
        [
            self.size.to_bits(),
            self.weight.to_bits(),
            self.tracking.to_bits(),
            self.line_height.map_or(u32::MAX, f32::to_bits),
            self.line_spacing.to_bits(),
            self.design as u32,
            u32::from(self.italic) | (u32::from(self.monospaced_digits) << 1),
            self.face.map_or(u32::MAX, |f| u32::from(f.0)),
        ]
    }
}

/// Horizontal alignment of the lines of a paragraph (`multilineTextAlignment`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TextAlign {
    /// Leading.
    #[default]
    Leading,
    /// Centre.
    Center,
    /// Trailing.
    Trailing,
}

/// Layout constraints of a paragraph.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TextOptions {
    /// Wrapping width (`None`: one line per paragraph, the ideal size).
    pub max_width: Option<f32>,
    /// `lineLimit` (`None`: unlimited); excess text is truncated with "…".
    pub line_limit: Option<usize>,
    /// Alignment of the lines.
    pub align: TextAlign,
}

/// A glyph positioned relative to the top-left corner of the text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    /// Glyph id in the font.
    pub id: u32,
    /// Pen x in points.
    pub x: f32,
    /// Baseline y in points.
    pub y: f32,
}

/// Glyphs sharing a font, size and variation.
#[derive(Debug, Clone)]
pub struct GlyphRun {
    /// The font.
    pub font: FontData,
    /// Size in points.
    pub size: f32,
    /// Normalized variation coordinates (F2Dot14 bits).
    pub coords: Vec<i16>,
    /// Horizontal skew in degrees for a synthesized italic.
    pub skew: Option<f32>,
    /// Glyphs.
    pub glyphs: Vec<Glyph>,
}

/// A laid-out paragraph.
#[derive(Debug, Clone, Default)]
pub struct TextLayout {
    /// Width (widest line), in points.
    pub width: f32,
    /// Height in points: `(lines − 1) × line_pitch + line_height` (not rounded to pixels).
    pub height: f32,
    /// Distance between consecutive baselines, in points.
    pub line_pitch: f32,
    /// Height of one line (SF metrics), in points.
    pub line_height: f32,
    /// First baseline from the top.
    pub first_baseline: f32,
    /// Last baseline from the top.
    pub last_baseline: f32,
    /// Number of lines.
    pub lines: usize,
    /// Start and width of every line.
    pub extents: Vec<(f32, f32)>,
    /// `true` when the text was cut to respect the line limit.
    pub truncated: bool,
    /// Glyph runs.
    pub runs: Vec<GlyphRun>,
}

type CacheKey = (String, [u32; 8], u32, u32, u8);

/// Fonts and caches for laying out text.
pub struct TextSystem {
    fcx: FontContext,
    lcx: LayoutContext<()>,
    cache: HashMap<CacheKey, Arc<TextLayout>>,
    /// The project's fonts and, per face, the family the shaper registered it under.
    project: Option<(Arc<FontTable>, Vec<String>)>,
}

impl std::fmt::Debug for TextSystem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextSystem")
            .field("cached", &self.cache.len())
            .finish_non_exhaustive()
    }
}

impl Default for TextSystem {
    fn default() -> Self {
        Self::new()
    }
}

/// Entries kept in the layout cache before it is cleared.
const CACHE_LIMIT: usize = 4096;

impl TextSystem {
    /// A text system with the bundled fonts (no system font is ever used).
    #[must_use]
    pub fn new() -> Self {
        let mut fcx = FontContext {
            collection: Collection::new(CollectionOptions {
                shared: false,
                system_fonts: false,
            }),
            source_cache: SourceCache::default(),
        };
        for font in [INTER_VARIABLE, NOTO_SANS_ARABIC, NOTO_SANS_HEBREW] {
            fcx.collection
                .register_fonts(Blob::new(Arc::new(font)), None);
        }
        Self {
            fcx,
            lcx: LayoutContext::new(),
            cache: HashMap::new(),
            project: None,
        }
    }

    /// Registers the project's fonts (`Font.custom`); a [`FontSpec::face`] indexes `table`.
    /// Registering the same table again does nothing; another table replaces the faces
    /// specs can name (the files of the previous one stay loaded).
    pub fn set_project_fonts(&mut self, table: Arc<FontTable>) {
        if let Some((current, _)) = &self.project
            && Arc::ptr_eq(current, &table)
        {
            return;
        }
        let mut families = vec![String::new(); table.faces().len()];
        for (file, (_, bytes)) in table.files().iter().enumerate() {
            let registered = self
                .fcx
                .collection
                .register_fonts(Blob::new(Arc::clone(bytes) as Arc<_>), None);
            for (family, infos) in registered {
                let Some(name) = self.fcx.collection.family_name(family).map(str::to_owned) else {
                    continue;
                };
                for info in infos {
                    for (i, face) in table.faces().iter().enumerate() {
                        if face.file == file
                            && face.index == info.index()
                            && let Some(slot) = families.get_mut(i)
                        {
                            slot.clone_from(&name);
                        }
                    }
                }
            }
        }
        self.cache.clear();
        self.project = Some((table, families));
    }

    /// The project face of `spec` and the family it was registered under.
    fn project_face(&self, spec: &FontSpec) -> Option<(&ProjectFace, &str)> {
        let id = spec.face?;
        let (table, families) = self.project.as_ref()?;
        let face = table.face(id)?;
        let family = families.get(usize::from(id.0))?;
        (!family.is_empty()).then_some((face, family.as_str()))
    }

    /// Lays out `text` (cached).
    pub fn layout(&mut self, text: &str, spec: &FontSpec, options: TextOptions) -> Arc<TextLayout> {
        let width_key = options
            .max_width
            .filter(|w| w.is_finite())
            .map_or(u32::MAX, f32::to_bits);
        let key: CacheKey = (
            text.to_owned(),
            spec.key(),
            width_key,
            options
                .line_limit
                .map_or(u32::MAX, |l| u32::try_from(l).unwrap_or(u32::MAX)),
            options.align as u8,
        );
        if let Some(l) = self.cache.get(&key) {
            return Arc::clone(l);
        }
        let l = Arc::new(self.layout_uncached(text, spec, options));
        if self.cache.len() >= CACHE_LIMIT {
            self.cache.clear();
        }
        self.cache.insert(key, Arc::clone(&l));
        l
    }

    fn layout_uncached(&mut self, text: &str, spec: &FontSpec, options: TextOptions) -> TextLayout {
        let text = cut(text, MAX_TEXT_BYTES);
        let max_width = options
            .max_width
            .filter(|w| w.is_finite())
            .map(|w| w.max(0.0));
        let mut full = self.build(text, spec, max_width);
        // A short last word alone on its line takes the word before it with it
        // (`NSParagraphStyle.LineBreakStrategy.pushOut`, which SwiftUI texts use: iOS 18.6
        // Simulator, `conformance/probes/ProbeOrphans.swift`). Its width then counts the
        // space at the end of the line.
        let mut width = finite(full.width());
        if let Some(room) = max_width {
            let mut ties = lone_words(text, &full);
            ties.retain(|t| {
                let mut width = |range: &std::ops::Range<usize>| {
                    let words = text.get(range.clone()).unwrap_or("").trim_end();
                    self.build(words, spec, None).width()
                };
                let pair = width(&t.pair);
                pair <= room && pair <= width(&t.rest) * PUSHED_RATIO
            });
            if let Some(tied) = tied(text, &ties) {
                let pushed = self.build(&tied, spec, max_width);
                if pushed.len() == full.len() {
                    full = pushed;
                    width = finite(full.full_width()).min(room);
                }
            }
        }
        let limit = options.line_limit.filter(|l| *l > 0);
        match limit {
            Some(limit) if full.len() > limit => {
                // Like UIKit's tail truncation: the last line keeps as many characters as fit
                // before the "…" (not only whole words). The longest such prefix is found by
                // a binary search over character boundaries, starting from the end of the
                // last kept line.
                let line_end = full
                    .get(limit - 1)
                    .map_or(text.len(), |line| line.text_range().end);
                let bounds: Vec<usize> = text
                    .char_indices()
                    .map(|(i, _)| i)
                    .chain(std::iter::once(text.len()))
                    .collect();
                let at = |i: usize| bounds.get(i).copied().unwrap_or(0);
                let fits = |this: &mut Self, end: usize| {
                    let candidate = format!("{}…", cut(text, end).trim_end());
                    let l = this.build(&candidate, spec, max_width);
                    (l.len() <= limit).then_some(l)
                };
                // Invariant: bounds[lo] fits (or lo == 0), bounds[hi] does not.
                let mut lo = 0usize;
                let mut hi = bounds.len().saturating_sub(1);
                // Start the search around the end of the last kept line.
                let start = bounds.partition_point(|&b| b <= line_end).saturating_sub(1);
                if start > 0 && start < hi {
                    if fits(self, at(start)).is_some() {
                        lo = start;
                    } else {
                        hi = start;
                    }
                }
                let mut steps = 0;
                while hi > lo + 1 && steps < 64 {
                    steps += 1;
                    let mid = lo + (hi - lo) / 2;
                    if fits(self, at(mid)).is_some() {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let l = match fits(self, at(lo)) {
                    Some(l) => l,
                    None => self.build("…", spec, max_width),
                };
                let mut out = self.extract(&l, spec, options.align, finite(l.width()));
                out.truncated = true;
                out
            }
            _ => self.extract(&full, spec, options.align, width.max(finite(full.width()))),
        }
    }

    fn build(&mut self, text: &str, spec: &FontSpec, max_width: Option<f32>) -> Layout<()> {
        let size = sane(spec.size, 17.0).clamp(1.0, 1000.0);
        let weight = sane(spec.weight, 400.0).clamp(100.0, 900.0);
        let opsz = size.clamp(14.0, 32.0);
        let custom = self
            .project_face(spec)
            .map(|(_, family)| family.replace('"', ""));
        let variations = if custom.is_some() {
            format!("\"wght\" {weight}")
        } else {
            format!("\"wght\" {weight}, \"opsz\" {opsz}")
        };
        let families = custom
            .as_ref()
            .map_or_else(|| FAMILIES.to_owned(), |f| format!("\"{f}\", {FAMILIES}"));
        let features = if spec.monospaced_digits || spec.design == Design::Monospaced {
            "\"tnum\" 1"
        } else {
            ""
        };
        let mut b = self.lcx.ranged_builder(&mut self.fcx, text, 1.0, false);
        b.push_default(StyleProperty::FontFamily(FontFamily::from(
            families.as_str(),
        )));
        b.push_default(StyleProperty::FontSize(size));
        b.push_default(StyleProperty::FontWeight(FontWeight::new(weight)));
        b.push_default(StyleProperty::FontVariations(FontVariations::from(
            variations.as_str(),
        )));
        if !features.is_empty() {
            b.push_default(StyleProperty::FontFeatures(FontFeatures::from(features)));
        }
        if spec.italic {
            b.push_default(StyleProperty::FontStyle(FontStyle::Italic));
        }
        // Inter stands in for SF Pro: its advance widths are corrected towards SF's
        // (`inter_tracking`); the other designs and the project's fonts are not calibrated.
        let calibration = if spec.design == Design::Default && custom.is_none() {
            inter_tracking(size, weight)
        } else {
            0.0
        };
        let tracking = (sane(spec.tracking, 0.0) + calibration).clamp(-size, size);
        if tracking != 0.0 {
            b.push_default(StyleProperty::LetterSpacing(tracking));
        }
        // Lines are re-positioned with SF metrics in `extract`; only the breaking matters here.
        b.push_default(StyleProperty::LineHeight(LineHeight::MetricsRelative(1.0)));
        // A word wider than the text goes on on the next line (iOS 18.6 Simulator: "$3,040.0|0").
        b.push_default(StyleProperty::OverflowWrap(OverflowWrap::BreakWord));
        let mut layout: Layout<()> = b.build(text);
        layout.break_all_lines(max_width);
        layout
    }

    /// The lines of `layout`, aligned in `width`.
    fn extract(
        &self,
        layout: &Layout<()>,
        spec: &FontSpec,
        align: TextAlign,
        width: f32,
    ) -> TextLayout {
        let size = sane(spec.size, 17.0).clamp(1.0, 1000.0);
        // SF Pro's metrics, or a project font's own (`UIFont.lineHeight`, ascender).
        let (line_per_em, ascent_per_em) = self
            .project_face(spec)
            .map_or((SF_LINE_HEIGHT, SF_ASCENT), |(face, _)| {
                (face.line_height(), face.ascent)
            });
        let line_height = size * line_per_em;
        let line_pitch = spec
            .line_height
            .filter(|h| h.is_finite() && *h > 0.0)
            .unwrap_or(line_height)
            + sane(spec.line_spacing, 0.0).clamp(0.0, 1000.0);
        let ascent = size * ascent_per_em;
        let mut out = TextLayout {
            width,
            line_pitch,
            line_height,
            ..TextLayout::default()
        };
        for (i, line) in layout.lines().enumerate() {
            let m = line.metrics();
            #[allow(clippy::cast_precision_loss)]
            let baseline = i as f32 * line_pitch + ascent;
            // Parley places the baseline with Inter's metrics; move every glyph of the line to
            // the SF baseline.
            let dy = baseline - finite(m.baseline);
            if i == 0 {
                out.first_baseline = baseline;
            }
            out.last_baseline = baseline;
            out.lines += 1;
            let line_width = finite(m.advance - m.hanging_advance);
            let shift = match align {
                TextAlign::Leading => 0.0,
                TextAlign::Center => ((width - line_width) / 2.0).max(0.0),
                TextAlign::Trailing => (width - line_width).max(0.0),
            };
            out.extents.push((shift, line_width));
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(run) = item else {
                    continue;
                };
                let r = run.run();
                let glyphs: Vec<Glyph> = run
                    .positioned_glyphs()
                    .map(|g| Glyph {
                        id: g.id,
                        x: g.x + shift,
                        y: g.y + dy,
                    })
                    .collect();
                if glyphs.is_empty() {
                    continue;
                }
                out.runs.push(GlyphRun {
                    font: r.font().clone(),
                    size: r.font_size(),
                    coords: r.normalized_coords().iter().map(|c| c.to_bits()).collect(),
                    skew: r.synthesis().skew(),
                    glyphs,
                });
            }
        }
        if out.lines > 0 {
            #[allow(clippy::cast_precision_loss)]
            let gaps = (out.lines - 1) as f32;
            out.height = finite(gaps * line_pitch + line_height);
        }
        out
    }
}

/// A last word longer than this stays alone (iOS: 9 characters take a word along, 11 do not).
const LONE_WORD: usize = 9;

/// How much wider than what stays above it the pushed line can be (iOS: 1.7 is, 1.9 is not).
const PUSHED_RATIO: f32 = 1.8;

/// The end of a paragraph whose last word is alone on its line.
struct LoneWord {
    /// What stays on the line above once the word before the last one has left it.
    rest: std::ops::Range<usize>,
    /// The last two words.
    pair: std::ops::Range<usize>,
    /// The space between them.
    space: usize,
}

/// The paragraphs of two lines that end on a short word alone, under two words at least. Longer
/// paragraphs keep it (`conformance/probes/ProbeParagraphs.swift`, `L07_FixedSize`).
fn lone_words(text: &str, layout: &Layout<()>) -> Vec<LoneWord> {
    let mut out = Vec::new();
    let mut above: Option<std::ops::Range<usize>> = None;
    let mut first = true;
    for line in layout.lines() {
        let range = line.text_range();
        let ends = matches!(
            line.break_reason(),
            BreakReason::None | BreakReason::Explicit
        );
        if let Some(above) = above.take()
            && ends
            && let Some(head) = text.get(above.clone()).and_then(|t| t.strip_suffix(' '))
            && let Some(at) = head.trim_end().rfind(char::is_whitespace)
        {
            let last = text.get(range.clone()).unwrap_or("").trim_end();
            let one = !last.is_empty() && !last.contains(char::is_whitespace);
            if one && last.chars().count() <= LONE_WORD && !head[..at].trim().is_empty() {
                let word = head[at..].chars().next().map_or(1, char::len_utf8);
                out.push(LoneWord {
                    rest: above.start..above.start + at,
                    pair: above.start + at + word..range.end,
                    space: range.start - 1,
                });
            }
        }
        above = (first && !ends).then_some(range);
        first = ends;
    }
    out
}

/// `text` with the words of each pair held together; `None` without any.
fn tied(text: &str, ties: &[LoneWord]) -> Option<String> {
    if ties.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(text.len() + ties.len());
    let mut from = 0;
    for t in ties {
        out.push_str(text.get(from..t.space)?);
        out.push('\u{A0}');
        from = t.space + 1;
    }
    out.push_str(text.get(from..)?);
    Some(out)
}

/// `v` if finite, else `default`.
fn sane(v: f32, default: f32) -> f32 {
    if v.is_finite() { v } else { default }
}

/// A non-negative finite value.
fn finite(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

/// The longest prefix of `s` of at most `max` bytes ending on a character boundary.
fn cut(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s.get(..end).unwrap_or("")
}

#[cfg(test)]
mod tests;
