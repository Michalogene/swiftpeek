//! `MeshGradient`: colors on a grid of points, drawn into a small picture that is stretched to
//! the frame (the colors vary slowly, so its size does not show).
//!
//! Each cell of the grid is a patch: its points move along Catmull-Rom splines through the
//! neighbouring points, its colors along the same splines when `smoothsColors` is set.

use std::sync::Arc;

use swiftpeek_interp::Value;
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::Kind;
use swiftpeek_render::{Color, Image};

use crate::build::{Builder, Env};
use crate::style::number;
use crate::tree::{Draw, ImageDraw, NodeId, ViewNode};

/// Side of the picture, in pixels.
const SIDE: usize = 256;
/// Steps along each side of a patch.
const STEPS: usize = 32;
/// Largest grid.
const MAX_GRID: i64 = 32;

/// Red, green, blue, alpha.
type Rgba = [f32; 4];

struct Mesh {
    columns: usize,
    rows: usize,
    points: Vec<[f32; 2]>,
    colors: Vec<Rgba>,
    smooth: bool,
}

/// A point: `SIMD2(0.5, 0)` or `[0.5, 0]`.
fn point(v: &Value) -> Option<[f32; 2]> {
    let nums: Vec<f32> = match v {
        Value::Array(a) => a.iter().filter_map(number).collect(),
        Value::Struct(s) => s.fields.iter().filter_map(number).collect(),
        _ => return None,
    };
    match nums[..] {
        [x, y] if x.is_finite() && y.is_finite() => Some([x, y]),
        _ => None,
    }
}

/// The value at `t` between `p1` and `p2` of the spline through four points.
fn spline<const N: usize>(p: [[f32; N]; 4], t: f32) -> [f32; N] {
    let mut out = [0.0; N];
    let [p0, p1, p2, p3] = p;
    let zipped = p0.iter().zip(&p1).zip(&p2).zip(&p3);
    for (o, (((a, b), c), d)) in out.iter_mut().zip(zipped) {
        *o = b + 0.5
            * t
            * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)));
    }
    out
}

impl Mesh {
    /// The control value at (`column`, `row`), the grid being extended in a straight line
    /// past its edges.
    fn control<const N: usize>(&self, values: &[[f32; N]], column: isize, row: isize) -> [f32; N] {
        let at = |c: usize, r: usize| {
            let i = r * self.columns + c;
            values.get(i).copied().unwrap_or([0.0; N])
        };
        let pick = |i: isize, n: usize| -> (usize, Option<usize>) {
            let last = n.saturating_sub(1);
            match usize::try_from(i) {
                Err(_) => (0, Some(1.min(last))),
                Ok(i) if i > last => (last, Some(last.saturating_sub(1))),
                Ok(i) => (i, None),
            }
        };
        let (c, c2) = pick(column, self.columns);
        let (r, r2) = pick(row, self.rows);
        let mut v = at(c, r);
        let mut reflect = |inner: [f32; N]| {
            let edge = at(c, r);
            for ((v, e), i) in v.iter_mut().zip(edge).zip(inner) {
                *v += e - i;
            }
        };
        if let Some(c2) = c2 {
            reflect(at(c2, r));
        }
        if let Some(r2) = r2 {
            reflect(at(c, r2));
        }
        v
    }

    fn sample<const N: usize>(
        &self,
        values: &[[f32; N]],
        (column, row): (isize, isize),
        (u, v): (f32, f32),
    ) -> [f32; N] {
        let line = |r: isize| {
            let p = [-1, 0, 1, 2].map(|c| self.control(values, column + c, row + r));
            spline(p, u)
        };
        spline([-1, 0, 1, 2].map(line), v)
    }

    fn flat(&self, (column, row): (isize, isize), (u, v): (f32, f32)) -> Rgba {
        let at = |c, r| self.control(&self.colors, column + c, row + r);
        let mix = |a: Rgba, b: Rgba, t: f32| {
            let mut o = a;
            for (o, b) in o.iter_mut().zip(b) {
                *o += (b - *o) * t;
            }
            o
        };
        mix(mix(at(0, 0), at(1, 0), u), mix(at(0, 1), at(1, 1), u), v)
    }

    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_possible_wrap
    )]
    fn picture(&self, background: Rgba) -> Image {
        let mut pixels = vec![background; SIDE * SIDE];
        let mut set = |x: usize, y: usize, c: Rgba| {
            if let Some(p) = pixels.get_mut(y * SIDE + x) {
                *p = c.map(|v| v.clamp(0.0, 1.0));
            }
        };
        for row in 0..self.rows.saturating_sub(1) {
            for column in 0..self.columns.saturating_sub(1) {
                let cell = (column as isize, row as isize);
                let sample = |i: usize, j: usize| {
                    let uv = (i as f32 / STEPS as f32, j as f32 / STEPS as f32);
                    let c = if self.smooth {
                        self.sample(&self.colors, cell, uv)
                    } else {
                        self.flat(cell, uv)
                    };
                    (self.sample(&self.points, cell, uv), c)
                };
                for j in 0..STEPS {
                    for i in 0..STEPS {
                        let (a, b) = (sample(i, j), sample(i + 1, j));
                        let (c, d) = (sample(i, j + 1), sample(i + 1, j + 1));
                        triangle([a, b, c], &mut set);
                        triangle([b, d, c], &mut set);
                    }
                }
            }
        }
        // Straight alpha.
        let rgba = (pixels.iter().flatten())
            .map(|v| (v * 255.0).round() as u8)
            .collect();
        Image {
            width: SIDE as u32,
            height: SIDE as u32,
            rgba,
        }
    }
}

/// Fills the pixels whose centre is in a triangle.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn triangle(v: [([f32; 2], Rgba); 3], set: &mut impl FnMut(usize, usize, Rgba)) {
    let [(a, ca), (b, cb), (c, cc)] = v.map(|(p, c)| (p.map(|x| x * SIDE as f32), c));
    let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
    if area.abs() < 1e-9 || !area.is_finite() {
        return;
    }
    let range = |i: usize| {
        let at = |p: [f32; 2]| p.get(i).copied().unwrap_or(0.0);
        let lo = at(a).min(at(b)).min(at(c)).floor().clamp(0.0, SIDE as f32);
        let hi = at(a).max(at(b)).max(at(c)).ceil().clamp(0.0, SIDE as f32);
        lo as usize..hi as usize
    };
    for y in range(1) {
        for x in range(0) {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let w1 = ((px - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (py - a[1])) / area;
            let w2 = ((b[0] - a[0]) * (py - a[1]) - (px - a[0]) * (b[1] - a[1])) / area;
            let w0 = 1.0 - w1 - w2;
            // A little over the edge, so that no pixel is missed between two triangles.
            if w0 < -1e-3 || w1 < -1e-3 || w2 < -1e-3 {
                continue;
            }
            let mut color = [0.0; 4];
            for (o, ((p, q), r)) in color.iter_mut().zip(ca.iter().zip(&cb).zip(&cc)) {
                *o = p * w0 + q * w1 + r * w2;
            }
            set(x, y, color);
        }
    }
}

impl Builder<'_> {
    /// `MeshGradient(width:height:points:colors:)`; `None` when its points or colors are not
    /// a full grid.
    pub(crate) fn mesh_gradient(&mut self, n: &NativeValue, env: &Env, p: &str) -> Option<NodeId> {
        let count = |k: &str| match n.arg(k) {
            Some(Value::Int(i)) if (2..=MAX_GRID).contains(i) => usize::try_from(*i).ok(),
            _ => None,
        };
        let (columns, rows) = (count("width")?, count("height")?);
        let Some(Value::Array(points)) = n.arg("points") else {
            return None;
        };
        let points: Vec<[f32; 2]> = points.iter().filter_map(point).collect();
        let Some(Value::Array(colors)) = n.arg("colors").cloned() else {
            return None;
        };
        let rgba = |c: Color| [c.r, c.g, c.b, c.a];
        let mut list = Vec::with_capacity(colors.len());
        for c in colors.iter() {
            let c = self.color_of(c, env)?;
            list.push(rgba(c));
        }
        if points.len() != columns * rows || list.len() != columns * rows {
            return None;
        }
        let background = match n.arg("background").cloned() {
            Some(b) => self.color_of(&b, env).map(rgba),
            None => None,
        };
        let mesh = Mesh {
            columns,
            rows,
            points,
            colors: list,
            smooth: !matches!(n.arg("smoothsColors"), Some(Value::Bool(false))),
        };
        let image = Arc::new(mesh.picture(background.unwrap_or_default()));
        let index = self.tree.images.len();
        self.tree.images.push(ImageDraw::Raster {
            image: Arc::clone(&image),
            original: image,
        });
        let node = ViewNode::new(
            p.to_owned(),
            "MeshGradient",
            Kind::Flexible,
            Draw::Image { image: index },
        );
        Some(self.push(node))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mesh(points: Vec<[f32; 2]>) -> Mesh {
        let g = |v: f32| [v, v, v, 1.0];
        Mesh {
            columns: 2,
            rows: 2,
            points,
            colors: vec![g(0.0), g(1.0), g(0.0), g(1.0)],
            smooth: true,
        }
    }

    #[test]
    fn a_regular_grid_fills_the_picture() {
        let m = mesh(vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]]);
        let i = m.picture([1.0, 0.0, 0.0, 0.0]);
        assert_eq!(i.rgba.len(), SIDE * SIDE * 4);
        assert!(
            i.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255),
            "a hole"
        );
        let row: Vec<u8> = i
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .take(SIDE)
            .map(|p| p[0])
            .collect();
        assert!(row.is_sorted(), "{row:?}");
        assert!(row.first() < Some(&8) && row.last() > Some(&247));
    }

    #[test]
    fn degenerate_points_do_not_panic() {
        mesh(vec![[0.0, 0.0]; 4]).picture([0.0; 4]);
        mesh(vec![[1e30, -1e30], [1e30, 5.0], [0.0, 1.0], [-1e30, 1.0]]).picture([0.0; 4]);
    }
}
