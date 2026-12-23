//! Conservative pixel bounds of drawing commands, to size the groups drawn apart.

use vello_cpu::kurbo::{Affine, Point as KPoint};

use crate::{Effect, Item, PathEl, Point, Rect, Shape};

/// The smallest rectangle seen so far, in pixels.
struct Extent {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    any: bool,
}

impl Extent {
    /// Adds the image of a rectangle grown by `pad` points and `margin` pixels.
    fn rect(&mut self, r: Rect, pad: f32, t: Affine, margin: f64) {
        for (x, y) in [
            (r.x - pad, r.y - pad),
            (r.max_x() + pad, r.y - pad),
            (r.x - pad, r.max_y() + pad),
            (r.max_x() + pad, r.max_y() + pad),
        ] {
            let p = t * KPoint::new(f64::from(x), f64::from(y));
            if !p.x.is_finite() || !p.y.is_finite() {
                continue;
            }
            self.x0 = self.x0.min(p.x - margin);
            self.y0 = self.y0.min(p.y - margin);
            self.x1 = self.x1.max(p.x + margin);
            self.y1 = self.y1.max(p.y + margin);
            self.any = true;
        }
    }
}

/// The box around the points of a shape (its control points included).
fn shape_rect(shape: &Shape) -> Option<Rect> {
    match shape {
        Shape::Rect(r) | Shape::Ellipse(r) | Shape::RoundedRect { rect: r, .. } => Some(*r),
        Shape::Path(els) | Shape::EvenOdd(els) => path_rect(els),
    }
}

/// The box around the points of a path (its control points included).
pub(crate) fn path_rect(els: &[PathEl]) -> Option<Rect> {
    let mut out: Option<(f32, f32, f32, f32)> = None;
    let mut add = |p: Point| {
        if p.x.is_finite() && p.y.is_finite() {
            let (x0, y0, x1, y1) = out.unwrap_or((p.x, p.y, p.x, p.y));
            out = Some((x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)));
        }
    };
    for e in els {
        match *e {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => add(p),
            PathEl::QuadTo(a, p) => {
                add(a);
                add(p);
            }
            PathEl::CurveTo(a, b, p) => {
                add(a);
                add(b);
                add(p);
            }
            PathEl::Close => {}
        }
    }
    out.map(|(x0, y0, x1, y1)| Rect::new(x0, y0, x1 - x0, y1 - y0))
}

/// The device pixels `[x0, y0, x1, y1]` that `items` can touch through `base`, or `None` when
/// they draw nothing.
pub(crate) fn bounds(items: &[Item], base: Affine) -> Option<[i64; 4]> {
    let mut e = Extent {
        x0: f64::INFINITY,
        y0: f64::INFINITY,
        x1: f64::NEG_INFINITY,
        y1: f64::NEG_INFINITY,
        any: false,
    };
    // The transform and the margin (pixels) blurs add, with the ones to put back.
    let (mut t, mut margin) = (base, 0.0f64);
    let mut stack = Vec::new();
    for item in items {
        match item {
            Item::Fill { shape, .. } => {
                if let Some(r) = shape_rect(shape) {
                    e.rect(r, 0.0, t, margin);
                }
            }
            Item::Stroke { shape, width, .. } => {
                if let Some(r) = shape_rect(shape) {
                    // Half the width, or a miter up to kurbo's default limit of 4.
                    e.rect(r, width.clamp(0.0, 1000.0) * 2.0, t, margin);
                }
            }
            Item::Glyphs { run, .. } => {
                for g in &run.glyphs {
                    e.rect(Rect::new(g.x, g.y, 0.0, 0.0), run.size * 2.0, t, margin);
                }
            }
            Item::Image { rect, .. } => e.rect(*rect, 0.0, t, margin),
            Item::Shadow { rect, blur, .. } => {
                e.rect(*rect, blur.clamp(0.0, 400.0) * 1.5 + 1.0, t, margin);
            }
            Item::PushClip(_) | Item::PushOpacity(_) | Item::PushBlend(_) => {
                stack.push((t, margin));
            }
            Item::PushTransform(a) => {
                stack.push((t, margin));
                if a.is_finite() {
                    t *= Affine::new([a.a, a.b, a.c, a.d, a.tx, a.ty].map(f64::from));
                }
            }
            Item::PushEffect(effect) => {
                stack.push((t, margin));
                let sigma = match effect {
                    Effect::Blur(r) => *r,
                    Effect::Shadow { blur, x, y, .. } => {
                        if x.is_finite() && y.is_finite() {
                            t *= Affine::translate((f64::from(*x), f64::from(*y)));
                        }
                        blur / 2.0
                    }
                    Effect::Colors(_) | Effect::Mask(_) | Effect::Contrast { .. } => 0.0,
                };
                if sigma.is_finite() {
                    let reach = f64::from(sigma.clamp(0.0, 500.0)) * 3.0;
                    margin += reach * t.determinant().abs().sqrt();
                }
            }
            Item::Pop => {
                if let Some((a, m)) = stack.pop() {
                    (t, margin) = (a, m);
                }
            }
        }
    }
    if !e.any {
        return None;
    }
    #[allow(clippy::cast_possible_truncation)]
    let px = |v: f64| v.clamp(-1e9, 1e9) as i64;
    Some([
        px((e.x0 - 1.0).floor()),
        px((e.y0 - 1.0).floor()),
        px((e.x1 + 1.0).ceil()),
        px((e.y1 + 1.0).ceil()),
    ])
}
