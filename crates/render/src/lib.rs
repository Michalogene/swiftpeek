//! Display list, deterministic CPU rasterizer and PNG encoding.
//!
//! The runtime paints a screen into a [`DisplayList`] in points; [`rasterize`] turns it into
//! pixels at the device scale with `vello_cpu`, single-threaded and with the SIMD level pinned
//! to the scalar `Level::fallback()` so the same list gives byte-identical pixels on every
//! machine (ADR-0004). [`encode_png`] writes the frame with fixed encoder settings.

#![forbid(unsafe_code)]

mod affine;
mod bounds;
mod effects;
mod jpeg_io;
mod png_io;
mod raster;
mod shadow;
mod stroke;
#[cfg(test)]
mod tests;
mod trig;

use std::sync::Arc;

pub use swiftpeek_layout::{Point, Rect, Size};
pub use vello_cpu::peniko::FontData;

pub use crate::affine::Affine;
pub use crate::effects::ColorMatrix;
pub use crate::jpeg_io::decode_jpeg;
pub use crate::png_io::{PngError, decode_png, encode_png, encode_png_compact};
pub use crate::raster::{rasterize, shape_outline, uneven_outline};
pub use crate::stroke::{Cap, Join, StrokeStyle, stroke_outline, trim_path};
pub use crate::trig::sin_cos_turns;

/// Name of this crate, used by `swiftpeek --version --verbose` and diagnostics.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Largest frame side in pixels.
pub const MAX_FRAME_SIDE: u32 = 8192;

/// A straight-alpha sRGB color with components in `0…1`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Color {
    /// Red.
    pub r: f32,
    /// Green.
    pub g: f32,
    /// Blue.
    pub b: f32,
    /// Opacity.
    pub a: f32,
}

impl Color {
    /// Transparent black.
    pub const CLEAR: Self = Self::rgba(0.0, 0.0, 0.0, 0.0);
    /// Opaque black.
    pub const BLACK: Self = Self::rgba(0.0, 0.0, 0.0, 1.0);
    /// Opaque white.
    pub const WHITE: Self = Self::rgba(1.0, 1.0, 1.0, 1.0);

    /// A color from components in `0…1`.
    #[must_use]
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// A color from 8-bit components and an opacity in `0…1`.
    #[must_use]
    pub fn rgb8(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self::rgba(
            f32::from(r) / 255.0,
            f32::from(g) / 255.0,
            f32::from(b) / 255.0,
            a,
        )
    }

    /// The color with its opacity multiplied by `factor`.
    #[must_use]
    pub fn with_opacity(self, factor: f32) -> Self {
        Self {
            a: self.a * unit(factor),
            ..self
        }
    }

    /// Components clamped to `0…1` (NaN → 0).
    #[must_use]
    pub fn clamped(self) -> Self {
        Self::rgba(unit(self.r), unit(self.g), unit(self.b), unit(self.a))
    }

    /// `#rrggbbaa` (rounded to 8 bits), for snapshots.
    #[must_use]
    pub fn hex(self) -> String {
        let c = self.clamped();
        let q = |v: f32| (v * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}{:02x}", q(c.r), q(c.g), q(c.b), q(c.a))
    }
}

/// `v` clamped to `0…1` (NaN → 0).
#[must_use]
pub fn unit(v: f32) -> f32 {
    if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) }
}

/// A color stop of a gradient.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stop {
    /// Position in `0…1`.
    pub offset: f32,
    /// Color.
    pub color: Color,
}

/// How a shape is filled.
#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    /// One color.
    Solid(Color),
    /// A linear gradient between two points (in points, absolute).
    Linear {
        /// Start point.
        start: Point,
        /// End point.
        end: Point,
        /// Stops.
        stops: Vec<Stop>,
    },
    /// A radial gradient (in points, absolute).
    Radial {
        /// Centre.
        center: Point,
        /// Start radius.
        start_radius: f32,
        /// End radius.
        end_radius: f32,
        /// Stops.
        stops: Vec<Stop>,
    },
    /// A gradient around a point, one full turn clockwise (in points, absolute).
    Sweep {
        /// Centre.
        center: Point,
        /// Where the turn starts, in turns from the positive x axis.
        start: f32,
        /// Stops, as fractions of the turn.
        stops: Vec<Stop>,
    },
    /// What is already drawn there, blurred, saturated and tinted (a SwiftUI `Material`).
    Backdrop {
        /// Standard deviation of the blur, in points.
        blur: f32,
        /// `saturation(_:)` of what shows through.
        saturation: f32,
        /// Drawn over it.
        tint: Color,
        /// Opacity of the whole.
        opacity: f32,
    },
}

/// `BlendMode`: how a group mixes with what is under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[allow(missing_docs)]
pub enum Blend {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    SoftLight,
    HardLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
    SourceAtop,
    DestinationOver,
    DestinationOut,
    PlusDarker,
    PlusLighter,
}

impl Blend {
    /// The mode of a `BlendMode` case name (`plusLighter`); `Normal` for an unknown name.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name {
            "multiply" => Self::Multiply,
            "screen" => Self::Screen,
            "overlay" => Self::Overlay,
            "darken" => Self::Darken,
            "lighten" => Self::Lighten,
            "colorDodge" => Self::ColorDodge,
            "colorBurn" => Self::ColorBurn,
            "softLight" => Self::SoftLight,
            "hardLight" => Self::HardLight,
            "difference" => Self::Difference,
            "exclusion" => Self::Exclusion,
            "hue" => Self::Hue,
            "saturation" => Self::Saturation,
            "color" => Self::Color,
            "luminosity" => Self::Luminosity,
            "sourceAtop" => Self::SourceAtop,
            "destinationOver" => Self::DestinationOver,
            "destinationOut" => Self::DestinationOut,
            "plusDarker" => Self::PlusDarker,
            "plusLighter" => Self::PlusLighter,
            _ => Self::Normal,
        }
    }
}

/// An effect on the pixels of a group, drawn apart then put back.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Gaussian blur: the standard deviation, in points.
    Blur(f32),
    /// A color transform (`saturation`, `brightness`, `colorMultiply`…).
    Colors(ColorMatrix),
    /// Keeps the group where these commands are opaque.
    Mask(Vec<Item>),
    /// Only the shadow of the group: its opacity, blurred, in one color.
    Shadow {
        /// Color.
        color: Color,
        /// Blur radius in points (SwiftUI's `shadow(radius:)`, like [`Item::Shadow`]).
        blur: f32,
        /// Offset x.
        x: f32,
        /// Offset y.
        y: f32,
    },
    /// The solid colors of the group become `light` (they keep their opacity) when what is
    /// already drawn in `area` is dark (the status bar and the home indicator).
    Contrast {
        /// What the group stands out from.
        area: Rect,
        /// The color over something dark.
        light: Color,
    },
}

/// A path element (absolute coordinates in points).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathEl {
    /// Start a subpath.
    MoveTo(Point),
    /// Straight line.
    LineTo(Point),
    /// Quadratic Bézier: control, end.
    QuadTo(Point, Point),
    /// Cubic Bézier: control 1, control 2, end.
    CurveTo(Point, Point, Point),
    /// Close the subpath.
    Close,
}

/// A geometric shape in points.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// A rectangle.
    Rect(Rect),
    /// A rounded rectangle (`continuous`: iOS "squircle" corners).
    RoundedRect {
        /// Bounds.
        rect: Rect,
        /// Corner radius (clamped to half the shorter side).
        radius: f32,
        /// Continuous corners.
        continuous: bool,
    },
    /// An ellipse inscribed in the rectangle.
    Ellipse(Rect),
    /// An arbitrary path (filled with the nonzero rule).
    Path(Vec<PathEl>),
    /// An arbitrary path filled with the even-odd rule (vector assets, Stage 14a).
    EvenOdd(Vec<PathEl>),
}

/// A glyph at an absolute position (points).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    /// Glyph id.
    pub id: u32,
    /// x of the pen position.
    pub x: f32,
    /// Baseline y.
    pub y: f32,
}

/// A run of glyphs with one font.
#[derive(Debug, Clone)]
pub struct GlyphRun {
    /// Font.
    pub font: FontData,
    /// Size in points.
    pub size: f32,
    /// Normalized variation coordinates.
    pub coords: Vec<i16>,
    /// Synthesized italic skew in degrees.
    pub skew: Option<f32>,
    /// Glyphs with their own colors (emoji): of the paint, only the opacity applies.
    pub color: bool,
    /// Glyphs.
    pub glyphs: Vec<Glyph>,
}

impl PartialEq for GlyphRun {
    /// Same font (the same loaded font data and collection index), size, variations, skew
    /// and glyphs. Fonts are compared by identity: comparing their bytes would cost more than
    /// rasterizing.
    fn eq(&self, other: &Self) -> bool {
        (self.font.data.id() == other.font.data.id()
            || self.font.data.data().as_ptr() == other.font.data.data().as_ptr())
            && self.font.index == other.font.index
            && self.size == other.size
            && self.coords == other.coords
            && self.skew == other.skew
            && self.color == other.color
            && self.glyphs == other.glyphs
    }
}

/// An RGBA image (straight alpha, 8 bits per channel).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width × height × 4` bytes.
    pub rgba: Vec<u8>,
}

/// A drawing command.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// Fill a shape.
    Fill {
        /// Shape.
        shape: Shape,
        /// Paint.
        paint: Paint,
    },
    /// Stroke the outline of a shape.
    Stroke {
        /// Shape.
        shape: Shape,
        /// Paint.
        paint: Paint,
        /// Line width in points.
        width: f32,
    },
    /// Draw glyphs.
    Glyphs {
        /// The run.
        run: GlyphRun,
        /// Paint.
        paint: Paint,
    },
    /// Draw an image stretched to a rectangle.
    Image {
        /// Destination.
        rect: Rect,
        /// Pixels.
        image: Arc<Image>,
    },
    /// A blurred rounded rectangle (drop shadow).
    Shadow {
        /// Rectangle (already offset).
        rect: Rect,
        /// Corner radius.
        radius: f32,
        /// Blur radius in points (SwiftUI's `shadow(radius:)`).
        blur: f32,
        /// Color.
        color: Color,
    },
    /// Clip what follows (until the matching [`Item::Pop`]) to a shape.
    PushClip(Shape),
    /// Draw what follows (until the matching [`Item::Pop`]) with an opacity.
    PushOpacity(f32),
    /// Draw what follows (until the matching [`Item::Pop`]) through a transform.
    PushTransform(Affine),
    /// Mix what follows (until the matching [`Item::Pop`]), as a group, with what is under it.
    PushBlend(Blend),
    /// Draw what follows (until the matching [`Item::Pop`]) apart, with an effect.
    PushEffect(Effect),
    /// End the innermost group.
    Pop,
}

/// What to draw on a screen of `size` points.
/// Equal lists rasterize to equal pixels (the rasterizer is deterministic), so comparing
/// lists tells whether a screen changed without rasterizing it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DisplayList {
    /// Size in points.
    pub size: Size,
    /// Background of the whole frame.
    pub background: Color,
    /// Commands in painting order.
    pub items: Vec<Item>,
}

/// A rendered frame (straight-alpha RGBA, 8 bits per channel).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width × height × 4` bytes.
    pub rgba: Vec<u8>,
}

/// How two frames differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Diff {
    /// Pixels whose channels differ.
    pub pixels: u64,
    /// Largest channel difference.
    pub max_channel: u8,
    /// The sizes differ (every other field is then meaningless).
    pub size_mismatch: bool,
}

impl Diff {
    /// `true` when the frames are identical.
    #[must_use]
    pub fn is_identical(&self) -> bool {
        !self.size_mismatch && self.pixels == 0
    }
}

/// Compares two frames pixel by pixel.
#[must_use]
pub fn diff(a: &Frame, b: &Frame) -> Diff {
    if a.width != b.width || a.height != b.height || a.rgba.len() != b.rgba.len() {
        return Diff {
            size_mismatch: true,
            ..Diff::default()
        };
    }
    let mut d = Diff::default();
    for (pa, pb) in a
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.rgba.as_chunks::<4>().0)
    {
        let m = pa
            .iter()
            .zip(pb)
            .map(|(x, y)| x.abs_diff(*y))
            .max()
            .unwrap_or(0);
        if m > 0 {
            d.pixels += 1;
            d.max_channel = d.max_channel.max(m);
        }
    }
    d
}
