//! User types: structs, classes, enums, protocols and extensions, generics, property
//! observers and wrappers, key paths.

use super::script_tests;

// Structs.
script_tests! {
    struct_memberwise: "struct P { var x: Int; var y: Int }\nlet p = P(x: 1, y: 2)\nprint(p.x + p.y)" => "3";
    struct_memberwise_defaults: "struct P { var x = 0; var y = 5 }\nprint(P().y, P(x: 1).x, P(y: 2).y)" => "5 1 2";
    struct_description: "struct P { var x: Int; var y: Int }\nprint(P(x: 1, y: 2))" => "P(x: 1, y: 2)";
    struct_value_semantics: "struct P { var x: Int }\nvar a = P(x: 1)\nvar b = a\nb.x = 9\nprint(a.x, b.x)" => "1 9";
    method_sharing_a_property_name: r#"
struct Item { var name: String; var tag: Int }
final class Store {
    var items = [Item(name: "a", tag: 1), Item(name: "b", tag: 2), Item(name: "c", tag: 1)]
    var count: Int { items.count }
    func items(tagged tag: Int) -> [Item] { items.filter { $0.tag == tag } }
}
struct Box {
    var items = [1, 2, 3]
    func items(over n: Int) -> [Int] { items.filter { $0 > n } }
    mutating func add() { items.append(items(over: 0).count + 1) }
}
let s = Store()
print(s.items.count, s.items(tagged: 1).map(\.name), s.count)
var b = Box()
b.add()
print(b.items, b.items(over: 2))
"# => "3 [\"a\", \"c\"] 3\n[1, 2, 3, 4] [3, 4]";
    struct_method: "struct R { var w: Int; var h: Int\n func area() -> Int { w * h } }\nprint(R(w: 3, h: 4).area())" => "12";
    struct_mutating_method: r#"
struct Counter {
    var n = 0
    mutating func inc(by k: Int = 1) { n += k }
}
var c = Counter()
c.inc()
c.inc(by: 5)
print(c.n)
"# => "6";
    struct_computed_property: r#"
struct Temp {
    var celsius: Double
    var fahrenheit: Double { celsius * 9 / 5 + 32 }
}
print(Temp(celsius: 100).fahrenheit)
"# => "212.0";
    struct_computed_setter: r#"
struct Sq {
    var side = 1.0
    var area: Double {
        get { side * side }
        set { side = newValue.squareRoot() }
    }
}
var s = Sq()
s.area = 16
print(s.side)
"# => "4.0";
    struct_custom_init: r#"
struct P {
    let x: Int
    let label: String
    init(_ x: Int) { self.x = x; label = "p\(x)" }
}
print(P(4).label)
"# => "p4";
    struct_failable_init: r#"
struct Even {
    let n: Int
    init?(_ n: Int) { if n % 2 != 0 { return nil }; self.n = n }
}
print(Even(4)?.n ?? -1, Even(3)?.n ?? -1)
"# => "4 -1";
    struct_static_members: r#"
struct Config {
    static let version = 3
    static var count = 0
    static func describe() -> String { "v\(version)" }
}
Config.count += 2
print(Config.version, Config.count, Config.describe())
"# => "3 2 v3";
    struct_nested_type: r#"
struct Outer {
    struct Inner { var v = 1 }
    var inner = Inner()
}
print(Outer().inner.v, Outer.Inner(v: 2).v)
"# => "1 2";
    struct_nested_mutation: r#"
struct Inner { var v = 0 }
struct Outer { var inner = Inner(); var list = [Inner()] }
var o = Outer()
o.inner.v = 3
o.list[0].v = 4
o.list.append(Inner(v: 5))
print(o.inner.v, o.list.map { $0.v })
"# => "3 [4, 5]";
    struct_property_observers: r#"
struct S {
    var v = 0 {
        willSet { print("will", newValue) }
        didSet { print("did", oldValue) }
    }
}
var s = S()
s.v = 5
"# => "will 5\ndid 0";
    struct_self_in_method: "struct P { var x = 2\n func doubled() -> P { P(x: self.x * 2) } }\nprint(P().doubled().x)" => "4";
    struct_equatable_synthesized: "struct P: Equatable { var x: Int; var y: Int }\nprint(P(x: 1, y: 2) == P(x: 1, y: 2), P(x: 1, y: 2) == P(x: 2, y: 1))" => "true false";
    struct_hashable_in_set: "struct P: Hashable { var x: Int }\nlet s: Set = [P(x: 1), P(x: 1), P(x: 2)]\nprint(s.count)" => "2";
    struct_comparable_custom: r#"
struct V: Comparable {
    var n: Int
    static func < (a: V, b: V) -> Bool { a.n < b.n }
}
print([V(n: 3), V(n: 1), V(n: 2)].sorted().map(\.n), V(n: 1) < V(n: 2))
"# => "[1, 2, 3] true";
    struct_custom_operator_func: r#"
struct Vec2 { var x: Int; var y: Int }
func + (a: Vec2, b: Vec2) -> Vec2 { Vec2(x: a.x + b.x, y: a.y + b.y) }
let v = Vec2(x: 1, y: 2) + Vec2(x: 10, y: 20)
print(v.x, v.y)
"# => "11 22";
    struct_static_operator: r#"
struct M { var v: Int
    static func * (a: M, k: Int) -> M { M(v: a.v * k) }
}
print((M(v: 3) * 4).v)
"# => "12";
    struct_custom_string_convertible: r#"
struct P: CustomStringConvertible {
    var x: Int
    var description: String { "P<\(x)>" }
}
print(P(x: 3), "\(P(x: 4))")
"# => "P<3> P<4>";
    struct_identifiable_id: "struct Item: Identifiable { let id: Int; var name: String }\nprint([Item(id: 2, name: \"b\")].map(\\.id))" => "[2]";
}

// Classes.
script_tests! {
    class_reference_semantics: r#"
class Box { var v: Int; init(v: Int) { self.v = v } }
let a = Box(v: 1)
let b = a
b.v = 7
print(a.v, a === b)
"# => "7 true";
    class_identity: "class C {}\nlet a = C(), b = C()\nprint(a === b, a !== b)" => "false true";
    class_inheritance_override: r#"
class Animal {
    let name: String
    init(name: String) { self.name = name }
    func sound() -> String { "..." }
    func describe() -> String { "\(name) says \(sound())" }
}
class Dog: Animal {
    override func sound() -> String { "woof" }
}
let animals: [Animal] = [Animal(name: "generic"), Dog(name: "Rex")]
for a in animals { print(a.describe()) }
"# => "generic says ...\nRex says woof";
    class_super_call: r#"
class A { func f() -> String { "A" } }
class B: A { override func f() -> String { super.f() + "B" } }
print(B().f())
"# => "AB";
    class_init_chain: r#"
class Base {
    var a: Int
    init(a: Int) { self.a = a }
}
class Derived: Base {
    var b: Int
    init(a: Int, b: Int) { self.b = b; super.init(a: a) }
}
let d = Derived(a: 1, b: 2)
print(d.a, d.b)
"# => "1 2";
    class_convenience_init: r#"
class P {
    var x: Int
    init(x: Int) { self.x = x }
    convenience init() { self.init(x: 42) }
}
print(P().x)
"# => "42";
    class_default_property_values: "class C { var n = 3; var s = \"a\" }\nlet c = C()\nc.n += 1\nprint(c.n, c.s)" => "4 a";
    class_type_check_and_cast: r#"
class A {}
class B: A { var extra = 5 }
let xs: [A] = [A(), B()]
print(xs.map { $0 is B })
if let b = xs[1] as? B { print(b.extra) }
print((xs[0] as? B)?.extra ?? -1)
"# => "[false, true]\n5\n-1";
    class_mutation_through_let: "class C { var n = 0 }\nlet c = C()\nfunc bump(_ c: C) { c.n += 1 }\nbump(c)\nbump(c)\nprint(c.n)" => "2";
    class_static_and_class_func: r#"
class Shape {
    class func name() -> String { "shape" }
    static let sides = 0
}
class Square: Shape { override class func name() -> String { "square" } }
print(Shape.name(), Square.name(), Shape.sides)
"# => "shape square 0";
    class_computed_property_override: r#"
class A { var title: String { "A" } }
class B: A { override var title: String { "B" } }
let x: A = B()
print(x.title)
"# => "B";
    class_observable_object_property: r#"
class Model {
    var items: [String] = []
    func add(_ s: String) { items.append(s) }
}
let m = Model()
m.add("x")
m.add("y")
print(m.items.count)
"# => "2";
    class_deinit_ignored: "class C { deinit { } }\nvar c: C? = C()\nc = nil\nprint(c == nil)" => "true";
}

// Enums.
script_tests! {
    enum_basic_switch: r#"
enum Dir { case north, south, east, west }
let d = Dir.east
switch d {
case .north, .south: print("vertical")
case .east, .west: print("horizontal")
}
"# => "horizontal";
    enum_print_case: "enum Dir { case north, south }\nprint(Dir.north, \"\\(Dir.south)\")" => "north south";
    enum_raw_int_auto: "enum N: Int { case zero, one, two, ten = 10, eleven }\nprint(N.two.rawValue, N.eleven.rawValue)" => "2 11";
    enum_raw_string_auto: "enum S: String { case alpha, beta = \"B\" }\nprint(S.alpha.rawValue, S.beta.rawValue)" => "alpha B";
    enum_init_raw_value: "enum N: Int { case a = 1, b = 2 }\nprint(N(rawValue: 2) == .b, N(rawValue: 9) == nil)" => "true true";
    enum_case_iterable: "enum C: CaseIterable { case r, g, b }\nprint(C.allCases.count, C.allCases.map { \"\\($0)\" })" => "3 [\"r\", \"g\", \"b\"]";
    enum_associated_values: r#"
enum Shape { case circle(radius: Double), rect(w: Double, h: Double) }
func area(_ s: Shape) -> Double {
    switch s {
    case .circle(let r): return 3 * r * r
    case let .rect(w, h): return w * h
    }
}
print(area(.circle(radius: 2)), area(.rect(w: 2, h: 3)))
"# => "12.0 6.0";
    enum_associated_print: "enum E { case a(Int), b(x: String) }\nprint(E.a(1), E.b(x: \"s\"))" => "a(1) b(x: \"s\")";
    enum_if_case: r#"
enum E { case on(Int), off }
let e = E.on(3)
if case .on(let n) = e, n > 2 { print("on", n) }
if case .off = e { print("off") } else { print("not off") }
"# => "on 3\nnot off";
    enum_methods_and_computed: r#"
enum Light {
    case red, green
    var next: Light { self == .red ? .green : .red }
    mutating func toggle() { self = next }
}
var l = Light.red
l.toggle()
print(l, l.next)
"# => "green red";
    enum_static_factory: "enum T { case a, b\n static var all: [T] { [.a, .b] } }\nprint(T.all.count)" => "2";
    enum_equality_with_payload: "enum E: Equatable { case n(Int), m }\nprint(E.n(1) == .n(1), E.n(1) == .n(2), E.m == .m)" => "true false true";
    enum_comparable_by_order: "enum P: Comparable { case low, mid, high }\nprint(P.low < .high, [P.high, .low, .mid].sorted().map { \"\\($0)\" })" => "true [\"low\", \"mid\", \"high\"]";
    enum_indirect_tree: r#"
indirect enum Expr {
    case num(Int)
    case add(Expr, Expr)
    case mul(Expr, Expr)
}
func ev(_ e: Expr) -> Int {
    switch e {
    case .num(let n): return n
    case .add(let a, let b): return ev(a) + ev(b)
    case .mul(let a, let b): return ev(a) * ev(b)
    }
}
print(ev(.add(.num(2), .mul(.num(3), .num(4)))))
"# => "14";
    enum_switch_where: r#"
enum Ship { case delivered(daysAgo: Int), pending }
for s in [Ship.delivered(daysAgo: 0), .delivered(daysAgo: 5), .pending] {
    switch s {
    case .delivered(let d) where d == 0: print("today")
    case .delivered(let d): print("\(d) days ago")
    case .pending: print("pending")
    }
}
"# => "today\n5 days ago\npending";
    enum_nested_in_struct: r#"
struct Event {
    enum Kind: String { case work, home }
    let kind: Kind
}
print(Event(kind: .home).kind.rawValue)
"# => "home";
    enum_implicit_member_in_comparison: "enum K { case a, b }\nlet k = K.b\nprint(k == .b, k != .a)" => "true true";
    enum_default_case_fallback: "enum K { case a, b, c }\nswitch K.c {\ncase .a: print(\"a\")\ndefault: print(\"other\")\n}" => "other";
    enum_optional_payload: r#"
enum R { case returned(reason: String?) }
for r in [R.returned(reason: "size"), .returned(reason: nil)] {
    if case .returned(let reason) = r { print(reason ?? "none") }
}
"# => "size\nnone";
}

// Protocols, extensions, generics.
script_tests! {
    protocol_conformance: r#"
protocol Shape { func area() -> Double }
struct Sq: Shape { var s: Double; func area() -> Double { s * s } }
struct Ci: Shape { var r: Double; func area() -> Double { 3 * r * r } }
let shapes: [any Shape] = [Sq(s: 2), Ci(r: 1)]
print(shapes.map { $0.area() })
"# => "[4.0, 3.0]";
    protocol_extension_default: r#"
protocol Greeter { var name: String { get } }
extension Greeter { func greet() -> String { "Hello, \(name)" } }
struct P: Greeter { let name: String }
print(P(name: "Ann").greet())
"# => "Hello, Ann";
    protocol_default_overridden: r#"
protocol Describable { func describe() -> String }
extension Describable { func describe() -> String { "default" } }
struct A: Describable {}
struct B: Describable { func describe() -> String { "custom" } }
print(A().describe(), B().describe())
"# => "default custom";
    protocol_is_check: "protocol P {}\nstruct A: P {}\nstruct B {}\nlet xs: [Any] = [A(), B()]\nprint(xs.map { $0 is P })" => "[true, false]";
    protocol_static_requirement: r#"
protocol Named { static var typeName: String { get } }
struct X: Named { static var typeName: String { "X" } }
print(X.typeName)
"# => "X";
    extension_adds_method: "extension Int { func squared() -> Int { self * self } }\nprint(5.squared())" => "25";
    extension_adds_computed: "extension String { var shout: String { uppercased() + \"!\" } }\nprint(\"hi\".shout)" => "HI!";
    extension_on_user_struct: "struct P { var x: Int }\nextension P { var double: Int { x * 2 } }\nprint(P(x: 4).double)" => "8";
    extension_conformance: r#"
struct P { var x: Int }
extension P: CustomStringConvertible { var description: String { "P\(x)" } }
print(P(x: 1))
"# => "P1";
    extension_static_member_on_array: "extension Array where Element == Int { var total: Int { reduce(0, +) } }\nprint([1, 2, 3].total)" => "6";
    generic_struct_stack: r#"
struct Stack<T> {
    private var items: [T] = []
    mutating func push(_ x: T) { items.append(x) }
    mutating func pop() -> T? { items.popLast() }
    var isEmpty: Bool { items.isEmpty }
}
var s = Stack<Int>()
s.push(1)
s.push(2)
print(s.pop() ?? 0, s.pop() ?? 0, s.isEmpty)
"# => "2 1 true";
    generic_constraint_comparable: "func largest<T: Comparable>(_ xs: [T]) -> T? { xs.max() }\nprint(largest([3, 9, 2]) ?? 0, largest([\"b\", \"a\"]) ?? \"\")" => "9 b";
    generic_where_clause: "func allEqual<T>(_ xs: [T]) -> Bool where T: Equatable { xs.allSatisfy { $0 == xs[0] } }\nprint(allEqual([1, 1]), allEqual([1, 2]))" => "true false";
    typealias_use: "typealias Score = Int\nlet s: Score = 5\nprint(s + 1)" => "6";
    some_return_type: "protocol P { var v: Int { get } }\nstruct A: P { var v = 3 }\nfunc make() -> some P { A() }\nprint(make().v)" => "3";
}

// Key paths and property wrappers.
script_tests! {
    key_path_map: "struct P { var name: String; var age: Int }\nlet ps = [P(name: \"a\", age: 3), P(name: \"b\", age: 1)]\nprint(ps.map(\\.name), ps.map(\\.age).reduce(0, +))" => "[\"a\", \"b\"] 4";
    key_path_subscript: "struct P { var age: Int }\nlet kp = \\P.age\nvar p = P(age: 3)\nprint(p[keyPath: kp])\np[keyPath: kp] = 9\nprint(p.age)" => "3\n9";
    key_path_sorted: "struct P { var n: Int }\nprint([P(n: 2), P(n: 1)].sorted { $0.n < $1.n }.map(\\.n))" => "[1, 2]";
    key_path_nested: "struct A { var b: B }\nstruct B { var c: Int }\nprint([A(b: B(c: 7))].map(\\.b.c))" => "[7]";
}

// Known gaps (ADR-0007): `lazy` initializers run eagerly; project property wrappers are not
// applied (a `runtime.unsupported` warning says so).
#[test]
#[ignore = "lazy initializers run eagerly (ADR-0007, known gap)"]
fn struct_lazy_property() {
    super::check(
        r#"
struct S {
    lazy var big: Int = { print("computing"); return 42 }()
}
var s = S()
print("before")
print(s.big)
print(s.big)
"#,
        "before\ncomputing\n42\n42",
    );
}

const CLAMPED: &str = r#"
@propertyWrapper
struct Clamped {
    private var value: Int
    init(wrappedValue: Int) { value = min(max(wrappedValue, 0), 10) }
    var wrappedValue: Int {
        get { value }
        set { value = min(max(newValue, 0), 10) }
    }
}
struct S { @Clamped var level = 50 }
var s = S()
print(s.level)
s.level = -4
print(s.level)
"#;

#[test]
#[ignore = "project property wrappers are not applied yet (ADR-0007, known gap)"]
fn property_wrapper_custom() {
    super::check(CLAMPED, "10\n0");
}

#[test]
fn property_wrapper_custom_is_diagnosed() {
    super::expect_codes(CLAMPED, "50\n-4", &["runtime.unsupported"]);
}
