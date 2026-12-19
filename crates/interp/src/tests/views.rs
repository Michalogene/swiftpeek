//! SwiftUI values: preview trees from in-memory sources, contextual implicit members,
//! builders, custom views, state, and interactions (tapping a button, flipping a toggle)
//! followed by a re-render.

use std::rc::Rc;

use swiftpeek_index::ProjectIndex;
use swiftpeek_syntax::Span;

use crate::interp::Flow;
use crate::value::{BindingValue, Func, NativeValue, Value};
use crate::{Config, Interp, Program};

/// Renders preview `n` of a single in-memory file `ContentView.swift`.
pub(super) fn preview_n(source: &str, n: usize) -> (String, Vec<String>) {
    let source = source.to_owned();
    crate::on_large_stack(move || {
        let mut index = ProjectIndex::new("in-memory");
        index.set_file("ContentView.swift", &source);
        match crate::evaluate_preview(&index, "ContentView.swift", n, Config::default()) {
            Some(e) => (
                e.tree,
                e.diagnostics
                    .iter()
                    .map(|d| format!("{}: {}", d.code, d.message))
                    .collect(),
            ),
            None => ("<no preview>".to_owned(), Vec::new()),
        }
    })
    .unwrap_or_else(|| ("<panicked>".to_owned(), Vec::new()))
}

/// Renders the first preview and asserts there is no diagnostic.
#[track_caller]
fn tree(source: &str) -> String {
    let (tree, diags) = preview_n(source, 0);
    assert!(
        diags.is_empty(),
        "diagnostics:\n{}\n--- tree ---\n{tree}",
        diags.join("\n")
    );
    tree
}

/// Asserts that the tree of the first preview equals `expected` (indentation-sensitive).
#[track_caller]
fn check_tree(source: &str, expected: &str) {
    let t = tree(source);
    assert_eq!(
        t.trim_end(),
        expected.trim_start_matches('\n').trim_end(),
        "\n--- got ---\n{t}"
    );
}

#[test]
fn text_with_implicit_members() {
    check_tree(
        r#"
import SwiftUI
#Preview {
    Text("Hi")
        .font(.headline)
        .foregroundStyle(.red)
        .padding(.horizontal, 8)
}
"#,
        r#"
Text("Hi")
  .font(Font.headline)
  .foregroundStyle(Color.red)
  .padding(Edge.Set.horizontal, 8.0)
"#,
    );
}

#[test]
fn stacks_and_builder_children() {
    check_tree(
        r#"
import SwiftUI
#Preview {
    VStack(alignment: .leading, spacing: 4) {
        Text("a")
        HStack {
            Image(systemName: "star")
            Spacer()
        }
    }
}
"#,
        r#"
VStack(alignment: HorizontalAlignment.leading, spacing: 4.0)
  Text("a")
  HStack
    Image(systemName: "star")
    Spacer
"#,
    );
}

#[test]
fn builder_if_else_and_switch() {
    let t = tree(
        r#"
import SwiftUI
struct V: View {
    let n = 2
    var flag = false
    var body: some View {
        VStack {
            if flag { Text("on") } else { Text("off") }
            if n > 5 { Text("big") }
            switch n {
            case 1: Text("one")
            case 2: Text("two")
            default: EmptyView()
            }
            if let s = Optional("x") { Text(s) }
        }
    }
}
#Preview { V() }
"#,
    );
    assert!(t.contains("Text(\"off\")"), "{t}");
    assert!(!t.contains("Text(\"on\")"), "{t}");
    assert!(!t.contains("big"), "{t}");
    assert!(
        t.contains("Text(\"two\")") && !t.contains("Text(\"one\")"),
        "{t}"
    );
    assert!(t.contains("Text(\"x\")"), "{t}");
}

#[test]
fn builder_for_each_rows() {
    let t = tree(
        r#"
import SwiftUI
struct Item: Identifiable { let id: Int; let name: String }
struct V: View {
    let items = [Item(id: 1, name: "a"), Item(id: 2, name: "b")]
    var body: some View {
        List {
            ForEach(items) { item in
                Text(item.name)
            }
            ForEach(0..<2, id: \.self) { i in Text("row \(i)") }
        }
    }
}
#Preview { V() }
"#,
    );
    for row in [
        "Text(\"a\")",
        "Text(\"b\")",
        "Text(\"row 0\")",
        "Text(\"row 1\")",
    ] {
        assert!(t.contains(row), "missing {row}:\n{t}");
    }
}

#[test]
fn custom_components_with_parameters_and_view_builder() {
    let t = tree(
        r#"
import SwiftUI
struct Card<Content: View>: View {
    let title: String
    @ViewBuilder let content: Content
    var body: some View {
        VStack {
            Text(title).bold()
            content
        }
    }
}
struct Badge: View {
    var count: Int
    var body: some View { Text("\(count)").padding(4) }
}
#Preview {
    Card(title: "Inbox") {
        Badge(count: 3)
        Text("body")
    }
}
"#,
    );
    assert!(t.contains("Card(title: \"Inbox\")"), "{t}");
    assert!(t.contains("Text(\"Inbox\")"), "{t}");
    assert!(t.contains("Badge(count: 3)"), "{t}");
    assert!(t.contains("Text(\"3\")"), "{t}");
    assert!(t.contains("Text(\"body\")"), "{t}");
}

#[test]
fn view_builder_functions_and_computed_views() {
    let t = tree(
        r#"
import SwiftUI
struct V: View {
    var body: some View {
        VStack {
            header
            row("x", 1)
        }
    }
    private var header: some View { Text("Header") }
    @ViewBuilder
    private func row(_ s: String, _ n: Int) -> some View {
        if n > 0 { Text("\(s)=\(n)") } else { EmptyView() }
    }
}
#Preview { V() }
"#,
    );
    assert!(
        t.contains("Text(\"Header\")") && t.contains("Text(\"x=1\")"),
        "{t}"
    );
}

#[test]
fn state_and_binding_passed_to_child() {
    let t = tree(
        r#"
import SwiftUI
struct Child: View {
    @Binding var on: Bool
    var body: some View { Toggle("Flag", isOn: $on) }
}
struct Parent: View {
    @State private var on = true
    @State private var name = "Ann"
    var body: some View {
        VStack {
            Child(on: $on)
            TextField("Name", text: $name)
            Text(on ? "yes" : "no")
        }
    }
}
#Preview { Parent() }
"#,
    );
    assert!(t.contains("@State on: true"), "{t}");
    assert!(t.contains("Text(\"yes\")"), "{t}");
    assert!(t.contains("Toggle(\"Flag\""), "{t}");
}

#[test]
fn previewable_state() {
    let t = tree(
        r#"
import SwiftUI
#Preview {
    @Previewable @State var value = 5
    Text("v=\(value)")
}
"#,
    );
    assert!(t.contains("Text(\"v=5\")"), "{t}");
}

#[test]
fn preview_provider() {
    let t = tree(
        r#"
import SwiftUI
struct V: View { var body: some View { Text("provider") } }
struct V_Previews: PreviewProvider {
    static var previews: some View { V() }
}
"#,
    );
    assert!(t.contains("Text(\"provider\")"), "{t}");
}

/// The previews of a provider as Xcode lists them, each with the declarations, the
/// environment and the conditions around it.
#[test]
fn preview_provider_bodies() {
    let src = r#"
import SwiftUI
struct V: View { let t: String; var body: some View { Text(t) } }
struct V_Previews: PreviewProvider {
    static let shared = "s-"
    static var previews: some View {
        let name = "local-"
        if #available(iOS 17, *) {
            Group {
                let inner = "inner-"
                V(t: shared + name + inner)
                V(t: "second-")
            }
            .environment(\.locale, Locale(identifier: "fr_FR"))
        } else {
            V(t: "old")
        }
        #if os(macOS)
        V(t: "mac")
        #else
        V(t: "ios-")
            #if os(iOS)
            .padding()
            #endif
        #endif
        ForEach(["a", "b"], id: \.self) { V(t: $0) }
    }
}
"#;
    let shows = |n: usize, text: &str, other: &str| {
        let (t, diags) = preview_n(src, n);
        assert!(t.contains(&format!("Text(\"{text}\")")), "{n}: {t}");
        assert!(!t.contains(other), "{n}: {t}");
        assert_eq!(t.contains(".environment("), n < 2, "{n}: {t}");
        assert!(diags.is_empty(), "{diags:?}");
    };
    shows(0, "s-local-inner-", "second");
    shows(1, "second-", "inner");
    shows(2, "ios-", "mac");
    shows(3, "b", "ios");
    assert_eq!(preview_n(src, 4).0, "<no preview>");
}

#[test]
fn conditional_modifiers_in_a_chain() {
    let (t, diags) = preview_n(
        r#"
import SwiftUI
struct V: View {
    var body: some View {
        VStack {
            Text("a")
                #if os(iOS)
                .bold()
                #elseif os(macOS)
                .italic()
                #endif
                .padding()
            Text("b")
        }
    }
}
#Preview { V() }
"#,
        0,
    );
    assert!(t.contains(".bold()") && t.contains(".padding()"), "{t}");
    assert!(!t.contains("italic"), "{t}");
    assert!(diags.is_empty(), "{diags:?}");
}

#[test]
fn several_previews() {
    let src = r#"
import SwiftUI
#Preview("A") { Text("first") }
#Preview("B") { Text("second") }
"#;
    assert!(preview_n(src, 0).0.contains("first"));
    assert!(preview_n(src, 1).0.contains("second"));
    assert_eq!(preview_n(src, 2).0, "<no preview>");
}

#[test]
fn colors_fonts_and_shapes() {
    let t = tree(
        r#"
import SwiftUI
#Preview {
    ZStack {
        RoundedRectangle(cornerRadius: 12)
            .fill(Color.blue.opacity(0.2))
        Circle().stroke(.green, lineWidth: 2)
        Text("x").font(.system(size: 20, weight: .semibold))
    }
    .frame(maxWidth: .infinity)
}
"#,
    );
    assert!(t.contains("RoundedRectangle(cornerRadius: 12.0)"), "{t}");
    assert!(t.contains("Font.Weight.semibold"), "{t}");
    assert!(t.contains("Circle"), "{t}");
}

#[test]
fn text_concatenation_node() {
    let t = tree("import SwiftUI\n#Preview { Text(\"a\") + Text(\"b\").bold() }");
    assert!(t.starts_with("Text +\n  Text(\"a\")\n  Text(\"b\")"), "{t}");
}

#[test]
fn unknown_modifier_is_diagnosed_not_fatal() {
    let (t, diags) = preview_n(
        "import SwiftUI\n#Preview { Text(\"x\").notARealModifier(3) }",
        0,
    );
    assert!(t.contains("Text(\"x\")"), "{t}");
    assert!(
        diags
            .iter()
            .any(|d| d.starts_with("runtime.unknown-modifier")
                || d.starts_with("runtime.unknown-member")),
        "{diags:?}"
    );
}

#[test]
fn stubbed_module_symbols_render_as_placeholders() {
    let (t, diags) = preview_n(
        "import SwiftUI\nimport MapKit\n#Preview { VStack { Map()\nText(\"after\") } }",
        0,
    );
    assert!(t.contains("Text(\"after\")"), "{t}");
    assert!(
        diags.iter().any(|d| d.starts_with("runtime.stubbed")),
        "{diags:?}"
    );
}

// --- Interactions -------------------------------------------------------------------------

/// An interpreter with the root view of preview 0 of an in-memory program.
struct Session {
    interp: Interp,
    root: Value,
}

impl Session {
    fn new(files: &[(&str, &str)], key: &str) -> Self {
        let mut index = ProjectIndex::new("in-memory");
        for (k, src) in files {
            index.set_file(k, src);
        }
        let preview = index
            .previews_in(key)
            .next()
            .map(|p| p.preview.clone())
            .expect("a preview");
        let program = Rc::new(Program::from_index(&index));
        let file = program.file_id(key).expect("the file");
        let mut interp = Interp::new(program, Config::default());
        let root = interp.eval_preview(file, &preview);
        Self { interp, root }
    }

    fn render(&mut self) -> String {
        let root = self.root.clone();
        self.interp.render_tree(&root)
    }

    /// The registry views of type `ty`, found by expanding user views and builder closures
    /// (not `ForEach` rows).
    fn find(&mut self, ty: &str) -> Vec<Rc<NativeValue>> {
        let mut out = Vec::new();
        let root = self.root.clone();
        self.walk(&root, ty, &mut out, 0);
        out
    }

    fn walk(&mut self, v: &Value, ty: &str, out: &mut Vec<Rc<NativeValue>>, depth: usize) {
        if depth > 64 {
            return;
        }
        let ctx = self.interp.file_ctx(0);
        match v {
            Value::Native(n) => {
                if &*n.ty == ty {
                    out.push(Rc::clone(n));
                }
                if let Some(r) = &n.recv {
                    self.walk(r, ty, out, depth + 1);
                }
                for (_, a) in &n.args {
                    self.walk(a, ty, out, depth + 1);
                }
            }
            Value::Array(items) => {
                for item in items.iter() {
                    self.walk(item, ty, out, depth + 1);
                }
            }
            Value::Func(f) => {
                if let Func::Closure(c) = &**f
                    && c.builder
                    && c.code.params.as_ref().is_none_or(Vec::is_empty)
                    && let Ok(content) = self.interp.call_func(v, Vec::new(), Span::default(), &ctx)
                {
                    self.walk(&content, ty, out, depth + 1);
                }
            }
            Value::Struct(_) | Value::Object(_) if crate::native::is_view(&self.interp, v) => {
                if let Ok(body) = self
                    .interp
                    .get_member(v, "body", Span::default(), &ctx, None)
                {
                    self.walk(&body, ty, out, depth + 1);
                }
            }
            _ => {}
        }
    }

    /// Runs the `action` closure of a button.
    fn tap(&mut self, button: &NativeValue) {
        let action = button.arg("action").cloned().expect("a button action");
        let ctx = self.interp.file_ctx(0);
        let r = self
            .interp
            .call_func(&action, Vec::new(), Span::default(), &ctx);
        assert!(r.is_ok(), "the action failed");
    }

    /// Writes `value` through the `isOn` binding of a toggle.
    fn set_toggle(&mut self, toggle: &NativeValue, value: bool) {
        let Some(Value::Binding(b)) = toggle.arg("isOn").cloned() else {
            panic!("the toggle has no binding");
        };
        let ctx = self.interp.file_ctx(0);
        let r = self.write_binding(&b, Value::Bool(value), &ctx);
        assert!(r.is_ok(), "the binding write failed");
    }

    fn write_binding(
        &mut self,
        b: &Rc<BindingValue>,
        value: Value,
        ctx: &crate::interp::Ctx,
    ) -> Result<Value, Flow> {
        let mut value = Some(value);
        self.interp
            .binding_modify(b, &[], Span::default(), ctx, &mut |_, slot| {
                if let Some(v) = value.take() {
                    *slot = v;
                }
                Ok(Value::Void)
            })
    }
}

fn on_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    crate::on_large_stack(f).expect("the test thread panicked")
}

#[test]
fn counter_buttons_update_state() {
    on_stack(|| {
        let src = include_str!("../../../../fixtures/corpus/01_counter/CounterView.swift");
        let mut s = Session::new(&[("CounterView.swift", src)], "CounterView.swift");
        assert!(s.render().contains("Text(\"0\")"));
        let buttons = s.find("Button");
        assert_eq!(buttons.len(), 3, "minus, plus, reset");
        let plus = Rc::clone(&buttons[1]);
        s.tap(&plus);
        s.tap(&plus);
        let t = s.render();
        assert!(t.contains("CounterView(@State count: 2)"), "{t}");
        assert!(t.contains("Text(\"2\")"), "{t}");
        assert!(t.contains(".disabled(false)"), "{t}");
        assert!(t.contains(".opacity(1.0)"), "{t}");
        // Buttons are re-created by each render: take the fresh minus button.
        let minus = Rc::clone(&s.find("Button")[0]);
        s.tap(&minus);
        assert!(s.render().contains("Text(\"1\")"));
        let reset = Rc::clone(&s.find("Button")[2]);
        s.tap(&reset);
        assert!(s.render().contains("Text(\"0\")"));
    });
}

#[test]
fn toggling_delivered_only_shows_two_orders() {
    on_stack(|| {
        let src = include_str!(
            "../../../../fixtures/corpus/19_swift_language/LanguageFeaturesView.swift"
        );
        let mut s = Session::new(
            &[("LanguageFeaturesView.swift", src)],
            "LanguageFeaturesView.swift",
        );
        let before = s.render();
        assert!(
            before.contains(".navigationTitle(\"Orders (6)\")"),
            "{before}"
        );
        let toggles = s.find("Toggle");
        assert_eq!(toggles.len(), 1);
        let toggle = Rc::clone(&toggles[0]);
        s.set_toggle(&toggle, true);
        let after = s.render();
        assert!(
            after.contains(".navigationTitle(\"Orders (2)\")"),
            "{after}"
        );
        assert!(
            after.contains("\"#104\"") && after.contains("\"#103\""),
            "{after}"
        );
        assert!(!after.contains("\"#101\""), "{after}");
        // `104` is listed before `103` (sorted by descending id).
        assert!(after.find("#104") < after.find("#103"));
        assert!(
            s.interp.diagnostics().is_empty(),
            "{:?}",
            s.interp.diagnostics()
        );
    });
}
