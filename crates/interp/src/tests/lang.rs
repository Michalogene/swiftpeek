//! Core language: literals, operators, variables, control flow, functions, closures,
//! optionals, errors, `#if`.

use super::script_tests;

// Literals and arithmetic.
script_tests! {
    int_arithmetic: "print(7 + 2, 7 - 2, 7 * 2, 7 / 2, 7 % 3)" => "9 5 14 3 1";
    int_division_truncates: "print(-7 / 2, -7 % 3, 7 / -2)" => "-3 -1 -3";
    int_literal_forms: "print(0b1010, 0o17, 0xFF, 1_000_000)" => "10 15 255 1000000";
    precedence_mul_over_add: "print(2 + 3 * 4, (2 + 3) * 4, 10 - 4 - 3)" => "14 20 3";
    double_arithmetic: "print(7.0 / 2, 1.5 * 4, 0.1 + 0.2)" => "3.5 6.0 0.30000000000000004";
    double_printing: "print(1.0, 100000.0, 1e16, 1e-5, 0.5, -2.25)" => "1.0 100000.0 1e+16 1e-05 0.5 -2.25";
    double_third: "print(1.0 / 3)" => "0.3333333333333333";
    int_promoted_in_double_context: "let x: Double = 3\nprint(x / 2)" => "1.5";
    mixed_literal_double: "let x = 2 * 1.5\nprint(x)" => "3.0";
    int_literals_follow_the_other_operand: r#"
let index = 8
let x: Double = 18 + Double(index % 6) * 1.5
let y = Double(index % 6 + 1) / 2
let z: Double = Double(2 * index) + 1
let w = Double((index + 1) / 2)
print(x, y, z, w)
let half: Double = 1 / 2 + (3 - 2) / 4
print(half)
"# => "21.0 1.5 17.0 4.0\n0.75";
    unary_minus: "let a = 5\nprint(-a, -(-a), +a)" => "-5 5 5";
    wrapping_add: "print(Int.max &+ 1 == Int.min)" => "true";
    int_min_max: "print(Int.max, Int.min)" => "9223372036854775807 -9223372036854775808";
    bitwise_ops: "print(6 & 3, 6 | 3, 6 ^ 3, ~0, 1 << 4, 256 >> 2)" => "2 7 5 -1 16 64";
    comparison_chain: "print(1 < 2, 2 <= 2, 3 > 4, 3 >= 4, 1 == 1, 1 != 1)" => "true true false false true false";
    logic_short_circuit: r#"
func side() -> Bool { print("side"); return true }
print(false && side())
print(true || side())
print(true && side())
"# => "false\ntrue\nside\ntrue";
    logic_precedence: "print(true || false && false, !true || true)" => "true true";
    ternary: "let n = 5\nprint(n > 3 ? \"big\" : \"small\")" => "big";
    nested_ternary: "let n = 0\nprint(n > 0 ? \"pos\" : n < 0 ? \"neg\" : \"zero\")" => "zero";
    compound_assignment: "var x = 1\nx += 2\nx *= 3\nx -= 1\nx /= 2\nx %= 3\nprint(x)" => "1";
    string_compound: "var s = \"a\"\ns += \"b\"\nprint(s)" => "ab";
    double_compound: "var d = 1.0\nd *= 2.5\nd -= 0.5\nprint(d)" => "2.0";
    swap_tuple_assignment: "var a = 1\nvar b = 2\n(a, b) = (b, a)\nprint(a, b)" => "2 1";
    tuple_destructuring: "let (x, y) = (1, \"two\")\nprint(x, y)" => "1 two";
    tuple_labels: "let p = (x: 3, y: 4)\nprint(p.x + p.y, p.0)" => "7 3";
    tuple_ignore: "let (_, b, _) = (1, 2, 3)\nprint(b)" => "2";
    tuple_compare: "print((1, 2) < (1, 3), (2, 0) > (1, 9), (1, 2) == (1, 2))" => "true true true";
    print_separator_terminator: "print(1, 2, 3, separator: \"-\", terminator: \"!\\n\")\nprint(\"x\")" => "1-2-3!\nx";
    print_empty: "print()\nprint(\"a\")" => "\na";
    let_type_annotation: "let a: Int = 4\nlet b: String = \"s\"\nprint(a, b)" => "4 s";
    multiple_bindings: "let a = 1, b = 2\nprint(a + b)" => "3";
    shadowing_in_block: "let x = 1\ndo {\n let x = 2\n print(x)\n}\nprint(x)" => "2\n1";
    comments_ignored: "// line\n/* block */ print(1) // trailing" => "1";
    semicolons: "let a = 1; let b = 2; print(a + b)" => "3";
}

// Control flow.
script_tests! {
    if_else_chain: r#"
for n in [-1, 0, 5] {
    if n < 0 { print("neg") } else if n == 0 { print("zero") } else { print("pos") }
}
"# => "neg\nzero\npos";
    if_multiple_conditions: "let a = 3\nif a > 1, a < 5 { print(\"in\") }" => "in";
    guard_else_return: r#"
func f(_ x: Int) -> String {
    guard x > 0 else { return "no" }
    return "yes"
}
print(f(1), f(-1))
"# => "yes no";
    while_loop: "var i = 0\nvar s = 0\nwhile i < 5 { s += i; i += 1 }\nprint(s)" => "10";
    repeat_while: "var i = 10\nrepeat { i += 1 } while i < 5\nprint(i)" => "11";
    for_closed_range: "var s = 0\nfor i in 1...4 { s += i }\nprint(s)" => "10";
    for_half_open_range: "for i in 0..<3 { print(i, terminator: \" \") }\nprint()" => "0 1 2 ";
    for_empty_range: "for i in 0..<0 { print(i) }\nprint(\"done\")" => "done";
    for_where: "for i in 1...10 where i % 3 == 0 { print(i) }" => "3\n6\n9";
    for_underscore: "var c = 0\nfor _ in 1...3 { c += 1 }\nprint(c)" => "3";
    for_stride_to: "for i in stride(from: 0, to: 10, by: 3) { print(i) }" => "0\n3\n6\n9";
    for_stride_through: "for i in stride(from: 10, through: 0, by: -5) { print(i) }" => "10\n5\n0";
    for_stride_double: "for x in stride(from: 0.0, to: 1.0, by: 0.25) { print(x) }" => "0.0\n0.25\n0.5\n0.75";
    for_reversed: "for i in (1...3).reversed() { print(i) }" => "3\n2\n1";
    for_enumerated: "for (i, s) in [\"a\", \"b\"].enumerated() { print(i, s) }" => "0 a\n1 b";
    for_case_let: r#"
let xs: [Int?] = [1, nil, 3]
for case let x? in xs { print(x) }
"# => "1\n3";
    for_tuple_array: "for (a, b) in [(1, \"x\"), (2, \"y\")] { print(b, a) }" => "x 1\ny 2";
    break_and_continue: r#"
for i in 1...10 {
    if i % 2 == 0 { continue }
    if i > 7 { break }
    print(i)
}
"# => "1\n3\n5\n7";
    labeled_break: r#"
outer: for i in 1...3 {
    for j in 1...3 {
        if j == 2 { continue outer }
        if i == 3 { break outer }
        print(i, j)
    }
}
"# => "1 1\n2 1";
    switch_int_ranges: r#"
for n in [0, 5, 50, 500] {
    switch n {
    case 0: print("zero")
    case 1..<10: print("small")
    case 10...99: print("medium")
    default: print("large")
    }
}
"# => "zero\nsmall\nmedium\nlarge";
    switch_multiple_patterns: "let c = \"e\"\nswitch c {\ncase \"a\", \"e\", \"i\": print(\"vowel\")\ndefault: print(\"other\")\n}" => "vowel";
    switch_tuple_patterns: r#"
for p in [(0, 0), (1, 0), (0, 2), (3, 3)] {
    switch p {
    case (0, 0): print("origin")
    case (_, 0): print("x-axis")
    case (0, let y): print("y-axis \(y)")
    case let (x, y) where x == y: print("diagonal \(x)")
    default: print("other")
    }
}
"# => "origin\nx-axis\ny-axis 2\ndiagonal 3";
    switch_fallthrough: "switch 1 {\ncase 1:\n print(\"one\")\n fallthrough\ncase 2:\n print(\"two\")\ndefault:\n print(\"other\")\n}" => "one\ntwo";
    switch_string: "let s = \"b\"\nswitch s {\ncase \"a\": print(1)\ncase \"b\": print(2)\ndefault: print(3)\n}" => "2";
    switch_bool_tuple: "let a = true, b = false\nswitch (a, b) {\ncase (true, true): print(\"both\")\ncase (true, _): print(\"first\")\ndefault: print(\"none\")\n}" => "first";
    switch_break_in_case: "switch 3 {\ncase 3:\n if true { break }\n print(\"no\")\ndefault: print(\"d\")\n}\nprint(\"after\")" => "after";
    switch_expression: r#"
let n = 2
let word = switch n {
case 1: "one"
case 2: "two"
default: "many"
}
print(word)
"# => "two";
    if_expression: "let n = -3\nlet sign = if n < 0 { \"-\" } else { \"+\" }\nprint(sign)" => "-";
    defer_order: r#"
func f() {
    defer { print("first defer, runs last") }
    defer { print("second defer, runs first") }
    print("body")
}
f()
"# => "body\nsecond defer, runs first\nfirst defer, runs last";
    defer_on_early_return: r#"
func f(_ x: Int) -> Int {
    defer { print("cleanup") }
    if x > 0 { return 1 }
    return 0
}
print(f(1))
"# => "cleanup\n1";
    do_block_scope: "do { let a = 1; print(a) }" => "1";
}

// Functions.
script_tests! {
    func_basic: "func add(_ a: Int, _ b: Int) -> Int { a + b }\nprint(add(2, 3))" => "5";
    func_labels: "func greet(person name: String, from town: String) -> String { \"\\(name)/\\(town)\" }\nprint(greet(person: \"Ann\", from: \"Oslo\"))" => "Ann/Oslo";
    func_default_args: "func f(_ a: Int, b: Int = 10, c: Int = 100) -> Int { a + b + c }\nprint(f(1), f(1, b: 2), f(1, c: 3), f(1, b: 2, c: 3))" => "111 103 14 6";
    func_variadic: "func sum(_ xs: Int...) -> Int { xs.reduce(0, +) }\nprint(sum(), sum(1), sum(1, 2, 3))" => "0 1 6";
    func_inout: "func bump(_ x: inout Int) { x += 1 }\nvar v = 1\nbump(&v)\nbump(&v)\nprint(v)" => "3";
    func_inout_array_element: "func double(_ x: inout Int) { x *= 2 }\nvar a = [1, 2, 3]\ndouble(&a[1])\nprint(a)" => "[1, 4, 3]";
    func_recursion: "func fib(_ n: Int) -> Int { n < 2 ? n : fib(n - 1) + fib(n - 2) }\nprint(fib(15))" => "610";
    func_factorial: "func fact(_ n: Int) -> Int { n <= 1 ? 1 : n * fact(n - 1) }\nprint(fact(20))" => "2432902008176640000";
    func_nested: r#"
func outer() -> Int {
    func inner(_ x: Int) -> Int { x * 2 }
    return inner(21)
}
print(outer())
"# => "42";
    func_overload_by_label: r#"
func f(a: Int) -> String { "a" }
func f(b: Int) -> String { "b" }
print(f(a: 1), f(b: 1))
"# => "a b";
    func_overload_by_type: r#"
func f(_ x: Int) -> String { "int" }
func f(_ x: String) -> String { "string" }
print(f(1), f("s"))
"# => "int string";
    func_returns_tuple: "func mm(_ xs: [Int]) -> (min: Int, max: Int) { (xs.min()!, xs.max()!) }\nlet r = mm([3, 1, 4])\nprint(r.min, r.max)" => "1 4";
    func_generic: "func twice<T>(_ x: T) -> [T] { [x, x] }\nprint(twice(1), twice(\"a\"))" => "[1, 1] [\"a\", \"a\"]";
    func_as_value: "func sq(_ x: Int) -> Int { x * x }\nlet f = sq\nprint(f(5), [1, 2].map(sq))" => "25 [1, 4]";
    func_implicit_return: "func five() -> Int { 5 }\nprint(five())" => "5";
    func_void_return: "func hi() { print(\"hi\") }\nhi()" => "hi";
    func_early_return_void: "func f(_ b: Bool) { if b { return }\n print(\"ran\") }\nf(true)\nf(false)" => "ran";
    func_declared_after_use: "print(later())\nfunc later() -> Int { 7 }" => "7";
    func_mutual_recursion: r#"
func isEven(_ n: Int) -> Bool { n == 0 ? true : isOdd(n - 1) }
func isOdd(_ n: Int) -> Bool { n == 0 ? false : isEven(n - 1) }
print(isEven(10), isOdd(7))
"# => "true true";
}

// Closures.
script_tests! {
    closure_basic: "let add = { (a: Int, b: Int) -> Int in a + b }\nprint(add(1, 2))" => "3";
    closure_shorthand: "let xs = [3, 1, 2]\nprint(xs.sorted { $0 < $1 })" => "[1, 2, 3]";
    closure_trailing: "func apply(_ x: Int, _ f: (Int) -> Int) -> Int { f(x) }\nprint(apply(4) { $0 * 10 })" => "40";
    closure_captures_by_reference: r#"
var count = 0
let inc = { count += 1 }
inc()
inc()
print(count)
"# => "2";
    closure_counter_factory: r#"
func makeCounter() -> () -> Int {
    var n = 0
    return { n += 1; return n }
}
let c = makeCounter()
_ = c()
_ = c()
print(c())
let d = makeCounter()
print(d())
"# => "3\n1";
    closure_operator_reference: "print([1, 2, 3, 4].reduce(0, +), [3, 1, 2].sorted(by: >))" => "10 [3, 2, 1]";
    closure_multi_statement: "let f = { (x: Int) -> Int in\n let y = x * 2\n return y + 1\n}\nprint(f(3))" => "7";
    closure_no_params: "let f = { \"hi\" }\nprint(f())" => "hi";
    closure_capture_list: "var x = 1\nlet f = { [x] in x * 10 }\nx = 5\nprint(f())" => "10";
    closure_escaping_stored: r#"
var handlers: [() -> Void] = []
for i in 1...3 { handlers.append { print(i) } }
for h in handlers { h() }
"# => "1\n2\n3";
    closure_returning_closure: "let adder = { (a: Int) in { (b: Int) in a + b } }\nprint(adder(2)(3))" => "5";
    closure_immediately_called: "let v = { 6 * 7 }()\nprint(v)" => "42";
    closure_dollar_two: "let f: (Int, Int, Int) -> Int = { $0 + $1 * $2 }\nprint(f(1, 2, 3))" => "7";
    closure_param_names: "print([1, 2, 3].map { x in x * x })" => "[1, 4, 9]";
    closure_tuple_param_destructure: "let pairs = [(1, \"a\"), (2, \"b\")]\nprint(pairs.map { $0.1 + String($0.0) })" => "[\"a1\", \"b2\"]";
}

// Optionals.
script_tests! {
    optional_if_let: "let x: Int? = 3\nif let v = x { print(v) } else { print(\"nil\") }" => "3";
    optional_if_let_nil: "let x: Int? = nil\nif let v = x { print(v) } else { print(\"nil\") }" => "nil";
    optional_if_let_shorthand: "let name: String? = \"Ann\"\nif let name { print(name) }" => "Ann";
    optional_guard_let: "func f(_ x: Int?) -> Int {\n guard let x else { return -1 }\n return x * 2\n}\nprint(f(4), f(nil))" => "8 -1";
    optional_coalescing: "let a: Int? = nil\nlet b: Int? = 2\nprint(a ?? 0, b ?? 0, a ?? b ?? 9)" => "0 2 2";
    optional_chaining: r#"
struct P { var name: String }
let p: P? = P(name: "abc")
let q: P? = nil
print(p?.name.count ?? -1, q?.name.count ?? -1)
"# => "3 -1";
    optional_force_unwrap: "let x: Int? = 5\nprint(x! + 1)" => "6";
    optional_compare_nil: "let x: Int? = nil\nlet y: Int? = 1\nprint(x == nil, y == nil, y != nil, y == 1)" => "true false true true";
    optional_map: "let x: Int? = 4\nlet y: Int? = nil\nprint(x.map { $0 * 2 } ?? 0, y.map { $0 * 2 } ?? 0)" => "8 0";
    optional_flat_map: "let s: String? = \"12\"\nprint(s.flatMap { Int($0) } ?? 0)" => "12";
    optional_if_let_multiple: "let a: Int? = 1, b: Int? = 2\nif let a, let b, a < b { print(a + b) }" => "3";
    optional_if_case_some: "let x: Int? = 7\nif case .some(let v) = x { print(v) }" => "7";
    optional_switch: "let x: Int? = nil\nswitch x {\ncase .none: print(\"none\")\ncase .some(let v): print(v)\n}" => "none";
    optional_pattern_question: "let x: Int? = 2\nswitch x {\ncase let v?: print(\"got\", v)\ncase nil: print(\"nil\")\n}" => "got 2";
    optional_chain_method: "let xs: [Int]? = [1, 2]\nprint(xs?.first ?? 0, xs?.count ?? 0)" => "1 2";
    optional_assignment_through_chain: r#"
struct Box { var v = 1 }
var b: Box? = Box()
b?.v = 5
print(b!.v)
"# => "5";
    optional_while_let: "var stack = [1, 2, 3]\nwhile let top = stack.popLast() { print(top) }" => "3\n2\n1";
    optional_try_question: r#"
enum E: Error { case bad }
func f(_ x: Int) throws -> Int { if x < 0 { throw E.bad }; return x }
print((try? f(1)) ?? 0, (try? f(-1)) ?? 0)
"# => "1 0";
}

// Errors.
script_tests! {
    throw_catch: r#"
enum ParseError: Error { case empty, invalid(String) }
func parse(_ s: String) throws -> Int {
    if s.isEmpty { throw ParseError.empty }
    guard let n = Int(s) else { throw ParseError.invalid(s) }
    return n
}
for s in ["42", "", "x"] {
    do {
        print(try parse(s))
    } catch ParseError.empty {
        print("empty")
    } catch ParseError.invalid(let t) {
        print("invalid", t)
    }
}
"# => "42\nempty\ninvalid x";
    catch_generic_error_binding: r#"
struct MyError: Error { let code: Int }
do { throw MyError(code: 7) } catch { print((error as? MyError)?.code ?? 0) }
"# => "7";
    catch_let_typed: r#"
struct MyError: Error { let code: Int }
do { throw MyError(code: 3) } catch let e as MyError { print(e.code) } catch { print("other") }
"# => "3";
    rethrow_through_function: r#"
enum E: Error { case x }
func a() throws { throw E.x }
func b() throws { try a(); print("unreachable") }
do { try b() } catch { print("caught") }
"# => "caught";
    try_bang_success: "func f() throws -> Int { 1 }\nprint(try! f())" => "1";
    defer_runs_on_throw: r#"
enum E: Error { case x }
func f() throws { defer { print("deferred") }; throw E.x }
do { try f() } catch { print("caught") }
"# => "deferred\ncaught";
    result_type: r#"
enum E: Error { case x }
let ok: Result<Int, E> = .success(3)
let bad: Result<Int, E> = .failure(.x)
for r in [ok, bad] {
    switch r {
    case .success(let v): print("ok", v)
    case .failure: print("failed")
    }
}
"# => "ok 3\nfailed";
}

// Conditional compilation.
script_tests! {
    if_config_debug: "#if DEBUG\nprint(\"debug\")\n#else\nprint(\"release\")\n#endif" => "debug";
    if_config_os: "#if os(iOS)\nprint(\"ios\")\n#elseif os(macOS)\nprint(\"mac\")\n#endif" => "ios";
    if_config_can_import: "#if canImport(UIKit)\nprint(\"uikit\")\n#else\nprint(\"no\")\n#endif" => "uikit";
    if_config_not: "#if !DEBUG\nprint(\"a\")\n#else\nprint(\"b\")\n#endif" => "b";
    if_config_simulator: "#if targetEnvironment(simulator)\nprint(\"sim\")\n#endif" => "sim";
    if_config_unknown_flag: "#if SOME_FLAG\nprint(\"a\")\n#else\nprint(\"b\")\n#endif" => "b";
    if_config_swift_version: "#if swift(>=5.9)\nprint(\"new\")\n#endif" => "new";
}

#[test]
fn a_program_shares_the_bodies_of_its_files() {
    // A copy per program would double the memory of the prelude and slow every reload.
    let p = crate::Program::from_source(
        "a.swift",
        "func f() -> Int { 1 }\nstruct S { func g() { } }",
    );
    let parsed = &p.file(p.file_id("a.swift").unwrap()).unwrap().parsed;
    let written = parsed.ast.decls().find_map(|d| match &d.kind {
        swiftpeek_syntax::ast::DeclKind::Func(f) => f.body.as_ref(),
        _ => None,
    });
    let kept = p.funcs["f"][0].decl.body.as_ref();
    assert!(std::sync::Arc::ptr_eq(written.unwrap(), kept.unwrap()));
}
