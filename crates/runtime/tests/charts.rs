//! Stage 12b Swift Charts tests: marks resolved from `Chart` content (data-driven and
//! `ForEach`), series colors and legends, chart modifiers, skipped content.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::float_cmp)]

use std::path::{Path, PathBuf};

use swiftpeek_index::ProjectIndex;
use swiftpeek_runtime::Scheme;
use swiftpeek_runtime::{
    Assets, ChartDraw, ChartValue, Draw, Fill, MarkKind, MarkSize, RenderOptions, Rendered,
    Session, system_color,
};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Renders preview 0 of an in-memory file.
fn render(source: &str) -> Rendered {
    let source = source.to_owned();
    swiftpeek_interp::on_large_stack(move || {
        let mut index = ProjectIndex::new(repo().join("target/inline"));
        index.set_file("Inline.swift", &source);
        let mut s = Session::open(
            &index,
            "Inline.swift",
            0,
            RenderOptions::default(),
            Assets::empty(),
        )
        .unwrap();
        s.render()
    })
    .unwrap()
}

fn charts(r: &Rendered) -> Vec<&ChartDraw> {
    r.tree
        .nodes
        .iter()
        .filter_map(|n| match &n.draw {
            Draw::Chart(c) => Some(&**c),
            _ => None,
        })
        .collect()
}

fn color(name: &str) -> Fill {
    Fill::Color(system_color(name, Scheme::Light).unwrap())
}

const HEADER: &str = "import SwiftUI\nimport Charts\n";

#[test]
fn data_driven_bars_resolve_values_styles_and_dimensions() {
    let r = render(&format!(
        "{HEADER}{}",
        r#"
struct Sale { let day: String; let amount: Double }
let sales = [Sale(day: "Mon", amount: 3), Sale(day: "Tue", amount: 7.5)]
#Preview {
    Chart(sales, id: \.day) { s in
        BarMark(x: .value("Day", s.day), y: .value("Amount", s.amount), width: .ratio(0.5))
            .foregroundStyle(s.amount > 5 ? Color.green : Color.blue)
            .cornerRadius(4)
    }
    .frame(height: 200)
}
"#
    ));
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    let c = charts(&r);
    assert_eq!(c.len(), 1);
    let m = &c[0].marks;
    assert_eq!(m.len(), 2);
    assert_eq!(m[0].kind, MarkKind::Bar);
    assert_eq!(m[0].x, Some(ChartValue::Cat("Mon".to_owned())));
    assert_eq!(m[1].y, Some(ChartValue::Num(7.5)));
    assert_eq!(m[0].fill, color("blue"));
    assert_eq!(m[1].fill, color("green"));
    assert_eq!(m[0].corner, Some(4.0));
    assert_eq!(m[0].width, MarkSize::Ratio(0.5));
    assert!(m[0].stacked);
    assert!(c[0].legend.is_empty());
    let frame = r
        .tree
        .nodes
        .iter()
        .position(|n| matches!(n.draw, Draw::Chart(_)))
        .map(|i| r.frames[i])
        .unwrap();
    assert_eq!(frame.height, 200.0);
}

#[test]
fn series_get_palette_or_scale_colors_and_a_legend() {
    let r = render(&format!(
        "{HEADER}{}",
        r#"
struct P { let x: Int; let y: Int; let s: String }
let pts = [P(x: 1, y: 2, s: "A"), P(x: 2, y: 3, s: "B"), P(x: 3, y: 1, s: "A")]
#Preview {
    VStack {
        Chart {
            ForEach(pts, id: \.x) { p in
                LineMark(x: .value("X", p.x), y: .value("Y", p.y))
                    .foregroundStyle(by: .value("Series", p.s))
                    .symbol(.circle)
            }
        }
        Chart(pts, id: \.x) { p in
            PointMark(x: .value("X", p.x), y: .value("Y", p.y))
                .foregroundStyle(by: .value("Series", p.s))
        }
        .chartForegroundStyleScale(["A": Color.orange, "B": Color.pink])
        .chartLegend(.hidden)
    }
}
"#
    ));
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    let c = charts(&r);
    assert_eq!(c.len(), 2);
    let lines = &c[0].marks;
    assert_eq!(lines[0].series.as_deref(), Some("A"));
    assert_eq!(lines[0].fill, color("blue"));
    assert_eq!(lines[1].fill, color("green"));
    assert_eq!(lines[2].fill, color("blue"));
    assert!(lines[0].symbol.is_some());
    let legend: Vec<&str> = c[0].legend.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(legend, ["A", "B"]);
    let points = &c[1].marks;
    assert_eq!(points[0].fill, color("orange"));
    assert_eq!(points[1].fill, color("pink"));
    assert!(c[1].legend.is_empty());
}

#[test]
fn chart_modifiers_set_axes_and_domains() {
    let r = render(&format!(
        "{HEADER}{}",
        r#"
#Preview {
    VStack {
        Chart {
            RuleMark(y: .value("Goal", 10))
            AreaMark(x: .value("X", 1), y: .value("Y", 4))
        }
        .chartXAxis(.hidden)
        .chartYScale(domain: 0...50)
        .chartYAxis {
            AxisMarks(position: .leading)
        }
        Chart {
            PointMark(x: .value("X", 10), y: .value("Y", 4))
        }
        .chartXScale(domain: .automatic(includesZero: false))
        .chartYAxis(.hidden)
    }
}
"#
    ));
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    let c = charts(&r);
    assert!(!c[0].x_axis && c[0].y_axis && c[0].y_leading);
    assert_eq!(c[0].y_domain, Some((0.0, 50.0)));
    assert_eq!(c[0].marks[0].kind, MarkKind::Rule);
    assert_eq!(c[0].marks[0].line_width, 1.0);
    assert!(c[1].x_axis && !c[1].y_axis);
    assert!(!c[1].x_zero && c[1].y_zero);
}

#[test]
fn sectors_and_unknown_content() {
    let r = render(&format!(
        "{HEADER}{}",
        r#"
#Preview {
    Chart {
        SectorMark(angle: .value("A", 3), innerRadius: .ratio(0.6), angularInset: 1.5)
        SectorMark(angle: .value("A", 1))
            .foregroundStyle(by: .value("Kind", "B"))
        Text("not a mark")
    }
}
"#
    ));
    let codes: Vec<&str> = r.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["view.unsupported-chart-content"]);
    let c = charts(&r);
    let m = &c[0].marks;
    assert_eq!(m.len(), 2);
    assert_eq!(m[0].angle, 3.0);
    assert_eq!(m[0].inner, MarkSize::Ratio(0.6));
    assert_eq!(m[0].inset, 1.5);
    assert_eq!(c[0].legend.len(), 1);
}

#[test]
fn charts_render_deterministically() {
    let source = std::fs::read_to_string(
        repo().join("fixtures/corpus/32_sales_charts/SalesChartsView.swift"),
    )
    .unwrap();
    let a = render(&source);
    let b = render(&source);
    assert!(a.diagnostics.is_empty(), "{:#?}", a.diagnostics);
    assert_eq!(a.frame, b.frame);
    assert_eq!(charts(&a).len(), 4);
}
