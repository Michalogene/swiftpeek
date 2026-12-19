//! Stage 6 interaction tests: navigation (path, value links, back), presentations (sheets,
//! alerts, dialogs, menus, `dismiss()`), tabs, text editing and focus, controls writing their
//! bindings, environment objects, `@AppStorage`, `onAppear` / `task` / `onChange`, virtual
//! time, scroll momentum and hit testing.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::float_cmp)]

use std::path::{Path, PathBuf};

use swiftpeek_index::{ProjectIndex, Severity};
use swiftpeek_layout::Point;
use swiftpeek_runtime::{Assets, Key, RenderOptions, Rendered, Session};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    swiftpeek_interp::on_large_stack(f).unwrap()
}

/// A session on preview 0 of corpus project `dir`, file `file`.
fn corpus(dir: &str, file: &str) -> Session {
    let mut index = ProjectIndex::new(repo().join("fixtures/corpus").join(dir));
    index.refresh();
    let assets = Assets::scan(index.root());
    Session::open(&index, file, 0, RenderOptions::default(), assets).unwrap()
}

/// A session on an in-memory file.
fn inline(source: &str) -> Session {
    let mut index = ProjectIndex::new(repo().join("target/inline"));
    index.set_file("Inline.swift", source);
    Session::open(
        &index,
        "Inline.swift",
        0,
        RenderOptions::default(),
        Assets::empty(),
    )
    .unwrap()
}

fn warnings(r: &Rendered) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity >= Severity::Warning)
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect()
}

#[test]
fn navigation_path_value_links_sheet_and_dismiss() {
    run(|| {
        let mut s = corpus("21_navigation_path", "RecipesView.swift");
        let r = s.render();
        assert!(r.shows_text("Recipes"));
        assert!(r.find("BackButton").is_none());
        // A value link appends to the path; its destination comes from
        // `navigationDestination(for:)`.
        assert!(s.tap("Miso Soup"));
        let r = s.render();
        assert_eq!(r.text("BackButton").as_deref(), Some("Recipes"));
        assert!(r.shows_text("Dashi"));
        // The root's toolbar belongs to the root screen.
        assert!(!r.shows_text("Home"));
        // A second level, then the toolbar button that empties the path.
        assert!(s.tap("Tofu"));
        let r = s.render();
        assert!(r.shows_text("All recipes with Tofu"));
        assert_eq!(r.text("BackButton").as_deref(), Some("Miso Soup"));
        assert!(s.navigate_back());
        assert!(s.render().shows_text("Dashi"));
        assert!(s.tap("Tofu"));
        s.render();
        assert!(s.navigate_back());
        s.render();
        assert!(s.navigate_back());
        let r = s.render();
        assert!(r.find("BackButton").is_none());
        assert!(r.shows_text("Shakshuka"));
        assert!(!s.navigate_back(), "nothing left to pop");
        // The sheet (`sheet(item:)`), its stepper and `dismiss()`.
        assert!(s.tap("Pesto Pasta"));
        s.render();
        assert!(s.tap("Edit"));
        let r = s.render();
        assert!(r.shows_text("Edit Pesto Pasta"), "{}", r.layout_dump());
        assert!(r.shows_text("20 minutes"));
        let inc = r.find("Stepper").unwrap();
        let f = r.frames[inc];
        // The increment half of the stepper control is at its trailing end.
        assert!(s.tap_at(Point::new(f.max_x() - 10.0, f.y + f.height / 2.0)));
        assert!(s.render().shows_text("25 minutes"));
        assert!(s.tap("Done"));
        let r = s.render();
        assert!(!r.shows_text("Edit Pesto Pasta"));
        assert!(r.shows_text("Basil"), "back on the detail screen");
        assert!(warnings(&r).is_empty(), "{:?}", warnings(&r));
    });
}

#[test]
fn alerts_dialogs_and_menus() {
    run(|| {
        let mut s = corpus("12_alerts_and_dialogs", "DocumentView.swift");
        s.render();
        // A two-button alert with a message.
        assert!(s.tap("square.and.arrow.up"));
        let r = s.render();
        assert!(r.shows_text("Sharing Unavailable"));
        assert!(r.shows_text("Connect to the internet and try again."));
        assert!(s.tap("OK"));
        assert!(!s.render().shows_text("Sharing Unavailable"));
        // The menu opens next to its button, then its item opens an alert with a field.
        assert!(s.tap("ellipsis.circle"));
        let r = s.render();
        assert!(r.shows_text("Rename") && r.shows_text("Delete"));
        assert!(s.tap("Rename"));
        let r = s.render();
        assert!(r.shows_text("Rename Document"));
        assert!(s.type_text(Some("TextField"), "Annual Report", true, false));
        assert!(s.tap("Rename"));
        let r = s.render();
        assert!(!r.shows_text("Rename Document"));
        assert!(r.shows_text("Annual Report"));
        // Tapping outside a menu closes it.
        assert!(s.tap("Menu"));
        s.render();
        assert!(s.tap("MenuDismiss"));
        assert!(!s.render().shows_text("Rename"));
        // The confirmation dialog, its title visible; Cancel closes it.
        assert!(s.tap("Menu"));
        s.render();
        assert!(s.tap("Delete"));
        let r = s.render();
        assert!(r.shows_text("Delete “Annual Report”?"));
        assert!(s.tap("Cancel"));
        assert!(!s.render().shows_text("Delete “Annual Report”?"));
        assert!(s.tap("Menu"));
        s.render();
        assert!(s.tap("Delete"));
        s.render();
        assert!(s.tap("Delete"));
        let r = s.render();
        assert!(r.shows_text("Document Deleted"));
        assert!(warnings(&r).is_empty(), "{:?}", warnings(&r));
    });
}

#[test]
fn tabs_switch_on_tap_with_and_without_a_binding() {
    run(|| {
        let mut s = inline(
            r#"
import SwiftUI
struct T: View {
    @State private var tab = 1
    var body: some View {
        TabView(selection: $tab) {
            Tab("One", systemImage: "house", value: 1) { Counter(name: "a") }
            Tab("Two", systemImage: "star", value: 2) { Text("second, tab \(tab)") }
        }
    }
}
struct Counter: View {
    let name: String
    @State private var n = 0
    var body: some View { Button("\(name) \(n)") { n += 1 } }
}
#Preview { T() }
"#,
        );
        s.render();
        assert!(s.tap("a 0"));
        assert!(s.render().shows_text("a 1"));
        assert!(s.tap("Two"));
        let r = s.render();
        assert!(r.shows_text("second, tab 2"));
        assert!(!r.shows_text("a 1"));
        // The hidden tab kept its state.
        assert!(s.tap("One"));
        assert!(s.render().shows_text("a 1"));

        let mut s = inline(
            r#"
import SwiftUI
struct T: View {
    var body: some View {
        TabView {
            Text("first").tabItem { Label("One", systemImage: "house") }
            Text("second").tabItem { Label("Two", systemImage: "star") }
        }
    }
}
#Preview { T() }
"#,
        );
        assert!(s.render().shows_text("first"));
        assert!(s.tap("Two"));
        let r = s.render();
        assert!(r.shows_text("second") && !r.shows_text("first"));
    });
}

#[test]
fn text_editing_focus_state_and_submit() {
    run(|| {
        let mut s = inline(
            r#"
import SwiftUI
struct F: View {
    enum Field { case name, email }
    @State private var name = ""
    @State private var email = ""
    @State private var submitted = 0
    @FocusState private var focus: Field?
    var body: some View {
        VStack {
            TextField("Name", text: $name)
                .focused($focus, equals: .name)
                .onSubmit { focus = .email }
            TextField("Email", text: $email)
                .focused($focus, equals: .email)
                .onSubmit { submitted += 1 }
            Text("focus \(focus == .name ? "name" : focus == .email ? "email" : "none")")
            Text("submitted \(submitted)")
            Button("Focus name") { focus = .name }
        }
    }
}
#Preview { F() }
"#,
        );
        s.render();
        assert_eq!(s.focused(), None);
        assert!(!s.type_text(None, "x", false, false), "nothing focused");
        assert!(s.tap("Name"));
        assert!(s.render().shows_text("focus name"));
        assert!(s.type_text(None, "Ada", false, false));
        assert!(s.key(Key::Left));
        assert!(s.key(Key::Backspace));
        assert!(s.type_text(None, "D", false, false));
        let r = s.render();
        assert!(
            r.shows_text("AD") && r.shows_text("a"),
            "{}",
            r.layout_dump()
        );
        // Return runs onSubmit, which moves the focus through the FocusState.
        assert!(s.key(Key::Return));
        let r = s.render();
        assert!(r.shows_text("focus email"), "{}", r.layout_dump());
        assert!(s.focused().is_some());
        assert!(s.type_text(None, "a@b.c", false, true));
        let r = s.render();
        assert!(r.shows_text("submitted 1") && r.shows_text("a@b.c"));
        assert!(r.shows_text("focus none"));
        // Writing the FocusState from code focuses the field.
        assert!(s.tap("Focus name"));
        let r = s.render();
        assert!(r.shows_text("focus name"));
        assert!(s.focused().is_some());
        assert!(s.key(Key::Escape));
        assert!(s.render().shows_text("focus none"));
    });
}

#[test]
fn controls_write_their_bindings() {
    run(|| {
        let mut s = inline(
            r#"
import SwiftUI
struct C: View {
    @State private var on = false
    @State private var flavor = "Vanilla"
    @State private var size = 1
    @State private var volume = 0.0
    @State private var open = false
    var body: some View {
        VStack {
            Toggle("Wifi", isOn: $on)
            Text(on ? "on" : "off")
            Picker("Size", selection: $size) {
                Text("S").tag(0)
                Text("M").tag(1)
                Text("L").tag(2)
            }
            .pickerStyle(.segmented)
            Text("size \(size)")
            Picker("Flavor", selection: $flavor) {
                Text("Vanilla").tag("Vanilla")
                Text("Chocolate").tag("Chocolate")
            }
            Text("flavor \(flavor)")
            Slider(value: $volume, in: 0...10, step: 1)
            Text("volume \(Int(volume))")
            DisclosureGroup("More", isExpanded: $open) { Text("hidden content") }
        }
    }
}
#Preview { C() }
"#,
        );
        s.render();
        assert!(s.tap("Wifi"));
        assert!(s.render().shows_text("on"));
        assert!(s.tap("L"));
        assert!(s.render().shows_text("size 2"));
        // A menu-style picker (its value outside a list) opens a menu of its options.
        assert!(s.tap("Vanilla"));
        let r = s.render();
        assert!(r.shows_text("Chocolate"));
        assert!(s.tap("Chocolate"));
        let r = s.render();
        assert!(r.shows_text("flavor Chocolate"));
        assert!(r.find("MenuItem").is_none(), "the menu closed");
        // The slider takes the value under the finger.
        let r = s.render();
        let track = r.frame_of("Slider").unwrap();
        assert!(s.tap_at(Point::new(
            track.max_x() - 1.0,
            track.y + track.height / 2.0
        )));
        assert!(s.render().shows_text("volume 10"));
        assert!(!s.render().shows_text("hidden content"));
        assert!(s.tap("More"));
        assert!(s.render().shows_text("hidden content"));
    });
}

#[test]
fn environment_objects_state_objects_and_app_storage() {
    run(|| {
        let mut s = inline(
            r#"
import SwiftUI
final class Session: ObservableObject {
    @Published var count = 0
}
@Observable final class Prefs {
    var name = "Ada"
}
struct Root: View {
    @StateObject private var session = Session()
    @State private var prefs = Prefs()
    var body: some View {
        VStack {
            Child()
            Other()
            Shared(label: "first")
            Shared(label: "second")
        }
        .environmentObject(session)
        .environment(prefs)
    }
}
struct Child: View {
    @EnvironmentObject var session: Session
    var body: some View {
        Button("count \(session.count)") { session.count += 1 }
    }
}
struct Other: View {
    @Environment(Prefs.self) private var prefs
    var body: some View { Text("name \(prefs.name)") }
}
struct Shared: View {
    let label: String
    @AppStorage("volume") private var volume = 1
    var body: some View { Button("\(label) \(volume)") { volume += 1 } }
}
#Preview { Root() }
"#,
        );
        let r = s.render();
        assert!(warnings(&r).is_empty(), "{:?}", warnings(&r));
        assert!(r.shows_text("name Ada"));
        assert!(s.tap("count 0"));
        assert!(s.render().shows_text("count 1"));
        assert!(s.tap("count 1"));
        assert!(s.render().shows_text("count 2"), "the StateObject lives on");
        assert!(s.tap("first 1"));
        let r = s.render();
        assert!(r.shows_text("first 2") && r.shows_text("second 2"));

        // A missing object is a warning, not a crash.
        let mut s = inline(
            r#"
import SwiftUI
final class Session: ObservableObject { @Published var count = 0 }
struct Child: View {
    @EnvironmentObject var session: Session
    var body: some View { Text("count \(session.count)") }
}
#Preview { Child() }
"#,
        );
        let r = s.render();
        assert!(
            r.diagnostics
                .iter()
                .any(|d| d.code == "runtime.missing-environment-object")
        );
    });
}

#[test]
fn appear_task_change_and_virtual_time() {
    run(|| {
        let mut s = inline(
            r#"
import SwiftUI
struct V: View {
    @State private var appeared = 0
    @State private var loaded = "loading"
    @State private var value = 0
    @State private var changes = 0
    @State private var later = "no"
    var body: some View {
        VStack {
            Text("appeared \(appeared)")
            Text(loaded)
            Button("value \(value)") { value += 1 }
            Text("changes \(changes)")
            Text("later \(later)")
            Button("Schedule") {
                DispatchQueue.main.asyncAfter(deadline: .now() + 2) { later = "yes" }
            }
        }
        .onAppear { appeared += 1 }
        .task {
            try? await Task.sleep(for: .seconds(1))
            loaded = "loaded"
        }
        .onChange(of: value) { old, new in changes += new - old }
    }
}
#Preview { V() }
"#,
        );
        let r = s.render();
        assert!(r.shows_text("appeared 1"));
        assert!(r.shows_text("loaded"), "the task ran on the virtual clock");
        let t0 = s.clock_ms();
        assert!(t0 >= 1000.0);
        assert!(s.tap("value 0"));
        let r = s.render();
        assert!(r.shows_text("changes 1") && r.shows_text("appeared 1"));
        assert!(s.tap("Schedule"));
        assert!(s.render().shows_text("later no"));
        s.advance(1000.0);
        assert!(s.render().shows_text("later no"));
        s.advance(1000.0);
        assert!(s.render().shows_text("later yes"));
        // Same steps, same results.
        let mut again = inline(
            r#"
import SwiftUI
struct V: View {
    @State private var n = 0
    var body: some View { Text("n \(n)").task { n += 1 } }
}
#Preview { V() }
"#,
        );
        assert!(again.render().shows_text("n 1"));
    });
}

#[test]
fn scroll_momentum_and_clipped_hit_testing() {
    run(|| {
        let mut s = inline(
            r#"
import SwiftUI
struct S: View {
    @State private var tapped = "none"
    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                VStack(spacing: 0) {
                    ForEach(0..<40) { i in
                        Button("Row \(i)") { tapped = "row \(i)" }
                            .frame(height: 44)
                    }
                }
            }
            .frame(height: 200)
            Button("Below") { tapped = "below" }
                .frame(height: 44)
            Text("tapped \(tapped)")
        }
    }
}
#Preview { S() }
"#,
        );
        let r = s.render();
        let below = r.frame_of("Below").unwrap();
        let scroll = r.frame_of("ScrollView").unwrap();
        // Row 5 is laid out below the scroll view's clip, under the frame of "Below": a tap
        // there, outside the button's label, reaches nothing.
        let cx = below.x + below.width / 2.0;
        assert!(!s.tap_at(Point::new(cx, below.max_y() + 7.0)));
        assert!(s.render().shows_text("tapped none"));
        assert!(s.tap_at(Point::new(cx, below.y + below.height / 2.0)));
        assert!(s.render().shows_text("tapped below"));
        // Drag, then fling with momentum on the virtual clock.
        let mid = Point::new(scroll.x + scroll.width / 2.0, scroll.y + 150.0);
        assert!(s.drag(mid, Point::new(mid.x, mid.y - 100.0)));
        let id = r.tree.nodes[r.find("ScrollView").unwrap()].id.clone();
        assert_eq!(s.scroll_offset(&id).1, 100.0);
        s.render();
        assert!(s.fling(mid, 0.0, 1000.0));
        s.advance(100.0);
        let a = s.scroll_offset(&id).1;
        assert!(a > 100.0 && a < 200.0, "{a}");
        s.advance(5000.0);
        let b = s.scroll_offset(&id).1;
        assert!(b > a, "{a} {b}");
        s.advance(1000.0);
        assert_eq!(s.scroll_offset(&id).1, b, "momentum stopped");
        let r = s.render();
        // A row inside the viewport reacts to a tap; rows scrolled out of it are clipped.
        let (label, f) = r
            .visible()
            .into_iter()
            .filter_map(|i| {
                let t = r.text_of(i);
                let f = r.frames[i];
                (r.tree.nodes[i].name == "Text"
                    && t.starts_with("Row ")
                    && f.y >= scroll.y
                    && f.max_y() <= scroll.max_y())
                .then_some((t, f))
            })
            .next()
            .unwrap();
        assert!(s.tap_at(Point::new(f.x + f.width / 2.0, f.y + f.height / 2.0)));
        let r = s.render();
        assert!(
            r.shows_text(&format!("tapped {}", label.to_lowercase())),
            "{label}"
        );
    });
}

#[test]
fn searchable_field_writes_its_binding() {
    run(|| {
        let mut s = inline(
            r#"
import SwiftUI
struct L: View {
    @State private var query = ""
    let names = ["Ada", "Alan", "Grace"]
    var filtered: [String] { query.isEmpty ? names : names.filter { $0.contains(query) } }
    var body: some View {
        NavigationStack {
            List(filtered, id: \.self) { Text($0) }
                .navigationTitle("People")
                .searchable(text: $query, prompt: "Find")
        }
    }
}
#Preview { L() }
"#,
        );
        let r = s.render();
        assert!(r.shows_text("Grace"));
        assert!(s.type_text(Some("Find"), "Al", false, false));
        let r = s.render();
        assert!(r.shows_text("Alan") && !r.shows_text("Grace"));
    });
}

#[test]
fn whole_corpus_survives_tapping_everything() {
    run(|| {
        let dir = repo().join("fixtures/corpus");
        let mut projects: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        projects.sort();
        for p in projects {
            let mut index = ProjectIndex::new(&p);
            index.refresh();
            let keys: Vec<String> = index
                .files()
                .map(|f| f.key.clone())
                .filter(|k| index.previews_in(k).next().is_some())
                .collect();
            for key in keys {
                let Some(mut s) =
                    Session::open(&index, &key, 0, RenderOptions::default(), Assets::empty())
                else {
                    continue;
                };
                let r = s.render();
                let ids: Vec<String> = r
                    .visible()
                    .into_iter()
                    .filter(|&i| r.tree.nodes[i].tappable)
                    .map(|i| r.tree.nodes[i].id.clone())
                    .take(40)
                    .collect();
                for id in ids {
                    s.tap(&id);
                    s.render();
                    s.navigate_back();
                    s.render();
                }
                s.settle();
                s.render();
            }
        }
    });
}

#[test]
fn bindable_bindings_and_with_animation() {
    run(|| {
        let mut s = inline(
            r#"
import SwiftUI
@Observable final class M { var name = "a"; var on = false }
struct Editor: View {
    @Bindable var m: M
    var body: some View {
        VStack {
            TextField("Name", text: $m.name)
            Toggle("On", isOn: $m.on)
        }
    }
}
struct Counter: View {
    @Binding var n: Int
    var body: some View { Button("inc") { withAnimation(.spring) { n += 1 } } }
}
struct Root: View {
    @State private var m = M()
    @State private var n = 0
    var body: some View {
        VStack {
            Editor(m: m)
            Text("name \(m.name) \(m.on ? "on" : "off")")
            Counter(n: $n)
            Text("n \(n)")
        }
    }
}
#Preview { Root() }
"#,
        );
        s.render();
        assert!(s.type_text(Some("TextField"), "bc", false, false));
        assert!(s.tap("On"));
        let r = s.render();
        assert!(r.shows_text("name abc on"), "{}", r.layout_dump());
        assert!(s.tap("inc"));
        assert!(s.render().shows_text("n 1"));
    });
}

#[test]
fn push_and_sheet_transitions_run_on_the_virtual_clock() {
    run(|| {
        let mut s = inline(
            r#"
import SwiftUI
struct Root: View {
    @State private var show = false
    var body: some View {
        NavigationStack {
            VStack {
                NavigationLink("Next") { Text("second screen") }
                Button("Sheet") { show = true }
            }
            .navigationTitle("Home")
            .sheet(isPresented: $show) { Text("in the sheet") }
        }
    }
}
#Preview { Root() }
"#,
        );
        s.set_animations(true);
        s.render();
        let in_transition = |r: &Rendered| {
            r.visible()
                .into_iter()
                .any(|i| r.tree.nodes[i].id.ends_with("/transition"))
        };
        assert!(s.tap("Next"));
        let r = s.render();
        assert!(in_transition(&r), "the push starts");
        assert!(r.shows_text("second screen") && r.shows_text("Home"));
        s.advance(200.0);
        assert!(in_transition(&s.render()));
        s.advance(200.0);
        let r = s.render();
        assert!(!in_transition(&r), "the push ended");
        assert!(!r.shows_text("Home") || r.text("BackButton").as_deref() == Some("Home"));
        // Popping is immediate.
        assert!(s.navigate_back());
        let r = s.render();
        assert!(!in_transition(&r) && !r.shows_text("second screen"));
        // The sheet slides up: it starts below the screen.
        assert!(s.tap("Sheet"));
        let r = s.render();
        let start = r.frame_of("in the sheet").unwrap().y;
        s.settle();
        let end = s.render().frame_of("in the sheet").unwrap().y;
        assert!(start > end, "{start} {end}");
        assert!(s.navigate_back());
        assert!(!s.render().shows_text("in the sheet"));
    });
}

#[test]
fn pushing_a_screen_resigns_the_focused_field() {
    run(|| {
        let mut s = inline(
            r#"
import SwiftUI
struct Root: View {
    @State private var draft = ""
    @FocusState private var focused: Bool
    var body: some View {
        NavigationStack {
            VStack {
                TextField("Title", text: $draft).focused($focused)
                Text(focused ? "focused" : "not focused")
                NavigationLink("Next") { Text("second screen") }
            }
            .navigationTitle("Home")
        }
    }
}
#Preview { Root() }
"#,
        );
        s.render();
        assert!(s.tap("Title"));
        assert!(s.type_text(None, "abc", false, false));
        assert!(s.render().shows_text("focused"));
        assert!(s.tap("Next"));
        let r = s.render();
        assert!(r.shows_text("second screen"));
        assert_eq!(s.focused(), None);
        // Typing goes nowhere, and Escape goes back (the field no longer takes it).
        assert!(!s.type_text(None, "x", false, false));
        assert!(s.key(Key::Escape));
        let r = s.render();
        assert!(!r.shows_text("second screen") && r.shows_text("not focused"));
        assert!(r.shows_text("abc"));
    });
}

#[test]
fn presenting_a_sheet_or_alert_resigns_the_focused_field() {
    run(|| {
        let mut s = inline(
            r#"
import SwiftUI
struct Root: View {
    @State private var draft = ""
    @State private var showSheet = false
    @State private var showAlert = false
    @FocusState private var focused: Bool
    var body: some View {
        VStack {
            TextField("Title", text: $draft).focused($focused)
            Text(focused ? "focused" : "not focused")
            Button("Sheet") { showSheet = true }
            Button("Alert") { showAlert = true }
        }
        .sheet(isPresented: $showSheet) {
            SheetBody()
        }
        .alert("Saved", isPresented: $showAlert) {
            Button("OK") { }
        }
    }
}
struct SheetBody: View {
    @State private var note = ""
    @FocusState private var noteFocused: Bool
    var body: some View {
        VStack {
            Text("in the sheet")
            TextField("Note", text: $note).focused($noteFocused)
            Text(noteFocused ? "note focused" : "note idle")
        }
        .onAppear { noteFocused = true }
    }
}
#Preview { Root() }
"#,
        );
        s.render();
        assert!(s.tap("Title"));
        assert!(s.type_text(None, "abc", false, false));
        assert!(s.render().shows_text("focused"));
        // A sheet: the field underneath resigns; the sheet's own field takes the focus.
        assert!(s.tap("Sheet"));
        s.settle();
        let r = s.render();
        assert!(r.shows_text("in the sheet"));
        assert!(
            r.shows_text("note focused"),
            "the sheet focuses its own field"
        );
        assert!(s.type_text(None, "n", false, false));
        assert!(s.key(Key::Escape), "Escape ends editing in the sheet");
        assert!(s.navigate_back());
        let r = s.render();
        assert!(!r.shows_text("in the sheet"));
        assert!(r.shows_text("not focused") && r.shows_text("abc"));
        // An alert: the field resigns, typing goes nowhere (the field now shows its text, not
        // its placeholder).
        assert!(s.tap("abc"));
        assert!(s.render().shows_text("focused"));
        assert!(s.tap("Alert"));
        let r = s.render();
        assert!(r.shows_text("Saved"));
        assert_eq!(s.focused(), None);
        assert!(!s.type_text(None, "x", false, false));
        assert!(s.render().shows_text("not focused"));
    });
}

#[test]
fn state_inside_a_project_property_wrapper_persists() {
    run(|| {
        let mut s = inline(
            r#"
import SwiftUI
@propertyWrapper struct Draft: DynamicProperty {
    @State private var stored: Int
    init(wrappedValue: Int) { _stored = State(initialValue: wrappedValue) }
    var wrappedValue: Int { get { stored } nonmutating set { stored = min(newValue, 2) } }
    var projectedValue: Binding<Int> { $stored }
}
struct Counter: View {
    @Draft var count = 0
    var body: some View { Button("count \(count)") { count += 1 } }
}
struct Parent: View {
    @State private var taps = 0
    var body: some View { VStack { Counter(); Button("taps \(taps)") { taps += 1 } } }
}
#Preview { Parent() }
"#,
        );
        s.render();
        for expected in ["count 1", "count 2", "count 2"] {
            assert!(s.tap("count"));
            assert!(s.render().shows_text(expected));
        }
        // Re-evaluating the parent keeps the state of the wrapper.
        assert!(s.tap("taps"));
        let r = s.render();
        assert!(r.shows_text("taps 1") && r.shows_text("count 2"));
        assert!(warnings(&r).is_empty());
    });
}

#[test]
fn a_diagnostic_is_never_shown_as_text() {
    run(|| {
        let mut s = inline(
            r#"
import SwiftUI
struct Screen: View {
    let title: String = Unknown().name
    var body: some View {
        VStack {
            Text(title)
            Text("Hello \(title)!")
            Text("Total " + Unknown().x)
            Label(Unknown().label, systemImage: "star")
            Button(title) {}
            Text([title, "b"].joined(separator: ", "))
        }
        .navigationTitle(title)
    }
}
#Preview { NavigationStack { Screen() } }
"#,
        );
        let r = s.render();
        assert!(
            r.shows_text("Hello …!"),
            "{}",
            r.ui_tree_json(&RenderOptions::default())
        );
        assert!(r.shows_text("…, b"));
        assert!(
            !r.ui_tree_json(&RenderOptions::default())
                .contains("in scope"),
            "{}",
            r.ui_tree_json(&RenderOptions::default())
        );
        assert!(
            r.diagnostics
                .iter()
                .any(|d| d.message.contains("`Unknown`"))
        );
    });
}

/// What a real app does on an offline device (Stage 18a): the request fails, its error text is
/// shown, and the work given to the queues runs.
#[test]
fn services_run_offline_in_a_view() {
    run(|| {
        let mut s = inline(
            r#"
import SwiftUI
import OSLog

extension Logger { static let net = Logger(subsystem: "s", category: "net") }

@Observable final class Store {
    var items: [String] = []
    var error = ""
    private let lock = NSLock()
    func load() async {
        do {
            let (data, response) = try await URLSession.shared.data(from: URL(string: "https://api.x/y")!)
            guard (response as? HTTPURLResponse)?.statusCode == 200 else { throw URLError(.badServerResponse) }
            items = try JSONDecoder().decode([String].self, from: data)
        } catch {
            Logger.net.error("failed \(error.localizedDescription, privacy: .public)")
            lock.withLock { self.error = error.localizedDescription }
        }
    }
}

struct ContentView: View {
    @State var store = Store()
    @State var log = ""
    static let dates: DateFormatter = { let f = DateFormatter(); f.dateStyle = .long; return f }()
    var body: some View {
        VStack {
            Text(store.error)
            Text("log " + log)
            Text(Date.now, formatter: Self.dates)
            Text(Measurement(value: 12, unit: UnitLength.kilometers), format: .measurement(width: .abbreviated, usage: .asProvided))
        }
        .task { await store.load() }
        .task { let v = await MainActor.run { 5 }; log += "\(v)" }
        .onAppear {
            DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(30)) { log += "b" }
            DispatchQueue.main.async(execute: DispatchWorkItem { log += "a" })
            let group = DispatchGroup()
            group.notify(queue: .main) { log += "g" }
            URLSession.shared.dataTask(with: URL(string: "https://x")!) { data, _, error in
                if data == nil, error != nil { log += "n" }
            }.resume()
        }
        .onReceive(NotificationCenter.default.publisher(for: .init("a"))) { _ in }
        .onReceive(Timer.publish(every: 1, on: .main, in: .common).autoconnect()) { _ in }
    }
}
#Preview { ContentView() }
"#,
        );
        s.render();
        s.advance(100.0);
        let r = s.render();
        assert!(warnings(&r).is_empty(), "{:?}", warnings(&r));
        assert!(r.shows_text("The Internet connection appears to be offline."));
        assert!(r.shows_text("June 9, 2025"));
        assert!(r.shows_text("12 km"));
        assert!(r.shows_text("log 5agnb"), "{:?}", r.tree);
    });
}

/// `Bundle.main.url(forResource:)` then `Data(contentsOf:)`: the file of the project is read.
#[test]
fn bundle_resources_are_decoded() {
    run(|| {
        let dir = repo().join("target/inline-resources");
        std::fs::create_dir_all(dir.join("Data")).unwrap();
        std::fs::write(
            dir.join("Data/seed.json"),
            r#"[{"name": "Ann"}, {"name": "Bo"}]"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("App.swift"),
            r#"
import SwiftUI
struct Person: Codable { let name: String }
func load<T: Decodable>(_ file: String) -> T {
    guard let url = Bundle.main.url(forResource: file, withExtension: nil) else { fatalError("no \(file)") }
    do {
        return try JSONDecoder().decode(T.self, from: Data(contentsOf: url))
    } catch {
        fatalError("\(error)")
    }
}
let people: [Person] = load("seed.json")
#Preview { VStack { ForEach(people, id: \.name) { Text($0.name) } } }
"#,
        )
        .unwrap();
        let mut index = ProjectIndex::new(&dir);
        index.refresh();
        let assets = Assets::scan(index.root());
        let mut s =
            Session::open(&index, "App.swift", 0, RenderOptions::default(), assets).unwrap();
        let r = s.render();
        assert!(warnings(&r).is_empty(), "{:?}", warnings(&r));
        assert!(r.shows_text("Ann") && r.shows_text("Bo"));
    });
}

/// Closures made in the `init` of a class keep the object, and `nanoseconds:` gives a type to
/// `.seconds(_:)` helpers of the project.
#[test]
fn work_started_in_the_initializer_of_a_model_keeps_its_object() {
    run(|| {
        let mut s = inline(
            r#"
import SwiftUI
extension UInt64 { static func of(_ s: Double) -> UInt64 { UInt64(s * 1e9) } }
final class Model: ObservableObject {
    @Published var n = 1
    init() {
        Task {
            try? await Task.sleep(nanoseconds: .of(0.5))
            self.n += 1
        }
    }
}
struct Screen: View {
    @StateObject var model = Model()
    var body: some View { Text("n \(model.n)") }
}
#Preview { Screen() }
"#,
        );
        assert!(s.render().shows_text("n 2"));
    });
}
