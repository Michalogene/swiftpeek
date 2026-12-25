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

pub(crate) fn repo() -> PathBuf {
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

pub(crate) fn render_file(file: &Path, preview: usize, options: RenderOptions) -> Rendered {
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
pub(crate) fn check_golden(name: &str, frame: &Frame) -> Result<(), String> {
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

/// The screens of `fixtures/agent-code/`, each reviewed by eye.
#[test]
fn agent_screens_match_their_goldens() {
    let failures = on_stack(|| {
        [
            "ChatScreen",
            "ExpenseList",
            "HabitDashboard",
            "KanbanBoard",
            "MusicPlayer",
            "OnboardingFlow",
            "ProductCatalog",
            "ProfileEditor",
            "RecipeDetail",
            "SettingsScreen",
            "WeatherHome",
            "WorkoutTimer",
        ]
        .iter()
        .filter_map(|name| {
            let file = repo().join(format!("fixtures/agent-code/{name}/{name}.swift"));
            let r = render_file(&file, 0, RenderOptions::default());
            check_golden(&format!("agent/{name}"), &r.frame).err()
        })
        .collect::<Vec<_>>()
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The screens of `fixtures/held-out/` (Stage 20a): written before the engine could draw them.
#[test]
fn held_out_screens_match_their_goldens() {
    let failures = on_stack(|| {
        [
            "BirdingOnboarding",
            "BoardingPass",
            "CardControls",
            "ClinicIntake",
            "InvoiceEditor",
            "LibraryCatalog",
            "MetroLineGuide",
            "ParkingFinder",
            "ProPaywall",
            "RunSplits",
            "SeatPicker",
            "SolarDashboard",
        ]
        .iter()
        .filter_map(|name| {
            let file = repo().join(format!("fixtures/held-out/{name}/{name}.swift"));
            let r = render_file(&file, 0, RenderOptions::default());
            check_golden(&format!("held-out/{name}"), &r.frame).err()
        })
        .collect::<Vec<_>>()
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The screens of `fixtures/app-screens/` (Stage 24), each reviewed by eye.
#[test]
fn app_screens_match_their_goldens() {
    let failures = on_stack(|| {
        [
            "ArticleReader",
            "AssistantChat",
            "BankingHome",
            "CryptoPortfolio",
            "FitnessSummary",
            "FoodDelivery",
            "LanguageLesson",
            "MailInbox",
            "MonthCalendar",
            "PodcastPlayer",
            "SleepReport",
            "SmartHome",
            "SocialProfile",
            "TaskEditor",
            "TripItinerary",
        ]
        .iter()
        .filter_map(|name| {
            let file = repo().join(format!("fixtures/app-screens/{name}/{name}.swift"));
            let r = render_file(&file, 0, RenderOptions::default());
            check_golden(&format!("app/{name}"), &r.frame).err()
        })
        .collect::<Vec<_>>()
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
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
            if stem.contains("Landscape") {
                options.device = options
                    .device
                    .oriented(swiftpeek_devices::Orientation::Landscape);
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
        "corpus/03_settings_form/SettingsView.swift",
        "corpus_03_settings_form",
        false,
    ),
    (
        "corpus/05_todo_observable/TodoListView.swift",
        "corpus_05_todo_observable",
        false,
    ),
    (
        "corpus/07_tab_app/MainTabView.swift",
        "corpus_07_tab_app",
        false,
    ),
    (
        "corpus/08_product_grid/ProductGridView.swift",
        "corpus_08_product_grid",
        false,
    ),
    (
        "corpus/13_shopping_cart/CartView.swift",
        "corpus_13_shopping_cart",
        false,
    ),
    (
        "corpus/15_music_player/PlayerView.swift",
        "corpus_15_music_player",
        false,
    ),
    (
        "corpus/20_dashboard_charts/DashboardView.swift",
        "corpus_20_dashboard_charts",
        true,
    ),
    (
        "corpus/30_gesture_board/GestureBoardView.swift",
        "corpus_30_gesture_board",
        false,
    ),
    (
        "corpus/31_animated_settings/AnimatedSettingsView.swift",
        "corpus_31_animated_settings",
        true,
    ),
    (
        "corpus/32_sales_charts/SalesChartsView.swift",
        "corpus_32_sales_charts",
        false,
    ),
    (
        "corpus/33_async_feed/AsyncFeedView.swift",
        "corpus_33_async_feed",
        false,
    ),
    (
        "corpus/26_habit_tracker/HabitTrackerView.swift",
        "corpus_26_habit_tracker",
        false,
    ),
    (
        "corpus/24_expense_tracker/ExpenseListView.swift",
        "corpus_24_expense_tracker",
        true,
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
fn geometry_proxy_reports_frames_and_safe_area_insets() {
    let source = r#"
import SwiftUI
struct G: View {
    var body: some View {
        VStack(spacing: 0) {
            GeometryReader { proxy in
                Text("\(Int(proxy.frame(in: .global).minY)) \(Int(proxy.frame(in: .local).minY)) \(Int(proxy.size.height)) \(Int(proxy.safeAreaInsets.top))")
            }
            .frame(height: 100)
            GeometryReader { proxy in
                Text("bottom \(Int(proxy.safeAreaInsets.bottom)) mid \(Int(proxy.frame(in: .local).midX))")
            }
            .ignoresSafeArea()
        }
    }
}
#Preview { G() }
"#;
    let r = on_stack(|| session_on(source, RenderOptions::default()).render());
    let texts = text_of(&r);
    // iPhone 16 Pro: the first reader starts at the safe-area top (62 pt); the second one
    // reaches the screen bottom, under the 34 pt home indicator inset.
    assert!(texts.contains(&"62 0 100 0".to_owned()), "{texts:?}");
    assert!(texts.contains(&"bottom 34 mid 201".to_owned()), "{texts:?}");
}

#[test]
fn grid_rows_line_up_in_columns() {
    let source = r#"
import SwiftUI
struct G: View {
    var body: some View {
        Grid(alignment: .leading, horizontalSpacing: 10) {
            GridRow {
                Text("A").accessibilityIdentifier("a")
                Text("Wide second").accessibilityIdentifier("b")
            }
            GridRow {
                Text("Longer first").accessibilityIdentifier("c")
                Text("D").gridColumnAlignment(.trailing).accessibilityIdentifier("d")
            }
            Text("Spanning").gridCellUnsizedAxes(.horizontal).accessibilityIdentifier("span")
        }
    }
}
#Preview { G() }
"#;
    let r = on_stack(|| session_on(source, se()).render());
    let (a, b, c, d) = (
        r.frame_of("#a").unwrap(),
        r.frame_of("#b").unwrap(),
        r.frame_of("#c").unwrap(),
        r.frame_of("#d").unwrap(),
    );
    assert_eq!(a.x, c.x);
    assert!(b.x >= c.max_x() + 10.0 - 0.01, "{b:?} {c:?}");
    // Trailing column: D ends where the wide cell ends.
    assert!((d.max_x() - b.max_x()).abs() < 0.01, "{d:?} {b:?}");
    assert!(r.frame_of("#span").unwrap().y > c.y);
}

#[test]
fn view_that_fits_keeps_only_the_child_shown() {
    let source = r#"
import SwiftUI
struct V: View {
    var body: some View {
        ViewThatFits(in: .horizontal) {
            Text("A very long line of text that cannot fit in the frame").accessibilityIdentifier("long")
            Text("Short").accessibilityIdentifier("short")
        }
        .frame(width: 120)
    }
}
#Preview { V() }
"#;
    let r = on_stack(|| session_on(source, se()).render());
    assert_eq!(text_of_visible(&r), vec!["Short".to_owned()]);
    assert!(r.frame_of("#short").is_some());
    assert!(r.frame_of("#long").is_none());
}

/// Texts reachable from the root (what is drawn).
fn text_of_visible(r: &Rendered) -> Vec<String> {
    r.visible()
        .into_iter()
        .filter_map(|i| match &r.tree.nodes[i].draw {
            Draw::Text(t) => Some(t.text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn custom_layouts_run_their_size_and_place_methods() {
    let source = r#"
import SwiftUI
struct Diagonal: Layout {
    var step: CGFloat = 30
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        var w: CGFloat = 0
        var h: CGFloat = 0
        for (i, s) in subviews.enumerated() {
            let size = s.sizeThatFits(.unspecified)
            w = max(w, CGFloat(i) * step + size.width)
            h = max(h, CGFloat(i) * step + size.height)
        }
        return CGSize(width: w, height: h)
    }
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for index in subviews.indices {
            subviews[index].place(
                at: CGPoint(x: bounds.minX + CGFloat(index) * step, y: bounds.minY + CGFloat(index) * step),
                proposal: .unspecified
            )
        }
    }
}
struct V: View {
    @State private var vertical = false
    var body: some View {
        VStack(spacing: 20) {
            Diagonal(step: 40) {
                Color.red.frame(width: 20, height: 20).accessibilityIdentifier("d0")
                Color.green.frame(width: 20, height: 20).accessibilityIdentifier("d1")
                Color.blue.frame(width: 20, height: 20).accessibilityIdentifier("d2")
            }
            .accessibilityIdentifier("diagonal")
            let layout = vertical ? AnyLayout(VStackLayout(spacing: 4)) : AnyLayout(HStackLayout(spacing: 4))
            layout {
                Text("One").accessibilityIdentifier("one")
                Text("Two").accessibilityIdentifier("two")
            }
        }
    }
}
#Preview { V() }
"#;
    let r = on_stack(|| session_on(source, se()).render());
    let diag = r.frame_of("#diagonal").unwrap();
    assert_eq!((diag.width, diag.height), (100.0, 100.0));
    let d2 = r.frame_of("#d2").unwrap();
    assert_eq!((d2.x - diag.x, d2.y - diag.y), (80.0, 80.0));
    let (one, two) = (r.frame_of("#one").unwrap(), r.frame_of("#two").unwrap());
    assert_eq!(one.y, two.y);
    assert!((two.x - one.max_x() - 4.0).abs() < 0.01);
    let errors: Vec<_> = r
        .diagnostics
        .iter()
        .filter(|d| d.severity >= Severity::Warning)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn async_image_shows_its_placeholder_offline() {
    let source = r#"
import SwiftUI
struct V: View {
    var body: some View {
        VStack {
            AsyncImage(url: URL(string: "https://example.com/a.png"))
                .frame(width: 50, height: 50)
                .accessibilityIdentifier("plain")
            AsyncImage(url: nil) { image in
                image.resizable()
            } placeholder: {
                Text("Loading")
            }
            AsyncImage(url: nil) { phase in
                if let image = phase.image {
                    image.resizable()
                } else if phase.error != nil {
                    Text("Failed")
                } else {
                    Text("Empty")
                }
            }
        }
    }
}
#Preview { V() }
"#;
    let r = on_stack(|| session_on(source, se()).render());
    assert_eq!(text_of(&r), ["Loading", "Empty"].map(str::to_owned));
    assert_eq!(r.frame_of("#plain").unwrap().width, 50.0);
    assert!(r.diagnostics.iter().any(|d| d.code == "view.async-image"));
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
        // Custom layouts that answer nonsense, ask forever, fault or nest themselves.
        "import SwiftUI\nstruct L: Layout {\n func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize { CGSize(width: .nan, height: .infinity) }\n func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) { for s in subviews { s.place(at: CGPoint(x: .nan, y: -1e30), anchor: .center, proposal: .infinity) } }\n}\n#Preview { L { Text(\"a\"); Color.red } }",
        "import SwiftUI\nstruct L: Layout {\n func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize { var w: CGFloat = 0; for i in 0..<10000 { w += subviews[0].sizeThatFits(ProposedViewSize(width: CGFloat(i), height: nil)).width }; return CGSize(width: w, height: 10) }\n func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) { subviews[5].place(at: .zero, proposal: .unspecified) }\n}\n#Preview { L { Text(\"a\") } }",
        "import SwiftUI\nstruct L: Layout {\n func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize { fatalError() }\n func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {}\n}\nstruct V: View { var body: some View { L { L { L { Text(\"deep\") } } } } }\n#Preview { V() }",
        "import SwiftUI\n#Preview { ViewThatFits { } }",
        "import SwiftUI\n#Preview { Grid { GridRow { } ; GridRow { Text(\"a\").gridCellColumns(100000) } } }",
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
fn a_view_containing_itself_with_the_same_inputs_stops_at_once() {
    // Found by the fuzzer: each row of a 5-row `ForEach` contained the screen again, which
    // expanded 5^n times up to the node budget (seconds per frame).
    let src = r#"import SwiftUI
struct Screen: View {
    @State private var count = 0
    var body: some View {
        VStack {
            Text("Count \(count)")
            ForEach(0..<5) { _ in Screen() }
        }
    }
}
#Preview { Screen() }"#;
    let r = on_stack(|| session_on(src, se()).render());
    assert!(r.tree.nodes.len() < 100, "{} nodes", r.tree.nodes.len());
    let recursion: Vec<_> = r
        .diagnostics
        .iter()
        .filter(|d| d.code == "runtime.recursion")
        .collect();
    assert_eq!(recursion.len(), 1, "{:?}", r.diagnostics);
    assert!(recursion[0].message.contains("`Screen` contains itself"));
    assert_eq!(text_of(&r).iter().filter(|t| *t == "Count 0").count(), 1);

    // A recursive view whose inputs change (a tree, a countdown) is built to the end.
    let tree = r#"import SwiftUI
struct Level: View {
    let n: Int
    var body: some View {
        VStack {
            Text("Level \(n)")
            if n > 0 { Level(n: n - 1); Level(n: n - 1) }
        }
    }
}
#Preview { Level(n: 3) }"#;
    let r = on_stack(|| session_on(tree, se()).render());
    assert!(r.diagnostics.iter().all(|d| d.code != "runtime.recursion"));
    assert_eq!(text_of(&r).iter().filter(|t| *t == "Level 0").count(), 8);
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
    let (rendered, nodes, placeholders) = on_stack(|| {
        let mut count = 0;
        let (mut nodes, mut placeholders) = (0usize, 0usize);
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
                    if scheme == Scheme::Light && f.to_string_lossy().contains("corpus") {
                        nodes += r.tree.nodes.len();
                        placeholders += r
                            .tree
                            .nodes
                            .iter()
                            .filter(|n| matches!(n.draw, Draw::Placeholder { .. }))
                            .count();
                    }
                    count += 1;
                }
            }
        }
        (count, nodes, placeholders)
    });
    assert!(rendered >= 40, "only {rendered} previews rendered");
    // ROADMAP Stage 5 "Done when": corpus screens render with < 5 % placeholders.
    #[allow(clippy::cast_precision_loss)]
    let ratio = placeholders as f64 / nodes.max(1) as f64;
    assert!(
        ratio < 0.05,
        "{placeholders} placeholders over {nodes} nodes ({:.1} %)",
        ratio * 100.0
    );
}

/// The first node named `name`.
fn node<'a>(r: &'a Rendered, name: &str) -> Option<(usize, &'a ViewNode)> {
    r.tree
        .nodes
        .iter()
        .enumerate()
        .find(|(_, n)| n.name == name)
}

#[test]
fn scroll_views_scroll_and_clamp() {
    let source = r#"
import SwiftUI
struct S: View {
    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                ForEach(0..<40) { i in Text("Row \(i)").frame(height: 50) }
            }
        }
    }
}
#Preview { S() }
"#;
    on_stack(|| {
        let mut s = session_on(source, se());
        let r = s.render();
        let (i, sv) = node(&r, "ScrollView").unwrap();
        let id = sv.id.clone();
        let content = sv.children[0];
        let top = r.frames[content].y;
        assert_eq!(top, r.frames[i].y);
        assert!(s.scroll(&id, 0.0, 120.0));
        let r = s.render();
        assert_eq!(r.frames[content].y, top - 120.0);
        assert_eq!(s.scroll_offset(&id), (0.0, 120.0));
        // Clamped at the end of the content (2000 pt of rows in a shorter viewport).
        assert!(s.scroll(&id, 0.0, 1e9));
        let r = s.render();
        let view = r.frames[i];
        let max = 2000.0 - view.height;
        assert_eq!(s.scroll_offset(&id), (0.0, max));
        assert_eq!(r.frames[content].max_y(), view.max_y());
        // Cannot move further, nor sideways; unknown ids are refused.
        assert!(!s.scroll(&id, 0.0, 10.0));
        assert!(!s.scroll(&id, 30.0, 0.0));
        assert!(!s.scroll("no/such/scroll", 0.0, 10.0));
        assert!(s.scroll(&id, 0.0, -1e9));
        assert_eq!(s.scroll_offset(&id), (0.0, 0.0));
    });
}

#[test]
fn controls_render_without_placeholders() {
    let source = r#"
import SwiftUI
struct C: View {
    @State private var v = 0.25
    @State private var n = 2
    @State private var pick = "b"
    var body: some View {
        Form {
            Picker("Letter", selection: $pick) {
                Text("A").tag("a")
                Text("B").tag("b")
            }
            Slider(value: $v, in: 0...1)
            Stepper("N \(n)", value: $n, in: 0...2)
            ProgressView("Loading", value: 0.5)
            Gauge(value: 3, in: 0...4) { Text("G") }
            DatePicker("When", selection: .constant(Date()))
            ColorPicker("Tint", selection: .constant(Color.red))
            DisclosureGroup("More") { Text("Hidden") }
            Link("Site", destination: URL(string: "https://example.com")!)
            Menu("Actions") { Button("One") {} }
            ShareLink(item: "x")
            EditButton()
            TextEditor(text: .constant("Notes"))
        }
    }
}
#Preview { C() }
"#;
    let r = on_stack(|| session_on(source, se()).render());
    let placeholders: Vec<&str> = r
        .tree
        .nodes
        .iter()
        .filter_map(|n| match &n.draw {
            Draw::Placeholder { label, .. } => Some(label.as_str()),
            _ => None,
        })
        .collect();
    assert!(placeholders.is_empty(), "{placeholders:?}");
    let texts = text_of(&r);
    // The menu picker shows the selected option; the stepper sits at its upper bound.
    for t in [
        "Letter", "B", "N 2", "Loading", "When", "Tint", "More", "Site", "Actions", "Share",
        "Edit", "Notes",
    ] {
        assert!(texts.contains(&t.to_owned()), "{t} not in {texts:?}");
    }
    assert!(
        !texts.contains(&"Hidden".to_owned()),
        "collapsed disclosure group"
    );
    let slider = r.tree.nodes.iter().find_map(|n| match n.draw {
        Draw::Slider { fraction, .. } => Some(fraction),
        _ => None,
    });
    assert_eq!(slider, Some(0.25));
    let ring_or_bar = r.tree.nodes.iter().any(
        |n| matches!(n.draw, Draw::Progress { fraction, .. } if (fraction - 0.75).abs() < 1e-6),
    );
    assert!(ring_or_bar, "gauge at 3 of 0...4");
    assert!(r.diagnostics.iter().all(|d| d.severity != Severity::Error));
}

/// The options and pages of a `ForEach` are tagged with the identity of their element, or their
/// position in a range; an explicit `.tag` wins, and an identity of another type than the
/// selection selects nothing (iOS 18.6 Simulator, `ProbeTags` and `ProbePages`).
#[test]
fn views_of_a_for_each_are_tagged_with_their_identity() {
    let source = r#"
import SwiftUI
struct Crop: Identifiable, Hashable { let id: Int; let name: String }
struct V: View {
    let beds = ["North", "South"]
    let crops = [Crop(id: 1, name: "Basil"), Crop(id: 2, name: "Leek")]
    @State private var bed = "South"
    @State private var days = 3
    @State private var crop = 2
    @State private var level = 10
    @State private var whole = Crop(id: 1, name: "Basil")
    @State private var page = "South"
    var body: some View {
        VStack {
            Picker("Bed", selection: $bed) { ForEach(beds, id: \.self) { Text($0) } }
            Picker("Days", selection: $days) { ForEach(1..<5) { Text("\($0) days") } }
            Picker("Same days", selection: $days) {
                ForEach(1..<5, id: \.self) { Text("\($0) days") }
            }
            Picker("Crop", selection: $crop) { ForEach(crops) { Text($0.name) } }
            Picker("Level", selection: $level) {
                ForEach([1, 2], id: \.self) { Text("Level \($0)").tag($0 * 10) }
            }
            Picker("Section", selection: $bed) {
                Section("Outside") { ForEach(beds, id: \.self) { Text($0 + " bed") } }
            }
            Picker("Whole", selection: $whole) { ForEach(crops) { Text("Whole " + $0.name) } }
            TabView(selection: $page) { ForEach(beds, id: \.self) { Text("Page " + $0) } }
                .tabViewStyle(.page)
        }
    }
}
#Preview { V() }
"#;
    let r = on_stack(|| session_on(source, se()).render());
    let selections: Vec<&str> = r
        .tree
        .nodes
        .iter()
        .filter(|n| &*n.name == "Picker")
        .filter_map(|n| n.props.iter().find(|(k, _)| k == "selection"))
        .map(|(_, v)| v.as_str())
        .collect();
    let expected = [
        "\"South\"",
        "\"4 days\"",
        "\"3 days\"",
        "\"Leek\"",
        "\"Level 1\"",
        "\"South bed\"",
        "\"\"",
    ];
    assert_eq!(selections, expected);
    let texts = text_of(&r);
    assert!(texts.contains(&"Page South".to_owned()), "{texts:?}");
}

#[test]
fn custom_button_styles_call_make_body() {
    let source = r#"
import SwiftUI
struct Pill: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .padding(8)
            .background(Color.purple, in: Capsule())
            .opacity(configuration.isPressed ? 0.5 : 1)
    }
}
struct V: View {
    var body: some View {
        Button("Styled") {}
            .buttonStyle(Pill())
    }
}
#Preview { V() }
"#;
    let r = on_stack(|| session_on(source, se()).render());
    assert!(text_of(&r).contains(&"Styled".to_owned()));
    let capsule = r.tree.nodes.iter().any(|n| {
        matches!(
            &n.draw,
            Draw::Shape {
                shape: ShapeKind::Capsule,
                fill: Some(_),
                ..
            }
        )
    });
    assert!(capsule, "the style's background is drawn");
    assert!(node(&r, "Button").is_some_and(|(_, n)| n.tappable));
    // `isPressed` is false: no opacity wrapper dims the button.
    assert!(
        !r.tree
            .nodes
            .iter()
            .any(|n| matches!(n.draw, Draw::Opacity(o) if o < 1.0))
    );
}

#[test]
fn tab_views_show_the_selected_tab_and_a_tab_bar() {
    let source = r#"
import SwiftUI
struct T: View {
    @State private var tab = 2
    var body: some View {
        TabView(selection: $tab) {
            Tab("One", systemImage: "house", value: 1) { Text("first") }
            Tab("Two", systemImage: "star", value: 2) { Text("second") }
                .badge(5)
            Text("third")
                .tabItem { Label("Three", systemImage: "gear") }
                .tag(3)
        }
    }
}
#Preview { T() }
"#;
    let r = on_stack(|| session_on(source, se()).render());
    let texts = text_of(&r);
    assert!(texts.contains(&"second".to_owned()), "{texts:?}");
    assert!(!texts.contains(&"first".to_owned()));
    for t in ["One", "Two", "Three", "5"] {
        assert!(texts.contains(&t.to_owned()), "{t} not in {texts:?}");
    }
    let (i, _) = node(&r, "TabBar").unwrap();
    assert_eq!(r.frames[i].height, 49.0);
    // The selected tab uses the filled symbol variant.
    let symbols: Vec<&str> = r
        .tree
        .nodes
        .iter()
        .filter_map(|n| match &n.draw {
            Draw::Symbol { name, .. } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    assert!(symbols.contains(&"star.fill"), "{symbols:?}");
}

#[test]
fn list_styles_separators_and_row_options() {
    let source = r#"
import SwiftUI
struct L: View {
    var body: some View {
        List {
            Text("a")
            Text("b").listRowSeparator(.hidden)
            Text("c").badge(3)
            Text("d").listRowInsets(EdgeInsets(top: 0, leading: 40, bottom: 0, trailing: 0))
        }
        .listStyle(.plain)
    }
}
#Preview { L() }
"#;
    let r = on_stack(|| session_on(source, se()).render());
    let dividers = r
        .tree
        .nodes
        .iter()
        .filter(|n| matches!(n.draw, Draw::Divider(_)))
        .count();
    // Four rows: separators after a and c only (b hides the one below it).
    assert_eq!(dividers, 2);
    assert!(text_of(&r).contains(&"3".to_owned()));
    let d = r
        .tree
        .nodes
        .iter()
        .position(|n| matches!(&n.draw, Draw::Text(t) if t.text == "d"))
        .unwrap();
    assert_eq!(r.frames[d].x, 40.0);
    // Plain lists have no grouped cards.
    assert!(node(&r, "SectionBackground").is_none());
}

#[test]
fn symbols_are_mapped_approximated_or_reported() {
    let source = r#"
import SwiftUI
#Preview {
    HStack {
        Image(systemName: "heart.fill")
        Image(systemName: "person.crop.circle.badge.questionmark.fill")
        Image(systemName: "definitely.not.a.symbol")
    }
}
"#;
    let r = on_stack(|| session_on(source, se()).render());
    let codes: Vec<(&str, &str)> = r
        .diagnostics
        .iter()
        .filter(|d| d.code.starts_with("symbol."))
        .map(|d| (d.code, d.message.as_str()))
        .collect();
    assert_eq!(codes.len(), 2, "{codes:?}");
    assert!(codes.iter().any(|(c, m)| *c == "symbol.approximated"
        && m.contains("person.crop.circle.badge.questionmark.fill")
        && m.contains("person.crop.circle.fill")));
    assert!(
        codes
            .iter()
            .any(|(c, m)| *c == "symbol.unmapped" && m.contains("definitely.not.a.symbol"))
    );
    // Mapped glyphs are filled paths.
    assert!(r.list.items.iter().any(|i| matches!(
        i,
        swiftpeek_render::Item::Fill {
            shape: swiftpeek_render::Shape::Path(_),
            ..
        }
    )));
}

#[test]
fn device_frames_match_their_goldens() {
    let mut text = TextSystem::new();
    let mut failures = Vec::new();
    use swiftpeek_devices::Orientation::{Landscape, Portrait};
    for (name, scheme, orientation) in [
        ("iphone-16-pro", Scheme::Light, Portrait),
        ("iphone-se-3", Scheme::Dark, Portrait),
        ("iphone-16e", Scheme::Light, Portrait),
        ("iphone-16-pro", Scheme::Dark, Landscape),
        ("iphone-se-3", Scheme::Light, Landscape),
    ] {
        let device = swiftpeek_devices::by_id_oriented(name, orientation).unwrap();
        let id = if orientation == Landscape {
            format!("{name}-landscape")
        } else {
            name.to_owned()
        };
        let id = id.as_str();
        let g = bezel::geometry(device);
        // The screen sits inside the body, the body inside the image.
        assert!(
            g.screen.x > g.body.x && g.screen.max_x() < g.body.max_x(),
            "{id}"
        );
        assert!(
            g.screen.y > g.body.y && g.screen.max_y() < g.body.max_y(),
            "{id}"
        );
        assert!(
            g.body.max_x() < g.size.width && g.body.max_y() < g.size.height,
            "{id}"
        );
        let mut list = bezel::message_screen(
            device,
            scheme,
            "SwiftPeek",
            &["Drop a .swift file here"],
            &mut text,
        );
        bezel::banner(
            &mut list,
            device,
            "ContentView.swift:12:5: error: expected `}`",
            &mut text,
        );
        let screen = swiftpeek_render::rasterize(&list, 1.0);
        let framed = bezel::framed(&screen, device, 1.0);
        assert_eq!(
            (framed.width, framed.height),
            (g.size.width.ceil() as u32, g.size.height.ceil() as u32)
        );
        // The shadow has faded out before the edge of the image: no visible cut.
        let (w, h) = (framed.width as usize, framed.height as usize);
        let alpha = |x: usize, y: usize| framed.rgba[(y * w + x) * 4 + 3];
        let edge = (0..w)
            .flat_map(|x| [alpha(x, 0), alpha(x, h - 1)])
            .chain((0..h).flat_map(|y| [alpha(0, y), alpha(w - 1, y)]))
            .max();
        assert!(edge.is_some_and(|a| a <= 3), "{id}: {edge:?}");
        // A frame drawn once and used again gives the same pixels.
        let bezel = bezel::Bezel::new(device, 1.0);
        assert!(bezel.is_for(device, 1.0) && !bezel.is_for(device, 1.5));
        assert_eq!(bezel.around(&screen), framed, "{id}");
        assert_eq!(bezel.around(&screen), framed, "{id}: again");
        // Corners are transparent, the screen centre is the screen's own pixel.
        assert_eq!(framed.rgba[3], 0, "{id}");
        let (ox, oy) = bezel::screen_origin_px(device, 1.0);
        let (cx, cy) = (screen.width / 2, screen.height / 2);
        let s = ((cy * screen.width + cx) * 4) as usize;
        let d = (((oy + cy) * framed.width + ox + cx) * 4) as usize;
        assert_eq!(framed.rgba[d..d + 4], screen.rgba[s..s + 4], "{id}");
        if let Err(e) = check_golden(&format!("bezel/{id}"), &framed) {
            failures.push(e);
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn a_bezel_takes_any_screen() {
    let device = swiftpeek_devices::default_device();
    let bezel = bezel::Bezel::new(device, 0.5);
    let full = bezel.around(&Frame {
        width: 201,
        height: 437,
        rgba: [10, 20, 30, 255].repeat(201 * 437),
    });
    // A screen that is too small, too large, empty or cut short changes neither the size nor
    // the phone around it.
    for (width, height, bytes) in [
        (0, 0, 0),
        (3, 3, 36),
        (900, 900, 900 * 900 * 4),
        (201, 437, 50),
    ] {
        let f = bezel.around(&Frame {
            width,
            height,
            rgba: vec![255; bytes],
        });
        assert_eq!((f.width, f.height), (full.width, full.height));
        assert_eq!(f.rgba.len(), full.rgba.len());
        assert_eq!(
            f.rgba[..full.width as usize * 80],
            full.rgba[..full.width as usize * 80]
        );
    }
    // A scale that makes no sense is drawn at 1.
    let _ = bezel::Bezel::new(device, f32::NAN).around(&full);
}

#[test]
fn overlay_composites_straight_alpha() {
    let mut dst = Frame {
        width: 1,
        height: 1,
        rgba: vec![0, 0, 255, 255],
    };
    let top = Frame {
        width: 1,
        height: 1,
        rgba: vec![255, 0, 0, 128],
    };
    bezel::overlay(&mut dst, &top);
    assert_eq!(dst.rgba[3], 255);
    assert!((127..=129).contains(&dst.rgba[0]) && (126..=128).contains(&dst.rgba[2]));
}

#[test]
fn rasterization_can_be_left_to_the_client() {
    let src = "import SwiftUI\nstruct V: View {\n    @State var n = 0\n    var body: some View { Button(\"Count \\(n)\") { n += 1 } }\n}\n#Preview { V() }\n";
    let mut on = session_on(src, se());
    let mut off = session_on(src, se());
    off.set_rasterize(false);
    let a = on.render();
    let b = off.render();
    // Same display list, so the client's own rasterization gives the same pixels.
    assert_eq!(a.list, b.list);
    assert_eq!((b.frame.width, b.frame.height), (0, 0));
    assert!(b.frame.rgba.is_empty());
    assert_eq!(swiftpeek_render::rasterize(&b.list, 2.0), a.frame);
    // A render of an unchanged state gives an equal list; a change gives another one.
    assert_eq!(off.render().list, b.list);
    assert!(off.tap("Count 0"));
    assert_ne!(off.render().list, b.list);
}

#[test]
fn trimmed_circles_draw_arcs_from_the_rotated_start() {
    use crate::paint::arc_path;
    use swiftpeek_render::PathEl;
    let r = Rect::new(0.0, 0.0, 100.0, 100.0);
    let start = |els: &[PathEl]| match els.first() {
        Some(PathEl::MoveTo(p)) => (p.x, p.y),
        _ => (f32::NAN, f32::NAN),
    };
    let end = |els: &[PathEl]| match els.last() {
        Some(PathEl::CurveTo(_, _, p)) => (p.x, p.y),
        _ => (f32::NAN, f32::NAN),
    };
    // The whole outline: four quarters from the trailing point, clockwise (down first).
    let full = arc_path(r, 0.0, 1.0, 0);
    assert_eq!(full.len(), 5);
    assert_eq!(start(&full), (100.0, 50.0));
    assert_eq!(end(&full), (100.0, 50.0));
    // A quarter turned by three quarter turns (`rotationEffect(.degrees(-90))`): top → trailing.
    let q = arc_path(r, 0.0, 0.25, 3);
    assert_eq!((start(&q), end(&q)), ((50.0, 0.0), (100.0, 50.0)));
    // Half of the second quarter ends on the circle, at 135°.
    let h = arc_path(r, 0.25, 0.375, 0);
    assert_eq!(start(&h), (50.0, 100.0));
    let (x, y) = end(&h);
    let radius = ((x - 50.0).powi(2) + (y - 50.0).powi(2)).sqrt();
    assert!(
        (radius - 50.0).abs() < 0.1 && x < 50.0 && y > 50.0,
        "{x} {y}"
    );
    // Empty and reversed trims draw nothing.
    assert!(arc_path(r, 0.4, 0.4, 0).is_empty());
    // A trim of a trim is relative; rectangles keep their whole outline.
    let t = ShapeKind::Circle
        .trimmed(0.5, 1.0)
        .and_then(|a| a.trimmed(0.0, 0.5));
    assert!(matches!(t, Some(ShapeKind::Arc { from, to, .. }) if from == 0.5 && to == 0.75));
    assert_eq!(ShapeKind::Rect.trimmed(0.0, 0.5), None);
    assert!(matches!(
        ShapeKind::Ellipse.trimmed(0.8, 0.2),
        Some(ShapeKind::Arc { from, to, .. }) if from == 0.8 && to == 0.8
    ));
}

#[test]
fn a_progress_ring_is_drawn_from_the_top() {
    let source = r#"
import SwiftUI
struct V: View {
    var body: some View {
        ZStack {
            Circle()
                .trim(from: 0, to: 0.25)
                .stroke(Color.red, style: StrokeStyle(lineWidth: 20, lineCap: .round))
                .rotationEffect(.degrees(-90))
        }
        .frame(width: 200, height: 200)
    }
}
#Preview { V() }
"#;
    let r = on_stack(|| session_on(source, se()).render());
    let ring = r
        .tree
        .nodes
        .iter()
        .find_map(|n| match &n.draw {
            Draw::Shape { shape, .. } => Some(*shape),
            _ => None,
        })
        .unwrap();
    assert!(matches!(
        ring,
        ShapeKind::Arc {
            circle: true,
            turns: 3,
            round_caps: true,
            ..
        }
    ));
    let (_, f) = r
        .tree
        .nodes
        .iter()
        .zip(&r.frames)
        .find(|(n, _)| matches!(n.draw, Draw::Shape { .. }))
        .unwrap();
    // Pixels (2× on iPhone SE) on the ring: the top-right quarter is red, the others empty.
    let px = |x: f32, y: f32| {
        let (x, y) = ((x * 2.0) as usize, (y * 2.0) as usize);
        let i = (y * r.frame.width as usize + x) * 4;
        (r.frame.rgba[i], r.frame.rgba[i + 1], r.frame.rgba[i + 2])
    };
    let (cx, cy, rad) = (f.x + f.width / 2.0, f.y + f.height / 2.0, f.width / 2.0);
    let d = rad * std::f32::consts::FRAC_1_SQRT_2;
    let red = |c: (u8, u8, u8)| c.0 > 200 && c.1 < 80 && c.2 < 80;
    assert!(
        red(px(cx + d, cy - d)),
        "top-right {:?}",
        px(cx + d, cy - d)
    );
    assert!(!red(px(cx - d, cy - d)), "top-left");
    assert!(!red(px(cx + d, cy + d)), "bottom-right");
    // The round cap reaches a little before the start point at the top.
    assert!(red(px(cx - 4.0, cy - rad)), "round cap");
}

/// Found by the fuzzer: the rows of unknown values (never equal for the program) hid the recursion, and
/// the tree doubled at each level up to 50 000 nodes (53 s).
#[test]
fn a_view_that_contains_itself_is_found_behind_unknown_values() {
    let src = r#"import SwiftUI
struct Cart: View {
    @State private var lines = [Line(id: 2), Line(id: 3)]
    var body: some View {
        VStack { ForEach($lines) { $line in Cart() } }
    }
}
#Preview { Cart() }"#;
    let r = on_stack(|| session_on(src, se()).render());
    assert!(r.tree.nodes.len() < 100, "{} nodes", r.tree.nodes.len());
    assert!(r.diagnostics.iter().any(|d| d.code == "runtime.recursion"));
}

/// The inputs change at each level, so only the depth ends it: the rest of the tree is cut early.
#[test]
fn an_endless_view_with_changing_inputs_is_cut_early() {
    let src = r#"import SwiftUI
struct Level: View {
    let n: Int
    var body: some View {
        VStack { Text("a"); Level(n: n + 1); Level(n: n + 2) }
    }
}
#Preview { Level(n: 0) }"#;
    let r = on_stack(|| session_on(src, se()).render());
    assert!(r.tree.nodes.len() < 5_000, "{} nodes", r.tree.nodes.len());
    assert!(r.diagnostics.iter().any(|d| d.code == "view.too-large"));
}
