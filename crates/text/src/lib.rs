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

#![forbid(unsafe_code)]

mod dynamic_type;

use std::collections::HashMap;
use std::sync::Arc;

use parley::fontique::{Blob, Collection, CollectionOptions, SourceCache};
use parley::{
    FontContext, FontFamily, FontFeatures, FontStyle, FontVariations, FontWeight, Layout,
    LayoutContext, LineHeight, PositionedLayoutItem, StyleProperty,
};

pub use crate::dynamic_type::{TextStyle, style_spec, tracking_for_size};
pub use parley::FontData;

/// Name of this crate, used by `swiftpeek --version --verbose` and diagnostics.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Inter 4.1 variable (roman), SIL OFL 1.1 — see `assets/fonts/inter/LICENSE.txt`.
pub static INTER_VARIABLE: &[u8] = include_bytes!("../../../assets/fonts/inter/InterVariable.ttf");

/// Family name of the bundled face.
pub const INTER_FAMILY: &str = "Inter Variable";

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
    /// Absolute line height in points (`None`: the font's natural line height).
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
    /// Width (widest line) and height (sum of line heights), in points.
    pub width: f32,
    /// Height in points.
    pub height: f32,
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
        fcx.collection
            .register_fonts(Blob::new(Arc::new(INTER_VARIABLE)), None);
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
                // Keep the first `limit` lines and end the last one with an ellipsis.
                let end = full
                    .get(limit - 1)
                    .map_or(text.len(), |line| line.text_range().end);
                let mut prefix = cut(text, end).trim_end().to_owned();
                let mut attempts = 0;
                loop {
                    let candidate = format!("{prefix}…");
                    let l = self.build(&candidate, spec, max_width);
                    if l.len() <= limit || prefix.is_empty() || attempts > 400 {
                        let mut out = self.extract(&l, spec, options.align);
                        out.truncated = true;
                        return out;
                    }
                    attempts += 1;
                    prefix.pop();
                    let trimmed = prefix.trim_end().len();
                    prefix.truncate(trimmed);
                }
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
        b.push_default(StyleProperty::FontFamily(FontFamily::named(INTER_FAMILY)));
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
        let tracking = sane(spec.tracking, 0.0).clamp(-size, size);
        if tracking != 0.0 {
            b.push_default(StyleProperty::LetterSpacing(tracking));
        }
        match spec.line_height.filter(|h| h.is_finite() && *h > 0.0) {
            Some(h) => b.push_default(StyleProperty::LineHeight(LineHeight::Absolute(h))),
            None => b.push_default(StyleProperty::LineHeight(LineHeight::MetricsRelative(1.0))),
        }
        let mut layout: Layout<()> = b.build(text);
        layout.break_all_lines(max_width);
        layout
    }

    fn extract(&self, layout: &Layout<()>, spec: &FontSpec, align: TextAlign) -> TextLayout {
        let width = finite(layout.width());
        let mut out = TextLayout {
            width,
            height: finite(layout.height()),
            ..TextLayout::default()
        };
        let _ = spec;
        for (i, line) in layout.lines().enumerate() {
            let m = line.metrics();
            if i == 0 {
                out.first_baseline = finite(m.baseline);
            }
            out.last_baseline = finite(m.baseline);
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
                        y: g.y,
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
        if out.lines == 0 {
            out.height = 0.0;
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
