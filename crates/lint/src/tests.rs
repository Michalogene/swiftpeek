//! HIG check tests: one fixture per check in `fixtures/hig/` (each with screens that must and
//! must not be reported), a clean screen with no finding, and a reviewed snapshot of the
//! findings over the whole corpus (light and dark) to keep false positives in sight.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use swiftpeek_index::ProjectIndex;
use swiftpeek_runtime::{Assets, RenderOptions, Rendered, Scheme, render_preview};

use super::*;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn on_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    swiftpeek_interp::on_large_stack(f).unwrap()
}

/// Renders preview `n` of `file` (indexed with its directory, like `swiftpeek render`).
fn render(file: &Path, n: usize, options: RenderOptions) -> Option<Rendered> {
    let dir = file.parent().unwrap();
    let mut index = ProjectIndex::new(dir);
    index.refresh();
    let key = file.file_name().unwrap().to_string_lossy().into_owned();
    let assets = Assets::scan(index.root());
    render_preview(&index, &key, n, options, assets)
}

fn previews(file: &Path) -> usize {
    let dir = file.parent().unwrap();
    let mut index = ProjectIndex::new(dir);
    index.refresh();
    let key = file.file_name().unwrap().to_string_lossy().into_owned();
    index.previews_in(&key).count()
}

/// `code severity tag | message` lines of the findings of preview `n` of `fixtures/hig/<name>`.
fn findings(name: &str, n: usize, scheme: Scheme) -> Vec<Finding> {
    let file = repo().join("fixtures/hig").join(name);
    on_stack(move || {
        let options = RenderOptions {
            scheme,
            ..RenderOptions::default()
        };
        let r = render(&file, n, options).unwrap();
        check(&r, options.device)
    })
}

fn lines(fs: &[Finding]) -> String {
    let mut s = String::new();
    for f in fs {
        let src = f.source.as_ref().map(|s| s.short()).unwrap_or_default();
        let _ = writeln!(
            s,
            "{} {} [{}] {src} | {}",
            f.code,
            f.severity.as_str(),
            f.tag,
            f.message
        );
    }
    s
}

#[test]
fn a_clean_screen_has_no_finding() {
    for scheme in [Scheme::Light, Scheme::Dark] {
        let fs = findings("Clean.swift", 0, scheme);
        assert!(fs.is_empty(), "{}", lines(&fs));
    }
}

#[test]
fn touch_targets() {
    let fs = findings("TouchTargets.swift", 0, Scheme::Light);
    insta::assert_snapshot!("touch_targets", lines(&fs));
    assert!(fs.iter().all(|f| f.code == TOUCH_TARGET), "{}", lines(&fs));
    let msgs = lines(&fs);
    assert!(msgs.contains("“Edit”"), "{msgs}");
    assert!(msgs.contains("“xmark”"), "{msgs}");
    assert!(!msgs.contains("“Large”"), "{msgs}");
    assert!(!msgs.contains("Toggle"), "{msgs}");
    // Each finding points at the program and the drawn area.
    assert!(fs.iter().all(|f| f.source.is_some() && f.rect.width > 0.0));
}

#[test]
fn safe_area() {
    let fs = findings("SafeArea.swift", 0, Scheme::Light);
    insta::assert_snapshot!("safe_area", lines(&fs));
    let msgs = lines(&fs);
    assert!(msgs.contains("under the Dynamic Island"), "{msgs}");
    assert!(msgs.contains("under the home indicator"), "{msgs}");
    // The background that ignores the safe area is fine.
    assert!(fs.iter().all(|f| f.code == SAFE_AREA));
}

#[test]
fn offscreen() {
    let fs = findings("Offscreen.swift", 0, Scheme::Light);
    insta::assert_snapshot!("offscreen", lines(&fs));
    let msgs = lines(&fs);
    assert!(msgs.contains("past the right edge"), "{msgs}");
    // Content of a horizontal scroll view can be scrolled into view.
    assert!(!msgs.contains("Scrollable"), "{msgs}");
    // The clipped hero image stays within its clip.
    assert!(!msgs.contains("photo"), "{msgs}");
}

#[test]
fn contrast_on_rendered_pixels() {
    let fs = findings("Contrast.swift", 0, Scheme::Light);
    insta::assert_snapshot!("contrast", lines(&fs));
    let msgs = lines(&fs);
    assert!(msgs.contains("“Pale on white”"), "{msgs}");
    assert!(msgs.contains("“Gray on gradient”"), "{msgs}");
    assert!(!msgs.contains("“Readable”"), "{msgs}");
    assert!(!msgs.contains("“White on blue”"), "{msgs}");
    // The disabled button is exempt (WCAG: inactive components).
    assert!(!msgs.contains("“Disabled”"), "{msgs}");
    let pale = fs.iter().find(|f| f.message.contains("Pale")).unwrap();
    assert_eq!(pale.severity, Severity::Warning);
}

#[test]
fn truncated_text() {
    let fs = findings("Truncated.swift", 0, Scheme::Light);
    insta::assert_snapshot!("truncated", lines(&fs));
    assert!(
        fs.iter().all(|f| f.code == TEXT_TRUNCATED),
        "{}",
        lines(&fs)
    );
    let sev = |needle: &str| {
        fs.iter()
            .find(|f| f.message.contains(needle))
            .map(|f| f.severity)
    };
    assert_eq!(sev("lineLimit(1)"), Some(Severity::Info));
    assert_eq!(sev("frame is too short"), Some(Severity::Warning));
    assert_eq!(sev("cut by a clip"), Some(Severity::Warning));
}

#[test]
fn overlaps() {
    let fs = findings("Overlap.swift", 0, Scheme::Light);
    insta::assert_snapshot!("overlap", lines(&fs));
    assert!(fs.iter().all(|f| f.code == OVERLAP), "{}", lines(&fs));
    assert_eq!(fs.len(), 2, "{}", lines(&fs));
}

#[test]
fn only_the_top_layer_is_checked() {
    // A sheet over a screen full of problems: only the sheet's own content counts.
    let fs = findings("TopLayer.swift", 0, Scheme::Light);
    let msgs = lines(&fs);
    assert!(msgs.contains("“Sheet tiny”"), "{msgs}");
    assert!(!msgs.contains("“Behind”"), "{msgs}");
}

#[test]
fn findings_are_deterministic() {
    let a = findings("Contrast.swift", 0, Scheme::Dark);
    let b = findings("Contrast.swift", 0, Scheme::Dark);
    assert_eq!(a, b);
}

#[test]
fn overlay_draws_every_finding() {
    let file = repo().join("fixtures/hig/TouchTargets.swift");
    on_stack(move || {
        let options = RenderOptions::default();
        let r = render(&file, 0, options).unwrap();
        let fs = check(&r, options.device);
        let mut list = r.list.clone();
        let before = list.items.len();
        let mut text = swiftpeek_text::TextSystem::new();
        overlay(&mut list, &fs, &mut text);
        assert!(list.items.len() >= before + 3 * fs.len());
        // Deterministic pixels.
        let mut again = r.list.clone();
        overlay(&mut again, &fs, &mut text);
        assert_eq!(
            swiftpeek_render::rasterize(&list, 1.0),
            swiftpeek_render::rasterize(&again, 1.0)
        );
    });
}

/// Every corpus and acceptance preview in light and dark: the findings, reviewed as a
/// snapshot. A change here is a change in what agents are told about real screens.
#[test]
fn corpus_report() {
    let mut files = Vec::new();
    for set in ["corpus", "acceptance"] {
        for dir in std::fs::read_dir(repo().join("fixtures").join(set)).unwrap() {
            let dir = dir.unwrap().path();
            if !dir.is_dir() {
                continue;
            }
            for f in std::fs::read_dir(&dir).unwrap() {
                let f = f.unwrap().path();
                if f.extension().is_some_and(|e| e == "swift") {
                    files.push(f);
                }
            }
        }
    }
    files.sort();
    let report = on_stack(move || {
        let mut report = String::new();
        let root = repo().join("fixtures");
        for f in &files {
            let rel = f
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            for n in 0..previews(f) {
                for scheme in [Scheme::Light, Scheme::Dark] {
                    let options = RenderOptions {
                        scheme,
                        ..RenderOptions::default()
                    };
                    let Some(r) = render(f, n, options) else {
                        continue;
                    };
                    let fs = check(&r, options.device);
                    if fs.is_empty() {
                        continue;
                    }
                    let _ = writeln!(report, "## {rel} #{n} {}", scheme.as_str());
                    report.push_str(&lines(&fs));
                }
            }
        }
        report
    });
    insta::assert_snapshot!("corpus_report", report);
}
