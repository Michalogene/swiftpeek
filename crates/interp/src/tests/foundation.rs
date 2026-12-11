//! Foundation shims: deterministic `Date`, `UUID`, `Calendar`, formatting, random numbers.

use super::{eval_with, script_tests};
use crate::Config;

// Times use U+202F (narrow no-break space) before AM/PM, like Foundation since iOS 17.
script_tests! {
    date_now_is_configured: "print(Date().timeIntervalSince1970, Date.now == Date())" => "1749462060.0 true";
    date_description: "print(Date(timeIntervalSince1970: 0))" => "1970-01-01 00:00:00 +0000";
    date_arithmetic: "let d = Date(timeIntervalSince1970: 100)\nprint(d.addingTimeInterval(50).timeIntervalSince1970, d.timeIntervalSince(Date(timeIntervalSince1970: 40)))" => "150.0 60.0";
    date_plus_operator: "let d = Date(timeIntervalSince1970: 0) + 3600\nprint(d)" => "1970-01-01 01:00:00 +0000";
    date_minus_interval: "print(Date(timeIntervalSince1970: 7200) - 3600)" => "1970-01-01 01:00:00 +0000";
    date_comparison: "let a = Date(timeIntervalSince1970: 1)\nlet b = Date(timeIntervalSince1970: 2)\nprint(a < b, a == b, max(a, b) == b)" => "true false true";
    date_since_now: "print(Date(timeIntervalSinceNow: 60).timeIntervalSinceNow)" => "60.0";
    date_reference: "print(Date(timeIntervalSinceReferenceDate: 0))" => "2001-01-01 00:00:00 +0000";
    date_iso8601: "print(Date(timeIntervalSince1970: 1_767_225_600).ISO8601Format())" => "2026-01-01T00:00:00Z";
    date_formatted_default: "print(Date(timeIntervalSince1970: 1_767_225_600 + 9 * 3600 + 5 * 60).formatted())" => "1/1/2026, 9:05\u{202f}AM";
    date_formatted_styles: "let d = Date(timeIntervalSince1970: 1_767_225_600 + 13 * 3600)\nprint(d.formatted(date: .abbreviated, time: .omitted))\nprint(d.formatted(date: .long, time: .shortened))\nprint(d.formatted(date: .omitted, time: .shortened))" => "Jan 1, 2026\nJanuary 1, 2026 at 1:00\u{202f}PM\n1:00\u{202f}PM";
    date_formatted_fields: "let d = Date(timeIntervalSince1970: 1_767_225_600)\nprint(d.formatted(.dateTime.weekday(.wide).month().day()))" => "Thursday, Jan 1";
    date_formatted_year_month: "let d = Date(timeIntervalSince1970: 1_767_225_600)\nprint(d.formatted(.dateTime.month(.wide).year()))" => "January 2026";
    date_formatted_hour_minute: "let d = Date(timeIntervalSince1970: 1_767_225_600 + 15 * 3600 + 30 * 60)\nprint(d.formatted(.dateTime.hour().minute()))" => "3:30\u{202f}PM";
    calendar_components: r#"
let c = Calendar.current
let d = Date(timeIntervalSince1970: 1_749_462_060)
print(c.component(.year, from: d), c.component(.month, from: d), c.component(.day, from: d), c.component(.hour, from: d), c.component(.weekday, from: d))
"# => "2025 6 9 9 2";
    calendar_start_of_day: "let d = Calendar.current.startOfDay(for: Date(timeIntervalSince1970: 90_000))\nprint(d.timeIntervalSince1970)" => "86400.0";
    calendar_adding: r#"
let c = Calendar.current
let d = Date(timeIntervalSince1970: 1_767_225_600)
print(c.date(byAdding: .day, value: 2, to: d)!)
print(c.date(byAdding: .month, value: 1, to: d)!)
"# => "2026-01-03 00:00:00 +0000\n2026-02-01 00:00:00 +0000";
    calendar_is_date_in_today: "print(Calendar.current.isDateInToday(Date()), Calendar.current.isDateInToday(Date(timeIntervalSince1970: 0)))" => "true false";
    calendar_date_from_components: "let c = Calendar.current\nlet d = c.date(from: DateComponents(year: 2024, month: 2, day: 29))!\nprint(d)" => "2024-02-29 00:00:00 +0000";
    calendar_days_between: r#"
let c = Calendar.current
let a = Date(timeIntervalSince1970: 0)
let b = Date(timeIntervalSince1970: 5 * 86_400)
print(c.dateComponents([.day], from: a, to: b).day ?? -1)
"# => "5";
    uuid_deterministic_sequence: "let a = UUID()\nlet b = UUID()\nprint(a == b, a.uuidString.count, a.uuidString == UUID(uuidString: a.uuidString)!.uuidString)" => "false 36 true";
    uuid_invalid_string: "print(UUID(uuidString: \"nope\") == nil)" => "true";
    identifiable_uuid_default: "struct Item: Identifiable { let id = UUID(); var n: Int }\nlet xs = [Item(n: 1), Item(n: 2)]\nprint(xs[0].id != xs[1].id)" => "true";
    number_formatted_precision: "print((2.0).formatted(.number.precision(.fractionLength(1))), (1234.5678).formatted(.number.precision(.fractionLength(0))))" => "2.0 1,235";
    number_formatted_int: "print(42.formatted(), (-1500).formatted())" => "42 -1,500";
    number_formatted_double_default: "print((3.5).formatted(), (1000.25).formatted())" => "3.5 1,000.25";
    currency_euro: "print((9.9).formatted(.currency(code: \"EUR\")))" => "€9.90";
    measurement_like_interpolation: "let km = 3.456\nprint(\"\\(String(format: \"%.1f\", km)) km\")" => "3.5 km";
    random_in_range_bounded: "let r = Int.random(in: 1...6)\nprint(r >= 1 && r <= 6)" => "true";
    random_bool_type: "let b = Bool.random()\nprint(b == true || b == false)" => "true";
    shuffled_keeps_elements: "print([1, 2, 3, 4].shuffled().sorted())" => "[1, 2, 3, 4]";
    random_element_member: "let x = [5, 6, 7].randomElement()!\nprint([5, 6, 7].contains(x))" => "true";
    user_defaults_defaults: "print(UserDefaults.standard.integer(forKey: \"k\"), UserDefaults.standard.string(forKey: \"k\") == nil)" => "0 true";
    dispatch_async_does_not_run: "DispatchQueue.main.async { print(\"later\") }\nprint(\"now\")" => "now";
}

#[test]
fn random_numbers_follow_the_seed() {
    let src = "print(Int.random(in: 0..<1_000_000), Double.random(in: 0..<1), [1, 2, 3, 4, 5].shuffled())";
    let a = eval_with(src, Config::default());
    let b = eval_with(src, Config::default());
    assert_eq!(a.output, b.output);
    let other = Config {
        seed: 42,
        ..Config::default()
    };
    let c = eval_with(src, other);
    assert_ne!(
        a.output, c.output,
        "a different seed must give different numbers"
    );
}

#[test]
fn now_follows_the_config() {
    let config = Config {
        now: 0.0,
        ..Config::default()
    };
    let e = eval_with("print(Date())", config);
    assert_eq!(e.output, "1970-01-01 00:00:00 +0000\n");
}
