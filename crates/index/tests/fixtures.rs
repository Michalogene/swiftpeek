//! Indexes every fixture project (each `acceptance/*` and `corpus/*` directory, and
//! `fixtures/syntax` as one project) and snapshots the index report; targeted assertions cover
//! the Stage 2 acceptance points (multi-file declarations, preview forms, unsupported imports).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};

use swiftpeek_index::{PreviewSource, ProjectIndex, Severity, modules::StubKind};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn index(rel: &str) -> ProjectIndex {
    let mut index = ProjectIndex::new(fixtures().join(rel));
    index.refresh();
    assert!(!index.is_empty(), "{rel}: no file indexed");
    index
}

#[test]
fn every_fixture_project_is_indexed() {
    let mut projects = vec!["syntax".to_owned()];
    for group in ["acceptance", "corpus"] {
        let mut dirs: Vec<String> = std::fs::read_dir(fixtures().join(group))
            .unwrap()
            .flatten()
            .filter(|e| e.file_type().unwrap().is_dir())
            .map(|e| format!("{group}/{}", e.file_name().to_string_lossy()))
            .collect();
        dirs.sort();
        projects.extend(dirs);
    }
    assert!(projects.len() >= 24);
    for rel in projects {
        let index = index(&rel);
        // Only the half-typed fixture has syntax errors.
        let errors: Vec<_> = index
            .diagnostics()
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert_eq!(
            errors.is_empty(),
            rel != "corpus/18_half_typed",
            "{rel}: {errors:#?}"
        );
        insta::assert_snapshot!(rel.replace('/', "__"), index.report());
    }
}

#[test]
fn declarations_are_found_across_files() {
    let index = index("acceptance/01_two_screen_app");
    let item: Vec<_> = index.lookup("TaskItem").collect();
    assert_eq!(item.len(), 1);
    assert_eq!(item[0].file, "ContentView.swift");
    // `DetailView.swift` uses `TaskItem` without declaring it.
    let detail = index.file("DetailView.swift").unwrap();
    assert!(detail.facts.symbols.iter().all(|s| s.name != "TaskItem"));
    assert!(detail.parsed.source().contains("TaskItem"));

    let views: Vec<_> = index
        .view_types()
        .iter()
        .map(|s| s.symbol.name.clone())
        .collect();
    assert_eq!(views, ["ContentView", "DetailView"]);
    let previews: Vec<_> = index
        .previews()
        .map(|p| (p.file, p.index, p.preview.label.as_str()))
        .collect();
    assert_eq!(
        previews,
        [
            ("ContentView.swift", 0, "Preview"),
            ("DetailView.swift", 0, "Detail")
        ]
    );
    assert!(index.diagnostics().is_empty(), "{:#?}", index.diagnostics());
}

#[test]
fn unsupported_imports_are_warned_and_stubs_are_named() {
    let index = index("acceptance/02_unsupported_apis");
    let diags = index.diagnostics();
    let imports: Vec<_> = diags
        .iter()
        .map(|d| (d.code, d.severity, d.range.unwrap().start.line))
        .collect();
    assert_eq!(
        imports,
        [
            ("import.unsupported", Severity::Warning, 2),
            ("import.unsupported", Severity::Warning, 3)
        ]
    );
    assert!(diags[0].message.contains("'UIKit'"));
    assert!(diags[1].message.contains("'MapKit'"));

    let file = index.file("StoreView.swift").unwrap();
    let stubs: Vec<_> = file
        .facts
        .stub_uses
        .iter()
        .map(|u| (u.module.as_str(), u.symbol.as_str(), u.kind))
        .collect();
    for expected in [
        ("MapKit", "Map", StubKind::View),
        ("MapKit", "Marker", StubKind::Type),
        ("MapKit", "CLLocationCoordinate2D", StubKind::Type),
        ("UIKit", "UIImpactFeedbackGenerator", StubKind::Type),
        ("UIKit", "UIPasteboard", StubKind::Type),
    ] {
        assert!(stubs.contains(&expected), "{expected:?} not in {stubs:?}");
    }
    // `Map(...)` is on line 35 (EXPECTED.md).
    let map = file
        .facts
        .stub_uses
        .iter()
        .find(|u| u.symbol == "Map")
        .unwrap();
    assert_eq!(map.range.start.line, 35);
}

#[test]
fn charts_import_is_unsupported() {
    let index = index("corpus/20_dashboard_charts");
    let diags = index.diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(diags[0].code, "import.unsupported");
    assert_eq!(diags[0].range.unwrap().start.line, 2);
    let file = index.files().next().unwrap();
    let symbols: Vec<_> = file
        .facts
        .stub_uses
        .iter()
        .map(|u| u.symbol.as_str())
        .collect();
    assert!(
        symbols.contains(&"Chart") && symbols.contains(&"BarMark"),
        "{symbols:?}"
    );
}

#[test]
fn preview_provider_with_group_lists_each_child() {
    let index = index("corpus/16_observable_object_legacy");
    let previews: Vec<_> = index.previews().map(|p| p.preview.clone()).collect();
    assert_eq!(previews.len(), 2);
    assert_eq!(previews[0].label, "LegacyAccountView 1");
    assert_eq!(previews[0].name, None);
    assert_eq!(previews[1].label, "Dark");
    assert_eq!(previews[1].name.as_deref(), Some("Dark"));
    assert_eq!(
        previews[1].source,
        PreviewSource::Provider {
            type_name: "LegacyAccountView_Previews".to_owned(),
            child: 1
        }
    );
    assert!(
        index
            .diagnostics()
            .iter()
            .all(|d| d.code == "import.partial")
    );
}

#[test]
fn named_preview_with_traits() {
    let index = index("corpus/19_swift_language");
    let previews: Vec<_> = index.previews().collect();
    assert_eq!(previews.len(), 1);
    assert_eq!(previews[0].preview.name.as_deref(), Some("All orders"));
    assert_eq!(previews[0].preview.traits, [".sizeThatFitsLayout"]);
    assert_eq!(previews[0].preview.range.start.line, 112);
}

#[test]
fn previewable_state_is_reported() {
    let index = index("syntax");
    let previews: Vec<_> = index.previews_in("06_previewable_state.swift").collect();
    assert_eq!(previews.len(), 1);
    let vars = &previews[0].preview.previewables;
    assert_eq!(vars.len(), 1);
    assert_eq!(vars[0].name, "on");
    assert_eq!(vars[0].wrapper.as_deref(), Some("State"));
    let traits: Vec<_> = index
        .previews_in("05_macros_attached_freestanding.swift")
        .flat_map(|p| p.preview.traits.clone())
        .collect();
    assert_eq!(traits, [".landscapeLeft", ".sizeThatFitsLayout"]);
}
