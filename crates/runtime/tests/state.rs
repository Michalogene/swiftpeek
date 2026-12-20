//! State of real applications (Stage 18b, ADR-0031): the project's environment values, view
//! models given to `StateObject`, publishers in views, and SwiftData queries.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::path::Path;

use swiftpeek_index::{ProjectIndex, Severity};
use swiftpeek_runtime::{Assets, RenderOptions, Rendered, Session};

/// Runs `f` on preview `n` of `source`.
fn with_preview(source: &str, n: usize, f: impl FnOnce(&mut Session) + Send) {
    let source = source.to_owned();
    swiftpeek_interp::on_large_stack(move || {
        let mut index = ProjectIndex::new("in-memory");
        index.set_file("V.swift", &source);
        let mut s = Session::open(
            &index,
            "V.swift",
            n,
            RenderOptions::default(),
            Assets::empty(),
        )
        .unwrap();
        f(&mut s);
    })
    .unwrap();
}

/// Renders without any warning.
#[track_caller]
fn clean(s: &mut Session) -> Rendered {
    let r = s.render();
    let warnings: Vec<String> = r
        .diagnostics
        .iter()
        .filter(|d| d.severity >= Severity::Warning && d.code.starts_with("runtime."))
        .map(ToString::to_string)
        .collect();
    assert!(warnings.is_empty(), "{warnings:#?}");
    r
}

#[track_caller]
fn shows(r: &Rendered, texts: &[&str]) {
    for t in texts {
        assert!(r.shows_text(t), "{t:?} is missing:\n{}", r.layout_dump());
    }
}

#[test]
fn environment_values_go_down_the_tree() {
    let source = r#"
import SwiftUI
struct Theme { var name = "base"; static let night = Theme(name: "night") }
private struct ThemeKey: EnvironmentKey { static let defaultValue = Theme() }
extension EnvironmentValues {
    var theme: Theme { get { self[ThemeKey.self] } set { self[ThemeKey.self] = newValue } }
    @Entry var gap: CGFloat = 12
    @Entry var user: String? = nil
    var isWide: Bool { horizontalSizeClass == .regular }
}
extension View { func theme(_ t: Theme) -> some View { environment(\.theme, t) } }
struct Row: View {
    let id: String
    @Environment(\.theme) private var theme
    @Environment(\.theme.name) private var name
    @Environment(\.gap) var gap
    @Environment(\.user) var user
    @Environment(\.isWide) var wide
    @Environment(\.isEnabled) var enabled
    var body: some View { Text("\(id) \(theme.name) \(name) \(Int(gap)) \(user ?? "-") \(wide) \(enabled)") }
}
struct Boxed: ViewModifier {
    @Environment(\.theme) var theme
    @State private var n = 1
    func body(content: Content) -> some View {
        VStack { content; Text("box \(theme.name) \(n)") }.onAppear { n += 1 }
    }
}
struct Style: ButtonStyle {
    @Environment(\.isEnabled) var enabled
    @Environment(\.theme) var theme
    func makeBody(configuration: Configuration) -> some View { Text("style \(theme.name) \(enabled)") }
}
struct Sheet: View {
    @State private var shown = false
    var body: some View { Button("Open") { shown = true }.sheet(isPresented: $shown) { Row(id: "sheet") } }
}
@Observable final class Account {}
struct Optional_: View {
    @Environment(Account.self) private var account: Account?
    @Environment(\.presentationMode) var mode
    var body: some View { Text(account == nil ? "signed out" : "signed in").onAppear { mode.wrappedValue.dismiss() } }
}
#Preview {
    VStack {
        Row(id: "a")
        Row(id: "b").theme(.night).environment(\.gap, 4).environment(\.user, "Ana")
        Row(id: "c").environment(\.theme.name, "sub").disabled(true)
        Row(id: "d").transformEnvironment(\.gap) { $0 += 1 }
        Text("m").modifier(Boxed()).theme(.night)
        Button("go") {}.buttonStyle(Style()).disabled(true).theme(.night)
        Sheet().theme(.night)
        Optional_()
    }
}
"#;
    with_preview(source, 0, |s| {
        let r = clean(s);
        shows(
            &r,
            &[
                "a base base 12 - false true",
                "b night night 4 Ana false true",
                "c sub sub 12 - false false",
                "d base base 13 - false true",
                "box night 2",
                "style night false",
                "signed out",
            ],
        );
        assert!(s.tap("Open"));
        shows(&clean(s), &["sheet night night 12 - false true"]);
    });
}

#[test]
fn state_objects_made_in_an_initializer_and_publishers() {
    let source = r#"
import SwiftUI
import Combine
final class Search: ObservableObject {
    @Published var text = ""
    @Published private(set) var results: [String] = []
    let events = PassthroughSubject<String, Never>()
    private var cancellables: Set<AnyCancellable> = []
    init(all: [String]) {
        $text
            .debounce(for: .seconds(0.3), scheduler: DispatchQueue.main)
            .removeDuplicates()
            .map { text in all.filter { text.isEmpty || $0.localizedCaseInsensitiveContains(text) } }
            .receive(on: RunLoop.main)
            .assign(to: &$results)
        $results.dropFirst().sink { [weak self] in self?.events.send("\($0.count) found") }.store(in: &cancellables)
    }
}
struct SearchView: View {
    @StateObject private var model: Search
    @State private var last = "nothing"
    @State private var ticks = 0
    private let timer = Timer.publish(every: 1, on: .main, in: .common).autoconnect()
    init(all: [String]) { _model = StateObject(wrappedValue: Search(all: all)) }
    var body: some View {
        VStack {
            TextField("Search", text: $model.text)
            ForEach(model.results, id: \.self) { Text("- \($0)") }
            Text(last)
            Text("ticks \(ticks)")
        }
        .onReceive(model.events) { last = $0 }
        .onReceive(timer) { _ in ticks += 1 }
    }
}
#Preview { SearchView(all: ["Apple", "Pear", "Apricot"]) }
"#;
    with_preview(source, 0, |s| {
        clean(s);
        s.settle();
        shows(&clean(s), &["- Apple", "- Pear", "3 found", "ticks 0"]);
        assert!(s.tap("Search"));
        assert!(s.type_text(None, "ap", false, false));
        clean(s);
        s.settle();
        let r = clean(s);
        shows(&r, &["- Apple", "- Apricot", "2 found"]);
        assert!(!r.shows_text("- Pear"));
        // Only the time the session is given makes a timer tick.
        s.advance(2_500.0);
        shows(&clean(s), &["ticks 2"]);
    });
}

const NOTES: &str = r#"
import SwiftUI
import SwiftData
@Model final class Folder {
    var name: String
    @Relationship(deleteRule: .cascade, inverse: \Note.folder) var notes: [Note] = []
    init(name: String) { self.name = name }
}
@Model final class Note {
    var title: String
    var pinned = false
    var folder: Folder?
    init(_ title: String, folder: Folder? = nil) { self.title = title; self.folder = folder }
}
struct Row: View {
    @Bindable var note: Note
    var body: some View { Toggle("pin \(note.title)", isOn: $note.pinned) }
}
struct Notes: View {
    @Environment(\.modelContext) private var context
    @Query(sort: \Note.title) private var all: [Note]
    @Query(filter: #Predicate<Note> { $0.pinned }, sort: \.title, order: .reverse) var pinned: [Note]
    @Query var folders: [Folder]
    var body: some View {
        VStack {
            Text("\(all.count) notes, \(pinned.count) pinned, \(folders.count) folders")
            ForEach(all) { Row(note: $0) }
            Button("Add") { context.insert(Note("new", folder: folders.first)) }
            Button("Delete") { if let first = all.first { context.delete(first) } }
            Button("Clear") { folders.forEach(context.delete) }
            Matching(text: "ne")
        }
    }
}
struct Matching: View {
    @Query private var found: [Note]
    init(text: String) { _found = Query(filter: #Predicate { $0.title.contains(text) }, sort: [SortDescriptor(\.title)]) }
    var body: some View { Text("matching \(found.map(\.title).joined(separator: ","))") }
}
#Preview {
    let container = try! ModelContainer(for: Folder.self, Note.self, configurations: ModelConfiguration(isStoredInMemoryOnly: true))
    let home = Folder(name: "home")
    container.mainContext.insert(home)
    home.notes = [Note("b"), Note("a one")]
    return Notes().modelContainer(container)
}
#Preview {
    Notes().modelContainer(for: [Folder.self, Note.self], inMemory: true) { result in
        if case .success(let container) = result { container.mainContext.insert(Note("seed")) }
    }
}
"#;

#[test]
fn queries_follow_the_model_context() {
    with_preview(NOTES, 0, |s| {
        shows(
            &clean(s),
            &["2 notes, 0 pinned, 1 folders", "matching a one"],
        );
        assert!(s.tap("Add"));
        shows(
            &clean(s),
            &["3 notes, 0 pinned, 1 folders", "matching a one,new"],
        );
        assert!(s.tap("pin b"));
        shows(&clean(s), &["3 notes, 1 pinned, 1 folders"]);
        assert!(s.tap("Delete"));
        shows(&clean(s), &["2 notes, 1 pinned, 1 folders", "matching new"]);
        assert!(s.tap("Clear"));
        shows(&clean(s), &["0 notes, 0 pinned, 0 folders"]);
    });
}

#[test]
fn a_container_made_by_the_modifier_is_kept() {
    with_preview(NOTES, 1, |s| {
        shows(&clean(s), &["1 notes, 0 pinned, 0 folders"]);
        assert!(s.tap("Add"));
        shows(&clean(s), &["2 notes, 0 pinned, 0 folders"]);
        s.reset_state();
        shows(&clean(s), &["1 notes, 0 pinned, 0 folders"]);
    });
}

/// `action: save` names a method; a button that shows only its icon is found by its title.
#[test]
fn methods_are_actions() {
    let source = r#"
import SwiftUI
@Observable final class Counter { var n = 0; func add() { n += 1 } }
func log() {}
struct V: View {
    @State private var model = Counter()
    @State private var asks = false
    @State private var closed = 0
    var body: some View {
        NavigationStack {
            VStack {
                Text("n \(model.n) closed \(closed)")
                Button("Own", action: step)
                Button("Model", action: model.add)
                Button(action: model.add) { Label("Icon", systemImage: "plus").labelStyle(.iconOnly) }
                Button("Global", action: log)
                Button("Ask") { asks = true }
            }
            .alert("Sure?", isPresented: $asks) { Button("Yes", action: step) }
        }
    }
    private func step() { model.n += 10; closed += 1 }
}
#Preview { V() }
"#;
    with_preview(source, 0, |s| {
        clean(s);
        for (tap, text) in [
            ("Own", "n 10 closed 1"),
            ("Model", "n 11 closed 1"),
            ("Icon", "n 12 closed 1"),
            ("Global", "n 12 closed 1"),
        ] {
            assert!(s.tap(tap), "{tap}");
            shows(&clean(s), &[text]);
        }
        assert!(s.tap("Ask"));
        clean(s);
        assert!(s.tap("Yes"));
        s.settle();
        shows(&clean(s), &["n 22 closed 2"]);
    });
}

/// "Adding an expense updates the list" of the "Done when" of Stage 18.
#[test]
fn adding_an_expense_updates_the_list() {
    swiftpeek_interp::on_large_stack(|| {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/agent-code");
        let mut index = ProjectIndex::new(dir.join("ExpenseList"));
        index.refresh();
        let mut s = Session::open(
            &index,
            "ExpenseList.swift",
            0,
            RenderOptions::default(),
            Assets::empty(),
        )
        .unwrap();
        let r = clean(&mut s);
        shows(
            &r,
            &["JUNE 2025", "Blue Bottle Coffee", "8 items", "$1,165.89"],
        );
        assert!(s.tap("Add"));
        s.settle();
        shows(&clean(&mut s), &["New Expense"]);
        assert!(s.tap("Title"));
        assert!(s.type_text(None, "Train ticket", false, false));
        clean(&mut s);
        assert!(s.tap("Amount"));
        assert!(s.type_text(None, "34.11", false, false));
        clean(&mut s);
        assert!(s.tap("Save"));
        s.settle();
        let r = clean(&mut s);
        shows(&r, &["Train ticket", "$34.11", "9 items", "$1,200.00"]);
        assert!(!r.shows_text("New Expense"));
    })
    .unwrap();
}
