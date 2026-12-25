//! Language and Foundation forms found in the fifteen app screens of 0.4.2 (`docs/real-code.md`,
//! Stage 24), reduced to a few lines.

super::script_tests! {
    extensions_of_an_array_of_one_type_have_static_members: r#"
struct Mail { static let samples = [Mail(id: 1)]; var id: Int }
extension [Mail] { static var demo: [Mail] { [Mail(id: 1), Mail(id: 2)] } }
extension Array where Element == Mail { static var other: [Mail] { [Mail(id: 3)] } }
let a: [Mail] = .demo
let b: [Mail] = .other
print(a.count, b[0].id)
"# => "2 3";

    closures_inside_a_closure_keep_their_arguments: r#"
struct Entry { let day: Int; let v: Int }
let items = [Entry(day: 1, v: 1), Entry(day: 1, v: 2), Entry(day: 2, v: 3)]
let days = Dictionary(grouping: items, by: { $0.day })
    .map { (day: $0.key, items: $0.value.sorted { $0.v > $1.v }) }
    .sorted { $0.day > $1.day }
print(days.map { "\($0.day):\($0.items.map(\.v))" })
"# => "[\"2:[3]\", \"1:[2, 1]\"]";

    tuples_take_the_labels_of_their_type: r#"
enum Kind { case a, b
    var look: (symbol: String, color: Int) {
        switch self {
        case .a: ("x", 1)
        case .b: return ("y", 2)
        }
    }
}
func bounds() -> (min: Int, max: Int) { (1, 2) }
let pairs: [(name: String, v: Int)] = [("a", 1), ("b", 2)]
print(Kind.a.look.symbol, Kind.b.look.color, bounds().max, pairs[1].name)
"# => "x 2 2 b";

    durations_and_compact_numbers_format_like_foundation: r#"
let d = Duration.seconds(754)
print(d.formatted(.time(pattern: .minuteSecond(padMinuteToLength: 2))), d.formatted(.time(pattern: .minuteSecond)))
print(1234567.formatted(.currency(code: "USD").notation(.compactName)))
print(0.4567.formatted(.percent.rounded(increment: 1)), 12.7.formatted(.number.rounded(increment: 5)))
"# => "12:34 12:34\n$1.2M\n46% 15";

    ranges_are_themselves: r#"
func kind(_ v: Any) -> String { if let r = v as? Range<Int> { return "range \(r.lowerBound)" }; return "no" }
print(kind(1..<4), kind("a"))
"# => "range 1 no";

    attributed_strings_have_parts: r#"
var a = AttributedString("Read the terms")
if let r = a.range(of: "terms") { a[r].kern = 3 }
print(a.runs.count, String(a.characters))
var b = AttributedString("Hello ")
b.append(AttributedString("you"))
print(String(b.characters), a.range(of: "nothing") == nil)
"# => "2 Read the terms\nHello you true";

    closures_of_map_know_what_they_make: r#"
struct Row { var id: Int; var tags: [String] }
struct Box<T> { struct Item { var value: T } }
let rows: [Row] = [3, 1, 2].map { .init(id: $0, tags: []) }.sorted { $0.id < $1.id }
let items: [Box<String>.Item] = (0..<2).map { i in
    let text = "n\(i)"
    return .init(value: text)
}
print(rows.map(\.id), items.map(\.value))
"# => "[1, 2, 3] [\"n0\", \"n1\"]";

    tuples_appended_to_an_array_take_its_labels: r#"
var parsed: [(id: String, n: Int)] = []
parsed.reserveCapacity(3)
parsed.append(("a", 1))
parsed.append(("b", 2))
print(parsed.map { $0.id }, parsed[1].n)
"# => "[\"a\", \"b\"] 2";

    the_system_generator_draws_in_a_range_of_doubles: r#"
var g = SystemRandomNumberGenerator()
let x = Double.random(in: 0...(2 * .pi), using: &g)
print(x >= 0 && x < 6.3, g.next() != g.next())
"# => "true true";

    the_url_macro_of_packages_gives_a_url_not_an_optional: r#"
let site: URL = #URL("https://example.com/menu")
func path(of url: URL) -> String { url.path }
print(site.absoluteString, site.host ?? "none", path(of: #URL("https://example.com/a/b")))
print(site == URL(string: "https://example.com/menu")!)
"# => "https://example.com/menu example.com /a/b\ntrue";

    a_computed_property_gives_its_type_to_what_is_assigned: r#"
struct Tint { var name: String; init(name: String) { self.name = name } }
struct Theme {
    var stored = "blue"
    var tint: Tint { get { Tint(name: stored) } set { stored = newValue.name } }
}
var theme = Theme()
theme.tint = .init(name: "red")
print(theme.stored)
"# => "red";
}
