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
//!   visibility. Annotations, selections, scrolling and interpolation methods are accepted
//!   and not drawn (lines are straight segments).
//!
//! The y axis labels sit on the trailing side, the x axis labels below the plot; grid lines
//! follow the ticks. The proportions are approximations of iOS 18 to be calibrated by the
//! conformance harness.

use std::collections::BTreeMap;
use std::rc::Rc;

use swiftpeek_index::{Category, Severity};
use swiftpeek_interp::Value;
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Kind, Rect};
use swiftpeek_render::{Color, Item, Paint, PathEl, Point, Shape, StrokeStyle, stroke_outline};
use swiftpeek_text::{TextAlign, TextStyle, style_spec};

use crate::build::{Builder, Env, member_name, quote};
use crate::paint::{Painter, arc_to, fit_text, on_circle, paint_of};
use crate::style::number;
use crate::tree::{
    ChartDraw, ChartMark, ChartTick, ChartValue, Draw, Fill, MarkKind, MarkSize, NodeId, TextDraw,
    ViewNode,
};

/// Most marks drawn in one chart.
const MAX_MARKS: usize = 2000;

/// Series colors, in order of first appearance.
const PALETTE: [&str; 8] = [
    "blue", "green", "orange", "purple", "red", "cyan", "yellow", "brown",
];

/// Default point symbol diameter (a symbol of area 30 pt²).
const POINT_SIZE: f32 = 6.2;

/// Automatic bar width, as a fraction of the category band.
const BAR_RATIO: f32 = 0.6;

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
        }
    }
}

/// What the content of an `AxisMarks` shows for one value.
struct AxisMark {
    grid: bool,
    label: Option<String>,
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
        let mut raw = Vec::new();
        let mut skipped = 0usize;
        for (v, _) in items.iter().take(MAX_MARKS) {
            match self.chart_mark(v, env) {
                Some(m) => raw.push(m),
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
        for r in raw {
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
        let draw = ChartDraw {
            x_ticks,
            y_ticks,
            marks,
            x_axis: !opts.x_hidden,
            y_axis: !opts.y_hidden,
            y_leading: opts.y_leading,
            x_domain: opts.x_domain,
            y_domain: opts.y_domain,
            x_zero: opts.x_zero,
            y_zero: opts.y_zero,
            legend,
            label_font: style_spec(TextStyle::Caption2),
            label: env.color("secondaryLabel"),
            grid: env.color("systemGray4"),
            background: env.color("systemBackground"),
        };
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
        self.push(node)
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
            // `chartXAxisLabel`, `chartPlotStyle`, `chartOverlay`, `chartBackground`,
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
        let spec = spec?;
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
        let dates = std::mem::take(&mut self.chart_dates);
        let date = |c: &String| dates.iter().find(|(k, _)| k == c).map(|(_, d)| d.clone());
        let shown: Vec<String> = match spec.arg("values") {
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
            _ => cats,
        };
        let total = shown.len();
        let content = spec.arg("content").cloned();
        let mut ticks = Vec::with_capacity(total);
        for (i, c) in shown.into_iter().enumerate() {
            let value = date(&c).unwrap_or_else(|| Value::Str(c.as_str().into()));
            let mark = match &content {
                Some(f) => self.axis_mark(f, &value, &c, i, total),
                None => AxisMark {
                    grid: true,
                    label: Some(c.clone()),
                },
            };
            ticks.push(ChartTick {
                value: c,
                grid: mark.grid,
                label: mark.label,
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
            label: None,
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
                "AxisValueLabel" => {
                    out.label = Some(if let Some(f) = n.arg("format") {
                        self.interp.format_value(value, f)
                    } else if let Some(c) = n.arg("content").cloned() {
                        let c = self.content_value(&c);
                        let mut parts = Vec::new();
                        self.flatten(&c, "label", &mut parts);
                        parts
                            .iter()
                            .map(|(v, _)| crate::build::text_of_value(self.interp, v))
                            .collect::<Vec<_>>()
                            .join(" ")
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
        let x = self.plottable(base.arg("x").or_else(|| base.arg("xStart")));
        let x_end = self.plottable(base.arg("xEnd"));
        let y = self.plottable(base.arg("y").or_else(|| base.arg("yStart")));
        let y_end = self.plottable(base.arg("yEnd"));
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
            corner: 0.0,
            line_width: if kind == MarkKind::Rule { 1.0 } else { 2.0 },
            dash: Vec::new(),
            symbol: (kind == MarkKind::Point).then_some(POINT_SIZE),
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
                    m.corner = md.arg("radius").and_then(number).unwrap_or(0.0).max(0.0);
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
                }
                "symbolSize" => {
                    if let Some(s) = md.arg("size").and_then(number) {
                        // The size is the symbol's area.
                        m.symbol =
                            Some(2.0 * (s.clamp(0.0, 10_000.0) / std::f32::consts::PI).sqrt());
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
            Value::Date(_) => {
                let unit = member_name(n.arg("unit"));
                let full = self
                    .interp
                    .format_date(inner, Some("abbreviated"), None)
                    .unwrap_or_default();
                let name = short_date(&full, unit.as_deref());
                if !self.chart_dates.iter().any(|(k, _)| *k == name) {
                    self.chart_dates.push((name.clone(), inner.clone()));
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
        Some("month") => day.split(' ').next().unwrap_or_default().to_owned(),
        _ => day.to_owned(),
    }
}

/// The marks of a category axis: `named`, or one with a grid line and a label per category.
fn ticks_of(named: Option<&Vec<ChartTick>>, cats: &[String]) -> Vec<ChartTick> {
    named.cloned().unwrap_or_else(|| {
        cats.iter()
            .map(|c| ChartTick {
                value: c.clone(),
                grid: true,
                label: Some(c.clone()),
            })
            .collect()
    })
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
fn value_text(v: &ChartValue) -> String {
    match v {
        ChartValue::Cat(s) => s.clone(),
        ChartValue::Num(x) => number_text(*x, 1.0),
    }
}

/// A number with grouping separators and as many decimals as `step` needs.
fn number_text(x: f64, step: f64) -> String {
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

/// A "nice" domain covering `lo…hi` with about `target` intervals: `(lo, hi, step)`.
fn nice(lo: f64, hi: f64, target: usize) -> (f64, f64, f64) {
    let (mut lo, mut hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    if (hi - lo).abs() < 1e-12 {
        if hi.abs() < 1e-12 {
            hi = 1.0;
        } else if hi > 0.0 {
            lo = 0.0_f64.min(lo);
            hi = hi.max(lo + 1.0);
        } else {
            hi = 0.0;
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let raw = (hi - lo) / target.max(1) as f64;
    let mut mag = 1.0_f64;
    for _ in 0..400 {
        if mag * 10.0 <= raw {
            mag *= 10.0;
        } else if mag > raw {
            mag /= 10.0;
        } else {
            break;
        }
    }
    let norm = raw / mag;
    let step = mag
        * if norm <= 1.0 {
            1.0
        } else if norm <= 2.0 {
            2.0
        } else if norm <= 5.0 {
            5.0
        } else {
            10.0
        };
    (
        (lo / step + 1e-9).floor() * step,
        (hi / step - 1e-9).ceil() * step,
        step,
    )
}

/// One axis of the plot.
#[derive(Debug, Clone)]
enum Scale {
    /// No value on this axis.
    None,
    /// Categories in order of appearance.
    Cat(Vec<String>),
    /// A linear domain and its ticks.
    Num { lo: f64, hi: f64, step: f64 },
}

impl Scale {
    fn ticks(&self) -> Vec<f64> {
        match self {
            Self::Num { lo, hi, step } if *step > 0.0 => {
                let mut out = Vec::new();
                let mut i = 0.0_f64;
                while out.len() < 50 {
                    let t = lo + i * step;
                    if t > hi + step * 1e-6 {
                        break;
                    }
                    out.push(t);
                    i += 1.0;
                }
                out
            }
            _ => Vec::new(),
        }
    }
}

/// Positions on one axis of the plot rectangle (`from` = position of the domain's start).
#[derive(Debug, Clone, Copy)]
struct Span {
    from: f32,
    len: f32,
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
        underline: false,
        strikethrough: false,
    };
    let lh = {
        let l = fit_text(p.text, &label("0".to_owned()), None, None, p.scale);
        l.height.max(1.0)
    };
    // Legend at the bottom.
    let mut area = f;
    if !c.legend.is_empty() {
        let h = legend(p, c, f, lh, false);
        area.height = (area.height - h - 8.0).max(0.0);
        legend(
            p,
            c,
            Rect::new(f.x, area.max_y() + 8.0, f.width, h),
            lh,
            true,
        );
    }
    if c.marks.iter().all(|m| m.kind == MarkKind::Sector) {
        pie(p, c, area);
        return;
    }
    // Scales.
    let collect = |x: bool| {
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
    };
    let (x_cats, x_num) = collect(true);
    let (y_cats, y_num) = collect(false);
    // Bars are vertical unless their categories are on the y axis.
    let vertical_bars = !(!y_cats.is_empty() && x_cats.is_empty() && x_num);
    let ext = extents(&c.marks, vertical_bars);
    let num_values = |x: bool| {
        let mut vals = Vec::new();
        for (m, e) in c.marks.iter().zip(&ext) {
            let value_axis_is_x = m.kind == MarkKind::Bar && !vertical_bars && m.y_end.is_none();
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
    };
    let make = |cats: Vec<String>, any_num: bool, x: bool, len: f32| -> Scale {
        if !cats.is_empty() {
            return Scale::Cat(cats);
        }
        if !any_num {
            return Scale::None;
        }
        let target = if x {
            ((len / 60.0) as usize).clamp(2, 6)
        } else {
            ((len / 36.0) as usize).clamp(2, 5)
        };
        let fixed = if x { c.x_domain } else { c.y_domain };
        if let Some((lo, hi)) = fixed {
            let (_, _, step) = nice(lo, hi, target);
            return Scale::Num { lo, hi, step };
        }
        let vals = num_values(x);
        let zero = if x { c.x_zero } else { c.y_zero };
        let mut lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
        let mut hi = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if !lo.is_finite() || !hi.is_finite() {
            lo = 0.0;
            hi = 1.0;
        }
        if zero {
            lo = lo.min(0.0);
            hi = hi.max(0.0);
        }
        let (lo, hi, step) = nice(lo, hi, target);
        Scale::Num { lo, hi, step }
    };
    let ys = make(y_cats, y_num, false, area.height);
    // Axis label sizes.
    let y_labels: Vec<(f32, String)> = if c.y_axis {
        match &ys {
            Scale::Num { step, .. } => ys
                .ticks()
                .into_iter()
                .map(|t| (t as f32, number_text(t, *step)))
                .collect(),
            Scale::Cat(cats) => ticks_of(c.y_ticks.as_ref(), cats)
                .into_iter()
                .filter_map(|t| t.label.map(|l| (0.0, l)))
                .collect(),
            Scale::None => Vec::new(),
        }
    } else {
        Vec::new()
    };
    let mut y_width = 0.0_f32;
    for (_, t) in &y_labels {
        let l = fit_text(p.text, &label(t.clone()), None, None, p.scale);
        y_width = y_width.max(l.width);
    }
    let gap = 6.0;
    let y_space = if y_labels.is_empty() {
        0.0
    } else {
        y_width + gap
    };
    let plot_w = (area.width - y_space).max(0.0);
    let xs = make(x_cats, x_num, true, plot_w);
    let x_space = if c.x_axis && !matches!(xs, Scale::None) {
        lh + 4.0
    } else {
        0.0
    };
    let top = if matches!(ys, Scale::Num { .. }) && c.y_axis {
        lh / 2.0
    } else {
        0.0
    };
    let plot = Rect::new(
        if c.y_leading {
            area.x + y_space
        } else {
            area.x
        },
        area.y + top,
        plot_w,
        (area.height - top - x_space).max(0.0),
    );
    if plot.width <= 0.0 || plot.height <= 0.0 {
        return;
    }
    let hair = 0.5_f32;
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
    let place = |s: &Scale, sp: Span, v: &ChartValue| -> Option<f32> {
        match (s, v) {
            (Scale::Cat(cats), ChartValue::Cat(name)) => {
                let i = cats.iter().position(|c| c == name)?;
                let band = sp.len / cats.len() as f32;
                Some(sp.from + band * (i as f32 + 0.5))
            }
            (Scale::Num { lo, hi, .. }, ChartValue::Num(x)) if hi > lo => {
                Some(sp.from + (((x - lo) / (hi - lo)) as f32) * sp.len)
            }
            _ => None,
        }
    };
    let at = |s: &Scale, sp: Span, x: f64| -> f32 {
        match s {
            Scale::Num { lo, hi, .. } if hi > lo => {
                sp.from + (((x - lo) / (hi - lo)) as f32) * sp.len
            }
            _ => sp.from,
        }
    };
    let band = |s: &Scale, sp: Span| -> f32 {
        match s {
            Scale::Cat(cats) => sp.len.abs() / cats.len().max(1) as f32,
            _ => 0.0,
        }
    };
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
            plot.max_x() + gap
        };
        match &ys {
            Scale::Num { .. } => {
                for (t, text) in &y_labels {
                    let y = at(&ys, yspan, f64::from(*t));
                    fill_rect(
                        p,
                        Rect::new(plot.x, y - hair / 2.0, plot.width, hair),
                        c.grid,
                    );
                    let l = fit_text(p.text, &label(text.clone()), None, None, p.scale);
                    let dx = if c.y_leading { y_width - l.width } else { 0.0 };
                    p.text(
                        &label(text.clone()),
                        Rect::new(label_x + dx, y - l.height / 2.0, l.width + 1.0, l.height),
                    );
                }
            }
            Scale::Cat(cats) => {
                for t in ticks_of(c.y_ticks.as_ref(), cats) {
                    let Some(y) = place(&ys, yspan, &ChartValue::Cat(t.value)) else {
                        continue;
                    };
                    let Some(name) = t.label else { continue };
                    let l = fit_text(p.text, &label(name.clone()), None, None, p.scale);
                    let dx = if c.y_leading { y_width - l.width } else { 0.0 };
                    p.text(
                        &label(name.clone()),
                        Rect::new(label_x + dx, y - l.height / 2.0, l.width + 1.0, l.height),
                    );
                }
            }
            Scale::None => {}
        }
    }
    if c.x_axis {
        let label_y = plot.max_y() + 4.0;
        match &xs {
            Scale::Num { step, .. } => {
                for t in xs.ticks() {
                    let x = at(&xs, xspan, t);
                    fill_rect(
                        p,
                        Rect::new(x - hair / 2.0, plot.y, hair, plot.height),
                        c.grid,
                    );
                    let text = number_text(t, *step);
                    let l = fit_text(p.text, &label(text.clone()), None, None, p.scale);
                    if x + 2.0 + l.width <= plot.max_x() + 0.5 {
                        p.text(
                            &label(text),
                            Rect::new(x + 2.0, label_y, l.width + 1.0, l.height),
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
                for (i, t) in ticks.into_iter().enumerate() {
                    let Some(x) = place(&xs, xspan, &ChartValue::Cat(t.value)) else {
                        continue;
                    };
                    if t.grid {
                        fill_rect(
                            p,
                            Rect::new(x - hair / 2.0, plot.y, hair, plot.height),
                            c.grid,
                        );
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
    // Groups of `position(by:)`, in order of appearance.
    let mut groups: Vec<String> = Vec::new();
    for m in &c.marks {
        if let Some(g) = &m.group
            && !groups.contains(g)
        {
            groups.push(g.clone());
        }
    }
    let size_in = |s: MarkSize, b: f32, auto: f32| -> f32 {
        match s {
            MarkSize::Auto => auto,
            MarkSize::Fixed(v) => v,
            MarkSize::Ratio(r) => b * r,
            MarkSize::Inset(i) => (b - 2.0 * i).max(0.0),
        }
    };
    // Distance between distinct numeric positions (bars on a numeric axis).
    let num_band = |s: &Scale, sp: Span, x: bool| -> f32 {
        let mut ps: Vec<f32> = c
            .marks
            .iter()
            .filter_map(|m| if x { m.x.as_ref() } else { m.y.as_ref() })
            .filter_map(|v| place(s, sp, v))
            .collect();
        ps.sort_by(f32::total_cmp);
        ps.dedup_by(|a, b| (*a - *b).abs() < 0.01);
        let min_gap = ps
            .windows(2)
            .filter_map(|w| Some((w.get(1)? - w.first()?).abs()))
            .fold(f32::INFINITY, f32::min);
        if min_gap.is_finite() {
            min_gap
        } else {
            sp.len.abs() / 8.0
        }
    };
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
            MarkKind::Bar => {
                let Some((a, b)) = ext.get(i).copied().flatten() else {
                    continue;
                };
                let horizontal = !vertical_bars && m.y_end.is_none();
                // Category axis and value axis.
                let (cs, csp, cv, vs, vsp, dim) = if horizontal {
                    (&ys, yspan, m.y.as_ref(), &xs, xspan, m.height)
                } else {
                    (&xs, xspan, m.x.as_ref(), &ys, yspan, m.width)
                };
                let Some(center) = cv.and_then(|v| place(cs, csp, v)) else {
                    continue;
                };
                let b_len = match cs {
                    Scale::Cat(_) => band(cs, csp),
                    _ => num_band(cs, csp, !horizontal),
                };
                let mut thick = size_in(dim, b_len, b_len * BAR_RATIO);
                let mut center = center;
                if let Some(g) = &m.group {
                    let n = groups.len().max(1) as f32;
                    let gi = groups.iter().position(|x| x == g).unwrap_or(0) as f32;
                    thick /= n;
                    center += (gi - (n - 1.0) / 2.0) * thick;
                }
                let (p0, p1) = (at(vs, vsp, a), at(vs, vsp, b));
                let r = if horizontal {
                    Rect::new(p0.min(p1), center - thick / 2.0, (p1 - p0).abs(), thick)
                } else {
                    Rect::new(center - thick / 2.0, p0.min(p1), thick, (p1 - p0).abs())
                };
                if r.width > 0.0 && r.height > 0.0 {
                    p.items.push(Item::Fill {
                        shape: rounded(r, m.corner),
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
                    let Some(x) = o.x.as_ref().and_then(|v| place(&xs, xspan, v)) else {
                        continue;
                    };
                    if o.kind == MarkKind::Area {
                        let Some((a, b)) = ext.get(j).copied().flatten() else {
                            continue;
                        };
                        top.push(Point::new(x, at(&ys, yspan, b)));
                        bottom.push(Point::new(x, at(&ys, yspan, a)));
                    } else if let Some(y) = o.y.as_ref().and_then(|v| place(&ys, yspan, v)) {
                        top.push(Point::new(x, y));
                    }
                }
                let Some(&first) = top.first() else {
                    continue;
                };
                let mut els = vec![PathEl::MoveTo(first)];
                els.extend(top.iter().skip(1).map(|&q| PathEl::LineTo(q)));
                if m.kind == MarkKind::Area {
                    els.extend(bottom.iter().rev().map(|&q| PathEl::LineTo(q)));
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
                        }
                    }
                }
            }
            MarkKind::Point => {
                let (Some(x), Some(y)) = (
                    m.x.as_ref()
                        .and_then(|v| place(&xs, xspan, v))
                        .or_else(|| m.x.is_none().then_some(plot.x + plot.width / 2.0)),
                    m.y.as_ref()
                        .and_then(|v| place(&ys, yspan, v))
                        .or_else(|| m.y.is_none().then_some(plot.y + plot.height / 2.0)),
                ) else {
                    continue;
                };
                let d = m.symbol.unwrap_or(POINT_SIZE);
                dot(p, Point::new(x, y), d, paint(plot));
            }
            MarkKind::Rule => {
                let w = m.line_width.max(0.0);
                let px = m.x.as_ref().and_then(|v| place(&xs, xspan, v));
                let px2 = m.x_end.as_ref().and_then(|v| place(&xs, xspan, v));
                let py = m.y.as_ref().and_then(|v| place(&ys, yspan, v));
                let py2 = m.y_end.as_ref().and_then(|v| place(&ys, yspan, v));
                let r = match (px, px2, py, py2) {
                    // Horizontal: `y`, optionally from `xStart` to `xEnd`.
                    (a, b, Some(y), None) => {
                        let (x0, x1) = match (a, b) {
                            (Some(a), Some(b)) => (a.min(b), a.max(b)),
                            _ => (plot.x, plot.max_x()),
                        };
                        Rect::new(x0, y - w / 2.0, x1 - x0, w)
                    }
                    // Vertical: `x`, optionally from `yStart` to `yEnd`.
                    (Some(x), None, a, b) => {
                        let (y0, y1) = match (a, b) {
                            (Some(a), Some(b)) => (a.min(b), a.max(b)),
                            _ => (plot.y, plot.max_y()),
                        };
                        Rect::new(x - w / 2.0, y0, w, y1 - y0)
                    }
                    _ => continue,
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
            MarkKind::Rectangle => {
                let span_of = |s: &Scale,
                               sp: Span,
                               v: Option<&ChartValue>,
                               e: Option<&ChartValue>,
                               dim: MarkSize|
                 -> Option<(f32, f32)> {
                    let a = place(s, sp, v?)?;
                    if let Some(b) = e.and_then(|e| place(s, sp, e)) {
                        return Some((a.min(b), (a - b).abs()));
                    }
                    let b_len = band(s, sp);
                    let auto = if b_len > 0.0 { b_len } else { 20.0 };
                    let t = size_in(dim, b_len, auto);
                    Some((a - t / 2.0, t))
                };
                let (Some((x, w)), Some((y, h))) = (
                    span_of(&xs, xspan, m.x.as_ref(), m.x_end.as_ref(), m.width),
                    span_of(&ys, yspan, m.y.as_ref(), m.y_end.as_ref(), m.height),
                ) else {
                    continue;
                };
                let r = Rect::new(x, y, w, h);
                p.items.push(Item::Fill {
                    shape: rounded(r, m.corner),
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

/// The legend (dots and series names, wrapped in rows); returns its height, and draws it
/// into `f` when `draw`.
fn legend(p: &mut Painter<'_>, c: &ChartDraw, f: Rect, lh: f32, draw: bool) -> f32 {
    let d = 7.0;
    let (mut x, mut y) = (f.x, f.y);
    let mut rows = 1.0_f32;
    for (name, fill) in &c.legend {
        let t = TextDraw {
            text: name.clone(),
            font: c.label_font,
            fill: Fill::Color(c.label),
            align: TextAlign::Leading,
            line_limit: Some(1),
            underline: false,
            strikethrough: false,
        };
        let l = fit_text(p.text, &t, None, None, p.scale);
        let w = d + 4.0 + l.width;
        if x > f.x && x + w > f.x + f.width {
            x = f.x;
            y += lh + 4.0;
            rows += 1.0;
        }
        if draw {
            dot(
                p,
                Point::new(x + d / 2.0, y + lh / 2.0),
                d,
                paint_of(fill, Rect::new(x, y, d, d)),
            );
            p.text(&t, Rect::new(x + d + 4.0, y, l.width + 1.0, lh));
        }
        x += w + 12.0;
    }
    rows * lh + (rows - 1.0) * 4.0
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
    fn nice_domains_use_round_steps() {
        assert_eq!(nice(0.0, 2380.0, 5), (0.0, 2500.0, 500.0));
        assert_eq!(nice(0.0, 1.0, 5), (0.0, 1.0, 0.2));
        assert_eq!(nice(-3.0, 7.0, 5), (-4.0, 8.0, 2.0));
        assert_eq!(nice(0.0, 0.0, 5), (0.0, 1.0, 0.2));
        assert_eq!(nice(5.0, 5.0, 4), (0.0, 6.0, 2.0));
    }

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
