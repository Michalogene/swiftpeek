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
