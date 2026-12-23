//! Drop shadows of rounded rectangles, computed on the CPU with plain arithmetic.
//!
//! vello's blurred rectangle calls `exp` / `powf`, whose last bit differs between C runtimes;
//! golden images must be identical on Windows and Linux, so the mask is computed here with the
//! closed form of Evan Wallace ("Fast rounded rectangle shadows", 2020): an exact Gaussian
//! blur across x and a four-sample integration along y, with a polynomial `erf` and an `exp`
//! built from `floor` and a polynomial (both exact IEEE operations).

use crate::{Color, Image, Rect};

/// Largest shadow mask in pixels (bigger shadows are skipped).
const MAX_PIXELS: usize = 4 * 1024 * 1024;

/// `e^x` for `x ≤ 0` from `2^k × p(f)`; deterministic on every platform.
pub(crate) fn exp_neg(x: f32) -> f32 {
    if x.is_nan() || x < -80.0 {
        return 0.0;
    }
    let x = x.min(0.0);
    let t = x * std::f32::consts::LOG2_E;
    let k = t.floor();
    let f = t - k;
    // 2^f = e^(f ln 2) on [0, 1): Taylor series to degree 7 (relative error < 2e-6).
    let p = 1.0
        + f * (std::f32::consts::LN_2
            + f * (0.240_226_5
                + f * (0.055_504_11
                    + f * (0.009_618_129
                        + f * (0.001_333_355_8 + f * (0.000_154_035_3 + f * 0.000_015_252_73))))));
    // k ∈ [-116, 0]: 2^k is a normal f32 built from its exponent bits.
    #[allow(clippy::cast_possible_truncation)]
    let k = k as i32;
    let bits = u32::try_from(k + 127).unwrap_or(0) << 23;
    p * f32::from_bits(bits)
}

/// `erf` (Abramowitz–Stegun style rational form used by Wallace; error < 5e-4).
fn erf(x: f32) -> f32 {
    let s = if x < 0.0 { -1.0 } else { 1.0 };
    let a = x.abs();
    let mut t = 1.0 + (0.278_393 + (0.230_389 + 0.078_108 * (a * a)) * a) * a;
    t *= t;
    s - s / (t * t)
}

/// One of the four samples along y of a row of pixels: what does not depend on x.
#[derive(Clone, Copy, Default)]
struct Sample {
    /// Half the width of the box at that height.
    curved: f32,
    /// The Gaussian weight.
    weight: f32,
}

/// A row of pixels `y` from the centre of the box.
struct Row {
    samples: [Sample; 4],
    step: f32,
    k: f32,
}

impl Row {
    fn new(y: f32, sigma: f32, corner: f32, half_w: f32, half_h: f32) -> Self {
        let low = y - half_h;
        let high = y + half_h;
        let start = (-3.0 * sigma).clamp(low, high);
        let end = (3.0 * sigma).clamp(low, high);
        let step = (end - start) / 4.0;
        let norm = 1.0 / ((2.0 * std::f32::consts::PI).sqrt() * sigma);
        let mut s = start + step * 0.5;
        let samples = [(); 4].map(|()| {
            let weight = exp_neg(-(s * s) / (2.0 * sigma * sigma)) * norm;
            let delta = (half_h - corner - (y - s).abs()).min(0.0);
            let curved = half_w - corner + (corner * corner - delta * delta).max(0.0).sqrt();
            s += step;
            Sample { curved, weight }
        });
        Self {
            samples,
            step,
            k: std::f32::consts::FRAC_1_SQRT_2 / sigma,
        }
    }

    /// Shadow intensity (0…1) at `x` from the centre of the box.
    fn intensity(&self, x: f32) -> f32 {
        let mut v = 0.0;
        for s in &self.samples {
            // Coverage of the blurred horizontal span of the box at that height.
            let lo = 0.5 + 0.5 * erf((x - s.curved) * self.k);
            let hi = 0.5 + 0.5 * erf((x + s.curved) * self.k);
            v += (hi - lo) * s.weight * self.step;
        }
        v.clamp(0.0, 1.0)
    }
}

/// The shadow of the rounded rectangle `rect` (points) as an image aligned on the pixel grid
/// of `scale`, and the rectangle (points) to draw it in.
pub(crate) fn shadow_image(
    rect: Rect,
    radius: f32,
    sigma: f32,
    color: Color,
    scale: f32,
) -> Option<(Rect, Image)> {
    let sigma = sigma.clamp(0.01, 200.0);
    let scale = scale.clamp(0.1, 8.0);
    if !(rect.width > 0.0 && rect.height > 0.0 && rect.x.is_finite() && rect.y.is_finite()) {
        return None;
    }
    let pad = 3.0 * sigma;
    let x0 = ((rect.x - pad) * scale).floor();
    let y0 = ((rect.y - pad) * scale).floor();
    let x1 = ((rect.x + rect.width + pad) * scale).ceil();
    let y1 = ((rect.y + rect.height + pad) * scale).ceil();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (w, h) = ((x1 - x0).max(0.0) as usize, (y1 - y0).max(0.0) as usize);
    if w == 0 || h == 0 || w.saturating_mul(h) > MAX_PIXELS {
        return None;
    }
    let half_w = rect.width / 2.0;
    let half_h = rect.height / 2.0;
    let corner = radius.clamp(0.0, half_w.min(half_h));
    let cx = rect.x + half_w;
    let cy = rect.y + half_h;
    let c = color.clamped();
    let to_u8 = |v: f32| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let b = (v * 255.0).round().clamp(0.0, 255.0) as u8;
        b
    };
    let (r, g, b) = (to_u8(c.r), to_u8(c.g), to_u8(c.b));
    let mut rgba = Vec::with_capacity(w * h * 4);
    #[allow(clippy::cast_precision_loss)]
    for j in 0..h {
        let row = Row::new(
            (y0 + j as f32 + 0.5) / scale - cy,
            sigma,
            corner,
            half_w,
            half_h,
        );
        for i in 0..w {
            let px = (x0 + i as f32 + 0.5) / scale - cx;
            let a = row.intensity(px) * c.a;
            rgba.extend_from_slice(&[r, g, b, to_u8(a)]);
        }
    }
    let bounds = Rect::new(x0 / scale, y0 / scale, (x1 - x0) / scale, (y1 - y0) / scale);
    Some((
        bounds,
        Image {
            width: u32::try_from(w).ok()?,
            height: u32::try_from(h).ok()?,
            rgba,
        },
    ))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp)]

    use super::*;

    #[test]
    fn exp_matches_the_reference_closely() {
        for i in 0..200u8 {
            let x = -f32::from(i) * 0.1;
            let rel = (exp_neg(x) - x.exp()).abs() / x.exp().max(1e-30);
            assert!(rel < 1e-5, "exp({x}): {} vs {}", exp_neg(x), x.exp());
        }
        assert_eq!(exp_neg(0.0), 1.0);
        assert_eq!(exp_neg(-1000.0), 0.0);
        assert_eq!(exp_neg(f32::NAN), 0.0);
    }

    #[test]
    fn shadow_is_dark_inside_and_fades_outside() {
        let (bounds, img) = shadow_image(
            Rect::new(10.0, 10.0, 40.0, 20.0),
            4.0,
            3.0,
            Color::BLACK,
            2.0,
        )
        .unwrap_or_else(|| {
            (
                Rect::default(),
                Image {
                    width: 0,
                    height: 0,
                    rgba: vec![],
                },
            )
        });
        assert_eq!(bounds, Rect::new(1.0, 1.0, 58.0, 38.0));
        let alpha = |x: usize, y: usize| {
            img.rgba
                .get((y * img.width as usize + x) * 4 + 3)
                .copied()
                .unwrap_or(0)
        };
        let (w, h) = (img.width as usize, img.height as usize);
        assert!(alpha(w / 2, h / 2) > 240);
        assert_eq!(alpha(0, 0), 0);
        assert!(alpha(w / 2, 2) < 10);
    }
}
