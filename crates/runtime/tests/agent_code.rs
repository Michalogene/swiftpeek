//! Screens written by agents that did not know this project (`fixtures/agent-code/`, and
//! `fixtures/held-out/`, measured before any fix; neither is edited to fit the engine): each one renders, and what it still reports is a snapshot (every
//! severity; the goldens are in `src/tests.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use swiftpeek_index::ProjectIndex;
use swiftpeek_runtime::{Assets, RenderOptions, Session};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The screens of a fixture directory: `(folder, index)`.
fn screens(fixtures: &str) -> Vec<(String, ProjectIndex)> {
    let dir = repo().join("fixtures").join(fixtures);
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|n| {
            let mut index = ProjectIndex::new(dir.join(&n));
            index.refresh();
            (n, index)
        })
        .collect()
}

#[test]
fn agent_screens_render_with_known_diagnostics() {
    insta::assert_snapshot!(report("agent-code"));
}

#[test]
fn held_out_screens_render_with_known_diagnostics() {
    insta::assert_snapshot!(report("held-out"));
}

#[test]
fn app_screens_render_with_known_diagnostics() {
    insta::assert_snapshot!(report("app-screens"));
}

/// What the screens of `fixtures` report.
fn report(fixtures: &'static str) -> String {
    swiftpeek_interp::on_large_stack(move || {
        let mut report = String::new();
        let screens = screens(fixtures);
        assert_eq!(
            screens.len(),
            if fixtures == "app-screens" { 15 } else { 12 }
        );
        for (name, index) in &screens {
            let file = format!("{name}.swift");
            let assets = Assets::scan(index.root());
            let mut s = Session::open(index, &file, 0, RenderOptions::default(), assets)
                .unwrap_or_else(|| panic!("{name}: no preview"));
            let r = s.render();
            let mut lines: Vec<String> = r
                .diagnostics
                .iter()
                // `import.partial` says nothing about a screen.
                .filter(|d| d.code != "import.partial")
                .map(|d| format!("  {}: {}", d.code, d.message))
                .collect();
            lines.sort();
            lines.dedup();
            let _ = writeln!(
                report,
                "{name}: {}",
                if lines.is_empty() { "clean" } else { "" }
            );
            for l in lines {
                let _ = writeln!(report, "{l}");
            }
        }
        report
    })
    .expect("a screen panicked")
}
