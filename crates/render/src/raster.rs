//! Rasterization of a [`DisplayList`] with `vello_cpu` at the scalar SIMD level (ADR-0004).

use std::sync::Arc;

use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::{Affine, BezPath, Rect as KRect, Shape as _, Stroke};
use vello_cpu::peniko::{ColorStop, Gradient, ImageQuality, ImageSampler};
use vello_cpu::{
    Glyph as VGlyph, Image as VImage, ImageSource, Level, PixelMetadata, Pixmap, RenderContext,
    RenderSettings, Resources,
};

use crate::{
    Color, DisplayList, Frame, GlyphRun, Image, Item, MAX_FRAME_SIDE, Paint, PathEl, Point, Rect,
    Shape, Stop, unit,
};

/// Flattening tolerance for curves, in points.
const TOLERANCE: f64 = 0.01;

/// Deepest nesting of clip / opacity groups (deeper pushes are ignored with their pops).
const MAX_LAYERS: usize = 64;

/// Renders `list` at `scale` pixels per point. The frame is `ceil(size × scale)` pixels,
/// clamped to [`MAX_FRAME_SIDE`].
#[must_use]
pub fn rasterize(list: &DisplayList, scale: f32) -> Frame {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale.min(8.0)
    } else {
        1.0
    };
    let side = |pt: f32| {
        let px = (f64::from(pt.max(0.0)) * f64::from(scale)).ceil();
        if px.is_finite() {
            (px as u32).clamp(1, MAX_FRAME_SIDE)
        } else {
            1
        }
    };
    let (w, h) = (side(list.size.width), side(list.size.height));
    let (w16, h16) = (
        u16::try_from(w).unwrap_or(u16::MAX),
        u16::try_from(h).unwrap_or(u16::MAX),
    );
    let mut ctx = RenderContext::new_with(
        w16,
        h16,
        RenderSettings {
            level: Level::fallback(),
            num_threads: 0,
        },
    );
    let mut resources = Resources::new();
    let s = f64::from(scale);
    let base = Affine::scale(s);
    ctx.set_transform(base);
    let bg = list.background.clamped();
    if bg.a > 0.0 {
        ctx.set_paint(color(bg));
        ctx.fill_rect(&vello_cpu::kurbo::Rect::new(
            0.0,
            0.0,
            f64::from(w) / s,
            f64::from(h) / s,
        ));
    }
    // Pushes that were ignored (too deep or degenerate) so their pops are skipped too.
    let mut stack: Vec<bool> = Vec::new();
    for item in &list.items {
        match item {
            Item::Fill { shape, paint } => {
                if let Some(path) = shape_path(shape) {
                    set_paint(&mut ctx, paint);
                    if matches!(shape, Shape::EvenOdd(_)) {
                        ctx.set_fill_rule(vello_cpu::peniko::Fill::EvenOdd);
                        ctx.fill_path(&path);
                        ctx.set_fill_rule(vello_cpu::peniko::Fill::NonZero);
                    } else {
                        ctx.fill_path(&path);
                    }
                }
            }
            Item::Stroke {
                shape,
                paint,
                width,
            } => {
                if width.is_finite() && *width > 0.0 {
                    let w = f64::from(width.min(1000.0));
                    if let Some(ring) = stroke_ring(shape, w) {
                        // Closed shapes: the band between the outset and inset outlines.
                        set_paint(&mut ctx, paint);
                        ctx.set_fill_rule(vello_cpu::peniko::Fill::EvenOdd);
                        ctx.fill_path(&ring);
                        ctx.set_fill_rule(vello_cpu::peniko::Fill::NonZero);
                    } else if let Some(path) = shape_path(shape) {
                        // Open paths (lines): butt caps and miter joins, SwiftUI's defaults,
                        // which kurbo expands without trigonometry.
                        set_paint(&mut ctx, paint);
                        ctx.set_stroke(
                            Stroke::new(w)
                                .with_caps(vello_cpu::kurbo::Cap::Butt)
                                .with_join(vello_cpu::kurbo::Join::Miter),
                        );
                        ctx.stroke_path(&path);
                    }
                }
            }
            Item::Glyphs { run, paint } => draw_glyphs(&mut ctx, &mut resources, run, paint, base),
            Item::Image { rect, image } => {
                draw_image(&mut ctx, *rect, image, ImageQuality::Medium);
            }
            Item::Shadow {
                rect,
                radius,
                blur,
                color: c,
            } => {
                if blur.is_finite() {
                    let radius = finite(*radius).min(rect.width.min(rect.height) / 2.0);
                    // SwiftUI's shadow radius is roughly twice the Gaussian standard deviation.
                    let std_dev = (finite(*blur) / 2.0).clamp(0.01, 200.0);
                    if let Some((bounds, mask)) =
                        crate::shadow::shadow_image(*rect, radius, std_dev, *c, scale)
                    {
                        // The mask is on the pixel grid: nearest sampling copies it exactly.
                        draw_image(&mut ctx, bounds, &Arc::new(mask), ImageQuality::Low);
                    }
                }
            }
            Item::PushClip(shape) => {
                let path = shape_path(shape);
                let ok = stack.len() < MAX_LAYERS && path.is_some();
                if let (true, Some(p)) = (ok, path) {
                    ctx.push_clip_layer(&p);
                }
                stack.push(ok);
            }
            Item::PushOpacity(o) => {
                let ok = stack.len() < MAX_LAYERS;
                if ok {
                    ctx.push_opacity_layer(unit(*o));
                }
                stack.push(ok);
            }
            Item::Pop => {
                if stack.pop() == Some(true) {
                    ctx.pop_layer();
                }
            }
        }
    }
    while let Some(ok) = stack.pop() {
        if ok {
            ctx.pop_layer();
        }
    }
    ctx.flush();
    let mut pixmap = Pixmap::new(w16, h16);
    ctx.render(&mut pixmap, &mut resources);
    let rgba = pixmap.take_rgba8(vello_cpu::peniko::ImageAlphaType::Alpha);
    Frame {
        width: u32::from(w16),
        height: u32::from(h16),
        rgba,
    }
}

fn finite(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

fn color(c: Color) -> AlphaColor<Srgb> {
    let c = c.clamped();
    AlphaColor::new([c.r, c.g, c.b, c.a])
}

fn stops(stops: &[Stop]) -> Vec<ColorStop> {
    let mut out: Vec<ColorStop> = stops
        .iter()
        .map(|s| ColorStop::from((unit(s.offset), color(s.color))))
        .collect();
    if out.is_empty() {
        out.push(ColorStop::from((0.0, color(Color::CLEAR))));
    }
    if out.len() == 1
        && let Some(first) = stops.first()
    {
        out.push(ColorStop::from((1.0, color(first.color))));
    }
    out
}

fn pt(p: Point) -> vello_cpu::kurbo::Point {
    let c = |v: f32| if v.is_finite() { f64::from(v) } else { 0.0 };
    vello_cpu::kurbo::Point::new(c(p.x), c(p.y))
}

fn set_paint(ctx: &mut RenderContext, paint: &Paint) {
    match paint {
        Paint::Solid(c) => ctx.set_paint(color(*c)),
        Paint::Linear {
            start,
            end,
            stops: s,
        } => {
            let (a, b) = (pt(*start), pt(*end));
            if a == b {
                let c = s.last().map_or(Color::CLEAR, |s| s.color);
                ctx.set_paint(color(c));
            } else {
                ctx.set_paint(Gradient::new_linear(a, b).with_stops(stops(s).as_slice()));
            }
        }
        Paint::Radial {
            center,
            start_radius,
            end_radius,
            stops: s,
        } => {
            let r0 = finite(*start_radius);
            let r1 = finite(*end_radius).max(r0 + 0.01);
            let c = pt(*center);
            ctx.set_paint(
                Gradient::new_two_point_radial(c, r0, c, r1).with_stops(stops(s).as_slice()),
            );
        }
    }
}

fn kurbo_rect(r: Rect) -> Option<vello_cpu::kurbo::Rect> {
    let ok = [r.x, r.y, r.width, r.height].iter().all(|v| v.is_finite())
        && r.width > 0.0
        && r.height > 0.0;
    ok.then(|| {
        vello_cpu::kurbo::Rect::new(
            f64::from(r.x),
            f64::from(r.y),
            f64::from(r.x + r.width),
            f64::from(r.y + r.height),
        )
    })
}

/// The path of a shape (`None` for degenerate shapes).
pub(crate) fn shape_path(shape: &Shape) -> Option<BezPath> {
    match shape {
        Shape::Rect(r) => kurbo_rect(*r).map(|r| r.to_path(TOLERANCE)),
        Shape::RoundedRect {
            rect,
            radius,
            continuous,
        } => {
            let r = kurbo_rect(*rect)?;
            let max = f64::from(rect.width.min(rect.height)) / 2.0;
            let radius = f64::from(finite(*radius)).min(max);
            if radius <= 0.0 {
                return Some(r.to_path(TOLERANCE));
            }
            if *continuous {
                Some(continuous_rect(r, radius))
            } else {
                Some(circular_rect(r, radius))
            }
        }
        Shape::Ellipse(rect) => kurbo_rect(*rect).map(ellipse),
        Shape::Path(els) | Shape::EvenOdd(els) => {
            let mut p = BezPath::new();
            let mut open = false;
            for el in els {
                match *el {
                    PathEl::MoveTo(a) => {
                        p.move_to(pt(a));
                        open = true;
                    }
                    PathEl::LineTo(a) if open => p.line_to(pt(a)),
                    PathEl::QuadTo(c, a) if open => p.quad_to(pt(c), pt(a)),
                    PathEl::CurveTo(c1, c2, a) if open => p.curve_to(pt(c1), pt(c2), pt(a)),
                    PathEl::Close if open => p.close_path(),
                    _ => {}
                }
            }
            (!p.elements().is_empty()).then_some(p)
        }
    }
}

/// iOS "continuous" corners: the corner curve starts 1.528 × radius from the corner and eases
/// into the edge (the widely used approximation of UIKit's rounded-rect path).
fn continuous_rect(r: KRect, radius: f64) -> BezPath {
    const LIMIT: f64 = 1.528_664_83;
    // Corner curve in corner-local units (u along the incoming edge, v along the outgoing one).
    const CURVE: [[(f64, f64); 3]; 3] = [
        [
            (1.088_493_23, 0.0),
            (0.868_406_89, 0.0),
            (0.669_934_27, 0.065_496),
        ],
        [
            (0.372_823_92, 0.169_058_99),
            (0.169_060_13, 0.372_824_01),
            (0.074_911_76, 0.631_493_99),
        ],
        [(0.0, 0.868_407_01), (0.0, 1.088_492_99), (0.0, LIMIT)],
    ];
    const LINE: (f64, f64) = (0.631_493_99, 0.074_911);
    let w = r.width();
    let h = r.height();
    // The smoothed corner needs LIMIT × radius on each side; shrink the radius if it does not fit.
    let rad = radius.min(w.min(h) / 2.0 / LIMIT);
    let (x0, y0, x1, y1) = (r.x0, r.y0, r.x1, r.y1);
    // Maps corner-local (u, v) to absolute points, clockwise from the top-right corner.
    let map = |corner: u8, u: f64, v: f64| match corner {
        0 => (x1 - u * rad, y0 + v * rad),
        1 => (x1 - v * rad, y1 - u * rad),
        2 => (x0 + u * rad, y1 - v * rad),
        _ => (x0 + v * rad, y0 + u * rad),
    };
    let mut p = BezPath::new();
    p.move_to((x0 + LIMIT * rad, y0));
    let [first, second, third] = CURVE;
    for corner in 0..4u8 {
        p.line_to(map(corner, LIMIT, 0.0));
        for (i, [a, b, c]) in [first, second, third].into_iter().enumerate() {
            if i == 1 {
                p.line_to(map(corner, LINE.0, LINE.1));
            }
            p.curve_to(
                map(corner, a.0, a.1),
                map(corner, b.0, b.1),
                map(corner, c.0, c.1),
            );
        }
    }
    p.close_path();
    p
}

/// The stroke of a closed shape as an even-odd ring: the outline grown by half the width,
/// then the outline shrunk by half the width (curved strokes through kurbo would call
/// `atan2` / `sin_cos`, whose last bit differs between C runtimes). `None` for paths.
fn stroke_ring(shape: &Shape, width: f64) -> Option<BezPath> {
    let half = width / 2.0;
    let grow = |r: KRect, by: f64| KRect::new(r.x0 - by, r.y0 - by, r.x1 + by, r.y1 + by);
    let (outer, inner) = match shape {
        Shape::Rect(r) => {
            let r = kurbo_rect(*r)?;
            (
                grow(r, half).to_path(TOLERANCE),
                inset(r, half).map(|i| i.to_path(TOLERANCE)),
            )
        }
        Shape::RoundedRect {
            rect,
            radius,
            continuous,
        } => {
            let r = kurbo_rect(*rect)?;
            let max = r.width().min(r.height()) / 2.0;
            let radius = f64::from(finite(*radius)).clamp(0.0, max);
            let path = |r: KRect, rad: f64| {
                let rad = rad.min(r.width().min(r.height()) / 2.0);
                if rad <= 0.0 {
                    r.to_path(TOLERANCE)
                } else if *continuous {
                    continuous_rect(r, rad)
                } else {
                    circular_rect(r, rad)
                }
            };
            (
                path(grow(r, half), radius + half),
                inset(r, half).map(|i| path(i, (radius - half).max(0.0))),
            )
        }
        Shape::Ellipse(r) => {
            let r = kurbo_rect(*r)?;
            (ellipse(grow(r, half)), inset(r, half).map(ellipse))
        }
        Shape::Path(_) | Shape::EvenOdd(_) => return None,
    };
    let mut ring = outer;
    if let Some(inner) = inner {
        for el in inner.elements() {
            ring.push(*el);
        }
    }
    Some(ring)
}

/// `r` shrunk by `by` on every side; `None` when nothing is left.
fn inset(r: KRect, by: f64) -> Option<KRect> {
    let i = KRect::new(r.x0 + by, r.y0 + by, r.x1 - by, r.y1 - by);
    (i.width() > 0.0 && i.height() > 0.0).then_some(i)
}

/// Bézier constant of a quarter circle: `4/3 × (√2 − 1)`.
const KAPPA: f64 = 0.552_284_749_830_793_4;

/// An ellipse as four cubic Béziers. kurbo's arcs call `sin` / `cos`, whose last bit differs
/// between C runtimes; plain arithmetic keeps the pixels identical on every platform.
fn ellipse(r: KRect) -> BezPath {
    let (cx, cy) = ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
    let (rx, ry) = (r.width() / 2.0, r.height() / 2.0);
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    let mut p = BezPath::new();
    p.move_to((cx + rx, cy));
    p.curve_to((cx + rx, cy + ky), (cx + kx, cy + ry), (cx, cy + ry));
    p.curve_to((cx - kx, cy + ry), (cx - rx, cy + ky), (cx - rx, cy));
    p.curve_to((cx - rx, cy - ky), (cx - kx, cy - ry), (cx, cy - ry));
    p.curve_to((cx + kx, cy - ry), (cx + rx, cy - ky), (cx + rx, cy));
    p.close_path();
    p
}

/// A rectangle with circular corners of `radius` (already clamped to half the short side).
fn circular_rect(r: KRect, radius: f64) -> BezPath {
    let (x0, y0, x1, y1) = (r.x0, r.y0, r.x1, r.y1);
    let k = radius * KAPPA;
    let mut p = BezPath::new();
    p.move_to((x0 + radius, y0));
    p.line_to((x1 - radius, y0));
    p.curve_to(
        (x1 - radius + k, y0),
        (x1, y0 + radius - k),
        (x1, y0 + radius),
    );
    p.line_to((x1, y1 - radius));
    p.curve_to(
        (x1, y1 - radius + k),
        (x1 - radius + k, y1),
        (x1 - radius, y1),
    );
    p.line_to((x0 + radius, y1));
    p.curve_to(
        (x0 + radius - k, y1),
        (x0, y1 - radius + k),
        (x0, y1 - radius),
    );
    p.line_to((x0, y0 + radius));
    p.curve_to(
        (x0, y0 + radius - k),
        (x0 + radius - k, y0),
        (x0 + radius, y0),
    );
    p.close_path();
    p
}

/// `tan(angle)` for the italic skew; parley's synthesized 14° is a constant so the common case
/// does not depend on the platform's `tan`.
fn skew_factor(degrees: f32) -> f64 {
    if (degrees - 14.0).abs() < 1e-3 {
        0.249_328_002_843_180_7
    } else if degrees.is_finite() {
        f64::from(degrees.clamp(-45.0, 45.0)).to_radians().tan()
    } else {
        0.0
    }
}

fn draw_glyphs(
    ctx: &mut RenderContext,
    resources: &mut Resources,
    run: &GlyphRun,
    paint: &Paint,
    base: Affine,
) {
    if !run.size.is_finite() || run.size <= 0.0 || run.glyphs.is_empty() {
        return;
    }
    set_paint(ctx, paint);
    ctx.set_transform(base);
    let glyphs: Vec<VGlyph> = run
        .glyphs
        .iter()
        .filter(|g| g.x.is_finite() && g.y.is_finite())
        .map(|g| VGlyph {
            id: g.id,
            x: g.x,
            y: g.y,
        })
        .collect();
    let mut b = ctx
        .glyph_run(resources, &run.font)
        .font_size(run.size.min(2000.0))
        .hint(false)
        .normalized_coords(&run.coords);
    if let Some(skew) = run.skew {
        b = b.glyph_transform(Affine::skew(skew_factor(skew), 0.0));
    }
    // A font the glyph cache cannot read draws nothing: the text is simply missing.
    let _ = b.fill_glyphs(glyphs.into_iter());
}

fn draw_image(ctx: &mut RenderContext, rect: Rect, image: &Arc<Image>, quality: ImageQuality) {
    let Some(dest) = kurbo_rect(rect) else {
        return;
    };
    let (Ok(w), Ok(h)) = (u16::try_from(image.width), u16::try_from(image.height)) else {
        return;
    };
    if w == 0 || h == 0 || image.rgba.len() != usize::from(w) * usize::from(h) * 4 {
        return;
    }
    let pixmap = Pixmap::from_parts(
        image.rgba.clone(),
        w,
        h,
        PixelMetadata {
            may_have_transparency: true,
            alpha_type: vello_cpu::peniko::ImageAlphaType::Alpha,
        },
    );
    let sampler = ImageSampler::default().with_quality(quality);
    let brush = VImage {
        image: ImageSource::Pixmap(Arc::new(pixmap)),
        sampler,
    };
    let sx = dest.width() / f64::from(w);
    let sy = dest.height() / f64::from(h);
    ctx.set_paint(brush);
    ctx.set_paint_transform(
        Affine::translate((dest.x0, dest.y0)) * Affine::scale_non_uniform(sx, sy),
    );
    ctx.fill_rect(&dest);
    ctx.reset_paint_transform();
}
