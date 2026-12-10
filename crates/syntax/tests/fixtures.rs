//! Parses every `.swift` file under `fixtures/` and snapshots its CST summary.
//!
//! Gate: every fixture parses with no `ERROR` / `MISSING` node, except the files listed in
//! [`EXPECTED_BROKEN`], which are broken on purpose.

// Integration-test helpers may panic: a panic is a test failure here, not an engine crash.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};

/// Fixtures that contain syntax errors by design (relative to `fixtures/`, `/` separators).
const EXPECTED_BROKEN: &[&str] = &["corpus/18_half_typed/HalfTypedView.swift"];

fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn swift_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            swift_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "swift") {
            out.push(path);
        }
    }
}

#[test]
fn every_fixture_parses_as_expected() {
    let root = fixtures_root();
    let mut files = Vec::new();
    swift_files(&root, &mut files);
    assert!(
        files.len() >= 40,
        "expected the fixture corpus, found {} files",
        files.len()
    );

    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_omit_expression(true);
    let _guard = settings.bind_to_scope();

    for path in files {
        let rel = path
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        // Normalize line endings so a CRLF checkout snapshots identically.
        let source = std::fs::read_to_string(&path)
            .unwrap()
            .replace("\r\n", "\n");
        let summary = swiftpeek_syntax::parse(&source);

        let broken_by_design = EXPECTED_BROKEN.contains(&rel.as_str());
        assert_eq!(!summary.is_clean(), broken_by_design, "{rel}:\n{summary}");

        let name = rel.trim_end_matches(".swift").replace('/', "__");
        insta::assert_snapshot!(name, summary.to_string());
    }
}
