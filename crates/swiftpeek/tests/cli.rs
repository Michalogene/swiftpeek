//! End-to-end tests of the `swiftpeek` binary.

// Integration-test helpers may panic: a panic is a test failure here, not an engine crash.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::process::Command;

fn swiftpeek() -> Command {
    Command::new(env!("CARGO_BIN_EXE_swiftpeek"))
}

fn fixture(rel: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(rel)
}

#[test]
fn version_prints_the_package_version() {
    let out = swiftpeek().arg("--version").output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        stdout.trim(),
        format!("swiftpeek {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn verbose_version_lists_components() {
    let out = swiftpeek()
        .args(["--version", "--verbose"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains("tree-sitter-swift"));
    assert!(stdout.contains("swiftpeek-shell-win"));
}

#[test]
fn parse_clean_fixture_succeeds() {
    let path = fixture("acceptance/01_two_screen_app/ContentView.swift");
    let out = swiftpeek().arg("parse").arg(&path).output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success(), "{stdout}");
    assert!(stdout.contains("struct ContentView"));
    assert!(stdout.contains("diagnostics: none"));
}

#[test]
fn parse_broken_file_reports_errors_with_exit_code_1() {
    let dir = std::env::temp_dir().join(format!("swiftpeek-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Broken.swift");
    std::fs::write(
        &path,
        "struct Broken: View {\n    var body: some View {\n        Text(\"x\"\n",
    )
    .unwrap();
    let out = swiftpeek().arg("parse").arg(&path).output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(stdout.contains("syntax."), "{stdout}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn missing_file_is_a_usage_error() {
    let out = swiftpeek()
        .args(["parse", "does/not/exist.swift"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn unknown_arguments_are_a_usage_error() {
    let out = swiftpeek().arg("--frobnicate").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn parse_ast_prints_the_typed_ast() {
    let path = fixture("corpus/18_half_typed/HalfTypedView.swift");
    let out = swiftpeek()
        .args(["parse", "--ast"])
        .arg(&path)
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(
        stdout.contains("(struct StillHealthyView @33:1"),
        "{stdout}"
    );
    assert!(
        stdout.contains("Expected an expression after `+=`."),
        "{stdout}"
    );
}

#[test]
fn parse_cst_and_sexp_dump_the_tree() {
    let path = fixture("corpus/01_counter/CounterView.swift");
    for flag in ["--cst", "--sexp"] {
        let out = swiftpeek()
            .args(["parse", flag])
            .arg(&path)
            .output()
            .unwrap();
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert!(out.status.success(), "{flag}: {stdout}");
        assert!(stdout.contains("class_declaration"), "{flag}: {stdout}");
    }
}

#[test]
fn deeply_nested_input_does_not_crash_the_cli() {
    let dir = std::env::temp_dir().join(format!("swiftpeek-deep-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Deep.swift");
    let src = format!("let x = {}1{}\n", "(".repeat(20_000), ")".repeat(20_000));
    std::fs::write(&path, src).unwrap();
    let out = swiftpeek()
        .args(["parse", "--ast"])
        .arg(&path)
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(stdout.contains("syntax.too-deep"), "{stdout}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn index_reports_previews_and_unsupported_imports() {
    let path = fixture("acceptance/02_unsupported_apis/StoreView.swift");
    let out = swiftpeek().arg("index").arg(&path).output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    // The fixture lives in this repository, so the root is the repository itself.
    assert!(
        out.status.success() || out.status.code() == Some(1),
        "{stdout}"
    );
    assert!(
        stdout.contains("acceptance/02_unsupported_apis/StoreView.swift"),
        "{stdout}"
    );
    assert!(stdout.contains("import.unsupported"), "{stdout}");
    assert!(stdout.contains("stub MapKit.Map (View)"), "{stdout}");
}

#[test]
fn index_of_a_missing_path_is_a_usage_error() {
    let out = swiftpeek()
        .args(["index", "does/not/exist"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}
