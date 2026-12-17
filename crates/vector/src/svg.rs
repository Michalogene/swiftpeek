//! SVG documents as exported by design tools (Figma, Sketch, Illustrator, Inkscape, SF
//! Symbols templates): shapes, paths, groups, `use`, presentation attributes, `style`
//! attributes and simple `<style>` rules (`.class`, `#id`, `tag`, `tag.class`), solid colors
//! and linear / radial gradients, transforms and group opacity.

use std::collections::HashMap;

use swiftpeek_render::{Color, Paint, PathEl, Point, Stop};

use crate::geom::{Affine, PathBuilder};
use crate::xml::{Document, Element};
use crate::{Item, MAX_ELEMENTS, VectorError, VectorImage};

/// Deepest group / `use` nesting drawn.
const MAX_DEPTH: usize = 48;

pub(crate) fn parse(text: &str) -> Result<VectorImage, VectorError> {
    let doc = Document::parse(text);
    let top = doc.elements.first().ok_or(VectorError::NotRecognized)?;
    let root_id = top
        .children
        .iter()
        .copied()
        .find(|&c| doc.element(c).is_some_and(|e| e.name == "svg"))
        .ok_or(VectorError::NotRecognized)?;
    let root = doc.element(root_id).ok_or(VectorError::NotRecognized)?;
    let mut ids = HashMap::new();
    let mut css = Vec::new();
    for (i, el) in doc.elements.iter().enumerate() {
        if let Some(id) = el.attr("id") {
            ids.entry(id.to_owned()).or_insert(i);
        }
        if el.name == "style" {
            parse_css(&el.text, &mut css);
        }
    }
    let view_box = el_view_box(root);
    let width = root.attr("width").and_then(absolute_length);
    let height = root.attr("height").and_then(absolute_length);
    let (w, h) = match (width, height, view_box) {
        (Some(w), Some(h), _) => (w, h),
        (Some(w), None, Some(vb)) if vb[2] > 0.0 => (w, w * vb[3] / vb[2]),
        (None, Some(h), Some(vb)) if vb[3] > 0.0 => (h * vb[2] / vb[3], h),
        (_, _, Some(vb)) => (vb[2], vb[3]),
        _ => return Err(VectorError::NoSize),
    };
    let base = view_box.map_or(Affine::IDENTITY, |vb| {
        view_box_transform(vb, w, h, root.attr("preserveAspectRatio"))
    });
    let mut reader = Reader {
        doc: &doc,
        ids,
        css,
        image: VectorImage {
            #[allow(clippy::cast_possible_truncation)]
            width: w as f32,
            #[allow(clippy::cast_possible_truncation)]
            height: h as f32,
            ..VectorImage::default()
        },
        elements: 0,
    };
    let style = Style::default();
    reader.children(root_id, &style, base, 0);
    Ok(reader.image)
}

/// `[x, y, width, height]` of a `viewBox`.
fn el_view_box(el: &Element) -> Option<[f64; 4]> {
    let nums = numbers(el.attr("viewBox")?);
    match nums.as_slice() {
        [x, y, w, h, ..] if *w > 0.0 && *h > 0.0 => Some([*x, *y, *w, *h]),
        _ => None,
    }
}

/// The transform from a view box to a `w × h` viewport (`preserveAspectRatio`).
fn view_box_transform(vb: [f64; 4], w: f64, h: f64, aspect: Option<&str>) -> Affine {
    let [x, y, vw, vh] = vb;
    let (sx, sy) = (w / vw, h / vh);
    let aspect = aspect.unwrap_or("xMidYMid meet").trim();
    if aspect.starts_with("none") {
        return Affine::translate(-x, -y).then(Affine::scale(sx, sy));
    }
    let s = if aspect.contains("slice") {
        sx.max(sy)
    } else {
        sx.min(sy)
    };
    let free_x = w - vw * s;
    let free_y = h - vh * s;
    let fx = if aspect.contains("xMin") {
        0.0
    } else if aspect.contains("xMax") {
        1.0
    } else {
        0.5
    };
    let fy = if aspect.contains("YMin") {
        0.0
    } else if aspect.contains("YMax") {
        1.0
    } else {
        0.5
    };
    Affine::translate(-x, -y)
        .then(Affine::scale(s, s))
        .then(Affine::translate(free_x * fx, free_y * fy))
}

/// A paint as written: `none`, a color, `currentColor` or a `url(#id)` reference.
#[derive(Debug, Clone, PartialEq)]
enum PaintRef {
    None,
    Color(Color),
    Current,
    Url(String, Option<Color>),
}

/// Inherited presentation properties.
#[derive(Debug, Clone)]
struct Style {
    fill: PaintRef,
    fill_opacity: f32,
    even_odd: bool,
    stroke: PaintRef,
    stroke_width: f64,
    stroke_opacity: f32,
    color: Color,
    visible: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            fill: PaintRef::Color(Color::BLACK),
            fill_opacity: 1.0,
            even_odd: false,
            stroke: PaintRef::None,
            stroke_width: 1.0,
            stroke_opacity: 1.0,
            color: Color::BLACK,
            visible: true,
        }
    }
}

struct Reader<'a> {
    doc: &'a Document,
    ids: HashMap<String, usize>,
    css: Vec<(String, Vec<(String, String)>)>,
    image: VectorImage,
    elements: usize,
}

impl Reader<'_> {
    fn children(&mut self, id: usize, style: &Style, t: Affine, depth: usize) {
        let Some(el) = self.doc.element(id) else {
            return;
        };
        for &c in &el.children {
            self.element(c, style, t, depth + 1);
        }
    }

    /// The presentation properties of `el`: attributes, then matching `<style>` rules, then
    /// its `style` attribute (later wins).
    fn properties(&self, el: &Element) -> Vec<(String, String)> {
        let mut props: Vec<(String, String)> = el.attrs.clone();
        let classes: Vec<&str> = el.attr("class").unwrap_or("").split_whitespace().collect();
        let id = el.attr("id");
        for (selector, decls) in &self.css {
            if selector_matches(selector, &el.name, &classes, id) {
                props.extend(decls.iter().cloned());
            }
        }
        if let Some(s) = el.attr("style") {
            props.extend(declarations(s));
        }
        props
    }

    fn element(&mut self, id: usize, parent: &Style, t: Affine, depth: usize) {
        if depth > MAX_DEPTH || self.elements >= MAX_ELEMENTS {
            return;
        }
        let Some(el) = self.doc.element(id) else {
            return;
        };
        self.elements += 1;
        let name = el.name.as_str();
        if matches!(
            name,
            "defs"
                | "symbol"
                | "clipPath"
                | "mask"
                | "pattern"
                | "marker"
                | "linearGradient"
                | "radialGradient"
                | "style"
                | "title"
                | "desc"
                | "metadata"
                | "filter"
                | "script"
                | "font"
                | "font-face"
        ) {
            return;
        }
        let props = self.properties(el);
        let get = |k: &str| {
            props
                .iter()
                .rev()
                .find(|(key, _)| key == k)
                .map(|(_, v)| v.trim())
        };
        if get("display") == Some("none") {
            return;
        }
        let mut style = parent.clone();
        if let Some(c) = get("color").and_then(|c| color(c, parent.color)) {
            style.color = c;
        }
        if let Some(f) = get("fill") {
            style.fill = paint_ref(f, &style.fill);
        }
        if let Some(o) = get("fill-opacity").and_then(opacity) {
            style.fill_opacity = o;
        }
        if let Some(r) = get("fill-rule") {
            style.even_odd = r == "evenodd";
        }
        if let Some(s) = get("stroke") {
            style.stroke = paint_ref(s, &style.stroke);
        }
        if let Some(w) = get("stroke-width").and_then(length) {
            style.stroke_width = w.max(0.0);
        }
        if let Some(o) = get("stroke-opacity").and_then(opacity) {
            style.stroke_opacity = o;
        }
        if let Some(v) = get("visibility") {
            style.visible = !matches!(v, "hidden" | "collapse");
        }
        for (prop, note) in [
            ("clip-path", "clipping paths"),
            ("mask", "masks"),
            ("filter", "filters"),
        ] {
            if get(prop).is_some_and(|v| v != "none") {
                self.image.note(note);
            }
        }
        if get("stroke-dasharray").is_some_and(|v| v != "none") {
            self.image.note("dashed strokes");
        }
        let mut t = el.attr("transform").map_or(t, |s| transform(s).then(t));
        if !t.is_finite() {
            return;
        }
        let group_opacity = get("opacity").and_then(opacity).unwrap_or(1.0);
        if group_opacity <= 0.0 {
            return;
        }
        let pushed = group_opacity < 1.0;
        if pushed {
            self.image.items.push(Item::PushOpacity(group_opacity));
        }
        let num = |k: &str| el.attr(k).and_then(length).unwrap_or(0.0);
        match name {
            "svg" => {
                // A nested viewport.
                let (x, y) = (num("x"), num("y"));
                t = Affine::translate(x, y).then(t);
                if let Some(vb) = el_view_box(el) {
                    let w = el.attr("width").and_then(absolute_length).unwrap_or(vb[2]);
                    let h = el.attr("height").and_then(absolute_length).unwrap_or(vb[3]);
                    t = view_box_transform(vb, w, h, el.attr("preserveAspectRatio")).then(t);
                }
                self.children(id, &style, t, depth);
            }
            "g" | "a" | "switch" => self.children(id, &style, t, depth),
            "use" => {
                let target = el
                    .attr("href")
                    .and_then(|h| h.strip_prefix('#'))
                    .and_then(|h| self.ids.get(h).copied());
                if let Some(target) = target
                    && target != id
                {
                    let t = Affine::translate(num("x"), num("y")).then(t);
                    if self.doc.element(target).is_some_and(|e| e.name == "symbol") {
                        self.children(target, &style, t, depth + 4);
                    } else {
                        self.element(target, &style, t, depth + 4);
                    }
                }
            }
            "text" | "tspan" | "textPath" => self.image.note("text"),
            "image" => self.image.note("embedded images"),
            "foreignObject" => self.image.note("foreign objects"),
            _ => {
                if style.visible
                    && let Some(path) = shape(el, name)
                {
                    self.draw(&path, &style, t);
                }
            }
        }
        if pushed {
            self.image.items.push(Item::Pop);
        }
    }

    fn draw(&mut self, user: &[PathEl], style: &Style, t: Affine) {
        if user.is_empty() {
            return;
        }
        let budget = MAX_ELEMENTS.saturating_sub(self.image.element_count());
        if budget == 0 {
            return;
        }
        let bbox = bounds(user);
        let path: Vec<PathEl> = user.iter().take(budget).map(|e| map_el(*e, t)).collect();
        if let Some(paint) = self.paint(&style.fill, style.fill_opacity, style.color, bbox, t) {
            self.image.items.push(Item::Fill {
                path: path.clone(),
                paint,
                even_odd: style.even_odd,
            });
        }
        #[allow(clippy::cast_possible_truncation)]
        let width = (style.stroke_width * t.scale_factor()) as f32;
        if width > 0.0
            && width.is_finite()
            && let Some(paint) =
                self.paint(&style.stroke, style.stroke_opacity, style.color, bbox, t)
        {
            self.image.items.push(Item::Stroke { path, paint, width });
        }
    }

    fn paint(
        &mut self,
        p: &PaintRef,
        alpha: f32,
        current: Color,
        bbox: [f64; 4],
        t: Affine,
    ) -> Option<Paint> {
        let solid = |c: Color| Some(Paint::Solid(c.with_opacity(alpha)));
        match p {
            PaintRef::None => None,
            PaintRef::Color(c) => solid(*c),
            PaintRef::Current => solid(current),
            PaintRef::Url(id, fallback) => match self.gradient(id, alpha, bbox, t) {
                Some(g) => Some(g),
                None => fallback.and_then(solid),
            },
        }
    }

    /// The gradient `id` for a shape of user-space bounds `bbox` drawn with `t`.
    fn gradient(&mut self, id: &str, alpha: f32, bbox: [f64; 4], t: Affine) -> Option<Paint> {
        let &start = self.ids.get(id)?;
        let el = self.doc.element(start)?;
        if !matches!(el.name.as_str(), "linearGradient" | "radialGradient") {
            if el.name == "pattern" {
                self.image.note("patterns");
            }
            return None;
        }
        // Attributes and stops may come from the gradients it references (`href`).
        let mut chain = vec![start];
        let mut cur = el;
        while let Some(next) = cur
            .attr("href")
            .and_then(|h| h.strip_prefix('#'))
            .and_then(|h| self.ids.get(h).copied())
        {
            if chain.len() >= 8 || chain.contains(&next) {
                break;
            }
            chain.push(next);
            let Some(n) = self.doc.element(next) else {
                break;
            };
            cur = n;
        }
        let attr = |k: &str| {
            chain
                .iter()
                .filter_map(|&i| self.doc.element(i))
                .find_map(|e| e.attr(k).map(str::to_owned))
        };
        let mut stops = Vec::new();
        for &g in &chain {
            let Some(gel) = self.doc.element(g) else {
                continue;
            };
            for &s in &gel.children {
                let Some(sel) = self.doc.element(s) else {
                    continue;
                };
                if sel.name != "stop" {
                    continue;
                }
                let props = self.properties(sel);
                let get = |k: &str| {
                    props
                        .iter()
                        .rev()
                        .find(|(key, _)| key == k)
                        .map(|(_, v)| v.trim().to_owned())
                };
                let offset = get("offset").and_then(|o| fraction(&o)).unwrap_or(0.0);
                let c = get("stop-color")
                    .and_then(|c| color(&c, Color::BLACK))
                    .unwrap_or(Color::BLACK);
                let o = get("stop-opacity").and_then(|o| opacity(&o)).unwrap_or(1.0);
                let last = stops.last().map_or(0.0, |s: &Stop| s.offset);
                #[allow(clippy::cast_possible_truncation)]
                stops.push(Stop {
                    offset: (offset as f32).clamp(last, 1.0),
                    color: c.with_opacity(o * alpha),
                });
            }
            if !stops.is_empty() {
                break;
            }
        }
        match stops.as_slice() {
            [] => return None,
            [only] => return Some(Paint::Solid(only.color)),
            _ => {}
        }
        let user_space = attr("gradientUnits").as_deref() == Some("userSpaceOnUse");
        let units = if user_space {
            Affine::IDENTITY
        } else {
            let [x0, y0, x1, y1] = bbox;
            Affine::scale((x1 - x0).max(1e-9), (y1 - y0).max(1e-9)).then(Affine::translate(x0, y0))
        };
        let gt = attr("gradientTransform").map_or(Affine::IDENTITY, |s| transform(&s));
        let m = gt.then(units).then(t);
        let coord = |k: &str, default: f64| {
            attr(k).map_or(default, |v| {
                if user_space {
                    length(&v).unwrap_or(default)
                } else {
                    fraction(&v).unwrap_or(default)
                }
            })
        };
        let p = |x: f64, y: f64| {
            let (x, y) = m.apply(x, y);
            point(x, y)
        };
        if el.name == "linearGradient" {
            let (x1, y1) = (coord("x1", 0.0), coord("y1", 0.0));
            let (x2, y2) = (
                coord("x2", if user_space { 0.0 } else { 1.0 }),
                coord("y2", 0.0),
            );
            Some(Paint::Linear {
                start: p(x1, y1),
                end: p(x2, y2),
                stops,
            })
        } else {
            let half = if user_space { 0.0 } else { 0.5 };
            let (cx, cy) = (coord("cx", half), coord("cy", half));
            let r = coord("r", half);
            if attr("fx").is_some() || attr("fy").is_some() {
                self.image.note("focal radial gradients");
            }
            #[allow(clippy::cast_possible_truncation)]
            let radius = (r * m.scale_factor()) as f32;
            Some(Paint::Radial {
                center: p(cx, cy),
                start_radius: 0.0,
                end_radius: if radius.is_finite() {
                    radius.max(0.0)
                } else {
                    0.0
                },
                stops,
            })
        }
    }
}

fn point(x: f64, y: f64) -> Point {
    #[allow(clippy::cast_possible_truncation)]
    let c = |v: f64| {
        if v.is_finite() {
            v.clamp(-1e7, 1e7) as f32
        } else {
            0.0
        }
    };
    Point::new(c(x), c(y))
}

fn map_el(e: PathEl, t: Affine) -> PathEl {
    let m = |p: Point| {
        let (x, y) = t.apply(f64::from(p.x), f64::from(p.y));
        point(x, y)
    };
    match e {
        PathEl::MoveTo(p) => PathEl::MoveTo(m(p)),
        PathEl::LineTo(p) => PathEl::LineTo(m(p)),
        PathEl::QuadTo(a, p) => PathEl::QuadTo(m(a), m(p)),
        PathEl::CurveTo(a, b, p) => PathEl::CurveTo(m(a), m(b), m(p)),
        PathEl::Close => PathEl::Close,
    }
}

/// `[x0, y0, x1, y1]` of the points of a path (control points included).
fn bounds(path: &[PathEl]) -> [f64; 4] {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let mut add = |p: &Point| {
        let (x, y) = (f64::from(p.x), f64::from(p.y));
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    };
    for e in path {
        match e {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => add(p),
            PathEl::QuadTo(a, p) => {
                add(a);
                add(p);
            }
            PathEl::CurveTo(a, c, p) => {
                add(a);
                add(c);
                add(p);
            }
            PathEl::Close => {}
        }
    }
    if b.iter().all(|v| v.is_finite()) {
        b
    } else {
        [0.0, 0.0, 0.0, 0.0]
    }
}

/// The outline of a basic shape or path, in user space.
fn shape(el: &Element, name: &str) -> Option<Vec<PathEl>> {
    let num = |k: &str| el.attr(k).and_then(length);
    let mut p = PathBuilder::new(Affine::IDENTITY, MAX_ELEMENTS);
    match name {
        "path" => path_data(el.attr("d")?, &mut p),
        "rect" => {
            let (w, h) = (num("width")?, num("height")?);
            if w <= 0.0 || h <= 0.0 {
                return None;
            }
            let (rx, ry) = match (num("rx"), num("ry")) {
                (Some(rx), Some(ry)) => (rx, ry),
                (Some(r), None) | (None, Some(r)) => (r, r),
                (None, None) => (0.0, 0.0),
            };
            p.rect(
                num("x").unwrap_or(0.0),
                num("y").unwrap_or(0.0),
                w,
                h,
                rx,
                ry,
            );
        }
        "circle" => {
            let r = num("r")?;
            if r <= 0.0 {
                return None;
            }
            p.ellipse(num("cx").unwrap_or(0.0), num("cy").unwrap_or(0.0), r, r);
        }
        "ellipse" => {
            let (rx, ry) = (num("rx")?, num("ry")?);
            if rx <= 0.0 || ry <= 0.0 {
                return None;
            }
            p.ellipse(num("cx").unwrap_or(0.0), num("cy").unwrap_or(0.0), rx, ry);
        }
        "line" => {
            p.move_to(num("x1").unwrap_or(0.0), num("y1").unwrap_or(0.0));
            p.line_to(num("x2").unwrap_or(0.0), num("y2").unwrap_or(0.0));
        }
        "polyline" | "polygon" => {
            let n = numbers(el.attr("points")?);
            let (pairs, _) = n.as_chunks::<2>();
            let ([x0, y0], rest) = pairs.split_first()?;
            p.move_to(*x0, *y0);
            for [x, y] in rest {
                p.line_to(*x, *y);
            }
            if name == "polygon" {
                p.close();
            }
        }
        _ => return None,
    }
    (!p.els.is_empty()).then_some(p.els)
}

/// Reads SVG path data into `p`; stops at the first error (what was read is kept).
pub(crate) fn path_data(d: &str, p: &mut PathBuilder) {
    let mut s = Cursor::new(d);
    let mut cmd: Option<u8> = None;
    // Last control point of a curve command, for the smooth variants.
    let mut last_cubic: Option<(f64, f64)> = None;
    let mut last_quad: Option<(f64, f64)> = None;
    let mut steps = 0usize;
    loop {
        steps += 1;
        if steps > MAX_ELEMENTS {
            return;
        }
        s.skip_separators();
        let Some(c) = s.peek() else { return };
        if c.is_ascii_alphabetic() {
            s.bump();
            cmd = Some(c);
            if matches!(c, b'Z' | b'z') {
                p.close();
                last_cubic = None;
                last_quad = None;
                continue;
            }
        } else if cmd.is_none() {
            return;
        }
        let Some(c) = cmd else { return };
        let rel = c.is_ascii_lowercase();
        let (cx, cy) = p.current;
        let off = |x: f64, y: f64| if rel { (cx + x, cy + y) } else { (x, y) };
        let mut cubic = None;
        let mut quad = None;
        match c.to_ascii_uppercase() {
            b'M' => {
                let Some((x, y)) = s.pair() else { return };
                let (x, y) = off(x, y);
                p.move_to(x, y);
                // Further pairs are line-tos.
                cmd = Some(if rel { b'l' } else { b'L' });
            }
            b'L' => {
                let Some((x, y)) = s.pair() else { return };
                let (x, y) = off(x, y);
                p.line_to(x, y);
            }
            b'H' => {
                let Some(x) = s.number() else { return };
                p.line_to(if rel { cx + x } else { x }, cy);
            }
            b'V' => {
                let Some(y) = s.number() else { return };
                p.line_to(cx, if rel { cy + y } else { y });
            }
            b'C' => {
                let (Some(a), Some(b), Some(e)) = (s.pair(), s.pair(), s.pair()) else {
                    return;
                };
                let (a, b, e) = (off(a.0, a.1), off(b.0, b.1), off(e.0, e.1));
                p.curve_to(a.0, a.1, b.0, b.1, e.0, e.1);
                cubic = Some(b);
            }
            b'S' => {
                let (Some(b), Some(e)) = (s.pair(), s.pair()) else {
                    return;
                };
                let a = last_cubic.map_or((cx, cy), |(x, y)| (2.0 * cx - x, 2.0 * cy - y));
                let (b, e) = (off(b.0, b.1), off(e.0, e.1));
                p.curve_to(a.0, a.1, b.0, b.1, e.0, e.1);
                cubic = Some(b);
            }
            b'Q' => {
                let (Some(a), Some(e)) = (s.pair(), s.pair()) else {
                    return;
                };
                let (a, e) = (off(a.0, a.1), off(e.0, e.1));
                p.quad_to(a.0, a.1, e.0, e.1);
                quad = Some(a);
            }
            b'T' => {
                let Some(e) = s.pair() else { return };
                let a = last_quad.map_or((cx, cy), |(x, y)| (2.0 * cx - x, 2.0 * cy - y));
                let e = off(e.0, e.1);
                p.quad_to(a.0, a.1, e.0, e.1);
                quad = Some(a);
            }
            b'A' => {
                let (Some(rx), Some(ry), Some(rot)) = (s.number(), s.number(), s.number()) else {
                    return;
                };
                let (Some(large), Some(sweep), Some(e)) = (s.flag(), s.flag(), s.pair()) else {
                    return;
                };
                let e = off(e.0, e.1);
                p.arc_to(rx, ry, rot, large, sweep, e.0, e.1);
            }
            _ => return,
        }
        last_cubic = cubic;
        last_quad = quad;
    }
}

struct Cursor<'a> {
    s: &'a [u8],
    i: usize,
}

impl<'a> Cursor<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            s: s.as_bytes(),
            i: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn bump(&mut self) {
        self.i += 1;
    }

    fn skip_separators(&mut self) {
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_whitespace() || c == b',')
        {
            self.i += 1;
        }
    }

    fn number(&mut self) -> Option<f64> {
        self.skip_separators();
        let start = self.i;
        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.i += 1;
        }
        let mut digits = false;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
            digits = true;
        }
        if self.peek() == Some(b'.') {
            self.i += 1;
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.i += 1;
                digits = true;
            }
        }
        if !digits {
            self.i = start;
            return None;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            let save = self.i;
            self.i += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.i += 1;
            }
            if self.peek().is_some_and(|c| c.is_ascii_digit()) {
                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.i += 1;
                }
            } else {
                self.i = save;
            }
        }
        let text = std::str::from_utf8(self.s.get(start..self.i)?).ok()?;
        text.parse::<f64>().ok().filter(|v| v.is_finite())
    }

    fn pair(&mut self) -> Option<(f64, f64)> {
        Some((self.number()?, self.number()?))
    }

    /// An arc flag: a single `0` or `1`, possibly not followed by a separator.
    fn flag(&mut self) -> Option<bool> {
        self.skip_separators();
        let c = self.peek()?;
        self.i += 1;
        match c {
            b'0' => Some(false),
            b'1' => Some(true),
            _ => None,
        }
    }
}

/// All the numbers in a list (`viewBox`, `points`).
fn numbers(s: &str) -> Vec<f64> {
    let mut c = Cursor::new(s);
    let mut out = Vec::new();
    while let Some(n) = c.number() {
        out.push(n);
        if out.len() >= MAX_ELEMENTS {
            break;
        }
    }
    out
}

/// A length in user units (`12`, `12px`, `1.5pt`, `2mm`…); percentages are not lengths
/// here.
fn length(s: &str) -> Option<f64> {
    let s = s.trim();
    let split = s
        .find(|c: char| c.is_ascii_alphabetic() || c == '%')
        .unwrap_or(s.len());
    let (num, unit) = s.split_at(split);
    let v: f64 = num.trim().parse().ok().filter(|v: &f64| v.is_finite())?;
    let k = match unit.trim() {
        "" | "px" => 1.0,
        "pt" => 4.0 / 3.0,
        "pc" => 16.0,
        "mm" => 96.0 / 25.4,
        "cm" => 96.0 / 2.54,
        "in" => 96.0,
        "em" => 16.0,
        "ex" => 8.0,
        _ => return None,
    };
    Some(v * k)
}

/// A root `width` / `height`: a positive absolute length (not a percentage).
fn absolute_length(s: &str) -> Option<f64> {
    length(s).filter(|v| *v > 0.0)
}

/// `0.5` or `50%` as a fraction.
fn fraction(s: &str) -> Option<f64> {
    let s = s.trim();
    if let Some(p) = s.strip_suffix('%') {
        return p.trim().parse::<f64>().ok().map(|v| v / 100.0);
    }
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// An opacity in `0…1` (`0.4`, `40%`).
fn opacity(s: &str) -> Option<f32> {
    #[allow(clippy::cast_possible_truncation)]
    fraction(s).map(|v| (v as f32).clamp(0.0, 1.0))
}

fn paint_ref(s: &str, inherited: &PaintRef) -> PaintRef {
    let s = s.trim();
    match s {
        "none" | "transparent" => PaintRef::None,
        "currentColor" => PaintRef::Current,
        "inherit" => inherited.clone(),
        _ => {
            if let Some(rest) = s.strip_prefix("url(") {
                let (inner, after) = rest.split_once(')').unwrap_or((rest, ""));
                let id = inner
                    .trim()
                    .trim_matches(|c| c == '"' || c == '\'')
                    .trim_start_matches('#')
                    .to_owned();
                return PaintRef::Url(id, color(after.trim(), Color::BLACK));
            }
            color(s, Color::BLACK).map_or(PaintRef::Color(Color::BLACK), PaintRef::Color)
        }
    }
}

/// A CSS color: `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`, a name.
pub(crate) fn color(s: &str, current: Color) -> Option<Color> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if s == "currentColor" {
        return Some(current);
    }
    if let Some(hex) = s.strip_prefix('#') {
        let digits: Vec<u8> = hex
            .chars()
            .map(|c| c.to_digit(16).and_then(|d| u8::try_from(d).ok()))
            .collect::<Option<Vec<u8>>>()?;
        let pair = |i: usize| -> Option<u8> { Some(digits.get(i)? * 16 + digits.get(i + 1)?) };
        let single = |i: usize| -> Option<u8> { Some(digits.get(i)? * 17) };
        return match digits.len() {
            3 => Some(Color::rgb8(single(0)?, single(1)?, single(2)?, 1.0)),
            4 => Some(Color::rgb8(
                single(0)?,
                single(1)?,
                single(2)?,
                f32::from(single(3)?) / 255.0,
            )),
            6 => Some(Color::rgb8(pair(0)?, pair(2)?, pair(4)?, 1.0)),
            8 => Some(Color::rgb8(
                pair(0)?,
                pair(2)?,
                pair(4)?,
                f32::from(pair(6)?) / 255.0,
            )),
            _ => None,
        };
    }
    let lower = s.to_ascii_lowercase();
    if let Some(args) = lower
        .strip_prefix("rgba(")
        .or_else(|| lower.strip_prefix("rgb("))
    {
        let args = args.trim_end_matches(')');
        let parts: Vec<&str> = args
            .split(|c: char| c == ',' || c == '/' || c.is_whitespace())
            .filter(|p| !p.is_empty())
            .collect();
        let channel = |p: &str| -> Option<f32> {
            #[allow(clippy::cast_possible_truncation)]
            if let Some(pc) = p.strip_suffix('%') {
                pc.parse::<f32>().ok().map(|v| (v / 100.0).clamp(0.0, 1.0))
            } else {
                p.parse::<f32>().ok().map(|v| (v / 255.0).clamp(0.0, 1.0))
            }
        };
        let r = channel(parts.first()?)?;
        let g = channel(parts.get(1)?)?;
        let b = channel(parts.get(2)?)?;
        let a = parts.get(3).and_then(|a| opacity(a)).unwrap_or(1.0);
        return Some(Color::rgba(r, g, b, a));
    }
    let rgb = match lower.as_str() {
        "black" => 0x000000,
        "white" => 0xFFFFFF,
        "red" => 0xFF0000,
        "green" => 0x008000,
        "blue" => 0x0000FF,
        "yellow" => 0xFFFF00,
        "orange" => 0xFFA500,
        "purple" => 0x800080,
        "gray" | "grey" => 0x808080,
        "silver" => 0xC0C0C0,
        "maroon" => 0x800000,
        "olive" => 0x808000,
        "lime" => 0x00FF00,
        "aqua" | "cyan" => 0x00FFFF,
        "teal" => 0x008080,
        "navy" => 0x000080,
        "fuchsia" | "magenta" => 0xFF00FF,
        "pink" => 0xFFC0CB,
        "brown" => 0xA52A2A,
        "gold" => 0xFFD700,
        "indigo" => 0x4B0082,
        "violet" => 0xEE82EE,
        "coral" => 0xFF7F50,
        "salmon" => 0xFA8072,
        "tomato" => 0xFF6347,
        "crimson" => 0xDC143C,
        "darkgray" | "darkgrey" => 0xA9A9A9,
        "lightgray" | "lightgrey" => 0xD3D3D3,
        "dimgray" | "dimgrey" => 0x696969,
        "whitesmoke" => 0xF5F5F5,
        "gainsboro" => 0xDCDCDC,
        "skyblue" => 0x87CEEB,
        "steelblue" => 0x4682B4,
        "royalblue" => 0x4169E1,
        "dodgerblue" => 0x1E90FF,
        "darkblue" => 0x00008B,
        "darkgreen" => 0x006400,
        "darkred" => 0x8B0000,
        "forestgreen" => 0x228B22,
        "seagreen" => 0x2E8B57,
        "limegreen" => 0x32CD32,
        "turquoise" => 0x40E0D0,
        "tan" => 0xD2B48C,
        "beige" => 0xF5F5DC,
        "ivory" => 0xFFFFF0,
        "khaki" => 0xF0E68C,
        "lavender" => 0xE6E6FA,
        "plum" => 0xDDA0DD,
        "orchid" => 0xDA70D6,
        "chocolate" => 0xD2691E,
        "sienna" => 0xA0522D,
        "firebrick" => 0xB22222,
        "hotpink" => 0xFF69B4,
        "deeppink" => 0xFF1493,
        "slategray" | "slategrey" => 0x708090,
        "midnightblue" => 0x191970,
        _ => return None,
    };
    let [_, r, g, b] = u32::to_be_bytes(rgb);
    Some(Color::rgb8(r, g, b, 1.0))
}

/// An SVG `transform` list.
pub(crate) fn transform(s: &str) -> Affine {
    let mut out = Affine::IDENTITY;
    let mut rest = s;
    let mut count = 0;
    while let Some(open) = rest.find('(') {
        count += 1;
        if count > 64 {
            break;
        }
        let name = rest
            .get(..open)
            .unwrap_or("")
            .trim_matches(|c: char| c.is_whitespace() || c == ',');
        let after = rest.get(open + 1..).unwrap_or("");
        let close = after.find(')').unwrap_or(after.len());
        let args = numbers(after.get(..close).unwrap_or(""));
        rest = after.get(close + 1..).unwrap_or("");
        let a = |i: usize| args.get(i).copied();
        let t = match name {
            "matrix" => match args.as_slice() {
                [a, b, c, d, e, f, ..] => Affine([*a, *b, *c, *d, *e, *f]),
                _ => continue,
            },
            "translate" => Affine::translate(a(0).unwrap_or(0.0), a(1).unwrap_or(0.0)),
            "scale" => {
                let sx = a(0).unwrap_or(1.0);
                Affine::scale(sx, a(1).unwrap_or(sx))
            }
            "rotate" => {
                let r = Affine::rotate(a(0).unwrap_or(0.0));
                match (a(1), a(2)) {
                    (Some(cx), Some(cy)) => Affine::translate(-cx, -cy)
                        .then(r)
                        .then(Affine::translate(cx, cy)),
                    _ => r,
                }
            }
            "skewX" => Affine::skew_x(a(0).unwrap_or(0.0)),
            "skewY" => Affine::skew_y(a(0).unwrap_or(0.0)),
            _ => continue,
        };
        // `transform="A B"` applies B first, then A.
        out = t.then(out);
    }
    out
}

/// `prop: value; …` declarations.
fn declarations(s: &str) -> Vec<(String, String)> {
    s.split(';')
        .filter_map(|d| {
            let (k, v) = d.split_once(':')?;
            let v = v.trim().trim_end_matches("!important").trim();
            Some((k.trim().to_owned(), v.to_owned()))
        })
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

/// Simple rules of a `<style>` sheet (comments and at-rules dropped).
fn parse_css(text: &str, rules: &mut Vec<(String, Vec<(String, String)>)>) {
    let mut s = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("/*") {
        s.push_str(rest.get(..start).unwrap_or(""));
        rest = rest
            .get(start + 2..)
            .and_then(|r| r.find("*/").and_then(|e| r.get(e + 2..)))
            .unwrap_or("");
    }
    s.push_str(rest);
    let mut rest = s.as_str();
    while let Some(open) = rest.find('{') {
        if rules.len() > 10_000 {
            return;
        }
        let selectors = rest.get(..open).unwrap_or("").trim().to_owned();
        let after = rest.get(open + 1..).unwrap_or("");
        let close = after.find('}').unwrap_or(after.len());
        let body = after.get(..close).unwrap_or("");
        rest = after.get(close + 1..).unwrap_or("");
        if selectors.starts_with('@') {
            continue;
        }
        let decls = declarations(body);
        for sel in selectors.split(',') {
            let sel = sel.trim();
            if !sel.is_empty() {
                rules.push((sel.to_owned(), decls.clone()));
            }
        }
    }
}

fn selector_matches(selector: &str, tag: &str, classes: &[&str], id: Option<&str>) -> bool {
    if selector.contains(|c: char| c.is_whitespace() || matches!(c, '>' | '+' | '~' | ':' | '[')) {
        return false;
    }
    if selector == "*" {
        return true;
    }
    // `tag`, `.a`, `#b`, `tag.a.b`, `tag#b`.
    let mut parts = Vec::new();
    let mut cur = String::new();
    for c in selector.chars() {
        if (c == '.' || c == '#') && !cur.is_empty() {
            parts.push(std::mem::take(&mut cur));
        }
        cur.push(c);
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts.iter().all(|p| {
        if let Some(c) = p.strip_prefix('.') {
            classes.contains(&c)
        } else if let Some(i) = p.strip_prefix('#') {
            id == Some(i)
        } else {
            p == tag
        }
    })
}
