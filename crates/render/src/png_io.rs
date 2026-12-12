//! PNG encoding with fixed settings (so identical frames give identical bytes) and decoding
//! of goldens and image assets.

use crate::{Frame, Image};

/// Largest PNG side accepted when decoding.
const MAX_DECODE_SIDE: u32 = 8192;

/// A PNG error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PngError(pub String);

impl std::fmt::Display for PngError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PngError {}

/// Encodes a frame as an 8-bit RGBA PNG, quickly (screenshots: ≈ 3–5 ms for a 1206 × 2622
/// frame).
///
/// # Errors
/// When the frame's buffer does not match its size.
pub fn encode_png(frame: &Frame) -> Result<Vec<u8>, PngError> {
    encode(frame, png::Compression::Fast)
}

/// Encodes a frame as a smaller PNG, about ten times slower (golden images kept in git).
///
/// # Errors
/// When the frame's buffer does not match its size.
pub fn encode_png_compact(frame: &Frame) -> Result<Vec<u8>, PngError> {
    encode(frame, png::Compression::Balanced)
}

fn encode(frame: &Frame, compression: png::Compression) -> Result<Vec<u8>, PngError> {
    let expected = u64::from(frame.width) * u64::from(frame.height) * 4;
    if frame.rgba.len() as u64 != expected || frame.width == 0 || frame.height == 0 {
        return Err(PngError("frame buffer does not match its size".to_owned()));
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, frame.width, frame.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(compression);
        enc.set_filter(png::Filter::Adaptive);
        let mut w = enc
            .write_header()
            .map_err(|e| PngError(format!("PNG header: {e}")))?;
        w.write_image_data(&frame.rgba)
            .map_err(|e| PngError(format!("PNG data: {e}")))?;
        w.finish()
            .map_err(|e| PngError(format!("PNG finish: {e}")))?;
    }
    Ok(out)
}

/// Decodes a PNG into straight-alpha RGBA (any bit depth / color type is converted).
///
/// # Errors
/// When the data is not a PNG this decoder supports or the image is too large.
pub fn decode_png(bytes: &[u8]) -> Result<Image, PngError> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().map_err(|e| PngError(format!("PNG: {e}")))?;
    let (width, height) = {
        let info = reader.info();
        (info.width, info.height)
    };
    if width == 0 || height == 0 || width > MAX_DECODE_SIDE || height > MAX_DECODE_SIDE {
        return Err(PngError(format!("PNG of {width} × {height} pixels")));
    }
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| PngError("PNG too large".to_owned()))?;
    let mut buf = vec![0u8; size];
    let out = reader
        .next_frame(&mut buf)
        .map_err(|e| PngError(format!("PNG: {e}")))?;
    let data = buf.get(..out.buffer_size()).unwrap_or(&[]);
    let pixels = (width as usize) * (height as usize);
    let rgba: Vec<u8> = match out.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[g, a]| [g, g, g, a])
            .collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => {
            return Err(PngError("indexed PNG was not expanded".to_owned()));
        }
    };
    if rgba.len() != pixels * 4 {
        return Err(PngError("PNG data is truncated".to_owned()));
    }
    Ok(Image {
        width,
        height,
        rgba,
    })
}

impl Frame {
    /// The frame as an image.
    #[must_use]
    pub fn to_image(&self) -> Image {
        Image {
            width: self.width,
            height: self.height,
            rgba: self.rgba.clone(),
        }
    }
}

impl From<Image> for Frame {
    fn from(i: Image) -> Self {
        Self {
            width: i.width,
            height: i.height,
            rgba: i.rgba,
        }
    }
}
