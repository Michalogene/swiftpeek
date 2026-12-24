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
    let mut c = Command::new(env!("CARGO_BIN_EXE_swiftpeek"));
    // Same output on every machine (ADR-0036).
    c.env("SWIFTPEEK_SYSTEM_FONTS", "0");
    c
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
fn help_after_a_command_prints_the_usage() {
    for args in [
        &["setup", "--help"][..],
        &["render", "-h"],
        &["mcp", "--help"],
    ] {
        let out = swiftpeek().args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}");
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert!(stdout.contains("swiftpeek setup"), "{args:?}: {stdout}");
    }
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

#[test]
fn eval_prints_the_preview_tree() {
    let path = fixture("corpus/01_counter/CounterView.swift");
    let out = swiftpeek().arg("eval").arg(&path).output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success(), "{stdout}");
    assert!(
        stdout.starts_with("preview 0 of CounterView.swift\n"),
        "{stdout}"
    );
    assert!(stdout.contains("CounterView(@State count: 0)"), "{stdout}");
    assert!(stdout.contains("Text(\"0\")"), "{stdout}");
    assert!(stdout.contains(".disabled(true)"), "{stdout}");
    assert!(
        !stdout.contains("// "),
        "no diagnostics expected:\n{stdout}"
    );
}

#[test]
fn eval_selects_a_preview_and_rejects_missing_ones() {
    let path = fixture("corpus/14_agenda/AgendaView.swift");
    let out = swiftpeek()
        .args(["eval", "--preview", "0"])
        .arg(&path)
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success(), "{stdout}");
    assert!(stdout.contains("Section(\"Thursday, Jan 1\")"), "{stdout}");
    assert!(stdout.contains("Section(\"Friday, Jan 2\")"), "{stdout}");

    let out = swiftpeek()
        .args(["eval", "--preview", "7"])
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let out = swiftpeek()
        .args(["eval", "--preview", "x"])
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn eval_runs_scripts_and_reports_runtime_errors() {
    let dir = std::env::temp_dir().join(format!("swiftpeek-eval-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ok = dir.join("ok.swift");
    std::fs::write(
        &ok,
        "let xs = [3, 1, 2]\nprint(xs.sorted(), xs.reduce(0, +))\n",
    )
    .unwrap();
    let out = swiftpeek()
        .args(["eval", "--script"])
        .arg(&ok)
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success(), "{stdout}");
    assert_eq!(stdout, "[1, 2, 3] 6\n");

    let bad = dir.join("bad.swift");
    std::fs::write(&bad, "print(\"before\")\nlet a = [1]\nprint(a[3])\n").unwrap();
    let out = swiftpeek()
        .args(["eval", "--script"])
        .arg(&bad)
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(stdout.starts_with("before\n"), "{stdout}");
    assert!(stdout.contains("error runtime.fault"), "{stdout}");
    assert!(stdout.contains("bad.swift:3:"), "{stdout}");

    // A file without previews runs as a script.
    let out = swiftpeek().arg("eval").arg(&ok).output().unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "[1, 2, 3] 6\n");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn eval_never_crashes_on_the_corpus() {
    for group in ["corpus", "acceptance"] {
        for entry in std::fs::read_dir(fixture(group)).unwrap() {
            let dir = entry.unwrap().path();
            for file in std::fs::read_dir(&dir).unwrap() {
                let file = file.unwrap().path();
                if file.extension().is_none_or(|e| e != "swift") {
                    continue;
                }
                let out = swiftpeek().arg("eval").arg(&file).output().unwrap();
                assert!(
                    matches!(out.status.code(), Some(0 | 1)),
                    "{}: exit {:?}\n{}",
                    file.display(),
                    out.status.code(),
                    String::from_utf8_lossy(&out.stderr)
                );
            }
        }
    }
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("swiftpeek-cli-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn render_writes_a_png_and_the_ui_tree() {
    let dir = temp_dir("render");
    let png = dir.join("counter.png");
    let out = swiftpeek()
        .args(["render", "--tree", "-o"])
        .arg(&png)
        .arg(fixture("corpus/01_counter/CounterView.swift"))
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "{stderr}");
    assert!(
        stdout.starts_with("{\n  \"device\": \"iphone-16-pro\""),
        "{stdout}"
    );
    assert!(stdout.contains("\"type\": \"Button\""));
    assert!(stderr.contains("1206×2622 px"), "{stderr}");
    let bytes = std::fs::read(&png).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
}

#[test]
fn render_options_select_device_scheme_and_layout_dump() {
    let dir = temp_dir("render-se");
    let png = dir.join("se.png");
    let out = swiftpeek()
        .args([
            "render",
            "--device",
            "iphone-se-3",
            "--dark",
            "--no-chrome",
            "--layout",
            "-o",
        ])
        .arg(&png)
        .arg(fixture("layout/L09_Shapes.swift"))
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "{stderr}");
    assert!(stdout.starts_with("ShapesView @ "), "{stdout}");
    assert!(
        stderr.contains("iPhone SE (3rd generation) (dark)"),
        "{stderr}"
    );
    assert!(stderr.contains("750×1334 px"), "{stderr}");
}

#[test]
fn render_theme_overrides_the_devices_ios_look() {
    let dir = temp_dir("render-theme");
    let file = fixture("corpus/03_settings_form/SettingsView.swift");
    let render = |name: &str, extra: &[&str]| {
        let png = dir.join(name);
        let out = swiftpeek()
            .arg("render")
            .args(extra)
            .arg("-o")
            .arg(&png)
            .arg(&file)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        std::fs::read(&png).unwrap()
    };
    let auto = render("auto.png", &[]);
    let ios18 = render("ios18.png", &["--theme", "ios18"]);
    let ios26 = render("ios26.png", &["--theme", "ios26"]);
    assert_eq!(auto, ios18, "the iPhone 16 Pro runs iOS 18");
    assert_ne!(ios18, ios26);
    let pro17 = render("17.png", &["--device", "iphone-17-pro"]);
    let pro17_old = render(
        "17-18.png",
        &["--device", "iphone-17-pro", "--theme", "ios18"],
    );
    assert_ne!(pro17, pro17_old);
    let out = swiftpeek()
        .args(["render", "--theme", "ios7"])
        .arg(&file)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn render_lists_hig_findings_and_can_draw_them() {
    let dir = temp_dir("render-hig");
    let plain = dir.join("plain.png");
    let drawn = dir.join("drawn.png");
    let file = fixture("hig/TouchTargets.swift");
    let out = swiftpeek()
        .args(["render", "--hig", "-o"])
        .arg(&plain)
        .arg(&file)
        .output()
        .unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "{stderr}");
    assert_eq!(stderr.matches("hig.touch-target").count(), 3, "{stderr}");
    assert!(stderr.contains("3 HIG finding(s)"), "{stderr}");
    let out = swiftpeek()
        .args(["render", "--hig-overlay", "-o"])
        .arg(&drawn)
        .arg(&file)
        .output()
        .unwrap();
    assert!(out.status.success());
    // The overlay is drawn only when asked for.
    let none = dir.join("none.png");
    let out = swiftpeek()
        .args(["render", "-o"])
        .arg(&none)
        .arg(&file)
        .output()
        .unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(!stderr.contains("hig."), "{stderr}");
    assert_eq!(
        std::fs::read(&plain).unwrap(),
        std::fs::read(&none).unwrap()
    );
    assert_ne!(
        std::fs::read(&plain).unwrap(),
        std::fs::read(&drawn).unwrap()
    );
}

#[test]
fn render_rejects_bad_arguments() {
    for args in [
        vec!["render"],
        vec!["render", "--device", "pixel-9", "x.swift"],
        vec!["render", "--preview", "abc", "x.swift"],
        vec!["render", "--bogus", "x.swift"],
    ] {
        let out = swiftpeek().args(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
    let out = swiftpeek()
        .args(["render", "--preview", "7"])
        .arg(fixture("corpus/01_counter/CounterView.swift"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("no preview 7")
    );
}

#[test]
fn a_closed_pipe_is_not_a_crash() {
    let mut child = swiftpeek()
        .arg("index")
        .arg(fixture("corpus"))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // Like `| head`: the reader leaves before the report is written.
    drop(child.stdout.take());
    let out = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("panicked"), "{stderr}");
    assert_ne!(out.status.code(), Some(3), "{stderr}");
}
