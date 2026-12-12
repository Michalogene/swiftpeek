//! Runtime tests: golden images and layout snapshots of `fixtures/layout` and of corpus
//! screens, interaction (taps), determinism and totality over the whole corpus.
//!
//! Golden images live in `fixtures/goldens/`; compare is pixel-exact. To re-bless after an
//! intended change, run `SWIFTPEEK_BLESS=1 cargo test -p swiftpeek-runtime` and review the
//! images (failed comparisons also write the actual image to `target/golden-failures/`).

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::float_cmp)]

use std::path::{Path, PathBuf};

use swiftpeek_index::{ProjectIndex, Severity};
use swiftpeek_render::{Frame, decode_png, encode_png, encode_png_compact};

use super::*;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Runs `f` on a thread with the interpreter's stack size.
fn on_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    swiftpeek_interp::on_large_stack(f).unwrap()
}

/// The index of the directory of `file` (like `swiftpeek render`) and the key of `file`.
fn index_of(file: &Path) -> (ProjectIndex, String) {
    let dir = file.parent().unwrap();
    let mut index = ProjectIndex::new(dir);
    index.refresh();
    let key = file.file_name().unwrap().to_string_lossy().into_owned();
    (index, key)
}

fn render_file(file: &Path, preview: usize, options: RenderOptions) -> Rendered {
    let (index, key) = index_of(file);
    let assets = Assets::scan(index.root());
    render_preview(&index, &key, preview, options, assets).unwrap()
}

/// A session on an in-memory file.
fn session_on(source: &str, options: RenderOptions) -> Session {
    let mut index = ProjectIndex::new(repo().join("target/inline"));
    index.set_file("Inline.swift", source);
    Session::open(&index, "Inline.swift", 0, options, Assets::empty()).unwrap()
}

fn se() -> RenderOptions {
    RenderOptions {
        device: swiftpeek_devices::by_id("iphone-se-3").unwrap(),
        ..RenderOptions::default()
    }
}

/// Compares `frame` with `fixtures/goldens/<name>.png` (or writes it when blessing).
fn check_golden(name: &str, frame: &Frame) -> Result<(), String> {
    let path = repo().join("fixtures/goldens").join(format!("{name}.png"));
    let png = encode_png_compact(frame).map_err(|e| e.to_string())?;
    if std::env::var_os("SWIFTPEEK_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &png).unwrap();
        return Ok(());
    }
    let fail = |why: String| {
        let out = repo()
            .join("target/golden-failures")
            .join(format!("{name}.png"));
        let _ = std::fs::create_dir_all(out.parent().unwrap());
        let _ = std::fs::write(&out, &png);
        Err(format!("{name}: {why} (actual image: {})", out.display()))
    };
    let Ok(bytes) = std::fs::read(&path) else {
        return fail("no golden image; bless with SWIFTPEEK_BLESS=1".to_owned());
    };
    let golden = Frame::from(decode_png(&bytes).map_err(|e| e.to_string())?);
    let d = swiftpeek_render::diff(&golden, frame);
    if d.is_identical() {
        Ok(())
    } else if d.size_mismatch {
        fail(format!(
            "size {}×{} instead of {}×{}",
            frame.width, frame.height, golden.width, golden.height
        ))
    } else {
        fail(format!(
            "{} pixels differ (max channel delta {})",
            d.pixels, d.max_channel
        ))
    }
}

fn text_of(r: &Rendered) -> Vec<String> {
    r.tree
        .nodes
        .iter()
        .filter_map(|n| match &n.draw {
            Draw::Text(t) => Some(t.text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn crate_name_is_prefixed() {
    assert!(CRATE_NAME.starts_with("swiftpeek-"));
}

#[test]
fn layout_fixtures_match_their_goldens_and_snapshots() {
    let dir = repo().join("fixtures/layout");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "swift"))
        .collect();
    files.sort();
    assert!(files.len() >= 20, "expected ~20 layout fixtures");
    let failures = on_stack(|| {
        let mut failures = Vec::new();
        for file in &files {
            let stem = file.file_stem().unwrap().to_string_lossy().into_owned();
            let mut options = se();
            if stem.contains("Dark") {
                options.scheme = Scheme::Dark;
            }
            let r = render_file(file, 0, options);
            let errors: Vec<String> = r
                .diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .map(ToString::to_string)
                .collect();
            assert!(errors.is_empty(), "{stem}: {errors:?}");
            insta::assert_snapshot!(format!("layout_{stem}"), r.layout_dump());
            if let Err(e) = check_golden(&format!("layout/{stem}"), &r.frame) {
                failures.push(e);
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Corpus screens with reviewed text trees (`crates/interp/src/tests/snapshots`).
const CORPUS_GOLDENS: &[(&str, &str, bool)] = &[
    (
        "corpus/01_counter/CounterView.swift",
        "corpus_01_counter",
        false,
    ),
    (
        "corpus/01_counter/CounterView.swift",
        "corpus_01_counter_dark",
        true,
    ),
    (
        "corpus/19_swift_language/LanguageFeaturesView.swift",
        "corpus_19_swift_language",
        false,
    ),
    (
        "acceptance/02_unsupported_apis/StoreView.swift",
        "acceptance_02_unsupported_apis",
        false,
    ),
];

#[test]
fn corpus_screens_match_their_goldens_and_snapshots() {
    let failures = on_stack(|| {
        let mut failures = Vec::new();
        for (file, name, dark) in CORPUS_GOLDENS {
            let options = RenderOptions {
                scheme: if *dark { Scheme::Dark } else { Scheme::Light },
                ..RenderOptions::default()
            };
            let r = render_file(&repo().join("fixtures").join(file), 0, options);
            insta::assert_snapshot!(*name, r.layout_dump());
            if let Err(e) = check_golden(&format!("corpus/{name}"), &r.frame) {
                failures.push(e);
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn ui_tree_json_is_stable() {
    let json = on_stack(|| {
        let file = repo().join("fixtures/corpus/01_counter/CounterView.swift");
        let r = render_file(&file, 0, RenderOptions::default());
        r.ui_tree_json(&RenderOptions::default())
    });
    assert!(json.starts_with("{\n  \"device\": \"iphone-16-pro\""));
    insta::assert_snapshot!("ui_tree_01_counter", json);
}

#[test]
fn rendering_is_deterministic() {
    let file = repo().join("fixtures/corpus/19_swift_language/LanguageFeaturesView.swift");
    let (a, b) = on_stack(|| {
        let a = render_file(&file, 0, RenderOptions::default());
        let b = render_file(&file, 0, RenderOptions::default());
        (a, b)
    });
    assert_eq!(a.frame, b.frame);
    assert_eq!(encode_png(&a.frame).unwrap(), encode_png(&b.frame).unwrap());
    let o = RenderOptions::default();
    assert_eq!(a.ui_tree_json(&o), b.ui_tree_json(&o));
}

#[test]
fn tapping_the_counter_buttons_changes_the_count() {
    on_stack(|| {
        let file = repo().join("fixtures/corpus/01_counter/CounterView.swift");
        let (index, key) = index_of(&file);
        let mut s =
            Session::open(&index, &key, 0, RenderOptions::default(), Assets::empty()).unwrap();
        let r = s.render();
        assert!(text_of(&r).contains(&"0".to_owned()));
        let buttons: Vec<(String, bool)> = r
            .tree
            .nodes
            .iter()
            .filter(|n| n.name == "Button")
            .map(|n| (n.id.clone(), n.tappable))
            .collect();
        // minus (disabled at 0), plus, reset (hidden by opacity 0 but still a button).
        assert_eq!(buttons.len(), 3, "{buttons:?}");
        assert!(!buttons[0].1);
        assert!(s.tap(&buttons[1].0));
        assert!(s.tap(&buttons[1].0));
        let r = s.render();
        assert!(text_of(&r).contains(&"2".to_owned()), "{:?}", text_of(&r));
        // The minus button is enabled now; the state survives re-renders.
        let minus = r.tree.nodes.iter().find(|n| n.id == buttons[0].0).unwrap();
        assert!(minus.tappable);
        assert!(s.tap(&buttons[0].0));
        let r = s.render();
        assert!(text_of(&r).contains(&"1".to_owned()));
        assert!(!s.tap("no/such/node"));
    });
}

#[test]
fn toggling_filters_the_orders() {
    on_stack(|| {
        let file = repo().join("fixtures/corpus/19_swift_language/LanguageFeaturesView.swift");
        let (index, key) = index_of(&file);
        let mut s =
            Session::open(&index, &key, 0, RenderOptions::default(), Assets::empty()).unwrap();
        let r = s.render();
        assert!(text_of(&r).contains(&"Orders (6)".to_owned()));
        let toggle = r.tree.nodes.iter().find(|n| n.name == "Toggle").unwrap();
        assert!(toggle.tappable);
        let id = toggle.id.clone();
        // Hit testing finds the toggle from a point inside it.
        let f = r.frames[r.tree.nodes.iter().position(|n| n.id == id).unwrap()];
        let hit = r.hit_test(Point::new(f.x + f.width - 10.0, f.y + f.height / 2.0));
        assert_eq!(hit.map(|n| n.id.as_str()), Some(id.as_str()));
        assert!(s.tap(&id));
        let r = s.render();
        assert!(
            text_of(&r).contains(&"Orders (2)".to_owned()),
            "{:?}",
            text_of(&r)
        );
    });
}

#[test]
fn acceptance_02_keeps_placeholder_modifiers_and_stays_interactive() {
    on_stack(|| {
        let file = repo().join("fixtures/acceptance/02_unsupported_apis/StoreView.swift");
        let (index, key) = index_of(&file);
        let mut s =
            Session::open(&index, &key, 0, RenderOptions::default(), Assets::empty()).unwrap();
        let r = s.render();
        // The map placeholder keeps `.frame(height: 220)` and its rounded clip.
        let map = r
            .tree
            .nodes
            .iter()
            .position(|n| matches!(&n.draw, Draw::Placeholder { label, .. } if label == "Map"))
            .unwrap();
        assert_eq!(r.frames[map].height, 220.0);
        assert!(r.tree.nodes.iter().any(|n| matches!(
            n.draw,
            Draw::Clip(ShapeKind::RoundedRect { radius, .. }) if radius == 12.0
        )));
        assert!(r.diagnostics.iter().any(|d| d.code == "asset.missing"));
        assert!(r.diagnostics.iter().all(|d| d.severity != Severity::Error));
        let fav = r
            .tree
            .nodes
            .iter()
            .find(|n| n.name == "Button" && n.tappable)
            .unwrap()
            .id
            .clone();
        assert!(s.tap(&fav));
        let r = s.render();
        assert!(text_of(&r).contains(&"Favorited 1 times".to_owned()));
    });
}

#[test]
fn geometry_reader_sees_its_size() {
    let source = r#"
import SwiftUI
struct G: View {
    var body: some View {
        GeometryReader { geo in
            Text("\(Int(geo.size.width)) wide")
                .frame(width: geo.size.width / 2)
        }
        .frame(height: 100)
    }
}
#Preview { G() }
"#;
    let r = on_stack(|| session_on(source, se()).render());
    assert!(
        text_of(&r).contains(&"375 wide".to_owned()),
        "{:?}",
        text_of(&r)
    );
    let frame = r
        .tree
        .nodes
        .iter()
        .position(|n| n.name.starts_with(".frame") && n.props.iter().any(|p| p.1 == "187.5"))
        .map(|i| r.frames[i]);
    assert_eq!(frame.map(|f| (f.x, f.width)), Some((0.0, 187.5)));
}

#[test]
fn view_builders_conditionals_and_for_each() {
    let source = r#"
import SwiftUI
struct B: View {
    let items = ["a", "b", "c"]
    @State private var on = true
    var body: some View {
        VStack {
            if on { Text("on") } else { Text("off") }
            switch items.count {
            case 3: Text("three")
            default: Text("other")
            }
            ForEach(items, id: \.self) { Text($0.uppercased()) }
            ForEach(0..<2) { i in Text("row \(i)") }
        }
    }
}
#Preview { B() }
"#;
    let r = on_stack(|| session_on(source, se()).render());
    assert_eq!(
        text_of(&r),
        ["on", "three", "A", "B", "C", "row 0", "row 1"].map(str::to_owned)
    );
    // ForEach rows are identified by their id.
    let ids: Vec<&str> = r.tree.nodes.iter().map(|n| n.id.as_str()).collect();
    assert!(ids.iter().any(|id| id.contains("/[\"b\"]")), "{ids:?}");
}

#[test]
fn hostile_previews_render_without_panicking() {
    let sources = [
        "import SwiftUI\n#Preview { Text(String(repeating: \"x\", count: 100000)) }",
        "import SwiftUI\n#Preview { VStack { ForEach(0..<100000) { Text(\"\\($0)\") } } }",
        "import SwiftUI\n#Preview { Color.red.frame(width: -5, height: .nan).padding(-100) }",
        "import SwiftUI\n#Preview { 42 }",
        "import SwiftUI\n#Preview { Text(\"a\").frame(width: 1e30, height: 1e30).offset(x: .infinity) }",
        "import SwiftUI\nstruct R: View { var body: some View { R() } }\n#Preview { R() }",
        "#Preview { }",
    ];
    for src in sources {
        let r = on_stack(|| session_on(src, se()).render());
        assert_eq!((r.frame.width, r.frame.height), (750, 1334), "{src}");
        assert!(
            r.frames.iter().all(|f| f.x.is_finite() && f.width >= 0.0),
            "{src}"
        );
    }
}

#[test]
fn every_corpus_preview_renders() {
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
    let rendered = on_stack(|| {
        let mut count = 0;
        for f in &files {
            let (index, key) = index_of(f);
            let previews = index.previews_in(&key).count();
            for n in 0..previews {
                for scheme in [Scheme::Light, Scheme::Dark] {
                    let options = RenderOptions {
                        scheme,
                        ..RenderOptions::default()
                    };
                    let r = render_preview(&index, &key, n, options, Assets::empty()).unwrap();
                    assert_eq!((r.frame.width, r.frame.height), (1206, 2622));
                    count += 1;
                }
            }
        }
        count
    });
    assert!(rendered >= 40, "only {rendered} previews rendered");
}
