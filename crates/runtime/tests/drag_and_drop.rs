//! Stage 19b tests (ADR-0033): drag and drop, scroll targets, programmatic scrolling, the photo
//! picker.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::float_cmp)]

use std::path::{Path, PathBuf};

use swiftpeek_index::ProjectIndex;
use swiftpeek_layout::Point;
use swiftpeek_runtime::{Assets, RenderOptions, Rendered, Session};

fn run<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    swiftpeek_interp::on_large_stack(f).unwrap()
}

/// A session on an in-memory file.
fn inline(source: &str) -> Session {
    let root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/inline");
    let mut index = ProjectIndex::new(root);
    index.set_file("Inline.swift", source);
    Session::open(
        &index,
        "Inline.swift",
        0,
        RenderOptions::default(),
        Assets::empty(),
    )
    .unwrap()
}

fn settled(s: &mut Session) -> Rendered {
    let mut r = s.render();
    for _ in 0..5 {
        if s.is_idle() {
            break;
        }
        s.settle();
        r = s.render();
    }
    r
}

fn clean(r: &Rendered) {
    let bad: Vec<String> = r
        .diagnostics
        .iter()
        .filter(|d| d.code != "import.partial")
        .map(ToString::to_string)
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");
}

fn text(r: &Rendered, id: &str) -> String {
    r.text(&format!("#{id}")).unwrap_or_default()
}

fn center(r: &Rendered, id: &str) -> Point {
    let f = r.frame_of(&format!("#{id}")).unwrap();
    Point::new(f.x + f.width / 2.0, f.y + f.height / 2.0)
}

const BOARD: &str = r##"
import SwiftUI

struct Card: Identifiable, Codable, Hashable, Transferable {
    var id: Int
    var title: String
    static var transferRepresentation: some TransferRepresentation {
        CodableRepresentation(contentType: .json)
    }
}

struct Board: View {
    @State private var log: [String] = []
    @State private var over = false
    @State private var text = "none"
    let card = Card(id: 7, title: "Seven")
    var body: some View {
        VStack(spacing: 20) {
            Text(card.title).frame(width: 100, height: 60).background(.yellow)
                .draggable(card) { Text("preview").padding() }
                .accessibilityIdentifier("card")
            Text("word").frame(width: 100, height: 60)
                .draggable("hello")
                .accessibilityIdentifier("word")
            VStack {
                Color.green.frame(width: 60, height: 60)
                    .dropDestination(for: String.self) { items, point in
                        text = "\(items[0]) \(Int(point.x)),\(Int(point.y))"
                        return true
                    }
                    .accessibilityIdentifier("inner")
            }
            .frame(width: 200, height: 200)
            .contentShape(.rect)
            .background(over ? .red : .blue)
            .dropDestination(for: Card.self) { cards, _ in
                log.append("drop \(cards.map(\.title).joined())")
                return true
            } isTargeted: { on in
                over = on
                log.append(on ? "in" : "out")
            }
            .accessibilityIdentifier("bin")
            Text(log.joined(separator: " ")).accessibilityIdentifier("log")
            Text(text).accessibilityIdentifier("text")
        }
    }
}
#Preview { Board() }
"##;

#[test]
fn a_held_finger_lifts_a_view_and_drops_it() {
    run(|| {
        let mut s = inline(BOARD);
        let r = s.render();
        clean(&r);
        let (card, bin) = (center(&r, "card"), center(&r, "bin"));
        // Moved at once, nothing is lifted.
        s.swipe(card, bin, 5);
        assert_eq!(text(&s.render(), "log"), "");
        assert!(s.swipe_held(card, bin, 5, 0.5));
        let r = s.render();
        assert_eq!(text(&r, "log"), "in drop Seven out");
        // The inner target does not take a card: the outer one does.
        assert_eq!(text(&r, "text"), "none");
        // A string goes to the inner one, with the location in it.
        let inner = center(&r, "inner");
        assert!(s.swipe_held(center(&r, "word"), inner, 5, 0.6));
        let r = s.render();
        assert_eq!(text(&r, "text"), "hello 30,30");
        assert_eq!(text(&r, "log"), "in drop Seven out");
    });
}

#[test]
fn the_preview_follows_the_finger() {
    run(|| {
        let mut s = inline(BOARD);
        let r = s.render();
        let (card, bin) = (center(&r, "card"), center(&r, "bin"));
        let still = r.list.items.len();
        assert!(s.touch_begin_held(card, 0.5));
        s.touch_move(bin);
        let r = s.render();
        assert!(r.list.items.len() > still);
        assert_eq!(text(&r, "log"), "in");
        assert_eq!(r.layout_dump(), s.render().layout_dump());
        // Leaving the target, then letting go of the view: nothing is dropped.
        s.touch_move(Point::new(5.0, 100.0));
        s.touch_end(Point::new(5.0, 100.0));
        let r = s.render();
        assert_eq!(text(&r, "log"), "in out");
        assert_eq!(r.list.items.len(), still + 1);
    });
}

#[test]
fn item_providers_and_delegates() {
    run(|| {
        let mut s = inline(
            r##"
import SwiftUI
import UniformTypeIdentifiers

struct Bin: DropDelegate {
    @Binding var log: String
    func validateDrop(info: DropInfo) -> Bool { info.hasItemsConforming(to: [.text]) }
    func dropEntered(info: DropInfo) { log += "enter " }
    func dropExited(info: DropInfo) { log += "exit " }
    func performDrop(info: DropInfo) -> Bool {
        log += "perform \(info.itemProviders(for: [.text]).count)"
        return true
    }
}

struct Providers: View {
    @State private var text = "none"
    @State private var over = false
    @State private var log = ""
    var body: some View {
        VStack {
            Text("source").frame(width: 100, height: 50)
                .onDrag { NSItemProvider(object: "dragged" as NSString) }
                .accessibilityIdentifier("source")
            Color.gray.frame(width: 100, height: 50)
                .onDrop(of: [.text], isTargeted: $over) { providers in
                    _ = providers.first?.loadObject(ofClass: NSString.self) { item, _ in
                        if let item = item as? String { text = item }
                    }
                    return true
                }
                .accessibilityIdentifier("target")
            Color.pink.frame(width: 100, height: 50)
                .onDrop(of: [UTType.plainText], delegate: Bin(log: $log))
                .accessibilityIdentifier("bin")
            Text(text).accessibilityIdentifier("text")
            Text(log).accessibilityIdentifier("log")
        }
    }
}
#Preview { Providers() }
"##,
        );
        let r = s.render();
        clean(&r);
        let source = center(&r, "source");
        assert!(s.swipe_held(source, center(&r, "target"), 4, 0.5));
        assert_eq!(text(&s.render(), "text"), "dragged");
        assert!(s.swipe_held(source, center(&r, "bin"), 8, 0.5));
        let r = s.render();
        clean(&r);
        assert_eq!(text(&r, "log"), "enter perform 1");
    });
}

const CARDS: &str = r##"
import SwiftUI

struct Cards: View {
    @State private var shown: Int?
    var body: some View {
        VStack {
            ScrollView(.horizontal) {
                LazyHStack(spacing: 10) {
                    ForEach(0..<8) { i in
                        Text("Card \(i)").frame(width: 200, height: 100).background(.blue)
                            .accessibilityIdentifier("c\(i)").id(i)
                    }
                }
                .scrollTargetLayout()
            }
            .contentMargins(.horizontal, 20, for: .scrollContent)
            .scrollTargetBehavior(.viewAligned)
            .scrollPosition(id: $shown)
            .accessibilityIdentifier("cards")
            Text("shown \(shown.map(String.init) ?? "none")").accessibilityIdentifier("shown")
            Button("Five") { shown = 5 }
        }
    }
}
#Preview { Cards() }
"##;

fn x(r: &Rendered, id: &str) -> f32 {
    r.frame_of(&format!("#{id}")).unwrap().x
}

#[test]
fn a_view_aligned_scroll_view_stops_at_a_view() {
    run(|| {
        let mut s = inline(CARDS);
        let r = settled(&mut s);
        clean(&r);
        let start = x(&r, "c0");
        assert_eq!(text(&r, "shown"), "shown none");
        let p = center(&r, "cards");
        // A short, slow move comes back; a longer one goes to the next card.
        s.swipe(p, Point::new(p.x - 20.0, p.y), 60);
        assert_eq!(x(&settled(&mut s), "c0"), start);
        s.swipe(p, Point::new(p.x - 120.0, p.y), 60);
        let r = settled(&mut s);
        assert_eq!(x(&r, "c1"), start);
        assert_eq!(text(&r, "shown"), "shown 1");
        // A wheel notch goes to the next card.
        s.drag(p, Point::new(p.x - 30.0, p.y));
        let r = settled(&mut s);
        assert_eq!(x(&r, "c2"), start);
        // The program moves it.
        assert!(s.tap("Five"));
        let r = settled(&mut s);
        let f = r.frame_of("#c5").unwrap();
        assert!(f.x >= 20.0 - 0.01 && f.max_x() <= 382.01, "{f:?}");
        assert_eq!(text(&r, "shown"), "shown 5");
    });
}

#[test]
fn paging_moves_one_page_at_a_time() {
    run(|| {
        let mut s = inline(
            r##"
import SwiftUI
#Preview {
    ScrollView(.horizontal) {
        LazyHStack(spacing: 0) {
            ForEach(0..<4) { i in
                Color.red.containerRelativeFrame(.horizontal).accessibilityIdentifier("p\(i)")
            }
        }
    }
    .scrollTargetBehavior(.paging)
}
"##,
        );
        let r = settled(&mut s);
        clean(&r);
        assert_eq!(r.frame_of("#p1").unwrap().x, 402.0);
        assert_eq!(r.frame_of("#p1").unwrap().width, 402.0);
        let p = Point::new(300.0, 400.0);
        s.swipe(p, Point::new(20.0, 400.0), 5);
        assert_eq!(x(&settled(&mut s), "p1"), 0.0);
        s.swipe(p, Point::new(260.0, 400.0), 60);
        assert_eq!(x(&settled(&mut s), "p1"), 0.0);
    });
}

#[test]
fn programs_scroll() {
    run(|| {
        let mut s = inline(
            r##"
import SwiftUI
struct Chat: View {
    @State private var lines = Array(0..<40)
    @State private var position = ScrollPosition(edge: .top)
    var body: some View {
        VStack {
            ScrollViewReader { proxy in
                ScrollView {
                    VStack {
                        ForEach(lines, id: \.self) { i in
                            Text("Line \(i)").frame(maxWidth: .infinity).frame(height: 30)
                                .accessibilityIdentifier("l\(i)")
                        }
                    }
                }
                .defaultScrollAnchor(.bottom)
                .frame(height: 200)
                .accessibilityIdentifier("chat")
                Button("Ten") { proxy.scrollTo(10, anchor: .top) }
                Button("Add") { lines.append(lines.count) }
            }
            ScrollView {
                VStack {
                    ForEach(lines, id: \.self) { i in
                        Text("Row \(i)").frame(height: 30).accessibilityIdentifier("r\(i)")
                    }
                }
            }
            .scrollPosition($position)
            .frame(height: 200)
            .accessibilityIdentifier("rows")
            Button("End") { position.scrollTo(edge: .bottom) }
            Button("Third") { position.scrollTo(id: 3, anchor: .top) }
        }
    }
}
#Preview { Chat() }
"##,
        );
        let r = settled(&mut s);
        clean(&r);
        let top = r.frame_of("#chat").unwrap();
        assert_eq!(r.frame_of("#l39").unwrap().max_y(), top.max_y());
        // New lines keep it at the bottom.
        s.tap("Add");
        let r = settled(&mut s);
        assert_eq!(r.frame_of("#l40").unwrap().max_y(), top.max_y());
        s.tap("Ten");
        let r = settled(&mut s);
        assert_eq!(r.frame_of("#l10").unwrap().y, top.y);
        s.tap("Add");
        let r = settled(&mut s);
        assert_eq!(r.frame_of("#l10").unwrap().y, top.y);
        let rows = r.frame_of("#rows").unwrap();
        s.tap("End");
        let r = settled(&mut s);
        assert_eq!(r.frame_of("#r41").unwrap().max_y(), rows.max_y());
        s.tap("Third");
        let r = settled(&mut s);
        assert_eq!(r.frame_of("#r3").unwrap().y, rows.y);
    });
}

#[test]
fn the_photo_picker_is_a_button() {
    run(|| {
        let mut s = inline(
            r##"
import SwiftUI
import PhotosUI
struct Picker: View {
    @State private var item: PhotosPickerItem?
    @State private var items: [PhotosPickerItem] = []
    @State private var open = false
    var body: some View {
        VStack {
            PhotosPicker("Choose", selection: $item, matching: .images)
            PhotosPicker(selection: $items, maxSelectionCount: 3, matching: .any(of: [.images, .not(.videos)]), photoLibrary: .shared()) {
                Label("Several", systemImage: "photo")
            }
            .buttonStyle(.borderedProminent)
            Text("\(items.count) picked").photosPicker(isPresented: $open, selection: $items)
        }
        .onChange(of: item) { _, new in
            Task { let data = try? await new?.loadTransferable(type: Data.self); print(data as Any) }
        }
    }
}
#Preview { Picker() }
"##,
        );
        let r = settled(&mut s);
        clean(&r);
        assert!(r.shows_text("Choose") && r.shows_text("Several"));
        assert!(s.tap("Choose"));
        clean(&settled(&mut s));
    });
}

/// A `ScrollViewProxy` moves the scroll views of its reader only, whatever the identities the
/// others hold.
#[test]
fn a_proxy_moves_the_scroll_views_of_its_reader() {
    run(|| {
        let mut s = inline(
            r#"
import SwiftUI
struct Row: View {
    let name: String
    let anchor: UnitPoint?
    var body: some View {
        ScrollViewReader { proxy in
            ScrollView(.horizontal) {
                HStack(spacing: 0) {
                    ForEach(0..<10) { i in
                        Color.red.frame(width: 100, height: 30).accessibilityIdentifier("\(name)-\(i)").id(i)
                    }
                }
            }
            .onAppear { if let anchor { proxy.scrollTo(5, anchor: anchor) } }
        }
    }
}
#Preview {
    VStack {
        Row(name: "start", anchor: .leading)
        Row(name: "still", anchor: nil)
        Row(name: "end", anchor: .trailing)
    }
}
"#,
        );
        let r = settled(&mut s);
        clean(&r);
        let at: Vec<f32> = ["start-5", "still-5", "end-5"]
            .iter()
            .map(|id| x(&r, id))
            .collect();
        assert_eq!(at, [0.0, 500.0, 302.0]);
    });
}

/// The rows of `ForEach(0..<n)` cannot be scrolled to without an `.id(…)`, and the first value
/// of `scrollPosition(id:)` does not move the view; one set in `onAppear` does (iOS 18
/// Simulator, L48).
#[test]
fn what_a_program_cannot_scroll_to() {
    run(|| {
        let mut s = inline(
            r#"
import SwiftUI
struct Screen: View {
    @State private var shown: Int? = 5
    @State private var range: Int?
    @State private var appeared: Int?
    var body: some View {
        VStack {
            ScrollView(.horizontal) {
                HStack(spacing: 0) {
                    ForEach(0..<10) { i in
                        Color.red.frame(width: 100, height: 30).accessibilityIdentifier("a\(i)").id(i)
                    }
                }
            }
            .scrollPosition(id: $shown, anchor: .leading)
            ScrollView(.horizontal) {
                HStack(spacing: 0) {
                    ForEach(0..<10) { i in
                        Color.red.frame(width: 100, height: 30).accessibilityIdentifier("b\(i)")
                    }
                }
            }
            .scrollPosition(id: $range, anchor: .leading)
            ScrollView(.horizontal) {
                HStack(spacing: 0) {
                    ForEach(0..<10, id: \.self) { i in
                        Color.red.frame(width: 100, height: 30).accessibilityIdentifier("c\(i)")
                    }
                }
            }
            .scrollPosition(id: $appeared, anchor: .leading)
            .onAppear { appeared = 5 }
            Button("Four") { shown = 4; range = 4 }
        }
    }
}
#Preview { Screen() }
"#,
        );
        let r = settled(&mut s);
        clean(&r);
        assert_eq!((x(&r, "a0"), x(&r, "b0")), (0.0, 0.0));
        assert_eq!(x(&r, "c5"), 0.0);
        assert!(s.tap("Four"));
        let r = settled(&mut s);
        assert_eq!((x(&r, "a4"), x(&r, "b0")), (0.0, 0.0));
    });
}
