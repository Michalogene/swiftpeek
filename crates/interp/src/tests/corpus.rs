//! The fixture corpus: reviewed tree snapshots of every corpus and acceptance preview, no
//! panic and no error on any fixture, determinism.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use swiftpeek_index::{ProjectIndex, Severity};

use crate::{Config, Evaluation};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

/// The fixture directories of `group` (`corpus`, `acceptance`), sorted.
fn dirs(group: &str) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(fixtures().join(group))
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    dirs
}

/// Evaluates every preview of every file of the project `dir`, in file and preview order.
fn evaluate_dir(dir: &Path) -> Vec<(String, usize, Evaluation)> {
    let dir = dir.to_path_buf();
    crate::on_large_stack(move || {
        let mut index = ProjectIndex::new(&dir);
        index.refresh();
        let keys: Vec<String> = index.files().map(|f| f.key.clone()).collect();
        let mut out = Vec::new();
        for key in keys {
            let count = index.previews_in(&key).count();
            for n in 0..count {
                if let Some(e) = crate::evaluate_preview(&index, &key, n, Config::default()) {
                    out.push((key.clone(), n, e));
                }
            }
        }
        out
    })
    .expect("evaluation thread")
}

/// Text of a snapshot: every preview's tree, output and diagnostics.
fn report(results: &[(String, usize, Evaluation)]) -> String {
    let mut s = String::new();
    for (key, n, e) in results {
        let _ = writeln!(s, "=== {key} preview {n} ({} steps)", e.steps);
        s.push_str(&e.tree);
        for line in e.output.lines() {
            let _ = writeln!(s, "print: {line}");
        }
        for d in &e.diagnostics {
            let _ = writeln!(s, "// {d}");
        }
    }
    s
}

fn snapshot_group(group: &str) {
    let all = dirs(group);
    assert!(!all.is_empty(), "no fixtures in {group}");
    for dir in all {
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let results = evaluate_dir(&dir);
        if name != "18_half_typed" {
            assert!(!results.is_empty(), "{name}: no preview evaluated");
        }
        let mut settings = insta::Settings::clone_current();
        settings.set_prepend_module_to_snapshot(false);
        settings.set_snapshot_path("snapshots");
        settings.bind(|| insta::assert_snapshot!(format!("{group}__{name}"), report(&results)));
    }
}

#[test]
fn corpus_trees() {
    snapshot_group("corpus");
}

#[test]
fn acceptance_trees() {
    snapshot_group("acceptance");
}

/// Diagnostics that are expected on the corpus (unsupported modules and injected objects).
fn expected_diagnostic(dir: &str, code: &str) -> bool {
    matches!(
        (dir, code),
        ("16_observable_object_legacy", "runtime.unsupported")
            | ("20_dashboard_charts", "runtime.stubbed")
            | ("02_unsupported_apis", "runtime.stubbed")
    )
}

#[test]
fn corpus_evaluates_without_errors() {
    for group in ["corpus", "acceptance"] {
        for dir in dirs(group) {
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            for (key, n, e) in evaluate_dir(&dir) {
                for d in &e.diagnostics {
                    assert!(
                        d.severity != Severity::Error,
                        "{name}/{key} preview {n}: unexpected error {d}"
                    );
                    assert!(
                        expected_diagnostic(&name, d.code),
                        "{name}/{key} preview {n}: unexpected diagnostic {d}"
                    );
                }
                assert!(
                    !e.tree.contains("Placeholder(")
                        || expected_diagnostic(&name, "runtime.stubbed")
                        || expected_diagnostic(&name, "runtime.unsupported"),
                    "{name}/{key}: placeholder in\n{}",
                    e.tree
                );
            }
        }
    }
}

/// Every `.swift` file under `fixtures/`, sorted.
fn all_swift_files() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.filter_map(Result::ok) {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "swift") {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    walk(&fixtures(), &mut out);
    out.sort();
    out
}

#[test]
fn every_fixture_runs_as_a_script_without_panic() {
    let files = all_swift_files();
    assert!(files.len() > 40, "found only {} fixtures", files.len());
    for path in files {
        let source = std::fs::read_to_string(&path).unwrap_or_default();
        let key = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let e = crate::on_large_stack(move || crate::run_script(&key, &source, Config::default()));
        assert!(e.is_some(), "panic while running {}", path.display());
    }
}

#[test]
fn every_syntax_fixture_preview_evaluates() {
    let dir = fixtures().join("syntax");
    let results = evaluate_dir(&dir);
    assert!(!results.is_empty());
    for (key, n, e) in &results {
        assert!(!e.tree.is_empty(), "{key} preview {n}: empty tree");
    }
}

#[test]
fn evaluation_is_deterministic() {
    for group in ["corpus", "acceptance"] {
        for dir in dirs(group) {
            let a = report(&evaluate_dir(&dir));
            let b = report(&evaluate_dir(&dir));
            assert_eq!(a, b, "{} differs between runs", dir.display());
        }
    }
}
