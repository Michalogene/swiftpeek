//! Swift Charts, drawn statically (ROADMAP Stage 12b, ADR-0018).
//!
//! A `Chart` is one flexible leaf that draws its marks, axes and legend into its frame:
//! - marks: `BarMark` (vertical, horizontal, ranges, stacked by category, side by side with
//!   `position(by:)`), `LineMark` and `AreaMark` (connected per series, in data order),
//!   `PointMark`, `RuleMark`, `RectangleMark` and `SectorMark` (pie and donut);
//! - values: numbers are quantities on a linear scale with "nice" ticks (1, 2, 5 × 10ⁿ) that
//!   includes zero by default; strings, enum cases and dates are categories placed in order of
//!   first appearance (dates are shown as short dates, evenly spaced);
//! - styles: `foregroundStyle(_:)`, `foregroundStyle(by:)` (series colors from the default
//!   palette or `chartForegroundStyleScale`, with a legend), `cornerRadius`, `opacity`,
//!   `lineStyle(StrokeStyle(lineWidth:dash:))`, `symbol`, `symbolSize`;
//! - chart modifiers: axis visibility, `AxisMarks(position: .leading)` for the y axis, the values,
//!   grid lines and labels of `AxisMarks` on an axis of categories or dates (`.stride(by: .day)`),
//!   `chartXScale` / `chartYScale` domains (`.automatic(includesZero: false)`), legend
//!   visibility, axis titles, interpolation methods and annotations (`chart_plan.rs`, which also
//!   chooses the domains and the ticks). Selections and scrolling are accepted and not drawn.
//!
//! The y axis labels sit on the trailing side, the x axis labels below the plot; grid lines
//! follow the ticks. The proportions are approximations of iOS 18 to be calibrated by the
//! conformance harness.

use std::rc::Rc;

use swiftpeek_index::{Category, Severity};
use swiftpeek_interp::Value;
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Alignment, Kind, Rect};
use swiftpeek_render::{Color, Item, Paint, PathEl, Point, Shape, StrokeStyle, stroke_outline};
use swiftpeek_text::{TextAlign, TextStyle, TextSystem, style_spec};

use crate::build::{Builder, Env, member_name, quote};
use crate::chart_plan::{LABEL_GAP, NAME_TOP, Note, Plan, Scale, at, curve, place};
use crate::paint::{Painter, arc_to, fit_text, on_circle, paint_of};
use crate::style::number;
use crate::tree::{
    ChartDraw, ChartMark, ChartTick, ChartValue, Curve, Draw, Fill, MarkKind, MarkSize, NodeId,
    NumAxis, NumTick, ShapeKind, TextDraw, TickPick, ViewNode,
};

/// Most marks drawn in one chart.
const MAX_MARKS: usize = 2000;

/// Between a vertical grid line and the label it carries.
const LABEL_INSET: f32 = 4.0;

/// How far the grid lines of a horizontal axis go on below the plot, beside the labels.
const TICK: f32 = 16.3;

/// Series colors, in order of first appearance.
const PALETTE: [&str; 8] = [
    "blue", "green", "orange", "purple", "red", "cyan", "yellow", "brown",
];

/// Default point symbol diameter.
const POINT_SIZE: f32 = 8.0;

/// The thickness of a point symbol drawn as a ring.
const RING: f32 = 2.0;

/// Marks the x or y value of a date without a unit until the whole chart is read: a place in
/// time (`Num`), or the category of its day when other marks of the chart have a unit.
const INSTANT: char = '\u{1}';

/// Options set by the `chart…` view modifiers, flowing down the environment.
#[derive(Debug, Clone)]
pub(crate) struct ChartOpts {
    x_hidden: bool,
    y_hidden: bool,
    y_leading: bool,
    legend_hidden: bool,
    x_domain: Option<(f64, f64)>,
    y_domain: Option<(f64, f64)>,
    x_zero: bool,
    y_zero: bool,
    scale: Vec<(String, Fill)>,
    x_marks: Option<Rc<NativeValue>>,
    y_marks: Option<Rc<NativeValue>>,
    x_title: Option<String>,
    y_title: Option<String>,
}

impl Default for ChartOpts {
    fn default() -> Self {
        Self {
            x_hidden: false,
            y_hidden: false,
            y_leading: false,
            legend_hidden: false,
            x_domain: None,
            y_domain: None,
            x_zero: true,
            y_zero: true,
            scale: Vec::new(),
            x_marks: None,
            y_marks: None,
            x_title: None,
            y_title: None,
        }
    }
}

/// What the content of an `AxisMarks` shows for one value.
struct AxisMark {
    grid: bool,
    tick: bool,
    label: Option<String>,
    /// `AxisValueLabel(centered:)`.
    centered: Option<bool>,
}

/// The `Calendar.Component` steps an axis of dates may have by itself.
const TIME_STEPS: [(&str, i64); 22] = [
    ("second", 1),
    ("second", 5),
    ("second", 15),
    ("second", 30),
    ("minute", 1),
    ("minute", 5),
    ("minute", 15),
    ("minute", 30),
    ("hour", 1),
    ("hour", 2),
    ("hour", 3),
    ("hour", 6),
    ("hour", 12),
    ("day", 1),
    ("day", 2),
    ("day", 7),
    ("day", 14),
    ("month", 1),
    ("month", 3),
    ("month", 6),
    ("year", 1),
    ("year", 5),
];

/// The step of [`TIME_STEPS`] that cuts `seconds` into about `wanted` intervals.
#[allow(clippy::cast_precision_loss)]
fn time_step(seconds: f64, wanted: usize) -> (&'static str, i64) {
    let mut best = (f64::INFINITY, ("year", 1));
    for (unit, n) in TIME_STEPS {
        let intervals = seconds / (stride_days(unit) * 86_400.0 * n as f64);
        let score = (intervals - wanted as f64).abs();
        if score < best.0 - 1e-9 {
            best = (score, (unit, n));
        }
    }
    best.1
}

/// Days in one `Calendar.Component` step, for the axis strides (months and years are average
/// ones: a stride shows the first date of each step).
fn stride_days(component: &str) -> f64 {
    match component {
        "second" => 1.0 / 86_400.0,
        "minute" => 1.0 / 1440.0,
        "hour" => 1.0 / 24.0,
        "weekOfYear" | "weekOfMonth" | "yearForWeekOfYear" => 7.0,
        "month" => 30.436_875,
        "quarter" => 91.310_625,
        "year" => 365.2425,
        _ => 1.0,
    }
}

/// A mark before series colors are assigned.
struct RawMark {
    mark: ChartMark,
    /// `foregroundStyle(by:)`.
    by: Option<String>,
    /// `foregroundStyle(_:)` was written.
    styled: bool,
    opacity: f32,
    /// `.annotation { … }`.
    notes: Vec<Note>,
}

impl Builder<'_> {
    /// `Chart { … }` / `Chart(data) { … }`.
    pub(crate) fn chart(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let mut items = Vec::new();
        if n.arg("data").is_some() {
            for (row, rp) in self.rows(n, p) {
                self.flatten(&row, &rp, &mut items);
            }
        } else if let Some(c) = n.arg("content").cloned() {
            let content = self.content_value(&c);
            self.flatten(&content, p, &mut items);
        }
        let opts = env.chart.as_deref().cloned().unwrap_or_default();
        self.chart_dates.clear();
        self.chart_unit = None;
        let mut raw = Vec::new();
        let mut skipped = 0usize;
        for (v, _) in items.iter().take(MAX_MARKS) {
            match self.chart_mark(v, env) {
                Some(m) => raw.push(m),
                // An `if` without `else` that is false.
                None if matches!(v, Value::Native(n) if &*n.ty == "EmptyView") => {}
                None => skipped += 1,
            }
        }
        if items.len() > MAX_MARKS {
            self.diag(
                "view.too-many-rows",
                Severity::Info,
                Category::Layout,
                format!(
                    "A `Chart` has {} marks; only the first {MAX_MARKS} are drawn.",
                    items.len()
                ),
            );
        }
        if skipped > 0 {
            self.diag(
                "view.unsupported-chart-content",
                Severity::Info,
                Category::Runtime,
                format!(
                    "{skipped} element(s) of a `Chart` are not marks SwiftPeek draws; they are \
                     skipped."
                ),
            );
        }
        let mut times = (false, false);
        for r in &mut raw {
            let m = &mut r.mark;
            for (v, x) in [(&mut m.x, true), (&mut m.x_end, true)]
                .into_iter()
                .chain([(&mut m.y, false), (&mut m.y_end, false)])
            {
                let Some(ChartValue::Cat(s)) = v else {
                    continue;
                };
                let Some(t) = s.strip_prefix(INSTANT).and_then(|t| t.parse::<f64>().ok()) else {
                    continue;
                };
                *v = Some(if let Some(unit) = self.chart_unit.clone() {
                    ChartValue::Cat(self.date_name(t, &unit))
                } else {
                    if x {
                        times.0 = true;
                    } else {
                        times.1 = true;
                    }
                    ChartValue::Num(t)
                });
            }
        }
        // Series colors: the scale's, else the palette in order of first appearance.
        let mut series: Vec<String> = Vec::new();
        for r in &raw {
            if let Some(s) = &r.by
                && !series.contains(s)
            {
                series.push(s.clone());
            }
        }
        let color_of = |name: &str, i: usize| -> Fill {
            opts.scale
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, f)| f.clone())
                .unwrap_or_else(|| {
                    let name = PALETTE.get(i % PALETTE.len()).copied().unwrap_or("blue");
                    Fill::Color(env.color(name))
                })
        };
        let mut marks = Vec::with_capacity(raw.len());
        let mut notes = Vec::new();
        for r in raw {
            notes.extend(r.notes.into_iter().map(|n| (marks.len(), n)));
            let mut m = r.mark;
            if !r.styled
                && let Some(s) = &r.by
            {
                let i = series.iter().position(|x| x == s).unwrap_or(0);
                m.fill = color_of(s, i);
            }
            if r.by.is_some() {
                m.series.clone_from(&r.by);
            }
            if r.opacity < 1.0 {
                m.fill = m.fill.with_opacity(r.opacity.max(0.0));
            }
            marks.push(m);
        }
        let legend = if opts.legend_hidden {
            Vec::new()
        } else {
            series
                .iter()
                .enumerate()
                .map(|(i, s)| (s.clone(), color_of(s, i)))
                .collect()
        };
        let count = marks.len();
        let x_ticks = self.axis_ticks(opts.x_marks.as_ref(), &marks, true);
        let y_ticks = self.axis_ticks(opts.y_marks.as_ref(), &marks, false);
        let named = |ticks: &Option<Vec<ChartTick>>| -> Option<String> {
            let labels = ticks.as_ref()?.iter().filter_map(|t| t.label.as_deref());
            Some(quote(&labels.collect::<Vec<_>>().join(", ")))
        };
        let axes = [("xAxis", named(&x_ticks)), ("yAxis", named(&y_ticks))];
        let mut draw = ChartDraw {
            x_num: NumAxis::default(),
            y_num: NumAxis::default(),
            x_title: opts.x_title.clone(),
            y_title: opts.y_title.clone(),
            x_ticks,
            y_ticks,
            marks,
            x_axis: !opts.x_hidden,
            y_axis: !opts.y_hidden,
            y_leading: opts.y_leading,
            x_domain: opts.x_domain,
            y_domain: opts.y_domain,
            x_zero: opts.x_zero && !times.0,
            y_zero: opts.y_zero && !times.1,
            legend,
            label_font: style_spec(TextStyle::Caption2),
            label: env.color("secondaryLabel"),
            grid: env.color("systemGray4"),
            background: env.color("systemBackground"),
        };
        draw.x_num = match (&opts.x_marks, times.0) {
            (spec, true) => self.time_axis(spec.as_ref(), &draw, true),
            (Some(spec), _) => self.num_axis(spec, &draw, true),
            _ => NumAxis::default(),
        };
        draw.y_num = match (&opts.y_marks, times.1) {
            (spec, true) => self.time_axis(spec.as_ref(), &draw, false),
            (Some(spec), _) => self.num_axis(spec, &draw, false),
            _ => NumAxis::default(),
        };
        let plotted = (!notes.is_empty()).then(|| draw.clone());
        let mut node = ViewNode::new(
            p.to_owned(),
            "Chart",
            Kind::Flexible,
            Draw::Chart(Box::new(draw)),
        );
        node.props.push(("marks".to_owned(), count.to_string()));
        for (key, labels) in axes {
            if let Some(labels) = labels {
                node.props.push((key.to_owned(), labels));
            }
        }
        let chart = self.push(node);
        match plotted {
            Some(draw) => self.annotated(chart, draw, notes, env, p),
            None => chart,
        }
    }

    /// The `chart…` view modifiers: options for the charts below; `None` for other modifiers.
    pub(crate) fn chart_modifier(
        &mut self,
        n: &NativeValue,
        member: &str,
        base: &Value,
        env: &Env,
        path: &str,
    ) -> Option<Vec<NodeId>> {
        if !member.starts_with("chart") {
            return None;
        }
        let mut o = env.chart.as_deref().cloned().unwrap_or_default();
        let hidden = |v: Option<&Value>| member_name(v).as_deref() == Some("hidden");
        match member {
            "chartXAxis" | "chartYAxis" => {
                let x = member == "chartXAxis";
                let mut spec = None;
                let (is_hidden, leading) = match n.arg("content").cloned() {
                    Some(c) => {
                        let marks = self.axis_marks(&c);
                        spec = marks.first().cloned();
                        let leading = marks
                            .iter()
                            .any(|m| member_name(m.arg("position")).as_deref() == Some("leading"));
                        (marks.is_empty(), leading)
                    }
                    None => (hidden(n.arg("visibility")), false),
                };
                if x {
                    o.x_hidden = is_hidden;
                    o.x_marks = spec;
                } else {
                    o.y_hidden = is_hidden;
                    o.y_marks = spec;
                    o.y_leading = leading;
                }
            }
            "chartLegend" => {
                if n.arg("visibility").is_some() {
                    o.legend_hidden = hidden(n.arg("visibility"));
                }
            }
            "chartXScale" | "chartYScale" => {
                let x = member == "chartXScale";
                if let Some(d) = n.arg("domain") {
                    let (domain, zero) = scale_domain(d);
                    if x {
                        o.x_domain = domain.or(o.x_domain);
                        o.x_zero = zero;
                    } else {
                        o.y_domain = domain.or(o.y_domain);
                        o.y_zero = zero;
                    }
                }
            }
            "chartForegroundStyleScale" => {
                let mut scale = Vec::new();
                if let Some(Value::Dict(d)) = n.arg("mapping") {
                    for (k, v) in &d.entries {
                        if let Some(f) = self.fill_of(v, env) {
                            scale.push((self.interp.display_string(k), f));
                        }
                    }
                }
                if let (Some(Value::Array(dom)), Some(Value::Array(range))) =
                    (n.arg("domain"), n.arg("range"))
                {
                    for (k, v) in dom.iter().zip(range.iter()) {
                        if let Some(f) = self.fill_of(v, env) {
                            scale.push((self.interp.display_string(k), f));
                        }
                    }
                }
                o.scale = scale;
            }
            "chartXAxisLabel" | "chartYAxisLabel" => {
                let title = match (n.arg("label").cloned(), n.arg("content").cloned()) {
                    (Some(l), _) => Some(crate::rich::text_of_value(self.interp, &l)),
                    (None, Some(c)) => {
                        let c = self.content_value(&c);
                        Some(self.joined_text(&c))
                    }
                    _ => None,
                };
                if member == "chartXAxisLabel" {
                    o.x_title = title;
                } else {
                    o.y_title = title;
                }
            }
            // `chartPlotStyle`, `chartOverlay`, `chartBackground`,
            // `chartScrollableAxes`, `chartXSelection`…: accepted, not drawn.
            _ => {}
        }
        let mut e = env.clone();
        e.chart = Some(Rc::new(o));
        Some(self.build(base, &e, path))
    }

    /// The `AxisMarks` of a `chartXAxis { … }` / `chartYAxis { … }` builder.
    fn axis_marks(&mut self, content: &Value) -> Vec<Rc<NativeValue>> {
        let content = self.content_value(content);
        let mut items = Vec::new();
        self.flatten(&content, "axis", &mut items);
        items
            .into_iter()
            .filter_map(|(v, _)| match v {
                Value::Native(n) if &*n.ty == "AxisMarks" => Some(n),
                _ => None,
            })
            .collect()
    }

    /// The values an `AxisMarks` names on an axis of categories, with the grid line and the
    /// label its content gives each of them; `None` for the automatic marks of the axis
    /// (numeric axes keep them: only their categories are laid out before drawing).
    fn axis_ticks(
        &mut self,
        spec: Option<&Rc<NativeValue>>,
        marks: &[ChartMark],
        x: bool,
    ) -> Option<Vec<ChartTick>> {
        let mut cats: Vec<String> = Vec::new();
        for m in marks {
            let vals = if x {
                [&m.x, &m.x_end]
            } else {
                [&m.y, &m.y_end]
            };
            for v in vals.into_iter().flatten() {
                if let ChartValue::Cat(s) = v
                    && !cats.contains(s)
                {
                    cats.push(s.clone());
                }
            }
        }
        if cats.is_empty() {
            return None;
        }
        let dated = cats
            .iter()
            .all(|c| self.chart_dates.iter().any(|(k, _)| k == c));
        if spec.is_none() && !dated {
            return None;
        }
        let dates = std::mem::take(&mut self.chart_dates);
        let date = |c: &String| dates.iter().find(|(k, _)| k == c).map(|(_, d)| d.clone());
        let shown: Vec<String> = match spec.and_then(|s| s.arg("values")) {
            Some(Value::Array(list)) => {
                let mut named = Vec::new();
                for v in list.iter() {
                    let v = match v {
                        Value::Date(d) => {
                            // The category of the same day (or the same instant).
                            let near = dates.iter().min_by(|a, b| {
                                let gap = |v: &Value| match v {
                                    Value::Date(e) => (e - d).abs(),
                                    _ => f64::INFINITY,
                                };
                                gap(&a.1).total_cmp(&gap(&b.1))
                            });
                            near.map(|(k, _)| k.clone())
                        }
                        Value::Str(s) => Some(s.to_string()),
                        other => Some(self.interp.display_string(other)),
                    };
                    named.extend(v);
                }
                cats.into_iter().filter(|c| named.contains(c)).collect()
            }
            Some(Value::Native(n)) if &*n.member == "stride" => {
                let unit = member_name(n.arg("component"));
                let count = match n.arg("count") {
                    Some(Value::Int(i)) => (*i).clamp(1, 10_000),
                    _ => 1,
                };
                #[allow(clippy::cast_precision_loss)]
                let step = stride_days(unit.as_deref().unwrap_or("day")) * 86_400.0 * count as f64;
                let mut first = None;
                let mut last = None;
                cats.into_iter()
                    .filter(|c| {
                        let Some(Value::Date(t)) = date(c) else {
                            return true;
                        };
                        let start = *first.get_or_insert(t);
                        // A little early for the days of a clock change.
                        let bucket = ((t - start) / step + 0.05).floor();
                        let new = last != Some(bucket);
                        last = Some(bucket);
                        new
                    })
                    .collect()
            }
            v if dated => {
                let wanted = match v {
                    Some(Value::Native(n)) => match n.arg("desiredCount") {
                        Some(Value::Int(i)) => usize::try_from(*i).unwrap_or(1).clamp(1, 50),
                        _ => 3,
                    },
                    _ => 3,
                };
                let every = band_step(self.chart_unit.as_deref(), cats.len(), wanted);
                cats.into_iter().step_by(every).collect()
            }
            _ => cats,
        };
        let total = shown.len();
        let content = spec.and_then(|s| s.arg("content").cloned());
        let mut ticks = Vec::with_capacity(total);
        for (i, c) in shown.into_iter().enumerate() {
            let value = date(&c).unwrap_or_else(|| Value::Str(c.as_str().into()));
            let mark = match &content {
                Some(f) => self.axis_mark(f, &value, &c, i, total),
                None => AxisMark {
                    grid: true,
                    tick: true,
                    label: Some(c.clone()),
                    centered: None,
                },
            };
            ticks.push(ChartTick {
                value: c,
                grid: mark.grid,
                tick: mark.tick,
                label: mark.label,
                centered: mark.centered.unwrap_or(!dated),
            });
        }
        self.chart_dates = dates;
        Some(ticks)
    }

    /// Runs the content of an `AxisMarks` for `value`, shown as `text` by default.
    fn axis_mark(
        &mut self,
        content: &Value,
        value: &Value,
        text: &str,
        index: usize,
        count: usize,
    ) -> AxisMark {
        let int = |n: usize| Value::Int(i64::try_from(n).unwrap_or(0));
        let args = vec![
            ("_value", value.clone()),
            ("index", int(index)),
            ("count", int(count)),
        ];
        let axis_value = self.interp.prelude_struct("AxisValue", args);
        let built = if matches!(content, Value::Func(_)) {
            self.interp.call_closure(content, vec![axis_value])
        } else {
            self.content_value(content)
        };
        let mut items = Vec::new();
        self.flatten(&built, "axis", &mut items);
        let mut out = AxisMark {
            grid: false,
            tick: false,
            label: None,
            centered: None,
        };
        for (v, _) in items {
            let mut cur = v;
            // Under its modifiers (`.foregroundStyle`, `.font`…).
            for _ in 0..64 {
                match &cur {
                    Value::Native(n) if &*n.member != "init" => match &n.recv {
                        Some(r) => cur = r.clone(),
                        None => break,
                    },
                    _ => break,
                }
            }
            let Value::Native(n) = &cur else { continue };
            match &*n.ty {
                "AxisGridLine" => out.grid = true,
                "AxisTick" => out.tick = true,
                "AxisValueLabel" => {
                    if let Some(Value::Bool(b)) = n.arg("centered") {
                        out.centered = Some(*b);
                    }
                    out.label = Some(if let Some(f) = n.arg("format") {
                        self.interp.format_value(value, f)
                    } else if let Some(c) = n.arg("content").cloned() {
                        let c = self.content_value(&c);
                        self.joined_text(&c)
                    } else if let Some(Value::Str(s)) = n.arg("label") {
                        s.to_string()
                    } else {
                        text.to_owned()
                    });
                }
                _ => {}
            }
        }
        out
    }

    /// The texts of `content`, in order (axis labels are drawn as text).
    fn joined_text(&mut self, content: &Value) -> String {
        let mut parts = Vec::new();
        self.flatten(content, "label", &mut parts);
        let texts: Vec<String> = parts
            .iter()
            .map(|(v, _)| crate::rich::text_of_value(self.interp, v))
            .collect();
        texts.join(" ")
    }

    /// What an `AxisMarks` asks of an axis of numbers. The values depend on the size of the
    /// chart, known after the layout: its content is run for every value the axis may show.
    fn num_axis(&mut self, spec: &Rc<NativeValue>, draw: &ChartDraw, x: bool) -> NumAxis {
        let f = |v: &Value| match v {
            #[allow(clippy::cast_precision_loss)]
            Value::Int(i) => Some(*i as f64),
            Value::Double(d) if d.is_finite() => Some(*d),
            _ => None,
        };
        let pick = match spec.arg("values") {
            Some(Value::Array(list)) => TickPick::Values(list.iter().filter_map(f).collect()),
            Some(Value::Native(n)) if &*n.member == "stride" => n
                .arg("step")
                .and_then(f)
                .filter(|s| *s > 0.0)
                .map_or(TickPick::Auto, TickPick::Stride),
            Some(Value::Native(n)) => match n.arg("desiredCount") {
                Some(Value::Int(i)) => {
                    TickPick::Count(usize::try_from(*i).unwrap_or(1).clamp(1, 50))
                }
                _ => TickPick::Auto,
            },
            _ => TickPick::Auto,
        };
        let mut axis = NumAxis { pick, marks: None };
        let Some(content) = spec.arg("content").cloned() else {
            return axis;
        };
        let Some(scale) = axis.scale(draw, x) else {
            return axis;
        };
        let mut shown = Vec::new();
        let ticks = axis.ticks(&scale);
        let count = ticks.len();
        for (i, t) in ticks.into_iter().enumerate() {
            #[allow(clippy::cast_possible_truncation)]
            let value = if t.value.fract() == 0.0 && t.value.abs() < 1e15 {
                Value::Int(t.value as i64)
            } else {
                Value::Double(t.value)
            };
            let text = t.label.unwrap_or_default();
            let mark = self.axis_mark(&content, &value, &text, i, count);
            shown.push(NumTick {
                value: t.value,
                grid: mark.grid,
                tick: mark.tick,
                label: mark.label,
            });
        }
        axis.marks = Some(shown);
        axis
    }

    /// The marks of an axis of dates without a unit: the domain ends with the data, and the
    /// marks are at the starts of the days, the hours… it has room for.
    #[allow(clippy::cast_precision_loss)]
    fn time_axis(&mut self, spec: Option<&Rc<NativeValue>>, draw: &ChartDraw, x: bool) -> NumAxis {
        let mut axis = NumAxis {
            pick: TickPick::Values(Vec::new()),
            marks: None,
        };
        let Some(Scale::Num { lo, hi, .. }) = axis.scale(draw, x) else {
            return axis;
        };
        let mut unit = "day".to_owned();
        let mut picked = None;
        let mut wanted = 3;
        match spec.and_then(|s| s.arg("values")) {
            Some(Value::Array(list)) => {
                let dates = list.iter().filter_map(|v| match v {
                    Value::Date(t) => Some(*t),
                    _ => None,
                });
                picked = Some(dates.collect::<Vec<f64>>());
            }
            Some(Value::Native(n)) if &*n.member == "stride" => {
                unit = member_name(n.arg("component")).unwrap_or(unit);
                let count = match n.arg("count") {
                    Some(Value::Int(i)) => (*i).clamp(1, 10_000),
                    _ => 1,
                };
                picked = Some(swiftpeek_interp::calendar_steps(lo, hi, &unit, count, 50));
            }
            Some(Value::Native(n)) => {
                if let Some(Value::Int(i)) = n.arg("desiredCount") {
                    wanted = usize::try_from(*i).unwrap_or(1).clamp(1, 50);
                }
            }
            _ => {}
        }
        let values = picked.unwrap_or_else(|| {
            let (u, count) = time_step(hi - lo, wanted);
            u.clone_into(&mut unit);
            swiftpeek_interp::calendar_steps(lo, hi, u, count, 50)
        });
        let content = spec.and_then(|s| s.arg("content").cloned());
        let total = values.len();
        let mut marks = Vec::with_capacity(total);
        for (i, &t) in values.iter().enumerate().take(200) {
            let text = self.date_label(t, &unit);
            let mark = match &content {
                Some(f) => self.axis_mark(f, &Value::Date(t), &text, i, total),
                None => AxisMark {
                    grid: true,
                    tick: true,
                    label: Some(text),
                    centered: None,
                },
            };
            marks.push(NumTick {
                value: t,
                grid: mark.grid,
                tick: mark.tick,
                label: mark.label,
            });
        }
        axis.pick = TickPick::Values(values);
        axis.marks = Some(marks);
        axis
    }

    /// The label of the date `t` on an axis whose marks are a `unit` apart.
    fn date_label(&self, t: f64, unit: &str) -> String {
        let date = Value::Date(t);
        let shown = |d: Option<&str>, h: Option<&str>| {
            self.interp.format_date(&date, d, h).unwrap_or_default()
        };
        match unit {
            "second" | "minute" => shown(None, Some("shortened")),
            // `9:00 AM` → `9 AM`.
            "hour" => shown(None, Some("shortened")).replacen(":00", "", 1),
            _ => short_date(&shown(Some("abbreviated"), None), Some(unit)),
        }
    }

    /// The category of the date `t` on an axis of `unit`s.
    fn date_name(&mut self, t: f64, unit: &str) -> String {
        let name = self.date_label(t, unit);
        if !self.chart_dates.iter().any(|(k, _)| *k == name) {
            self.chart_dates.push((name.clone(), Value::Date(t)));
        }
        name
    }

    /// A mark and its chart content modifiers; `None` for anything else.
    fn chart_mark(&mut self, v: &Value, env: &Env) -> Option<RawMark> {
        let mut mods = Vec::new();
        let mut cur = v;
        let base = loop {
            let Value::Native(n) = cur else {
                return None;
            };
            match &n.recv {
                Some(r) if &*n.member != "init" && mods.len() < 64 => {
                    mods.push(Rc::clone(n));
                    cur = r;
                }
                _ => break Rc::clone(n),
            }
        };
        if &*base.member != "init" {
            return None;
        }
        let kind = match &*base.ty {
            "BarMark" => MarkKind::Bar,
            "LineMark" => MarkKind::Line,
            "PointMark" => MarkKind::Point,
            "AreaMark" => MarkKind::Area,
            "RuleMark" => MarkKind::Rule,
            "RectangleMark" => MarkKind::Rectangle,
            "SectorMark" => MarkKind::Sector,
            _ => return None,
        };
        let x = self.position(base.arg("x").or_else(|| base.arg("xStart")));
        let x_end = self.position(base.arg("xEnd"));
        let y = self.position(base.arg("y").or_else(|| base.arg("yStart")));
        let y_end = self.position(base.arg("yEnd"));
        let angle = match self.plottable(base.arg("angle")) {
            Some(ChartValue::Num(a)) => a,
            _ => 0.0,
        };
        let series = self.plottable(base.arg("series")).map(|s| value_text(&s));
        let stacked = matches!(kind, MarkKind::Bar | MarkKind::Area)
            && member_name(base.arg("stacking")).as_deref() != Some("unstacked");
        let mut m = ChartMark {
            kind,
            x,
            x_end,
            y,
            y_end,
            angle,
            fill: Fill::Color(env.accent()),
            series,
            group: None,
            corner: None,
            line_width: if kind == MarkKind::Rule { 1.0 } else { 2.0 },
            dash: Vec::new(),
            curve: Curve::Linear,
            symbol: (kind == MarkKind::Point).then_some(POINT_SIZE),
            ring: false,
            width: dimension(base.arg("width")),
            height: dimension(base.arg("height")),
            inner: dimension(base.arg("innerRadius")),
            outer: dimension(base.arg("outerRadius")),
            inset: base
                .arg("angularInset")
                .and_then(number)
                .unwrap_or(0.0)
                .max(0.0),
            stacked,
        };
        let mut raw = RawMark {
            mark: m.clone(),
            by: None,
            styled: false,
            opacity: 1.0,
            notes: Vec::new(),
        };
        // Innermost modifier first; outer ones win.
        for md in mods.iter().rev() {
            match &*md.member {
                "foregroundStyle" => {
                    if let Some(by) = self.plottable(md.arg("value")) {
                        raw.by = Some(value_text(&by));
                    } else if let Some(f) = md.arg("style").and_then(|s| self.fill_of(s, env)) {
                        m.fill = f;
                        raw.styled = true;
                    }
                }
                "cornerRadius" => {
                    m.corner = Some(md.arg("radius").and_then(number).unwrap_or(0.0).max(0.0));
                }
                "clipShape" => {
                    m.corner = match md.arg("shape").and_then(|s| self.shape_of(s, env)) {
                        Some(ShapeKind::RoundedRect { radius, .. }) => Some(radius.max(0.0)),
                        Some(ShapeKind::Capsule | ShapeKind::Circle) => Some(f32::MAX),
                        _ => m.corner,
                    };
                }
                "opacity" => {
                    raw.opacity *= md.arg("opacity").and_then(number).unwrap_or(1.0);
                }
                "lineStyle" => {
                    if let Some(Value::Native(s)) = md.arg("style") {
                        if let Some(w) = s.arg("lineWidth").and_then(number) {
                            m.line_width = w.clamp(0.0, 100.0);
                        }
                        if let Some(Value::Array(d)) = s.arg("dash") {
                            m.dash = d.iter().take(16).filter_map(number).collect();
                        }
                    }
                }
                "symbol" => {
                    if m.symbol.is_none() {
                        m.symbol = Some(POINT_SIZE);
                    }
                    // A line has the outline of a basic shape, a `Circle()` is filled.
                    let shape = md.args.first().map(|(_, v)| v);
                    m.ring = kind == MarkKind::Line
                        && matches!(shape, Some(Value::Native(n)) if &*n.member == "circle");
                }
                "symbolSize" => {
                    if let Some(s) = md.arg("size").and_then(number) {
                        // The size is the symbol's area.
                        m.symbol =
                            Some(2.0 * (s.clamp(0.0, 10_000.0) / std::f32::consts::PI).sqrt());
                    }
                }
                "interpolationMethod" => {
                    m.curve = Curve::named(member_name(md.arg("method")).as_deref());
                }
                "annotation" => {
                    if let Some(content) = md.arg("content") {
                        raw.notes.push(Note {
                            position: member_name(md.arg("position"))
                                .unwrap_or_else(|| "automatic".to_owned()),
                            alignment: md
                                .arg("alignment")
                                .and_then(crate::style::alignment)
                                .unwrap_or(Alignment::CENTER),
                            spacing: md.arg("spacing").and_then(number),
                            content: content.clone(),
                        });
                    }
                }
                "position" => {
                    m.group = self.plottable(md.arg("value")).map(|v| value_text(&v));
                }
                _ => {}
            }
        }
        raw.mark = m;
        Some(raw)
    }

    /// The value of a `.value(label, value)` on an axis: a date without a unit is a point in
    /// time, see [`INSTANT`].
    fn position(&mut self, v: Option<&Value>) -> Option<ChartValue> {
        if let Some(Value::Native(n)) = v
            && &*n.ty == "PlottableValue"
            && let Some(Value::Date(t)) = n.arg("value")
            && member_name(n.arg("unit")).is_none()
        {
            return Some(ChartValue::Cat(format!("{INSTANT}{t}")));
        }
        self.plottable(v)
    }

    /// The value of a `.value(label, value)`.
    fn plottable(&mut self, v: Option<&Value>) -> Option<ChartValue> {
        let Value::Native(n) = v? else {
            return None;
        };
        if &*n.ty != "PlottableValue" {
            return None;
        }
        let inner = n.arg("value")?;
        Some(match inner {
            Value::Int(i) => {
                #[allow(clippy::cast_precision_loss)]
                let f = *i as f64;
                ChartValue::Num(f)
            }
            Value::Double(d) if d.is_finite() => ChartValue::Num(*d),
            Value::Date(t) => {
                let unit = member_name(n.arg("unit"));
                let name = self.date_name(*t, unit.as_deref().unwrap_or("day"));
                if unit.is_some() {
                    self.chart_unit = unit;
                }
                ChartValue::Cat(name)
            }
            Value::Str(s) => ChartValue::Cat(s.to_string()),
            other => ChartValue::Cat(self.interp.display_string(other)),
        })
    }
}

/// `"Dec 15, 2026"` → `"Dec 15"` (`"Dec"` by month, `"2026"` by year).
fn short_date(full: &str, unit: Option<&str>) -> String {
    let mut parts = full.split(", ");
    let day = parts.next().unwrap_or_default();
    let year = parts.next().unwrap_or_default();
    match unit {
        Some("year") => year.to_owned(),
        Some("month" | "quarter") => day.split(' ').next().unwrap_or_default().to_owned(),
        _ => day.to_owned(),
    }
}

/// The marks of a category axis: `named`, or one with a grid line and a label per category.
pub(crate) fn ticks_of(named: Option<&Vec<ChartTick>>, cats: &[String]) -> Vec<ChartTick> {
    named.cloned().unwrap_or_else(|| {
        cats.iter()
            .map(|c| ChartTick {
                value: c.clone(),
                grid: true,
                tick: true,
                label: Some(c.clone()),
                centered: true,
            })
            .collect()
    })
}

/// Of how many `unit`s one is marked, for about `wanted` intervals between `count` of them.
#[allow(clippy::cast_precision_loss)]
fn band_step(unit: Option<&str>, count: usize, wanted: usize) -> usize {
    let steps: &[usize] = match unit {
        Some("day" | "weekday") => &[1, 2, 7, 14, 28],
        Some("month") => &[1, 3, 6, 12, 24],
        Some("hour") => &[1, 2, 3, 6, 12, 24],
        Some("minute" | "second") => &[1, 5, 10, 15, 30, 60],
        _ => &[1, 2, 5, 10, 20, 50],
    };
    let score = |s: usize| (count as f64 / s as f64 - wanted as f64).abs();
    let best = steps
        .iter()
        .min_by(|a, b| score(**a).total_cmp(&score(**b)));
    best.copied().unwrap_or(1)
}

/// A vertical grid line, dashed as iOS draws the lines of a horizontal axis.
fn upright(x: f32, y0: f32, y1: f32) -> Vec<PathEl> {
    let style = StrokeStyle {
        dash: vec![2.0, 2.0],
        ..StrokeStyle::new(0.5)
    };
    let line = [
        PathEl::MoveTo(Point::new(x, y0)),
        PathEl::LineTo(Point::new(x, y1)),
    ];
    stroke_outline(&line, &style)
}

/// The dashes of a line of `m`, as an outline to fill.
fn dashes(line: &[PathEl], m: &ChartMark) -> Vec<PathEl> {
    let style = StrokeStyle {
        dash: m.dash.clone(),
        ..StrokeStyle::new(m.line_width)
    };
    stroke_outline(line, &style)
}

/// A `MarkDimension`.
fn dimension(v: Option<&Value>) -> MarkSize {
    match v {
        Some(Value::Native(n)) => {
            let x = n.args.first().and_then(|(_, a)| number(a)).unwrap_or(0.0);
            match &*n.member {
                "fixed" => MarkSize::Fixed(x.max(0.0)),
                "ratio" => MarkSize::Ratio(x.clamp(0.0, 1.0)),
                "inset" => MarkSize::Inset(x.max(0.0)),
                _ => MarkSize::Auto,
            }
        }
        Some(v) => number(v).map_or(MarkSize::Auto, |x| MarkSize::Fixed(x.max(0.0))),
        None => MarkSize::Auto,
    }
}

/// A `chartXScale(domain:)` argument: a fixed numeric domain, and whether an automatic
/// domain includes zero.
fn scale_domain(v: &Value) -> (Option<(f64, f64)>, bool) {
    let f = |v: &Value| match v {
        Value::Int(i) => {
            #[allow(clippy::cast_precision_loss)]
            let f = *i as f64;
            Some(f)
        }
        Value::Double(d) if d.is_finite() => Some(*d),
        Value::Date(t) => Some(*t),
        _ => None,
    };
    match v {
        Value::Range(r) => {
            let lo = r.lower.as_ref().and_then(f);
            let hi = r.upper.as_ref().and_then(f);
            match (lo, hi) {
                (Some(lo), Some(hi)) if hi > lo => (Some((lo, hi)), true),
                _ => (None, true),
            }
        }
        Value::Array(a) => {
            let nums: Vec<f64> = a.iter().filter_map(f).collect();
            match (nums.first(), nums.last()) {
                (Some(&lo), Some(&hi)) if hi > lo => (Some((lo, hi)), true),
                _ => (None, true),
            }
        }
        Value::Native(n) if &*n.member == "automatic" => (
            None,
            !matches!(n.arg("includesZero"), Some(Value::Bool(false))),
        ),
        _ => (None, true),
    }
}

/// A plotted value as text (series names, categories).
pub(crate) fn value_text(v: &ChartValue) -> String {
    match v {
        ChartValue::Cat(s) => s.clone(),
        ChartValue::Num(x) => number_text(*x, 1.0),
    }
}

/// A number with grouping separators and as many decimals as `step` needs.
pub(crate) fn number_text(x: f64, step: f64) -> String {
    let mut decimals = 0usize;
    let mut s = step.abs();
    while decimals < 6 && s > 0.0 && (s - s.round()).abs() > 1e-9 * s.max(1.0) {
        s *= 10.0;
        decimals += 1;
    }
    let text = format!("{:.*}", decimals, x.abs());
    let (int, frac) = text.split_once('.').unwrap_or((&text, ""));
    let mut grouped = String::new();
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let sign = if x < 0.0 && text.chars().any(|c| c.is_ascii_digit() && c != '0') {
        "-"
    } else {
        ""
    };
    if frac.is_empty() {
        format!("{sign}{grouped}")
    } else {
        format!("{sign}{grouped}.{frac}")
    }
}

/// Draws a chart into `f`.
#[allow(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]
pub(crate) fn paint_chart(p: &mut Painter<'_>, c: &ChartDraw, f: Rect) {
    if f.width <= 0.0 || f.height <= 0.0 || c.marks.is_empty() {
        return;
    }
    let label = |text: String| TextDraw {
        text,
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
    // Legend at the bottom.
    let area = above_legend(p.text, c, f, p.scale);
    if !c.legend.is_empty() {
        let y = area.max_y() + LEGEND_GAP;
        let at = Rect::new(f.x, y, f.width, (f.max_y() - y).max(0.0));
        for (t, r, fill) in legend(p.text, c, at, p.scale).0 {
            let d = LEGEND_DOT;
            let dot_at = Point::new(r.x - LEGEND_INSET - d / 2.0, r.y + r.height / 2.0);
            let around = Rect::new(r.x - LEGEND_INSET - d, r.y, d, d);
            dot(p, dot_at, d, paint_of(&fill, around));
            p.text(&t, r);
        }
    }
    if c.marks.iter().all(|m| m.kind == MarkKind::Sector) {
        pie(p, c, area);
        return;
    }
    let Some(plan) = Plan::new(p.text, c, area, p.scale) else {
        return;
    };
    let Plan {
        plot,
        ref xs,
        ref ys,
        xspan,
        yspan,
        ref ext,
        ref y_labels,
        y_width,
        ref names,
        ..
    } = plan;
    let hair = 0.5_f32;
    for (title, x) in [(&c.y_title, false), (&c.x_title, true)] {
        let Some(title) = title else { continue };
        let l = fit_text(p.text, &label(title.clone()), None, None, p.scale);
        let at = if x {
            (plot.x, area.max_y() - l.height)
        } else if c.y_leading {
            (area.x, area.y)
        } else {
            (area.max_x() - l.width, area.y)
        };
        p.text(
            &label(title.clone()),
            Rect::new(at.0, at.1, l.width + 1.0, l.height),
        );
    }
    // Grid and labels.
    let fill_rect = |p: &mut Painter<'_>, r: Rect, color: Color| {
        p.items.push(Item::Fill {
            shape: Shape::Rect(r),
            paint: Paint::Solid(color),
        });
    };
    if c.y_axis {
        let label_x = if c.y_leading {
            area.x
        } else {
            plot.max_x() + LABEL_GAP
        };
        match ys {
            Scale::Num { .. } => {
                for t in y_labels {
                    let y = at(ys, yspan, t.value);
                    if t.grid {
                        fill_rect(
                            p,
                            Rect::new(plot.x, y - hair / 2.0, plot.width, hair),
                            c.grid,
                        );
                    }
                    let Some(text) = &t.label else { continue };
                    let l = fit_text(p.text, &label(text.clone()), None, None, p.scale);
                    let dx = if c.y_leading { y_width - l.width } else { 0.0 };
                    p.text(
                        &label(text.clone()),
                        Rect::new(label_x + dx, y - l.height / 2.0, l.width + 1.0, l.height),
                    );
                }
            }
            Scale::Cat(cats) => {
                let half = yspan.len.abs() / cats.len().max(1) as f32 / 2.0;
                let line = |y: f32| Rect::new(plot.x, y - hair / 2.0, plot.width, hair);
                for t in ticks_of(c.y_ticks.as_ref(), cats) {
                    let last = cats.last() == Some(&t.value);
                    let Some(y) = place(ys, yspan, &ChartValue::Cat(t.value)) else {
                        continue;
                    };
                    // The lines part the categories.
                    if t.grid {
                        fill_rect(p, line(y - half), c.grid);
                        if last {
                            fill_rect(p, line(y + half), c.grid);
                        }
                    }
                    let Some(name) = t.label else { continue };
                    let l = fit_text(p.text, &label(name.clone()), None, None, p.scale);
                    let dx = if c.y_leading { y_width - l.width } else { 0.0 };
                    let at = if *names > 0.0 {
                        (plot.x + LABEL_INSET, y - half + NAME_TOP)
                    } else {
                        (label_x + dx, y - l.height / 2.0)
                    };
                    p.text(
                        &label(name.clone()),
                        Rect::new(at.0, at.1, l.width + 1.0, l.height),
                    );
                }
            }
            Scale::None => {}
        }
    }
    if c.x_axis {
        let label_y = plot.max_y() + 4.0;
        let upright = |p: &mut Painter<'_>, x: f32, tick: bool| {
            let bottom = plot.max_y() + if tick { TICK } else { 0.0 };
            p.items.push(Item::Fill {
                shape: Shape::Path(upright(x, plot.y, bottom)),
                paint: Paint::Solid(c.grid),
            });
        };
        match xs {
            Scale::Num { .. } => {
                for t in c.x_num.ticks(xs) {
                    let x = at(xs, xspan, t.value);
                    if t.grid {
                        upright(p, x, t.tick);
                    }
                    let Some(text) = t.label else { continue };
                    let l = fit_text(p.text, &label(text.clone()), None, None, p.scale);
                    if x + LABEL_INSET + l.width <= plot.max_x() + 0.5 {
                        p.text(
                            &label(text),
                            Rect::new(x + LABEL_INSET, label_y, l.width + 1.0, l.height),
                        );
                    }
                }
            }
            Scale::Cat(cats) => {
                let ticks = ticks_of(c.x_ticks.as_ref(), cats);
                let b = xspan.len.abs() / ticks.len().max(1) as f32;
                let widest = ticks
                    .iter()
                    .filter_map(|t| t.label.as_ref())
                    .map(|s| fit_text(p.text, &label(s.clone()), None, None, p.scale).width)
                    .fold(0.0_f32, f32::max);
                let every = if b > 0.0 {
                    (((widest + 4.0) / b).ceil() as usize).max(1)
                } else {
                    1
                };
                let half = xspan.len.abs() / cats.len().max(1) as f32 / 2.0;
                let starts: Vec<f32> = ticks
                    .iter()
                    .filter(|t| t.label.is_some())
                    .filter_map(|t| place(xs, xspan, &ChartValue::Cat(t.value.clone())))
                    .map(|x| x - half)
                    .collect();
                for (i, t) in ticks.into_iter().enumerate() {
                    let last = cats.last() == Some(&t.value);
                    let Some(x) = place(xs, xspan, &ChartValue::Cat(t.value)) else {
                        continue;
                    };
                    // The lines part the categories.
                    if t.grid {
                        upright(p, x - half, t.tick);
                        if last && t.centered {
                            upright(p, x + half, t.tick);
                        }
                    }
                    if !t.centered {
                        // After its line, cut short before the next label.
                        let Some(name) = t.label else { continue };
                        let left = x - half + LABEL_INSET;
                        let next = starts.iter().copied().find(|s| *s > left);
                        let room = next.unwrap_or(plot.max_x()) - left;
                        let l = fit_text(p.text, &label(name.clone()), Some(room), None, p.scale);
                        if room > 0.0 {
                            p.text(&label(name), Rect::new(left, label_y, room, l.height));
                        }
                        continue;
                    }
                    let Some(name) = t.label.filter(|_| i % every == 0) else {
                        continue;
                    };
                    let l = fit_text(p.text, &label(name.clone()), None, None, p.scale);
                    p.text(
                        &label(name.clone()),
                        Rect::new(x - l.width / 2.0, label_y, l.width + 1.0, l.height),
                    );
                }
            }
            Scale::None => {}
        }
    }
    let rounded = |r: Rect, corner: f32| -> Shape {
        let radius = corner.min(r.width.abs() / 2.0).min(r.height.abs() / 2.0);
        if radius > 0.0 {
            Shape::RoundedRect {
                rect: r,
                radius,
                continuous: true,
            }
        } else {
            Shape::Rect(r)
        }
    };
    let mut drawn_series: Vec<(MarkKind, Option<String>)> = Vec::new();
    for (i, m) in c.marks.iter().enumerate() {
        let paint = |r: Rect| paint_of(&m.fill, r);
        match m.kind {
            MarkKind::Bar | MarkKind::Rectangle => {
                let Some(r) = plan.mark_rect(c, i) else {
                    continue;
                };
                if r.width > 0.0 && r.height > 0.0 {
                    let shape = if m.kind == MarkKind::Bar {
                        plan.bar_end(c, i, r)
                    } else {
                        rounded(r, m.corner.unwrap_or(0.0))
                    };
                    p.items.push(Item::Fill {
                        shape,
                        paint: paint(r),
                    });
                }
            }
            MarkKind::Line | MarkKind::Area => {
                let id = (m.kind, m.series.clone());
                if drawn_series.contains(&id) {
                    continue;
                }
                drawn_series.push(id);
                let mut top = Vec::new();
                let mut bottom = Vec::new();
                for (j, o) in c.marks.iter().enumerate() {
                    if o.kind != m.kind || o.series != m.series {
                        continue;
                    }
                    let Some(x) = o.x.as_ref().and_then(|v| place(xs, xspan, v)) else {
                        continue;
                    };
                    if o.kind == MarkKind::Area {
                        let Some((a, b)) = ext.get(j).copied().flatten() else {
                            continue;
                        };
                        top.push(Point::new(x, at(ys, yspan, b)));
                        bottom.push(Point::new(x, at(ys, yspan, a)));
                    } else if let Some(y) = o.y.as_ref().and_then(|v| place(ys, yspan, v)) {
                        top.push(Point::new(x, y));
                    }
                }
                let Some(&first) = top.first() else {
                    continue;
                };
                let mut els = vec![PathEl::MoveTo(first)];
                curve(&top, m.curve, &mut els);
                if m.kind == MarkKind::Area {
                    bottom.reverse();
                    els.extend(bottom.first().map(|&q| PathEl::LineTo(q)));
                    curve(&bottom, m.curve, &mut els);
                    els.push(PathEl::Close);
                    p.items.push(Item::Fill {
                        shape: Shape::Path(els),
                        paint: paint(plot),
                    });
                } else {
                    if top.len() > 1 && m.line_width > 0.0 {
                        p.items.push(if m.dash.is_empty() {
                            Item::Stroke {
                                shape: Shape::Path(els),
                                paint: paint(plot),
                                width: m.line_width,
                            }
                        } else {
                            Item::Fill {
                                shape: Shape::Path(dashes(&els, m)),
                                paint: paint(plot),
                            }
                        });
                    }
                    if let Some(d) = m.symbol {
                        for q in &top {
                            dot(p, *q, d, paint(plot));
                            if m.ring {
                                dot(p, *q, d - 2.0 * RING, Paint::Solid(c.background));
                            }
                        }
                    }
                }
            }
            MarkKind::Point => {
                let (Some(x), Some(y)) = (
                    m.x.as_ref()
                        .and_then(|v| place(xs, xspan, v))
                        .or_else(|| m.x.is_none().then_some(plot.x + plot.width / 2.0)),
                    m.y.as_ref()
                        .and_then(|v| place(ys, yspan, v))
                        .or_else(|| m.y.is_none().then_some(plot.y + plot.height / 2.0)),
                ) else {
                    continue;
                };
                let d = m.symbol.unwrap_or(POINT_SIZE);
                dot(p, Point::new(x, y), d, paint(plot));
            }
            MarkKind::Rule => {
                let Some(r) = plan.mark_rect(c, i) else {
                    continue;
                };
                let shape = if m.dash.is_empty() {
                    Shape::Rect(r)
                } else {
                    let (a, b) = if r.width >= r.height {
                        let y = r.y + r.height / 2.0;
                        (Point::new(r.x, y), Point::new(r.max_x(), y))
                    } else {
                        let x = r.x + r.width / 2.0;
                        (Point::new(x, r.y), Point::new(x, r.max_y()))
                    };
                    Shape::Path(dashes(&[PathEl::MoveTo(a), PathEl::LineTo(b)], m))
                };
                p.items.push(Item::Fill {
                    shape,
                    paint: paint(r),
                });
            }
            MarkKind::Sector => {}
        }
    }
}

/// A filled circle of diameter `d` centered on `q`.
fn dot(p: &mut Painter<'_>, q: Point, d: f32, paint: Paint) {
    if d > 0.0 {
        p.items.push(Item::Fill {
            shape: Shape::Ellipse(Rect::new(q.x - d / 2.0, q.y - d / 2.0, d, d)),
            paint,
        });
    }
}

/// Between the plot area and the legend.
const LEGEND_GAP: f32 = 8.0;
/// The dot of a legend entry.
const LEGEND_DOT: f32 = 8.0;
/// Between the dot of a legend entry and its name.
const LEGEND_INSET: f32 = 5.0;
/// Between two legend entries.
const LEGEND_SPACING: f32 = 8.0;

/// The part of a chart's frame above its legend.
pub(crate) fn above_legend(text: &mut TextSystem, c: &ChartDraw, f: Rect, scale: f32) -> Rect {
    let mut area = f;
    if !c.legend.is_empty() {
        let h = legend(text, c, f, scale).1;
        area.height = (area.height - h - LEGEND_GAP).max(0.0);
    }
    area
}

/// The names of the legend, wrapped in rows from the top of `f`, and their total height.
fn legend(
    text: &mut TextSystem,
    c: &ChartDraw,
    f: Rect,
    scale: f32,
) -> (Vec<(TextDraw, Rect, Fill)>, f32) {
    let mut out: Vec<(TextDraw, Rect, Fill)> = Vec::new();
    let (mut x, mut y) = (f.x, f.y);
    let mut bottom = f.y;
    for (name, fill) in &c.legend {
        let t = TextDraw {
            text: name.clone(),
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
        let lh = l.height.max(1.0);
        let w = LEGEND_DOT + LEGEND_INSET + l.width;
        if x > f.x && x + w > f.x + f.width {
            x = f.x;
            y += lh + 4.0;
        }
        bottom = y + lh;
        let at = Rect::new(x + LEGEND_DOT + LEGEND_INSET, y, l.width + 1.0, lh);
        out.push((t, at, fill.clone()));
        x += w + LEGEND_SPACING;
    }
    (out, bottom - f.y)
}

/// A pie or donut: sectors clockwise from the top.
#[allow(clippy::cast_possible_truncation)]
fn pie(p: &mut Painter<'_>, c: &ChartDraw, area: Rect) {
    let total: f64 = c.marks.iter().map(|m| m.angle.max(0.0)).sum();
    let s = area.width.min(area.height);
    if total <= 0.0 || s <= 0.0 {
        return;
    }
    let center = Point::new(area.x + area.width / 2.0, area.y + area.height / 2.0);
    let full = s / 2.0;
    let mut t0 = 0.0_f64;
    for m in &c.marks {
        let a = m.angle.max(0.0);
        if a <= 0.0 {
            continue;
        }
        let t1 = t0 + a / total;
        let ro = match m.outer {
            MarkSize::Auto => full,
            MarkSize::Fixed(v) => v.min(full),
            MarkSize::Ratio(r) => full * r,
            MarkSize::Inset(i) => (full - i).max(0.0),
        };
        let ri = match m.inner {
            MarkSize::Auto => 0.0,
            MarkSize::Fixed(v) => v.min(ro),
            MarkSize::Ratio(r) => full * r,
            MarkSize::Inset(i) => (ro - i).max(0.0),
        };
        let (a0, a1) = (t0 as f32, t1 as f32);
        let mut els = Vec::new();
        let (start, _) = on_circle(center, ro, a0);
        els.push(PathEl::MoveTo(start));
        arc_to(&mut els, center, ro, a0, a1);
        if ri > 0.0 {
            let (inner_end, _) = on_circle(center, ri, a1);
            els.push(PathEl::LineTo(inner_end));
            arc_to(&mut els, center, ri, a1, a0);
        } else {
            els.push(PathEl::LineTo(center));
        }
        els.push(PathEl::Close);
        let paint = paint_of(&m.fill, area);
        p.items.push(Item::Fill {
            shape: Shape::Path(els.clone()),
            paint,
        });
        if m.inset > 0.0 {
            // Gaps between sectors: the outline in the background color.
            p.items.push(Item::Stroke {
                shape: Shape::Path(els),
                paint: Paint::Solid(c.background),
                width: m.inset,
            });
        }
        t0 = t1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_grouped_with_the_decimals_of_the_step() {
        assert_eq!(number_text(2500.0, 500.0), "2,500");
        assert_eq!(number_text(0.4, 0.2), "0.4");
        assert_eq!(number_text(-1_250_000.0, 250_000.0), "-1,250,000");
        assert_eq!(number_text(0.25, 0.05), "0.25");
        assert_eq!(number_text(-0.0, 1.0), "0");
    }

    #[test]
    fn short_dates() {
        assert_eq!(short_date("Dec 15, 2026", None), "Dec 15");
        assert_eq!(short_date("Dec 15, 2026", Some("month")), "Dec");
        assert_eq!(short_date("Dec 15, 2026", Some("year")), "2026");
    }
}
