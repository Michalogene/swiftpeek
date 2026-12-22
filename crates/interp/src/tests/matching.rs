//! Regular expressions and the device services (ADR-0033).

super::script_tests! {
    regex_literals_match_strings: r#"
let name = /[a-z0-9._]{3,20}/
print("lea.m".wholeMatch(of: name) != nil, "Léa M".wholeMatch(of: name) != nil)
let email = "to: jo@site.org".firstMatch(of: /([^@\s]+)@(?<host>[^@\s]+\.[^@\s]+)/)
if let m = email {
    print(m.1, m.host, m.output.0, m.range.lowerBound)
    let (whole, user, host) = m.output
    print(whole, user, host)
}
print("a1b22".matches(of: /\d+/).map { $0.output }, "a1b22".contains(/b\d/), "a1".contains(/^\d/))
print("2024-05-01".replacing(/(\d+)-(\d+)-(\d+)/, with: { m in "\(m.3)/\(m.2)/\(m.1)" }))
print("a, b;c".split(separator: /[,;]\s*/), "  x".trimmingPrefix(/\s+/), "abcab".ranges(of: /b/).count)
var t = "x1y2"
t.replace(/\d/, with: "-")
print(t, try! name.wholeMatch(in: "abc") != nil, "ABC".contains(/abc/.ignoresCase()))
"# => "true false\njo site.org jo@site.org 4\njo@site.org jo site.org\n[\"1\", \"22\"] true false\n01/05/2024\n[\"a\", \"b\", \"c\"] x 2\nx-y- true true";

    regex_from_a_string: r#"
do {
    let r = try Regex("(\\w+)=(\\w+)")
    if let m = "key=value".firstMatch(of: r) {
        print(m.output[1].substring ?? "none", m.output[2].substring ?? "none", m.output.count)
    }
    _ = try Regex("(")
} catch { print("bad:", error.localizedDescription) }
"# => "key value 3\nbad: a group is not closed";

    foundation_regular_expressions: r##"
let text = "Call 555-1234 or 555-9876"
print(text.range(of: "\\d{3}-\\d{4}", options: .regularExpression) != nil)
if let r = text.range(of: #"\d{3}-\d{4}"#, options: [.regularExpression, .backwards]) { print(text[r]) }
print(text.replacingOccurrences(of: "(\\d{3})-(\\d{4})", with: "$2.$1", options: .regularExpression))
print("Hello hello".replacingOccurrences(of: "HELLO", with: "x", options: .caseInsensitive))
let re = try! NSRegularExpression(pattern: "(\\d+)-(\\d+)", options: [.caseInsensitive])
let all = NSRange(text.startIndex..<text.endIndex, in: text)
for m in re.matches(in: text, range: all) {
    if let r = Range(m.range(at: 1), in: text) { print(text[r], m.numberOfRanges) }
}
print(re.firstMatch(in: text, options: [], range: NSRange(location: 0, length: text.utf16.count))?.range.location ?? -1)
print(re.stringByReplacingMatches(in: text, range: all, withTemplate: "<$2>"))
print(NSPredicate(format: "SELF MATCHES %@", "[A-Z]{2}\\d+").evaluate(with: "AB12"))
print(NSPredicate(format: "SELF MATCHES[c] %@", "[A-Z]+").evaluate(with: "ab1"))
print((try? NSRegularExpression(pattern: "[")) == nil)
"## => "true\n555-9876\nCall 1234.555 or 9876.555\nx x\n555 3\n555 3\n5\nCall <1234> or <9876>\ntrue\nfalse\ntrue";

    the_device_and_its_services: r#"
import UIKit
print(UIScreen.main.bounds.width, UIScreen.main.scale, UIDevice.current.userInterfaceIdiom == .phone)
UIPasteboard.general.string = "copied"
print(UIPasteboard.general.string ?? "", UIPasteboard.general.hasStrings, UIPasteboard.general.changeCount)
UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
print(UIApplication.shared.applicationState == .active, UIApplication.shared.connectedScenes.first == nil)
let g = UINotificationFeedbackGenerator()
g.prepare()
g.notificationOccurred(.success)
UIImpactFeedbackGenerator(style: .soft).impactOccurred(intensity: 0.4)
UISelectionFeedbackGenerator().selectionChanged()
print(UIDevice.current.systemName, UIApplication.didBecomeActiveNotification.rawValue)
let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first?.windows.first { $0.isKeyWindow }
print(scene?.safeAreaInsets.top ?? 0)
"# => "402.0 3.0 true\ncopied true 1\ntrue true\niOS UIApplicationDidBecomeActiveNotification\n0";

    casts_to_generic_parameters: r#"
func cast<T>(_ v: Any, to type: T.Type) -> T? { v as? T }
func holds<T>(_ v: Any, _ type: T.Type) -> Bool { v is T }
struct P { var x = 1 }
print(cast("a", to: String.self) ?? "nil", cast("a", to: Int.self) == nil, cast(P(), to: P.self)?.x ?? 0)
print(holds(1, Int.self), holds(1, String.self), cast([1], to: [Int].self)?.count ?? 0)
"# => "a true 1\ntrue false 1";

    url_tasks_keep_their_request: r#"
let request = URLRequest(url: URL(string: "https://example.org/a")!)
let task = URLSession.shared.dataTask(with: request)
task.setValue(URLRequest(url: URL(string: "https://example.org/b")!), forKey: "currentRequest")
task.taskDescription = "sync"
print(task.originalRequest?.url?.path ?? "", task.currentRequest?.url?.path ?? "", task.taskDescription ?? "")
"# => "/a /b sync";
}
