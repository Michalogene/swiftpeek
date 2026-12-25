//! The geometry of a chart: domains, ticks, plot rectangle, frames of the marks, curves, and
//! the annotations, which are views placed around the marks once the chart has a size.

use std::collections::BTreeMap;

use swiftpeek_interp::Value;
use swiftpeek_layout::{Alignment, HAlign, Kind, Rect, VAlign};
use swiftpeek_render::{PathEl, Point, Shape};
use swiftpeek_text::{TextAlign, TextSystem};

use crate::build::{Builder, Env};
use crate::chart::{number_text, ticks_of, value_text};
use crate::paint::fit_text;
use crate::tree::{
    ChartDraw, ChartMark, ChartValue, Curve, Draw, Fill, MarkKind, MarkSize, NodeId, NumAxis,
    NumTick, TextDraw, TickPick,
};

/// Between the plot and the labels of the y axis.
pub(crate) const LABEL_GAP: f32 = 6.0;

/// Automatic bar width, as a fraction of the category band (this and the measures below: iOS 18.6
/// Simulator, `conformance/probes/ProbeCharts.swift` and `ProbeBars.swift`).
const BAR_RATIO: f32 = 0.7;

/// Automatic width of a bar at a number, which has no band.
const BAR_AT_NUMBER: f32 = 8.0;

/// Radius of the corners at the value of a bar.
const BAR_CORNER: f32 = 2.0;

/// Above the name of a category that sits over its horizontal bar.
pub(crate) const NAME_TOP: f32 = 4.3;

/// Between a mark and its annotation. **Estimated**.
const NOTE_GAP: f32 = 4.0;

/// `.annotation(position:alignment:spacing:) { … }` on a mark.
pub(crate) struct Note {
    pub(crate) position: String,
    pub(crate) alignment: Alignment,
    pub(crate) spacing: Option<f32>,
    pub(crate) content: Value,
}

/// The annotations of a chart, placed once its frame is known.
pub(crate) struct Annotated {
    /// The chart's node.
    chart: NodeId,
    draw: ChartDraw,
    /// Mark, note, content node, `Position` node around it.
    notes: Vec<(usize, Note, NodeId, NodeId)>,
}

/// The intervals an axis has when the code does not ask for a number of marks.
const AUTO_INTERVALS: usize = 3;

/// A range of numbers opened up when it is a single value.
fn opened(lo: f64, hi: f64) -> (f64, f64) {
    let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    if (hi - lo).abs() >= 1e-12 {
        (lo, hi)
    } else if hi.abs() < 1e-12 {
        (lo, 1.0)
    } else if hi > 0.0 {
        let lo = lo.min(0.0);
        (lo, hi.max(lo + 1.0))
    } else {
        (lo, 0.0)
    }
}

/// The step of the marks of `lo…hi` for about `wanted` intervals, and the domain rounded to it:
/// 1, 2, 2.5 or 5 times a power of ten, in whole numbers unless the range is a fraction of one.
/// The step with the closest number of intervals wins, then the tightest domain, then the
/// smallest step (iOS 18.5: `ProbeTicks`, the same at every height). `rounded`: the axis runs
/// to its rounded domain; the marks of a fixed domain stay inside it.
fn nice(lo: f64, hi: f64, wanted: usize, rounded: bool) -> (f64, f64, f64) {
    let (lo, hi) = opened(lo, hi);
    let range = hi - lo;
    #[allow(clippy::cast_precision_loss)]
    let wanted = wanted.max(1) as f64;
    let mut mag = 1.0_f64;
    for _ in 0..400 {
        if mag * 10.0 <= range {
            mag *= 10.0;
        } else if mag > range {
            mag /= 10.0;
        } else {
            break;
        }
    }
    // The score (distance to `wanted`, length of the domain), and what it scores.
    let mut best = ((f64::INFINITY, f64::INFINITY), (lo, hi, range));
    // From the smallest step, so that a tie keeps it.
    for power in [mag / 100.0, mag / 10.0, mag, mag * 10.0] {
        for unit in [1.0, 2.0, 2.5, 5.0] {
            let step = power * unit;
            let whole = (step - step.round()).abs() < 1e-9 && step > 0.5;
            if !(whole || range < 0.5) || step <= 0.0 {
                continue;
            }
            let from = (lo / step + 1e-9).floor() * step;
            let to = (hi / step - 1e-9).ceil() * step;
            let intervals = if rounded {
                ((to - from) / step).round()
            } else {
                range / step
            };
            let score = ((intervals - wanted).abs(), to - from);
            let (s, _) = best;
            if score.0 < s.0 - 1e-9 || (score.0 < s.0 + 1e-9 && score.1 < s.1 - 1e-9 * range) {
                best = (score, (from, to, step));
            }
        }
    }
    best.1
}

/// One axis of the plot.
#[derive(Debug, Clone)]
pub(crate) enum Scale {
    /// No value on this axis.
    None,
    /// Categories in order of appearance.
    Cat(Vec<String>),
    /// A linear domain and its ticks.
    Num { lo: f64, hi: f64, step: f64 },
}

/// The multiples of `step` in `lo…hi`.
fn multiples(lo: f64, hi: f64, step: f64) -> Vec<f64> {
    let mut out = Vec::new();
    if !(step > 0.0 && hi >= lo && step.is_finite()) {
        return out;
    }
    let first = (lo / step - 1e-9).ceil();
    let mut i = 0.0_f64;
    while out.len() < 50 {
        let t = (first + i) * step;
        if t > hi + step * 1e-6 {
            break;
        }
        // No `-0`.
        out.push(t + 0.0);
        i += 1.0;
    }
    out
}

impl NumAxis {
    /// The scale of an axis of numbers; `None` when the axis has no number.
    pub(crate) fn scale(&self, c: &ChartDraw, x: bool) -> Option<Scale> {
        let wanted = match self.pick {
            TickPick::Count(n) => n,
            _ => AUTO_INTERVALS,
        };
        let step_of = |auto: f64| match self.pick {
            TickPick::Stride(s) => s,
            _ => auto,
        };
        let vertical = vertical_bars(c);
        let ext = extents(&c.marks, vertical);
        let vals = num_values(c, &ext, vertical, x);
        if vals.is_empty() {
            return None;
        }
        if let Some((lo, hi)) = if x { c.x_domain } else { c.y_domain } {
            let (_, _, step) = nice(lo, hi, wanted, false);
            return Some(Scale::Num {
                lo,
                hi,
                step: step_of(step),
            });
        }
        let mut lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
        let mut hi = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if if x { c.x_zero } else { c.y_zero } {
            lo = lo.min(0.0);
            hi = hi.max(0.0);
        }
        if matches!(self.pick, TickPick::Values(_)) {
            // The marks are given: the axis ends with the numbers of the chart.
            let (lo, hi) = opened(lo, hi);
            return Some(Scale::Num {
                lo,
                hi,
                step: hi - lo,
            });
        }
        let (lo, hi, step) = nice(lo, hi, wanted, true);
        Some(Scale::Num {
            lo,
            hi,
            step: step_of(step),
        })
    }

    /// The marks of the axis on `scale`.
    pub(crate) fn ticks(&self, scale: &Scale) -> Vec<NumTick> {
        let Scale::Num { lo, hi, step } = scale else {
            return Vec::new();
        };
        let (values, step) = match &self.pick {
            TickPick::Values(v) => {
                let eps = (hi - lo) * 1e-6;
                let inside = |x: &&f64| **x >= lo - eps && **x <= hi + eps;
                let shown: Vec<f64> = v.iter().filter(inside).copied().take(50).collect();
                // As many decimals as the most precise value.
                let whole = shown.iter().all(|x| x.fract() == 0.0);
                (shown, if whole { 1.0 } else { 0.1 })
            }
            _ => (multiples(*lo, *hi, *step), *step),
        };
        values
            .into_iter()
            .map(|value| match &self.marks {
                Some(marks) => marks
                    .iter()
                    .find(|m| (m.value - value).abs() < 1e-9 * value.abs().max(1.0))
                    .cloned()
                    .unwrap_or(NumTick {
                        value,
                        grid: false,
                        tick: false,
                        label: None,
                    }),
                None => NumTick {
                    value,
                    grid: true,
                    tick: true,
                    label: Some(number_text(value, step)),
                },
            })
            .collect()
    }
}

/// The categories of an axis, and whether it has numbers.
fn collect(c: &ChartDraw, x: bool) -> (Vec<String>, bool) {
    let mut cats: Vec<String> = Vec::new();
    let mut any_num = false;
    for m in &c.marks {
        let vals = if x {
            [&m.x, &m.x_end]
        } else {
            [&m.y, &m.y_end]
        };
        for v in vals.into_iter().flatten() {
            match v {
                ChartValue::Cat(s) => {
                    if !cats.contains(s) {
                        cats.push(s.clone());
                    }
                }
                ChartValue::Num(_) => any_num = true,
            }
        }
    }
    (cats, any_num)
}

/// Bars are vertical unless their categories are on the y axis.
fn vertical_bars(c: &ChartDraw) -> bool {
    let (x_cats, x_num) = collect(c, true);
    let (y_cats, _) = collect(c, false);
    y_cats.is_empty() || !x_cats.is_empty() || !x_num
}

/// The numbers the marks put on an axis.
fn num_values(c: &ChartDraw, ext: &[Option<(f64, f64)>], vertical: bool, x: bool) -> Vec<f64> {
    let mut vals = Vec::new();
    for (m, e) in c.marks.iter().zip(ext) {
        let value_axis_is_x = m.kind == MarkKind::Bar && !vertical && m.y_end.is_none();
        if let Some((a, b)) = e
            && value_axis_is_x == x
        {
            vals.push(*a);
            vals.push(*b);
            continue;
        }
        let vs = if x {
            [&m.x, &m.x_end]
        } else {
            [&m.y, &m.y_end]
        };
        for v in vs.into_iter().flatten() {
            if let ChartValue::Num(n) = v {
                vals.push(*n);
            }
        }
    }
    vals
}

/// Positions on one axis of the plot rectangle (`from` = position of the domain's start).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Span {
    pub(crate) from: f32,
    pub(crate) len: f32,
}

/// The stacking key of a mark: its category (or number) on the other axis.
fn key(v: Option<&ChartValue>) -> String {
    v.map(value_text).unwrap_or_default()
}

/// `(base, top)` of each bar and area on its value axis, stacked by category.
fn extents(marks: &[ChartMark], vertical_bars: bool) -> Vec<Option<(f64, f64)>> {
    let mut pos: BTreeMap<(u8, String), f64> = BTreeMap::new();
    let mut neg: BTreeMap<(u8, String), f64> = BTreeMap::new();
    marks
        .iter()
        .map(|m| {
            let (value, end, other, kind) = match m.kind {
                MarkKind::Bar if vertical_bars || m.y_end.is_some() => {
                    (m.y.as_ref(), m.y_end.as_ref(), m.x.as_ref(), 0u8)
                }
                MarkKind::Bar => (m.x.as_ref(), m.x_end.as_ref(), m.y.as_ref(), 1u8),
                MarkKind::Area => (m.y.as_ref(), m.y_end.as_ref(), m.x.as_ref(), 2u8),
                _ => return None,
            };
            let Some(ChartValue::Num(v)) = value else {
                return None;
            };
            if let Some(ChartValue::Num(e)) = end {
                return Some((*v, *e));
            }
            let stacks =
                m.stacked && m.group.is_none() && (m.kind == MarkKind::Bar || m.series.is_some());
            if !stacks {
                return Some((0.0, *v));
            }
            let k = (kind, key(other));
            let acc = if *v >= 0.0 { &mut pos } else { &mut neg };
            let base = acc.get(&k).copied().unwrap_or(0.0);
            acc.insert(k, base + v);
            Some((base, base + v))
        })
        .collect()
}

/// The position of a value.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn place(s: &Scale, sp: Span, v: &ChartValue) -> Option<f32> {
    match (s, v) {
        (Scale::Cat(cats), ChartValue::Cat(name)) => {
            let i = cats.iter().position(|c| c == name)?;
            Some(sp.from + band(s, sp) * sp.len.signum() * (i as f32 + 0.5))
        }
        (Scale::Num { lo, hi, .. }, ChartValue::Num(x)) if hi > lo => Some(at(s, sp, *x)),
        _ => None,
    }
}

/// The position of a number.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn at(s: &Scale, sp: Span, x: f64) -> f32 {
    match s {
        Scale::Num { lo, hi, .. } if hi > lo => sp.from + (((x - lo) / (hi - lo)) as f32) * sp.len,
        _ => sp.from,
    }
}

/// The length of a category.
#[allow(clippy::cast_precision_loss)]
fn band(s: &Scale, sp: Span) -> f32 {
    match s {
        Scale::Cat(cats) => sp.len.abs() / cats.len().max(1) as f32,
        _ => 0.0,
    }
}

fn size_in(s: MarkSize, b: f32, auto: f32) -> f32 {
    match s {
        MarkSize::Auto => auto,
        MarkSize::Fixed(v) => v,
        MarkSize::Ratio(r) => b * r,
        MarkSize::Inset(i) => (b - 2.0 * i).max(0.0),
    }
}

/// Where a chart draws its parts.
pub(crate) struct Plan {
    /// The plot rectangle.
    pub(crate) plot: Rect,
    pub(crate) xs: Scale,
    pub(crate) ys: Scale,
    pub(crate) xspan: Span,
    pub(crate) yspan: Span,
    /// `(base, top)` of the bars and areas.
    pub(crate) ext: Vec<Option<(f64, f64)>>,
    pub(crate) vertical_bars: bool,
    /// The marks of a y axis of numbers.
    pub(crate) y_labels: Vec<NumTick>,
    /// The widest label of the y axis.
    pub(crate) y_width: f32,
    /// The height the names of the categories take over horizontal bars; 0 beside them.
    pub(crate) names: f32,
    /// The groups of `position(by:)`, in order of appearance.
    groups: Vec<String>,
}

impl Plan {
    /// Lays the axes out in `area`; `None` when nothing fits.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub(crate) fn new(
        text: &mut TextSystem,
        c: &ChartDraw,
        area: Rect,
        scale: f32,
    ) -> Option<Self> {
        let mut size = |s: &str| {
            let t = TextDraw {
                text: s.to_owned(),
                font: c.label_font,
                fill: Fill::Color(c.label),
                align: TextAlign::Leading,
                line_limit: Some(1),
                min_scale: 1.0,
                underline: false,
                strikethrough: false,
                line_fills: [None, None],
                line_patterns: Default::default(),
                runs: Vec::new(),
            };
            let l = fit_text(text, &t, None, None, scale);
            (l.width, l.height)
        };
        let lh = size("0").1.max(1.0);
        let title = |t: &Option<String>, gap: f32| if t.is_some() { lh + gap } else { 0.0 };
        let (above, below) = (title(&c.y_title, 8.6), title(&c.x_title, 4.0));
        let area = Rect::new(
            area.x,
            area.y + above,
            area.width,
            (area.height - above - below).max(0.0),
        );
        let make = |x: bool| -> Scale {
            let (cats, any_num) = collect(c, x);
            if !cats.is_empty() {
                return Scale::Cat(cats);
            }
            if !any_num {
                return Scale::None;
            }
            let axis = if x { &c.x_num } else { &c.y_num };
            axis.scale(c, x).unwrap_or(Scale::None)
        };
        let ys = make(false);
        let y_labels = if c.y_axis {
            c.y_num.ticks(&ys)
        } else {
            Vec::new()
        };
        let mut y_width = 0.0_f32;
        for l in y_labels.iter().filter_map(|t| t.label.as_ref()) {
            y_width = y_width.max(size(l).0);
        }
        if let Scale::Cat(cats) = &ys
            && c.y_axis
        {
            for l in ticks_of(c.y_ticks.as_ref(), cats)
                .into_iter()
                .filter_map(|t| t.label)
            {
                y_width = y_width.max(size(&l).0);
            }
        }
        let vertical_bars = vertical_bars(c);
        // The names of the bars are written over them, inside the plot.
        let names = if matches!(ys, Scale::Cat(_))
            && y_width > 0.0
            && !c.y_leading
            && !vertical_bars
            && c.marks.iter().any(|m| m.kind == MarkKind::Bar)
        {
            NAME_TOP + lh
        } else {
            0.0
        };
        let y_space = if y_width > 0.0 && names == 0.0 {
            y_width + LABEL_GAP
        } else {
            0.0
        };
        let plot_w = (area.width - y_space).max(0.0);
        let xs = make(true);
        let x_space = if c.x_axis && !matches!(xs, Scale::None) {
            lh + 5.0
        } else {
            0.0
        };
        let plot = Rect::new(
            if c.y_leading {
                area.x + y_space
            } else {
                area.x
            },
            // The label of the top line reaches out of the chart.
            area.y,
            plot_w,
            (area.height - x_space).max(0.0),
        );
        if plot.width <= 0.0 || plot.height <= 0.0 {
            return None;
        }
        let xspan = Span {
            from: plot.x,
            len: plot.width,
        };
        // Quantities grow upward; categories are listed from the top.
        let yspan = if matches!(ys, Scale::Cat(_)) {
            Span {
                from: plot.y,
                len: plot.height,
            }
        } else {
            Span {
                from: plot.max_y(),
                len: -plot.height,
            }
        };
        let mut groups: Vec<String> = Vec::new();
        for g in c.marks.iter().filter_map(|m| m.group.as_ref()) {
            if !groups.contains(g) {
                groups.push(g.clone());
            }
        }
        Some(Self {
            ext: extents(&c.marks, vertical_bars),
            plot,
            xs,
            ys,
            xspan,
            yspan,
            vertical_bars,
            y_labels,
            y_width,
            names,
            groups,
        })
    }

    /// Bar `i`, in its frame `r`, with the two corners at its value rounded; all four when the
    /// code gives both ends.
    pub(crate) fn bar_end(&self, c: &ChartDraw, i: usize, r: Rect) -> Shape {
        let mark = c.marks.get(i);
        let radius = mark.and_then(|m| m.corner).unwrap_or(BAR_CORNER);
        if mark.is_some_and(|m| m.x_end.is_some() || m.y_end.is_some()) {
            let radius = radius.min(r.width / 2.0).min(r.height / 2.0);
            return Shape::RoundedRect {
                rect: r,
                radius,
                continuous: true,
            };
        }
        let Some((a, b)) = self.ext.get(i).copied().flatten() else {
            return Shape::Rect(r);
        };
        let horizontal = !self.vertical_bars && c.marks.get(i).is_some_and(|m| m.y_end.is_none());
        let (long, thick) = if horizontal {
            (r.width, r.height)
        } else {
            (r.height, r.width)
        };
        let k = radius.min(thick / 2.0).min(long);
        // Along the bar from its base, then across it.
        let at = |along: f32, across: f32| match (horizontal, b >= a) {
            (true, true) => Point::new(r.x + along, r.y + across),
            (true, false) => Point::new(r.max_x() - along, r.y + across),
            (false, true) => Point::new(r.x + across, r.max_y() - along),
            (false, false) => Point::new(r.x + across, r.y + along),
        };
        // The control points of a quarter of a circle.
        let q = k * 0.4477;
        Shape::Path(vec![
            PathEl::MoveTo(at(0.0, 0.0)),
            PathEl::LineTo(at(long - k, 0.0)),
            PathEl::CurveTo(at(long - q, 0.0), at(long, q), at(long, k)),
            PathEl::LineTo(at(long, thick - k)),
            PathEl::CurveTo(
                at(long, thick - q),
                at(long - q, thick),
                at(long - k, thick),
            ),
            PathEl::LineTo(at(0.0, thick)),
            PathEl::Close,
        ])
    }

    /// The frame of a bar, a rule, a rectangle, or a point of the other marks.
    #[allow(clippy::cast_precision_loss)]
    pub(crate) fn mark_rect(&self, c: &ChartDraw, i: usize) -> Option<Rect> {
        let m = c.marks.get(i)?;
        let (xs, ys, xspan, yspan, plot) = (&self.xs, &self.ys, self.xspan, self.yspan, self.plot);
        let px = |v: &Option<ChartValue>| v.as_ref().and_then(|v| place(xs, xspan, v));
        let py = |v: &Option<ChartValue>| v.as_ref().and_then(|v| place(ys, yspan, v));
        match m.kind {
            MarkKind::Bar => {
                let (a, b) = self.ext.get(i).copied().flatten()?;
                let horizontal = !self.vertical_bars && m.y_end.is_none();
                // Category axis and value axis.
                let (cs, csp, center, vs, vsp, dim) = if horizontal {
                    (ys, yspan, py(&m.y), xs, xspan, m.height)
                } else {
                    (xs, xspan, px(&m.x), ys, yspan, m.width)
                };
                let mut center = match center {
                    Some(c) => c,
                    // A single bar without a category: across the plot.
                    None if matches!(cs, Scale::None) => csp.from + csp.len / 2.0,
                    None => return None,
                };
                let b_len = match cs {
                    Scale::Cat(_) => band(cs, csp),
                    Scale::None => csp.len.abs(),
                    // `width: .ratio(0.7)` of nothing: iOS draws no bar at a number.
                    Scale::Num { .. } => 0.0,
                };
                let names = if horizontal {
                    self.names.min(b_len)
                } else {
                    0.0
                };
                center += names / 2.0;
                let b_len = b_len - names;
                let auto = if matches!(cs, Scale::Num { .. }) {
                    BAR_AT_NUMBER
                } else {
                    b_len * BAR_RATIO
                };
                let mut thick = size_in(dim, b_len, auto);
                if let Some(g) = &m.group {
                    let n = self.groups.len().max(1) as f32;
                    let gi = self.groups.iter().position(|x| x == g).unwrap_or(0) as f32;
                    thick /= n;
                    center += (gi - (n - 1.0) / 2.0) * thick;
                }
                let (p0, p1) = (at(vs, vsp, a), at(vs, vsp, b));
                Some(if horizontal {
                    Rect::new(p0.min(p1), center - thick / 2.0, (p1 - p0).abs(), thick)
                } else {
                    Rect::new(center - thick / 2.0, p0.min(p1), thick, (p1 - p0).abs())
                })
            }
            MarkKind::Rule => {
                let w = m.line_width.max(0.0);
                match (px(&m.x), px(&m.x_end), py(&m.y), py(&m.y_end)) {
                    // Horizontal: `y`, optionally from `xStart` to `xEnd`.
                    (a, b, Some(y), None) => {
                        let (x0, x1) = match (a, b) {
                            (Some(a), Some(b)) => (a.min(b), a.max(b)),
                            _ => (plot.x, plot.max_x()),
                        };
                        Some(Rect::new(x0, y - w / 2.0, x1 - x0, w))
                    }
                    // Vertical: `x`, optionally from `yStart` to `yEnd`.
                    (Some(x), None, a, b) => {
                        let (y0, y1) = match (a, b) {
                            (Some(a), Some(b)) => (a.min(b), a.max(b)),
                            _ => (plot.y, plot.max_y()),
                        };
                        Some(Rect::new(x - w / 2.0, y0, w, y1 - y0))
                    }
                    _ => None,
                }
            }
            MarkKind::Rectangle => {
                let span_of =
                    |s: &Scale, sp: Span, a: Option<f32>, e: Option<f32>, dim: MarkSize| {
                        let a = a?;
                        if let Some(b) = e {
                            return Some((a.min(b), (a - b).abs()));
                        }
                        let b_len = band(s, sp);
                        let auto = if b_len > 0.0 { b_len } else { 20.0 };
                        let t = size_in(dim, b_len, auto);
                        Some((a - t / 2.0, t))
                    };
                let (x, w) = span_of(xs, xspan, px(&m.x), px(&m.x_end), m.width)?;
                let (y, h) = span_of(ys, yspan, py(&m.y), py(&m.y_end), m.height)?;
                Some(Rect::new(x, y, w, h))
            }
            MarkKind::Sector => None,
            _ => {
                let d = m.symbol.unwrap_or(0.0);
                let x = px(&m.x).unwrap_or(plot.x + plot.width / 2.0);
                let y = py(&m.y).unwrap_or(plot.y + plot.height / 2.0);
                Some(Rect::new(x - d / 2.0, y - d / 2.0, d, d))
            }
        }
    }
}

/// Where an alignment puts a view in the free space around it, 0 to 1.
fn fractions(a: Alignment) -> (f32, f32) {
    let x = match a.h {
        HAlign::Leading => 0.0,
        HAlign::Trailing => 1.0,
        _ => 0.5,
    };
    let y = match a.v {
        VAlign::Top => 0.0,
        VAlign::Bottom => 1.0,
        _ => 0.5,
    };
    (x, y)
}

/// Appends the segments through `pts` (the pen is on the first one).
#[allow(clippy::cast_precision_loss)]
pub(crate) fn curve(pts: &[Point], method: Curve, out: &mut Vec<PathEl>) {
    let get = |i: usize| pts.get(i.min(pts.len().saturating_sub(1))).copied();
    let slopes = if method == Curve::Monotone {
        monotone_slopes(pts)
    } else {
        Vec::new()
    };
    for i in 1..pts.len() {
        let (Some(p0), Some(p1), Some(p2), Some(p3)) =
            (get(i.saturating_sub(2)), get(i - 1), get(i), get(i + 1))
        else {
            return;
        };
        match method {
            Curve::Linear => out.push(PathEl::LineTo(p2)),
            Curve::StepStart => {
                out.push(PathEl::LineTo(Point::new(p1.x, p2.y)));
                out.push(PathEl::LineTo(p2));
            }
            Curve::StepEnd => {
                out.push(PathEl::LineTo(Point::new(p2.x, p1.y)));
                out.push(PathEl::LineTo(p2));
            }
            Curve::StepCenter => {
                let x = (p1.x + p2.x) / 2.0;
                out.push(PathEl::LineTo(Point::new(x, p1.y)));
                out.push(PathEl::LineTo(Point::new(x, p2.y)));
                out.push(PathEl::LineTo(p2));
            }
            Curve::Cardinal => {
                let c1 = Point::new(p1.x + (p2.x - p0.x) / 6.0, p1.y + (p2.y - p0.y) / 6.0);
                let c2 = Point::new(p2.x - (p3.x - p1.x) / 6.0, p2.y - (p3.y - p1.y) / 6.0);
                out.push(PathEl::CurveTo(c1, c2, p2));
            }
            Curve::CatmullRom => {
                // Centripetal: the knots are the square roots of the distances.
                let d = |a: Point, b: Point| (a.x - b.x).hypot(a.y - b.y).sqrt();
                let (d1, d2, d3) = (d(p0, p1), d(p1, p2), d(p2, p3));
                let c = |near: Point, far: Point, a: Point, da: f32| {
                    // Control point next to `near`, on the way to `far`, after `a`.
                    if da < 1e-4 || d2 < 1e-4 {
                        return near;
                    }
                    let k = 2.0 * da * da + 3.0 * da * d2 + d2 * d2;
                    let n = 3.0 * da * (da + d2);
                    let f =
                        |near: f32, far: f32, a: f32| (near * k - a * d2 * d2 + far * da * da) / n;
                    Point::new(f(near.x, far.x, a.x), f(near.y, far.y, a.y))
                };
                out.push(PathEl::CurveTo(c(p1, p2, p0, d1), c(p2, p1, p3, d3), p2));
            }
            Curve::Monotone => {
                let (m1, m2) = (
                    slopes.get(i - 1).copied().unwrap_or(0.0),
                    slopes.get(i).copied().unwrap_or(0.0),
                );
                let dx = (p2.x - p1.x) / 3.0;
                let c1 = Point::new(p1.x + dx, p1.y + dx * m1);
                let c2 = Point::new(p2.x - dx, p2.y - dx * m2);
                out.push(PathEl::CurveTo(c1, c2, p2));
            }
        }
    }
}

/// Tangents that keep a cubic monotone between its points (Steffen).
fn monotone_slopes(pts: &[Point]) -> Vec<f32> {
    let secant = |a: Point, b: Point| {
        let dx = b.x - a.x;
        if dx.abs() < 1e-6 {
            0.0
        } else {
            (b.y - a.y) / dx
        }
    };
    let mut out: Vec<f32> = (0..pts.len())
        .map(|i| {
            let (Some(&a), Some(&b), Some(&c)) = (
                i.checked_sub(1).and_then(|j| pts.get(j)),
                pts.get(i),
                pts.get(i + 1),
            ) else {
                return 0.0;
            };
            let (s0, s1) = (secant(a, b), secant(b, c));
            let (h0, h1) = (b.x - a.x, c.x - b.x);
            if s0 * s1 <= 0.0 || (h0 + h1).abs() < 1e-6 {
                return 0.0;
            }
            let p = (s0 * h1 + s1 * h0) / (h0 + h1);
            2.0 * s0.signum() * s0.abs().min(s1.abs()).min(p.abs() / 2.0)
        })
        .collect();
    // The ends: a parabola through the last two points.
    let ends = |i: usize, j: usize, out: &[f32]| -> Option<f32> {
        let s = secant(*pts.get(i.min(j))?, *pts.get(i.max(j))?);
        Some((3.0 * s - out.get(j).copied()?) / 2.0)
    };
    let n = pts.len();
    if n > 2 {
        let (a, b) = (ends(0, 1, &out), ends(n - 1, n - 2, &out));
        if let (Some(slot), Some(v)) = (out.first_mut(), a) {
            *slot = v;
        }
        if let (Some(slot), Some(v)) = (out.last_mut(), b) {
            *slot = v;
        }
    } else if let (Some(&a), Some(&b)) = (pts.first(), pts.get(1)) {
        out = vec![secant(a, b); 2];
    }
    out
}

impl Curve {
    /// The case called `name`.
    pub(crate) fn named(name: Option<&str>) -> Self {
        match name {
            Some("catmullRom") => Self::CatmullRom,
            Some("cardinal") => Self::Cardinal,
            Some("monotone") => Self::Monotone,
            Some("stepStart") => Self::StepStart,
            Some("stepCenter") => Self::StepCenter,
            Some("stepEnd") => Self::StepEnd,
            _ => Self::Linear,
        }
    }
}

impl Builder<'_> {
    /// `chart` under its annotations: views that wait for its frame.
    pub(crate) fn annotated(
        &mut self,
        chart: NodeId,
        draw: ChartDraw,
        notes: Vec<(usize, Note)>,
        env: &Env,
        p: &str,
    ) -> NodeId {
        let alignment = Alignment::CENTER;
        let over = self.wrap(
            chart,
            "ChartAnnotations",
            Kind::Overlay { alignment },
            Draw::None,
        );
        let mut placed = Vec::new();
        for (i, (mark, note)) in notes.into_iter().take(200).enumerate() {
            let path = format!("{p}/note{i}");
            let kids = self.build_arg(&note.content, env, &path);
            let Some(&view) = self.vstack_or_single(&path, kids).first() else {
                continue;
            };
            let at = self.wrap(
                view,
                "Annotation",
                Kind::Position { x: 0.0, y: 0.0 },
                Draw::None,
            );
            self.add_child(over, at);
            placed.push((mark, note, view, at));
        }
        self.charts.push(Annotated {
            chart,
            draw,
            notes: placed,
        });
        over
    }

    /// Puts the annotations of the charts next to their marks; `true` if one moved.
    pub(crate) fn place_annotations(
        &mut self,
        frames: &[Rect],
        text: &mut TextSystem,
        scale: f32,
    ) -> bool {
        let charts = std::mem::take(&mut self.charts);
        let changed = !charts.is_empty();
        for a in charts {
            let frame = frames.get(a.chart).copied().unwrap_or_default();
            let area = Rect::new(0.0, 0.0, frame.width, frame.height);
            let area = crate::chart::above_legend(text, &a.draw, area, scale);
            let Some(plan) = Plan::new(text, &a.draw, area, scale) else {
                continue;
            };
            for (mark, note, view, at) in a.notes {
                let Some(m) = plan.mark_rect(&a.draw, mark) else {
                    continue;
                };
                let size = frames.get(view).copied().unwrap_or_default();
                let (w, h) = (size.width, size.height);
                let gap = note.spacing.unwrap_or(NOTE_GAP);
                let along =
                    |from: f32, len: f32, own: f32, k: f32| from + (len - own) * k + own / 2.0;
                let (ax, ay) = fractions(note.alignment);
                let (x, y) = match note.position.as_str() {
                    "overlay" => (along(m.x, m.width, w, ax), along(m.y, m.height, h, ay)),
                    "bottom" => (along(m.x, m.width, w, ax), m.max_y() + gap + h / 2.0),
                    "leading" => (m.x - gap - w / 2.0, along(m.y, m.height, h, ay)),
                    "trailing" => (m.max_x() + gap + w / 2.0, along(m.y, m.height, h, ay)),
                    _ => (along(m.x, m.width, w, ax), m.y - gap - h / 2.0),
                };
                if let Some(n) = self.tree.nodes.get_mut(at) {
                    n.layout = Kind::Position { x, y };
                }
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nice_domains_use_round_steps() {
        let auto = |lo, hi| nice(lo, hi, AUTO_INTERVALS, true);
        // The tops of `ProbeTicks`, and what iOS 18.5 makes of them.
        for (top, to, step) in [
            (0.8, 1.0, 1.0),
            (1.0, 1.0, 1.0),
            (1.5, 2.0, 1.0),
            (2.0, 2.0, 1.0),
            (3.0, 3.0, 1.0),
            (3.7, 4.0, 1.0),
            (4.3, 6.0, 2.0),
            (5.0, 6.0, 2.0),
            (6.0, 6.0, 2.0),
            (7.0, 8.0, 2.0),
            (8.0, 8.0, 2.0),
            (9.0, 10.0, 5.0),
            (10.0, 10.0, 5.0),
            (12.0, 15.0, 5.0),
            (15.0, 15.0, 5.0),
            (18.0, 20.0, 5.0),
            (22.0, 30.0, 10.0),
            (27.0, 30.0, 10.0),
            (35.0, 40.0, 10.0),
            (45.0, 60.0, 20.0),
            (60.0, 60.0, 20.0),
            (75.0, 75.0, 25.0),
            (90.0, 100.0, 25.0),
            (110.0, 150.0, 50.0),
        ] {
            assert_eq!(auto(0.0, top), (0.0, to, step), "0…{top}");
        }
        assert_eq!(auto(-2.1, 4.3), (-5.0, 5.0, 5.0));
        // A fixed domain keeps its marks inside.
        assert_eq!(nice(300.0, 350.0, AUTO_INTERVALS, false).2, 20.0);
        let (lo, hi, step) = auto(0.0, 0.3);
        assert!(lo == 0.0 && (hi - 0.3).abs() < 1e-9 && (step - 0.1).abs() < 1e-9);
        assert_eq!(auto(0.0, 0.0), (0.0, 1.0, 1.0));
        assert!(auto(1e300, 1e300).2.is_finite());
    }

    #[test]
    fn ticks_are_multiples_of_the_step_inside_a_fixed_domain() {
        assert_eq!(multiples(130.0, 175.0, 20.0), [140.0, 160.0]);
        assert_eq!(multiples(-1.0, 1.0, 0.5), [-1.0, -0.5, 0.0, 0.5, 1.0]);
        assert!(multiples(0.0, 1.0, 0.0).is_empty());
    }

    #[test]
    fn curves_go_through_their_points() {
        let pts = [
            (0.0, 0.0),
            (10.0, 8.0),
            (20.0, 8.0),
            (20.0, 8.0),
            (30.0, 2.0),
        ]
        .map(|(x, y)| Point::new(x, y));
        for m in [
            Curve::Linear,
            Curve::CatmullRom,
            Curve::Cardinal,
            Curve::Monotone,
            Curve::StepStart,
            Curve::StepCenter,
            Curve::StepEnd,
        ] {
            let mut els = Vec::new();
            curve(&pts, m, &mut els);
            let ends: Vec<Point> = els
                .iter()
                .filter_map(|e| match e {
                    PathEl::LineTo(p) | PathEl::CurveTo(_, _, p) => Some(*p),
                    _ => None,
                })
                .collect();
            for p in pts.iter().skip(1) {
                assert!(ends.contains(p), "{m:?} misses {p:?}: {els:?}");
            }
            for e in &els {
                if let PathEl::CurveTo(a, b, c) = e {
                    assert!([a, b, c].iter().all(|p| p.x.is_finite() && p.y.is_finite()));
                }
                // A monotone curve stays between its points.
                if m == Curve::Monotone
                    && let PathEl::CurveTo(a, b, _) = e
                {
                    assert!(
                        [a, b].iter().all(|p| (-0.01..=8.01).contains(&p.y)),
                        "{els:?}"
                    );
                }
            }
        }
    }
}
