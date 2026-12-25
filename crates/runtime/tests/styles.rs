//! Styled text and controls drawn by the styles of a project (Stage 24, ADR-0037).

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use swiftpeek_index::{ProjectIndex, Severity};
use swiftpeek_layout::Rect;
use swiftpeek_runtime::{Assets, Draw, RenderOptions, Rendered, Session};

/// Runs `f` on a session of the body `body` with the declarations `decls`.
fn with<T: Send>(decls: &str, body: &str, f: impl FnOnce(&mut Session) -> T + Send) -> T {
    let source = format!(
        "import SwiftUI\n{decls}\nstruct V: View {{\n@State var on = false\n@State var open = false\nvar body: some View {{\nVStack {{\n{body}\n}}\n}}\n}}\n#Preview {{ V() }}\n"
    );
    swiftpeek_interp::on_large_stack(move || {
        let mut index = ProjectIndex::new("in-memory");
        index.set_file("V.swift", &source);
        let options = RenderOptions::default();
        let mut s = Session::open(&index, "V.swift", 0, options, Assets::empty()).unwrap();
        f(&mut s)
    })
    .unwrap()
}

fn clean(r: &Rendered) {
    let warnings: Vec<String> = (r.diagnostics.iter())
        .filter(|d| d.severity >= Severity::Warning)
        .map(ToString::to_string)
        .collect();
    assert!(warnings.is_empty(), "{warnings:#?}");
}

/// The text `s` and how many runs of different styles it has.
#[track_caller]
fn runs(r: &Rendered, s: &str) -> usize {
    (r.tree.nodes.iter())
        .find_map(|n| match &n.draw {
            Draw::Text(t) if t.text == s => Some(t.runs.len()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no text {s:?}:\n{}", r.layout_dump()))
}

#[track_caller]
fn frame(r: &Rendered, name: &str) -> Rect {
    let i = (r.tree.nodes.iter())
        .position(|n| n.name == name)
        .unwrap_or_else(|| panic!("no {name}:\n{}", r.layout_dump()));
    r.frames[i]
}

#[test]
fn markdown_is_read_in_literals_and_keys_only() {
    let body = r#"
let plain = "Use **bold**"
Text("Hello **bold** and *it*")
Text(plain)
Text(LocalizedStringKey(plain + "!"))
Text(verbatim: "**raw**")
Text("**All bold**")
Text("5 * 3 * 2 and snake_case_name")
Text("^[\(3) message](inflect: true)")
Button("Tap **me**") { }
"#;
    with("", body, |s| {
        let r = s.render();
        clean(&r);
        assert_eq!(runs(&r, "Hello bold and it"), 4);
        assert_eq!(runs(&r, "Use **bold**"), 0);
        assert_eq!(runs(&r, "Use bold!"), 3);
        assert_eq!(runs(&r, "**raw**"), 0);
        // One style for the whole text: an ordinary text.
        assert_eq!(runs(&r, "All bold"), 0);
        assert_eq!(runs(&r, "5 * 3 * 2 and snake_case_name"), 0);
        assert_eq!(runs(&r, "3 messages"), 0);
        assert_eq!(runs(&r, "Tap me"), 2);
    });
}

#[test]
fn texts_in_a_text_keep_their_styles() {
    let body = r#"
Text("\(Text("54").font(.title).bold()) \(Text("bpm").foregroundStyle(.secondary))")
Text("June ").bold() + Text("2025").foregroundColor(.red)
Text(parts)
"#;
    let decls = r#"
var parts: AttributedString {
    var a = AttributedString("Read the terms")
    if let r = a.range(of: "terms") { a[r].foregroundColor = .orange; a[r].underlineStyle = .single }
    return a
}
"#;
    with(decls, body, |s| {
        let r = s.render();
        clean(&r);
        assert!(runs(&r, "54 bpm") >= 2);
        assert_eq!(runs(&r, "June 2025"), 2);
        assert_eq!(runs(&r, "Read the terms"), 2);
        // No private character reaches the tree.
        let dump = r.layout_dump();
        assert!(
            !dump
                .chars()
                .any(|c| ('\u{E000}'..='\u{F8FF}').contains(&c) || c >= '\u{F0000}'),
            "{dump}"
        );
    });
}

const STYLES: &str = r#"
struct Check: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        Button { configuration.isOn.toggle() } label: {
            HStack { Text(configuration.isOn ? "yes" : "no"); configuration.label }
        }
    }
}
struct Fold: DisclosureGroupStyle {
    func makeBody(configuration: Configuration) -> some View {
        Button { configuration.isExpanded.toggle() } label: { configuration.label }
        if configuration.isExpanded { configuration.content }
    }
}
struct Ring: ProgressViewStyle {
    @Environment(\.isEnabled) var enabled
    func makeBody(configuration: Configuration) -> some View {
        Text("\(Int((configuration.fractionCompleted ?? 0) * 100)) of 100 \(enabled ? "on" : "off")")
        configuration.label
    }
}
struct Tinted: ProgressViewStyle {
    func makeBody(configuration: Configuration) -> some View { ProgressView(configuration).tint(.red) }
}
struct Column: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        VStack { configuration.icon; configuration.title }
    }
}
struct Boxed: TextFieldStyle {
    func _body(configuration: TextField<Self._Label>) -> some View { configuration.padding(12) }
}
"#;

#[test]
fn styles_of_the_project_draw_controls_and_write_their_bindings() {
    let body = r#"
Toggle("Milk", isOn: $on).toggleStyle(Check())
DisclosureGroup("More", isExpanded: $open) { Text("inside") }.disclosureGroupStyle(Fold())
Text(on ? "bought" : "missing")
"#;
    with(STYLES, body, |s| {
        let r = s.render();
        clean(&r);
        assert!(r.shows_text("no") && r.shows_text("missing") && !r.shows_text("inside"));
        assert!(s.tap("Milk"));
        assert!(s.tap("More"));
        let r = s.render();
        assert!(r.shows_text("yes") && r.shows_text("bought") && r.shows_text("inside"));
    });
}

#[test]
fn styles_receive_their_configuration_and_can_draw_the_system_control() {
    let body = r#"
ProgressView("Load", value: 30, total: 60).progressViewStyle(Ring()).disabled(true)
ProgressView(value: 0.5).progressViewStyle(Tinted())
Label("Home", systemImage: "house").labelStyle(Column())
Label("Plain", systemImage: "star")
TextField("Name", text: .constant("")).textFieldStyle(Boxed())
Group { Label("Inherited", systemImage: "house") }.labelStyle(Column())
"#;
    with(STYLES, body, |s| {
        let r = s.render();
        clean(&r);
        for t in ["50 of 100 off", "Load", "Home", "Name", "Inherited"] {
            assert!(r.shows_text(t), "{t:?}:\n{}", r.layout_dump());
        }
        let dump = r.layout_dump();
        assert!(
            dump.contains("ProgressBar") || dump.contains("Progress"),
            "{dump}"
        );
    });
}

#[test]
fn a_divider_crosses_its_stack_through_modifiers() {
    let body =
        r"HStack { Color.red; Divider().frame(height: 24); Color.blue; Divider().padding(4) }";
    with("", body, |s| {
        let r = s.render();
        let d = frame(&r, "Divider");
        assert!(d.width < 1.5 && (d.height - 24.0).abs() < 0.5, "{d:?}");
        let vertical = (r.tree.nodes.iter().zip(&r.frames))
            .filter(|(n, f)| n.name == "Divider" && f.width < 1.5);
        assert_eq!(vertical.count(), 2);
    });
}

#[test]
fn a_switch_without_label_is_as_wide_as_the_switch() {
    let body = r#"HStack { Text("Wi-Fi"); Toggle("Wi-Fi", isOn: $on).labelsHidden() }"#;
    with("", body, |s| {
        let r = s.render();
        assert_eq!(frame(&r, "Toggle"), frame(&r, "Switch"));
    });
}

#[test]
fn tabs_take_a_role_or_a_label() {
    let body = r#"
TabView {
    Tab("Home", systemImage: "house") { Text("first") }
    Tab("Find", systemImage: "magnifyingglass", role: .search) { Text("second") }
    Tab { Text("third") } label: { Label("Me", systemImage: "person") }
}
"#;
    with("", body, |s| {
        let r = s.render();
        clean(&r);
        for t in ["Home", "Me", "first"] {
            assert!(r.shows_text(t), "{t:?}:\n{}", r.layout_dump());
        }
    });
}

#[test]
fn a_view_builder_property_holds_the_built_view() {
    let decls = r"
struct Card<Content: View>: View {
    var tint: Color
    @ViewBuilder var content: Content
    var body: some View { VStack { content.padding(10) }.background(tint) }
}
typealias Row = () -> Text
struct Lazy: View {
    @ViewBuilder let row: Row
    var body: some View { row().bold() }
}
";
    let body = r#"Card(tint: .red) { Text("one"); Text("two") }; Lazy { Text("three") }"#;
    with(decls, body, |s| {
        let r = s.render();
        clean(&r);
        for t in ["one", "two", "three"] {
            assert!(r.shows_text(t), "{t:?}:\n{}", r.layout_dump());
        }
    });
}
