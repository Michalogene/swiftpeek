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

use std::collections::HashMap;
use std::sync::Arc;

use parley::fontique::{Blob, Collection, CollectionOptions, SourceCache};
use parley::{
    FontContext, FontFamily, FontFeatures, FontStyle, FontVariations, FontWeight, Layout,
    LayoutContext, LineHeight, PositionedLayoutItem, StyleProperty,
};

pub use crate::dynamic_type::{
    DynamicTypeSize, TextStyle, inter_tracking, scaled_value, style_spec, style_spec_at,
    tracking_for_size,
};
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
    /// Tabular figures (`.monospacedDigit()`).
    pub monospaced_digits: bool,
}

impl Default for FontSpec {
    fn default() -> Self {
        style_spec(TextStyle::Body)
    }
}

impl FontSpec {
    fn key(&self) -> [u32; 6] {
        [
            self.size.to_bits(),
            self.weight.to_bits(),
            self.tracking.to_bits(),
            self.line_height.map_or(u32::MAX, f32::to_bits),
            self.design as u32,
            u32::from(self.italic) | (u32::from(self.monospaced_digits) << 1),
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
    /// `true` when the text was cut to respect the line limit.
    pub truncated: bool,
    /// Glyph runs.
    pub runs: Vec<GlyphRun>,
}

type CacheKey = (String, [u32; 6], u32, u32, u8);

/// Fonts and caches for laying out text.
pub struct TextSystem {
    fcx: FontContext,
    lcx: LayoutContext<()>,
    cache: HashMap<CacheKey, Arc<TextLayout>>,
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
        }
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
        let full = self.build(text, spec, max_width);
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
                let mut out = self.extract(&l, spec, options.align);
                out.truncated = true;
                out
            }
            _ => self.extract(&full, spec, options.align),
        }
    }

    fn build(&mut self, text: &str, spec: &FontSpec, max_width: Option<f32>) -> Layout<()> {
        let size = sane(spec.size, 17.0).clamp(1.0, 1000.0);
        let weight = sane(spec.weight, 400.0).clamp(100.0, 900.0);
        let opsz = size.clamp(14.0, 32.0);
        let variations = format!("\"wght\" {weight}, \"opsz\" {opsz}");
        let features = if spec.monospaced_digits || spec.design == Design::Monospaced {
            "\"tnum\" 1"
        } else {
            ""
        };
        let mut b = self.lcx.ranged_builder(&mut self.fcx, text, 1.0, false);
        b.push_default(StyleProperty::FontFamily(FontFamily::from(FAMILIES)));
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
        // (`inter_tracking`); the other designs are not calibrated.
        let calibration = if spec.design == Design::Default {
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
        let mut layout: Layout<()> = b.build(text);
        layout.break_all_lines(max_width);
        layout
    }

    fn extract(&self, layout: &Layout<()>, spec: &FontSpec, align: TextAlign) -> TextLayout {
        let width = finite(layout.width());
        let size = sane(spec.size, 17.0).clamp(1.0, 1000.0);
        let line_height = size * SF_LINE_HEIGHT;
        let line_pitch = spec
            .line_height
            .filter(|h| h.is_finite() && *h > 0.0)
            .unwrap_or(line_height);
        let ascent = size * SF_ASCENT;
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
