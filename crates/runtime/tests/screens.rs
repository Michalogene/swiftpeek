//! Stage 19b tests (ADR-0033): what the screens written by coding agents showed wrong — content
//! under the bars, axis marks, badges on links, reserved lines, page views.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::float_cmp)]

use std::path::{Path, PathBuf};

use swiftpeek_index::ProjectIndex;
use swiftpeek_layout::{Point, Rect};
use swiftpeek_runtime::{Assets, RenderOptions, Rendered, Session};

fn run<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    swiftpeek_interp::on_large_stack(f).unwrap()
}

/// The first render of an in-memory file, which reports nothing.
fn render(source: &str) -> (Session, Rendered) {
    let root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/inline");
    let mut index = ProjectIndex::new(root);
    index.set_file("Inline.swift", source);
    let mut s = Session::open(
        &index,
        "Inline.swift",
        0,
        RenderOptions::default(),
        Assets::empty(),
    )
    .unwrap();
    let r = s.render();
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    (s, r)
}

fn frame(r: &Rendered, id: &str) -> Rect {
    r.frame_of(&format!("#{id}")).unwrap()
}

#[test]
fn content_that_ignores_the_safe_area_reaches_under_the_bars() {
    run(|| {
        let (mut s, r) = render(
            r#"
import SwiftUI
#Preview {
    @Previewable @State var taps = 0
    TabView {
        NavigationStack {
            ScrollView {
                Color.orange.frame(height: 300).accessibilityIdentifier("hero")
                Text("\(taps) taps").accessibilityIdentifier("count")
            }
            .ignoresSafeArea()
            .accessibilityIdentifier("scroll")
            .navigationTitle("Hero")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { Button("Like") { taps += 1 }.accessibilityIdentifier("like") }
        }
        .tabItem { Label("Home", systemImage: "house") }
    }
}
"#,
        );
        assert_eq!(frame(&r, "hero").y, 0.0);
        let scroll = frame(&r, "scroll");
        assert_eq!((scroll.y, scroll.max_y()), (0.0, 874.0));
        // The bars stay above it: the button in the bar is what a tap there reaches.
        let like = frame(&r, "like");
        assert!(like.y > 40.0 && like.max_y() < 110.0, "{like:?}");
        let at = Point::new(like.x + like.width / 2.0, like.y + like.height / 2.0);
        assert!(s.tap_at(at), "{:?}", r.hit_test(at).map(|n| &n.id));
        s.settle();
        assert_eq!(s.render().text("#count").unwrap(), "1 taps");
    });
}

#[test]
fn a_sheet_keeps_its_content_inside() {
    run(|| {
        let (_, r) = render(
            r#"
import SwiftUI
#Preview {
    Color.gray.sheet(isPresented: .constant(true)) {
        NavigationStack {
            Color.orange.ignoresSafeArea().accessibilityIdentifier("fill")
                .navigationTitle("Sheet")
                .navigationBarTitleDisplayMode(.inline)
        }
        .presentationDetents([.medium])
    }
}
"#,
        );
        let fill = frame(&r, "fill");
        assert!(fill.y > 300.0, "{fill:?}");
        assert_eq!(fill.max_y(), 874.0);
    });
}

#[test]
fn axis_marks_choose_the_values_and_their_labels() {
    run(|| {
        let (_, r) = render(
            r#"
import SwiftUI
import Charts
struct Day: Identifiable { let id: Int; var date: Date { Date(timeIntervalSince1970: 1_750_000_000 + Double(id) * 86_400) } }
#Preview {
    VStack {
        Chart((0..<15).map { Day(id: $0) }) { d in
            BarMark(x: .value("Day", d.date, unit: .day), y: .value("N", d.id))
        }
        .chartXAxis {
            AxisMarks(values: .stride(by: .day, count: 7)) { _ in
                AxisValueLabel(format: .dateTime.weekday(.abbreviated))
            }
        }
        .accessibilityIdentifier("week")
        Chart(["a", "b", "c"], id: \.self) { s in
            BarMark(x: .value("K", s), y: .value("N", 2))
        }
        .chartXAxis {
            AxisMarks { value in
                AxisGridLine()
                AxisValueLabel {
                    if let s = value.as(String.self) { Text(s.uppercased() + "\(value.index)/\(value.count)") }
                }
            }
        }
        Chart(["a", "b", "c"], id: \.self) { s in
            BarMark(x: .value("K", s), y: .value("N", 2))
            RuleMark(y: .value("Goal", 1)).lineStyle(StrokeStyle(lineWidth: 1, dash: [4]))
        }
        .chartXAxis { AxisMarks(values: ["a", "c"]) }
    }
}
"#,
        );
        let labels: Vec<&str> = r
            .tree
            .nodes
            .iter()
            .filter_map(|n| n.props.iter().find(|(k, _)| k == "xAxis"))
            .map(|(_, v)| v.as_str())
            .collect();
        // 2025-06-15 is a Sunday.
        assert_eq!(
            labels,
            ["\"Sun, Sun, Sun\"", "\"A0/3, B1/3, C2/3\"", "\"a, c\""]
        );
    });
}

#[test]
fn the_badge_of_a_link_stands_before_its_chevron() {
    run(|| {
        let (_, r) = render(
            r#"
import SwiftUI
#Preview {
    NavigationStack {
        List {
            NavigationLink { Text("Next") } label: { Text("Theme").badge("System") }
                .accessibilityIdentifier("inside")
            NavigationLink("Mail") { Text("Next") }.badge(3)
                .accessibilityIdentifier("outside")
        }
    }
}
"#,
        );
        let of = |name: &str, text: &str| -> Vec<Rect> {
            r.tree
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| n.name == name && n.props.iter().any(|(_, v)| v.contains(text)))
                .map(|(i, _)| r.frames[i])
                .collect()
        };
        let system = of("Text", "System")[0];
        let chevron = of("Image", "chevron.right")[0];
        assert!(system.max_x() <= chevron.x, "{system:?} {chevron:?}");
        assert_eq!(of("Text", "\"3\"").len(), 1);
    });
}

#[test]
fn line_ranges_keep_their_least_lines() {
    run(|| {
        let (_, r) = render(
            r#"
import SwiftUI
#Preview {
    VStack {
        TextField("Bio", text: .constant("One line"), axis: .vertical)
            .lineLimit(3...6).accessibilityIdentifier("range")
        TextField("Bio", text: .constant("One line"), axis: .vertical)
            .lineLimit(1...6).accessibilityIdentifier("one")
        TextField("Bio", text: .constant("One line"), axis: .vertical)
            .lineLimit(4, reservesSpace: true).accessibilityIdentifier("reserved")
    }
}
"#,
        );
        let h = |id: &str| frame(&r, id).height;
        assert!(h("range") > h("one") + 40.0);
        assert!(h("reserved") > h("range") + 20.0);
    });
}

#[test]
fn a_page_view_takes_the_proposed_size_and_can_hide_its_dots() {
    run(|| {
        let (_, r) = render(
            r#"
import SwiftUI
#Preview {
    VStack(spacing: 0) {
        TabView { Color.red.frame(height: 900) }
            .tabViewStyle(.page(indexDisplayMode: .never))
            .accessibilityIdentifier("never")
        TabView { Color.red; Color.blue }
            .tabViewStyle(.page)
            .accessibilityIdentifier("dots")
    }
}
"#,
        );
        assert_eq!(frame(&r, "never").height, 389.0);
        assert_eq!(frame(&r, "dots").height, 389.0);
        let dots = r.tree.nodes.iter().filter(|n| n.name == "PageDot").count();
        assert_eq!(dots, 2);
    });
}

#[test]
fn a_preview_runs_again_when_its_previewable_state_changes() {
    run(|| {
        let (mut s, r) = render(
            r#"
import SwiftUI
@Observable class Cart { var items: [String] = [] }
struct Counter: View {
    @State private var own = 0
    var body: some View {
        Button("\(own)") { own += 1 }.accessibilityIdentifier("own")
    }
}
#Preview {
    @Previewable @State var taps = 0
    @Previewable @State var cart = Cart()
    let title = "\(taps) taps, \(cart.items.count) items"
    VStack {
        Text(title).accessibilityIdentifier("title")
        Button("Add") { taps += 1 }.accessibilityIdentifier("tap")
        Button("Buy") { cart.items.append("a") }.accessibilityIdentifier("buy")
        Counter()
    }
}
"#,
        );
        assert_eq!(r.text("#title").unwrap(), "0 taps, 0 items");
        for id in ["#own", "#tap", "#buy", "#buy"] {
            assert!(s.tap(id));
            s.render();
        }
        let r = s.render();
        assert_eq!(r.text("#title").unwrap(), "1 taps, 2 items");
        // The state of the views inside lives on.
        assert_eq!(r.text("#own").unwrap(), "1");
        s.reset_state();
        assert_eq!(s.render().text("#title").unwrap(), "0 taps, 0 items");
    });
}

#[test]
fn images_stand_inside_texts() {
    run(|| {
        let (_, r) = render(
            r#"
import SwiftUI
#Preview {
    VStack {
        Text("\(Image(systemName: "star.fill")) 4.8 of 5").accessibilityIdentifier("rating")
        (Text("Tap ") + Text(Image(systemName: "plus")).bold() + Text(" to add"))
            .accessibilityIdentifier("sum")
        Text("a").scaleEffect(true ? 1 : 0.85)
            .animation(.interpolatingSpring(stiffness: 350, damping: 10), value: 1)
    }
}
"#,
        );
        let count = |name: &str| r.tree.nodes.iter().filter(|n| n.name == name).count();
        assert_eq!(count("Image"), 2);
        assert_eq!(r.text("#rating").unwrap().trim(), "4.8 of 5");
        let (star, words) = (r.frame_of("Image").unwrap(), frame(&r, "rating"));
        assert!(star.x == words.x && star.width < 30.0, "{star:?} {words:?}");
        assert_eq!(r.text("#sum").unwrap(), "Tap   to add");
    });
}

#[test]
fn an_outline_lets_touches_through() {
    run(|| {
        let source = r#"
import SwiftUI
struct Board: View {
    @State private var n = 0
    @State private var framed = 0
    var body: some View {
        VStack {
            Button("Add \(n)") { n += 1 }
                .accessibilityIdentifier("add")
                .frame(width: 200, height: 100)
                .overlay { RoundedRectangle(cornerRadius: 20).stroke(.red, lineWidth: 4) }
                .overlay { Circle().strokeBorder(.blue, lineWidth: 2).frame(width: 90) }
                .onTapGesture { framed += 1 }
            Text("\(framed)").accessibilityIdentifier("framed")
        }
    }
}
#Preview { Board() }
"#;
        let (mut s, r) = render(source);
        let f = frame(&r, "add");
        let (x, y) = (f.x + f.width / 2.0, f.y + f.height / 2.0);
        assert!(s.tap_at(Point::new(x, y)));
        let r = s.render();
        assert_eq!(r.text("#add").unwrap(), "Add 1");
        assert_eq!(r.text("#framed").unwrap(), "0");
        // On the line of the frame, the overlay takes the touch, not the button.
        assert!(s.tap_at(Point::new(x - 100.0, y)));
        assert_eq!(s.render().text("#framed").unwrap(), "1");
    });
}

#[test]
fn core_data_objects_live_in_memory() {
    run(|| {
        let root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/inline");
        let mut index = ProjectIndex::new(root);
        index.set_file(
            "Inline.swift",
            r#"
import SwiftUI
import CoreData
final class Item: NSManagedObject {
    @NSManaged var title: String
    @NSManaged var count: Int16
    @NSManaged var done: Bool
    @NSManaged var note: String?
    @NSManaged var createdAt: Date
    @NSManaged var id: UUID
    @nonobjc class func fetchRequest() -> NSFetchRequest<Item> { NSFetchRequest<Item>(entityName: "Item") }
}
struct Store {
    static let preview: Store = {
        let s = Store()
        for t in ["Milk", "Bread"] { let i = Item(context: s.container.viewContext); i.title = t; i.count = 2 }
        try? s.container.viewContext.save()
        return s
    }()
    let container: NSPersistentContainer
    init() {
        container = NSPersistentContainer(name: "Shop")
        container.persistentStoreDescriptions.first!.url = URL(fileURLWithPath: "/dev/null")
        container.loadPersistentStores { _, error in if let error { fatalError("\(error)") } }
        container.viewContext.automaticallyMergesChangesFromParent = true
    }
}
struct ListView: View {
    @Environment(\.managedObjectContext) private var context
    @FetchRequest(sortDescriptors: [NSSortDescriptor(keyPath: \Item.title, ascending: true)], animation: .default)
    private var items: FetchedResults<Item>
    var body: some View {
        NavigationStack {
            List {
                ForEach(items) { item in HStack { Text(item.title); Spacer(); Text("\(item.count)"); Text(item.note ?? "-") } }
                    .onDelete { offsets in offsets.map { items[$0] }.forEach(context.delete) }
            }
            .toolbar { Button("Add") { let i = Item(context: context); i.title = "Eggs"; try? context.save() }.accessibilityIdentifier("add") }
            .navigationTitle("\(items.count) items, \((try? context.count(for: Item.fetchRequest())) ?? -1)")
        }
    }
}
#Preview { ListView().environment(\.managedObjectContext, Store.preview.container.viewContext) }
"#,
        );
        let (options, assets) = (RenderOptions::default(), Assets::empty());
        let mut s = Session::open(&index, "Inline.swift", 0, options, assets).unwrap();
        let r = s.render();
        let codes: Vec<&str> = r.diagnostics.iter().map(|d| d.code).collect();
        assert!(codes.is_empty(), "{codes:?}");
        assert!(r.frame_of("2 items, 2").is_some());
        assert!(r.frame_of("Bread").unwrap().y < r.frame_of("Milk").unwrap().y);
        assert!(s.tap("#add"));
        let r = s.render();
        assert!(r.frame_of("3 items, 3").is_some() && r.frame_of("Eggs").is_some());
        assert!(r.diagnostics.iter().all(|d| d.code == "import.partial"));
    });
}
