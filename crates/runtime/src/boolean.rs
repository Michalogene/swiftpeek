//! Unions, intersections and differences of outlines (`Shape.subtracting(_:)`…).
//!
//! The plane is cut into horizontal slabs at every vertex and every crossing. Inside a slab no
//! two edges cross, so the result is a list of trapezoids; the sides that separate the inside
//! from the outside are then joined end to end into closed outlines, which can be filled,
//! stroked or used as a clip like any other.

use std::collections::BTreeMap;

use swiftpeek_render::{PathEl, Point};

use crate::paint::flatten;

/// Which points of two shapes are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Boolean {
    Union,
    Intersection,
    Subtracting,
    SymmetricDifference,
}

impl Boolean {
    /// The method called `name`.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Some(match name {
            "union" => Self::Union,
            "intersection" => Self::Intersection,
            "subtracting" => Self::Subtracting,
            "symmetricDifference" => Self::SymmetricDifference,
            _ => return None,
        })
    }

    fn keeps(self, a: bool, b: bool) -> bool {
        match self {
            Self::Union => a || b,
            Self::Intersection => a && b,
            Self::Subtracting => a && !b,
            Self::SymmetricDifference => a != b,
        }
    }
}

/// Coordinates are rounded to this grid, so that ends that should meet do.
const GRID: f64 = 1024.0;

/// Edges beyond this count are not combined: the first outline is returned as it is.
const MAX_EDGES: usize = 6000;

/// Most slabs: thousands of tiny ones only come from noise.
const MAX_SLABS: usize = 20_000;

/// An edge going down (`y0 < y1`), and its winding.
#[derive(Debug, Clone, Copy)]
struct Edge {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    dir: i32,
    /// It belongs to the second shape.
    second: bool,
}

impl Edge {
    fn at(&self, y: f64) -> f64 {
        self.x0 + (self.x1 - self.x0) * ((y - self.y0) / (self.y1 - self.y0))
    }
}

fn snap(v: f32) -> f64 {
    let v = f64::from(v);
    if v.is_finite() {
        (v * GRID).round() / GRID
    } else {
        0.0
    }
}

fn edges(path: &[PathEl], second: bool, out: &mut Vec<Edge>) {
    let mut start = Point::default();
    let mut cur = Point::default();
    let mut line = |a: Point, b: Point| {
        let (ax, ay, bx, by) = (snap(a.x), snap(a.y), snap(b.x), snap(b.y));
        let edge = |x0, y0, x1, y1, dir| Edge {
            x0,
            y0,
            x1,
            y1,
            dir,
            second,
        };
        if ay < by {
            out.push(edge(ax, ay, bx, by, 1));
        } else if ay > by {
            out.push(edge(bx, by, ax, ay, -1));
        }
    };
    for e in flatten(path) {
        match e {
            PathEl::MoveTo(p) => {
                line(cur, start);
                start = p;
                cur = p;
            }
            PathEl::LineTo(p) | PathEl::QuadTo(_, p) | PathEl::CurveTo(_, _, p) => {
                line(cur, p);
                cur = p;
            }
            PathEl::Close => {
                line(cur, start);
                cur = start;
            }
        }
    }
    line(cur, start);
}

/// A point of the result, on a fine grid.
type Node = (i64, i64);

#[allow(clippy::cast_possible_truncation)]
fn node(x: f64, y: f64) -> Node {
    ((x * GRID).round() as i64, (y * GRID).round() as i64)
}

/// `a op b`, as closed polygons (non-zero winding).
pub(crate) fn combine(a: &[PathEl], b: &[PathEl], op: Boolean) -> Vec<PathEl> {
    let mut all = Vec::new();
    edges(a, false, &mut all);
    edges(b, true, &mut all);
    if all.len() > MAX_EDGES {
        return a.to_vec();
    }
    let mut ys: Vec<f64> = all.iter().flat_map(|e| [e.y0, e.y1]).collect();
    for (i, p) in all.iter().enumerate() {
        for q in all.iter().skip(i + 1) {
            if let Some(y) = crossing(p, q) {
                ys.push(y);
            }
        }
    }
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < 0.5 / GRID);
    if ys.len() > MAX_SLABS {
        return a.to_vec();
    }
    all.sort_by(|p, q| p.y0.total_cmp(&q.y0));
    // The outline, the inside on the right of each side going down.
    let mut sides: Vec<(Node, Node)> = Vec::new();
    // The inside at the bottom of the slab above.
    let mut above: Vec<(i64, i64)> = Vec::new();
    let mut active: Vec<Edge> = Vec::new();
    let mut next = 0;
    for w in ys.windows(2) {
        let &[top, bottom] = w else { continue };
        while let Some(e) = all.get(next).filter(|e| e.y0 <= top + 0.25 / GRID) {
            active.push(*e);
            next += 1;
        }
        active.retain(|e| e.y1 >= bottom - 0.25 / GRID);
        let mid = f64::midpoint(top, bottom);
        active.sort_by(|p, q| p.at(mid).total_cmp(&q.at(mid)));
        let (mut wa, mut wb) = (0, 0);
        let mut inside = false;
        let mut tops: Vec<i64> = Vec::new();
        let mut bottoms: Vec<i64> = Vec::new();
        for e in &active {
            if e.second {
                wb += e.dir;
            } else {
                wa += e.dir;
            }
            let now = op.keeps(wa != 0, wb != 0);
            if now != inside {
                let (t, b) = (node(e.at(top), top), node(e.at(bottom), bottom));
                sides.push(if now { (b, t) } else { (t, b) });
                tops.push(t.0);
                bottoms.push(b.0);
                inside = now;
            }
        }
        horizontal(&above, &pairs(&tops), node(0.0, top).1, &mut sides);
        above = pairs(&bottoms);
        if next >= all.len() && active.is_empty() {
            break;
        }
    }
    if let Some(&last) = ys.last() {
        horizontal(&above, &[], node(0.0, last).1, &mut sides);
    }
    join(&sides)
}

fn pairs(xs: &[i64]) -> Vec<(i64, i64)> {
    xs.as_chunks::<2>()
        .0
        .iter()
        .map(|[a, b]| (*a, *b))
        .filter(|(a, b)| a < b)
        .collect()
}

/// The height at which two edges cross, inside both.
fn crossing(p: &Edge, q: &Edge) -> Option<f64> {
    let (lo, hi) = (p.y0.max(q.y0), p.y1.min(q.y1));
    if lo >= hi {
        return None;
    }
    let (d0, d1) = (p.at(lo) - q.at(lo), p.at(hi) - q.at(hi));
    if d0 * d1 >= 0.0 {
        return None;
    }
    Some(lo + (hi - lo) * (d0 / (d0 - d1)))
}

/// The horizontal sides at `y`, where the inside above and the inside below differ.
fn horizontal(above: &[(i64, i64)], below: &[(i64, i64)], y: i64, out: &mut Vec<(Node, Node)>) {
    let mut xs: Vec<i64> = (above.iter().chain(below))
        .flat_map(|s| [s.0, s.1])
        .collect();
    xs.sort_unstable();
    xs.dedup();
    let covers = |spans: &[(i64, i64)], a: i64, b: i64| spans.iter().any(|s| s.0 <= a && b <= s.1);
    for w in xs.windows(2) {
        let &[a, b] = w else { continue };
        match (covers(above, a, b), covers(below, a, b)) {
            (true, false) => out.push(((b, y), (a, y))),
            (false, true) => out.push(((a, y), (b, y))),
            _ => {}
        }
    }
}

/// Joins sides end to end.
fn join(sides: &[(Node, Node)]) -> Vec<PathEl> {
    let mut from: BTreeMap<Node, Vec<Node>> = BTreeMap::new();
    for &(a, b) in sides {
        if a != b {
            from.entry(a).or_default().push(b);
        }
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    let point = |n: Node| Point::new((n.0 as f64 / GRID) as f32, (n.1 as f64 / GRID) as f32);
    let mut out = Vec::new();
    while let Some((&start, _)) = from.iter().next() {
        let mut ring = vec![start];
        let mut cur = start;
        while let Some(list) = from.get_mut(&cur) {
            let next = list.pop();
            if list.is_empty() {
                from.remove(&cur);
            }
            let Some(n) = next else { break };
            if n == start {
                break;
            }
            // Straight on: one side instead of two.
            if let [.., p, q] = ring[..]
                && turn(p, q, n) == 0
            {
                ring.pop();
            }
            ring.push(n);
            cur = n;
        }
        if let [first, .., p, q] = ring[..]
            && turn(p, q, first) == 0
        {
            ring.pop();
        }
        if ring.len() < 3 {
            continue;
        }
        let mut points = ring.into_iter().map(point);
        out.extend(points.next().map(PathEl::MoveTo));
        out.extend(points.map(PathEl::LineTo));
        out.push(PathEl::Close);
    }
    out
}

fn turn(a: Node, b: Node, c: Node) -> i128 {
    let d = |p: Node, q: Node| (i128::from(q.0 - p.0), i128::from(q.1 - p.1));
    let (u, v) = (d(a, b), d(b, c));
    u.0 * v.1 - u.1 * v.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f32, y: f32, side: f32) -> Vec<PathEl> {
        vec![
            PathEl::MoveTo(Point::new(x, y)),
            PathEl::LineTo(Point::new(x + side, y)),
            PathEl::LineTo(Point::new(x + side, y + side)),
            PathEl::LineTo(Point::new(x, y + side)),
            PathEl::Close,
        ]
    }

    fn area(path: &[PathEl]) -> f32 {
        let (mut sum, mut start, mut cur) = (0.0, Point::default(), Point::default());
        for e in path {
            let to = match e {
                PathEl::MoveTo(p) => {
                    start = *p;
                    cur = *p;
                    continue;
                }
                PathEl::LineTo(p) => *p,
                _ => start,
            };
            sum += cur.x * to.y - to.x * cur.y;
            cur = to;
        }
        sum / 2.0
    }

    #[test]
    fn overlapping_squares() {
        let (a, b) = (square(0.0, 0.0, 10.0), square(5.0, 5.0, 10.0));
        for (op, expected) in [
            (Boolean::Union, 175.0),
            (Boolean::Intersection, 25.0),
            (Boolean::Subtracting, 75.0),
            (Boolean::SymmetricDifference, 150.0),
        ] {
            let r = combine(&a, &b, op);
            assert!((area(&r).abs() - expected).abs() < 0.1, "{op:?}: {r:?}");
        }
        // The union is one outline of eight corners.
        let u = combine(&a, &b, Boolean::Union);
        assert_eq!(u.len(), 9, "{u:?}");
    }

    #[test]
    fn a_hole_and_disjoint_shapes() {
        let hole = combine(
            &square(0.0, 0.0, 10.0),
            &square(3.0, 3.0, 4.0),
            Boolean::Subtracting,
        );
        assert!((area(&hole).abs() - 84.0).abs() < 0.1, "{hole:?}");
        let moves = |p: &[PathEl]| p.iter().filter(|e| matches!(e, PathEl::MoveTo(_))).count();
        assert_eq!(moves(&hole), 2);
        let far = combine(
            &square(0.0, 0.0, 10.0),
            &square(30.0, 0.0, 10.0),
            Boolean::Union,
        );
        assert_eq!(moves(&far), 2);
        assert!(combine(&far, &far, Boolean::Subtracting).is_empty());
    }

    #[test]
    fn odd_input_does_not_panic() {
        let nan = vec![
            PathEl::LineTo(Point::new(f32::NAN, 1.0)),
            PathEl::LineTo(Point::new(f32::INFINITY, -1.0)),
            PathEl::Close,
        ];
        combine(&nan, &square(0.0, 0.0, 1.0), Boolean::Union);
        combine(&[], &[], Boolean::Union);
    }
}
