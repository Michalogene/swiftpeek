//! Data of real apps (ADR-0030): `Codable`, `Data`, `Decimal`, formatters, measurements and the
//! services of the system.

use super::{eval, expect_codes};

super::script_tests! {
    json_decodes_what_the_compiler_synthesizes: r#"
struct Item: Codable {
    let id: Int
    var firstName: String
    var tags: [String]?
    var price: Decimal
    var at: Date?
}
let decoder = JSONDecoder()
decoder.keyDecodingStrategy = .convertFromSnakeCase
decoder.dateDecodingStrategy = .iso8601
let json = """
[{"id": 1, "first_name": "Ann", "tags": ["a", "b"], "price": 118.10, "at": "2025-06-09T09:41:00Z"},
 {"id": 2, "first_name": "Bo", "price": 0.1}]
"""
let items = try! decoder.decode([Item].self, from: Data(json.utf8))
print(items.count, items[0].firstName, items[0].tags ?? [], items[0].at!)
print(items[0].price + items[1].price, items[1].tags == nil)
"# => "2 Ann [\"a\", \"b\"] 2025-06-09 09:41:00 +0000\n118.2 true";

    json_encodes_with_its_strategies: r#"
struct Point: Codable { var xValue: Int; var label: String?; var when: Date }
let encoder = JSONEncoder()
encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
encoder.keyEncodingStrategy = .convertToSnakeCase
encoder.dateEncodingStrategy = .secondsSince1970
let p = Point(xValue: 1, label: nil, when: Date(timeIntervalSince1970: 60))
print(String(data: try! encoder.encode(p), encoding: .utf8)!)
encoder.outputFormatting = .sortedKeys
print(String(decoding: try! encoder.encode(["b": 1.5, "a": 2]), as: UTF8.self))
"# => "{\n  \"when\" : 60,\n  \"x_value\" : 1\n}\n{\"a\":2,\"b\":1.5}";

    decoding_errors_say_what_is_wrong: r#"
struct Item: Decodable { let id: Int; let name: String }
func load(_ s: String) {
    do {
        _ = try JSONDecoder().decode(Item.self, from: s.data(using: .utf8)!)
    } catch DecodingError.keyNotFound(let key, _) {
        print("missing", key.stringValue)
    } catch DecodingError.typeMismatch(_, let context) {
        print(context.codingPath.map(\.stringValue), context.debugDescription)
    } catch {
        print(error.localizedDescription)
    }
}
load("{\"id\": 1}")
load("{\"id\": \"x\", \"name\": \"y\"}")
load("{\"id\": 1, \"name\": null}")
load("{oops")
"# => "missing name\n[\"id\"] Expected to decode Int but found a string instead.\nThe data couldn’t be read because it is missing.\nThe data couldn’t be read because it isn’t in the correct format.";

    codable_written_by_hand: r#"
struct Place: Codable {
    var name: String
    var depth: Int
    var list: [Double]
    enum CodingKeys: String, CodingKey { case name = "n", nested, list }
    enum Nested: String, CodingKey { case depth }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? "none"
        depth = try c.nestedContainer(keyedBy: Nested.self, forKey: .nested).decode(Int.self, forKey: .depth)
        var u = try c.nestedUnkeyedContainer(forKey: .list)
        var out: [Double] = []
        while !u.isAtEnd { out.append(try u.decode(Double.self)) }
        list = out
    }
    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(name, forKey: .name)
        var n = c.nestedContainer(keyedBy: Nested.self, forKey: .nested)
        try n.encode(depth, forKey: .depth)
        try c.encode(list, forKey: .list)
    }
}
let p = try! JSONDecoder().decode(Place.self, from: Data("{\"nested\":{\"depth\":4},\"list\":[1,2.5]}".utf8))
print(String(decoding: try! JSONEncoder().encode(p), as: UTF8.self))
"# => "{\"n\":\"none\",\"nested\":{\"depth\":4},\"list\":[1,2.5]}";

    codable_enums_generics_and_classes: r#"
enum Shape: Codable { case circle(radius: Double), square(Double), none }
let shapes = try! JSONEncoder().encode([Shape.circle(radius: 2), .square(3), .none])
print(String(decoding: shapes, as: UTF8.self))
print(try! JSONDecoder().decode([Shape].self, from: shapes).count)
enum Kind: String, Codable { case a, b }
struct Page<T: Codable>: Codable { var results: [T]; var next: Int? }
print(try! JSONDecoder().decode(Page<Kind>.self, from: Data("{\"results\":[\"b\"]}".utf8)).results[0] == .b)
func load<T: Decodable>(_ s: String) throws -> T { try JSONDecoder().decode(T.self, from: Data(s.utf8)) }
let kinds: [Kind] = try! load("[\"a\"]")
print(kinds)
class Animal: Codable { var name: String; init(name: String) { self.name = name } }
class Dog: Animal {
    var age = 2
    enum Keys: String, CodingKey { case age }
    init() { super.init(name: "Rex") }
    required init(from decoder: Decoder) throws {
        age = try decoder.container(keyedBy: Keys.self).decode(Int.self, forKey: .age)
        try super.init(from: decoder)
    }
    override func encode(to encoder: Encoder) throws {
        try super.encode(to: encoder)
        var c = encoder.container(keyedBy: Keys.self)
        try c.encode(age + 1, forKey: .age)
    }
}
let dog = try! JSONEncoder().encode(Dog())
print(String(decoding: dog, as: UTF8.self), try! JSONDecoder().decode(Dog.self, from: dog).age)
"# => "[{\"circle\":{\"radius\":2}},{\"square\":{\"_0\":3}},{\"none\":{}}]\n3\ntrue\n[a]\n{\"name\":\"Rex\",\"age\":3} 3";

    codable_single_values_and_dynamic_keys: r#"
enum Either: Decodable {
    case i(Int), s(String)
    init(from decoder: any Decoder) throws {
        let c = try decoder.singleValueContainer()
        if let i = try? c.decode(Int.self) { self = .i(i) } else { self = .s(try c.decode(String.self)) }
    }
}
print(try! JSONDecoder().decode([Either].self, from: Data("[1, \"a\"]".utf8)))
struct Key: CodingKey {
    var stringValue: String
    var intValue: Int? { nil }
    init?(stringValue: String) { self.stringValue = stringValue }
    init?(intValue: Int) { return nil }
}
struct Bag: Decodable {
    var all: [String: Int] = [:]
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        for key in c.allKeys { all[key.stringValue] = try c.decode(Int.self, forKey: key) }
    }
}
print(try! JSONDecoder().decode(Bag.self, from: Data("{\"p\": 3}".utf8)).all)
"# => "[i(1), s(\"a\")]\n[\"p\": 3]";

    uuids_and_urls_round_trip: r#"
struct User: Codable, Equatable { var id: UUID; var url: URL? }
let text = "E621E1F8-C36C-495A-93FC-0C247A3E6E5F"
let user = User(id: UUID(uuidString: text)!, url: URL(string: "https://x.y/z"))
let data = try! JSONEncoder().encode(user)
print(String(decoding: data, as: UTF8.self))
print(try! JSONDecoder().decode(User.self, from: data) == user, UUID(uuidString: "nope") == nil)
"# => "{\"id\":\"E621E1F8-C36C-495A-93FC-0C247A3E6E5F\",\"url\":\"https:\\/\\/x.y\\/z\"}\ntrue true";

    decimal_is_exact: r#"
print(0.1 + 0.2 == 0.3, Decimal(0.1) + Decimal(0.2) == Decimal(0.3))
var total: Decimal = 0
for price in [Decimal(string: "19.99")!, 5, 0.01] { total += price }
print(total, total * 2, total.formatted(.currency(code: "USD")), total > 20)
print((3 as Decimal) / 8, -total, Decimal(string: "x") == nil)
var rounded = Decimal()
var number = Decimal(string: "2.345")!
NSDecimalRound(&rounded, &number, 2, .plain)
print(rounded, NSDecimalNumber(decimal: rounded).doubleValue)
"# => "false true\n25 50 $25.00 true\n0.375 -25 true\n2.35 2.35";

    data_bytes_and_text: r#"
let data = Data([1, 2, 255])
print(data.count, data.map { String(format: "%02x", $0) }.joined(), data[2])
print(Data("foo".utf8).base64EncodedString(), String(data: Data(base64Encoded: "Zm9v")!, encoding: .utf8)!)
var d = Data()
d.append(Data([7]))
print(d.isEmpty, d == Data([7]), "é".data(using: .utf8)!.count)
"# => "3 0102ff 255\nZm9v foo\nfalse true 2";

    date_formatters: r#"
let f = DateFormatter()
f.dateFormat = "EEEE, MMM d 'at' HH:mm"
print(f.string(from: .now))
f.dateFormat = "yyyy-MM-dd"
print(f.date(from: "2024-02-29")!, f.date(from: "nope") == nil)
let g = DateFormatter()
g.dateStyle = .medium
g.timeStyle = .short
print(g.string(from: .now))
g.timeStyle = .none
g.doesRelativeDateFormatting = true
print(g.string(from: .now))
g.locale = Locale(identifier: "fr_FR")
g.doesRelativeDateFormatting = false
g.dateStyle = .long
print(g.string(from: .now))
print(ISO8601DateFormatter().string(from: .now), ISO8601DateFormatter().date(from: "2025-01-02T03:04:05Z")!)
let r = RelativeDateTimeFormatter()
print(r.localizedString(for: Date().addingTimeInterval(-7200), relativeTo: .now))
let c = DateComponentsFormatter()
c.allowedUnits = [.hour, .minute]
c.unitsStyle = .abbreviated
print(c.string(from: 5400)!)
c.allowedUnits = [.minute, .second]
c.unitsStyle = .positional
c.zeroFormattingBehavior = .pad
print(c.string(from: 65)!)
"# => "Monday, Jun 9 at 09:41\n2024-02-29 00:00:00 +0000 true\nJun 9, 2025 at 9:41\u{202f}AM\nToday\n9 juin 2025\n2025-06-09T09:41:00Z 2025-01-02 03:04:05 +0000\n2 hours ago\n1h 30m\n01:05";

    number_formatters: r#"
let n = NumberFormatter()
n.numberStyle = .currency
n.currencyCode = "EUR"
print(n.string(from: 1234.5)!, n.string(from: NSNumber(value: 3))!)
n.maximumFractionDigits = 0
print(n.string(from: 1234)!)
let d = NumberFormatter()
d.numberStyle = .decimal
d.maximumFractionDigits = 1
print(d.string(from: 1234.56)!, d.number(from: "1,200.5")!)
d.numberStyle = .percent
print(d.string(from: 0.256)!)
d.numberStyle = .spellOut
print(d.string(from: 42)!)
d.numberStyle = .ordinal
print(d.string(from: 22)!)
print(ByteCountFormatter.string(fromByteCount: 1_500_000, countStyle: .file))
print(ListFormatter.localizedString(byJoining: ["a", "b", "c"]))
"# => "€1,234.50 €3.00\n€1,234\n1,234.6 1200.5\n25.6%\nforty-two\n22nd\n1.5 MB\na, b, and c";

    format_styles_of_stage_18: r#"
print([1, 2, 3].formatted(), ["a", "b"].formatted(.list(type: .or)))
print(12345.formatted(.number.notation(.compactName)), Duration.seconds(65).formatted(.time(pattern: .minuteSecond)))
print(Date().addingTimeInterval(-86400).formatted(.relative(presentation: .named)), 1500.formatted(.byteCount(style: .file)))
"# => "1, 2, and 3 a or b\n12K 1:05\nyesterday 2 kB";

    measurements: r#"
let t = Measurement(value: 20, unit: UnitTemperature.celsius)
print(t, t.formatted(), t.formatted(.measurement(width: .narrow, usage: .asProvided)))
let d: Measurement<UnitLength> = .init(value: 5, unit: .kilometers)
print(d.converted(to: .meters).value, d.formatted(.measurement(width: .wide)))
print((d + Measurement(value: 500, unit: .meters)).value, d > Measurement(value: 3, unit: UnitLength.miles))
let f = MeasurementFormatter()
f.unitOptions = .providedUnit
print(f.string(from: d))
"# => "20.0 °C 68°F 20°\n5000.0 3.1 miles\n5.5 true\n5 km";

    drand48_is_the_posix_generator: r#"
srand48(42)
print(drand48())
srand48(1)
print(drand48(), lrand48())
"# => "0.7445250000610066\n0.041630344771878214 976015093";

    locks_run_their_closures: r#"
let lock = NSLock()
lock.lock()
defer { lock.unlock() }
final class Counter: Sendable {
    let n = Mutex<Int>(0)
    func next() -> Int { n.withLock { $0 += 1; return $0 } }
}
let c = Counter()
_ = c.next()
print(c.next(), NSRecursiveLock().withLock { 3 })
let state = OSAllocatedUnfairLock(initialState: [Int]())
state.withLock { $0.append(4) }
print(state.withLock { $0.count })
let cache = NSCache<NSString, NSNumber>()
cache.setObject(4, forKey: "a")
print(cache.object(forKey: "a")!, cache.object(forKey: "b") == nil)
"# => "2 3\n1\n4 true";

    notifications_reach_their_observers: r#"
extension Notification.Name { static let changed = Notification.Name("changed") }
let token = NotificationCenter.default.addObserver(forName: .changed, object: nil, queue: .main) { note in
    print(note.name.rawValue, note.userInfo?["n"] as? Int ?? 0)
}
NotificationCenter.default.post(name: .changed, object: nil, userInfo: ["n": 2])
NotificationCenter.default.removeObserver(token)
NotificationCenter.default.post(name: .changed, object: nil)
"# => "changed 2";

    settings_and_process: r#"
UserDefaults.standard.register(defaults: ["r": 1.5])
UserDefaults.standard.set(5, forKey: "k")
print(UserDefaults.standard.integer(forKey: "k"), UserDefaults.standard.bool(forKey: "z"), UserDefaults.standard.double(forKey: "r"))
print(ProcessInfo.processInfo.environment["XCODE_RUNNING_FOR_PREVIEWS"] == "1", FileManager.default.fileExists(atPath: "x"))
"# => "5 false 1.5\ntrue false";

    logs_and_localized_text: r#"
let log = Logger(subsystem: "a", category: "b")
log.info("x \(3, privacy: .public)")
os_log("x %d", 3)
os_log(.error, "y")
print(NSLocalizedString("Hello", comment: ""), String(localized: "Hi \(3)"), NSLocalizedString("k", value: "v", comment: ""))
let key: String.LocalizationValue = "yo"
print(String(localized: key), String(localized: "k.title", defaultValue: "Title"))
"# => "Hello Hi 3 v\nyo Title";

    errors_of_foundation: r#"
do { throw NSError(domain: "x", code: 3, userInfo: [NSLocalizedDescriptionKey: "boom"]) } catch { print(error.localizedDescription) }
let r = Result { try JSONSerialization.jsonObject(with: Data("{\"a\":[1]}".utf8)) }
print(r)
let failed = Result { () throws -> Int in throw URLError(.timedOut) }
if case .failure(let e) = failed { print(e.localizedDescription) }
do { _ = try Data(contentsOf: URL(string: "https://a.b")!) } catch { print(error.localizedDescription) }
"# => "boom\nsuccess([\"a\": [1]])\nThe request timed out.\nThe Internet connection appears to be offline.";

    urls: r#"
let c = URLComponents(string: "https://a.b/c d?x=1&y=2")!
print(c.queryItems!.map(\.name), c.host!)
var d = URLComponents()
d.scheme = "https"
d.host = "api.x"
d.path = "/v1"
d.queryItems = [URLQueryItem(name: "q", value: "a b"), URLQueryItem(name: "n", value: "1")]
print(d.url!.absoluteString)
var request = URLRequest(url: d.url!)
request.httpMethod = "POST"
request.setValue("json", forHTTPHeaderField: "Accept")
print(request.httpMethod!, request.value(forHTTPHeaderField: "Accept")!)
print(URL(string: "https://a.b/c")!.appendingPathComponent("z").lastPathComponent)
"# => "[\"x\", \"y\"] a.b\nhttps://api.x/v1?q=a%20b&n=1\nPOST json\nz";

    option_sets_are_one_value: r#"
struct Flags: OptionSet {
    let rawValue: Int
    static let a = Flags(rawValue: 1)
    static let b = Flags(rawValue: 2)
    static let all: Flags = [.a, .b]
}
var f: Flags = [.a]
print(f.contains(.a), f.contains(.b), f.isEmpty, Flags.all.rawValue)
f.insert(.b)
f.remove(.a)
print(f == .b, f.union(.a) == .all, Flags().isEmpty)
"# => "true false false 3\ntrue true true";

    durations_add_up: r#"
let deadline = Duration.seconds(1) + .milliseconds(500)
print(deadline == .seconds(1.5), Duration.seconds(2) * 3 == .seconds(6))
"# => "true true";
}

#[test]
fn a_missing_file_throws_like_foundation() {
    expect_codes(
        "do { _ = try Data(contentsOf: URL(fileURLWithPath: \"/x/seed.json\")) } catch { print(error.localizedDescription) }",
        "The file “seed.json” couldn’t be opened because there is no such file.",
        &[],
    );
}

#[test]
fn deep_json_is_an_error_not_a_crash() {
    let e = eval(
        "let s = String(repeating: \"[\", count: 100000)\nprint((try? JSONDecoder().decode([Int].self, from: Data(s.utf8))) == nil)",
    );
    assert!(!e.output.contains("panicked"), "{}", e.output);
    assert_eq!(e.output.trim_end(), "true");
}
