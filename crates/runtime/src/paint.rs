//! From a laid-out [`ViewTree`] to a display list: text measurement for layout, then painting
//! in tree order (backgrounds before their base, overlays after).

use std::sync::Arc;

use swiftpeek_layout::{Measure, NodeId as LayoutId, Proposal, Rect, Size, Tree};
use swiftpeek_render::{
    Affine, Color, Effect, Glyph, GlyphRun, Item, Paint, PathEl, Point, Shape, Stop, shape_outline,
    stroke_outline,
};
use swiftpeek_text::{FontSpec, TextLayout, TextOptions, TextSpan, TextSystem};

use crate::tree::{Draw, Fill, NodeId, ShapeKind, TextDraw, ViewTree};

/// Draws a vector asset scaled to `f` (stretched like a resizable image), clipped to it;
/// with `tint`, every path in that style (a template). Strokes are flattened into lines
/// first: the rasterizer strokes lines without trigonometry (ADR-0008).
fn vector(
    items: &mut Vec<Item>,
    image: &swiftpeek_vector::VectorImage,
    tint: Option<&Fill>,
    f: Rect,
) {
    if image.width <= 0.0 || image.height <= 0.0 || f.width <= 0.0 || f.height <= 0.0 {
        return;
    }
    let sx = f.width / image.width;
    let sy = f.height / image.height;
    let map = |p: Point| Point::new(f.x + p.x * sx, f.y + p.y * sy);
    let map_el = |e: &PathEl| match *e {
        PathEl::MoveTo(p) => PathEl::MoveTo(map(p)),
        PathEl::LineTo(p) => PathEl::LineTo(map(p)),
        PathEl::QuadTo(a, p) => PathEl::QuadTo(map(a), map(p)),
        PathEl::CurveTo(a, b, p) => PathEl::CurveTo(map(a), map(b), map(p)),
        PathEl::Close => PathEl::Close,
    };
    let paint = |p: &Paint| -> Paint {
        if let Some(t) = tint {
            return paint_of(t, f);
        }
        match p {
            Paint::Solid(_) | Paint::Backdrop { .. } => p.clone(),
            Paint::Linear { start, end, stops } => Paint::Linear {
                start: map(*start),
                end: map(*end),
                stops: stops.clone(),
            },
            Paint::Radial {
                center,
                start_radius,
                end_radius,
                stops,
            } => {
                let k = (sx.abs() * sy.abs()).sqrt();
                Paint::Radial {
                    center: map(*center),
                    start_radius: start_radius * k,
                    end_radius: end_radius * k,
                    stops: stops.clone(),
                }
            }
            Paint::Sweep {
                center,
                start,
                stops,
            } => Paint::Sweep {
                center: map(*center),
                start: *start,
                stops: stops.clone(),
            },
        }
    };
    items.push(Item::PushClip(Shape::Rect(f)));
    for item in &image.items {
        match item {
            swiftpeek_vector::Item::Fill {
                path,
                paint: p,
                even_odd,
            } => {
                let els: Vec<PathEl> = path.iter().map(map_el).collect();
                items.push(Item::Fill {
                    shape: if *even_odd {
                        Shape::EvenOdd(els)
                    } else {
                        Shape::Path(els)
                    },
                    paint: paint(p),
                });
            }
            swiftpeek_vector::Item::Stroke {
                path,
                paint: p,
                width,
            } => {
                let els: Vec<PathEl> = path.iter().map(map_el).collect();
                items.push(Item::Stroke {
                    shape: Shape::Path(flatten(&els)),
                    paint: paint(p),
                    width: width * (sx.abs() * sy.abs()).sqrt(),
                });
            }
            swiftpeek_vector::Item::PushOpacity(o) => items.push(Item::PushOpacity(*o)),
            swiftpeek_vector::Item::Pop => items.push(Item::Pop),
        }
    }
    items.push(Item::Pop);
}

/// Size of a symbol inside the circle or square drawn around it.
const ENCLOSED_SCALE: f32 = 0.52;

/// The outline of a glyph drawn in the square of side `s` at `at`.
fn glyph_path(glyph: &swiftpeek_symbols::Glyph, at: Point, s: f32) -> Vec<PathEl> {
    let p = |x: f32, y: f32| Point::new(at.x + x * s, at.y + y * s);
    (glyph.elements())
        .map(|e| match e {
            swiftpeek_symbols::El::MoveTo(x, y) => PathEl::MoveTo(p(x, y)),
            swiftpeek_symbols::El::LineTo(x, y) => PathEl::LineTo(p(x, y)),
            swiftpeek_symbols::El::QuadTo(a, b, x, y) => PathEl::QuadTo(p(a, b), p(x, y)),
            swiftpeek_symbols::El::CurveTo(a, b, c, d, x, y) => {
                PathEl::CurveTo(p(a, b), p(c, d), p(x, y))
            }
            swiftpeek_symbols::El::Close => PathEl::Close,
        })
        .collect()
}

/// `path` with its curves replaced by lines (segments of about a quarter point).
pub(crate) fn flatten(path: &[PathEl]) -> Vec<PathEl> {
    let mut out = Vec::with_capacity(path.len());
    let mut cur = Point::new(0.0, 0.0);
    let mut start = cur;
    let dist = |a: Point, b: Point| ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt();
    let steps = |len: f32| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = (len * 4.0).ceil().clamp(1.0, 256.0) as usize;
        n
    };
    for e in path {
        match *e {
            PathEl::MoveTo(p) => {
                out.push(PathEl::MoveTo(p));
                cur = p;
                start = p;
            }
            PathEl::LineTo(p) => {
                out.push(PathEl::LineTo(p));
                cur = p;
            }
            PathEl::QuadTo(c, p) => {
                let n = steps(dist(cur, c) + dist(c, p));
                for i in 1..=n {
                    #[allow(clippy::cast_precision_loss)]
                    let t = i as f32 / n as f32;
                    let u = 1.0 - t;
                    out.push(PathEl::LineTo(Point::new(
                        u * u * cur.x + 2.0 * u * t * c.x + t * t * p.x,
                        u * u * cur.y + 2.0 * u * t * c.y + t * t * p.y,
                    )));
                }
                cur = p;
            }
            PathEl::CurveTo(a, b, p) => {
                let n = steps(dist(cur, a) + dist(a, b) + dist(b, p));
                for i in 1..=n {
                    #[allow(clippy::cast_precision_loss)]
                    let t = i as f32 / n as f32;
                    let u = 1.0 - t;
                    let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                    out.push(PathEl::LineTo(Point::new(
                        w0 * cur.x + w1 * a.x + w2 * b.x + w3 * p.x,
                        w0 * cur.y + w1 * a.y + w2 * b.y + w3 * p.y,
                    )));
                }
                cur = p;
            }
            PathEl::Close => {
                out.push(PathEl::Close);
                cur = start;
            }
        }
    }
    out
}

/// The layout tree mirroring a view tree (same node ids).
pub(crate) fn layout_tree(tree: &ViewTree) -> Tree {
    let mut t = Tree::new();
    for n in &tree.nodes {
        let mut node = swiftpeek_layout::Node::new(n.layout);
        node.children = n.children.clone();
        node.priority = n.priority;
        node.ignores_safe_area = n.ignores_safe_area;
        node.extends_content = n.extends_content;
        node.safe_region = n.safe_region;
        node.fill = n.fill;
        node.cell = n.cell;
        t.push(node);
    }
    t.grids.clone_from(&tree.grids);
    t
}

/// Leaf sizes: text through the text system, other leaves by their intrinsic size; custom
/// layouts through the interpreter.
pub(crate) struct Measurer<'a> {
    pub(crate) tree: &'a ViewTree,
    pub(crate) text: &'a mut TextSystem,
    pub(crate) scale: f32,
    /// The interpreter and the user `Layout` value of each custom layout node.
    pub(crate) layouts: Option<(
        &'a mut swiftpeek_interp::Interp,
        &'a std::collections::BTreeMap<NodeId, CustomLayout>,
    )>,
}

/// A custom `Layout` value and the `.layoutValue` pairs of each of its subviews.
pub(crate) type CustomLayout = (
    swiftpeek_interp::Value,
    Vec<Vec<(String, swiftpeek_interp::Value)>>,
);

/// Lays out `t` at `width`; when the paragraph is taller than `height`, keeps the lines that
/// fit (at least one) and truncates the rest with "…", like `Text` does in a short frame. A text
/// with a `minimumScaleFactor` first gets the largest font that needs no truncation, by steps of
/// one hundredth.
pub(crate) fn fit_text(
    text: &mut TextSystem,
    t: &TextDraw,
    width: Option<f32>,
    height: Option<f32>,
    scale: f32,
) -> Arc<TextLayout> {
    let full = fit_font(text, t, 1.0, (width, height), scale);
    if !full.truncated || t.min_scale >= 1.0 {
        return full;
    }
    let mut at = |hundredths: u16| {
        let by = f32::from(hundredths) / 100.0;
        fit_font(text, t, by, (width, height), scale)
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let mut lo = (t.min_scale * 100.0).round().clamp(1.0, 100.0) as u16;
    let mut best = at(lo);
    if best.truncated {
        return best;
    }
    // Invariant: `lo` fits, `hi` does not.
    let mut hi = 100;
    while hi > lo + 1 {
        let mid = lo.midpoint(hi);
        let l = at(mid);
        if l.truncated {
            hi = mid;
        } else {
            lo = mid;
            best = l;
        }
    }
    best
}

/// The plates of the flags that `l`, drawn at `origin` with `paint`, has as letters.
pub(crate) fn badges(l: &TextLayout, origin: Point, paint: &Paint) -> Vec<Item> {
    let mut out = Vec::new();
    for b in &l.badges {
        out.push(Item::PushOpacity(swiftpeek_text::Badge::OPACITY));
        out.push(Item::Fill {
            shape: Shape::RoundedRect {
                rect: Rect::new(origin.x + b.x, origin.y + b.y, b.width, b.height),
                radius: b.radius,
                continuous: true,
            },
            paint: paint.clone(),
        });
        out.push(Item::Pop);
    }
    out
}

fn fit_font(
    text: &mut TextSystem,
    t: &TextDraw,
    by: f32,
    (width, height): (Option<f32>, Option<f32>),
    scale: f32,
) -> Arc<TextLayout> {
    let options = |line_limit| TextOptions {
        max_width: width,
        line_limit,
        align: t.align,
    };
    let scaled = |font: &FontSpec| {
        let mut font = *font;
        if by < 1.0 {
            font.size *= by;
            font.tracking *= by;
            font.line_spacing *= by;
            font.line_height = font.line_height.map(|h| h * by);
        }
        font
    };
    let font = scaled(&t.font);
    let spans: Vec<TextSpan> = (t.runs.iter())
        .map(|r| TextSpan {
            end: r.end,
            font: scaled(&r.font),
        })
        .collect();
    let l = text.layout_spans(&t.text, &font, &spans, options(t.line_limit));
    let slack = 1.0 / scale.max(1.0);
    if let Some(h) = height.filter(|h| h.is_finite())
        && l.lines > 1
        && l.height > h + slack
        && l.line_pitch > 0.0
    {
        // (fit − 1) × pitch + line height ≤ h.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let fit = if spans.is_empty() {
            ((h + slack - l.line_height) / l.line_pitch + 1.0).floor() as usize
        } else {
            l.bottoms.iter().take_while(|b| **b <= h + slack).count()
        }
        .max(1);
        if fit < l.lines {
            return text.layout_spans(&t.text, &font, &spans, options(Some(fit)));
        }
    }
    l
}

impl Measurer<'_> {
    fn ceil_px(&self, v: f32) -> f32 {
        (v * self.scale - 1e-3).ceil().max(0.0) / self.scale
    }
}

impl Measure for Measurer<'_> {
    fn measure(&mut self, node: LayoutId, p: Proposal) -> Size {
        let Some(n) = self.tree.get(node) else {
            return Size::ZERO;
        };
        match &n.draw {
            Draw::Text(t) => {
                let l = fit_text(self.text, t, p.width, p.height, self.scale);
                Size::new(self.ceil_px(l.width), self.ceil_px(l.height))
            }
            _ => n.intrinsic.unwrap_or(Size::ZERO),
        }
    }

    fn baselines(&mut self, node: LayoutId, size: Size) -> Option<(f32, f32)> {
        let n = self.tree.get(node)?;
        match &n.draw {
            Draw::Text(t) => {
                let width = size.width + 1.0 / self.scale + 0.01;
                let l = fit_text(self.text, t, Some(width), Some(size.height), self.scale);
                Some((l.first_baseline, l.last_baseline))
            }
            Draw::Symbol { baseline, .. } => {
                let b = size.height * (1.0 - baseline.clamp(0.0, 1.0));
                Some((b, b))
            }
            _ => None,
        }
    }

    fn is_text(&mut self, node: LayoutId) -> bool {
        self.tree
            .get(node)
            .is_some_and(|n| matches!(n.draw, Draw::Text(_)))
    }

    fn custom(
        &mut self,
        node: LayoutId,
        proposal: Proposal,
        place_in: Option<Size>,
        known: &[swiftpeek_layout::Known],
    ) -> Option<swiftpeek_layout::CustomAnswer> {
        use swiftpeek_interp::geometry::Answer;
        let count = self.tree.get(node)?.children.len();
        let (interp, layouts) = self.layouts.as_mut()?;
        let (layout, values) = layouts.get(&node)?;
        let conv = |p: Proposal| (p.width.map(f64::from), p.height.map(f64::from));
        let back = |v: Option<f64>| v.map(|x| x as f32);
        let answers = known
            .iter()
            .map(|&(index, q, s)| Answer {
                index,
                proposal: conv(q),
                size: (f64::from(s.width), f64::from(s.height)),
            })
            .collect();
        let out = interp.run_layout(
            layout,
            count,
            conv(proposal),
            place_in.map(|s| (f64::from(s.width), f64::from(s.height))),
            answers,
            values,
        );
        Some(swiftpeek_layout::CustomAnswer {
            size: out.size.map(|(w, h)| Size::new(w as f32, h as f32)),
            needs: out
                .needs
                .into_iter()
                .map(|(i, (w, h))| (i, Proposal::new(back(w), back(h))))
                .collect(),
            places: out
                .places
                .into_iter()
                .map(|pl| swiftpeek_layout::CustomPlace {
                    index: pl.index,
                    at: Point::new(pl.at.0 as f32, pl.at.1 as f32),
                    anchor: (pl.anchor.0 as f32, pl.anchor.1 as f32),
                    proposal: Proposal::new(back(pl.proposal.0), back(pl.proposal.1)),
                })
                .collect(),
        })
    }
}

/// Paints a laid-out tree.
pub(crate) struct Painter<'a> {
    pub(crate) tree: &'a ViewTree,
    pub(crate) frames: &'a [Rect],
    pub(crate) text: &'a mut TextSystem,
    pub(crate) scale: f32,
    pub(crate) items: Vec<Item>,
    pub(crate) unmapped_symbols: Vec<String>,
    /// `(requested, drawn)` for names drawn with a related mapped name.
    pub(crate) approximated_symbols: Vec<(String, String)>,
    /// Bottoms of the safe areas around the node being painted, each with how far down a
    /// vertical scroll view that reaches it shows its content: to the screen edge, under the
    /// home indicator and under the views of `.safeAreaInset(edge: .bottom)`.
    pub(crate) bottoms: Vec<(f32, f32)>,
    /// Text nodes drawn truncated (a line limit or a frame too short for the paragraph).
    pub(crate) truncated: Vec<NodeId>,
    /// The node being painted is laid out right to left (switches, sliders and progress
    /// bars are drawn mirrored).
    pub(crate) rtl: bool,
}

/// Standard deviation of the blur of a `Material`, in points, and how much it saturates what
/// shows through: chosen by eye, Apple publishes no figure.
const MATERIAL_BLUR: f32 = 22.0;
const MATERIAL_SATURATION: f32 = 1.8;

/// A render paint for a fill over `frame`.
pub(crate) fn paint_of(fill: &Fill, frame: Rect) -> Paint {
    let at = |u: crate::tree::UnitPoint| {
        Point::new(frame.x + u.x * frame.width, frame.y + u.y * frame.height)
    };
    let stops = |s: &[(f32, Color)]| {
        s.iter()
            .map(|(o, c)| Stop {
                offset: *o,
                color: *c,
            })
            .collect::<Vec<_>>()
    };
    match fill {
        Fill::Color(c) => Paint::Solid(*c),
        Fill::Material { tint, opacity } => Paint::Backdrop {
            blur: MATERIAL_BLUR,
            saturation: MATERIAL_SATURATION,
            tint: *tint,
            opacity: *opacity,
        },
        Fill::Linear {
            stops: s,
            start,
            end,
        } => Paint::Linear {
            start: at(*start),
            end: at(*end),
            stops: stops(s),
        },
        Fill::Radial {
            stops: s,
            center,
            start_radius,
            end_radius,
        } => Paint::Radial {
            center: at(*center),
            start_radius: *start_radius,
            end_radius: *end_radius,
            stops: stops(s),
        },
        Fill::Angular {
            stops: s,
            center,
            start,
            end,
        } => {
            let (start, s) = full_turn(s, *start, *end);
            Paint::Sweep {
                center: at(*center),
                start,
                stops: stops(&s),
            }
        }
    }
}

/// An angular gradient between two angles (in turns) as one over the full turn from its start:
/// the rest of the turn takes the last color, then the first one, half each (SwiftUI).
fn full_turn(stops: &[(f32, Color)], start: f32, end: f32) -> (f32, Vec<(f32, Color)>) {
    let (start, end) = if start.is_finite() && end.is_finite() {
        (start, end)
    } else {
        (0.0, 1.0)
    };
    let arc = end - start;
    if arc == 0.0 || arc.abs() >= 1.0 {
        return (start, stops.to_vec());
    }
    // Counterclockwise: the same colors from the other end.
    let (start, mut out): (f32, Vec<(f32, Color)>) = if arc > 0.0 {
        (start, stops.iter().map(|(o, c)| (o * arc, *c)).collect())
    } else {
        let s = stops.iter().rev();
        (end, s.map(|(o, c)| ((1.0 - o) * -arc, *c)).collect())
    };
    if let (Some(&(_, first)), Some(&(_, last))) = (out.first(), out.last()) {
        let middle = f32::midpoint(arc.abs(), 1.0);
        out.extend([
            (arc.abs(), last),
            (middle, last),
            (middle, first),
            (1.0, first),
        ]);
    }
    (start, out)
}

/// The rectangle of a circle (largest centred square) or an ellipse (the frame) in `f`.
fn ellipse_rect(circle: bool, f: Rect) -> Rect {
    if !circle {
        return f;
    }
    let d = f.width.min(f.height);
    Rect::new(f.x + (f.width - d) / 2.0, f.y + (f.height - d) / 2.0, d, d)
}

/// The four quarter-arc cubics of the ellipse in `r`, clockwise from its trailing point
/// (the same outline the rasterizer draws for `Shape::Ellipse`).
fn ellipse_quarters(r: Rect) -> [[Point; 4]; 4] {
    let (cx, cy) = (r.x + r.width / 2.0, r.y + r.height / 2.0);
    let (rx, ry) = (r.width / 2.0, r.height / 2.0);
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    let p = Point::new;
    [
        [
            p(cx + rx, cy),
            p(cx + rx, cy + ky),
            p(cx + kx, cy + ry),
            p(cx, cy + ry),
        ],
        [
            p(cx, cy + ry),
            p(cx - kx, cy + ry),
            p(cx - rx, cy + ky),
            p(cx - rx, cy),
        ],
        [
            p(cx - rx, cy),
            p(cx - rx, cy - ky),
            p(cx - kx, cy - ry),
            p(cx, cy - ry),
        ],
        [
            p(cx, cy - ry),
            p(cx + kx, cy - ry),
            p(cx + rx, cy - ky),
            p(cx + rx, cy),
        ],
    ]
}

fn lerp(a: Point, b: Point, t: f32) -> Point {
    Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

/// The part `t0…t1` of a cubic (de Casteljau; no trigonometry, so rendering stays
/// deterministic across platforms).
fn sub_cubic(c: [Point; 4], t0: f32, t1: f32) -> [Point; 4] {
    let split_after = |c: [Point; 4], t: f32| {
        let [p0, p1, p2, p3] = c;
        let (a, b, d) = (lerp(p0, p1, t), lerp(p1, p2, t), lerp(p2, p3, t));
        let (e, g) = (lerp(a, b, t), lerp(b, d, t));
        let m = lerp(e, g, t);
        [m, g, d, p3]
    };
    let split_before = |c: [Point; 4], t: f32| {
        let [p0, p1, p2, p3] = c;
        let (a, b, d) = (lerp(p0, p1, t), lerp(p1, p2, t), lerp(p2, p3, t));
        let (e, g) = (lerp(a, b, t), lerp(b, d, t));
        [p0, a, e, lerp(e, g, t)]
    };
    let tail = split_after(c, t0);
    let rel = if t0 < 1.0 {
        (t1 - t0) / (1.0 - t0)
    } else {
        0.0
    };
    split_before(tail, rel.clamp(0.0, 1.0))
}

/// The open path of the outline of the ellipse in `r` between the fractions `from` and `to`
/// (a quarter of the outline per Bézier segment, its parameter standing for the angle), its
/// start moved by `turns` quarter turns clockwise.
pub(crate) fn arc_path(r: Rect, from: f32, to: f32, turns: u8) -> Vec<PathEl> {
    let quarters = ellipse_quarters(r);
    let (s0, s1) = (from.clamp(0.0, 1.0) * 4.0, to.clamp(0.0, 1.0) * 4.0);
    let mut els = Vec::new();
    if s1 - s0 <= f32::EPSILON {
        return els;
    }
    for q in 0u8..4 {
        let (lo, hi) = (f32::from(q), f32::from(q) + 1.0);
        let (a, b) = (s0.max(lo), s1.min(hi));
        if b <= a {
            continue;
        }
        let Some(cubic) = quarters.get(usize::from((q + turns) % 4)).copied() else {
            continue;
        };
        let [p0, p1, p2, p3] = sub_cubic(cubic, a - lo, b - lo);
        if els.is_empty() {
            els.push(PathEl::MoveTo(p0));
        }
        els.push(PathEl::CurveTo(p1, p2, p3));
    }
    els
}

/// The two end points of an arc path (round caps).
fn path_ends(els: &[PathEl]) -> Option<(Point, Point)> {
    let start = match els.first()? {
        PathEl::MoveTo(p) => *p,
        _ => return None,
    };
    let end = match els.last()? {
        PathEl::CurveTo(_, _, p) | PathEl::LineTo(p) | PathEl::QuadTo(_, p) => *p,
        PathEl::MoveTo(p) => *p,
        PathEl::Close => start,
    };
    Some((start, end))
}

/// The render shape of a view shape in `f` (its box for a [`ShapeKind::Path`], see
/// [`Painter::shape`]).
pub(crate) fn shape_in(shape: ShapeKind, f: Rect) -> Shape {
    match shape {
        ShapeKind::Path(_) => Shape::Rect(f),
        ShapeKind::Rect => Shape::Rect(f),
        ShapeKind::RoundedRect { radius, continuous } => Shape::RoundedRect {
            rect: f,
            radius,
            continuous,
        },
        ShapeKind::Circle => {
            let d = f.width.min(f.height);
            Shape::Ellipse(Rect::new(
                f.x + (f.width - d) / 2.0,
                f.y + (f.height - d) / 2.0,
                d,
                d,
            ))
        }
        ShapeKind::Ellipse => Shape::Ellipse(f),
        ShapeKind::Arc {
            circle,
            from,
            to,
            turns,
            ..
        } => Shape::Path(arc_path(ellipse_rect(circle, f), from, to, turns)),
        ShapeKind::Capsule => Shape::RoundedRect {
            rect: f,
            radius: f.width.min(f.height) / 2.0,
            continuous: false,
        },
    }
}

impl<'a> Painter<'a> {
    pub(crate) fn new(
        tree: &'a ViewTree,
        frames: &'a [Rect],
        text: &'a mut TextSystem,
        screen: &swiftpeek_layout::Screen,
    ) -> Self {
        Self {
            tree,
            frames,
            text,
            scale: screen.scale,
            items: Vec::new(),
            unmapped_symbols: Vec::new(),
            approximated_symbols: Vec::new(),
            bottoms: vec![(screen.safe_area.max_y(), screen.size.height)],
            truncated: Vec::new(),
            rtl: false,
        }
    }
}

impl Painter<'_> {
    fn frame(&self, id: NodeId) -> Rect {
        self.frames.get(id).copied().unwrap_or_default()
    }

    /// How far down a scroll view that ends at `y` shows its content, when that is further.
    fn shown_bottom(&self, y: f32) -> Option<f32> {
        let at = |(bottom, _): &&(f32, f32)| (bottom - y).abs() < 0.5;
        self.bottoms.iter().rev().find(at).map(|b| b.1)
    }

    /// The safe area that a `.safeAreaInset(edge: .bottom)` leaves its content: its bottom and
    /// how far down scrolled content shows, behind the inset.
    fn under_inset(&self, id: NodeId) -> Option<(f32, f32)> {
        let n = self.tree.get(id)?;
        let bottom = |p: &(String, String)| p.0 == "edge" && p.1 == "bottom";
        if n.name != ".safeAreaInset" || !n.props.iter().any(bottom) {
            return None;
        }
        let end = self.frame(id).max_y();
        let content = self.frame(*n.children.first()?).max_y();
        Some((content, self.shown_bottom(end).unwrap_or(end)))
    }

    /// The render shape of a view shape in `f`.
    fn shape(&self, shape: ShapeKind, f: Rect) -> Shape {
        let ShapeKind::Path(i) = shape else {
            return shape_in(shape, f);
        };
        let Some(p) = self.tree.paths.get(i) else {
            return Shape::Path(Vec::new());
        };
        // Drawn in a frame of another size (a scroll view's clip): stretched to it.
        let k = |a: f32, b: f32| if b > 0.0 { a / b } else { 1.0 };
        let place = Affine::scale(k(f.width, p.size.width), k(f.height, p.size.height))
            .then(Affine::translate(f.x, f.y));
        let els = p.elements.iter().map(|e| place.el(*e)).collect();
        if p.even_odd {
            Shape::EvenOdd(els)
        } else {
            Shape::Path(els)
        }
    }

    /// Takes the commands drawn since `start` by the nodes `ids`.
    fn aside(&mut self, ids: &[NodeId], depth: usize) -> Vec<Item> {
        let start = self.items.len();
        for &id in ids {
            self.paint(id, depth);
        }
        self.items.split_off(start)
    }

    /// Paints node `id` and its subtree.
    pub(crate) fn paint(&mut self, id: NodeId, depth: usize) {
        let outer = self.rtl;
        if let Some(rtl) = self.tree.get(id).and_then(|n| n.rtl) {
            self.rtl = rtl;
        }
        let bottoms = self.bottoms.len();
        if let Some(under) = self.under_inset(id) {
            self.bottoms.push(under);
        }
        self.paint_node(id, depth);
        self.bottoms.truncate(bottoms);
        self.rtl = outer;
    }

    fn paint_node(&mut self, id: NodeId, depth: usize) {
        let Some(n) = self.tree.get(id) else {
            return;
        };
        if depth > 400 {
            return;
        }
        let f = self.frame(id);
        let mut pops = 0;
        let start = self.items.len();
        let mut scale = None;
        match &n.draw {
            Draw::Hidden => return,
            Draw::Scale { x, y, anchor } => {
                if *x == 0.0 || *y == 0.0 {
                    return;
                }
                let a = Point::new(f.x + anchor.0 * f.width, f.y + anchor.1 * f.height);
                scale = Some(ScaleAbout { x: *x, y: *y, a });
            }
            Draw::Opacity(o) => {
                if o.is_nan() || *o <= 0.0 {
                    return;
                }
                if *o < 1.0 {
                    self.items.push(Item::PushOpacity(*o));
                    pops += 1;
                }
            }
            Draw::Clip(shape) => {
                let mut clip = f;
                if let swiftpeek_layout::Kind::Scroll { vertical: true, .. } = n.layout
                    && let Some(bottom) = self.shown_bottom(f.max_y())
                {
                    clip.height = (bottom - f.y).max(f.height);
                }
                let clip = self.shape(*shape, clip);
                self.items.push(Item::PushClip(clip));
                pops += 1;
            }
            Draw::Transform { matrix, anchor } => {
                let a = Point::new(f.x + anchor.0 * f.width, f.y + anchor.1 * f.height);
                self.items.push(Item::PushTransform(matrix.about(a)));
                pops += 1;
            }
            Draw::Blur(radius) => {
                if *radius > 0.0 {
                    self.items.push(Item::PushEffect(Effect::Blur(*radius)));
                    pops += 1;
                }
            }
            Draw::Colors(m) => {
                self.items.push(Item::PushEffect(Effect::Colors(**m)));
                pops += 1;
            }
            Draw::Blend(mode) => {
                self.items.push(Item::PushBlend(*mode));
                pops += 1;
            }
            Draw::Mask => {
                let Some((&content, masks)) = n.children.split_first() else {
                    return;
                };
                let mask = self.aside(masks, depth + 1);
                self.items.push(Item::PushEffect(Effect::Mask(mask)));
                self.paint(content, depth + 1);
                self.items.push(Item::Pop);
                return;
            }
            Draw::Shadows {
                color,
                radius,
                x,
                y,
            } => {
                let shadow = crate::shadows::Shadow {
                    color: *color,
                    radius: *radius,
                    x: *x,
                    y: *y,
                };
                let drawn = self.aside(&n.children, depth + 1);
                self.items.extend(crate::shadows::cast(drawn, shadow));
                return;
            }
            Draw::Shadow {
                color,
                radius,
                x,
                y,
            } => {
                let r = self.shadow_radius(id, f);
                if color.a > 0.0 {
                    self.items.push(Item::Shadow {
                        rect: f.offset(*x, *y),
                        radius: r,
                        blur: *radius,
                        color: *color,
                    });
                }
            }
            Draw::Text(t) => {
                if self.text(t, f) {
                    self.truncated.push(id);
                }
            }
            Draw::Shape {
                shape,
                fill,
                stroke,
                style: line,
            } => {
                if let Some(fill) = fill {
                    let shape = self.shape(*shape, f);
                    self.items.push(Item::Fill {
                        shape,
                        paint: paint_of(fill, f),
                    });
                }
                if let Some((style, width, inset)) = stroke {
                    let r = if *inset {
                        Rect::new(
                            f.x + width / 2.0,
                            f.y + width / 2.0,
                            (f.width - width).max(0.0),
                            (f.height - width).max(0.0),
                        )
                    } else {
                        f
                    };
                    let outline = self.shape(*shape, r);
                    // Curves, dashes, round joins: the outline of the line, filled.
                    let line = match (line, shape) {
                        (Some(l), _) => Some((**l).clone()),
                        (None, ShapeKind::Path(_)) => {
                            Some(swiftpeek_render::StrokeStyle::new(*width))
                        }
                        (None, _) => None,
                    };
                    if let Some(line) = line {
                        self.items.push(Item::Fill {
                            shape: Shape::Path(stroke_outline(&shape_outline(&outline), &line)),
                            paint: paint_of(style, f),
                        });
                    } else {
                        // Round caps: a disc of the line width at each end of an open arc.
                        if let ShapeKind::Arc {
                            round_caps: true, ..
                        } = shape
                            && let Shape::Path(els) = &outline
                            && let Some((a, b)) = path_ends(els)
                        {
                            for p in [a, b] {
                                self.items.push(Item::Fill {
                                    shape: Shape::Ellipse(Rect::new(
                                        p.x - width / 2.0,
                                        p.y - width / 2.0,
                                        *width,
                                        *width,
                                    )),
                                    paint: paint_of(style, f),
                                });
                            }
                        }
                        self.items.push(Item::Stroke {
                            shape: outline,
                            paint: paint_of(style, f),
                            width: *width,
                        });
                    }
                }
            }
            Draw::Image { image } => match self.tree.images.get(*image) {
                Some(crate::tree::ImageDraw::Raster { image, .. }) => {
                    self.items.push(Item::Image {
                        rect: f,
                        image: Arc::clone(image),
                    });
                }
                Some(crate::tree::ImageDraw::Vector { image, tint }) => {
                    let (image, tint) = (Arc::clone(image), tint.clone());
                    vector(&mut self.items, &image, tint.as_ref(), f);
                }
                None => {}
            },
            Draw::Symbol {
                name, fill, weight, ..
            } => self.symbol(name, fill, *weight, f),
            Draw::Divider(c) => self.items.push(Item::Fill {
                shape: Shape::Rect(f),
                paint: Paint::Solid(*c),
            }),
            Draw::Switch {
                on,
                tint,
                off,
                track,
                knob,
            } => {
                self.switch(*on, (*tint, *off), *track, *knob, f);
                self.mirror_from(start, f);
            }
            Draw::Slider {
                fraction,
                tint,
                track,
                knob,
                thickness,
            } => {
                self.slider(*fraction, (*tint, *track), *knob, *thickness, f);
                self.mirror_from(start, f);
            }
            Draw::Progress {
                fraction,
                tint,
                track,
            } => {
                self.progress(*fraction, *tint, *track, f);
                self.mirror_from(start, f);
            }
            Draw::Spinner { color } => self.spinner(*color, f),
            Draw::Ring {
                fraction,
                tint,
                track,
                width,
                open,
            } => {
                if *open {
                    self.open_ring(*fraction, *tint, *width, f);
                } else {
                    self.ring(*fraction, *tint, *track, *width, f);
                }
            }
            Draw::Placeholder { label, dark } => self.placeholder(label, *dark, f),
            Draw::Chart(c) => crate::chart::paint_chart(self, c, f),
            Draw::Canvas(i) => {
                if let Some(items) = self.tree.drawings.get(*i) {
                    self.items.push(Item::PushClip(Shape::Rect(f)));
                    self.items
                        .push(Item::PushTransform(Affine::translate(f.x, f.y)));
                    self.items.extend(items.iter().cloned());
                    self.items.extend([Item::Pop, Item::Pop]);
                }
            }
            Draw::None => {}
        }
        let children = &n.children;
        match n.layout {
            swiftpeek_layout::Kind::Background { .. } => {
                for &c in children.iter().skip(1) {
                    self.paint(c, depth + 1);
                }
                if let Some(&base) = children.first() {
                    self.paint(base, depth + 1);
                }
            }
            _ => {
                for c in self.tree.painted(children) {
                    self.paint(c, depth + 1);
                }
            }
        }
        if let Some(s) = scale
            && let Some(items) = self.items.get_mut(start..)
        {
            for item in items {
                s.item(item);
            }
        }
        for _ in 0..pops {
            self.items.push(Item::Pop);
        }
    }

    /// Right to left: mirrors the commands drawn since `start` about the centre of `f` (a
    /// switch is on when its knob is on the left, a slider fills from the right).
    fn mirror_from(&mut self, start: usize, f: Rect) {
        if !self.rtl {
            return;
        }
        let m = ScaleAbout {
            x: -1.0,
            y: 1.0,
            a: Point::new(f.x + f.width / 2.0, f.y),
        };
        if let Some(items) = self.items.get_mut(start..) {
            for item in items {
                m.item(item);
            }
        }
    }

    /// Corner radius of the first shape under a shadow (its silhouette).
    fn shadow_radius(&self, id: NodeId, f: Rect) -> f32 {
        let mut cur = Some(id);
        let mut steps = 0;
        while let Some(i) = cur {
            let Some(n) = self.tree.get(i) else { break };
            steps += 1;
            if steps > 32 {
                break;
            }
            match &n.draw {
                Draw::Shape { shape, .. } | Draw::Clip(shape) => {
                    return match shape {
                        ShapeKind::RoundedRect { radius, .. } => *radius,
                        ShapeKind::Capsule
                        | ShapeKind::Circle
                        | ShapeKind::Ellipse
                        | ShapeKind::Arc { .. } => f.width.min(f.height) / 2.0,
                        ShapeKind::Rect | ShapeKind::Path(_) => 0.0,
                    };
                }
                _ => {}
            }
            cur = match n.layout {
                swiftpeek_layout::Kind::Background { .. } => n.children.get(1).copied(),
                _ => n.children.first().copied(),
            };
        }
        0.0
    }

    /// Draws a paragraph; `true` if it had to be truncated.
    pub(crate) fn text(&mut self, t: &TextDraw, f: Rect) -> bool {
        let width = f.width + 1.0 / self.scale + 0.01;
        let l = fit_text(self.text, t, Some(width), Some(f.height), self.scale);
        let paint = paint_of(&t.fill, f);
        // Lines narrower than the frame (frame wider than the text) follow the alignment.
        let dx = match t.align {
            swiftpeek_text::TextAlign::Leading => 0.0,
            swiftpeek_text::TextAlign::Center => ((f.width - l.width) / 2.0).max(0.0),
            swiftpeek_text::TextAlign::Trailing => (f.width - l.width).max(0.0),
        };
        let paints: Vec<Paint> = t.runs.iter().map(|r| paint_of(&r.fill, f)).collect();
        for s in &l.spans {
            if let Some(r) = t.runs.get(s.span)
                && let Some(fill) = &r.background
            {
                let top = f.y + s.baseline - r.font.size * swiftpeek_text::SF_ASCENT;
                let height = r.font.size * swiftpeek_text::SF_LINE_HEIGHT;
                self.items.push(Item::Fill {
                    shape: Shape::Rect(Rect::new(f.x + dx + s.x, top, s.width, height)),
                    paint: paint_of(fill, f),
                });
            }
        }
        self.items
            .extend(badges(&l, Point::new(f.x + dx, f.y), &paint));
        for run in &l.runs {
            let paint = paints.get(run.span).unwrap_or(&paint);
            self.items.push(Item::Glyphs {
                run: GlyphRun {
                    font: run.font.clone(),
                    size: run.size,
                    coords: run.coords.clone(),
                    skew: run.skew,
                    color: run.color,
                    glyphs: run
                        .glyphs
                        .iter()
                        .map(|g| Glyph {
                            id: g.id,
                            x: f.x + dx + g.x,
                            y: f.y + g.y,
                        })
                        .collect(),
                },
                paint: paint.clone(),
            });
        }
        if !t.runs.is_empty() {
            self.run_lines(t, &l, &paints, Point::new(f.x + dx, f.y), f);
            return l.truncated;
        }
        let thickness = (t.font.size / 17.0).max(1.0 / self.scale);
        for (on, fill, pattern, dy) in [
            (t.underline, &t.line_fills[0], t.line_patterns[0], 2.0),
            (
                t.strikethrough,
                &t.line_fills[1],
                t.line_patterns[1],
                -t.font.size * 0.3,
            ),
        ] {
            if !on {
                continue;
            }
            let paint = fill
                .as_ref()
                .map_or_else(|| paint.clone(), |c| paint_of(c, f));
            let mut y = f.y + l.first_baseline + dy;
            for (x, width) in &l.extents {
                let line = Rect::new(f.x + dx + x, y, *width, thickness);
                self.text_line(line, pattern, &paint);
                y += l.line_pitch;
            }
        }
        l.truncated
    }

    /// An underline or a strikethrough: whole, or cut into dots and dashes.
    fn text_line(&mut self, line: Rect, pattern: crate::tree::LinePattern, paint: &Paint) {
        let end = line.x + line.width;
        let mut mark = |x: f32, width: f32| {
            self.items.push(Item::Fill {
                shape: Shape::Rect(Rect::new(x, line.y, width, line.height)),
                paint: paint.clone(),
            });
        };
        if pattern.lengths().is_empty() {
            return mark(line.x, line.width);
        }
        let mut x = line.x;
        // A line of text is never that long; the bound keeps odd sizes harmless.
        for (i, length) in pattern.lengths().iter().cycle().take(4096).enumerate() {
            let length = length * line.height;
            if x >= end || length <= 0.0 {
                break;
            }
            if i % 2 == 0 {
                mark(x, length.min(end - x));
            }
            x += length;
        }
    }

    /// The underlines and strikethroughs of the parts of a paragraph drawn at `origin`.
    fn run_lines(
        &mut self,
        t: &TextDraw,
        l: &TextLayout,
        paints: &[Paint],
        origin: Point,
        f: Rect,
    ) {
        for s in &l.spans {
            let (Some(r), Some(paint)) = (t.runs.get(s.span), paints.get(s.span)) else {
                continue;
            };
            let thickness = (r.font.size / 17.0).max(1.0 / self.scale);
            for (on, fill, pattern, dy) in [
                (r.underline, &r.line_fills[0], r.line_patterns[0], 2.0),
                (
                    r.strikethrough,
                    &r.line_fills[1],
                    r.line_patterns[1],
                    -r.font.size * 0.3,
                ),
            ] {
                if on {
                    let y = origin.y + s.baseline + dy;
                    let paint = fill
                        .as_ref()
                        .map_or_else(|| paint.clone(), |c| paint_of(c, f));
                    let line = Rect::new(origin.x + s.x, y, s.width, thickness);
                    self.text_line(line, pattern, &paint);
                }
            }
        }
    }

    /// An SF Symbol: the mapped open-source glyph (`crates/symbols`) scaled into the frame,
    /// or a neutral glyph when the name is not mapped. The frame has the SF Symbol's measured
    /// proportions (ADR-0019) while a Phosphor / Lucide glyph is drawn in a square box whose
    /// dominant dimension it fills, so the box is the frame's longer side, centred.
    fn symbol(&mut self, name: &str, fill: &Fill, weight: f32, f: Rect) {
        let paint = paint_of(fill, f);
        let s = f.width.max(f.height);
        let cx = f.x + f.width / 2.0;
        let cy = f.y + f.height / 2.0;
        if let Some(sym) = swiftpeek_symbols::resolve(name, weight >= 590.0) {
            if let swiftpeek_symbols::Match::Approximate(used) = sym.matched
                && !self.approximated_symbols.iter().any(|(u, _)| u == name)
            {
                self.approximated_symbols
                    .push((name.to_owned(), used.to_owned()));
            }
            let x0 = cx - s / 2.0;
            let y0 = cy - s / 2.0;
            let els = match sym.enclosure {
                None => glyph_path(&sym.glyph, Point::new(x0, y0), s),
                Some(around) => {
                    let inner = s * ENCLOSED_SCALE;
                    let at = Point::new(cx - inner / 2.0, cy - inner / 2.0);
                    let mark = glyph_path(&sym.glyph, at, inner);
                    let mut shape = glyph_path(&around.glyph, Point::new(x0, y0), s);
                    if around.filled {
                        crate::boolean::combine(&shape, &mark, crate::boolean::Boolean::Subtracting)
                    } else {
                        shape.extend(mark);
                        shape
                    }
                }
            };
            self.items.push(Item::Fill {
                shape: Shape::Path(els),
                paint,
            });
            return;
        }
        if !self.unmapped_symbols.iter().any(|u| u == name) {
            self.unmapped_symbols.push(name.to_owned());
        }
        let w = (s * 0.09 * (weight / 400.0).clamp(0.5, 2.2)).max(1.0 / self.scale);
        let h = s * 0.36;
        let r = Rect::new(cx - h * 1.05, cy - h * 1.05, h * 2.1, h * 2.1);
        let shape = Shape::RoundedRect {
            rect: r,
            radius: h * 0.55,
            continuous: true,
        };
        let dot = Rect::new(cx - h * 0.28, cy - h * 0.28, h * 0.56, h * 0.56);
        self.items.push(Item::Fill {
            shape: Shape::Ellipse(dot),
            paint: paint.clone(),
        });
        self.items.push(Item::Stroke {
            shape,
            paint,
            width: w,
        });
    }

    fn switch(
        &mut self,
        on: bool,
        (tint, off): (Color, Color),
        size: (f32, f32),
        knob_w: f32,
        f: Rect,
    ) {
        let (w, h) = size;
        let track = Rect::new(
            f.x + (f.width - w).max(0.0) / 2.0,
            f.y + (f.height - h).max(0.0) / 2.0,
            w.min(f.width),
            h.min(f.height),
        );
        self.items.push(Item::Fill {
            shape: Shape::RoundedRect {
                rect: track,
                radius: track.height / 2.0,
                continuous: false,
            },
            paint: Paint::Solid(if on { tint } else { off }),
        });
        let d = (track.height - 4.0).max(0.0);
        let kw = knob_w.max(d).min((track.width - 4.0).max(0.0));
        let x = if on {
            track.max_x() - 2.0 - kw
        } else {
            track.x + 2.0
        };
        let knob = Rect::new(x, track.y + 2.0, kw, d);
        self.knob(knob, 3.0, 8.0, 0.15);
    }

    /// A white knob with a soft shadow: a circle, or a pill when wider than high.
    fn knob(&mut self, knob: Rect, dy: f32, blur: f32, alpha: f32) {
        let r = knob.height / 2.0;
        self.items.push(Item::Shadow {
            rect: knob.offset(0.0, dy),
            radius: r,
            blur,
            color: Color::rgba(0.0, 0.0, 0.0, alpha),
        });
        let shape = if knob.width > knob.height {
            Shape::RoundedRect {
                rect: knob,
                radius: r,
                continuous: false,
            }
        } else {
            Shape::Ellipse(knob)
        };
        self.items.push(Item::Fill {
            shape,
            paint: Paint::Solid(Color::WHITE),
        });
    }

    /// A slider: a track filled up to the knob, and a white knob (circle or pill) with a shadow.
    fn slider(
        &mut self,
        fraction: f32,
        (tint, track): (Color, Color),
        knob: (f32, f32),
        thickness: f32,
        f: Rect,
    ) {
        let fraction = clamp_unit(fraction);
        let d = knob.0.min(f.width).max(0.0);
        let kh = knob.1.min(f.height).max(0.0);
        let h = thickness.min(f.height);
        let y = f.y + (f.height - h) / 2.0;
        let travel = (f.width - d).max(0.0);
        let knob_x = f.x + travel * fraction;
        let center = knob_x + d / 2.0;
        let bar = Rect::new(f.x, y, f.width.max(0.0), h);
        self.items.push(Item::Fill {
            shape: Shape::RoundedRect {
                rect: bar,
                radius: h / 2.0,
                continuous: false,
            },
            paint: Paint::Solid(track),
        });
        let filled = Rect::new(f.x, y, (center - f.x).max(0.0), h);
        if filled.width > 0.0 {
            self.items.push(Item::Fill {
                shape: Shape::RoundedRect {
                    rect: filled,
                    radius: h / 2.0,
                    continuous: false,
                },
                paint: Paint::Solid(tint),
            });
        }
        let knob = Rect::new(knob_x, f.y + (f.height - kh) / 2.0, d, kh);
        self.knob(knob, 2.0, 6.0, 0.18);
    }

    /// A linear progress bar: a rounded track and its filled part.
    fn progress(&mut self, fraction: f32, tint: Color, track: Color, f: Rect) {
        let fraction = clamp_unit(fraction);
        let r = f.height.min(f.width).max(0.0) / 2.0;
        self.items.push(Item::Fill {
            shape: Shape::RoundedRect {
                rect: f,
                radius: r,
                continuous: false,
            },
            paint: Paint::Solid(track),
        });
        let w = f.width * fraction;
        if w > 0.0 {
            self.items.push(Item::Fill {
                shape: Shape::RoundedRect {
                    rect: Rect::new(f.x, f.y, w, f.height),
                    radius: r.min(w / 2.0),
                    continuous: false,
                },
                paint: Paint::Solid(tint),
            });
        }
    }

    /// The indeterminate activity indicator: 8 rounded spokes fading clockwise.
    fn spinner(&mut self, color: Color, f: Rect) {
        let s = f.width.min(f.height);
        if s <= 0.0 {
            return;
        }
        let (cx, cy) = (f.x + f.width / 2.0, f.y + f.height / 2.0);
        let inner = s * 0.24;
        let outer = s * 0.48;
        let half = s * 0.045;
        // Unit vectors every 45 degrees, from the top clockwise (no trigonometry).
        const H: f32 = std::f32::consts::FRAC_1_SQRT_2;
        const DIRS: [(f32, f32); 8] = [
            (0.0, -1.0),
            (H, -H),
            (1.0, 0.0),
            (H, H),
            (0.0, 1.0),
            (-H, H),
            (-1.0, 0.0),
            (-H, -H),
        ];
        for (i, &(dx, dy)) in DIRS.iter().enumerate() {
            // The leading spoke (top) is darkest; the others fade behind it.
            #[allow(clippy::cast_precision_loss)]
            let alpha = 1.0 - (i as f32) * 0.1;
            let a = Point::new(cx + dx * inner, cy + dy * inner);
            let b = Point::new(cx + dx * outer, cy + dy * outer);
            self.items.push(Item::Fill {
                shape: Shape::Path(stadium(a, b, half)),
                paint: Paint::Solid(color.with_opacity(color.a * alpha.max(0.2))),
            });
        }
    }

    /// A circular gauge: the track ring and the filled arc (clockwise from the top) with round
    /// ends, filled as closed paths built from deterministic Béziers.
    /// A ring open over a quarter turn at the bottom, cut around a dot at `fraction`.
    fn open_ring(&mut self, fraction: f32, tint: Color, width: f32, f: Rect) {
        let s = f.width.min(f.height);
        let w = width.min(s / 2.0).max(0.0);
        if s <= 0.0 || w <= 0.0 {
            return;
        }
        let center = Point::new(f.x + f.width / 2.0, f.y + f.height / 2.0);
        let r = (s - w) / 2.0;
        // In turns, clockwise from the top.
        let (start, turn) = (0.625, 0.75);
        let value = start + turn * clamp_unit(fraction);
        let round = |turns: f32| on_circle(center, r, turns).0;
        // The room of the dot, and of the round ends around it.
        let gap = w * 1.4 / (std::f32::consts::TAU * r.max(1.0));
        for (from, to) in [(start, value - gap), (value + gap, start + turn)] {
            if to <= from {
                continue;
            }
            let steps = 48_u8;
            let path: Vec<PathEl> = (0..=steps)
                .map(|i| {
                    let a = from + (to - from) * f32::from(i) / f32::from(steps);
                    let p = round(a);
                    if i == 0 {
                        PathEl::MoveTo(p)
                    } else {
                        PathEl::LineTo(p)
                    }
                })
                .collect();
            let style = swiftpeek_render::StrokeStyle {
                cap: swiftpeek_render::Cap::Round,
                join: swiftpeek_render::Join::Round,
                ..swiftpeek_render::StrokeStyle::new(w)
            };
            self.items.push(Item::Fill {
                shape: Shape::Path(stroke_outline(&path, &style)),
                paint: Paint::Solid(tint),
            });
        }
        let dot = round(value);
        let d = w * 0.62;
        self.items.push(Item::Fill {
            shape: Shape::Ellipse(Rect::new(dot.x - d, dot.y - d, 2.0 * d, 2.0 * d)),
            paint: Paint::Solid(tint),
        });
    }

    fn ring(&mut self, fraction: f32, tint: Color, track: Color, width: f32, f: Rect) {
        let s = f.width.min(f.height);
        let w = width.min(s / 2.0).max(0.0);
        if s <= 0.0 || w <= 0.0 {
            return;
        }
        let (cx, cy) = (f.x + f.width / 2.0, f.y + f.height / 2.0);
        let r = (s - w) / 2.0;
        self.items.push(Item::Stroke {
            shape: Shape::Ellipse(Rect::new(cx - r, cy - r, 2.0 * r, 2.0 * r)),
            paint: Paint::Solid(track),
            width: w,
        });
        let fraction = clamp_unit(fraction);
        if fraction <= 0.0 {
            return;
        }
        if fraction >= 1.0 {
            self.items.push(Item::Stroke {
                shape: Shape::Ellipse(Rect::new(cx - r, cy - r, 2.0 * r, 2.0 * r)),
                paint: Paint::Solid(tint),
                width: w,
            });
            return;
        }
        let path = arc_band(Point::new(cx, cy), r, w / 2.0, fraction);
        self.items.push(Item::Fill {
            shape: Shape::Path(path),
            paint: Paint::Solid(tint),
        });
    }

    fn placeholder(&mut self, label: &str, dark: bool, f: Rect) {
        if f.width <= 0.0 || f.height <= 0.0 {
            return;
        }
        let (bg, line, fg) = if dark {
            (
                Color::rgb8(0x2C, 0x2C, 0x2E, 1.0),
                Color::rgb8(0x48, 0x48, 0x4A, 1.0),
                Color::rgb8(235, 235, 245, 0.6),
            )
        } else {
            (
                Color::rgb8(0xE5, 0xE5, 0xEA, 1.0),
                Color::rgb8(0xC7, 0xC7, 0xCC, 1.0),
                Color::rgb8(60, 60, 67, 0.6),
            )
        };
        self.items.push(Item::PushClip(Shape::Rect(f)));
        self.items.push(Item::Fill {
            shape: Shape::Rect(f),
            paint: Paint::Solid(bg),
        });
        self.items.push(Item::Stroke {
            shape: Shape::Path(vec![
                PathEl::MoveTo(Point::new(f.x, f.y)),
                PathEl::LineTo(Point::new(f.max_x(), f.max_y())),
                PathEl::MoveTo(Point::new(f.max_x(), f.y)),
                PathEl::LineTo(Point::new(f.x, f.max_y())),
            ]),
            paint: Paint::Solid(line),
            width: 1.0,
        });
        self.items.push(Item::Stroke {
            shape: Shape::Rect(Rect::new(
                f.x + 0.5,
                f.y + 0.5,
                f.width - 1.0,
                f.height - 1.0,
            )),
            paint: Paint::Solid(line),
            width: 1.0,
        });
        if f.width > 24.0 && f.height > 14.0 && !label.is_empty() {
            let spec = swiftpeek_text::style_spec(swiftpeek_text::TextStyle::Caption);
            let l = self.text.layout(
                label,
                &spec,
                TextOptions {
                    max_width: Some(f.width - 8.0),
                    line_limit: Some(2),
                    align: swiftpeek_text::TextAlign::Center,
                },
            );
            let ox = f.x + (f.width - l.width) / 2.0;
            let oy = f.y + (f.height - l.height) / 2.0;
            let pad = Rect::new(ox - 4.0, oy - 2.0, l.width + 8.0, l.height + 4.0);
            self.items.push(Item::Fill {
                shape: Shape::RoundedRect {
                    rect: pad,
                    radius: 4.0,
                    continuous: true,
                },
                paint: Paint::Solid(bg),
            });
            self.items
                .extend(badges(&l, Point::new(ox, oy), &Paint::Solid(line)));
            for run in &l.runs {
                self.items.push(Item::Glyphs {
                    run: GlyphRun {
                        font: run.font.clone(),
                        size: run.size,
                        coords: run.coords.clone(),
                        skew: run.skew,
                        color: run.color,
                        glyphs: run
                            .glyphs
                            .iter()
                            .map(|g| Glyph {
                                id: g.id,
                                x: ox + g.x,
                                y: oy + g.y,
                            })
                            .collect(),
                    },
                    paint: Paint::Solid(fg),
                });
            }
        }
        self.items.push(Item::Pop);
    }
}

/// `v` clamped to 0…1 (NaN is 0).
fn clamp_unit(v: f32) -> f32 {
    if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) }
}

/// Bézier constant of a quarter circle.
const KAPPA: f32 = 0.552_284_8;

/// A filled stadium (a thick segment with round ends) from `a` to `b`, half-width `h`.
fn stadium(a: Point, b: Point, h: f32) -> Vec<PathEl> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = (dx * dx + dy * dy).sqrt();
    if len <= f32::EPSILON || h <= 0.0 {
        return Vec::new();
    }
    let (ux, uy) = (dx / len, dy / len);
    let (nx, ny) = (-uy * h, ux * h);
    let (ex, ey) = (ux * h, uy * h);
    let k = KAPPA;
    let pt = |x: f32, y: f32| Point::new(x, y);
    vec![
        PathEl::MoveTo(pt(a.x + nx, a.y + ny)),
        PathEl::LineTo(pt(b.x + nx, b.y + ny)),
        PathEl::CurveTo(
            pt(b.x + nx + ex * k, b.y + ny + ey * k),
            pt(b.x + ex + nx * k, b.y + ey + ny * k),
            pt(b.x + ex, b.y + ey),
        ),
        PathEl::CurveTo(
            pt(b.x + ex - nx * k, b.y + ey - ny * k),
            pt(b.x - nx + ex * k, b.y - ny + ey * k),
            pt(b.x - nx, b.y - ny),
        ),
        PathEl::LineTo(pt(a.x - nx, a.y - ny)),
        PathEl::CurveTo(
            pt(a.x - nx - ex * k, a.y - ny - ey * k),
            pt(a.x - ex - nx * k, a.y - ey - ny * k),
            pt(a.x - ex, a.y - ey),
        ),
        PathEl::CurveTo(
            pt(a.x - ex + nx * k, a.y - ey + ny * k),
            pt(a.x + nx - ex * k, a.y + ny - ey * k),
            pt(a.x + nx, a.y + ny),
        ),
        PathEl::Close,
    ]
}

/// The point at `turns` (clockwise from the top) on the circle of radius `r` around `c`, and
/// the unit tangent there (direction of increasing turns).
pub(crate) fn on_circle(c: Point, r: f32, turns: f32) -> (Point, (f32, f32)) {
    let (sin, cos) = swiftpeek_render::sin_cos_turns(turns);
    // Screen y grows downward: clockwise from the top is (sin, -cos).
    (Point::new(c.x + r * sin, c.y - r * cos), (cos, sin))
}

/// Appends a circular arc from `t0` to `t1` turns (either direction) as cubic segments of at
/// most a quarter turn each; the current point must be at `t0`.
pub(crate) fn arc_to(els: &mut Vec<PathEl>, c: Point, r: f32, t0: f32, t1: f32) {
    let span = t1 - t0;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = ((span.abs() * 4.0).ceil() as usize).clamp(1, 8);
    #[allow(clippy::cast_precision_loss)]
    let step = span / n as f32;
    // Control distance: 4/3 · tan(θ/4) · r, θ = step in radians (tan from sin/cos).
    let (s4, c4) = swiftpeek_render::sin_cos_turns(step / 4.0);
    let k = if c4.abs() > f32::EPSILON {
        4.0 / 3.0 * (s4 / c4) * r
    } else {
        0.0
    };
    for i in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let a = t0 + step * i as f32;
        let b = a + step;
        let (p0, d0) = on_circle(c, r, a);
        let (p1, d1) = on_circle(c, r, b);
        els.push(PathEl::CurveTo(
            Point::new(p0.x + d0.0 * k, p0.y + d0.1 * k),
            Point::new(p1.x - d1.0 * k, p1.y - d1.1 * k),
            p1,
        ));
    }
}

/// A band of half-width `h` along the circle of radius `r` from the top clockwise to
/// `fraction` turns, with round ends.
fn arc_band(c: Point, r: f32, h: f32, fraction: f32) -> Vec<PathEl> {
    let mut els = Vec::new();
    let ro = r + h;
    let ri = (r - h).max(0.0);
    let (start, _) = on_circle(c, ro, 0.0);
    els.push(PathEl::MoveTo(start));
    arc_to(&mut els, c, ro, 0.0, fraction);
    // Round end: a half circle of radius h around the end point, outer to inner.
    let (end_mid, _) = on_circle(c, r, fraction);
    arc_to(&mut els, end_mid, h, fraction, fraction + 0.5);
    arc_to(&mut els, c, ri, fraction, 0.0);
    // Round start: a half circle around the top point, inner to outer.
    let (start_mid, _) = on_circle(c, r, 0.0);
    arc_to(&mut els, start_mid, h, 0.5, 1.0);
    els.push(PathEl::Close);
    els
}

/// A `scaleEffect`: factors and the anchor point (absolute).
#[derive(Debug, Clone, Copy)]
struct ScaleAbout {
    x: f32,
    y: f32,
    a: Point,
}

impl ScaleAbout {
    fn point(self, p: Point) -> Point {
        Point::new(
            self.a.x + (p.x - self.a.x) * self.x,
            self.a.y + (p.y - self.a.y) * self.y,
        )
    }

    /// Lengths (line widths, radii, blur): the mean factor.
    fn len(self, l: f32) -> f32 {
        l * (self.x.abs() * self.y.abs()).sqrt()
    }

    fn rect(self, r: Rect) -> Rect {
        let p = self.point(Point::new(r.x, r.y));
        let q = self.point(Point::new(r.max_x(), r.max_y()));
        Rect::new(
            p.x.min(q.x),
            p.y.min(q.y),
            (q.x - p.x).abs(),
            (q.y - p.y).abs(),
        )
    }

    fn shape(self, s: &mut Shape) {
        match s {
            Shape::Rect(r) | Shape::Ellipse(r) => *r = self.rect(*r),
            Shape::RoundedRect { rect, radius, .. } => {
                *rect = self.rect(*rect);
                *radius *= self.x.abs().min(self.y.abs());
            }
            Shape::Path(els) | Shape::EvenOdd(els) => {
                for e in els {
                    *e = match *e {
                        PathEl::MoveTo(p) => PathEl::MoveTo(self.point(p)),
                        PathEl::LineTo(p) => PathEl::LineTo(self.point(p)),
                        PathEl::QuadTo(c, p) => PathEl::QuadTo(self.point(c), self.point(p)),
                        PathEl::CurveTo(c, d, p) => {
                            PathEl::CurveTo(self.point(c), self.point(d), self.point(p))
                        }
                        PathEl::Close => PathEl::Close,
                    };
                }
            }
        }
    }

    fn paint(self, p: &mut Paint) {
        match p {
            Paint::Solid(_) => {}
            Paint::Backdrop { blur, .. } => *blur = self.len(*blur),
            Paint::Linear { start, end, .. } => {
                *start = self.point(*start);
                *end = self.point(*end);
            }
            Paint::Radial {
                center,
                start_radius,
                end_radius,
                ..
            } => {
                *center = self.point(*center);
                *start_radius = self.len(*start_radius);
                *end_radius = self.len(*end_radius);
            }
            Paint::Sweep { center, .. } => *center = self.point(*center),
        }
    }

    /// Scales a drawing command in place (glyphs keep their aspect: their size takes the
    /// mean factor).
    fn item(self, item: &mut Item) {
        match item {
            Item::Fill { shape, paint } => {
                self.shape(shape);
                self.paint(paint);
            }
            Item::Stroke {
                shape,
                paint,
                width,
            } => {
                self.shape(shape);
                self.paint(paint);
                *width = self.len(*width);
            }
            Item::Glyphs { run, paint } => {
                run.size = self.len(run.size);
                for g in &mut run.glyphs {
                    let p = self.point(Point::new(g.x, g.y));
                    g.x = p.x;
                    g.y = p.y;
                }
                self.paint(paint);
            }
            Item::Image { rect, .. } => *rect = self.rect(*rect),
            Item::Shadow {
                rect, radius, blur, ..
            } => {
                *rect = self.rect(*rect);
                *radius = self.len(*radius);
                *blur = self.len(*blur);
            }
            Item::PushClip(shape) => self.shape(shape),
            // The same transform, seen from the scaled plane.
            Item::PushTransform(t) => {
                let s = Affine::scale(self.x, self.y).about(self.a);
                if let Some(back) = s.inverse() {
                    *t = back.then(*t).then(s);
                }
            }
            Item::PushEffect(Effect::Blur(r)) => *r = self.len(*r),
            Item::PushEffect(Effect::Contrast { area, .. }) => *area = self.rect(*area),
            Item::PushEffect(Effect::Shadow { blur, x, y, .. }) => {
                *blur = self.len(*blur);
                (*x, *y) = (*x * self.x, *y * self.y);
            }
            Item::PushEffect(Effect::Mask(items)) => {
                for item in items {
                    self.item(item);
                }
            }
            Item::PushEffect(Effect::Colors(_))
            | Item::PushOpacity(_)
            | Item::PushBlend(_)
            | Item::Pop => {}
        }
    }
}
