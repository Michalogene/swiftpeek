//! Conformance tests: harness generation over the real fixtures, identifiers found by
//! SwiftPeek, reference parsing, verdicts, the report on a synthetic reference, and the
//! reports of the references recorded in `fixtures/conformance/` (drift tracking).

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use std::path::{Path, PathBuf};

use swiftpeek_layout::Rect;

use crate::compare::{Accepted, Tolerance, Verdict, compare, judge};
use crate::generate::{FixtureSource, IDENTIFIER, PROBE, generate, literal_identifiers};
use crate::ours::{OurFrame, measure};
use crate::reference::{FORMAT, RefFrame, parse};
use crate::report::{DeviceReport, json, markdown};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn on_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    swiftpeek_interp::on_large_stack(f).unwrap()
}

/// Every `.swift` file of the compared sets, as `set/File.swift`.
fn fixture_sources() -> Vec<FixtureSource> {
    let mut out = Vec::new();
    for set in crate::FIXTURE_SETS {
        for e in std::fs::read_dir(fixtures().join(set)).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "swift") {
                out.push(FixtureSource {
                    rel: format!("{set}/{}", p.file_name().unwrap().to_string_lossy()),
                    source: std::fs::read_to_string(&p).unwrap(),
                });
            }
        }
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    out
}

#[test]
fn crate_name_is_prefixed() {
    assert!(crate::CRATE_NAME.starts_with("swiftpeek-"));
}

#[test]
fn generation_moves_previews_renames_clashes_and_probes_identifiers() {
    let a = FixtureSource {
        rel: "layout/A.swift".to_owned(),
        source: "import SwiftUI\n\nstruct Card: View {\n    var body: some View {\n        \
                 Text(\"A\").accessibilityIdentifier(\"a\")\n    }\n}\n\n#Preview {\n    \
                 Card()\n}\n"
            .to_owned(),
    };
    let b = FixtureSource {
        rel: "hig/B.swift".to_owned(),
        source: "import SwiftUI\n\nprivate struct Card: View {\n    var body: some View { \
                 Text(\"Card\") }\n}\n\n#Preview(\"Named\") {\n    Card()\n        \
                 .accessibilityIdentifier(\"card-\\(1)\")\n}\n\n#Preview {\n    \
                 Card()\n}\n"
            .to_owned(),
    };
    // Input order does not matter.
    let g = on_stack(move || generate(&[a, b]));
    let mut all = String::new();
    // The symbol list does not depend on the fixtures (checked by the next test).
    for f in g
        .files
        .iter()
        .filter(|f| f.name != crate::generate::SYMBOLS_FILE)
    {
        all.push_str(&format!("=== {}\n{}", f.name, f.contents));
    }
    all.push_str(&format!("=== renamed\n{}\n", g.renamed.join("\n")));
    insta::assert_snapshot!("generated_small", all);
}

#[test]
fn the_harness_is_generated_for_every_fixture_preview() {
    let sources = fixture_sources();
    let previews: usize = sources
        .iter()
        .map(|s| s.source.matches("#Preview").count())
        .sum();
    let g = on_stack(move || generate(&sources));
    assert_eq!(g.entries.len(), previews);
    assert!(g.skipped.is_empty(), "{:?}", g.skipped);
    for f in &g.files {
        assert!(!f.contents.contains(IDENTIFIER), "{}", f.name);
        assert!(!f.contents.contains("#Preview {"), "{}", f.name);
    }
    let probes: usize = g
        .files
        .iter()
        .map(|f| f.contents.matches(PROBE).count())
        .sum();
    let ids: usize = fixture_sources()
        .iter()
        .map(|s| s.source.matches(IDENTIFIER).count())
        .sum();
    assert_eq!(probes, ids);
    let symbols = g
        .files
        .iter()
        .find(|f| f.name == crate::generate::SYMBOLS_FILE)
        .unwrap();
    assert_eq!(
        symbols.contents.matches("\",\n").count(),
        swiftpeek_symbols::count(),
        "one line per mapped symbol"
    );
    let list = g.files.last().unwrap();
    let mut summary = list.contents.clone();
    summary.push_str("\n// renamed\n");
    for r in &g.renamed {
        summary.push_str(&format!("// {r}\n"));
    }
    insta::assert_snapshot!("generated_list", summary);
}

/// Each literal identifier of a fixture names a view SwiftPeek lays out in one of its
/// previews, on both devices: an identifier that SwiftPeek drops could never be compared.
#[test]
fn every_fixture_identifier_is_found_by_swiftpeek() {
    let mut missing = Vec::new();
    for src in fixture_sources() {
        let ids = literal_identifiers(&src.source);
        if ids.is_empty() {
            continue;
        }
        for &(device, _, _) in crate::DEVICES {
            let d = swiftpeek_devices::by_id(device).unwrap();
            let mut ours = Vec::new();
            for preview in 0..16 {
                match measure(&fixtures(), &src.rel, preview, d) {
                    Ok(frames) => ours.extend(frames),
                    Err(_) => break,
                }
            }
            assert!(!ours.is_empty(), "{}: no preview measured", src.rel);
            for id in &ids {
                if !ours.iter().any(|o| &o.id == id) {
                    missing.push(format!("{} {device}: {id}", src.rel));
                }
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

#[test]
fn reference_files_are_parsed() {
    let text = format!(
        r#"{{ "format": "{FORMAT}", "device": "iphone-16-pro",
            "system": {{ "name": "iOS", "version": "18.4", "model": "iPhone 16 Pro", "xcode": "16.4" }},
            "screen": {{ "width": 402, "height": 874, "scale": 3, "cornerRadius": null }},
            "safeArea": {{ "top": 62, "left": 0, "bottom": 34, "right": 0 }},
            "statusBar": [0, 0, 402, 54],
            "chrome": {{ "tabBar": [0, 791, 402, 83] }},
            "fonts": [{{ "style": "body", "pointSize": 17, "lineHeight": 20.29,
                         "ascender": 16.2, "descender": -4.1, "leading": 0 }}],
            "symbols": {{ "pointSize": 100,
                "entries": [["star", 114.0, 109.5, 1, 2, 3, 4, 9.5, 114.0, 109.5],
                            ["nope", null, null, null, null, null, null, null, null, null]],
                "variants": [["star", "bold", "large", 150, 140, 0, 0, 0, 0, 12, 150, 140]] }},
            "fixtures": [{{ "file": "layout/L01_VStackAlignment.swift", "preview": 0,
                            "status": "ok", "frames": [
                              {{ "id": "a", "frame": [1, 2, 3, 4], "ax": [1, 2, 3, 4] }},
                              {{ "id": "bad", "frame": [1, 2] }} ] }}] }}"#
    );
    let r = parse(&text).unwrap();
    assert_eq!(r.device, "iphone-16-pro");
    assert_eq!(r.system, "iOS 18.4 · iPhone 16 Pro · Xcode 16.4");
    assert_eq!(r.screen.unwrap().corner_radius, None);
    assert_eq!(r.safe_area, Some([62.0, 0.0, 34.0, 0.0]));
    assert_eq!(r.status_bar.unwrap().height, 54.0);
    assert_eq!(
        r.chrome,
        vec![("tabBar".to_owned(), Rect::new(0.0, 791.0, 402.0, 83.0))]
    );
    assert_eq!(r.fonts[0].line_height, 20.29);
    let symbols = r.symbols.as_ref().unwrap();
    assert_eq!(symbols.point_size, 100.0);
    assert_eq!(symbols.entries.len(), 2);
    assert_eq!(symbols.entries[0].image, Some((114.0, 109.5)));
    assert_eq!(symbols.entries[0].insets, [1.0, 2.0, 3.0, 4.0]);
    assert_eq!(symbols.entries[1].image, None, "unknown names have no size");
    assert_eq!(symbols.variants[0].weight, "bold");
    assert_eq!(symbols.variants[0].scale, "large");
    assert_eq!(symbols.variants[0].swiftui, Some((150.0, 140.0)));
    assert_eq!(
        r.fixtures[0].frames.len(),
        1,
        "malformed frames are skipped"
    );
    assert!(parse("{}").is_err());
    assert!(parse(r#"{"format": "other/1", "device": "x"}"#).is_err());
    assert!(parse("not json").is_err());
}

#[test]
fn verdicts_follow_the_tolerances() {
    let tol = Tolerance::default();
    let r = Rect::new(10.0, 20.0, 100.0, 20.33);
    assert_eq!(
        judge(r, Rect::new(10.4, 20.0, 100.0, 20.0), false, &tol),
        Verdict::Exact
    );
    assert_eq!(
        judge(r, Rect::new(11.0, 20.0, 100.0, 20.33), false, &tol),
        Verdict::Drift
    );
    // Text: x and width within max(3 pt, 6 %), y and height strict.
    assert_eq!(
        judge(r, Rect::new(12.0, 20.0, 105.0, 20.33), true, &tol),
        Verdict::Text
    );
    assert_eq!(
        judge(r, Rect::new(10.0, 20.0, 107.0, 20.33), true, &tol),
        Verdict::Drift
    );
    assert_eq!(
        judge(r, Rect::new(10.0, 20.0, 100.0, 22.0), true, &tol),
        Verdict::Drift
    );
}

#[test]
fn identifiers_used_several_times_match_in_reading_order() {
    let tol = Tolerance::default();
    let f = |id: &str, y: f32| RefFrame {
        id: id.to_owned(),
        frame: Rect::new(0.0, y, 10.0, 10.0),
        ax: None,
    };
    let o = |id: &str, y: f32, visible: bool| OurFrame {
        id: id.to_owned(),
        frame: Rect::new(0.0, y, 10.0, 10.0),
        visible,
        text: false,
    };
    let reference = vec![f("row", 40.0), f("row", 20.0), f("gone", 0.0)];
    let ours = vec![
        o("row", 20.0, true),
        o("row", 40.0, true),
        o("row", 900.0, false),
        o("extra", 60.0, true),
    ];
    let v: Vec<(String, Verdict)> = compare(&reference, &ours, &tol)
        .into_iter()
        .map(|e| (e.id, e.verdict))
        .collect();
    assert_eq!(
        v,
        vec![
            ("row".to_owned(), Verdict::Exact),
            ("row".to_owned(), Verdict::Exact),
            ("row".to_owned(), Verdict::Offscreen),
            ("extra".to_owned(), Verdict::MissingReference),
            ("gone".to_owned(), Verdict::MissingOurs),
        ]
    );
}

/// A reference made from SwiftPeek's own frames of L01, with known perturbations, through
/// the whole report path.
#[test]
fn report_on_a_synthetic_reference() {
    let d = swiftpeek_devices::by_id("iphone-16-pro").unwrap();
    let rel = "layout/L01_VStackAlignment.swift";
    let ours = measure(&fixtures(), rel, 0, d).unwrap();
    let frames: Vec<String> = ours
        .iter()
        .filter(|o| o.id != "center-2")
        .map(|o| {
            let mut f = o.frame;
            match o.id.as_str() {
                // Text 2 pt narrower and 1.67 pt shorter: the line height drifts.
                "leading-1" => {
                    f.width -= 2.0;
                    f.height -= 1.67;
                }
                // Text 4 pt narrower: within the text tolerance.
                "trailing-2" => f.width -= 4.0,
                _ => {}
            }
            format!(
                r#"{{ "id": "{}", "frame": [{}, {}, {}, {}] }}"#,
                o.id, f.x, f.y, f.width, f.height
            )
        })
        .collect();
    let text = format!(
        r#"{{ "format": "{FORMAT}", "device": "iphone-16-pro",
            "system": {{ "name": "iOS", "version": "18.4", "model": "iPhone 16 Pro" }},
            "screen": {{ "width": 402, "height": 874, "scale": 3, "cornerRadius": 55 }},
            "safeArea": {{ "top": 62, "left": 0, "bottom": 34, "right": 0 }},
            "statusBar": [0, 0, 402, 54],
            "fonts": [{{ "style": "body", "pointSize": 17, "lineHeight": 20.29,
                         "ascender": 16.2, "descender": -4.09, "leading": 0 }}],
            "fixtures": [
              {{ "file": "{rel}", "preview": 0, "status": "ok", "frames": [{}] }},
              {{ "file": "layout/L20_Placeholder.swift", "preview": 0,
                 "status": "skipped: MapKit" }},
              {{ "file": "layout/Missing.swift", "preview": 0, "status": "ok", "frames": [] }}
            ] }}"#,
        frames.join(",")
    );
    let report = DeviceReport::build(parse(&text).unwrap(), &fixtures(), Tolerance::default());
    // leading-1 drifts; center-2 is missing from the reference.
    assert_eq!(report.problems(), 2);
    insta::assert_snapshot!("synthetic_report", markdown(std::slice::from_ref(&report)));
    let j = json(&[report]);
    assert!(j.contains("\"verdict\": \"drift\""));
    assert!(serde_json::from_str::<serde_json::Value>(&j).is_ok());
}

/// The references recorded by the macOS CI job and committed in `fixtures/conformance/`
/// (`<device>.json`): their reports are reviewed snapshots, so a layout change shows how it
/// moves SwiftPeek towards or away from SwiftUI.
#[test]
fn recorded_reference_reports() {
    let dir = fixtures().join("conformance");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    for f in files {
        let reference = parse(&std::fs::read_to_string(&f).unwrap()).unwrap();
        let accepted = std::fs::read_to_string(dir.join("accepted.txt"))
            .map(|t| Accepted::parse(&t))
            .unwrap_or_default();
        let report =
            DeviceReport::build(reference, &fixtures(), Tolerance::default()).accept(&accepted);
        let name = f.file_stem().unwrap().to_string_lossy().into_owned();
        insta::assert_snapshot!(format!("recorded_{name}"), markdown(&[report]));
    }
}

#[test]
fn accepted_drifts_are_parsed_and_applied() {
    let a = Accepted::parse(
        "# comment\n\
         layout/L09.swift circle Inter is not SF Pro\n\
         hig/Offscreen.swift scrollable-* [iphone-se-3] widths add up\n\
         layout/L01.swift missing-reason\n\
         \n",
    );
    assert_eq!(a.rules.len(), 2);
    assert_eq!(
        a.reason("iphone-16-pro", "layout/L09.swift", "circle"),
        Some("Inter is not SF Pro")
    );
    assert_eq!(
        a.reason("iphone-16-pro", "layout/L09.swift", "capsule"),
        None
    );
    assert_eq!(
        a.reason("iphone-se-3", "hig/Offscreen.swift", "scrollable-11"),
        Some("widths add up")
    );
    assert_eq!(
        a.reason("iphone-16-pro", "hig/Offscreen.swift", "scrollable-11"),
        None
    );
}
