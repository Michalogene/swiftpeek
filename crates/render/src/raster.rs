//! Rasterization of a [`DisplayList`] with `vello_cpu` at the scalar SIMD level (ADR-0004).

use std::cell::Cell;
use std::sync::Arc;

use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::{Affine, BezPath, Rect as KRect, Shape as _, Stroke};
use vello_cpu::peniko::{BlendMode, ColorStop, Compose, Gradient, ImageQuality, ImageSampler, Mix};
use vello_cpu::{
    Glyph as VGlyph, Image as VImage, ImageSource, Level, PixelMetadata, Pixmap, RenderContext,
    RenderSettings, Resources,
};

use crate::{
    Blend, Color, DisplayList, Effect, Frame, GlyphRun, Image, Item, MAX_FRAME_SIDE, Paint, PathEl,
    Point, Rect, Shape, Stop, unit,
};

/// Flattening tolerance for curves, in points.
const TOLERANCE: f64 = 0.01;

/// Deepest nesting of groups (deeper pushes are ignored with their pops).
const MAX_LAYERS: usize = 64;

/// Most pixels of one group drawn apart (a blurred or masked view).
const MAX_GROUP_PIXELS: i64 = 48 * 1024 * 1024;

/// A rectangle of device pixels, right and bottom excluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Region {
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
}

impl Region {
    fn outset(self, by: i64) -> Self {
        Self {
            x0: self.x0 - by,
            y0: self.y0 - by,
            x1: self.x1 + by,
            y1: self.y1 + by,
        }
    }

    /// The common part, if any pixel is left.
    fn intersection(self, o: Self) -> Option<Self> {
        let r = Self {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        };
        (r.x1 > r.x0 && r.y1 > r.y0).then_some(r)
    }

    fn sides(self) -> Option<(u16, u16)> {
        let (w, h) = (self.x1 - self.x0, self.y1 - self.y0);
        if w.saturating_mul(h) > MAX_GROUP_PIXELS {
            return None;
        }
        Some((u16::try_from(w).ok()?, u16::try_from(h).ok()?))
    }
}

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
    let region = Region {
        x0: 0,
        y0: 0,
        x1: i64::from(w),
        y1: i64::from(h),
    };
    let under = Under {
        items: &[],
        base: Affine::IDENTITY,
        below: None,
        screen: region,
        background: list.background.clamped(),
        budget: &Cell::new(MAX_BACKDROP_ITEMS),
    };
    let pixmap = draw(
        &list.items,
        Affine::scale(f64::from(scale)),
        region,
        list.background.clamped(),
        0,
        Some(&under),
    );
    let Some(pixmap) = pixmap else {
        // Unreachable: a frame side is at most MAX_FRAME_SIDE.
        return Frame {
            width: 0,
            height: 0,
            rgba: Vec::new(),
        };
    };
    Frame {
        width: w,
        height: h,
        rgba: pixmap.take_rgba8(vello_cpu::peniko::ImageAlphaType::Alpha),
    }
}

/// Commands drawn again behind materials, for a whole frame: past it they are plain colors.
const MAX_BACKDROP_ITEMS: usize = 400_000;

/// Standard deviation, in pixels, at which backdrops are blurred: what is behind a material is
/// drawn smaller, since the blur removes its details anyway.
const BACKDROP_SIGMA: f64 = 4.0;

/// What a canvas is drawn over: the commands before it.
#[derive(Clone, Copy)]
struct Under<'a> {
    items: &'a [Item],
    /// Points to device pixels.
    base: Affine,
    below: Option<&'a Under<'a>>,
    /// The whole frame.
    screen: Region,
    background: Color,
    budget: &'a Cell<usize>,
}

/// Draws `items` over `background` in the pixels of `region`; `base` maps points to pixels.
/// Without `under`, materials are plain colors.
fn draw(
    items: &[Item],
    base: Affine,
    region: Region,
    background: Color,
    depth: usize,
    under: Option<&Under<'_>>,
) -> Option<Pixmap> {
    render(&[(items, base)], region, background, depth, under)
}

/// Draws lists of commands one over the other.
fn render(
    lists: &[(&[Item], Affine)],
    region: Region,
    background: Color,
    depth: usize,
    under: Option<&Under<'_>>,
) -> Option<Pixmap> {
    let (w, h) = region.sides()?;
    let mut ctx = RenderContext::new_with(
        w,
        h,
        RenderSettings {
            level: Level::fallback(),
            num_threads: 0,
        },
    );
    #[allow(clippy::cast_precision_loss)]
    let origin = Affine::translate((-region.x0 as f64, -region.y0 as f64));
    if background.a > 0.0 {
        ctx.set_transform(Affine::IDENTITY);
        ctx.set_paint(color(background));
        ctx.fill_rect(&KRect::new(0.0, 0.0, f64::from(w), f64::from(h)));
    }
    let mut canvas = Canvas {
        ctx,
        resources: Resources::new(),
        transform: origin,
        region,
        depth,
        under,
    };
    for (items, base) in lists {
        canvas.transform = origin * *base;
        canvas.ctx.set_transform(canvas.transform);
        canvas.items(items);
    }
    let Canvas {
        mut ctx,
        mut resources,
        ..
    } = canvas;
    ctx.flush();
    let mut pixmap = Pixmap::new(w, h);
    ctx.render(&mut pixmap, &mut resources);
    Some(pixmap)
}

/// What an open `Push…` needs when its group ends.
enum Open {
    /// Ignored (too deep or degenerate): its pop is too.
    Ignored,
    /// A layer of the rasterizer.
    Layer,
    /// A transform: the one before it.
    Transform(Affine),
}

/// The index of the [`Item::Pop`] that ends the group opened before `items`.
fn group_end(items: &[Item]) -> usize {
    let mut open = 0usize;
    for (i, item) in items.iter().enumerate() {
        match item {
            Item::PushClip(_)
            | Item::PushOpacity(_)
            | Item::PushTransform(_)
            | Item::PushBlend(_)
            | Item::PushEffect(_) => open += 1,
            Item::Pop if open == 0 => return i,
            Item::Pop => open -= 1,
            _ => {}
        }
    }
    items.len()
}

fn affine(t: crate::Affine) -> Affine {
    let c = [t.a, t.b, t.c, t.d, t.tx, t.ty];
    if c.iter().all(|v| v.is_finite()) {
        Affine::new(c.map(f64::from))
    } else {
        Affine::IDENTITY
    }
}

/// Mean factor a transform multiplies lengths by.
fn mean_scale(t: Affine) -> f32 {
    #[allow(clippy::cast_possible_truncation)]
    let s = t.determinant().abs().sqrt() as f32;
    if s.is_finite() { s } else { 1.0 }
}

struct Canvas<'a> {
    ctx: RenderContext,
    resources: Resources,
    /// Points to pixels of this canvas.
    transform: Affine,
    /// The device pixels this canvas covers.
    region: Region,
    /// Groups drawn apart around this canvas.
    depth: usize,
    /// What this canvas is drawn over, for its materials.
    under: Option<&'a Under<'a>>,
}

impl Canvas<'_> {
    /// Points of this canvas to device pixels.
    fn to_device(&self) -> Affine {
        #[allow(clippy::cast_precision_loss)]
        let origin = Affine::translate((self.region.x0 as f64, self.region.y0 as f64));
        origin * self.transform
    }

    fn items(&mut self, items: &[Item]) {
        let base = self.to_device();
        let mut stack: Vec<Open> = Vec::new();
        let mut at = 0;
        while let Some(item) = items.get(at) {
            at += 1;
            let deep = self.depth + stack.len() >= MAX_LAYERS;
            match item {
                Item::PushClip(shape) => match shape_path(shape) {
                    Some(p) if !deep => {
                        self.ctx.push_clip_layer(&p);
                        stack.push(Open::Layer);
                    }
                    _ => stack.push(Open::Ignored),
                },
                Item::PushOpacity(o) if !deep => {
                    self.ctx.push_opacity_layer(unit(*o));
                    stack.push(Open::Layer);
                }
                Item::PushBlend(mode) if !deep => {
                    self.ctx.push_blend_layer(blend_mode(*mode));
                    stack.push(Open::Layer);
                }
                Item::PushTransform(t) => {
                    stack.push(Open::Transform(self.transform));
                    self.transform *= affine(*t);
                    self.ctx.set_transform(self.transform);
                }
                Item::PushEffect(effect) => {
                    let rest = items.get(at..).unwrap_or_default();
                    let end = group_end(rest);
                    let group = rest.get(..end).unwrap_or_default();
                    if deep {
                        self.items(group);
                    } else {
                        let before = items.get(..at - 1).unwrap_or_default();
                        self.effect(effect, group, stack.len(), (before, base));
                    }
                    at += end + 1;
                }
                Item::PushOpacity(_) | Item::PushBlend(_) => stack.push(Open::Ignored),
                Item::Pop => self.close(stack.pop()),
                other => {
                    let before = items.get(..at - 1).unwrap_or_default();
                    self.item(other, (before, base));
                }
            }
        }
        while let Some(open) = stack.pop() {
            self.close(Some(open));
        }
    }

    fn close(&mut self, open: Option<Open>) {
        match open {
            Some(Open::Layer) => self.ctx.pop_layer(),
            Some(Open::Transform(t)) => {
                self.transform = t;
                self.ctx.set_transform(t);
            }
            Some(Open::Ignored) | None => {}
        }
    }

    /// Draws `group` apart, applies `effect` to its pixels and draws the result.
    fn effect(
        &mut self,
        effect: &Effect,
        group: &[Item],
        layers: usize,
        before: (&[Item], Affine),
    ) {
        let base = self.to_device();
        let sigma = match effect {
            Effect::Blur(radius) => finite(*radius).min(500.0) * mean_scale(base),
            Effect::Colors(_) | Effect::Mask(_) => 0.0,
        };
        #[allow(clippy::cast_possible_truncation)]
        let margin = (sigma * 3.0).ceil() as i64;
        let Some(drawn) = crate::bounds::bounds(group, base) else {
            return;
        };
        let drawn = Region {
            x0: drawn[0],
            y0: drawn[1],
            x1: drawn[2],
            y1: drawn[3],
        };
        // Everything that can reach the visible pixels, with room for the blur around it.
        let Some(region) = drawn
            .intersection(self.region.outset(margin))
            .map(|r| r.outset(margin))
        else {
            return;
        };
        let depth = self.depth + layers + 1;
        let under = self.under.map(|u| Under {
            items: before.0,
            base: before.1,
            below: Some(u),
            ..*u
        });
        let Some(mut pixmap) = draw(group, base, region, Color::CLEAR, depth, under.as_ref())
        else {
            return;
        };
        let (w, h) = (pixmap.width(), pixmap.height());
        match effect {
            Effect::Blur(_) => crate::effects::blur(
                pixmap.data_as_u8_slice_mut(),
                usize::from(w),
                usize::from(h),
                sigma,
            ),
            Effect::Colors(m) => crate::effects::color_matrix(pixmap.data_as_u8_slice_mut(), m),
            Effect::Mask(mask) => match draw(mask, base, region, Color::CLEAR, depth, None) {
                Some(mask) => {
                    crate::effects::mask(pixmap.data_as_u8_slice_mut(), mask.data_as_u8_slice());
                }
                None => return,
            },
        }
        pixmap.set_may_have_transparency(true);
        #[allow(clippy::cast_precision_loss)]
        let at = Affine::translate((
            (region.x0 - self.region.x0) as f64,
            (region.y0 - self.region.y0) as f64,
        ));
        self.ctx.set_transform(at);
        self.pixmap(
            pixmap,
            KRect::new(0.0, 0.0, f64::from(w), f64::from(h)),
            ImageQuality::Low,
        );
        self.ctx.set_transform(self.transform);
    }

    /// Sets a paint; a material becomes the picture of what is behind `area` (in points).
    fn set_paint(&mut self, paint: &Paint, area: KRect, before: (&[Item], Affine)) {
        if let Paint::Backdrop {
            blur,
            saturation,
            tint,
            opacity,
        } = paint
            && let Some((pixmap, place)) =
                self.backdrop(area, before, finite(*blur), *saturation, *tint, *opacity)
        {
            self.ctx.set_paint(VImage {
                image: ImageSource::Pixmap(Arc::new(pixmap)),
                sampler: ImageSampler::default().with_quality(ImageQuality::Medium),
            });
            self.ctx.set_paint_transform(place);
        } else {
            set_paint(&mut self.ctx, paint);
        }
    }

    /// The picture a material shows over `area`, and where it goes in points.
    fn backdrop(
        &self,
        area: KRect,
        before: (&[Item], Affine),
        blur: f32,
        saturation: f32,
        tint: Color,
        opacity: f32,
    ) -> Option<(Pixmap, Affine)> {
        let under = self.under?;
        let base = self.to_device();
        let sigma = f64::from(blur.min(500.0) * mean_scale(base));
        if base.determinant().abs() < 1e-9 || !area.is_finite() {
            return None;
        }
        // Everything below is drawn at `k` times its size.
        let k = (BACKDROP_SIGMA / sigma.max(0.01)).min(1.0);
        let shrink = Affine::scale(k);
        let mut lists = vec![(before.0, shrink * before.1)];
        let mut next = Some(under);
        while let Some(u) = next {
            lists.push((u.items, shrink * u.base));
            next = u.below;
        }
        lists.reverse();
        let cost = lists.iter().map(|(l, _)| l.len()).sum::<usize>();
        under.budget.set(under.budget.get().checked_sub(cost)?);
        let r = (shrink * base).transform_rect_bbox(area);
        #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        let region = {
            let margin = (sigma * k * 3.0).ceil();
            let screen = under.screen;
            Region {
                x0: (r.x0 - margin).clamp(-1e9, 1e9).floor() as i64,
                y0: (r.y0 - margin).clamp(-1e9, 1e9).floor() as i64,
                x1: (r.x1 + margin).clamp(-1e9, 1e9).ceil() as i64,
                y1: (r.y1 + margin).clamp(-1e9, 1e9).ceil() as i64,
            }
            .intersection(Region {
                x0: (screen.x0 as f64 * k).floor() as i64,
                y0: (screen.y0 as f64 * k).floor() as i64,
                x1: (screen.x1 as f64 * k).ceil() as i64,
                y1: (screen.y1 as f64 * k).ceil() as i64,
            })?
        };
        let mut pixmap = render(&lists, region, under.background, self.depth + 1, None)?;
        let (w, h) = (usize::from(pixmap.width()), usize::from(pixmap.height()));
        #[allow(clippy::cast_possible_truncation)]
        crate::effects::backdrop(
            pixmap.data_as_u8_slice_mut(),
            (w, h),
            (sigma * k) as f32,
            saturation,
            tint,
            unit(opacity),
        );
        pixmap.set_may_have_transparency(true);
        #[allow(clippy::cast_precision_loss)]
        let place = base.inverse()
            * Affine::scale(1.0 / k)
            * Affine::translate((region.x0 as f64, region.y0 as f64));
        Some((pixmap, place))
    }

    fn fill(&mut self, path: &BezPath, paint: &Paint, even_odd: bool, before: (&[Item], Affine)) {
        self.set_paint(paint, path.bounding_box(), before);
        if even_odd {
            self.ctx.set_fill_rule(vello_cpu::peniko::Fill::EvenOdd);
            self.ctx.fill_path(path);
            self.ctx.set_fill_rule(vello_cpu::peniko::Fill::NonZero);
        } else {
            self.ctx.fill_path(path);
        }
        self.ctx.reset_paint_transform();
    }

    /// Draws a command that opens no group; `before` are the ones it is drawn over.
    fn item(&mut self, item: &Item, before: (&[Item], Affine)) {
        match item {
            Item::Fill { shape, paint } => {
                if let Some(path) = shape_path(shape) {
                    self.fill(&path, paint, matches!(shape, Shape::EvenOdd(_)), before);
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
                        self.fill(&ring, paint, true, before);
                    } else if let Some(path) = shape_path(shape) {
                        // Open paths (lines): butt caps and miter joins, SwiftUI's defaults,
                        // which kurbo expands without trigonometry.
                        self.set_paint(paint, path.bounding_box().inflate(w, w), before);
                        self.ctx.set_stroke(
                            Stroke::new(w)
                                .with_caps(vello_cpu::kurbo::Cap::Butt)
                                .with_join(vello_cpu::kurbo::Join::Miter),
                        );
                        self.ctx.stroke_path(&path);
                    }
                }
            }
            Item::Glyphs { run, paint } => {
                draw_glyphs(&mut self.ctx, &mut self.resources, run, paint);
            }
            Item::Image { rect, image } => self.image(*rect, image, ImageQuality::Medium),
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
                    let [a, b, c2, d, ..] = self.transform.as_coeffs();
                    let aligned = b == 0.0 && c2 == 0.0 && (a - d).abs() < 1e-9;
                    let scale = mean_scale(self.transform);
                    if let Some((bounds, mask)) =
                        crate::shadow::shadow_image(*rect, radius, std_dev, *c, scale)
                    {
                        // Without a rotation the mask is on the pixel grid: nearest sampling
                        // copies it exactly.
                        let quality = if aligned {
                            ImageQuality::Low
                        } else {
                            ImageQuality::Medium
                        };
                        self.image(bounds, &Arc::new(mask), quality);
                    }
                }
            }
            Item::PushClip(_)
            | Item::PushOpacity(_)
            | Item::PushTransform(_)
            | Item::PushBlend(_)
            | Item::PushEffect(_)
            | Item::Pop => {}
        }
    }

    fn image(&mut self, rect: Rect, image: &Arc<Image>, quality: ImageQuality) {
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
        self.pixmap(pixmap, dest, quality);
    }

    fn pixmap(&mut self, pixmap: Pixmap, dest: KRect, quality: ImageQuality) {
        let sx = dest.width() / f64::from(pixmap.width().max(1));
        let sy = dest.height() / f64::from(pixmap.height().max(1));
        let brush = VImage {
            image: ImageSource::Pixmap(Arc::new(pixmap)),
            sampler: ImageSampler::default().with_quality(quality),
        };
        self.ctx.set_paint(brush);
        self.ctx.set_paint_transform(
            Affine::translate((dest.x0, dest.y0)) * Affine::scale_non_uniform(sx, sy),
        );
        self.ctx.fill_rect(&dest);
        self.ctx.reset_paint_transform();
    }
}

/// The rasterizer's mode for a `BlendMode`.
fn blend_mode(mode: Blend) -> BlendMode {
    let mix = |m: Mix| BlendMode::new(m, Compose::SrcOver);
    let compose = |c: Compose| BlendMode::new(Mix::Normal, c);
    match mode {
        Blend::Normal => mix(Mix::Normal),
        // `plusDarker` has no equivalent; multiplying darkens in the same way.
        Blend::Multiply | Blend::PlusDarker => mix(Mix::Multiply),
        Blend::Screen => mix(Mix::Screen),
        Blend::Overlay => mix(Mix::Overlay),
        Blend::Darken => mix(Mix::Darken),
        Blend::Lighten => mix(Mix::Lighten),
        Blend::ColorDodge => mix(Mix::ColorDodge),
        Blend::ColorBurn => mix(Mix::ColorBurn),
        Blend::SoftLight => mix(Mix::SoftLight),
        Blend::HardLight => mix(Mix::HardLight),
        Blend::Difference => mix(Mix::Difference),
        Blend::Exclusion => mix(Mix::Exclusion),
        Blend::Hue => mix(Mix::Hue),
        Blend::Saturation => mix(Mix::Saturation),
        Blend::Color => mix(Mix::Color),
        Blend::Luminosity => mix(Mix::Luminosity),
        Blend::SourceAtop => compose(Compose::SrcAtop),
        Blend::DestinationOver => compose(Compose::DestOver),
        Blend::DestinationOut => compose(Compose::DestOut),
        Blend::PlusLighter => compose(Compose::PlusLighter),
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
    ctx.reset_paint_transform();
    match paint {
        Paint::Solid(c) => ctx.set_paint(color(*c)),
        // Behind another material, or on text: its tint alone.
        Paint::Backdrop { tint, opacity, .. } => {
            ctx.set_paint(color(tint.with_opacity(unit(*opacity))));
        }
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
        Paint::Sweep {
            center,
            start,
            stops: s,
        } => {
            // One full turn from the positive x axis, turned to its start.
            let turn = affine(crate::Affine::rotate(*start).about(*center));
            ctx.set_paint(
                Gradient::new_sweep(pt(*center), 0.0, std::f32::consts::TAU)
                    .with_stops(stops(s).as_slice()),
            );
            ctx.set_paint_transform(turn);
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

fn draw_glyphs(ctx: &mut RenderContext, resources: &mut Resources, run: &GlyphRun, paint: &Paint) {
    if !run.size.is_finite() || run.size <= 0.0 || run.glyphs.is_empty() {
        return;
    }
    set_paint(ctx, paint);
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

/// The outline of a shape as path elements (what [`crate::Item::Fill`] fills).
#[must_use]
pub fn shape_outline(shape: &Shape) -> Vec<PathEl> {
    use vello_cpu::kurbo::PathEl as K;
    #[allow(clippy::cast_possible_truncation)]
    let p = |p: vello_cpu::kurbo::Point| Point::new(p.x as f32, p.y as f32);
    shape_path(shape).map_or_else(Vec::new, |path| {
        path.elements()
            .iter()
            .map(|e| match *e {
                K::MoveTo(a) => PathEl::MoveTo(p(a)),
                K::LineTo(a) => PathEl::LineTo(p(a)),
                K::QuadTo(c, a) => PathEl::QuadTo(p(c), p(a)),
                K::CurveTo(c, d, a) => PathEl::CurveTo(p(c), p(d), p(a)),
                K::ClosePath => PathEl::Close,
            })
            .collect()
    })
}
