//! Language cases found in real projects (`docs/real-code.md`, Stage 17): each one was wrong
//! in 0.3.0 and is reduced to a few lines here.

use swiftpeek_index::ProjectIndex;

use super::views::preview_n;
use crate::Config;

/// The tree of the first preview of `ContentView.swift`, without diagnostics.
#[track_caller]
fn tree(source: &str) -> String {
    let (tree, diags) = preview_n(source, 0);
    assert!(
        diags.is_empty(),
        "diagnostics:\n{}\n--- tree ---\n{tree}",
        diags.join("\n")
    );
    tree.trim_end().to_owned()
}

/// The tree of the first preview of `files[0]` in a project of several files.
#[track_caller]
fn project_tree(files: &[(&str, &str)]) -> String {
    let files: Vec<(String, String)> = files
        .iter()
        .map(|(k, s)| ((*k).to_owned(), (*s).to_owned()))
        .collect();
    let (tree, diags) = crate::on_large_stack(move || {
        let mut index = ProjectIndex::new("in-memory");
        for (key, source) in &files {
            index.set_file(key, source);
        }
        let first = files.first().map_or("", |(k, _)| k.as_str());
        crate::evaluate_preview(&index, first, 0, Config::default()).map_or_else(
            || ("<no preview>".to_owned(), Vec::new()),
            |e| (e.tree.clone(), e.diagnostics),
        )
    })
    .unwrap_or_else(|| ("<panicked>".to_owned(), Vec::new()));
    assert!(diags.is_empty(), "{diags:?}\n{tree}");
    tree.trim_end().to_owned()
}

super::script_tests! {
    outer_types_are_found_in_static_code_of_a_nested_type: r#"
struct A { struct Name { var r: String; init(_ r: String) { self.r = r } } }
extension A.Name {
    static let foo = A.Name("foo")
    static func make() -> A.Name { A.Name("made") }
}
print(A.Name.foo.r, A.Name.make().r)
extension Notification.Name { static let saved = Notification.Name("saved") }
print(Notification.Name.saved.rawValue)
"# => "foo made\nsaved";

    static_method_next_to_a_property_of_the_same_name: r#"
struct Style {
    var name: String
    static var primary: Style { Style(name: "plain") }
    static func primary(fill: Bool) -> Style { Style(name: "fill \(fill)") }
}
func show(_ s: Style) { print(s.name) }
show(.primary)
show(.primary(fill: true))
print(Style.primary(fill: false).name)
"# => "plain\nfill true\nfill false";

    dates_take_seconds_and_calendar_labels_take_dates: r#"
var date = Date()
date -= .random(in: 5...5)
let day = Calendar.current.date(byAdding: .day, value: -1, to: .now)!
print(date < Date(), Calendar.current.isDate(Calendar.current.startOfDay(for: .now), inSameDayAs: .now))
print(Calendar.current.dateComponents([.day], from: day, to: .now).day ?? 0, Calendar.current.isDateInToday(.now))
print([1, 2, 3, 4].prefix(.random(in: 2...2)).count)
"# => "true true\n1 true\n2";

    a_local_keeps_its_declared_type: r#"
enum Other { case small }
struct Icon { var name: String; static let small = Icon(name: "s"); static let large = Icon(name: "l") }
func pick(_ big: Bool) -> String {
    let icon: Icon
    if big { icon = .large } else { icon = .small }
    return icon.name
}
print(pick(true), pick(false))
"# => "l s";

    tuple_assignment_in_an_init: r#"
enum Kind { case a, b }
struct Row {
    let title: String
    let subtitle: String
    init(kind: Kind) { (self.title, self.subtitle) = Self.text(for: kind) }
    static func text(for kind: Kind) -> (String, String) {
        switch kind {
        case .a: return ("T", "S")
        case .b: return ("U", "W")
        }
    }
}
print(Row(kind: .b).title, Row(kind: .b).subtitle)
"# => "U W";

    empty_collections_of_nested_types: r#"
struct Donut { struct ID: Hashable { var v = 1 } }
var images = [Donut.ID: Int]()
images[Donut.ID()] = 3
var ids = [Donut.ID]()
ids.append(.init(v: 2))
print(images.count, ids.count, ids[0].v)
"# => "1 1 2";

    initializers_as_functions: r#"
struct Box { var n: Int; init(_ n: Int) { self.n = n } }
print([1, 2].map(Box.init).map(\.n))
print(["a", "b"].map(String.init).joined())
"# => "[1, 2]\nab";

    extensions_of_foundation_types: r#"
extension Bundle { func names(_ file: String) -> [Int] { [1, 2] } }
class Store {
    let defaults: UserDefaults
    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        self.defaults.register(defaults: ["a": true])
    }
}
_ = Store()
print(Bundle.main.names("x").count)
"# => "2";

    a_type_nested_in_an_extension_of_the_expected_type: r#"
extension String { enum Tabs { static let title = "Tab %d" } }
print(String(format: .Tabs.title, 3))
"# => "Tab 3";

    local_types_and_computed_variables: r#"
struct Screen {
    let base = 2
    func text() -> String {
        struct Part { var n: Int; var label: String { "\(Kind.big.rawValue) \(n)" } }
        enum Kind: String { case big }
        var total: Int { base * 2 }
        var half: Int {
            get { total / 2 }
            set { print("set", newValue) }
        }
        half = 7
        return Part(n: total + half).label
    }
}
print(Screen().text())
"# => "set 7\nbig 6";

    names_written_with_their_module: r#"
enum Design { enum Double { static let one = Swift.Double(1) } }
print(Design.Double.one, Swift.max(1, 2), Swift.min(3, 4))
"# => "1.0 2 3";

    generic_parameters_stand_for_their_constraint: r#"
protocol Theme { var name: String { get } }
struct Dark: Theme { var name = "dark" }
enum Decoy { case dark }
extension Theme where Self == Dark { static var dark: Dark { Dark() } }
func show<T: Theme>(_ theme: T) -> String { theme.name }
print(show(.dark))
struct Card<S: Theme> { var theme: S }
print(Card(theme: .dark).theme.name)
"# => "dark\ndark";

    generic_result_from_the_assigned_type: r#"
protocol Named { init(); var name: String { get } }
struct A: Named { var name = "a" }
struct B: Named { var name = "b" }
func make<T: Named>() -> T { T() }
let b: B = make()
func load<T: Named>(_ type: T.Type = T.self) -> T { T() }
print(b.name, load(A.self).name)
"# => "b a";

    property_wrapper_with_arguments_and_projection: r#"
@propertyWrapper
struct Clamped {
    private var value: Int
    let range: ClosedRange<Int>
    init(wrappedValue: Int, _ range: ClosedRange<Int>) {
        self.range = range
        value = min(max(wrappedValue, range.lowerBound), range.upperBound)
    }
    var wrappedValue: Int {
        get { value }
        set { value = min(max(newValue, range.lowerBound), range.upperBound) }
    }
    var projectedValue: String { "of \(range.upperBound)" }
}
struct Player { @Clamped(0...10) var level = 50 }
var p = Player()
print(p.level, p.$level)
p.level -= 4
print(p.level)
p.level = -3
print(p.level, Player(level: 7).level)
"# => "10 of 10\n6\n0 7";

    property_wrapper_assigned_in_init: r#"
@propertyWrapper struct Upper {
    var wrappedValue: String { didSet { wrappedValue = wrappedValue.uppercased() } }
    init(wrappedValue: String) { self.wrappedValue = wrappedValue.uppercased() }
}
@propertyWrapper struct Setting<Value> {
    let key: String
    let fallback: Value
    init(_ key: String, default fallback: Value) { self.key = key; self.fallback = fallback }
    var wrappedValue: Value { fallback }
}
struct Tag { @Upper var name: String; init(_ name: String) { self.name = name } }
enum Settings { @Setting("count", default: 3) static var count: Int }
print(Tag("ab").name, Settings.count)
"# => "AB 3";
}

#[test]
fn if_content_takes_modifiers() {
    // Conditional content has no entry of its own in the registry: `View`'s modifiers apply.
    assert_eq!(
        tree(
            r#"
import SwiftUI
extension View {
    @ViewBuilder func `if`<T: View>(_ on: Bool, transform: (Self) -> T) -> some View {
        if on { transform(self) } else { self }
    }
    func dimmed() -> some View { opacity(0.5) }
}
#Preview { Text("z").if(true) { $0.italic() }.padding().dimmed().frame(width: 3) }
"#
        ),
        "Text(\"z\")\n  .italic()\n  .padding()\n  .opacity(0.5)\n  .frame(width: 3.0)"
    );
}

#[test]
fn view_modifier_bodies_are_builders() {
    assert_eq!(
        tree(
            r#"
import SwiftUI
struct Mark: ViewModifier {
    var on: Bool
    func body(content: Content) -> some View {
        let padded = content.padding()
        if on { padded.bold() } else { padded }
    }
}
#Preview { Text("a").modifier(Mark(on: true)).lineLimit(1) }
"#
        ),
        "Text(\"a\")\n  .padding()\n  .bold()\n  .lineLimit(1)"
    );
}

#[test]
fn nested_names_do_not_hide_system_types() {
    // `extension Color` next to a `Design.Color`, and `SwiftUI.Color` inside `Design`.
    assert_eq!(
        tree(
            r#"
import SwiftUI
enum Design { enum Color { static let tint = SwiftUI.Color.red } }
extension Color {
    static var brand: Color { rgb(1) }
    static func rgb(_ x: Double) -> Color { Color(red: x, green: 0, blue: 0) }
}
#Preview { Text("a").foregroundStyle(Design.Color.tint).background(Color.brand) }
"#
        ),
        "Text(\"a\")\n  .foregroundStyle(Color.red)\n  .background()\n    style:\n      \
         Color(red: 1.0, green: 0.0, blue: 0.0)"
    );
}

#[test]
fn each_file_sees_its_own_private_declarations() {
    let other = r#"
import SwiftUI
private enum Metrics { static let title = "other" }
private struct Section: View { var body: some View { Text("mine") } }
private let caption = "other caption"
private extension Text { func styled() -> some View { bold() } }
struct Other: View { var body: some View { VStack { Text(Metrics.title).styled(); Section(); Text(caption) } } }
"#;
    let main = r#"
import SwiftUI
private enum Metrics { static let title = "main" }
private let caption = "main caption"
private extension Text { func styled() -> some View { italic() } }
#Preview { VStack { Text(Metrics.title).styled(); Section("s") { Text(caption) }; Other() } }
"#;
    let t = project_tree(&[("Z.swift", main), ("A.swift", other)]);
    for expected in [
        "Text(\"main\")\n    .italic()",
        "Text(\"main caption\")",
        "Text(\"other\")\n        .bold()",
        "Text(\"mine\")",
        "Text(\"other caption\")",
    ] {
        assert!(t.contains(expected), "no {expected:?} in\n{t}");
    }
}

#[test]
fn the_closest_of_two_modules_wins() {
    let view = "import SwiftUI\n#Preview { Text(Strings.title) }\n";
    let t = project_tree(&[
        ("B/Sources/View.swift", view),
        (
            "A/Sources/Strings.swift",
            "enum Strings { static let title = \"A\" }",
        ),
        (
            "B/Sources/Strings.swift",
            "enum Strings { static let title = \"B\" }",
        ),
    ]);
    assert_eq!(t, "Text(\"B\")");
}

#[test]
fn types_declared_in_a_preview() {
    assert_eq!(
        tree(
            r#"
import SwiftUI
#Preview {
    struct Host: View {
        @State var isOn = true
        var body: some View { Toggle("t", isOn: $isOn) }
    }
    return Host()
}
"#
        ),
        "Host(@State isOn: true)\n  Toggle(\"t\", isOn: Binding(true))"
    );
}

#[test]
fn a_dynamic_property_projects_a_binding() {
    assert_eq!(
        tree(
            r#"
import SwiftUI
@propertyWrapper struct Draft<T>: DynamicProperty {
    @State private var stored: T
    init(wrappedValue: T) { _stored = State(initialValue: wrappedValue) }
    var wrappedValue: T { get { stored } nonmutating set { stored = newValue } }
    var projectedValue: Binding<T> { $stored }
}
struct Editor: View {
    @Draft private var text = "hey"
    var body: some View { TextField("t", text: $text) }
}
#Preview { Editor() }
"#
        )
        .lines()
        .last(),
        Some("  TextField(\"t\", text: Binding(\"hey\"))")
    );
}

#[test]
fn a_member_of_a_known_type_is_not_taken_from_another_one() {
    let (tree, diags) = preview_n(
        r#"
import SwiftUI
enum Speed { case wavy }
#Preview { Text("a").foregroundStyle(Color.wavy).animation(.wavy, value: 1) }
"#,
        0,
    );
    assert!(tree.contains("Text(\"a\")"), "{tree}");
    assert!(
        diags.iter().any(|d| d.contains("`.wavy` (`Animation?`")),
        "{diags:?}"
    );
}

super::script_tests! {
    a_nested_type_is_the_one_its_owner_sees: r#"
enum Other { enum Variant { case plus(Int) } }
struct Badge {
    enum Variant { case plus, pro; var label: String { self == .plus ? "PLUS" : "PRO" } }
    let variant: Variant
    static func make(_ v: Variant) -> Badge { Badge(variant: v) }
}
struct Screen {
    enum Variant { case none }
    func text() -> String { Badge(variant: .pro).variant.label + Badge.make(.plus).variant.label }
}
print(Screen().text())
"# => "PROPLUS";

    a_missing_value_keeps_its_declared_type: r#"
struct Icon { var name: String; static let empty = Icon(name: "none") }
struct List { var n: Int; static let empty = List(n: 0) }
protocol Loader { func icon(_ id: Int) -> Icon? }
struct Row {
    let loader: Loader?
    func name() -> String {
        let icon = loader?.icon(1) ?? .empty
        return icon.name
    }
}
print(Row(loader: nil).name())
"# => "none";

    overloads_chosen_by_the_type_of_a_property: r#"
struct Money { var amount = 3 }
func show(_ n: Int) -> String { "int \(n)" }
func show(_ s: String) -> String { "text \(s)" }
func show(_ m: Money) -> String { "money \(m.amount)" }
struct Cart { var total = Money(); var label: String { "x" }; func all() -> String { show(label) + show(total) + show(label.count) } }
print(Cart().all())
"# => "text xmoney 3int 1";

    computed_global_variables: r#"
var stored = 1
var twice: Int { get { stored * 2 } set { stored = newValue / 2 } }
func read() -> Int { later }
twice = 10
twice += 2
print(stored, twice, read())
var later: Int { 7 }
"# => "6 12 7";

    lazy_variables_run_once_with_self: r#"
final class Store {
    let n = 2
    lazy var items: [Int] = make()
    func make() -> [Int] { print("made"); return [n] }
}
struct Page { let n: Int; lazy var rows: [Int] = (0..<n).map { $0 } }
let store = Store()
print("before")
store.items.append(4)
store.items[0] += 1
var page = Page(n: 2)
page.rows.append(9)
print(store.items, page.rows)
"# => "before\nmade\n[3, 4] [0, 1, 9]";

    extensions_of_an_alias_extend_its_target: r#"
import Foundation
extension NSNotification.Name { static let saved = NSNotification.Name("saved") }
extension NotificationCenter { static func send(_ n: Notification.Name) -> String { n.rawValue } }
print(Notification.Name.saved.rawValue, NotificationCenter.send(.saved))
"# => "saved saved";

    aliases_nested_in_system_types: r#"
import Foundation
func localized(_ value: String?) -> String {
    String(localized: "key", defaultValue: String.LocalizationValue(value ?? ""))
}
print(localized("Hello"))
"# => "Hello";

    a_type_named_with_its_project_module: r#"
enum ThemeKind { case light, dark }
class Theme { typealias Kind = Server.ThemeKind; let kind: Kind; init(preview: Kind) { kind = preview } }
struct Look { static let light = Theme(preview: .light); func get() -> Theme { Self.light } }
print(Look().get().kind)
"# => "light";

    an_extension_of_a_nested_type_sees_the_top_level_one: r#"
struct Store { struct Info { let v: Int } }
enum Info { static var version: Int { 4 } }
extension Store.Info { static let current = Store.Info(v: Info.version) }
print(Store.Info.current.v)
"# => "4";

    self_assigned_to_a_case: r#"
enum Key {
    case name(String), index(Int)
    init(_ n: Int?) { if let n { self = .index(n) } else { self = .name("x") } }
}
func index(_ d: Double) -> Int { 0 }
print(Key(3), Key(nil))
"# => "index(3) name(\"x\")";

    optional_map_on_the_result_of_a_closure: r#"
struct Service { let language: () -> String?; func english() -> Bool { language().map { $0 == "en" } ?? false } }
print(Service(language: { "en" }).english(), Service(language: { nil }).english())
"# => "true false";

    generic_parameters_of_an_initializer: r#"
class Entity {}
class Message: Entity {}
struct Counter { let name: String; init<T: Entity>(entity: T.Type) { name = "\(T.self)" } }
print(Counter(entity: Message.self).name)
"# => "Message";

    selectors_threads_and_log_categories_are_inert: r#"
import Foundation
import OSLog
final class Target: NSObject { @objc func changed() {} }
let s = #selector(Target.changed)
let log = OSLog(subsystem: "app", category: .pointsOfInterest)
print(Thread.isMainThread)
"# => "true";

    the_id_type_of_an_identifiable: r#"
struct Order: Identifiable { var id: String }
print(Order.ID.self, [Order.ID]())
"# => "String []";

    implicit_self_in_extensions_of_foundation_types: r#"
import Foundation
extension URL { func page(_ n: String) -> URL { appendingPathComponent(n) }; var file: String { lastPathComponent } }
let u = URL(string: "https://a.b/c")!
print(u.page("d"), u.file)
"# => "https://a.b/c/d c";

    an_extension_overload_does_not_hide_the_system_one: r#"
import SwiftUI
extension Array { func joined() -> Int { 1 } }
extension Animation { static func spring(_ d: Double) -> Animation { .linear } }
let a: Animation = .spring(response: 0.3, dampingFraction: 0.6)
print(["a", "b"].joined(separator: "."), [1].joined(), a)
"# => "a.b 1 Animation.spring(response: 0.3, dampingFraction: 0.6)";

    an_object_changed_through_a_get_only_property: r#"
final class Context { var name = "a" }
struct Store { let inner = Context(); var context: Context { inner } }
let store = Store()
store.context.name = "b"
print(store.inner.name)
"# => "b";

    xml_property_lists_are_decoded: r#"
import Foundation
struct Libraries: Decodable { let names: [String]; let day: Date }
let xml = "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>names</key><array><string>a &amp; b</string></array><key>day</key><date>1970-01-02T00:00:00Z</date></dict></plist>"
let list = try PropertyListDecoder().decode(Libraries.self, from: Data(xml.utf8))
print(list.names, list.day)
do { _ = try PropertyListDecoder().decode(Libraries.self, from: Data("<plist>".utf8)) } catch DecodingError.dataCorrupted { print("bad") }
"# => "[\"a & b\"] 1970-01-02 00:00:00 +0000\nbad";

    dates_moved_by_date_components: r#"
import Foundation
let start = Date(timeIntervalSince1970: 0)
print(Calendar.current.date(byAdding: DateComponents(day: 2, hour: 1), to: start)!)
"# => "1970-01-03 01:00:00 +0000";
}

#[test]
fn an_extension_initializer_does_not_take_over_the_system_ones() {
    assert_eq!(
        tree(
            r#"
import SwiftUI
enum Piece { case text(String); case icon(name: String) }
extension Text {
    init(_ piece: Piece) {
        switch piece {
        case .text(let s): self = Text(s).bold()
        case .icon(let name): self = Text(name)
        }
    }
}
struct Screen: View {
    let title = "t"
    var body: some View { VStack { Text("a"); Text(title); Text(.text("b")); Text(Piece.icon(name: "c")) } }
}
#Preview { Screen() }
"#
        ),
        "Screen(title: \"t\")\n  VStack\n    Text(\"a\")\n    Text(\"t\")\n    Text(\"b\")\n      .bold()\n    Text(\"c\")"
    );
}

#[test]
fn a_name_with_its_module_is_not_the_nested_type() {
    assert_eq!(
        tree(
            r#"
import SwiftUI
enum Design { enum Font { static let title: SwiftUICore.Font = .title; static let small: SwiftUI.Font = .system(size: 9) } }
#Preview { Text("a").font(Design.Font.title) }
"#
        ),
        "Text(\"a\")\n  .font(Font.title)"
    );
}

#[test]
fn statics_of_shape_style_extensions_are_colors() {
    assert_eq!(
        tree(
            r#"
import SwiftUI
public extension ShapeStyle where Self == Color { static var brand: Color { .red } }
public extension UIColor { static let brand = UIColor(red: 0, green: 0, blue: 0, alpha: 1) }
struct Item { var tint: Color = .brand }
#Preview { Text("a").foregroundStyle(Item().tint) }
"#
        ),
        "Text(\"a\")\n  .foregroundStyle(Color.red)"
    );
}
