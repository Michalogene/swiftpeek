//! JPEG decoding of image assets (Stage 14b, ADR-0026) with `zune-jpeg` built without its
//! SIMD paths (`x86` / `neon` features off, unsafe paths off at run time too): the integer IDCT,
//! upsampling and color conversion give the same pixels on every machine. Baseline,
//! progressive, grayscale, 4:4:4 / 4:2:2 / 4:2:0, CMYK and YCCK are decoded. The EXIF
//! orientation is not applied (pixels are drawn as stored).

use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::{Image, PngError};

/// Largest JPEG side accepted when decoding.
const MAX_DECODE_SIDE: usize = 8192;

/// Decodes a JPEG into opaque RGBA.
///
/// # Errors
/// When the data is not a JPEG this decoder reads or the image is too large.
pub fn decode_jpeg(bytes: &[u8]) -> Result<Image, PngError> {
    let options = DecoderOptions::default()
        .set_use_unsafe(false)
        .set_strict_mode(false)
        .set_max_width(MAX_DECODE_SIDE)
        .set_max_height(MAX_DECODE_SIDE)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    // The decoder is fuzzed upstream; a panic in it must still not take a preview down.
    let decoded = std::panic::catch_unwind(|| {
        let mut dec = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
        let pixels = dec.decode().map_err(|e| PngError(format!("JPEG: {e:?}")))?;
        let info = dec
            .info()
            .ok_or_else(|| PngError("JPEG without a frame header".to_owned()))?;
        Ok::<_, PngError>((pixels, u32::from(info.width), u32::from(info.height)))
    })
    .map_err(|_| PngError("JPEG: the decoder failed".to_owned()))??;
    let (rgb, width, height) = decoded;
    // RGB is requested (and alpha added here): with RGBA output, CMYK files come back as
    // packed RGB in a four-channel buffer.
    if width == 0 || height == 0 || rgb.len() as u64 != u64::from(width) * u64::from(height) * 3 {
        return Err(PngError(format!("JPEG of {width} × {height} pixels")));
    }
    let rgba: Vec<u8> = rgb
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|&[r, g, b]| [r, g, b, 255])
        .collect();
    Ok(Image {
        width,
        height,
        rgba,
    })
}
