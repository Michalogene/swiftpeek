//! Outlines of the shapes that are not one of the built-in kinds: `Path`, the `Shape`s of the
//! project (their `path(in:)`), and shapes trimmed, rotated, scaled, inset or transformed.
//!
//! Such a shape is registered while the tree is built ([`ShapeKind::Path`]) and its outline is
//! computed once the view has its frame ([`Builder::resolve_shapes`], ADR-0032). `Path` is
//! written in Swift (the interpreter prelude): a list of elements this module turns into path
//! elements; arcs, ellipses and nested shapes stay symbolic until then.

use swiftpeek_interp::geometry::{self, point_of, rect_of, size_of, unit_point_of};
use swiftpeek_interp::value::NativeValue;
use swiftpeek_interp::{Interp, Value};
use swiftpeek_layout::{Point, Rect};
use swiftpeek_render::{
    Affine, Cap, Join, PathEl, Shape, StrokeStyle, shape_outline, stroke_outline, trim_path,
    uneven_outline,
};

use crate::build::{Builder, Env};
use crate::paint::{arc_to, on_circle, shape_in};
use crate::style::{self, arg_f, native, number};
use crate::tree::{Draw, NodeId, PathShape, ShapeKind};

/// Deepest nesting of shapes (a path that contains itself).
const MAX_DEPTH: usize = 32;
/// Most elements of one outline.
const MAX_ELEMENTS: usize = 200_000;

/// A shape waiting for the frame of its view.
#[derive(Debug, Clone)]
pub(crate) struct PendingShape {
    pub(crate) value: Value,
    /// The container (`containerShape`) of a `ContainerRelativeShape`.
    container: Option<std::rc::Rc<Container>>,
}

/// The shape set by `.containerShape(_:)` and the node whose frame it has.
#[derive(Debug, Clone)]
pub(crate) struct Container {
    pub(crate) shape: Value,
    pub(crate) node: NodeId,
}

/// `true` if `v` is a shape the project or the prelude declares.
pub(crate) fn is_user_shape(interp: &Interp, v: &Value) -> bool {
    matches!(v, Value::Struct(_) | Value::Object(_) | Value::Enum(_))
        && interp.conforms_to(v, "Shape")
}

/// Members of a shape that make another shape of it.
fn reshapes(member: &str) -> bool {
    matches!(
        member,
        "trim" | "rotation" | "inset" | "scale" | "size" | "transform" | "offset" | "strokedPath"
    ) || crate::boolean::Boolean::named(member).is_some()
}

impl Builder<'_> {
    /// The shape `v` stands for: one of the built-in kinds, or a [`ShapeKind::Path`] whose
    /// outline is computed after the layout. `None` when `v` is not a shape.
    pub(crate) fn shape_of(&mut self, v: &Value, env: &Env) -> Option<ShapeKind> {
        if is_user_shape(self.interp, v) {
            return Some(self.register_shape(v.clone(), env));
        }
        let n = native(v)?;
        if n.member.as_ref() != "init"
            && let Some(recv) = n.recv.as_ref()
        {
            let base = self.shape_of(recv, env)?;
            if !reshapes(&n.member) {
                // A styled shape (`Circle().fill(.red)`) used as a shape.
                return Some(base);
            }
            return Some(self.register_shape(v.clone(), env));
        }
        match &*n.ty {
            "AnyShape" => {
                let inner = n.args.first().map(|(_, a)| a.clone())?;
                self.shape_of(&inner, env)
            }
            "ContainerRelativeShape" => Some(match &env.container {
                Some(_) => self.register_shape(v.clone(), env),
                None => ShapeKind::Rect,
            }),
            _ => {
                if uneven_radii(n).is_some_and(|r| r.iter().any(|x| *x != r[0])) {
                    return Some(self.register_shape(v.clone(), env));
                }
                style::shape(v)
            }
        }
    }

    /// Registers a shape whose outline needs the frame of its view.
    pub(crate) fn register_shape(&mut self, value: Value, env: &Env) -> ShapeKind {
        self.shapes.push(PendingShape {
            value,
            container: env.container.clone(),
        });
        self.tree.paths.push(PathShape::default());
        ShapeKind::Path(self.tree.paths.len() - 1)
    }

    /// `shape` inset by `by` points on every side.
    pub(crate) fn inset_shape(&mut self, shape: ShapeKind, by: f32, env: &Env) -> ShapeKind {
        let ShapeKind::Path(i) = shape else {
            return shape;
        };
        let Some(p) = self.shapes.get(i).cloned() else {
            return shape;
        };
        let inset = Value::native(
            "Shape",
            "inset",
            Some(p.value),
            vec![("amount".into(), Value::Double(f64::from(by)))],
        );
        self.register_shape(inset, env)
    }

    /// Computes the outlines of the shapes of the tree, for the frames of their nodes.
    pub(crate) fn resolve_shapes(&mut self, frames: &[Rect]) {
        if self.shapes.is_empty() {
            return;
        }
        let mut done = vec![false; self.shapes.len()];
        for id in 0..self.tree.nodes.len() {
            let Some(i) = self.tree.nodes.get(id).and_then(|n| match n.draw {
                Draw::Shape {
                    shape: ShapeKind::Path(i),
                    ..
                }
                | Draw::Clip(ShapeKind::Path(i)) => Some(i),
                _ => None,
            }) else {
                continue;
            };
            let frame = frames.get(id).copied().unwrap_or_default();
            let size = frame.size();
            let seen = done.get(i).copied().unwrap_or(true);
            if seen && self.tree.paths.get(i).is_some_and(|p| p.size == size) {
                continue;
            }
            let Some(p) = self.shapes.get(i).cloned() else {
                continue;
            };
            let container = p.container.as_ref().map(|c| {
                let outer = frames.get(c.node).copied().unwrap_or(frame);
                (&c.shape, outer, frame)
            });
            let elements = Outliner {
                interp: &mut *self.interp,
                container,
            }
            .shape(&p.value, Rect::new(0.0, 0.0, size.width, size.height), 0);
            let even_odd = self.tree.paths.get(i).is_some_and(|p| p.even_odd);
            let path = PathShape {
                elements,
                size,
                even_odd,
            };
            if !seen {
                if let Some(d) = done.get_mut(i) {
                    *d = true;
                }
                if let Some(slot) = self.tree.paths.get_mut(i) {
                    *slot = path;
                }
                continue;
            }
            // The same shape in a frame of another size.
            self.tree.paths.push(path);
            let new = ShapeKind::Path(self.tree.paths.len() - 1);
            if let Some(n) = self.tree.nodes.get_mut(id) {
                match &mut n.draw {
                    Draw::Shape { shape, .. } | Draw::Clip(shape) => *shape = new,
                    _ => {}
                }
            }
        }
    }
}

/// Turns shape values into outlines.
pub(crate) struct Outliner<'a> {
    pub(crate) interp: &'a mut Interp,
    /// The container shape, its frame and the frame of the view drawn.
    pub(crate) container: Option<(&'a Value, Rect, Rect)>,
}

impl Outliner<'_> {
    /// The outline of shape `v` in `r`.
    pub(crate) fn shape(&mut self, v: &Value, r: Rect, depth: usize) -> Vec<PathEl> {
        if depth > MAX_DEPTH {
            return Vec::new();
        }
        if let Some(elements) = path_elements(v) {
            return self.path(&elements, depth);
        }
        if is_user_shape(self.interp, v) {
            let rect = geometry::rect_value(
                f64::from(r.x),
                f64::from(r.y),
                f64::from(r.width),
                f64::from(r.height),
            );
            let p = self.interp.call_method(v, "path", vec![("in", rect)]);
            return match path_elements(&p) {
                Some(elements) => self.path(&elements, depth),
                // `Rectangle().path(in: rect).subtracting(notches)`
                None if native(&p).is_some() => self.shape(&p, r, depth + 1),
                None => Vec::new(),
            };
        }
        let Some(n) = native(v) else {
            return Vec::new();
        };
        if n.member.as_ref() != "init"
            && let Some(recv) = n.recv.as_ref()
        {
            return self.reshaped(n, recv, r, depth);
        }
        match &*n.ty {
            "AnyShape" => match n.args.first() {
                Some((_, inner)) => self.shape(&inner.clone(), r, depth + 1),
                None => Vec::new(),
            },
            "ContainerRelativeShape" => self.container_relative(r, depth),
            _ => {
                if let Some(radii) = uneven_radii(n) {
                    return uneven_outline(r, radii, is_continuous(n));
                }
                style::shape(v).map_or_else(Vec::new, |s| shape_outline(&shape_in(s, r)))
            }
        }
    }

    /// A member of a shape that makes another shape of it.
    fn reshaped(&mut self, n: &NativeValue, recv: &Value, r: Rect, depth: usize) -> Vec<PathEl> {
        let first = n.args.first().map(|(_, a)| a);
        if let (Some(op), Some(other)) = (crate::boolean::Boolean::named(&n.member), first) {
            let a = self.shape(recv, r, depth + 1);
            let b = self.shape(other, r, depth + 1);
            return crate::boolean::combine(&a, &b, op);
        }
        let anchor = n
            .arg("anchor")
            .and_then(unit_point_of)
            .unwrap_or((0.5, 0.5));
        let at = Point::new(
            r.x + anchor.0 as f32 * r.width,
            r.y + anchor.1 as f32 * r.height,
        );
        let transform = match &*n.member {
            "trim" => {
                let arg = |names: [&str; 2]| names.iter().find_map(|k| n.arg(k)).and_then(number);
                let from = arg(["startFraction", "from"]).unwrap_or(0.0);
                let to = arg(["endFraction", "to"]).unwrap_or(1.0);
                return trim_path(&self.shape(recv, r, depth + 1), from, to);
            }
            "inset" => {
                let by = first.and_then(number).unwrap_or(0.0);
                return self.inset(recv, by, r, depth);
            }
            "size" => {
                let (w, h) = first.and_then(size_of).unwrap_or_else(|| {
                    let side = |k: &str, d: f32| f64::from(arg_f(n, k).unwrap_or(d));
                    (side("width", r.width), side("height", r.height))
                });
                let r = Rect::new(r.x, r.y, w as f32, h as f32);
                return self.shape(recv, r, depth + 1);
            }
            "strokedPath" => {
                let line = first.and_then(stroke_style).unwrap_or_default();
                return stroke_outline(&self.shape(recv, r, depth + 1), &line);
            }
            "rotation" => {
                Affine::rotate(first.and_then(style::angle_turns).unwrap_or(0.0)).about(at)
            }
            "scale" => {
                let (x, y) = match first {
                    Some(v) => match number(v) {
                        Some(s) if n.arg("x").is_none() && n.arg("y").is_none() => (s, s),
                        _ => match size_of(v) {
                            Some((w, h)) => (w as f32, h as f32),
                            None => (arg_f(n, "x").unwrap_or(1.0), arg_f(n, "y").unwrap_or(1.0)),
                        },
                    },
                    None => (1.0, 1.0),
                };
                Affine::scale(x, y).about(at)
            }
            "offset" => {
                let (x, y) = first
                    .and_then(|v| size_of(v).or_else(|| point_of(v)))
                    .map_or_else(
                        || (arg_f(n, "x").unwrap_or(0.0), arg_f(n, "y").unwrap_or(0.0)),
                        |(x, y)| (x as f32, y as f32),
                    );
                Affine::translate(x, y)
            }
            "transform" => first
                .and_then(|v| affine_of(self.interp, v))
                .unwrap_or_default(),
            _ => Affine::IDENTITY,
        };
        self.shape(recv, r, depth + 1)
            .into_iter()
            .map(|e| transform.el(e))
            .collect()
    }

    /// `shape.inset(by:)`: the shape in a smaller rectangle, rounded corners staying
    /// concentric.
    fn inset(&mut self, v: &Value, by: f32, r: Rect, depth: usize) -> Vec<PathEl> {
        if self.interp.has_member(v, "inset") {
            let by = Value::Double(f64::from(by));
            let inset = self.interp.call_method(v, "inset", vec![("by", by)]);
            return self.shape(&inset, r, depth + 1);
        }
        let inner = Rect::new(
            r.x + by,
            r.y + by,
            (r.width - by * 2.0).max(0.0),
            (r.height - by * 2.0).max(0.0),
        );
        if let Some(n) = native(v)
            && (n.recv.is_none() || n.member.as_ref() == "init")
        {
            if let Some(radii) = uneven_radii(n) {
                let radii = radii.map(|x| (x - by).max(0.0));
                return uneven_outline(inner, radii, is_continuous(n));
            }
            if let Some(ShapeKind::RoundedRect { radius, continuous }) = style::shape(v) {
                let kind = ShapeKind::RoundedRect {
                    radius: (radius - by).max(0.0),
                    continuous,
                };
                return shape_outline(&shape_in(kind, inner));
            }
        }
        self.shape(v, inner, depth + 1)
    }

    /// `ContainerRelativeShape`: the shape of the container, its corners concentric with the
    /// container's at this distance from its edge.
    fn container_relative(&mut self, r: Rect, depth: usize) -> Vec<PathEl> {
        let Some((shape, outer, frame)) = self.container else {
            return shape_outline(&Shape::Rect(r));
        };
        let shape = shape.clone();
        let gap = (frame.x - outer.x)
            .min(frame.y - outer.y)
            .min(outer.max_x() - frame.max_x())
            .min(outer.max_y() - frame.max_y())
            .max(0.0);
        let grown = Rect::new(
            r.x - gap,
            r.y - gap,
            r.width + gap * 2.0,
            r.height + gap * 2.0,
        );
        self.inset(&shape, gap, grown, depth + 1)
    }

    /// The outline of the elements of a prelude `Path`.
    fn path(&mut self, elements: &[Value], depth: usize) -> Vec<PathEl> {
        let mut out = Pen::default();
        for e in elements {
            if out.els.len() > MAX_ELEMENTS {
                break;
            }
            self.element(e, &mut out, depth);
        }
        out.els
    }

    #[allow(clippy::too_many_lines)]
    fn element(&mut self, e: &Value, out: &mut Pen, depth: usize) {
        let Value::Enum(e) = e else {
            return;
        };
        let arg = |i: usize| e.payload.get(i).map(|(_, v)| v);
        let pt = |i: usize| arg(i).and_then(point).unwrap_or_default();
        let num = |i: usize| arg(i).and_then(number).unwrap_or(0.0);
        match &*e.case {
            "move" => out.move_to(pt(0)),
            "line" => out.line_to(pt(0)),
            "quadCurve" => {
                let (p, c) = (pt(0), pt(1));
                out.start();
                out.push(PathEl::QuadTo(c, p), p);
            }
            "curve" => {
                let (p, a, b) = (pt(0), pt(1), pt(2));
                out.start();
                out.push(PathEl::CurveTo(a, b, p), p);
            }
            "closeSubpath" => out.close(),
            // center, radius, start, end (turns), clockwise.
            "arc" => {
                let c = pt(0);
                let (r, start, end) = (num(1).abs(), num(2), num(3));
                let clockwise = matches!(arg(4), Some(Value::Bool(true)));
                out.arc(c, r, start, arc_span(start, end, clockwise));
            }
            // center, radius, start, delta (turns).
            "relativeArc" => out.arc(pt(0), num(1).abs(), num(2), num(3)),
            "tangentArc" => out.tangent_arc(pt(0), pt(1), num(2)),
            // shape, rect.
            "shape" => {
                if let (Some(s), Some(r)) = (arg(0), arg(1).and_then(rect)) {
                    let els = self.shape(s, r, depth + 1);
                    out.append(els);
                }
            }
            // path, transform.
            "path" => {
                if let Some(p) = arg(0) {
                    let t = arg(1)
                        .and_then(|t| affine_of(self.interp, t))
                        .unwrap_or_default();
                    let els = self.shape(p, Rect::default(), depth + 1);
                    out.append(els.into_iter().map(|e| t.el(e)).collect());
                }
            }
            // path, from, to.
            "trimmed" => {
                if let Some(p) = arg(0) {
                    let els = self.shape(p, Rect::default(), depth + 1);
                    out.append(trim_path(&els, num(1), num(2)));
                }
            }
            // path, style.
            "stroked" => {
                if let (Some(p), Some(line)) = (arg(0), arg(1).and_then(stroke_style)) {
                    let els = self.shape(p, Rect::default(), depth + 1);
                    out.append(stroke_outline(&els, &line));
                }
            }
            _ => {}
        }
    }
}

/// The signed length of an arc from `start` to `end` (turns): like Core Graphics, the end is
/// moved by whole turns until it is after the start in the direction asked for. In SwiftUI's
/// flipped coordinates, `clockwise: true` runs counterclockwise on screen.
fn arc_span(start: f32, end: f32, clockwise: bool) -> f32 {
    let d = if clockwise { start - end } else { end - start };
    if !d.is_finite() {
        return 0.0;
    }
    let d = if d < 0.0 {
        d.rem_euclid(1.0)
    } else {
        d.min(1.0)
    };
    if clockwise { -d } else { d }
}

/// A path being drawn.
#[derive(Debug, Default)]
struct Pen {
    els: Vec<PathEl>,
    /// Current point, if a subpath is open or was closed.
    at: Option<Point>,
    /// Start of the current subpath.
    first: Point,
    /// The last subpath was closed: the next line starts one at the current point.
    closed: bool,
}

impl Pen {
    fn push(&mut self, e: PathEl, p: Point) {
        self.els.push(e);
        self.at = Some(p);
    }

    fn move_to(&mut self, p: Point) {
        self.first = p;
        self.closed = false;
        self.push(PathEl::MoveTo(p), p);
    }

    /// Makes sure a subpath is open before a segment.
    fn start(&mut self) {
        match self.at {
            None => self.move_to(Point::default()),
            Some(p) if self.closed => self.move_to(p),
            Some(_) => {}
        }
    }

    /// `addLine(to:)`; without a current point, Core Graphics ignores it.
    fn line_to(&mut self, p: Point) {
        if self.at.is_some() {
            self.start();
            self.push(PathEl::LineTo(p), p);
        }
    }

    fn close(&mut self) {
        if self.at.is_some() && !self.closed {
            let p = self.first;
            self.push(PathEl::Close, p);
            self.closed = true;
        }
    }

    /// An arc from `start`, `span` turns long (from the trailing point, clockwise on screen),
    /// joined to the current point by a line.
    fn arc(&mut self, c: Point, r: f32, start: f32, span: f32) {
        if ![c.x, c.y, r, start, span].iter().all(|v| v.is_finite()) {
            return;
        }
        // `on_circle` counts from the top.
        let start = start.rem_euclid(1.0) + 0.25;
        let span = span.clamp(-64.0, 64.0);
        let (p, _) = on_circle(c, r, start);
        if self.at.is_some() && !self.closed {
            self.line_to(p);
        } else {
            self.move_to(p);
        }
        // At most one turn at a time: `arc_to` draws up to eight quarters.
        let mut from = start;
        let mut left = span;
        while left.abs() > 1e-6 {
            let step = left.clamp(-1.0, 1.0);
            arc_to(&mut self.els, c, r, from, from + step);
            from += step;
            left -= step;
        }
        let (end, _) = on_circle(c, r, start + span);
        self.at = Some(end);
    }

    /// `addArc(tangent1End:tangent2End:radius:)`: a corner at `b` rounded towards `c`.
    fn tangent_arc(&mut self, b: Point, c: Point, r: f32) {
        self.start();
        let a = self.at.unwrap_or_default();
        let unit = |p: Point| {
            let (x, y) = (p.x - b.x, p.y - b.y);
            let l = (x * x + y * y).sqrt();
            (l > 1e-4).then(|| (x / l, y / l))
        };
        let (Some(u), Some(v)) = (unit(a), unit(c)) else {
            return self.line_to(b);
        };
        let cos = (u.0 * v.0 + u.1 * v.1).clamp(-1.0, 1.0);
        if r <= 0.0 || 1.0 + cos < 1e-5 || 1.0 - cos < 1e-5 {
            return self.line_to(b);
        }
        // Half of the angle at the corner, and the quarter of the arc's, without trigonometry.
        let tan = ((1.0 - cos) / (1.0 + cos)).sqrt();
        let d = r / tan;
        let half = 1.0 / tan;
        let k = 4.0 / 3.0 * half / (1.0 + (1.0 + half * half).sqrt()) * r;
        let on = |u: (f32, f32), l: f32| Point::new(b.x + u.0 * l, b.y + u.1 * l);
        self.line_to(on(u, d));
        let end = on(v, d);
        self.push(PathEl::CurveTo(on(u, d - k), on(v, d - k), end), end);
    }

    /// Adds another outline.
    fn append(&mut self, els: Vec<PathEl>) {
        for e in els {
            match e {
                PathEl::MoveTo(p) => self.move_to(p),
                PathEl::LineTo(p) => self.line_to(p),
                PathEl::QuadTo(_, p) | PathEl::CurveTo(_, _, p) => {
                    self.start();
                    self.push(e, p);
                }
                PathEl::Close => self.close(),
            }
        }
    }
}

fn point(v: &Value) -> Option<Point> {
    let (x, y) = point_of(v)?;
    Some(Point::new(x as f32, y as f32))
}

fn rect(v: &Value) -> Option<Rect> {
    let (x, y, w, h) = rect_of(v)?;
    // `CGRect` functions work on the standardized rectangle.
    let (x, w) = if w < 0.0 { (x + w, -w) } else { (x, w) };
    let (y, h) = if h < 0.0 { (y + h, -h) } else { (y, h) };
    Some(Rect::new(x as f32, y as f32, w as f32, h as f32))
}

/// The elements of a prelude `Path` value.
pub(crate) fn path_elements(v: &Value) -> Option<Vec<Value>> {
    let Value::Struct(s) = v else {
        return None;
    };
    if &*s.ty.name != "Path" {
        return None;
    }
    match s.fields.first() {
        Some(Value::Array(a)) => Some(a.iter().cloned().collect()),
        _ => None,
    }
}

/// A `CGAffineTransform` (or a `ProjectionTransform` made from one).
pub(crate) fn affine_of(interp: &mut Interp, v: &Value) -> Option<Affine> {
    let Value::Struct(s) = v else {
        return None;
    };
    if &*s.ty.name != "CGAffineTransform" {
        return None;
    }
    let mut f = |k: &str| number(&interp.read_member(v, k)).filter(|x| x.is_finite());
    Some(Affine::new(
        f("a")?,
        f("b")?,
        f("c")?,
        f("d")?,
        f("tx")?,
        f("ty")?,
    ))
}

/// A `StrokeStyle` value.
pub(crate) fn stroke_style(v: &Value) -> Option<StrokeStyle> {
    let n = native(v)?;
    if &*n.ty != "StrokeStyle" {
        return None;
    }
    let case = |k: &str| n.arg(k).and_then(native).map(|c| c.member.to_string());
    Some(StrokeStyle {
        width: arg_f(n, "lineWidth").unwrap_or(1.0),
        cap: match case("lineCap").as_deref() {
            Some("round") => Cap::Round,
            Some("square") => Cap::Square,
            _ => Cap::Butt,
        },
        join: match case("lineJoin").as_deref() {
            Some("round") => Join::Round,
            Some("bevel") => Join::Bevel,
            _ => Join::Miter,
        },
        miter_limit: arg_f(n, "miterLimit").unwrap_or(10.0),
        dash: match n.arg("dash") {
            Some(Value::Array(a)) => a.iter().filter_map(number).collect(),
            _ => Vec::new(),
        },
        dash_phase: arg_f(n, "dashPhase").unwrap_or(0.0),
    })
}

/// The corner radii of an `UnevenRoundedRectangle` (top leading, top trailing, bottom trailing,
/// bottom leading); `None` for other shapes.
fn uneven_radii(n: &NativeValue) -> Option<[f32; 4]> {
    if &*n.ty != "UnevenRoundedRectangle" {
        return None;
    }
    let radii = n.arg("cornerRadii").and_then(native).map_or(n, |r| &**r);
    let r = |long: &str, short: &str| {
        arg_f(radii, long)
            .or_else(|| arg_f(radii, short))
            .unwrap_or(0.0)
            .max(0.0)
    };
    Some([
        r("topLeadingRadius", "topLeading"),
        r("topTrailingRadius", "topTrailing"),
        r("bottomTrailingRadius", "bottomTrailing"),
        r("bottomLeadingRadius", "bottomLeading"),
    ])
}

/// Whether a rounded shape has iOS's continuous corners (its default).
fn is_continuous(n: &NativeValue) -> bool {
    n.arg("style")
        .and_then(native)
        .is_none_or(|s| s.member.as_ref() != "circular")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arcs_run_the_way_core_graphics_does() {
        // Increasing angles for `clockwise: false`, moved past the start.
        assert!((arc_span(0.0, 0.25, false) - 0.25).abs() < 1e-6);
        assert!((arc_span(0.25, 0.0, false) - 0.75).abs() < 1e-6);
        assert!((arc_span(0.0, 0.25, true) + 0.75).abs() < 1e-6);
        assert!((arc_span(0.25, -0.25, true) + 0.5).abs() < 1e-6);
        assert!((arc_span(0.0, 1.0, false) - 1.0).abs() < 1e-6);
        assert!((arc_span(0.0, 1.0, true) + 0.0).abs() < 1e-6);
    }

    #[test]
    fn tangent_arcs_round_a_corner() {
        let mut pen = Pen::default();
        pen.move_to(Point::new(0.0, 0.0));
        pen.tangent_arc(Point::new(10.0, 0.0), Point::new(10.0, 10.0), 4.0);
        assert_eq!(pen.els.get(1), Some(&PathEl::LineTo(Point::new(6.0, 0.0))));
        let end = pen.at.unwrap_or_default();
        assert!((end.x - 10.0).abs() < 1e-4 && (end.y - 4.0).abs() < 1e-4);
    }
}
