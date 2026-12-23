//! `Canvas`: the operations its renderer logs (prelude `GraphicsContext`) as drawing commands
//! (ADR-0032).
//!
//! The renderer runs once the canvas has its size, after the layout; a canvas never changes
//! the layout. Texts, images and symbols it draws are ordinary views, built and laid out apart.

use swiftpeek_index::{Category, Severity};
use swiftpeek_interp::Value;
use swiftpeek_interp::canvas::{Known, Need};
use swiftpeek_interp::geometry::{point_of, rect_of, unit_point_of};
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Kind, Proposal, Rect, Screen, Size};
use swiftpeek_render::{
    Affine, Blend, Color, ColorMatrix, Effect, Item, Paint, PathEl, Point, Shape, Stop,
    stroke_outline,
};
use swiftpeek_text::TextSystem;

use crate::build::{Builder, Env};
use crate::paint::{self, paint_of};
use crate::shapes::{Outliner, affine_of, stroke_style};
use crate::style::{self, native, number};
use crate::tree::{Draw, Fill, NodeId, ViewNode, ViewTree};

/// Most operations of one canvas.
const MAX_OPS: usize = 50_000;
/// Most runs of a renderer that measures what it draws.
const MAX_RUNS: usize = 4;
/// Deepest nesting of layers.
const MAX_LAYERS: usize = 16;

/// A canvas waiting for its size.
pub(crate) struct PendingCanvas {
    node: NodeId,
    renderer: Value,
    symbols: Option<Value>,
    env: Env,
    path: String,
}

/// Where a view is drawn in a canvas.
enum Place {
    /// A point of the canvas and the point of the view put there.
    At(Point, (f32, f32)),
    In(Rect),
    /// In a rectangle, scaled to fill it.
    Stretched(Rect),
}

/// What drawing needs besides the builder.
struct Pen<'a> {
    text: &'a mut TextSystem,
    env: &'a Env,
    path: &'a str,
    ops: usize,
}

fn items_of(v: Option<&Value>) -> &[Value] {
    match v {
        Some(Value::Array(a)) => &a.0,
        _ => &[],
    }
}

fn name_of(v: Option<&Value>) -> &str {
    match v {
        Some(Value::Str(s)) => s,
        _ => "",
    }
}

fn point(v: &Value) -> Option<Point> {
    point_of(v).map(|(x, y)| Point::new(x as f32, y as f32))
}

pub(crate) fn rect(v: &Value) -> Option<Rect> {
    rect_of(v).map(|(x, y, w, h)| Rect::new(x as f32, y as f32, w as f32, h as f32))
}

/// Field `name` of a prelude struct.
fn field<'a>(v: &'a Value, name: &str) -> Option<&'a Value> {
    match v {
        Value::Struct(s) => s.fields.get(s.ty.field_index(name)?),
        _ => None,
    }
}

/// The box of the points of an outline.
fn bounds(els: &[PathEl]) -> Rect {
    let mut b: Option<(f32, f32, f32, f32)> = None;
    for e in els {
        let ends: &[Point] = match e {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => &[*p],
            PathEl::QuadTo(c, p) => &[*c, *p],
            PathEl::CurveTo(c, d, p) => &[*c, *d, *p],
            PathEl::Close => &[],
        };
        for p in ends {
            let (x0, y0, x1, y1) = b.unwrap_or((p.x, p.y, p.x, p.y));
            b = Some((x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)));
        }
    }
    b.map_or_else(Rect::default, |(x0, y0, x1, y1)| {
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    })
}

/// Keeps the shape of a group in one color.
fn silhouette(c: Color) -> ColorMatrix {
    ColorMatrix([
        [0.0, 0.0, 0.0, 0.0, c.r],
        [0.0, 0.0, 0.0, 0.0, c.g],
        [0.0, 0.0, 0.0, 0.0, c.b],
        [0.0, 0.0, 0.0, c.a, 0.0],
    ])
}

/// Opaque in `color` where the alpha of a group is at least `min`.
fn threshold(min: f32, color: Color) -> ColorMatrix {
    const EDGE: f32 = 40.0;
    ColorMatrix([
        [0.0, 0.0, 0.0, 0.0, color.r],
        [0.0, 0.0, 0.0, 0.0, color.g],
        [0.0, 0.0, 0.0, 0.0, color.b],
        [0.0, 0.0, 0.0, EDGE, 0.5 - EDGE * min],
    ])
}

impl Builder<'_> {
    /// `Canvas { context, size in … } symbols: { … }`.
    pub(crate) fn canvas_view(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let node = self.push(ViewNode::new(
            p.to_owned(),
            "Canvas",
            Kind::Flexible,
            Draw::None,
        ));
        if let Some(renderer) = n.arg("renderer").cloned() {
            self.canvases.push(PendingCanvas {
                node,
                renderer,
                symbols: n.arg("symbols").cloned(),
                env: env.clone(),
                path: p.to_owned(),
            });
        }
        node
    }

    /// Draws the canvases of the tree, whose nodes are laid out at `frames`.
    pub(crate) fn draw_canvases(&mut self, frames: &[Rect], text: &mut TextSystem) {
        for c in std::mem::take(&mut self.canvases) {
            let size = frames.get(c.node).map(|f| f.size()).unwrap_or_default();
            if size.width <= 0.0 || size.height <= 0.0 {
                continue;
            }
            let outer = self.interp.set_environment(c.env.values.clone());
            let symbols = self.canvas_symbols(c.symbols.as_ref(), &c.path);
            let mut known = Known::new();
            let mut pen = Pen {
                text: &mut *text,
                env: &c.env,
                path: &c.path,
                ops: 0,
            };
            let extent = (f64::from(size.width), f64::from(size.height));
            let mut run =
                self.interp
                    .run_canvas(&c.renderer, extent, symbols.clone(), known.clone());
            for _ in 1..MAX_RUNS {
                if run.needs.is_empty() {
                    break;
                }
                for need in std::mem::take(&mut run.needs) {
                    let size = self.canvas_measure(&need, &mut pen);
                    known.insert(need.index, (need.proposal, size));
                }
                run = self
                    .interp
                    .run_canvas(&c.renderer, extent, symbols.clone(), known.clone());
            }
            let mut items = Vec::new();
            self.canvas_ops(&run.ops, &mut pen, &mut items, 0);
            self.interp.set_environment(outer);
            self.tree.drawings.push(items);
            let drawing = self.tree.drawings.len() - 1;
            if let Some(n) = self.tree.nodes.get_mut(c.node) {
                n.draw = Draw::Canvas(drawing);
            }
        }
    }

    /// The views of `symbols: { … }`, with their tags.
    fn canvas_symbols(&mut self, symbols: Option<&Value>, path: &str) -> Vec<(Value, Value)> {
        let Some(symbols) = symbols.cloned() else {
            return Vec::new();
        };
        let content = self.content_value(&symbols);
        let mut items = Vec::new();
        self.flatten(&content, &format!("{path}/symbols"), &mut items);
        items
            .into_iter()
            .filter_map(|(v, _)| {
                let mut cur = v.clone();
                for _ in 0..64 {
                    let Value::Native(m) = &cur else { break };
                    if &*m.member == "tag" {
                        return m.args.first().map(|a| (a.1.clone(), v));
                    }
                    let recv = m.recv.clone()?;
                    cur = recv;
                }
                None
            })
            .collect()
    }

    /// Builds `view` in a tree of its own, gives it to `f` with its root, and puts the
    /// screen's tree back.
    fn apart<T>(
        &mut self,
        view: &Value,
        env: &Env,
        path: &str,
        f: impl FnOnce(&mut Self, NodeId) -> T,
    ) -> Option<T> {
        let tree = std::mem::take(&mut self.tree);
        let shapes = std::mem::take(&mut self.shapes);
        let layouts = std::mem::take(&mut self.layouts);
        let deferred = std::mem::take(&mut self.deferred);
        let canvases = std::mem::take(&mut self.canvases);
        let preferences = std::mem::take(&mut self.preferences);
        let scrolling = std::mem::take(&mut self.scrolling);
        // Nothing in a drawing appears, changes or is tapped.
        self.hidden_tab += 1;
        let nodes = self.build(view, env, &format!("{path}/symbol"));
        let root = self.vstack_or_single(path, nodes).first().copied();
        let out = root.map(|r| f(self, r));
        self.hidden_tab -= 1;
        self.tree = tree;
        self.shapes = shapes;
        self.layouts = layouts;
        self.deferred = deferred;
        self.canvases = canvases;
        self.preferences = preferences;
        self.scrolling = scrolling;
        out
    }

    fn fitted(&mut self, root: NodeId, proposal: Proposal, text: &mut TextSystem) -> Size {
        let scale = self.scale;
        let mut m = paint::Measurer {
            tree: &self.tree,
            text,
            scale,
            layouts: Some((&mut *self.interp, &self.layouts)),
        };
        let ltree = paint::layout_tree(&self.tree);
        swiftpeek_layout::size_that_fits(&ltree, root, proposal, scale, &mut m)
    }

    fn canvas_measure(&mut self, need: &Need, pen: &mut Pen<'_>) -> (f64, f64) {
        let proposal = need.proposal.map_or(Proposal::new(None, None), |(w, h)| {
            Proposal::new(Some(w as f32), Some(h as f32))
        });
        let (env, path) = (pen.env, pen.path);
        let size = self
            .apart(&need.view, env, path, |b, root| {
                b.fitted(root, proposal, pen.text)
            })
            .unwrap_or_default();
        (f64::from(size.width), f64::from(size.height))
    }

    /// The commands drawing `view` at `place`.
    fn canvas_place(
        &mut self,
        view: &Value,
        place: &Place,
        env: &Env,
        pen: &mut Pen<'_>,
    ) -> Vec<Item> {
        let path = pen.path;
        let drawn = self.apart(view, env, path, |b, root| {
            let proposal = match place {
                Place::In(r) => Proposal::new(Some(r.width), Some(r.height)),
                _ => Proposal::new(None, None),
            };
            let size = b.fitted(root, proposal, pen.text);
            let place = match place {
                Place::At(p, (ax, ay)) => {
                    Affine::translate(p.x - ax * size.width, p.y - ay * size.height)
                }
                Place::In(r) => Affine::translate(r.x, r.y),
                Place::Stretched(r) => {
                    let k = |a: f32, b: f32| if b > 0.0 { a / b } else { 1.0 };
                    Affine::scale(k(r.width, size.width), k(r.height, size.height))
                        .then(Affine::translate(r.x, r.y))
                }
            };
            let screen = Screen {
                size,
                safe_area: Rect::new(0.0, 0.0, size.width, size.height),
                scale: b.scale,
            };
            let frames = crate::laid_out(
                &b.tree,
                root,
                &screen,
                pen.text,
                (&mut *b.interp, &b.layouts),
            )
            .frames;
            b.resolve_shapes(&frames);
            let tree: ViewTree = std::mem::take(&mut b.tree);
            let mut painter = paint::Painter::new(&tree, &frames, pen.text, &screen);
            painter.paint(root, 0);
            let unmapped = std::mem::take(&mut painter.unmapped_symbols);
            let mut items = vec![Item::PushTransform(place)];
            items.append(&mut painter.items);
            items.push(Item::Pop);
            (items, unmapped)
        });
        let Some((items, unmapped)) = drawn else {
            return Vec::new();
        };
        for name in unmapped {
            self.diag(
                "symbol.unmapped",
                Severity::Info,
                Category::Asset,
                format!("SF Symbol `{name}` has no equivalent yet; a placeholder glyph is drawn."),
            );
        }
        items
    }

    /// Draws `view` from the origin in a tree of its own, at `size` or at its ideal size: the
    /// commands and the size.
    pub(crate) fn drawn_apart(
        &mut self,
        view: &Value,
        env: &Env,
        path: &str,
        size: Option<Size>,
        text: &mut TextSystem,
    ) -> (Vec<Item>, Size) {
        let ideal = self
            .apart(view, env, path, |b, root| {
                b.fitted(
                    root,
                    size.map_or(Proposal::UNSPECIFIED, Proposal::size),
                    text,
                )
            })
            .unwrap_or_default();
        let size = size.unwrap_or(ideal);
        let mut pen = Pen {
            text,
            env,
            path,
            ops: 0,
        };
        let place = Place::In(Rect::new(0.0, 0.0, size.width, size.height));
        (self.canvas_place(view, &place, env, &mut pen), size)
    }

    /// The commands of a log of operations.
    fn canvas_ops(&mut self, ops: &Value, pen: &mut Pen<'_>, out: &mut Vec<Item>, depth: usize) {
        if depth > MAX_LAYERS {
            return;
        }
        for op in items_of(Some(ops)) {
            pen.ops += 1;
            if pen.ops > MAX_OPS {
                self.diag(
                    "view.too-large",
                    Severity::Warning,
                    Category::Layout,
                    format!(
                        "A `Canvas` draws more than {MAX_OPS} operations; the rest is not drawn."
                    ),
                );
                return;
            }
            let [name, state, args] = items_of(Some(op)) else {
                continue;
            };
            let drawn = self.canvas_op(name_of(Some(name)), items_of(Some(args)), pen, depth);
            if !drawn.is_empty() {
                self.canvas_state(items_of(Some(state)), drawn, pen, out, depth);
            }
        }
    }

    /// The commands of one operation, in the coordinates of its context.
    fn canvas_op(
        &mut self,
        name: &str,
        args: &[Value],
        pen: &mut Pen<'_>,
        depth: usize,
    ) -> Vec<Item> {
        let mut out = Vec::new();
        match (name, args) {
            ("layer", [ops]) => self.canvas_ops(ops, pen, &mut out, depth + 1),
            ("fill" | "stroke", [path, shading, line]) => {
                let mut els = self.outline(path);
                if name == "stroke" {
                    let line = stroke_style(line).unwrap_or_default();
                    els = stroke_outline(&els, &line);
                }
                if els.is_empty() {
                    return out;
                }
                let paint = self.shading(shading, bounds(&els), pen.env);
                let even_odd = native(line)
                    .is_some_and(|l| matches!(l.arg("eoFill"), Some(Value::Bool(true))));
                let shape = if even_odd {
                    Shape::EvenOdd(els)
                } else {
                    Shape::Path(els)
                };
                out.push(Item::Fill { shape, paint });
            }
            ("view" | "image", [view, at, anchor, shading]) => {
                let anchor = unit_point_of(anchor).unwrap_or((0.5, 0.5));
                let place = match (point(at), rect(at)) {
                    (_, Some(r)) if name == "view" => Place::In(r),
                    (_, Some(r)) => Place::Stretched(r),
                    (Some(p), None) => Place::At(p, (anchor.0 as f32, anchor.1 as f32)),
                    _ => return out,
                };
                let mut env = pen.env.clone();
                if let Some(f) = self.shading_fill(shading, pen.env) {
                    env.foreground = Some(f);
                }
                out = self.canvas_place(view, &place, &env, pen);
            }
            _ => {}
        }
        out
    }

    /// Draws `drawn` with the state of its context: opacity, blend mode, filters, clips and
    /// transform.
    fn canvas_state(
        &mut self,
        state: &[Value],
        drawn: Vec<Item>,
        pen: &mut Pen<'_>,
        out: &mut Vec<Item>,
        depth: usize,
    ) {
        let [opacity, blend, filters, clips, transform] = state else {
            return;
        };
        let opacity = number(opacity).unwrap_or(1.0);
        if opacity.is_nan() || opacity <= 0.0 {
            return;
        }
        let mut pops = 0;
        for clip in items_of(Some(clips)) {
            let [ops, at, alpha, inverse] = items_of(Some(clip)) else {
                continue;
            };
            let at = affine_of(self.interp, at).unwrap_or_default();
            let inverse = matches!(inverse, Value::Bool(true));
            let mut mask = Vec::new();
            self.canvas_ops(ops, pen, &mut mask, depth + 1);
            let alpha = number(alpha).unwrap_or(1.0);
            let alpha = if alpha.is_nan() { 1.0 } else { alpha };
            out.push(clip_item(mask, at, alpha, inverse));
            pops += 1;
        }
        if let Some(b) = native(blend).map(|b| Blend::from_name(&b.member))
            && b != Blend::Normal
        {
            out.push(Item::PushBlend(b));
            pops += 1;
        }
        if opacity < 1.0 {
            out.push(Item::PushOpacity(opacity));
            pops += 1;
        }
        let transform = affine_of(self.interp, transform).unwrap_or_default();
        let mut items = if transform == Affine::IDENTITY {
            drawn
        } else {
            placed(transform, drawn)
        };
        // The last filter added is the first applied.
        for f in items_of(Some(filters)).iter().rev().take(8) {
            items = self.canvas_filter(f, items, pen.env);
        }
        out.append(&mut items);
        out.extend(std::iter::repeat_n(Item::Pop, pops));
    }

    fn canvas_filter(&mut self, filter: &Value, items: Vec<Item>, env: &Env) -> Vec<Item> {
        let args = items_of(field(filter, "_args"));
        let first = args.first();
        let amount = |d: f32| {
            let v = first.and_then(number).unwrap_or(d);
            if v.is_finite() { v } else { d }
        };
        let matrix = match name_of(field(filter, "_name")) {
            "blur" => {
                let r = amount(0.0);
                if r <= 0.0 {
                    return items;
                }
                return grouped(Effect::Blur(r), items);
            }
            "shadow" => {
                let color = first
                    .and_then(|c| self.color_of(c, env))
                    .unwrap_or(Color::rgba(0.0, 0.0, 0.0, 0.33));
                let at = |i: usize| {
                    let v = args.get(i).and_then(number).unwrap_or(0.0);
                    if v.is_finite() { v } else { 0.0 }
                };
                let only = matches!(args.get(4), Some(Value::Bool(true)));
                // SwiftUI's shadow radius is twice the deviation of the blur.
                let mut shadow = grouped(Effect::Colors(silhouette(color)), items.clone());
                if at(1) > 0.0 {
                    shadow = grouped(Effect::Blur(at(1) / 2.0), shadow);
                }
                let mut out = placed(Affine::translate(at(2), at(3)), shadow);
                if !only {
                    out.extend(items);
                }
                return out;
            }
            "transform" => {
                let t = first
                    .and_then(|t| match native(t) {
                        Some(p) => p.args.first().map(|(_, a)| a.clone()),
                        None => Some(t.clone()),
                    })
                    .and_then(|t| affine_of(self.interp, &t))
                    .unwrap_or_default();
                return placed(t, items);
            }
            "alphaThreshold" => {
                let color = args
                    .get(2)
                    .and_then(|c| self.color_of(c, env))
                    .unwrap_or(Color::BLACK);
                threshold(amount(0.5), color)
            }
            "colorMultiply" => match first.and_then(|c| self.color_of(c, env)) {
                Some(c) => ColorMatrix::multiply(c),
                None => return items,
            },
            "hueRotation" => {
                ColorMatrix::hue_rotation(first.and_then(style::angle_turns).unwrap_or(0.0))
            }
            "saturation" => ColorMatrix::saturation(amount(1.0)),
            "brightness" => ColorMatrix::brightness(amount(0.0)),
            "contrast" => ColorMatrix::contrast(amount(1.0)),
            "grayscale" => ColorMatrix::saturation(1.0 - amount(0.0)),
            "colorInvert" => ColorMatrix::invert(),
            "luminanceToAlpha" => ColorMatrix::luminance_to_alpha(),
            _ => return items,
        };
        grouped(Effect::Colors(matrix), items)
    }

    /// The outline of a `Path`.
    fn outline(&mut self, path: &Value) -> Vec<PathEl> {
        Outliner {
            interp: &mut *self.interp,
            container: None,
        }
        .shape(path, Rect::default(), 0)
    }

    /// The paint of a shading over an outline in `bounds`.
    fn shading(&mut self, shading: &Value, bounds: Rect, env: &Env) -> Paint {
        let args = items_of(field(shading, "_args"));
        let at = |i: usize| args.get(i).and_then(point).unwrap_or_default();
        let len = |i: usize| args.get(i).and_then(number).unwrap_or(0.0);
        let kind = name_of(field(shading, "_name"));
        if matches!(kind, "linear" | "radial" | "conic") {
            let stops = match args.first().and_then(|g| self.fill_of(g, env)) {
                Some(Fill::Linear { stops, .. }) => stops
                    .into_iter()
                    .map(|(offset, color)| Stop { offset, color })
                    .collect(),
                _ => Vec::new(),
            };
            return match kind {
                "linear" => Paint::Linear {
                    start: at(1),
                    end: at(2),
                    stops,
                },
                "radial" => Paint::Radial {
                    center: at(1),
                    start_radius: len(2),
                    end_radius: len(3),
                    stops,
                },
                _ => Paint::Sweep {
                    center: at(1),
                    start: args.get(2).and_then(style::angle_turns).unwrap_or(0.0),
                    stops,
                },
            };
        }
        let fill = self
            .shading_fill(shading, env)
            .unwrap_or_else(|| env.foreground_fill());
        paint_of(&fill, bounds)
    }

    /// The fill of a shading that is a shape style.
    fn shading_fill(&mut self, shading: &Value, env: &Env) -> Option<Fill> {
        match name_of(field(shading, "_name")) {
            "style" => {
                let style = items_of(field(shading, "_args")).first()?;
                self.fill_of(style, env)
            }
            "tiled" => {
                self.diag(
                    "view.approximated",
                    Severity::Info,
                    Category::Layout,
                    "`.tiledImage` is drawn as a flat color in a `Canvas`.".to_owned(),
                );
                None
            }
            _ => None,
        }
    }
}

/// The command that clips to what `mask` draws through `at`.
fn clip_item(mask: Vec<Item>, at: Affine, alpha: f32, inverse: bool) -> Item {
    let single = match &mask[..] {
        [
            Item::Fill {
                shape: Shape::Path(els),
                ..
            },
        ] => Some((els, false)),
        [
            Item::Fill {
                shape: Shape::EvenOdd(els),
                ..
            },
        ] => Some((els, true)),
        _ => None,
    };
    if let Some((els, even_odd)) = single
        && !inverse
        && alpha >= 1.0
    {
        let els = els.iter().map(|e| at.el(*e)).collect();
        return Item::PushClip(if even_odd {
            Shape::EvenOdd(els)
        } else {
            Shape::Path(els)
        });
    }
    let mut group = vec![Item::PushOpacity(alpha.clamp(0.0, 1.0))];
    if inverse {
        group.push(Item::Fill {
            shape: Shape::Rect(Rect::new(-1e4, -1e4, 2e4, 2e4)),
            paint: Paint::Solid(Color::BLACK),
        });
        group.push(Item::PushBlend(Blend::DestinationOut));
    }
    group.append(&mut placed(at, mask));
    if inverse {
        group.push(Item::Pop);
    }
    group.push(Item::Pop);
    Item::PushEffect(Effect::Mask(group))
}

/// `items` through a transform.
fn placed(t: Affine, items: Vec<Item>) -> Vec<Item> {
    let mut out = Vec::with_capacity(items.len() + 2);
    out.push(Item::PushTransform(t));
    out.extend(items);
    out.push(Item::Pop);
    out
}

/// `items` as a group with an effect.
fn grouped(effect: Effect, items: Vec<Item>) -> Vec<Item> {
    let mut out = Vec::with_capacity(items.len() + 2);
    out.push(Item::PushEffect(effect));
    out.extend(items);
    out.push(Item::Pop);
    out
}
