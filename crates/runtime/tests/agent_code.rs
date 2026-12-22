//! Screens written by an agent that did not know this project (`fixtures/agent-code/`, not
//! edited to fit the engine): each one renders, and what it still reports is a snapshot (every
//! severity; the goldens are in `src/tests.rs`).

#![allow(clippy::unwrap_used)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use swiftpeek_index::ProjectIndex;
use swiftpeek_runtime::{Assets, RenderOptions, Session};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The screens: `(folder, index)`.
fn screens() -> Vec<(String, ProjectIndex)> {
    let dir = repo().join("fixtures/agent-code");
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
    let report = swiftpeek_interp::on_large_stack(|| {
        let mut report = String::new();
        let screens = screens();
        assert_eq!(screens.len(), 12);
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
    .expect("a screen panicked");
    insta::assert_snapshot!(report);
}
