//! The drift report: per device, the device geometry and text metrics next to SwiftPeek's,
//! counts per verdict, and a table of every view that is not exact.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use serde_json::{Value, json};
use swiftpeek_devices::DeviceProfile;
use swiftpeek_layout::Rect;
use swiftpeek_runtime::num;
use swiftpeek_text::{DynamicTypeSize, SF_LINE_HEIGHT, TextStyle, style_spec, style_spec_at};

use crate::compare::{Accepted, Entry, Tolerance, Verdict, compare};
use crate::ours::measure;
use crate::reference::{FontMetrics, Landscape, Reference};

/// One compared preview.
#[derive(Debug, Clone, PartialEq)]
pub struct FixtureResult {
    /// Fixture path under `fixtures/`.
    pub file: String,
    /// Preview index.
    pub preview: usize,
    /// The simulator's status (`ok`, or why it did not measure the preview).
    pub status: String,
    /// Why SwiftPeek could not render it.
    pub error: Option<String>,
    /// The compared views.
    pub entries: Vec<Entry>,
}

/// The comparison for one simulated device.
#[derive(Debug, Clone)]
pub struct DeviceReport {
    /// What the simulator recorded.
    pub reference: Reference,
    /// SwiftPeek's profile of that device (`None`: unknown id).
    pub device: Option<&'static DeviceProfile>,
    /// Tolerance used.
    pub tolerance: Tolerance,
    /// Per preview.
    pub fixtures: Vec<FixtureResult>,
}

impl DeviceReport {
    /// Renders every preview of `reference` with SwiftPeek (fixtures under `fixtures`) and
    /// compares the frames.
    #[must_use]
    pub fn build(reference: Reference, fixtures: &Path, tolerance: Tolerance) -> Self {
        let device = swiftpeek_devices::by_id(&reference.device);
        let results = reference
            .fixtures
            .iter()
            .map(|f| {
                let mut result = FixtureResult {
                    file: f.file.clone(),
                    preview: f.preview,
                    status: f.status.clone(),
                    error: None,
                    entries: Vec::new(),
                };
                let Some(device) = device else {
                    result.error = Some(format!("unknown device {:?}", reference.device));
                    return result;
                };
                if f.status != "ok" {
                    return result;
                }
                match measure(fixtures, &f.file, f.preview, device) {
                    Ok(ours) => result.entries = compare(&f.frames, &ours, &tolerance),
                    Err(e) => result.error = Some(e),
                }
                result
            })
            .collect();
        Self {
            reference,
            device,
            tolerance,
            fixtures: results,
        }
    }

    /// Marks the drifts and missing views listed in `accepted` as [`Verdict::Accepted`].
    #[must_use]
    pub fn accept(mut self, accepted: &Accepted) -> Self {
        let device = self.reference.device.clone();
        for f in &mut self.fixtures {
            for e in &mut f.entries {
                if !matches!(
                    e.verdict,
                    Verdict::Drift | Verdict::MissingOurs | Verdict::MissingReference
                ) {
                    continue;
                }
                if let Some(reason) = accepted.reason(&device, &f.file, &e.id) {
                    e.verdict = Verdict::Accepted;
                    e.reason = Some(reason.to_owned());
                }
            }
        }
        self
    }

    /// Number of views per verdict.
    #[must_use]
    pub fn counts(&self) -> BTreeMap<Verdict, usize> {
        let mut c: BTreeMap<Verdict, usize> = Verdict::ALL.iter().map(|v| (*v, 0)).collect();
        for e in self.fixtures.iter().flat_map(|f| &f.entries) {
            *c.entry(e.verdict).or_default() += 1;
        }
        c
    }

    /// Number of views outside the tolerance or missing on one side.
    #[must_use]
    pub fn problems(&self) -> usize {
        let c = self.counts();
        [
            Verdict::Drift,
            Verdict::MissingOurs,
            Verdict::MissingReference,
        ]
        .iter()
        .map(|v| c.get(v).copied().unwrap_or(0))
        .sum()
    }
}

/// The Markdown report of several devices.
#[must_use]
pub fn markdown(reports: &[DeviceReport]) -> String {
    let mut s = String::from("# Differential conformance report\n\n");
    let tol = reports.first().map(|r| r.tolerance).unwrap_or_default();
    let _ = writeln!(
        s,
        "Frames of the views that have an `accessibilityIdentifier` in `fixtures/layout` and \
         `fixtures/hig`, laid out by SwiftPeek and by SwiftUI in the iOS Simulator \
         (`conformance/harness`). Δ = SwiftPeek − simulator. Tolerance: {} pt; views that draw \
         text or symbols: x and width within max({} pt, {} %), y and height {} pt.\n",
        num(tol.strict),
        num(tol.text_abs),
        num(tol.text_rel * 100.0),
        num(tol.strict),
    );
    s.push_str("| device | system | previews | views |");
    for v in Verdict::ALL {
        let _ = write!(s, " {} |", v.as_str());
    }
    s.push_str("\n|---|---|---|---|");
    for _ in Verdict::ALL {
        s.push_str("---|");
    }
    s.push('\n');
    for r in reports {
        let c = r.counts();
        let _ = write!(
            s,
            "| `{}` | {} | {} | {} |",
            r.reference.device,
            r.reference.system,
            r.fixtures.len(),
            c.values().sum::<usize>()
        );
        for v in Verdict::ALL {
            let _ = write!(s, " {} |", c.get(&v).copied().unwrap_or(0));
        }
        s.push('\n');
    }
    for r in reports {
        device_section(&mut s, r);
    }
    s
}

fn device_section(s: &mut String, r: &DeviceReport) {
    let name = r.device.map_or(r.reference.device.as_str(), |d| d.name);
    let _ = writeln!(s, "\n## {name} (`{}`)\n", r.reference.device);
    s.push_str("### Device\n\n| property | SwiftPeek | simulator |\n|---|---|---|\n");
    let d = r.device;
    let screen = r.reference.screen;
    let _ = writeln!(
        s,
        "| screen | {} | {} |",
        d.map_or_else(dash, |d| format!(
            "{}×{} @{}x",
            num(d.screen.width),
            num(d.screen.height),
            d.scale
        )),
        screen.map_or_else(dash, |sc| format!(
            "{}×{} @{}x",
            num(sc.width),
            num(sc.height),
            num(sc.scale)
        )),
    );
    let _ = writeln!(
        s,
        "| safe area (top, left, bottom, right) | {} | {} |",
        d.map_or_else(dash, |d| {
            let i = d.safe_area_portrait;
            insets([i.top, i.left, i.bottom, i.right])
        }),
        r.reference.safe_area.map_or_else(dash, insets),
    );
    let _ = writeln!(
        s,
        "| status bar height | {} | {} |",
        d.map_or_else(dash, |d| num(d.status_bar_height)),
        r.reference.status_bar.map_or_else(dash, |b| num(b.height)),
    );
    let _ = writeln!(
        s,
        "| display corner radius | {} | {} |",
        d.map_or_else(dash, |d| format!(
            "{} ({:?})",
            num(d.display_corner_radius),
            d.display_corner_radius_confidence
        )),
        screen
            .and_then(|sc| sc.corner_radius)
            .map_or_else(dash, num),
    );
    for (bar, f) in &r.reference.chrome {
        let _ = writeln!(s, "| {bar} | — | {} |", rect(*f));
    }
    if let Some(l) = &r.reference.landscape {
        landscape_section(s, d, l);
    }
    if !r.reference.fonts.is_empty() {
        s.push_str(
            "\n### Text styles\n\n| style | size | SwiftPeek line height | simulator line \
             height | SwiftPeek line pitch | ascender | descender | leading |\n\
             |---|---|---|---|---|---|---|---|\n",
        );
        for f in r.reference.fonts.iter().filter(|f| f.category == "large") {
            let ours = TextStyle::from_name(&f.style).map(style_spec);
            let size = match ours {
                Some(spec) if (spec.size - f.point_size).abs() > 0.01 => {
                    format!("{} (simulator {})", num(spec.size), num(f.point_size))
                }
                _ => num(f.point_size),
            };
            let _ = writeln!(
                s,
                "| {} | {size} | {} | {} | {} | {} | {} | {} |",
                f.style,
                ours.map_or_else(dash, |spec| num(round2_f32(spec.size * SF_LINE_HEIGHT))),
                num(f.line_height),
                ours.and_then(|spec| spec.line_height)
                    .map_or_else(dash, num),
                num(f.ascender),
                num(f.descender),
                num(f.leading),
            );
        }
    }
    if r.reference.fonts.iter().any(|f| f.category != "large") {
        dynamic_type_section(s, &r.reference.fonts);
    }
    s.push_str("\n### Views\n");
    let mut exact = 0usize;
    for f in &r.fixtures {
        let shown: Vec<&Entry> = f
            .entries
            .iter()
            .filter(|e| e.verdict != Verdict::Exact)
            .collect();
        let problem = f.status != "ok" || f.error.is_some();
        if shown.is_empty() && !problem {
            exact += 1;
            continue;
        }
        let _ = writeln!(s, "\n#### {} #{}\n", f.file, f.preview);
        if f.status != "ok" {
            let _ = writeln!(s, "Not measured by the simulator: {}\n", f.status);
        }
        if let Some(e) = &f.error {
            let _ = writeln!(s, "Not rendered by SwiftPeek: {e}\n");
        }
        if shown.is_empty() {
            continue;
        }
        s.push_str("| id | verdict | SwiftPeek | simulator | Δx | Δy | Δw | Δh |\n");
        s.push_str("|---|---|---|---|---|---|---|---|\n");
        for e in shown {
            let delta = e
                .delta()
                .map_or_else(|| "| | | |".to_owned(), |d| d.map(num).join(" | "));
            let mut verdict = e.verdict.as_str().to_owned();
            if e.text && e.verdict != Verdict::Text {
                verdict.push_str(" · text");
            }
            if e.ax_differs {
                verdict.push_str(" · ax≠probe");
            }
            let _ = writeln!(
                s,
                "| `{}` | {verdict} | {} | {} | {delta} |",
                e.id,
                e.ours.map_or_else(dash, rect),
                e.reference.map_or_else(dash, rect),
            );
        }
        // The reasons of the accepted drifts, once per reason.
        let mut reasons: Vec<(&str, Vec<&str>)> = Vec::new();
        for e in &f.entries {
            if let Some(reason) = e.reason.as_deref() {
                match reasons.iter_mut().find(|(r, _)| *r == reason) {
                    Some((_, ids)) => ids.push(&e.id),
                    None => reasons.push((reason, vec![&e.id])),
                }
            }
        }
        if !reasons.is_empty() {
            s.push('\n');
        }
        for (reason, ids) in reasons {
            let ids: Vec<String> = ids.iter().map(|i| format!("`{i}`")).collect();
            let _ = writeln!(s, "- Accepted ({}): {reason}", ids.join(", "));
        }
    }
    let _ = writeln!(
        s,
        "\n{exact} of {} previews have every view within the strict tolerance.",
        r.fixtures.len()
    );
}

/// The device in landscape next to SwiftPeek's landscape profile.
fn landscape_section(s: &mut String, d: Option<&'static DeviceProfile>, l: &Landscape) {
    let d = d.map(|d| d.oriented(swiftpeek_devices::Orientation::Landscape));
    s.push_str("\n### Landscape\n\n| property | SwiftPeek | simulator |\n|---|---|---|\n");
    let _ = writeln!(
        s,
        "| screen | {} | {} |",
        d.map_or_else(dash, |d| format!(
            "{}×{}",
            num(d.screen.width),
            num(d.screen.height)
        )),
        l.screen
            .map_or_else(dash, |sc| format!("{}×{}", num(sc.width), num(sc.height))),
    );
    let _ = writeln!(
        s,
        "| safe area (top, left, bottom, right) | {} | {} |",
        d.map_or_else(dash, |d| {
            let i = d.safe_area();
            insets([i.top, i.left, i.bottom, i.right])
        }),
        l.safe_area.map_or_else(dash, insets),
    );
    let _ = writeln!(
        s,
        "| status bar height | {} | {} |",
        d.map_or_else(dash, |d| num(d.status_bar_height)),
        l.status_bar.map_or_else(dash, |b| num(b.height)),
    );
    for (bar, f) in &l.chrome {
        let _ = writeln!(s, "| {bar} | — | {} |", rect(*f));
    }
}

/// Text style point sizes and line heights at every size category against SwiftPeek's
/// Dynamic Type table.
fn dynamic_type_section(s: &mut String, fonts: &[FontMetrics]) {
    s.push_str(
        "\n### Dynamic Type\n\n| size | point sizes as SwiftPeek | differences (SwiftPeek / \
         simulator) |\n|---|---|---|\n",
    );
    for size in DynamicTypeSize::ALL {
        let rows: Vec<&FontMetrics> = fonts
            .iter()
            .filter(|f| f.category == size.as_str())
            .collect();
        if rows.is_empty() {
            continue;
        }
        let mut same = 0usize;
        let mut diffs = Vec::new();
        for f in &rows {
            let Some(style) = TextStyle::from_name(&f.style) else {
                continue;
            };
            let ours = style_spec_at(style, size).size;
            if (ours - f.point_size).abs() <= 0.01 {
                same += 1;
            } else {
                diffs.push(format!("{} {} / {}", f.style, num(ours), num(f.point_size)));
            }
        }
        let _ = writeln!(
            s,
            "| {} | {same}/{} | {} |",
            size.as_str(),
            rows.len(),
            if diffs.is_empty() {
                "—".to_owned()
            } else {
                diffs.join(", ")
            }
        );
    }
}

/// The JSON report of several devices (every view, exact ones included).
#[must_use]
pub fn json(reports: &[DeviceReport]) -> String {
    let devices: Vec<Value> = reports
        .iter()
        .map(|r| {
            let counts: serde_json::Map<String, Value> = r
                .counts()
                .into_iter()
                .map(|(v, n)| (v.as_str().to_owned(), json!(n)))
                .collect();
            let fixtures: Vec<Value> = r
                .fixtures
                .iter()
                .map(|f| {
                    let entries: Vec<Value> = f
                        .entries
                        .iter()
                        .map(|e| {
                            json!({
                                "id": e.id,
                                "verdict": e.verdict.as_str(),
                                "text": e.text,
                                "axDiffers": e.ax_differs,
                                "swiftpeek": e.ours.map(rect_json),
                                "simulator": e.reference.map(rect_json),
                                "delta": e.delta().map(|d| d.map(round2).to_vec()),
                                "reason": e.reason,
                            })
                        })
                        .collect();
                    json!({
                        "file": f.file,
                        "preview": f.preview,
                        "status": f.status,
                        "error": f.error,
                        "entries": entries,
                    })
                })
                .collect();
            json!({
                "device": r.reference.device,
                "system": r.reference.system,
                "counts": counts,
                "fixtures": fixtures,
            })
        })
        .collect();
    let v = json!({
        "format": "swiftpeek-conformance-report/1",
        "devices": devices,
    });
    serde_json::to_string_pretty(&v).unwrap_or_default() + "\n"
}

fn dash() -> String {
    "—".to_owned()
}

fn insets(i: [f32; 4]) -> String {
    i.map(num).join(", ")
}

fn rect(r: Rect) -> String {
    format!(
        "{} {} {}×{}",
        num(r.x),
        num(r.y),
        num(r.width),
        num(r.height)
    )
}

fn round2_f32(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

fn round2(v: f32) -> f64 {
    (f64::from(v) * 100.0).round() / 100.0
}

fn rect_json(r: Rect) -> Vec<f64> {
    vec![round2(r.x), round2(r.y), round2(r.width), round2(r.height)]
}
