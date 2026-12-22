//! Runtime traps, unsupported code and limits: every case must end with diagnostics, never a
//! panic or a hang.

use super::{eval, eval_with, expect_codes};
use crate::{Config, Limits};

#[test]
fn integer_overflow_traps() {
    expect_codes(
        "print(1)\nlet x = Int.max + 1\nprint(x)",
        "1",
        &["runtime.fault"],
    );
    expect_codes("let x = Int.min * -1\nprint(x)", "", &["runtime.fault"]);
    expect_codes("var x = Int.max\nx += 1", "", &["runtime.fault"]);
}

#[test]
fn division_by_zero_traps() {
    expect_codes("let z = 0\nprint(1 / z)", "", &["runtime.fault"]);
    expect_codes("let z = 0\nprint(1 % z)", "", &["runtime.fault"]);
    // Floating-point division by zero is not a trap.
    super::check("print(1.0 / 0.0, -1.0 / 0.0)", "inf -inf");
}

#[test]
fn index_out_of_range_traps() {
    expect_codes("let a = [1, 2]\nprint(a[2])", "", &["runtime.fault"]);
    expect_codes("var a = [Int]()\na[0] = 1", "", &["runtime.fault"]);
    expect_codes("var a = [Int]()\na.removeLast()", "", &["runtime.fault"]);
    expect_codes("let a = [1, 2]\nprint(a[-1])", "", &["runtime.fault"]);
}

#[test]
fn force_unwrap_nil_traps() {
    expect_codes("let x: Int? = nil\nprint(x!)", "", &["runtime.fault"]);
    expect_codes(
        "let d = [String: Int]()\nprint(d[\"k\"]!)",
        "",
        &["runtime.fault"],
    );
}

#[test]
fn fatal_error_and_preconditions() {
    expect_codes(
        "print(\"a\")\nfatalError(\"boom\")",
        "a",
        &["runtime.fault"],
    );
    expect_codes("precondition(1 > 2, \"no\")", "", &["runtime.fault"]);
    expect_codes("assert(false)", "", &["runtime.fault"]);
    expect_codes("preconditionFailure()", "", &["runtime.fault"]);
}

#[test]
fn uncaught_error_is_reported() {
    expect_codes(
        "enum E: Error { case x }\nfunc f() throws { throw E.x }\ntry f()\nprint(\"no\")",
        "",
        &["runtime.fault"],
    );
    expect_codes(
        "enum E: Error { case x }\nfunc f() throws -> Int { throw E.x }\nprint(try! f())",
        "",
        &["runtime.fault"],
    );
}

#[test]
fn unknown_names_become_placeholders() {
    expect_codes(
        "let x = undefinedThing\nprint(\"after\")",
        "after",
        &["runtime.unknown-symbol"],
    );
    expect_codes(
        "let s = \"a\"\nlet y = s.noSuchMember\nprint(\"after\")",
        "after",
        &["runtime.unknown-member"],
    );
    expect_codes(
        "let y = undefinedFunction(1, 2)\nprint(\"after\")",
        "after",
        &["runtime.unknown-symbol"],
    );
}

#[test]
fn placeholders_do_not_cascade() {
    // A placeholder flows through operators, calls and control flow without new errors.
    let e = eval(
        "let x = mystery\nlet y = x + 1\nif y > 2 { print(\"a\") }\nswitch x { case 1: print(\"one\"); default: print(\"d\") }\nprint(\"end\")",
    );
    assert!(e.output.ends_with("end\n"), "output: {}", e.output);
    assert!(
        e.diagnostics
            .iter()
            .all(|d| d.severity != swiftpeek_index::Severity::Error),
        "{}",
        super::diag_lines(&e)
    );
}

#[test]
fn infinite_loop_runs_out_of_fuel() {
    expect_codes("var i = 0\nwhile true { i += 1 }", "", &["runtime.fuel"]);
    expect_codes("repeat { } while true", "", &["runtime.fuel"]);
}

#[test]
fn infinite_recursion_hits_the_call_limit() {
    expect_codes(
        "func f(_ n: Int) -> Int { f(n + 1) }\nprint(f(0))",
        "",
        &["runtime.recursion"],
    );
    expect_codes(
        "func a(_ n: Int) -> Int { b(n) }\nfunc b(_ n: Int) -> Int { a(n) }\nprint(a(0))",
        "",
        &["runtime.recursion"],
    );
}

#[test]
fn recursion_within_the_limit_works() {
    super::check(
        "func depth(_ n: Int) -> Int { n == 0 ? 0 : 1 + depth(n - 1) }\nprint(depth(150))",
        "150",
    );
}

#[test]
fn recursive_computed_property_is_bounded() {
    expect_codes(
        "struct S { var x: Int { x + 1 } }\nprint(S().x)",
        "",
        &["runtime.recursion"],
    );
}

#[test]
fn deep_expression_nesting_does_not_overflow() {
    let deep = format!(
        "let x = {}1{}\nprint(\"ok\")",
        "(".repeat(180),
        ")".repeat(180)
    );
    let e = eval(&deep);
    assert_eq!(e.output, "ok\n", "{}", super::diag_lines(&e));
    let deep_closures = format!(
        "let f = {}0{}\nprint(\"ok\")",
        "{ ".repeat(150),
        " }()".repeat(150)
    );
    let e = eval(&deep_closures);
    assert!(e.output.ends_with("ok\n"), "{}", super::diag_lines(&e));
}

#[test]
fn huge_collections_hit_the_size_limit() {
    expect_codes(
        "let a = Array(repeating: 0, count: 100_000_000)\nprint(a.count)",
        "",
        &["runtime.limit"],
    );
    expect_codes(
        "let r = Array(0..<100_000_000)\nprint(r.count)",
        "",
        &["runtime.limit"],
    );
    expect_codes(
        "var s = \"ab\"\nfor _ in 0..<40 { s += s }\nprint(s.count)",
        "",
        &["runtime.limit"],
    );
    expect_codes(
        "let s = String(repeating: \"x\", count: 1 << 40)\nprint(s.count)",
        "",
        &["runtime.limit"],
    );
}

#[test]
fn custom_limits_apply() {
    let config = Config {
        limits: Limits {
            fuel: 1_000,
            ..Limits::default()
        },
        ..Config::default()
    };
    let e = eval_with(
        "var s = 0\nfor i in 0..<100_000 { s += i }\nprint(s)",
        config,
    );
    assert!(
        e.diagnostics.iter().any(|d| d.code == "runtime.fuel"),
        "{}",
        super::diag_lines(&e)
    );
    assert!(e.steps <= 1_100, "steps: {}", e.steps);
}

#[test]
fn unsupported_constructs_are_diagnosed() {
    expect_codes(
        "let r = /(?C)a/\nprint(\"after\")",
        "after",
        &["runtime.unsupported"],
    );
}

#[test]
fn type_mismatches_are_reported_not_panics() {
    let cases = [
        "let a = \"x\" * 2",
        "let a = [1] + 1",
        "let a = true + 1",
        "var a = 1\na.append(2)",
        "for x in 5 { print(x) }",
        "let (a, b) = 1",
        "let f = 3\nf()",
        "enum E { case a }\nlet e = E(rawValue: 1)",
    ];
    for src in cases {
        let e = eval(src);
        assert!(!e.output.contains("panicked"), "{src}");
        assert!(!e.diagnostics.is_empty(), "no diagnostic for:\n{src}");
    }
}

#[test]
fn broken_syntax_never_panics() {
    let cases = [
        "let x = ",
        "func f( { ",
        "struct { var }",
        "print(\"unterminated",
        "if { } else",
        "switch x { case",
        "let a = [1, 2,",
        "x.y.z(",
        "}}}}",
        "enum E: { case }",
        "var body: some View { Text(",
        "@State var x",
        "for in { }",
        "let x = 1 +* 2",
        "#if\n#endif",
        "class C: C {}\nlet c = C()",
        "struct S { var s: S }\nlet s = S(s: S(s: S()))",
        "protocol P: P {}",
        "typealias A = A\nlet a: A = 1",
        "extension Int { var x: Int { self.x } }\nprint(1.x)",
    ];
    for src in cases {
        let e = eval(src);
        assert!(!e.output.contains("panicked"), "panicked on:\n{src}");
    }
}

#[test]
fn faults_carry_locations() {
    let e = eval("let a = [1]\n\nprint(a[5])");
    let d = e
        .diagnostics
        .iter()
        .find(|d| d.code == "runtime.fault")
        .expect("a fault");
    assert_eq!(d.range.map(|r| r.start.line), Some(3), "{d:?}");
    assert_eq!(d.file, "main.swift");
}
