//! Strings, characters, numbers and math functions.

use super::script_tests;

// Strings.
script_tests! {
    string_interpolation: "let n = 3\nlet name = \"Ann\"\nprint(\"\\(name) has \\(n * 2) items\")" => "Ann has 6 items";
    string_interpolation_double: "let d = 2.5\nprint(\"v=\\(d) w=\\(d * 2)\")" => "v=2.5 w=5.0";
    string_interpolation_nested_call: "func f(_ x: Int) -> String { \"<\\(x)>\" }\nprint(\"a\\(f(1))b\")" => "a<1>b";
    string_interpolation_array: "print(\"\\([1, 2])\")" => "[1, 2]";
    string_concat: "let a = \"x\" + \"y\"\nprint(a + String(3))" => "xy3";
    string_count_unicode: "print(\"café\".count, \"👍🏽\".count, \"\".count)" => "4 1 0";
    string_is_empty: "print(\"\".isEmpty, \" \".isEmpty)" => "true false";
    string_case: "print(\"Hello\".uppercased(), \"Hello\".lowercased(), \"hello world\".capitalized)" => "HELLO hello Hello World";
    string_prefix_suffix_tests: "let s = \"SwiftPeek\"\nprint(s.hasPrefix(\"Swift\"), s.hasSuffix(\"Peek\"), s.contains(\"tP\"))" => "true true true";
    string_contains_char: "print(\"abc\".contains(\"b\"), \"abc\".contains(where: { $0 == \"z\" }))" => "true false";
    string_split: "print(\"a,b,,c\".split(separator: \",\"))" => "[\"a\", \"b\", \"c\"]";
    string_split_space: "print(\"one two  three\".split(separator: \" \").map(String.init))" => "[\"one\", \"two\", \"three\"]";
    string_components: "print(\"a-b-c\".components(separatedBy: \"-\"))" => "[\"a\", \"b\", \"c\"]";
    string_replacing: "print(\"a.b.c\".replacingOccurrences(of: \".\", with: \"/\"))" => "a/b/c";
    string_trimming: "print(\"  hi  \".trimmingCharacters(in: .whitespaces) + \"|\")" => "hi|";
    string_trimming_newlines: "print(\"\\n x \\n\".trimmingCharacters(in: .whitespacesAndNewlines) + \"|\")" => "x|";
    string_reversed: "print(String(\"abc\".reversed()))" => "cba";
    string_chars_array: "print(Array(\"hey\"))" => "[\"h\", \"e\", \"y\"]";
    string_iterate_chars: "for c in \"ab\" { print(c) }" => "a\nb";
    string_first_last: "let s = \"xyz\"\nprint(s.first!, s.last!, \"\".first == nil)" => "x z true";
    string_prefix_count: "print(String(\"abcdef\".prefix(3)), String(\"abcdef\".suffix(2)), String(\"abc\".dropFirst()))" => "abc ef bc";
    string_repeating: "print(String(repeating: \"ab\", count: 3), String(repeating: \"-\", count: 0) + \"|\")" => "ababab |";
    string_to_int: "print(Int(\"42\") ?? 0, Int(\"-7\") ?? 0, Int(\"4x\") == nil, Int(\" 4\") == nil)" => "42 -7 true true";
    string_to_double: "print(Double(\"2.5\") ?? 0, Double(\"x\") == nil)" => "2.5 true";
    string_from_values: "print(String(42), String(2.5), String(true), \"\\(false)\")" => "42 2.5 true false";
    string_describing: "struct P { var x = 1 }\nprint(String(describing: P()), String(describing: 3))" => "P(x: 1) 3";
    string_compare: "print(\"apple\" < \"banana\", \"a\" == \"a\", \"B\" < \"a\")" => "true true true";
    string_sorted_array: "print([\"pear\", \"Apple\", \"fig\"].sorted())" => "[\"Apple\", \"fig\", \"pear\"]";
    string_localized_compare: "print([\"pear\", \"Apple\", \"fig\"].sorted { $0.localizedCaseInsensitiveCompare($1) == .orderedAscending })" => "[\"Apple\", \"fig\", \"pear\"]";
    string_localized_contains: "print(\"Hello World\".localizedCaseInsensitiveContains(\"world\"), \"Hello\".localizedStandardContains(\"ELL\"))" => "true true";
    string_multiline: "let s = \"\"\"\n    line one\n      indented\n    \"\"\"\nprint(s)" => "line one\n  indented";
    string_raw: "print(#\"a\\nb \"q\"\"#)" => "a\\nb \"q\"";
    string_escapes: "print(\"tab\\tquote\\\"backslash\\\\ unicode\\u{1F600}\")" => "tab\tquote\"backslash\\ unicode😀";
    string_append: "var s = \"a\"\ns.append(\"b\")\ns.append(contentsOf: \"cd\")\nprint(s)" => "abcd";
    string_insert_remove: "var s = \"ac\"\ns.insert(\"b\", at: s.index(after: s.startIndex))\nprint(s)\ns.removeLast()\nprint(s)" => "abc\nab";
    string_index_ops: "let s = \"hello\"\nlet i = s.index(s.startIndex, offsetBy: 1)\nprint(s[i], s[s.startIndex..<i])" => "e h";
    string_first_index: "let s = \"a=b\"\nif let i = s.firstIndex(of: \"=\") { print(s[..<i], s[s.index(after: i)...]) }" => "a b";
    string_map_chars: "print(\"abc\".map { $0.uppercased() })" => "[\"A\", \"B\", \"C\"]";
    string_filter: "print(String(\"a1b2\".filter { $0.isLetter }))" => "ab";
    string_padding: "print(\"7\".padding(toLength: 3, withPad: \"0\", startingAt: 0))" => "700";
    string_format_float: "print(String(format: \"%.2f\", 3.14159), String(format: \"%d items\", 3))" => "3.14 3 items";
    string_format_padding: "print(String(format: \"%03d|%5.1f|%-3d|\", 7, 2.25, 4))" => "007|  2.2|4  |";
    string_format_string_arg: "print(String(format: \"%@ is %d\", \"x\", 1), String(format: \"%x %%\", 255))" => "x is 1 ff %";
    string_unicode_scalars_count: "print(\"é\".unicodeScalars.count, \"abc\".utf8.count)" => "1 3";
    string_optional_interpolation_default: "let n: String? = nil\nprint(\"name: \\(n ?? \"anon\")\")" => "name: anon";
    string_switch_prefix: "let s = \"#tag\"\nif s.hasPrefix(\"#\") { print(s.dropFirst()) }" => "tag";
    string_joined_lines: "print([\"a\", \"b\"].joined(separator: \"\\n\"))" => "a\nb";
    string_equality_case: "print(\"Ab\".lowercased() == \"ab\")" => "true";
    string_count_filter: "print(\"banana\".filter { $0 == \"a\" }.count)" => "3";
    string_starts_with: "print(\"abc\".starts(with: \"ab\"))" => "true";
}

// Characters.
script_tests! {
    char_properties: "let c: Character = \"a\"\nprint(c.isLetter, c.isNumber, Character(\"5\").isNumber, Character(\" \").isWhitespace)" => "true false true true";
    char_case: "print(Character(\"a\").isUppercase, Character(\"A\").isUppercase, Character(\"a\").uppercased())" => "false true A";
    char_ascii_value: "print(Character(\"A\").asciiValue ?? 0)" => "65";
    char_whole_number_value: "print(Character(\"7\").wholeNumberValue ?? -1)" => "7";
    char_to_string: "let c: Character = \"z\"\nprint(String(c) + \"!\")" => "z!";
    char_compare: "print(Character(\"a\") < Character(\"b\"))" => "true";
}

// Numbers and math.
script_tests! {
    int_from_double_truncates: "print(Int(3.9), Int(-3.9), Int(2.0))" => "3 -3 2";
    double_from_int: "print(Double(5), Double(5) / 2)" => "5.0 2.5";
    double_rounding: "print((2.5).rounded(), (3.5).rounded(), (-2.5).rounded(), (2.4).rounded(.up), (2.6).rounded(.down))" => "3.0 4.0 -3.0 3.0 2.0";
    double_floor_ceil: "print(floor(2.7), ceil(2.1), round(2.5), floor(-1.5))" => "2.0 3.0 3.0 -2.0";
    abs_min_max: "print(abs(-3), abs(-2.5), min(3, 1, 2), max(1.5, 2.5))" => "3 2.5 1 2.5";
    pow_sqrt: "print(pow(2.0, 10.0), sqrt(16.0), (9.0).squareRoot())" => "1024.0 4.0 3.0";
    double_pi: "print(Double.pi > 3.14, Double.pi < 3.15)" => "true true";
    truncating_remainder: "print((7.5).truncatingRemainder(dividingBy: 2))" => "1.5";
    is_multiple_of: "print(12.isMultiple(of: 3), 7.isMultiple(of: 2))" => "true false";
    int_signum: "print((-5).signum(), 0.signum(), 9.signum())" => "-1 0 1";
    quotient_remainder: "let (q, r) = 17.quotientAndRemainder(dividingBy: 5)\nprint(q, r)" => "3 2";
    double_infinity_nan: "print(Double.infinity > 1e308, (0.0 / 0.0).isNaN, 1.0 / 0.0)" => "true true inf";
    double_is_integer: "print((2.0).truncatingRemainder(dividingBy: 1) == 0, Double(Int(2.7)))" => "true 2.0";
    cgfloat_is_double: "let w: CGFloat = 10\nprint(w / 4)" => "2.5";
    float_type: "let f: Float = 1.5\nprint(f * 2)" => "3.0";
    int_description: "print(42.description, (-3).magnitude)" => "42 3";
    max_of_array_double: "print([1.5, 3.25, 2].max()!)" => "3.25";
    numeric_comparison_mixed_literals: "let d = 2.0\nprint(d > 1, d == 2)" => "true true";
    int_power_loop: "var p = 1\nfor _ in 0..<10 { p *= 2 }\nprint(p)" => "1024";
    hex_and_exponent_literals: "print(0x1p4, 1e3, 1_000.5)" => "16.0 1000.0 1000.5";
    trig: "print(sin(0.0), cos(0.0), atan2(0.0, 1.0))" => "0.0 1.0 0.0";
    log_exp: "print(exp(0.0), log(1.0), log10(100.0), log2(8.0))" => "1.0 0.0 2.0 3.0";
    min_max_strings: "print(min(\"b\", \"a\"), max(\"b\", \"a\"))" => "a b";
    clamp_idiom: "let v = 15\nprint(min(max(v, 0), 10))" => "10";
    double_formatted_default: "print((3.14159).formatted(.number.precision(.fractionLength(2))))" => "3.14";
    int_formatted_grouping: "print(1234567.formatted())" => "1,234,567";
    double_formatted_percent: "print((0.256).formatted(.percent))" => "25.6%";
    double_formatted_currency: "print((1234.5).formatted(.currency(code: \"USD\")))" => "$1,234.50";
}
