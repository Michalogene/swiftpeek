//! Unit tests of the syntax crate: CST summary, lowering, diagnostics, document edits.

use crate::ast::*;
use crate::*;

fn ast(src: &str) -> ParsedFile {
    parse_file(src)
}

fn first_decl(file: &ParsedFile) -> &Decl {
    file.ast.decls().next().expect("a declaration")
}

#[test]
fn empty_input_is_clean() {
    let s = parse("");
    assert!(s.is_clean());
    assert_eq!(s.lines, 0);
    assert!(s.top_level.is_empty());
    assert!((s.clean_ratio() - 1.0).abs() < f64::EPSILON);
    let f = parse_file("");
    assert!(f.ast.items.is_empty());
    assert!(f.diagnostics.is_empty());
}

#[test]
fn simple_view_is_clean_and_listed() {
    let src = "import SwiftUI\n\nstruct ContentView: View {\n    var body: some View {\n        Text(\"Hello\")\n    }\n}\n\n#Preview(\"Light\") {\n    ContentView()\n}\n";
    let s = parse(src);
    assert!(s.is_clean(), "{s}");
    let kinds: Vec<_> = s
        .top_level
        .iter()
        .map(|i| (i.kind.as_str(), i.name.as_deref()))
        .collect();
    assert_eq!(
        kinds,
        vec![
            ("import", Some("SwiftUI")),
            ("struct", Some("ContentView")),
            ("#Preview", Some("Light")),
        ]
    );
    assert_eq!(s.top_level[1].line, 3);
    assert_eq!(s.lines, 11);
}

#[test]
fn half_typed_file_keeps_healthy_parts() {
    let src = "import SwiftUI\n\nstruct A: View {\n    var body: some View {\n        Text(\"x\"\n    }\n}\n\nstruct B: View {\n    var body: some View { Text(\"b\") }\n}\n";
    let s = parse(src);
    assert!(!s.is_clean());
    assert!(
        s.top_level.iter().any(|i| i.name.as_deref() == Some("B")),
        "{s}"
    );
    let f = parse_file(src);
    assert!(f.has_errors());
    let names: Vec<_> = f.ast.decls().filter_map(Decl::name).collect();
    assert!(names.contains(&"B"), "{names:?}");
}

#[test]
fn garbage_never_panics() {
    for src in [
        "}}}}",
        "struct {",
        "\u{0}\u{1}\u{ffff}",
        "#Preview(",
        "\"\\(",
        "let x = [[[[",
        "if case let .a(",
        "func (",
        "x = \"\"\"\n",
        "#if\n#else\n#else\n#endif\n#endif",
        "@",
        "let r = #\"",
        "switch { case",
        "for in {",
        "{ [weak] in }",
    ] {
        let s = parse(src);
        assert!(s.clean_ratio() >= 0.0);
        let f = parse_file(src);
        let _ = f.dump_ast();
    }
}

#[test]
fn deep_nesting_does_not_overflow() {
    // 2 MiB is the documented minimum for front-end threads (debug build, ADR-0006).
    let handle = std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(|| {
            let src = format!("let x = {}1{}", "(".repeat(5_000), ")".repeat(5_000));
            let s = parse(&src);
            assert!(s.nodes > 5_000);
            let src = format!("let x = {}1{}", "[".repeat(3_000), "]".repeat(3_000));
            let f = parse_file(&src);
            assert!(
                f.diagnostics
                    .iter()
                    .any(|d| d.code == SyntaxDiagnosticCode::TooDeep),
                "{:?}",
                f.diagnostics
            );
            let chain = format!("let v = Text(\"a\"){}", ".padding()".repeat(2_000));
            let f = parse_file(&chain);
            let _ = f.dump_ast();
            let closures = format!("let c = {}1{}", "{ ".repeat(1_000), " }".repeat(1_000));
            let _ = parse_file(&closures).dump_ast();
        })
        .unwrap();
    handle.join().unwrap();
}

#[test]
fn lowers_a_view_struct() {
    let f = ast(
        "struct ContentView: View {\n    @State private var count = 0\n    @Environment(\\.dismiss) var dismiss\n    var body: some View {\n        VStack(spacing: 8) {\n            Text(\"Count: \\(count)\").font(.title)\n            Button(\"Add\") { count += 1 }\n        }\n    }\n}\n",
    );
    assert!(f.diagnostics.is_empty(), "{:?}", f.diagnostics);
    let decl = first_decl(&f);
    let DeclKind::Type(t) = &decl.kind else {
        panic!("{decl:?}")
    };
    assert_eq!(t.kind, TypeDeclKind::Struct);
    assert_eq!(t.name.name, "ContentView");
    assert!(t.inherits_from("View"));
    assert_eq!(t.members.len(), 3);
    let count = &t.members[0];
    assert!(count.has_attr("State"));
    assert!(count.has_modifier("private"));
    assert_eq!(count.name(), Some("count"));
    let dismiss = &t.members[1];
    let attr = dismiss.attr("Environment").unwrap();
    let args = attr.args.as_ref().unwrap();
    assert!(matches!(&args[0].value.kind, ExprKind::KeyPath(kp) if kp.components.len() == 1));
    let DeclKind::Var(body) = &t.members[2].kind else {
        panic!()
    };
    assert!(body.bindings[0].is_computed());
    let dump = f.dump_ast();
    assert!(dump.contains("(trailing"), "{dump}");
    assert!(dump.contains(".title"), "{dump}");
    assert!(dump.contains("(+= count 1)"), "{dump}");
}

#[test]
fn spans_point_at_source() {
    let src = "let greeting = \"hi\"\nText(greeting).bold()\n";
    let f = ast(src);
    let StmtKind::Expr(e) = &f.ast.items[1].kind else {
        panic!()
    };
    assert_eq!(f.text(e.span), "Text(greeting).bold()");
    let ExprKind::Call(call) = &e.kind else {
        panic!("{e:?}")
    };
    let ExprKind::Member { base, name } = &call.callee.kind else {
        panic!()
    };
    assert_eq!(f.text(base.span), "Text(greeting)");
    assert_eq!(f.text(name.span), "bold");
    assert_eq!(
        f.range(name.span).start,
        Position {
            line: 2,
            column: 16
        }
    );
}

#[test]
fn implicit_members_and_calls() {
    let f = ast("x.foregroundStyle(.red.opacity(0.5))\ny = .init(a: 1)\n");
    let dump = f.dump_ast();
    assert!(dump.contains("(call (. .red opacity) 0.5)"), "{dump}");
    assert!(dump.contains("(call .init (a: 1))"), "{dump}");
}

#[test]
fn if_conditions_and_patterns() {
    let f = ast(
        "if let y = opt, y > 2, case .some(let z) = w, var q { }\nswitch k {\ncase .a(let p, _), Foo.b: break\ncase let (a, b): break\ncase let x?: break\ncase is Int: break\ncase let n as Int: break\ncase 1...3: break\n@unknown default: break\n}\n",
    );
    assert!(f.diagnostics.is_empty(), "{:?}", f.diagnostics);
    let dump = f.dump_ast();
    for needle in [
        "(let? y = opt)",
        "(> y 2)",
        "(case (.some (let z)) = w)",
        "(var? q)",
        "(case (.a (let p) _) (~= (. Foo b))",
        "(case (let (tuple a b))",
        "(case (let (? x))",
        "(case (is Int)",
        "(case (let (as n Int))",
        "(case (~= (... 1 3))",
        "@unknown-default",
    ] {
        assert!(dump.contains(needle), "missing {needle} in\n{dump}");
    }
}

#[test]
fn strings_are_processed() {
    let f = ast(
        "let a = \"tab\\tq\\\"\\u{1F600}\"\nlet b = \"\"\"\n    one \\(x)\n      two\n    \"\"\"\nlet c = #\"raw \\n \\#(y)\"#\nlet d = \"\\(v, specifier: \"%.1f\")\"\n",
    );
    assert!(f.diagnostics.is_empty(), "{:?}", f.diagnostics);
    let inits: Vec<&Expr> = f
        .ast
        .decls()
        .filter_map(|d| match &d.kind {
            DeclKind::Var(v) => v.bindings[0].init.as_ref(),
            _ => None,
        })
        .collect();
    assert_eq!(inits[0].as_plain_string().unwrap(), "tab\tq\"\u{1F600}");
    let ExprKind::Str(b) = &inits[1].kind else {
        panic!()
    };
    assert_eq!(b.kind, StringKind::MultiLine);
    assert_eq!(b.segments.len(), 3, "{b:?}");
    assert_eq!(b.segments[0], StringSegment::Text("one ".to_owned()));
    assert_eq!(b.segments[2], StringSegment::Text("\n  two".to_owned()));
    let ExprKind::Str(c) = &inits[2].kind else {
        panic!()
    };
    assert_eq!(c.kind, StringKind::Raw(1));
    assert_eq!(c.segments[0], StringSegment::Text("raw \\n ".to_owned()));
    let ExprKind::Str(d) = &inits[3].kind else {
        panic!()
    };
    let StringSegment::Interpolation(args) = &d.segments[0] else {
        panic!("{d:?}")
    };
    assert_eq!(args.len(), 2);
    assert_eq!(args[1].label.as_ref().unwrap().name, "specifier");
}

#[test]
fn control_flow_statements() {
    let f = ast(
        "func f() throws {\n    outer: for i in 0..<3 where i > 0 { continue outer }\n    defer { cleanup() }\n    do { try g() } catch let e as MyErr { } catch { }\n    repeat { i += 1 } while i < 3\n    guard let q else { return }\n    throw E.bad\n}\n",
    );
    assert!(f.diagnostics.is_empty(), "{:?}", f.diagnostics);
    let dump = f.dump_ast();
    for needle in [
        "outer:",
        "(for @2:12 i (in (..< 0 3)) (where (> i 0)) (do (continue outer)))",
        "(defer @3:5 (call cleanup))",
        "(catch (as (let e) MyErr))",
        "(repeat @5:5",
        "(guard @6:5 (cond (let? q)) (else (return)))",
        "(throw (. E bad))",
    ] {
        assert!(dump.contains(needle), "missing {needle} in\n{dump}");
    }
}

#[test]
fn if_config_blocks_are_rebuilt() {
    let f = ast(
        "struct S {\n#if DEBUG\n    var a = 1\n#elseif os(iOS)\n    var a = 2\n#else\n    var a = 3\n#endif\n}\n#if canImport(UIKit)\nimport UIKit\n#endif\n",
    );
    assert!(f.diagnostics.is_empty(), "{:?}", f.diagnostics);
    let DeclKind::Type(t) = &first_decl(&f).kind else {
        panic!()
    };
    let DeclKind::IfConfig(c) = &t.members[0].kind else {
        panic!("{:?}", t.members)
    };
    let conds: Vec<_> = c.clauses.iter().map(|c| c.condition.as_deref()).collect();
    assert_eq!(conds, vec![Some("DEBUG"), Some("os(iOS)"), None]);
    assert!(c.clauses.iter().all(|c| c.items.len() == 1));
    let imports: Vec<_> = f
        .ast
        .decls()
        .filter_map(|d| match &d.kind {
            DeclKind::Import(i) => i.module(),
            _ => None,
        })
        .collect();
    assert_eq!(imports, vec!["UIKit"]);
    let f = ast("#endif\n#if A\nlet x = 1\n");
    let codes: Vec<_> = f.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(
        codes,
        vec![
            SyntaxDiagnosticCode::UnbalancedDirective,
            SyntaxDiagnosticCode::UnbalancedDirective
        ]
    );
}

#[test]
fn missing_expression_is_described() {
    let f = ast("Button(\"Count\") {\n    count +=\n}\n");
    let missing: Vec<_> = f
        .diagnostics
        .iter()
        .filter(|d| d.code == SyntaxDiagnosticCode::MissingToken)
        .collect();
    assert_eq!(missing.len(), 1, "{:?}", f.diagnostics);
    assert_eq!(missing[0].message, "Expected an expression after `+=`.");
    let f = ast("Image(systemName: \"star\"\nText(\"x\")\n");
    assert!(
        f.diagnostics.iter().any(|d| d.message == "Expected `)`."),
        "{:?}",
        f.diagnostics
    );
}

#[test]
fn declarations_of_every_kind() {
    let f = ast(
        "extension Foo: Bar where T: Equatable {\n    var c: Int { get { 1 } set { x = newValue } }\n    var w: Int = 0 { willSet { a() } didSet(old) { b() } }\n    init?(x: Int) throws(MyErr) { self.x = x }\n    subscript(i: Int) -> Int { i }\n    static func + (l: Foo, r: Foo) -> Foo { l }\n    func g<T: View, each U>(_ t: T, label b: String = \"x\", c: inout [Int], d: Int...) async -> some View where T.Body == Never { t }\n    typealias X = [String: Int]\n}\nenum E: Int { case a = 1, b(Int, label: String) }\nprotocol P { var x: Int { get set }\n func f()\n associatedtype A: Q = Int }\nlet cl = { [weak self, x = y] (a: Int, b) async throws -> Int in a }\ninfix operator ** : MultiplicationPrecedence\n#warning(\"todo\")\n",
    );
    assert!(f.diagnostics.is_empty(), "{:?}", f.diagnostics);
    let dump = f.dump_ast();
    for needle in [
        "(extension Foo @1:1\n  (: Bar)\n  (where T : Equatable)",
        "(get 1)",
        "(set (= x newValue))",
        "(willSet (call a))",
        "(didSet old (call b))",
        "(init? @4:5 (params (x : Int)) throws(MyErr)",
        "(subscript @5:5 (params (i : Int)) -> Int (get i))",
        "(func + @6:5 static (params (l : Foo) (r : Foo)) -> Foo (body l))",
        "<T: View, each U>",
        "(_ t : T)",
        "(label b : String = \"x\")",
        "(c inout : [Int])",
        "(d : Int ...)",
        "async\n    ->\n    some View\n    (where T.Body == Never)",
        "(typealias X @8:5 = [String: Int])",
        "(a = 1)",
        "(b (Int label: String))",
        "(var @11:14 x : Int (get <requirement>) (set <requirement>))",
        "(func f @12:2 (params))",
        "(associatedtype A @13:2 (: Q) = Int)",
        "(capture (weak self) (x = y))",
        "(params (a : Int) (b)) async throws -> Int a)",
        "(operator infix ** @15:1 : MultiplicationPrecedence)",
        "(#warning \"todo\" @16:1)",
    ] {
        assert!(dump.contains(needle), "missing {needle} in\n{dump}");
    }
}

#[test]
fn unsupported_syntax_is_reported_not_dropped() {
    let f = ast("let s = #keyPath(User.name)\n");
    let d = &f.diagnostics[0];
    assert_eq!(d.code, SyntaxDiagnosticCode::Unsupported);
    assert_eq!(d.code.severity(), Severity::Warning);
    assert!(
        f.dump_ast()
            .contains("(unsupported key_path_string_expression)")
    );
}

#[test]
fn document_edits_reparse() {
    let mut doc = Document::new("struct A {\n    var x = 1\n}\n");
    assert!(doc.parsed().diagnostics.is_empty());
    doc.set_source("struct A {\n    var x = 12\n    var y = \"é\"\n}\n");
    assert_eq!(doc.parsed().dump_ast(), parse_file(doc.source()).dump_ast());
    doc.edit(0, 6, "class").unwrap();
    assert!(doc.source().starts_with("class A"));
    assert_eq!(doc.parsed().dump_ast(), parse_file(doc.source()).dump_ast());
    let e_acute = doc.source().find('é').unwrap();
    assert_eq!(
        doc.edit(e_acute + 1, e_acute + 1, "x"),
        Err(EditError::NotCharBoundary)
    );
    assert_eq!(doc.edit(5, 2, ""), Err(EditError::OutOfBounds));
    doc.set_source("");
    assert!(doc.parsed().ast.items.is_empty());
}

/// Found by `cargo xtask fuzz`: with tree-sitter's incremental reparse, re-inserting this text
/// produced a different (error-free) tree than a fresh parse (`Capsule()` as a constructor,
/// `.white.opacity` as a type). `Document` now reparses from scratch (ADR-0006).
#[test]
fn edits_give_the_same_ast_as_a_fresh_parse() {
    let source = include_str!("../../../fuzz/regressions/incremental-ambiguity-player.swift");
    let cut = source.find("t artist = \"The Q").unwrap();
    check::check_incremental(source, cut, 17).unwrap();
    for cut in (0..source.len()).step_by(97) {
        check::check_incremental(source, cut, 13).unwrap();
    }
}

#[test]
fn constructor_callees_are_normalized() {
    let f = parse_file("let a = Capsule()\nlet b = Foo.Bar(x: 1)\nlet c = Box<Int>()\n");
    let dump = f.dump_ast();
    assert!(dump.contains("(let @1:1 a = (call Capsule))"), "{dump}");
    assert!(dump.contains("(call (. Foo Bar) (x: 1))"), "{dump}");
    assert!(dump.contains("(call (type Box<Int>))"), "{dump}");
}

/// Stage 3 lowering fixes: operator precedence rebuilt from the grammar's flat chains, prefix
/// operators before parentheses, `fallthrough`, typed catch patterns and `class func`.
#[test]
fn operator_precedence_is_rebuilt() {
    let f = parse_file(
        "let a = x && y >= 8 && !z\nlet b = !f || (n % 2 == 0 || n >= 10)\nlet c = s + p * Double(q)\nlet d = -(-a)\nlet e = !(t && u)\n",
    );
    assert!(f.diagnostics.is_empty(), "{:?}", f.diagnostics);
    let dump = f.dump_ast();
    for needle in [
        "(&& (&& x (>= y 8)) (prefix! z))",
        "(|| (prefix! f) (|| (== (% n 2) 0) (>= n 10)))",
        "(+ s (* p (call Double q)))",
        "(prefix- (prefix- a))",
        "(prefix! (&& t u))",
    ] {
        assert!(dump.contains(needle), "missing {needle} in\n{dump}");
    }
}

#[test]
fn fallthrough_catch_patterns_and_class_members() {
    let f = parse_file(
        "switch n {\ncase 1:\n  f()\n  fallthrough\ndefault: break\n}\ndo { try g() } catch E.bad(let m) { } catch E.empty { }\nclass C { class func make() -> C { C() }\n class var n: Int { 1 } }\n",
    );
    assert!(f.diagnostics.is_empty(), "{:?}", f.diagnostics);
    let dump = f.dump_ast();
    for needle in [
        "(do (call f) fallthrough)",
        "(catch (.bad (of (type E)) (let m))",
        "(catch (.empty (of (type E)))",
        "(func make @8:11 class",
        "class n : Int",
    ] {
        assert!(dump.contains(needle), "missing {needle} in\n{dump}");
    }
}

#[test]
fn nested_ternaries_are_right_associative() {
    let dump = ast("let s = a ? x : b ? y : c ? z : w\n").dump_ast();
    assert!(dump.contains("(?: a x (?: b y (?: c z w)))"), "{dump}");
    // Explicit parentheses keep their grouping.
    let dump = ast("let s = (a ? x : b) ? y : z\n").dump_ast();
    assert!(dump.contains("(?: (?: a x b) y z)"), "{dump}");
}

#[test]
fn try_and_await_cover_the_suffixes_on_their_right() {
    let dump = ast("let v = try? store.first(1) { x }\n").dump_ast();
    assert!(
        dump.contains("(try? (call (. store first) 1 (trailing"),
        "{dump}"
    );
    let dump = ast("let v = try await store.first(1) { x }.name\n").dump_ast();
    assert!(
        dump.contains("(try (await (. (call (. store first) 1 (trailing"),
        "{dump}"
    );
}

#[test]
fn members_of_generic_types_in_operator_chains() {
    let dump = ast("let v = a + Box<Int>.size * 2\n").dump_ast();
    assert!(
        dump.contains("(+ a (* (. (type Box<Int>) size) 2))"),
        "{dump}"
    );
    let dump = ast("let v = f(a.count + Box<[Int]>.make(3).b)\n").dump_ast();
    assert!(
        dump.contains("(+ (. a count) (. (call (. (type Box<[Int]>) make) 3) b))"),
        "{dump}"
    );
    // The dot belongs to the first operand, not to the chain.
    let dump = ast("let v = a > .zero * 2 && .b.c(1) + f(3) == d\n").dump_ast();
    assert!(
        dump.contains("(&& (> a (* .zero 2)) (== (+ (call (. .b c) 1) (call f 3)) d))"),
        "{dump}"
    );
    // Comparisons of values stay.
    let dump = ast("let v = a < b && c > .zero\n").dump_ast();
    assert!(dump.contains("(&& (< a b) (> c .zero))"), "{dump}");
}

#[test]
fn trailing_closure_after_a_ternary_belongs_to_its_last_operand() {
    let dump = ast("let v = q.isEmpty ? names : names.filter { $0 > 1 }\n").dump_ast();
    assert!(
        dump.contains("(?: (. q isEmpty) names (call (. names filter) (trailing"),
        "{dump}"
    );
}

#[test]
fn columns_after_a_regex_literal_count_characters() {
    // The content of the literal is replaced by one letter per byte before parsing.
    let source = "import SwiftUI\nmmport DesignKit\n\n/\u{fffd}\u{e9}/ The app's sc";
    let f = check::check_source(source).expect("ranges inside the file");
    let end = f.lines().position(source, source.len());
    assert_eq!(
        end,
        Position {
            line: 4,
            column: 18
        }
    );
    assert_eq!(f.diagnostics.last().map(|d| d.range.end), Some(end));
}
