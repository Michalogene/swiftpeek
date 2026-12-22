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

    local_types_in_closures_and_initial_values: r#"
let failure: String = {
    struct Repo: Decodable { let id: String }
    do {
        _ = try JSONDecoder().decode(Repo.self, from: Data("{\"id\": 1}".utf8))
        return "decoded"
    } catch { return "failed" }
}()
struct K {
    static let shared: Int = { struct Q { var a = 3 }; return Q().a }()
    var own: Int = { enum Q { case x; var n: Int { 4 } }; return Q.x.n }()
}
func f(_ on: Bool) -> Int {
    if on { struct Z { var b = 5 }; return Z().b }
    let g = { () -> Int in struct Z { var c = 6 }; return Z().c }
    return g()
}
let boxes: [Int] = {
    typealias Pair = (Int, Int)
    typealias Item = K
    let p: Pair = (1, 2)
    return [Item().own, p.1]
}()
print(failure, K.shared, K().own, f(true), f(false), boxes)
"# => "failed 3 4 5 6 [4, 2]";

    initializers_of_extensions_keep_the_implicit_one: r#"
class Shape { var sides = 3 }
extension Shape {
    convenience init(sides: Int) {
        self.init()
        self.sides = sides
    }
}
class Square: Shape { var name = "square" }
class Named: Square {
    init(name: String) { super.init(); self.name = name }
}
print(Shape().sides, Shape(sides: 5).sides, Square().sides, Square(sides: 4).name, Named(name: "n").name)
"# => "3 5 3 square n";

    a_type_is_no_instance: r#"
class Item {}
class Request { var name = "request" }
struct Store {
    func fetch(_ request: Request) -> String { request.name }
    func fetch<T>(_ type: T.Type) -> String { fetch(Request()) + " \(type)" }
}
print(Store().fetch(Item.self), Store().fetch(Request()))
"# => "request Item request";

    try_covers_the_trailing_closure: r#"
struct Store {
    func first(_ n: Int, _ change: (Int) -> Int = { $0 }) throws -> Int? { change(n) }
}
let store = Store()
let a = try? store.first(1) { $0 + 1 }
let b = try! store.first(1) { $0 + 2 }.map { $0 * 10 }
let c = (try? store.first(1))
print(a ?? 0, b ?? 0, c ?? 0)
"# => "2 30 1";

    local_functions_overload: r#"
func run() {
    var t = 0
    func next(by n: Int) -> Int { t += n; return t }
    func next(times n: Int) -> Int { t *= n; return t }
    print(next(by: 2), next(times: 5), next(by: 1))
}
run()
run()
"# => "2 10 11\n2 10 11";

    foundation_of_loggers: r#"
let url = URL(string: "https://example.org/a/b")
print(url.flatMap { $0.path } ?? "none", url.map { $0.lastPathComponent } ?? "none")
var date = Date(timeIntervalSince1970: 10)
date.addTimeInterval(2.5)
print(date.timeIntervalSince1970)
let json = try! JSONSerialization.jsonObject(with: Data("{\"a\": null, \"b\": [1, null]}".utf8)) as! [String: Any]
print(json["a"]! is NSNull, json["a"] as? String ?? "no", (json["b"] as! [Any]).count)
print(String(data: try! JSONSerialization.data(withJSONObject: json, options: .sortedKeys), encoding: .utf8)!)
print(2.0 + DispatchTimeInterval.milliseconds(500))
"# => "/a/b b\n12.5\ntrue no 2\n{\"a\":null,\"b\":[1,null]}\n2.5";

    a_pair_is_the_arguments_of_a_function_of_two: r#"
func row(at index: Int, name: String) -> String { "\(index):\(name)" }
func pair(_ p: (Int, String)) -> String { "\(p.0)=\(p.1)" }
let names = ["a", "b"]
print(names.enumerated().map(row).joined(separator: " "), names.enumerated().map(pair).joined(separator: " "))
"# => "0:a 1:b 0=a 1=b";

    closures_called_in_place_know_their_result: r#"
enum Kind { case hot, cold }
let kind = Kind.hot
let other: Kind = { switch kind { case .hot: return .cold; case .cold: return .hot } }()
func name(of kind: Kind) -> String { "\(kind)" }
print(other, name(of: { return .hot }()))
"# => "cold hot";

    keys_of_an_empty_dictionary: r#"
enum Kind: Hashable { case hot, cold }
struct Box { var counts: [Kind: Int] = [:] }
func count() -> Int {
    var counts: [Kind: Int] = [:]
    counts[.hot] = 1
    counts[.cold] = 2
    return counts.count
}
var box = Box()
box.counts[.hot] = 1
print(count(), box.counts[.hot] ?? 0)
"# => "2 1";

    raw_values_of_any_integer_type: r#"
enum State: Int16 { case pending = 1, success }
enum Flag: UInt32 { case low, high = 0x80 }
print(State(rawValue: 2) == .success, State(rawValue: 9) == nil, State.pending.rawValue, Flag.high.rawValue)
var hash = 5
hash &+= 3 * 2
hash <<= 2
hash ^= 1
hash |= 2
print(hash)
"# => "true true 1 128\n47";

    integers_of_two_sizes_are_two_overloads: r#"
enum Status {
    static func string(for code: Int32) -> String { string(for: Int(code)) }
    static func string(for code: Int) -> String { "status \(code)" }
}
let small: Int32 = 200
print(Status.string(for: small), Status.string(for: 404))
"# => "status 200 status 404";

    objects_behind_read_only_properties_change: r#"
class Box { var n = 0 }
let boxes = [Box(), Box()]
boxes.first!.n = 2
boxes.last?.n += 3
print(boxes[0].n, boxes[1].n)
"# => "2 3";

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

#[test]
fn a_focus_flag_starts_false_and_system_views_win_over_models() {
    assert_eq!(
        project_tree(&[
            (
                "ContentView.swift",
                r#"
import SwiftUI
extension View {
    func padding(if on: Bool) -> some View { self }
}
struct Row: View { var body: some View { Text("row") } }
struct ContentView: View {
    @FocusState private var focused: Bool
    @FocusState private var field: Int?
    var body: some View {
        List {
            Row().padding(4)
            if focused { Text("focused") } else { Text(field == nil ? "idle" : "field") }
        }
    }
}
#Preview { ContentView() }
"#
            ),
            (
                "Models/List.swift",
                "public struct List: Codable { public let id: String; public let title: String }"
            ),
        ]),
        "ContentView(focused: false, field: nil)\n  List\n    Row\n      Text(\"row\")\n      .padding(4.0)\n    Text(\"idle\")"
    );
}

// Stage 18b: causes found by the survey once models and publishers ran.
super::script_tests! {
    local_functions_are_known_before_their_declaration: r#"
func outer() -> Int {
    var total = 0
    for i in 1...2 { add(i) }
    func add(_ n: Int) { total += n; if n > 1 { twice() } }
    func twice() { total *= 2 }
    return total
}
print(outer())
"# => "6";

    compound_names_are_functions: r#"
class M {
    private func items(with s: String) -> [String] { [s, s] }
    private func add(_ a: Int, to b: Int) -> Int { a + b }
    func run() { print(["q"].map(items(with:)), [1, 2].reduce(0, add(_:to:))) }
}
M().run()
"# => r#"[["q", "q"]] 3"#;

    autoclosures_are_evaluated_when_called: r#"
func check(_ c: @autoclosure () -> Bool, _ on: Bool) { if on { print(c()) } }
func loud() -> Bool { print("loud"); return true }
check(loud(), false)
check(loud(), true)
struct W {
    let make: () -> Int
    init(v: @autoclosure @escaping () -> Int) { make = v }
    init() { self.init(v: 4 + 1) }
}
print(W().make(), W(v: 3).make())
"# => "loud\ntrue\n5 3";

    subscripts_of_extensions: r#"
extension Collection {
    subscript(safe i: Index) -> Element? { indices.contains(i) ? self[i] : nil }
}
print(["b"][safe: 0] ?? "nil", ["b"][safe: 3] ?? "nil", ["b"][0])
"# => "b nil b";

    a_property_and_a_method_of_the_same_name: r#"
struct Time { var c = 1 }
enum Day { case a, b
    var data: Time { switch self { case .a: .one; case .b: .two } }
}
extension Time {
    static let one = Time(c: 1)
    static let two = Time(c: 2)
    static func data(_ i: Int) -> Time { Day.a.data }
}
print(Day.b.data.c, Time.data(2).c)
extension Sequence {
    func count(where p: (Element) -> Bool) -> Int { filter(p).count }
}
print([1, 2].count, [1, 2, 3].count(where: { $0 > 1 }), [1].filter{ $0 > 5 }.count == 0)
"# => "2 1\n2 2 true";

    angles_convert: r#"
import SwiftUI
print(Angle(degrees: 180).radians, Angle.radians(.pi).degrees, Angle.degrees(90).degrees)
"# => "3.141592653589793 180.0 90.0";

    string_data_is_optional: r#"
import Foundation
print("abc".data(using: .utf8).map({ $0.count }) ?? 0)
"# => "3";

    wrapper_storage_assigned_with_implicit_members: r#"
import SwiftUI
struct M {
    @Binding var b: Int
    @State var s: Int
    @State var t: Int
    init() { _b = .constant(7); _s = .init(initialValue: 3); _t = .init(wrappedValue: 4) }
    func p() { print(b, s, t) }
}
M().p()
"# => "7 3 4";

    a_variable_named_copy: r#"
struct Sum {
    var sales: [String: Int]
    mutating func add(_ k: String) { sales[k] = 1 }
    func union(_ other: Sum) -> Self {
        var copy = self
        for k in other.sales.keys.sorted() {
            copy.sales[k, default: 0] += other.sales[k, default: 0]
        }
        copy.sales["z"] = 1
        copy.add("y")
        return copy
    }
}
let u = Sum(sales: ["a": 1]).union(Sum(sales: ["a": 2, "b": 5]))
print(u.sales.keys.sorted(), u.sales["a"]!, u.sales["b"]!)
let plain = copy u
print(plain.sales.count)
"# => "[\"a\", \"b\", \"y\", \"z\"] 3 5\n4";

    optional_calls: r#"
class D {
    weak var d: D?
    var cb: ((String) -> Void)?
    func go() { cb?("own"); self.cb?("self"); d?.cb?("other") }
}
let d = D()
d.go()
d.cb = { print($0) }
d.d = d
d.go()
struct B { var xs: [Int]?; var h: ((Int) -> Int)? }
print(B().xs?[0] ?? -1, B().h?(2) ?? -2, B(xs: [4], h: { $0 * 2 }).h?(2) ?? -2)
"# => "own\nself\nother\n-1 -2 4";

    associated_values_have_labels_and_defaults: r#"
enum Detail {
    case image(_ name: String, maxWidth: Double? = nil, big: Bool = true)
    case text(String)
}
func show(_ d: Detail) {
    switch d {
    case .image(let n, let w, let big): print(n, w ?? -1.5, big)
    case .text(let s): print(s)
    }
}
show(.image("x", maxWidth: 3))
show(.image("y"))
show(.image("z", maxWidth: 1, big: false))
show(.text("t"))
"# => "x 3.0 true\ny -1.5 true\nz 1.0 false\nt";

    parts_of_geometry_values_are_assigned: r#"
import SwiftUI
var p = CGPoint(x: 1, y: 2); p.x = 5; p.y += 1
var r = CGRect(x: 1, y: 2, width: 3, height: 4)
r.origin = .zero
r.size.width = 9
r.origin.y = 8
struct Box { var size: CGSize = .zero }
var b = Box(); b.size.width = 4
print(p.x, p.y, r.minX, r.minY, r.width, r.height, b.size.width, b.size.height)
"# => "5.0 3.0 0.0 8.0 9.0 4.0 4.0 0.0";

    date_components_are_filled_in: r#"
import Foundation
var c = DateComponents()
c.hour = 7
c.minute = 0
print(c.hour ?? -1, c.minute ?? -1, c.day ?? -1)
var d = DateComponents(year: 2025, month: 6)
d.day = 3
d.month! += 1
let date = Calendar.current.date(from: d)!
print(Calendar.current.component(.month, from: date), Calendar.current.component(.day, from: date))
"# => "7 0 -1\n7 3";

    literals_of_aliased_collections: r#"
class Store {}
extension Store {
    enum Value { case string(String) }
    typealias Metadata = [String: Value]
    typealias Path = [Value]
}
enum Format { static func string(from a: Int) -> String { "" } }
func log(_ m: Store.Metadata? = nil, _ p: Store.Path = []) { print(m?.count ?? 0, p.count) }
log(["e": .string("a")], [.string("b"), .string("c")])
"# => "1 2";
}
