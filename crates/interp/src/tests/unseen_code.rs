//! Language cases found in the twelve screens and three projects of the held-out check of 0.4
//! (`docs/real-code.md`, Stage 20a), reduced to a few lines.

super::script_tests! {
    seeded_generators_draw_the_numbers_of_swift: r#"
struct SplitMix: RandomNumberGenerator {
    var state: UInt64
    mutating func next() -> UInt64 {
        state &+= 0x9E3779B97F4A7C15
        var z = state
        z = (z ^ (z >> 30)) &* 0xBF58476D1CE4E5B9
        z = (z ^ (z >> 27)) &* 0x94D049BB133111EB
        return z ^ (z >> 31)
    }
}
func dice<G: RandomNumberGenerator>(_ g: inout G) -> Int { Int.random(in: 1...6, using: &g) }
var g = SplitMix(state: 42)
print(g.next(), g.next(), g.next())
print((0..<6).map { _ in dice(&g) })
print(Double.random(in: 0..<1, using: &g), Double.random(in: 0..<1, using: &g))
print((0..<4).map { _ in Bool.random(using: &g) })
print(Array(0..<8).shuffled(using: &g))
"# => "13679457532755275413 2949826092126892291 5139283748462763858\n[3, 1, 6, 2, 5, 3]\n0.6512718973642586 0.6389515238923237\n[false, false, true, false]\n[1, 0, 4, 3, 6, 7, 2, 5]";

    unsigned_integers_keep_their_width: r#"
struct Hash { var h32: UInt32 = 2166136261; var h64: UInt64 = 0xcbf29ce484222325 }
var h = Hash()
for b in "hello".utf8 {
    h.h32 = (h.h32 ^ UInt32(b)) &* 16777619
    h.h64 = (h.h64 ^ UInt64(b)) &* 0x100000001b3
}
print(h.h32, h.h64)
var s: UInt64 = 88172645463325252
for _ in 0..<3 { s ^= s << 13; s ^= s >> 7; s ^= s << 17 }
print(s)
print(UInt8.max, Int8.min, UInt64.max, UInt32(truncatingIfNeeded: 1 << 40 + 7), Int(h.h64 % 10))
let big: UInt64 = .max
print(Double(big) / Double(UInt64.max), big > 5, UInt64(bitPattern: -1) == big, Int(bitPattern: 5))
"# => "1335831723 11831194018420276491\n3453997556048239312\n255 -128 18446744073709551615 7 1\n1.0 true true 5";

    the_first_character_is_optional: r#"
struct Name { var first = "Ada"; var words = ["the", "end"] }
print("The Great".split(separator: " ").prefix(2).compactMap { $0.first.map(String.init) }.joined())
let n = Name()
print(n.first.map { $0.uppercased() }, n.words.last.map { $0.count } ?? 0, "ab".max().map { "\($0)!" } ?? "")
"# => "TG\n[\"A\", \"D\", \"A\"] 3 b!";

    a_ternary_is_the_operand_of_a_compound_assignment: r#"
let on = true, off = false
var flags = 8
flags |= on ? 1 : 0
flags |= off ? 2 : on ? 4 : 0
flags ^= on ? 8 : 0
print(flags)
"# => "5";

    format_styles_are_kept_in_properties: r#"
import Foundation
struct Invoice { let currency = Decimal.FormatStyle.Currency(code: "USD") }
let i = Invoice()
print(Decimal(1800).formatted(i.currency), i.currency.format(Decimal(2)))
print(FloatingPointFormatStyle<Double>.Percent().format(0.25), 3500.formatted(IntegerFormatStyle<Int>().grouping(.never)))
print(Date(timeIntervalSince1970: 0).formatted(Date.FormatStyle(date: .abbreviated, time: .omitted)))
"# => "$1,800.00 $2.00\n25% 3500\nJan 1, 1970";

    durations_in_units: r#"
import Foundation
let d: Duration = .seconds(5 * 3600 + 25 * 60 + 12)
print(d.formatted(.units(allowed: [.hours, .minutes], width: .narrow)))
print(d.formatted(.units(allowed: [.hours, .minutes], width: .wide)))
print(d.formatted(.units(allowed: [.hours, .minutes, .seconds], maximumUnitCount: 2)))
print(Duration.seconds(3601).formatted(.units(width: .wide)), "|", Duration.seconds(0).formatted(.units()))
print(Duration.seconds(75.26).formatted(.units(allowed: [.minutes, .seconds], width: .narrow, fractionalPart: .show(length: 1))))
print(Duration.seconds(200000).formatted(.units(allowed: [.days, .hours])))
"# => "5h 25m\n5 hours, 25 minutes\n5 hr, 25 min\n1 hour, 1 second | 0 sec\n1m 15.3s\n2 days, 8 hr";

    scanners_and_character_sets: r##"
import Foundation
let hex = "#FF8800".trimmingCharacters(in: CharacterSet.alphanumerics.inverted)
var n: UInt64 = 0
print(Scanner(string: hex).scanHexInt64(&n), n, n >> 16 & 0xFF)
let s = Scanner(string: "12 apples, 3.5 kg")
print(s.scanInt() ?? 0, s.scanCharacters(from: .letters) ?? "", s.scanString(",") ?? "?", s.scanDouble() ?? 0)
print(s.scanUpToString("g") ?? "", s.isAtEnd)
print("a1-b2".components(separatedBy: CharacterSet.decimalDigits.union(.letters).inverted), CharacterSet.letters.contains("a"))
"## => "true 16746496 255\n12 apples , 3.5\nk false\n[\"a1\", \"b2\"] true";

    dependencies_give_their_live_value: r#"
import Dependencies
enum ClockKey: DependencyKey { static var liveValue: String { "live" } }
extension DependencyValues {
    var clock: String {
        get { self[ClockKey.self] }
        set { self[ClockKey.self] = newValue }
    }
}
struct Model {
    @Dependency(\.clock) var clock
    var title = "at"
}
var current: String { @Dependency(\.clock) var clock; return clock }
print(Model().clock, Model(title: "in").title, current)
withDependencies { $0.clock = "test" } operation: { print(current) }
print(current)
"# => "live in live\ntest\nlive";

    functions_used_as_values_have_no_labels: r#"
struct Row {
    let build: (Int, String) -> String
    func text() -> String { build(3, "ab") }
}
struct Table {
    func build(size: Int, of word: String) -> String { line(count: size, of: word) + "!" }
    var row: Row { Row(build: build) }
}
func line(count: Int, of word: String) -> String { String(repeating: word, count: count) }
print(Row(build: line).text())
let other = line
print(other(2, "x"), line(count: 1, of: "y"), Table().row.text())
"# => "ababab\nxx y ababab!";

    initializers_do_not_run_their_observers: r#"
class Theme {
    var log: [String] = []
    var tint: String { didSet { log.append("tint") } }
    var size = 1 { didSet { log.append("size \(oldValue)") } }
    init(tint: String) {
        self.tint = tint
        size = 2
    }
    func grow() { size += 1 }
}
let t = Theme(tint: "red")
print(t.log, t.size)
t.tint = "blue"
t.grow()
print(t.log)
"# => "[] 2\n[\"tint\", \"size 2\"]";

    iterators_written_by_hand: r#"
struct Countdown: Sequence, IteratorProtocol {
    var from: Int
    mutating func next() -> Int? {
        if from == 0 { return nil }
        defer { from -= 1 }
        return from
    }
}
for n in Countdown(from: 3) { print(n, terminator: " ") }
print(Array(Countdown(from: 2)), Countdown(from: 4).map { $0 * 2 })
func pairs(_ items: [Int]) -> AnyIterator<[Int]> {
    var it = items.makeIterator()
    return AnyIterator {
        var row: [Int] = []
        while row.count < 2, let x = it.next() { row.append(x) }
        return row.isEmpty ? nil : row
    }
}
print(Array(pairs([1, 2, 3])))
"# => "3 2 1 [2, 1] [8, 6, 4, 2]\n[[1, 2], [3]]";

    property_wrappers_of_local_variables: r#"
@propertyWrapper struct Clamped {
    var wrappedValue: Int
    init(wrappedValue: Int, _ range: ClosedRange<Int>) { self.wrappedValue = min(max(wrappedValue, range.lowerBound), range.upperBound) }
}
func f() -> Int { @Clamped(0...5) var x = 9; return x }
print(f())
"# => "5";

    unsigned_conversions_and_identity: r#"
import Foundation
class Box {}
let a = Box(), b = Box()
print(ObjectIdentifier(a) == ObjectIdentifier(a), ObjectIdentifier(a) == ObjectIdentifier(b))
print(UInt64(12.9), String.localizedStringWithFormat("%d of %@", 3, "4"))
print(["a": [1, 2]]["a"]?.first ?? 0, (["x": "yy"]["x"])?.count ?? 0)
func day() -> String {
    var style = Date.FormatStyle(date: .abbreviated, time: .omitted)
    style.timeZone = TimeZone(identifier: "UTC")!
    return Date(timeIntervalSince1970: 0).formatted(style)
}
print(day())
"# => "true false\n12 3 of 4\n1 2\nJan 1, 1970";

    implicit_operands_take_the_type_of_the_other: r#"
enum L {
    static func t(_ height: Double) -> Double { return max(.zero, height - 3) / 2 }
}
print(L.t(9), L.t(1), min(4.5, .infinity))
"# => "3.0 0.0 4.5";

    dates_with_a_named_month_say_at: r#"
import Foundation
var utc = Calendar(identifier: .gregorian)
utc.timeZone = TimeZone(identifier: "UTC")!
let d = utc.date(from: DateComponents(year: 2026, month: 3, day: 5, hour: 9, minute: 7))!
var f = Date.FormatStyle.dateTime.month(.abbreviated).day().hour().minute()
f.timeZone = utc.timeZone
print(d.formatted(f))
var n = Date.FormatStyle.dateTime.month(.defaultDigits).day().hour().minute()
n.timeZone = utc.timeZone
print(d.formatted(n))
"# => "Mar 5 at 9:07\u{202F}AM\n3/5, 9:07\u{202F}AM";

    selectors_are_values: r#"
import UIKit
final class Target: NSObject { @objc func tap(_ s: Any) {} }
let s = #selector(Target.tap(_:))
print(s == #selector(Target.tap(_:)))
"# => "true";

    an_extension_names_the_type_it_extends: r#"
import Foundation
extension Bundle {
    static var root: String { Bundle.main.bundlePath }
    static var zone: String { TimeZone.current.identifier }
}
extension Calendar { static var days: Int { Calendar.current.weekdaySymbols.count } }
print(Bundle.root == Bundle.main.bundlePath, Bundle.zone == TimeZone.current.identifier, Calendar.days)
"# => "true true 7";

    a_closure_inside_a_condition: r#"
let f = [1, 2, 3]
if f.filter{ $0 > 1 }.count == 2 { print("a") }
if f.contains { $0 > 2 } { print("b") } else { print("no") }
if let x = f.first { $0 > 1 } { print("c", x) }
if f.count == 3, f.contains { $0 > 5 } { print("no") } else if f.allSatisfy { $0 > 0 } { print("d") }
var n = 0
while f.contains { $0 > n } { n += 1 }
print(n)
"# => "a\nb\nc 2\nd\n3";
}
