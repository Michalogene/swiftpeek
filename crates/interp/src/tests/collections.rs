//! Arrays, dictionaries, sets, ranges and sequence algorithms.

use super::script_tests;

// Arrays.
script_tests! {
    array_literal_print: "print([1, 2, 3], [\"a\"], [Int]())" => "[1, 2, 3] [\"a\"] []";
    array_count_empty: "let a = [1, 2]\nprint(a.count, a.isEmpty, [Int]().isEmpty)" => "2 false true";
    array_subscript_get_set: "var a = [1, 2, 3]\na[0] = 10\nprint(a[0], a[2])" => "10 3";
    array_append_insert_remove: r#"
var a = [1, 2]
a.append(3)
a.append(contentsOf: [4, 5])
a.insert(0, at: 0)
let r = a.remove(at: 1)
print(a, r)
"# => "[0, 2, 3, 4, 5] 1";
    array_remove_first_last: "var a = [1, 2, 3, 4]\nlet f = a.removeFirst()\nlet l = a.removeLast()\nprint(f, l, a)" => "1 4 [2, 3]";
    array_remove_all_where: "var a = [1, 2, 3, 4, 5, 6]\na.removeAll { $0 % 2 == 0 }\nprint(a)" => "[1, 3, 5]";
    array_remove_all: "var a = [1, 2]\na.removeAll()\nprint(a, a.count)" => "[] 0";
    array_first_last: "let a = [4, 5, 6]\nprint(a.first ?? 0, a.last ?? 0, [Int]().first == nil)" => "4 6 true";
    array_plus: "print([1, 2] + [3], [1] + [])" => "[1, 2, 3] [1]";
    array_plus_equals: "var a = [1]\na += [2, 3]\nprint(a)" => "[1, 2, 3]";
    array_map_filter_reduce: "let a = [1, 2, 3, 4]\nprint(a.map { $0 * 10 }, a.filter { $0 > 2 }, a.reduce(1, *))" => "[10, 20, 30, 40] [3, 4] 24";
    array_reduce_into: "let w = [\"a\", \"b\", \"a\"]\nlet c = w.reduce(into: [String: Int]()) { $0[$1, default: 0] += 1 }\nprint(c[\"a\"] ?? 0, c[\"b\"] ?? 0)" => "2 1";
    array_compact_map: "print([\"1\", \"x\", \"3\"].compactMap { Int($0) })" => "[1, 3]";
    array_flat_map: "print([[1, 2], [3]].flatMap { $0 }, [1, 2].flatMap { [$0, $0] })" => "[1, 2, 3] [1, 1, 2, 2]";
    array_sorted_variants: "let a = [3, 1, 2]\nprint(a.sorted(), a.sorted(by: >), a.sorted { $0 > $1 }, a)" => "[1, 2, 3] [3, 2, 1] [3, 2, 1] [3, 1, 2]";
    array_sort_in_place: "var a = [\"b\", \"c\", \"a\"]\na.sort()\nprint(a)\na.sort(by: >)\nprint(a)" => "[\"a\", \"b\", \"c\"]\n[\"c\", \"b\", \"a\"]";
    array_sorted_stable: r#"
struct P { let k: Int; let n: String }
let ps = [P(k: 1, n: "a"), P(k: 0, n: "b"), P(k: 1, n: "c"), P(k: 0, n: "d")]
print(ps.sorted { $0.k < $1.k }.map(\.n))
"# => "[\"b\", \"d\", \"a\", \"c\"]";
    array_reversed: "print(Array([1, 2, 3].reversed()))\nvar a = [1, 2]\na.reverse()\nprint(a)" => "[3, 2, 1]\n[2, 1]";
    array_contains: "let a = [1, 2, 3]\nprint(a.contains(2), a.contains(9), a.contains { $0 > 2 })" => "true false true";
    array_first_where_index: "let a = [5, 6, 7, 6]\nprint(a.first { $0 > 5 } ?? 0, a.firstIndex(of: 6) ?? -1, a.lastIndex(of: 6) ?? -1, a.firstIndex { $0 == 9 } == nil)" => "6 1 3 true";
    array_min_max: "let a = [3, 8, 1]\nprint(a.min() ?? 0, a.max() ?? 0, [Int]().max() == nil)" => "1 8 true";
    array_min_max_by: "let w = [\"aaa\", \"b\", \"cc\"]\nprint(w.max { $0.count < $1.count } ?? \"\", w.min(by: { $0.count < $1.count }) ?? \"\")" => "aaa b";
    array_all_satisfy: "print([2, 4].allSatisfy { $0 % 2 == 0 }, [2, 3].allSatisfy { $0 % 2 == 0 }, [Int]().allSatisfy { $0 > 0 })" => "true false true";
    array_prefix_suffix_drop: "let a = [1, 2, 3, 4, 5]\nprint(Array(a.prefix(2)), Array(a.suffix(2)), Array(a.dropFirst()), Array(a.dropLast(2)))" => "[1, 2] [4, 5] [2, 3, 4, 5] [1, 2, 3]";
    array_prefix_while: "print(Array([1, 2, 5, 1].prefix(while: { $0 < 3 })))" => "[1, 2]";
    array_slice_range: "let a = [10, 20, 30, 40]\nprint(Array(a[1..<3]), Array(a[2...]), Array(a[..<1]))" => "[20, 30] [30, 40] [10]";
    array_slice_indices_preserved: "let a = [10, 20, 30, 40]\nlet s = a[2...]\nprint(s.first ?? 0, s.count)" => "30 2";
    array_joined: "print([\"a\", \"b\", \"c\"].joined(separator: \", \"), [\"x\", \"y\"].joined())" => "a, b, c xy";
    array_enumerated_map: "print([\"a\", \"b\"].enumerated().map { \"\\($0.offset):\\($0.element)\" })" => "[\"0:a\", \"1:b\"]";
    array_indices: "let a = [7, 8, 9]\nfor i in a.indices { print(i, a[i]) }" => "0 7\n1 8\n2 9";
    array_repeating: "print(Array(repeating: 0, count: 3), [String](repeating: \"x\", count: 2))" => "[0, 0, 0] [\"x\", \"x\"]";
    array_from_range: "print(Array(1...4), Array(0..<0))" => "[1, 2, 3, 4] []";
    array_zip: "print(zip([1, 2, 3], [\"a\", \"b\"]).map { \"\\($0)\\($1)\" })" => "[\"1a\", \"2b\"]";
    array_equality: "print([1, 2] == [1, 2], [1, 2] == [2, 1], [[1], [2]] == [[1], [2]])" => "true false true";
    array_swap_at: "var a = [1, 2, 3]\na.swapAt(0, 2)\nprint(a)" => "[3, 2, 1]";
    array_nested_mutation: "var g = [[0, 0], [0, 0]]\ng[1][0] = 5\nprint(g)" => "[[0, 0], [5, 0]]";
    array_value_semantics: "var a = [1, 2]\nvar b = a\nb.append(3)\nprint(a.count, b.count)" => "2 3";
    array_count_where: "print([1, 2, 3, 4].filter { $0 > 1 }.count)" => "3";
    array_for_each: "[1, 2].forEach { print($0) }" => "1\n2";
    array_split: "print([1, 0, 2, 3, 0, 4].split(separator: 0).map { Array($0) })" => "[[1], [2, 3], [4]]";
    array_last_where: "print([1, 2, 3, 4].last { $0 % 2 == 1 } ?? 0)" => "3";
    array_elements_equal: "print([1, 2].elementsEqual([1, 2]), [1].starts(with: [1]))" => "true true";
    array_of_optionals: "let a: [Int?] = [1, nil, 3]\nprint(a.compactMap { $0 }, a.count)" => "[1, 3] 3";
    array_sum_doubles: "print([1.5, 2.5].reduce(0, +))" => "4.0";
    array_typed_empty_append: "var a: [String] = []\na.append(\"x\")\nprint(a)" => "[\"x\"]";
    array_lazy_ignored: "print(Array([1, 2, 3].lazy.map { $0 * 2 }))" => "[2, 4, 6]";
    array_move: "var a = [\"a\", \"b\", \"c\"]\na.move(fromOffsets: IndexSet(integer: 0), toOffset: 3)\nprint(a)" => "[\"b\", \"c\", \"a\"]";
    array_remove_at_offsets: "var a = [\"a\", \"b\", \"c\"]\na.remove(atOffsets: IndexSet(integer: 1))\nprint(a)" => "[\"a\", \"c\"]";
}

// Dictionaries.
script_tests! {
    dict_literal_lookup: "let d = [\"a\": 1, \"b\": 2]\nprint(d[\"a\"] ?? 0, d[\"z\"] ?? 0, d.count)" => "1 0 2";
    dict_print_single: "print([\"a\": 1])" => "[\"a\": 1]";
    dict_empty_print: "let d: [String: Int] = [:]\nprint(d, d.isEmpty)" => "[:] true";
    dict_set_remove: "var d = [String: Int]()\nd[\"x\"] = 1\nd[\"y\"] = 2\nd[\"x\"] = nil\nprint(d.count, d[\"x\"] == nil)" => "1 true";
    dict_default_subscript: "var d: [String: Int] = [:]\nfor w in [\"a\", \"b\", \"a\"] { d[w, default: 0] += 1 }\nprint(d[\"a\"]!, d[\"b\"]!)" => "2 1";
    dict_keys_values_sorted: "let d = [\"b\": 2, \"a\": 1, \"c\": 3]\nprint(d.keys.sorted(), d.values.sorted())" => "[\"a\", \"b\", \"c\"] [1, 2, 3]";
    dict_iteration_sorted: "let d = [\"b\": 2, \"a\": 1]\nfor (k, v) in d.sorted(by: { $0.key < $1.key }) { print(k, v) }" => "a 1\nb 2";
    dict_map_values: "let d = [\"a\": 1]\nprint(d.mapValues { $0 * 10 })" => "[\"a\": 10]";
    dict_filter: "let d = [\"a\": 1, \"b\": 5]\nprint(d.filter { $0.value > 2 }.keys.sorted())" => "[\"b\"]";
    dict_update_value: "var d = [\"a\": 1]\nlet old = d.updateValue(5, forKey: \"a\")\nprint(old ?? 0, d[\"a\"]!)" => "1 5";
    dict_remove_value: "var d = [\"a\": 1, \"b\": 2]\nlet r = d.removeValue(forKey: \"a\")\nprint(r ?? 0, d.count)" => "1 1";
    dict_grouping: "let g = Dictionary(grouping: [1, 2, 3, 4, 5]) { $0 % 2 }\nprint(g[0] ?? [], g[1] ?? [])" => "[2, 4] [1, 3, 5]";
    dict_unique_keys: "let d = Dictionary(uniqueKeysWithValues: [(\"a\", 1), (\"b\", 2)])\nprint(d[\"b\"]!)" => "2";
    dict_contains_key: "let d = [1: \"one\"]\nprint(d.keys.contains(1), d[2] == nil)" => "true true";
    dict_int_keys: "var d = [Int: String]()\nd[3] = \"c\"\nd[1] = \"a\"\nprint(d.keys.sorted())" => "[1, 3]";
    dict_nested_mutation: "var d: [String: [Int]] = [\"a\": [1]]\nd[\"a\"]?.append(2)\nprint(d[\"a\"]!)" => "[1, 2]";
    dict_values_reduce: "let d = [\"a\": 2, \"b\": 3]\nprint(d.values.reduce(0, +))" => "5";
    dict_map_to_array: "let d = [\"a\": 1]\nprint(d.map { \"\\($0.key)=\\($0.value)\" })" => "[\"a=1\"]";
    dict_compact_map_values: "let d = [\"a\": \"1\", \"b\": \"x\"]\nprint(d.compactMapValues { Int($0) })" => "[\"a\": 1]";
    dict_equality: "print([\"a\": 1, \"b\": 2] == [\"b\": 2, \"a\": 1])" => "true";
    dict_first_where: "let d = [\"a\": 1]\nprint(d.first { $0.value == 1 }?.key ?? \"\")" => "a";
}

// Sets.
script_tests! {
    set_basic: "var s: Set<Int> = [1, 2, 2, 3]\ns.insert(4)\ns.remove(1)\nprint(s.count, s.contains(2), s.contains(1))" => "3 true false";
    set_operations: r#"
let a: Set = [1, 2, 3]
let b: Set = [2, 3, 4]
print(a.union(b).sorted(), a.intersection(b).sorted(), a.subtracting(b).sorted(), a.symmetricDifference(b).sorted())
"# => "[1, 2, 3, 4] [2, 3] [1] [1, 4]";
    set_subset: "let a: Set = [1, 2]\nlet b: Set = [1, 2, 3]\nprint(a.isSubset(of: b), b.isSuperset(of: a), a.isDisjoint(with: [9]))" => "true true true";
    set_from_array: "print(Set([3, 1, 3]).sorted())" => "[1, 3]";
    set_insert_result: "var s: Set = [1]\nprint(s.insert(1).inserted, s.insert(2).inserted)" => "false true";
    set_toggle_membership: "var s = Set<String>()\nfor x in [\"a\", \"b\", \"a\"] { if s.contains(x) { s.remove(x) } else { s.insert(x) } }\nprint(s.sorted())" => "[\"b\"]";
    set_equality: "print(Set([1, 2]) == Set([2, 1]))" => "true";
}

// Ranges.
script_tests! {
    range_contains: "print((1...5).contains(5), (1..<5).contains(5), (0..<10) ~= 3)" => "true false true";
    range_count_bounds: "let r = 2..<7\nprint(r.count, r.lowerBound, r.upperBound, (1...3).count)" => "5 2 7 3";
    range_map_filter: "print((1...5).map { $0 * $0 }.filter { $0 > 4 })" => "[9, 16, 25]";
    range_reduce: "print((1...100).reduce(0, +))" => "5050";
    range_empty: "print((5..<5).isEmpty, (1...1).isEmpty)" => "true false";
    range_double_contains: "print((0.0...1.0).contains(0.5), (0.0..<1.0).contains(1.0))" => "true false";
    range_clamped: "print((0...10).clamped(to: 3...5))" => "3...5";
    range_print: "print(1...3, 0..<2)" => "1...3 0..<2";
    range_partial_from_in_switch: "for n in [1, 50] {\n switch n {\n case ..<10: print(\"low\")\n case 10...: print(\"high\")\n default: break\n }\n}" => "low\nhigh";
    range_reversed_array: "print(Array((0..<3).reversed()))" => "[2, 1, 0]";
    stride_array: "print(Array(stride(from: 1, to: 10, by: 4)))" => "[1, 5, 9]";
}
