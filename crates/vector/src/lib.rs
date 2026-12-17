//! Vector images of asset catalogs (Stage 14a, ADR-0025): SVG and single-page PDF files read
//! into filled and stroked paths, ready for the runtime to draw at any size.
//!
//! Both readers are total: any input gives an image (possibly empty) or an error, never a
//! panic, within bounded time and memory. What they do not draw (text, embedded images,
//! clipping paths, masks, filters, shadings) is listed in [`VectorImage::notes`] so the
//! runtime can report an `asset.approximated` diagnostic.
//!
//! Geometry uses only exact IEEE operations and polynomial trigonometry (`geom`), like the
//! rest of the drawing path (ADR-0008), so an asset rasterizes to the same pixels on every
//! platform.

#![forbid(unsafe_code)]

mod geom;
mod pdf;
mod svg;
mod xml;

pub use swiftpeek_render::{Color, Paint, PathEl, Point, Stop};

/// Name of this crate, used by `swiftpeek --version --verbose` and diagnostics.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Largest file read (bytes).
pub const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;

/// Most path elements of one image (beyond, paths are cut).
pub const MAX_ELEMENTS: usize = 500_000;

/// One drawing step of a vector image, in image space (points from the top-left corner).
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// Fill a path.
    Fill {
        /// The outline.
        path: Vec<PathEl>,
        /// Paint (gradient points in image space).
        paint: Paint,
        /// Even-odd rule (else nonzero).
        even_odd: bool,
    },
    /// Stroke a path (butt caps and miter joins; round ones are not modelled).
    Stroke {
        /// The outline.
        path: Vec<PathEl>,
        /// Paint.
        paint: Paint,
        /// Line width in image space.
        width: f32,
    },
    /// Draw what follows (until the matching [`Item::Pop`]) with an opacity.
    PushOpacity(f32),
    /// End the innermost opacity group.
    Pop,
}

/// A vector image.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VectorImage {
    /// Width in points (the SVG `width` / view box, the PDF page box).
    pub width: f32,
    /// Height in points.
    pub height: f32,
    /// Drawing steps in painting order.
    pub items: Vec<Item>,
    /// What was not drawn, once each (`"text"`, `"clipping paths"`…), sorted.
    pub notes: Vec<String>,
}

impl VectorImage {
    /// Total number of path elements.
    #[must_use]
    pub fn element_count(&self) -> usize {
        self.items
            .iter()
            .map(|i| match i {
                Item::Fill { path, .. } | Item::Stroke { path, .. } => path.len(),
                _ => 0,
            })
            .sum()
    }

    pub(crate) fn note(&mut self, what: &str) {
        if !self.notes.iter().any(|n| n == what) {
            self.notes.push(what.to_owned());
            self.notes.sort();
        }
    }

    fn finish(mut self) -> Result<Self, VectorError> {
        if !(self.width.is_finite() && self.height.is_finite())
            || self.width <= 0.0
            || self.height <= 0.0
        {
            return Err(VectorError::NoSize);
        }
        self.width = self.width.min(100_000.0);
        self.height = self.height.min(100_000.0);
        // Opacity groups always balance.
        let mut depth = 0usize;
        self.items.retain(|i| match i {
            Item::PushOpacity(_) => {
                depth += 1;
                true
            }
            Item::Pop if depth == 0 => false,
            Item::Pop => {
                depth -= 1;
                true
            }
            _ => true,
        });
        self.items.extend(std::iter::repeat_n(Item::Pop, depth));
        Ok(self)
    }
}

/// Why a file could not be read as a vector image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VectorError {
    /// Larger than [`MAX_FILE_BYTES`].
    TooLarge,
    /// Not an SVG document / not a PDF file.
    NotRecognized,
    /// No usable size (no `width` / `height` / `viewBox`, no page box).
    NoSize,
}

impl std::fmt::Display for VectorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::TooLarge => "the file is too large",
            Self::NotRecognized => "the file is not a readable SVG / PDF document",
            Self::NoSize => "the image has no size",
        })
    }
}

impl std::error::Error for VectorError {}

/// Reads an SVG document.
///
/// # Errors
/// [`VectorError`] when the bytes are too large, not SVG, or give no size.
pub fn parse_svg(bytes: &[u8]) -> Result<VectorImage, VectorError> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(VectorError::TooLarge);
    }
    svg::parse(&String::from_utf8_lossy(bytes))?.finish()
}

/// Reads the first page of a PDF file.
///
/// # Errors
/// [`VectorError`] when the bytes are too large, not a PDF, or have no page box.
pub fn parse_pdf(bytes: &[u8]) -> Result<VectorImage, VectorError> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(VectorError::TooLarge);
    }
    pdf::parse(bytes)?.finish()
}

#[cfg(test)]
mod tests;
