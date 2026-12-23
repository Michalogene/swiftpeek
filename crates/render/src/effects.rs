//! Pixel effects on a group of commands drawn apart: Gaussian blur, color matrices and masks.
//! Everything is plain arithmetic on premultiplied pixels, identical on every platform.

use crate::Color;

/// A color transform of unpremultiplied components: each output channel is a row
/// `[r, g, b, a, 1]` of factors.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorMatrix(pub [[f32; 5]; 4]);

/// Luminance weights of the saturation and hue matrices (the ones of Core Animation and SVG).
const LUMA: [f32; 3] = [0.213, 0.715, 0.072];

impl ColorMatrix {
    const IDENTITY_ROWS: [[f32; 5]; 4] = [
        [1.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 1.0, 0.0],
    ];

    fn rgb(f: impl Fn(usize, usize) -> f32, offset: f32) -> Self {
        let mut m = Self::IDENTITY_ROWS;
        for (i, row) in m.iter_mut().take(3).enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = match j {
                    0..=2 => f(i, j),
                    3 => 0.0,
                    _ => offset,
                };
            }
        }
        Self(m)
    }

    /// `brightness(_:)`: adds `amount` to each channel.
    #[must_use]
    pub fn brightness(amount: f32) -> Self {
        Self::rgb(|i, j| if i == j { 1.0 } else { 0.0 }, amount)
    }

    /// `contrast(_:)`: scales the distance to mid gray.
    #[must_use]
    pub fn contrast(amount: f32) -> Self {
        Self::rgb(|i, j| if i == j { amount } else { 0.0 }, 0.5 - 0.5 * amount)
    }

    /// `saturation(_:)`: 0 is gray, 1 unchanged.
    #[must_use]
    pub fn saturation(amount: f32) -> Self {
        Self::rgb(
            |i, j| {
                let l = LUMA.get(j).copied().unwrap_or(0.0) * (1.0 - amount);
                if i == j { l + amount } else { l }
            },
            0.0,
        )
    }

    /// `hueRotation(_:)`, in turns.
    #[must_use]
    pub fn hue_rotation(turns: f32) -> Self {
        let (s, c) = crate::sin_cos_turns(turns);
        let [lr, lg, lb] = LUMA;
        let rows = [
            [
                lr + c * (1.0 - lr) - s * lr,
                lg - c * lg - s * lg,
                lb - c * lb + s * (1.0 - lb),
            ],
            [
                lr - c * lr + s * 0.143,
                lg + c * (1.0 - lg) + s * 0.140,
                lb - c * lb - s * 0.283,
            ],
            [
                lr - c * lr - s * (1.0 - lr),
                lg - c * lg + s * lg,
                lb + c * (1.0 - lb) + s * lb,
            ],
        ];
        Self::rgb(
            |i, j| {
                rows.get(i)
                    .and_then(|r| r.get(j))
                    .copied()
                    .unwrap_or_default()
            },
            0.0,
        )
    }

    /// `colorInvert()`.
    #[must_use]
    pub fn invert() -> Self {
        Self::rgb(|i, j| if i == j { -1.0 } else { 0.0 }, 1.0)
    }

    /// `colorMultiply(_:)`.
    #[must_use]
    pub fn multiply(c: Color) -> Self {
        let c = c.clamped();
        let mut m = Self::IDENTITY_ROWS;
        for (i, (row, f)) in m.iter_mut().zip([c.r, c.g, c.b, c.a]).enumerate() {
            if let Some(v) = row.get_mut(i) {
                *v = f;
            }
        }
        Self(m)
    }

    /// `luminanceToAlpha()`: black with the opacity of the luminance.
    #[must_use]
    pub fn luminance_to_alpha() -> Self {
        let [r, g, b] = LUMA;
        Self([[0.0; 5], [0.0; 5], [0.0; 5], [r, g, b, 0.0, 0.0]])
    }
}

fn byte(v: f32) -> u8 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let b = (v * 255.0).round().clamp(0.0, 255.0) as u8;
    b
}

/// Applies a color matrix to premultiplied pixels.
pub(crate) fn color_matrix(data: &mut [u8], m: &ColorMatrix) {
    let mut last: Option<([u8; 4], [u8; 4])> = None;
    for px in data.as_chunks_mut::<4>().0 {
        if let Some((from, to)) = last
            && from == *px
        {
            *px = to;
            continue;
        }
        let from = *px;
        let [r, g, b, a] = from.map(|v| f32::from(v) / 255.0);
        let un = |v: f32| if a > 0.0 { v / a } else { 0.0 };
        let input = [un(r), un(g), un(b), a, 1.0];
        let out = m.0.map(|row| {
            row.iter()
                .zip(input)
                .map(|(f, v)| f * v)
                .sum::<f32>()
                .clamp(0.0, 1.0)
        });
        let [r, g, b, mut alpha] = out;
        // The offset of a matrix never paints where nothing was drawn.
        if a <= 0.0 {
            alpha = 0.0;
        }
        *px = [
            byte(r * alpha),
            byte(g * alpha),
            byte(b * alpha),
            byte(alpha),
        ];
        last = Some((from, *px));
    }
}

/// Replaces premultiplied pixels by one color with their opacity.
pub(crate) fn silhouette(data: &mut [u8], color: Color) {
    let c = color.clamped();
    for px in data.as_chunks_mut::<4>().0 {
        let a = f32::from(px[3]) / 255.0 * c.a;
        *px = [byte(c.r * a), byte(c.g * a), byte(c.b * a), byte(a)];
    }
}

/// Multiplies premultiplied pixels by the opacity of `mask` (same size).
pub(crate) fn mask(data: &mut [u8], mask: &[u8]) {
    for (px, m) in data
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(mask.as_chunks::<4>().0)
    {
        let a = u32::from(m[3]);
        *px = px.map(|v| u8::try_from((u32::from(v) * a + 127) / 255).unwrap_or(u8::MAX));
    }
}

/// The mean luma of opaque pixels, 0 to 1.
pub(crate) fn luma(data: &[u8]) -> f32 {
    let (px, _) = data.as_chunks::<4>();
    let sum: u64 = px
        .iter()
        .map(|&[r, g, b, _]| u64::from(r) * 299 + u64::from(g) * 587 + u64::from(b) * 114)
        .sum();
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    let mean = (sum as f64 / (px.len().max(1) as f64 * 255_000.0)) as f32;
    mean
}

/// What a material shows: premultiplied pixels blurred (the picture goes on past its edges
/// with the colors nearest to them), saturated, tinted, then given an opacity.
pub(crate) fn backdrop(
    data: &mut [u8],
    (w, h): (usize, usize),
    sigma: f32,
    saturation: f32,
    tint: Color,
    opacity: f32,
) {
    blur(data, w, h, sigma);
    // Outside the picture counts as empty: dividing by what was gathered puts back the color.
    for px in data.as_chunks_mut::<4>().0 {
        let a = f32::from(px[3]) / 255.0;
        if a > 0.0 {
            let [r, g, b, _] = px.map(|v| byte(f32::from(v) / 255.0 / a));
            *px = [r, g, b, 255];
        }
    }
    if saturation.is_finite() {
        color_matrix(data, &ColorMatrix::saturation(saturation));
    }
    let t = tint.clamped();
    for px in data.as_chunks_mut::<4>().0 {
        let a = f32::from(px[3]) / 255.0;
        let mix = |v: u8, c: f32| {
            let v = f32::from(v) / 255.0;
            byte((c * t.a + v * (1.0 - t.a)) * opacity)
        };
        let [r, g, b, _] = *px;
        *px = [
            mix(r, t.r),
            mix(g, t.g),
            mix(b, t.b),
            byte((t.a + a * (1.0 - t.a)) * opacity),
        ];
    }
}

/// Largest standard deviation convolved directly, in pixels; larger blurs are computed on a
/// reduced image.
const DIRECT_SIGMA: f32 = 6.0;

/// Gaussian blur of premultiplied pixels (`w × h`), with a standard deviation in pixels.
pub(crate) fn blur(data: &mut [u8], w: usize, h: usize, sigma: f32) {
    if sigma.is_nan() || sigma < 0.05 || w == 0 || h == 0 || data.len() != w * h * 4 {
        return;
    }
    let src: Vec<[f32; 4]> = data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| p.map(f32::from))
        .collect();
    let out = blurred(&src, w, h, sigma.min(400.0));
    for (px, v) in data.as_chunks_mut::<4>().0.iter_mut().zip(&out) {
        *px = v.map(|c| byte(c / 255.0));
        // Rounding keeps the components premultiplied.
        let a = px[3];
        for c in px.iter_mut() {
            *c = (*c).min(a);
        }
    }
}

fn blurred(src: &[[f32; 4]], w: usize, h: usize, sigma: f32) -> Vec<[f32; 4]> {
    if sigma > DIRECT_SIGMA && w >= 4 && h >= 4 {
        // Half the size, where the same blur has half the deviation; averaging 2 × 2 pixels and
        // interpolating back add a variance of one pixel, taken off.
        let (sw, sh) = (w.div_ceil(2), h.div_ceil(2));
        let mut small = Vec::with_capacity(sw * sh);
        for y in 0..sh {
            for x in 0..sw {
                let mut sum = [0.0f32; 4];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    // Pixels past an odd edge count as empty, like everything outside.
                    let (px, py) = (x * 2 + dx, y * 2 + dy);
                    if px < w
                        && let Some(v) = src.get(py * w + px)
                    {
                        for (s, v) in sum.iter_mut().zip(v) {
                            *s += v;
                        }
                    }
                }
                small.push(sum.map(|v| v / 4.0));
            }
        }
        let half = (sigma * sigma - 1.0).max(0.01).sqrt() / 2.0;
        let small = blurred(&small, sw, sh, half);
        return enlarge(&small, sw, sh, w, h);
    }
    let kernel = kernel(sigma);
    let across = convolve(src, w, h, &kernel);
    // The second pass runs on the transposed image: both passes read along rows.
    let turned = transpose(&across, w, h);
    let down = convolve(&turned, h, w, &kernel);
    transpose(&down, h, w)
}

/// Half of a normalized Gaussian kernel: the centre, then the weights at 1, 2…
fn kernel(sigma: f32) -> Vec<f32> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let radius = (sigma * 3.0).ceil().clamp(1.0, 64.0) as usize;
    let mut k: Vec<f32> = (0..=radius)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let x = i as f32;
            crate::shadow::exp_neg(-(x * x) / (2.0 * sigma * sigma))
        })
        .collect();
    let sum: f32 = k.iter().skip(1).sum::<f32>() * 2.0 + k.first().copied().unwrap_or(1.0);
    for v in &mut k {
        *v /= sum;
    }
    k
}

/// Convolves each row; pixels outside the image are transparent.
fn convolve(src: &[[f32; 4]], w: usize, h: usize, kernel: &[f32]) -> Vec<[f32; 4]> {
    let mut out = vec![[0.0f32; 4]; w * h];
    for (from, to) in src.chunks_exact(w).zip(out.chunks_exact_mut(w)) {
        for (x, px) in from.iter().enumerate() {
            if px.iter().all(|v| *v <= 0.0) {
                continue;
            }
            for (i, k) in kernel.iter().enumerate() {
                let mut add = |j: usize| {
                    if let Some(t) = to.get_mut(j) {
                        for (t, v) in t.iter_mut().zip(px) {
                            *t += v * k;
                        }
                    }
                };
                add(x + i);
                if i > 0 && x >= i {
                    add(x - i);
                }
            }
        }
    }
    out
}

fn transpose(src: &[[f32; 4]], w: usize, h: usize) -> Vec<[f32; 4]> {
    let mut out = Vec::with_capacity(w * h);
    for x in 0..w {
        out.extend(src.iter().skip(x).step_by(w).take(h));
    }
    out
}

/// Bilinear enlargement by two (pixel centres aligned).
fn enlarge(src: &[[f32; 4]], sw: usize, sh: usize, w: usize, h: usize) -> Vec<[f32; 4]> {
    let at = |x: usize, y: usize| src.get(y * sw + x).copied().unwrap_or_default();
    // Output pixel `i` sits at (i + 0.5) / 2 - 0.5: a quarter or three quarters between two.
    let near = |i: usize, n: usize| {
        let c = i / 2;
        let other = if i.is_multiple_of(2) {
            c.saturating_sub(1)
        } else {
            (c + 1).min(n - 1)
        };
        (c, other)
    };
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        let (y0, y1) = near(y, sh);
        for x in 0..w {
            let (x0, x1) = near(x, sw);
            let mut px = at(x0, y0).map(|v| v * 0.5625);
            for (from, k) in [
                (at(x1, y0), 0.1875),
                (at(x0, y1), 0.1875),
                (at(x1, y1), 0.0625),
            ] {
                for (p, v) in px.iter_mut().zip(from) {
                    *p += v * k;
                }
            }
            out.push(px);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::indexing_slicing)]

    use super::*;

    fn dot(side: usize, size: usize) -> Vec<u8> {
        let mut v = vec![0u8; side * side * 4];
        let lo = (side - size) / 2;
        for y in lo..lo + size {
            for x in lo..lo + size {
                v[(y * side + x) * 4 + 3] = 255;
            }
        }
        v
    }

    /// Sum of the opacities and variance of their abscissa.
    fn moments(data: &[u8], side: usize) -> (f64, f64) {
        let (mut sum, mut var) = (0.0, 0.0);
        #[allow(clippy::cast_precision_loss)]
        for y in 0..side {
            for x in 0..side {
                let a = f64::from(data[(y * side + x) * 4 + 3]);
                let d = x as f64 + 0.5 - side as f64 / 2.0;
                sum += a;
                var += a * d * d;
            }
        }
        (sum, var / sum)
    }

    #[test]
    fn blur_keeps_the_mass_and_has_the_requested_deviation() {
        for sigma in [2.0f32, 5.0, 9.0, 15.0] {
            let (side, size) = (160, 24);
            let mut d = dot(side, size);
            let (m0, v0) = moments(&d, side);
            blur(&mut d, side, side, sigma);
            let (m1, v1) = moments(&d, side);
            assert!((m1 / m0 - 1.0).abs() < 0.04, "mass at {sigma}: {}", m1 / m0);
            let got = (v1 - v0).sqrt();
            assert!(
                (got / f64::from(sigma) - 1.0).abs() < 0.06,
                "deviation at {sigma}: {got}"
            );
        }
    }

    #[test]
    fn color_matrices() {
        let run = |m: ColorMatrix, px: [u8; 4]| {
            let mut d = px.to_vec();
            color_matrix(&mut d, &m);
            [d[0], d[1], d[2], d[3]]
        };
        let red = [255, 0, 0, 255];
        assert_eq!(run(ColorMatrix::saturation(1.0), red), red);
        assert_eq!(run(ColorMatrix::saturation(0.0), red), [54, 54, 54, 255]);
        assert_eq!(run(ColorMatrix::invert(), red), [0, 255, 255, 255]);
        assert_eq!(run(ColorMatrix::brightness(1.0), red), [255; 4]);
        // Nothing is painted where nothing was drawn.
        assert_eq!(run(ColorMatrix::brightness(1.0), [0; 4]), [0; 4]);
        assert_eq!(run(ColorMatrix::contrast(0.0), red), [128, 128, 128, 255]);
        let turned = run(ColorMatrix::hue_rotation(0.0), [200, 100, 50, 255]);
        for (a, b) in turned.iter().zip([200u8, 100, 50, 255]) {
            assert!(a.abs_diff(b) <= 1);
        }
        assert_eq!(
            run(
                ColorMatrix::multiply(Color::rgba(0.5, 1.0, 1.0, 1.0)),
                [255; 4]
            ),
            [128, 255, 255, 255]
        );
        assert_eq!(
            run(ColorMatrix::luminance_to_alpha(), [255; 4]),
            [0, 0, 0, 255]
        );
    }
}
