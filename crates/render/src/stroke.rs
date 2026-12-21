//! Line styles of open and arbitrary paths: caps, joins and dashes, as closed outlines built
//! with plain arithmetic (kurbo's round caps and joins call `sin` / `cos`), and trimmed paths.

use crate::{PathEl, Point};

/// `CGLineCap`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Cap {
    /// `.butt`.
    #[default]
    Butt,
    /// `.round`.
    Round,
    /// `.square`.
    Square,
}

/// `CGLineJoin`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Join {
    /// `.miter`.
    #[default]
    Miter,
    /// `.round`.
    Round,
    /// `.bevel`.
    Bevel,
}

/// `StrokeStyle`.
#[derive(Debug, Clone, PartialEq)]
pub struct StrokeStyle {
    /// Line width in points.
    pub width: f32,
    /// Ends of open lines and dashes.
    pub cap: Cap,
    /// Corners.
    pub join: Join,
    /// Longest miter, as a multiple of the line width.
    pub miter_limit: f32,
    /// Lengths of dashes and gaps, alternately.
    pub dash: Vec<f32>,
    /// Where the pattern starts.
    pub dash_phase: f32,
}

impl Default for StrokeStyle {
    fn default() -> Self {
        Self::new(1.0)
    }
}

impl StrokeStyle {
    /// A plain line.
    #[must_use]
    pub fn new(width: f32) -> Self {
        Self {
            width,
            cap: Cap::Butt,
            join: Join::Miter,
            miter_limit: 10.0,
            dash: Vec::new(),
            dash_phase: 0.0,
        }
    }

    /// Butt caps, miter joins and no dash: what [`crate::Item::Stroke`] draws.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        self.cap == Cap::Butt && self.join == Join::Miter && self.dash.is_empty()
    }
}

/// Most dashes drawn for one path.
const MAX_DASHES: usize = 4096;

/// A flattened subpath: its points, whether each is a corner of the path (rather than a point
/// of a curve) and whether it is closed.
#[derive(Debug, Clone, Default)]
struct Line {
    points: Vec<(Point, bool)>,
    closed: bool,
}

impl Line {
    fn from(p: Point) -> Self {
        Self {
            points: vec![(p, true)],
            closed: false,
        }
    }

    /// The points, the first one repeated at the end of a closed line.
    fn loop_points(&self) -> Vec<(Point, bool)> {
        let mut pts = self.points.clone();
        if self.closed
            && let Some(&p) = pts.first()
        {
            pts.push(p);
        }
        pts
    }
}

fn dist(a: Point, b: Point) -> f32 {
    ((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)).sqrt()
}

fn between(a: Point, b: Point, t: f32) -> Point {
    Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

/// Calls `f(t)` at the ends of equal steps of `0…1` (without 0), for a curve whose control
/// polygon has length `len`.
fn each_step(len: f32, mut f: impl FnMut(f32)) {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = if len.is_finite() {
        (len * 2.0).ceil().clamp(1.0, 256.0) as u16
    } else {
        1
    };
    for i in 1..=n {
        f(f32::from(i) / f32::from(n));
    }
}

/// `path` as polylines.
fn lines(path: &[PathEl]) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut cur = Point::new(0.0, 0.0);
    let push = |out: &mut Vec<Line>, p: Point, corner: bool| {
        if let Some(l) = out.last_mut() {
            match l.points.last_mut() {
                Some((q, c)) if dist(*q, p) < 1e-4 => *c |= corner,
                _ => l.points.push((p, corner)),
            }
        }
    };
    for e in path {
        // After `close`, drawing goes on from the start of the closed subpath.
        if !matches!(e, PathEl::MoveTo(_) | PathEl::Close) && out.last().is_none_or(|l| l.closed) {
            out.push(Line::from(cur));
        }
        match *e {
            PathEl::MoveTo(p) => {
                out.push(Line::from(p));
                cur = p;
            }
            PathEl::LineTo(p) => {
                push(&mut out, p, true);
                cur = p;
            }
            PathEl::QuadTo(c, p) => {
                each_step(dist(cur, c) + dist(c, p), |t| {
                    let u = 1.0 - t;
                    let q = Point::new(
                        u * u * cur.x + 2.0 * u * t * c.x + t * t * p.x,
                        u * u * cur.y + 2.0 * u * t * c.y + t * t * p.y,
                    );
                    push(&mut out, q, t >= 1.0);
                });
                cur = p;
            }
            PathEl::CurveTo(a, b, p) => {
                each_step(dist(cur, a) + dist(a, b) + dist(b, p), |t| {
                    let u = 1.0 - t;
                    let (w0, w1) = (u * u * u, 3.0 * u * u * t);
                    let (w2, w3) = (3.0 * u * t * t, t * t * t);
                    let q = Point::new(
                        w0 * cur.x + w1 * a.x + w2 * b.x + w3 * p.x,
                        w0 * cur.y + w1 * a.y + w2 * b.y + w3 * p.y,
                    );
                    push(&mut out, q, t >= 1.0);
                });
                cur = p;
            }
            PathEl::Close => {
                if let Some(l) = out.last_mut().filter(|l| !l.closed) {
                    l.closed = true;
                    if let Some(&(first, _)) = l.points.first() {
                        cur = first;
                        if l.points.len() > 1
                            && l.points.last().is_some_and(|(p, _)| dist(*p, first) < 1e-4)
                        {
                            l.points.pop();
                        }
                    }
                }
            }
        }
    }
    out
}

/// Cuts `line` into dashes.
fn dashed(line: &Line, dash: &[f32], phase: f32, out: &mut Vec<Line>) {
    let pattern: Vec<f32> = dash
        .iter()
        .map(|d| if d.is_finite() { d.max(0.0) } else { 0.0 })
        .collect();
    let total: f32 = pattern.iter().sum();
    if pattern.is_empty() || total <= 1e-3 {
        out.push(line.clone());
        return;
    }
    let len = |i: usize| pattern.get(i % pattern.len()).copied().unwrap_or(total);
    // Where the pattern is at the start of the line (an odd pattern runs twice).
    let period = if pattern.len() % 2 == 1 {
        total * 2.0
    } else {
        total
    };
    let mut at = if phase.is_finite() {
        phase - (phase / period).floor() * period
    } else {
        0.0
    };
    let mut i = 0usize;
    while at >= len(i) && i <= pattern.len() * 2 {
        at -= len(i);
        i += 1;
    }
    let mut left = (len(i) - at).max(1e-4);
    let mut on = i.is_multiple_of(2);
    let pts = line.loop_points();
    let mut cur: Vec<(Point, bool)> = Vec::new();
    if on {
        cur.extend(pts.first().map(|p| (p.0, true)));
    }
    let start = out.len();
    for w in pts.windows(2) {
        let [(a, _), (b, corner)] = *w else { continue };
        let seg = dist(a, b);
        let mut done = 0.0;
        while seg - done > left {
            if out.len() - start > MAX_DASHES {
                return;
            }
            done += left;
            let p = between(a, b, done / seg);
            if on {
                cur.push((p, true));
                out.push(Line {
                    points: std::mem::take(&mut cur),
                    closed: false,
                });
            } else {
                cur = vec![(p, true)];
            }
            on = !on;
            i += 1;
            left = len(i).max(1e-4);
        }
        left -= seg - done;
        if on {
            cur.push((b, corner));
        }
    }
    if on && cur.len() > 1 {
        out.push(Line {
            points: cur,
            closed: false,
        });
    }
}

/// Appends a polygon, always turning the same way so that overlapping pieces add up under the
/// nonzero rule.
fn polygon<const N: usize>(els: &mut Vec<PathEl>, mut pts: [Point; N]) {
    let area: f32 = pts
        .iter()
        .zip(pts.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    if area < 0.0 {
        pts.reverse();
    }
    for (i, p) in pts.into_iter().enumerate() {
        els.push(if i == 0 {
            PathEl::MoveTo(p)
        } else {
            PathEl::LineTo(p)
        });
    }
    els.push(PathEl::Close);
}

/// Appends a disc, turning like [`polygon`].
fn disc(els: &mut Vec<PathEl>, c: Point, r: f32) {
    const KAPPA: f32 = 0.552_284_8;
    let k = r * KAPPA;
    let p = |x: f32, y: f32| Point::new(c.x + x, c.y + y);
    els.extend([
        PathEl::MoveTo(p(r, 0.0)),
        PathEl::CurveTo(p(r, k), p(k, r), p(0.0, r)),
        PathEl::CurveTo(p(-k, r), p(-r, k), p(-r, 0.0)),
        PathEl::CurveTo(p(-r, -k), p(-k, -r), p(0.0, -r)),
        PathEl::CurveTo(p(k, -r), p(r, -k), p(r, 0.0)),
        PathEl::Close,
    ]);
}

fn unit(a: Point, b: Point) -> (f32, f32) {
    let d = dist(a, b).max(1e-6);
    ((b.x - a.x) / d, (b.y - a.y) / d)
}

/// Appends the corner at `p` between the directions `u` and `v` of a line of half-width `h`.
fn joint(
    els: &mut Vec<PathEl>,
    p: Point,
    (u, v): ((f32, f32), (f32, f32)),
    h: f32,
    (join, limit): (Join, f32),
) {
    let cross = u.0 * v.1 - u.1 * v.0;
    let dot = u.0 * v.0 + u.1 * v.1;
    if cross.abs() < 1e-5 && dot > 0.0 {
        return;
    }
    if join == Join::Round {
        disc(els, p, h);
        return;
    }
    // The outer side of the turn.
    let s = if cross > 0.0 { h } else { -h };
    let a = Point::new(p.x + u.1 * s, p.y - u.0 * s);
    let b = Point::new(p.x + v.1 * s, p.y - v.0 * s);
    // Miter length over line width: 1 / sin(θ / 2), with cos θ = -dot.
    let sin2 = (1.0 + dot) / 2.0;
    if join == Join::Miter && sin2 > 1e-6 && 1.0 / sin2 <= limit * limit {
        // The tip is along the bisector of the two outer normals.
        let k = s / (1.0 + dot);
        let tip = Point::new(p.x + (u.1 + v.1) * k, p.y - (u.0 + v.0) * k);
        polygon(els, [p, a, tip, b]);
    } else {
        polygon(els, [p, a, b]);
    }
}

/// The outline of `path` stroked in `style`, to fill with the nonzero rule.
#[must_use]
pub fn stroke_outline(path: &[PathEl], style: &StrokeStyle) -> Vec<PathEl> {
    let mut els = Vec::new();
    if !style.width.is_finite() || style.width <= 0.0 {
        return els;
    }
    let h = style.width.min(1000.0) / 2.0;
    let mut subpaths = lines(path);
    if !style.dash.is_empty() {
        let mut out = Vec::new();
        for l in &subpaths {
            dashed(l, &style.dash, style.dash_phase, &mut out);
        }
        subpaths = out;
    }
    for l in &subpaths {
        stroke_line(&mut els, l, h, style);
    }
    els
}

fn stroke_line(els: &mut Vec<PathEl>, l: &Line, h: f32, style: &StrokeStyle) {
    let pts = &l.points;
    let (Some(&(first, _)), Some(&(last, _))) = (pts.first(), pts.last()) else {
        return;
    };
    if pts.len() < 2 {
        // A dot: only caps draw something.
        let at = |x: f32, y: f32| Point::new(first.x + x, first.y + y);
        match style.cap {
            Cap::Round => disc(els, first, h),
            Cap::Square => polygon(els, [at(-h, -h), at(h, -h), at(h, h), at(-h, h)]),
            Cap::Butt => {}
        }
        return;
    }
    let n = pts.len();
    let at = |i: usize| pts.get(i % n).copied().unwrap_or((first, true));
    let segments = if l.closed { n } else { n - 1 };
    for i in 0..segments {
        let (mut a, mut b) = (at(i).0, at(i + 1).0);
        let (ux, uy) = unit(a, b);
        if style.cap == Cap::Square && !l.closed {
            if i == 0 {
                a = Point::new(a.x - ux * h, a.y - uy * h);
            }
            if i + 1 == segments {
                b = Point::new(b.x + ux * h, b.y + uy * h);
            }
        }
        let (nx, ny) = (-uy * h, ux * h);
        polygon(
            els,
            [
                Point::new(a.x + nx, a.y + ny),
                Point::new(b.x + nx, b.y + ny),
                Point::new(b.x - nx, b.y - ny),
                Point::new(a.x - nx, a.y - ny),
            ],
        );
        // The corner at the end of this segment.
        if i + 1 < segments || l.closed {
            let (p, corner) = at(i + 1);
            let dirs = (unit(at(i).0, p), unit(p, at(i + 2).0));
            // Inside a curve the turn is tiny: a miter keeps the edge smooth.
            let join = if corner { style.join } else { Join::Miter };
            joint(els, p, dirs, h, (join, style.miter_limit.max(1.0)));
        }
    }
    if style.cap == Cap::Round && !l.closed {
        disc(els, first, h);
        disc(els, last, h);
    }
}

/// The part `from…to` (fractions of the length) of `path`, like `Shape.trim(from:to:)`.
#[must_use]
pub fn trim_path(path: &[PathEl], from: f32, to: f32) -> Vec<PathEl> {
    let clamp = |v: f32| if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) };
    let (from, to) = (clamp(from), clamp(to));
    if from <= 0.0 && to >= 1.0 {
        return path.to_vec();
    }
    let subpaths: Vec<Vec<(Point, bool)>> = lines(path).iter().map(Line::loop_points).collect();
    let segment = |w: &[(Point, bool)]| match *w {
        [(a, _), (b, _)] => dist(a, b),
        _ => 0.0,
    };
    let total: f32 = subpaths
        .iter()
        .flat_map(|l| l.windows(2))
        .map(segment)
        .sum();
    let (lo, hi) = (from * total, to * total);
    let mut out = Vec::new();
    if hi.is_nan() || hi <= lo {
        return out;
    }
    let mut pos = 0.0;
    for pts in &subpaths {
        let mut pen = false;
        for w in pts.windows(2) {
            let [(a, _), (b, _)] = *w else { continue };
            let len = dist(a, b);
            let (s, e) = (pos, pos + len);
            pos = e;
            if e <= lo || s >= hi || len <= 0.0 {
                continue;
            }
            let p = |d: f32| between(a, b, ((d - s) / len).clamp(0.0, 1.0));
            if !pen {
                out.push(PathEl::MoveTo(p(lo.max(s))));
                pen = true;
            }
            out.push(PathEl::LineTo(p(hi.min(e))));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Vec<PathEl> {
        vec![
            PathEl::MoveTo(Point::new(0.0, 0.0)),
            PathEl::LineTo(Point::new(10.0, 0.0)),
            PathEl::LineTo(Point::new(10.0, 10.0)),
            PathEl::LineTo(Point::new(0.0, 10.0)),
            PathEl::Close,
        ]
    }

    fn moves(els: &[PathEl]) -> usize {
        els.iter()
            .filter(|e| matches!(e, PathEl::MoveTo(_)))
            .count()
    }

    #[test]
    fn trims_by_length() {
        assert_eq!(
            trim_path(&square(), 0.25, 0.5),
            vec![
                PathEl::MoveTo(Point::new(10.0, 0.0)),
                PathEl::LineTo(Point::new(10.0, 10.0)),
            ]
        );
        assert!(trim_path(&square(), 0.5, 0.5).is_empty());
        assert_eq!(trim_path(&square(), 0.0, 1.0), square());
        assert!(trim_path(&square(), f32::NAN, 0.1).len() > 1);
    }

    #[test]
    fn dashes_and_caps() {
        let line = [
            PathEl::MoveTo(Point::new(0.0, 0.0)),
            PathEl::LineTo(Point::new(100.0, 0.0)),
        ];
        let dashed = |dash: Vec<f32>, dash_phase: f32, cap: Cap| {
            let style = StrokeStyle {
                dash,
                dash_phase,
                cap,
                ..StrokeStyle::new(2.0)
            };
            moves(&stroke_outline(&line, &style))
        };
        assert_eq!(dashed(vec![10.0, 10.0], 0.0, Cap::Butt), 5);
        assert_eq!(dashed(vec![10.0, 10.0], 10.0, Cap::Butt), 5);
        assert_eq!(dashed(vec![10.0], 0.0, Cap::Butt), 5);
        assert_eq!(dashed(Vec::new(), 0.0, Cap::Round), 3);
        // A pattern of zeros or nonsense draws the whole line instead of looping.
        for dash in [vec![0.0], vec![f32::NAN, -1.0], vec![0.0, 1e-9]] {
            assert_eq!(dashed(dash, 0.0, Cap::Butt), 1);
        }
        // Tiny dashes stop at the limit.
        assert!(dashed(vec![0.005, 0.005], f32::NAN, Cap::Butt) <= MAX_DASHES + 2);
    }

    #[test]
    fn joins_close_the_corners() {
        // Four sides and four corners.
        for join in [Join::Miter, Join::Round, Join::Bevel] {
            let style = StrokeStyle {
                join,
                ..StrokeStyle::new(2.0)
            };
            assert_eq!(moves(&stroke_outline(&square(), &style)), 8);
        }
        assert!(stroke_outline(&square(), &StrokeStyle::new(f32::NAN)).is_empty());
    }
}
