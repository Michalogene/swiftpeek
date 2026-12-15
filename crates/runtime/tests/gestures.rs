//! Stage 12b gesture tests: drags (`onChanged` / `onEnded`, values, minimum distance,
//! `@GestureState` reset, priorities against scroll views), long presses on the virtual
//! clock, counted and located taps, `refreshable` pulls.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::float_cmp)]

use std::path::{Path, PathBuf};

use swiftpeek_index::ProjectIndex;
use swiftpeek_layout::Point;
use swiftpeek_runtime::{Assets, RenderOptions, Rendered, Session};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    swiftpeek_interp::on_large_stack(f).unwrap()
}

/// A session on an in-memory file.
fn inline(source: &str) -> Session {
    let mut index = ProjectIndex::new(repo().join("target/inline"));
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

fn text(r: &Rendered, id: &str) -> String {
    r.text(&format!("#{id}")).unwrap_or_default()
}

fn center(r: &Rendered, id: &str) -> Point {
    let f = r.frame_of(&format!("#{id}")).unwrap();
    Point::new(f.x + f.width / 2.0, f.y + f.height / 2.0)
}

const DEMO: &str = r#"
import SwiftUI

struct GestureDemo: View {
    @State private var offset: CGSize = .zero
    @State private var log = "idle"
    @State private var changes = 0
    @GestureState private var dragAmount: CGSize = .zero
    @State private var pressed = "no"
    var body: some View {
        VStack(spacing: 20) {
            Circle().fill(.blue).frame(width: 80, height: 80)
                .offset(offset)
                .gesture(
                    DragGesture()
                        .onChanged { value in offset = value.translation; changes += 1 }
                        .onEnded { value in log = "ended \(Int(value.translation.width)) \(Int(value.location.x)) \(Int(value.startLocation.x))" }
                )
                .accessibilityIdentifier("ball")
            Text(log).accessibilityIdentifier("log")
            Text("changes \(changes)").accessibilityIdentifier("changes")
            Rectangle().frame(width: 100, height: 50)
                .onLongPressGesture(minimumDuration: 1) { log = "long" } onPressingChanged: { p in pressed = p ? "yes" : "released" }
                .accessibilityIdentifier("press")
            Text(pressed).accessibilityIdentifier("pressed")
            Text("double").onTapGesture(count: 2) { log = "double" }.accessibilityIdentifier("double")
            Text("where").onTapGesture { loc in log = "at \(Int(loc.x))" }.accessibilityIdentifier("where")
            Text("tapg").gesture(TapGesture().onEnded { log = "tap gesture" }).accessibilityIdentifier("tapg")
            Text(dragAmount == .zero ? "rest" : "moving \(Int(dragAmount.height))")
                .gesture(DragGesture(minimumDistance: 0).updating($dragAmount) { value, state, _ in state = value.translation }.onEnded { v in log = "state \(Int(v.translation.height))" })
                .accessibilityIdentifier("state")
        }
    }
}

#Preview { GestureDemo() }
"#;

#[test]
fn drag_gesture_changes_and_ends_with_local_values() {
    run(|| {
        let mut s = inline(DEMO);
        let r = s.render();
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
        let ball = center(&r, "ball");
        assert!(s.swipe(ball, Point::new(ball.x + 60.0, ball.y), 6));
        let r = s.render();
        // Six steps of 10 pt: the first one reaches the 10 pt minimum distance.
        assert_eq!(text(&r, "changes"), "changes 6");
        // Local coordinates: the 80 pt circle's centre is at x = 40.
        assert_eq!(text(&r, "log"), "ended 60 100 40");
        // The offset moved the drawn circle, not its layout frame.
        assert_eq!(center(&r, "ball"), ball);
    });
}

#[test]
fn a_drag_shorter_than_the_minimum_distance_does_nothing() {
    run(|| {
        let mut s = inline(DEMO);
        let r = s.render();
        let ball = center(&r, "ball");
        assert!(s.touch_begin(ball));
        assert!(!s.touch_move(Point::new(ball.x + 5.0, ball.y)));
        assert!(!s.touch_end(Point::new(ball.x + 5.0, ball.y)));
        let r = s.render();
        assert_eq!(text(&r, "log"), "idle");
        assert_eq!(text(&r, "changes"), "changes 0");
    });
}

#[test]
fn gesture_state_follows_the_finger_and_resets() {
    run(|| {
        let mut s = inline(DEMO);
        let r = s.render();
        let p = center(&r, "state");
        assert!(s.touch_begin(p));
        assert!(s.touch_move(Point::new(p.x, p.y + 30.0)));
        let r = s.render();
        assert_eq!(text(&r, "state"), "moving 30");
        assert!(s.touch_end(Point::new(p.x, p.y + 40.0)));
        let r = s.render();
        assert_eq!(text(&r, "state"), "rest");
        assert_eq!(text(&r, "log"), "state 40");
    });
}

#[test]
fn long_press_runs_on_the_virtual_clock() {
    run(|| {
        let mut s = inline(DEMO);
        s.render();
        let t0 = s.clock_ms();
        // Too short: pressing changes, the action does not run.
        assert!(s.long_press("#press", 400.0));
        let r = s.render();
        assert_eq!(text(&r, "log"), "idle");
        assert_eq!(text(&r, "pressed"), "released");
        assert_eq!(s.clock_ms() - t0, 400.0);
        assert!(s.long_press("#press", 1000.0));
        let r = s.render();
        assert_eq!(text(&r, "log"), "long");
        // A plain tap on a long-press-only view does nothing.
        assert!(!s.tap("#pressed"));
    });
}

#[test]
fn counted_located_and_tap_gesture_taps() {
    run(|| {
        let mut s = inline(DEMO);
        let r = s.render();
        assert!(!s.tap("#double"), "one tap is not a double tap");
        assert!(s.tap_count("#double", 2));
        assert_eq!(text(&s.render(), "log"), "double");
        let f = r.frame_of("#where").unwrap();
        assert!(s.tap_at(Point::new(f.x + 3.0, f.y + 2.0)));
        assert_eq!(text(&s.render(), "log"), "at 3");
        assert!(s.tap("#tapg"));
        assert_eq!(text(&s.render(), "log"), "tap gesture");
    });
}

#[test]
fn gestures_compete_with_scroll_views_by_priority() {
    let source = r#"
import SwiftUI
struct S: View {
    @State private var log = "none"
    var body: some View {
        VStack {
            Text(log).accessibilityIdentifier("log")
            ScrollView {
                VStack(spacing: 0) {
                    Color.blue.frame(height: 300)
                        .gesture(DragGesture().onEnded { _ in log = "inner" })
                        .accessibilityIdentifier("inner")
                    Color.green.frame(height: 900).accessibilityIdentifier("plain")
                }
            }
            .accessibilityIdentifier("scroll")
            .simultaneousGesture(DragGesture().onEnded { _ in log += "+outer" })
        }
    }
}
#Preview { S() }
"#;
    run(|| {
        let mut s = inline(source);
        let r = s.render();
        // The inner view's gesture wins over the scroll view, the simultaneous one runs too.
        let p = center(&r, "inner");
        assert!(s.swipe(p, Point::new(p.x, p.y - 100.0), 5));
        let r = s.render();
        assert_eq!(text(&r, "log"), "inner+outer");
        assert_eq!(
            s.scroll_offset(&r.tree.nodes[r.find("#scroll").unwrap()].id),
            (0.0, 0.0)
        );
        // On the plain part, the scroll view scrolls (and the simultaneous gesture runs).
        let f = r.frame_of("#plain").unwrap();
        let p = Point::new(f.x + 20.0, f.y + 100.0);
        assert!(s.swipe(p, Point::new(p.x, p.y - 100.0), 5));
        let r = s.render();
        assert_eq!(text(&r, "log"), "inner+outer+outer");
        let scroll = r.tree.nodes[r.find("#scroll").unwrap()].id.clone();
        assert_eq!(s.scroll_offset(&scroll), (0.0, 100.0));
    });
}

#[test]
fn pulling_a_list_at_its_top_refreshes_it() {
    let source = r#"
import SwiftUI
struct R: View {
    @State private var count = 0
    var body: some View {
        List {
            Text("refreshed \(count)").accessibilityIdentifier("count")
            ForEach(0..<30) { i in Text("Row \(i)") }
        }
        .refreshable {
            try? await Task.sleep(for: .seconds(1))
            count += 1
        }
    }
}
#Preview { R() }
"#;
    run(|| {
        let mut s = inline(source);
        let r = s.render();
        let p = center(&r, "count");
        // A short pull does not refresh.
        s.swipe(p, Point::new(p.x, p.y + 30.0), 3);
        assert_eq!(text(&s.render(), "count"), "refreshed 0");
        s.swipe(p, Point::new(p.x, p.y + 90.0), 3);
        s.settle();
        assert_eq!(text(&s.render(), "count"), "refreshed 1");
        // Scrolled down, the same pull scrolls back instead.
        s.swipe(p, Point::new(p.x, p.y - 300.0), 5);
        s.render();
        s.swipe(p, Point::new(p.x, p.y + 90.0), 3);
        s.settle();
        assert_eq!(text(&s.render(), "count"), "refreshed 1");
    });
}

/// A session on a corpus file.
fn corpus(rel: &str) -> Session {
    let source = std::fs::read_to_string(repo().join("fixtures/corpus").join(rel)).unwrap();
    inline(&source)
}

#[test]
fn corpus_gesture_board_drags_double_taps_and_long_presses() {
    run(|| {
        let mut s = corpus("30_gesture_board/GestureBoardView.swift");
        let r = s.render();
        assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
        let card = center(&r, "card");
        // While the finger is down the card follows it and reads "Moving…".
        assert!(s.touch_begin(card));
        assert!(s.touch_move(Point::new(card.x + 40.0, card.y + 20.0)));
        let r = s.render();
        assert!(r.find("Moving…").is_some());
        assert!(s.touch_end(Point::new(card.x + 40.0, card.y + 20.0)));
        let r = s.render();
        assert_eq!(text(&r, "status"), "Dropped at 40, 20");
        assert!(r.find("Drag me").is_some());
        assert!(s.swipe(card, Point::new(card.x + 150.0, card.y), 6));
        assert_eq!(text(&s.render(), "status"), "Swiped right");
        // Double tap: favorite.
        assert!(s.tap_count("#sticker-2", 2));
        assert_eq!(text(&s.render(), "status"), "Favorited sun.max.fill");
        // A long press removes the sticker.
        assert!(s.long_press("#sticker-1", 900.0));
        let r = s.render();
        assert_eq!(text(&r, "status"), "Removed a sticker");
        assert!(r.find("#sticker-1").is_none());
    });
}

#[test]
fn corpus_animated_settings_end_in_their_final_state() {
    run(|| {
        let mut s = corpus("31_animated_settings/AnimatedSettingsView.swift");
        let r = s.render();
        assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
        assert_eq!(text(&r, "summary"), "Plus includes 5 devices.");
        assert!(s.tap("#plan-Pro"));
        let r = s.render();
        assert_eq!(text(&r, "summary"), "Pro includes 20 devices.");
        // The pill is drawn behind the selected plan.
        let pill = r
            .tree
            .nodes
            .iter()
            .zip(&r.frames)
            .find(|(n, _)| n.name == "Capsule" && n.id.contains("Pro"))
            .map(|(_, f)| *f);
        assert!(pill.is_some(), "the pill follows the selection");
        assert!(s.tap("#details"));
        assert!(s.render().find("#summary").is_none());
        assert!(s.tap("#add"));
        assert!(s.render().find("4 new").is_some());
    });
}

#[test]
fn corpus_async_feed_loads_and_refreshes_on_the_virtual_clock() {
    run(|| {
        let mut s = corpus("33_async_feed/AsyncFeedView.swift");
        let r = s.render();
        assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
        // Section headers are uppercase.
        assert_eq!(text(&r, "status"), "6 POSTS");
        let p = center(&r, "post-1");
        s.swipe(p, Point::new(p.x, p.y + 90.0), 3);
        s.settle();
        let r = s.render();
        assert_eq!(text(&r, "status"), "7 POSTS · REFRESHED 1×");
        assert!(r.find("#post-101").is_some());
    });
}

#[test]
fn a_binding_into_state_stays_readable_while_the_state_is_mutated() {
    // `items.removeAll { $0.id == item.id }` with `item` a `ForEach($items)` binding: the
    // closure reads the array being modified (State's get, mutate, set).
    let source = r#"
import SwiftUI
struct Item: Identifiable { let id: Int }
struct V: View {
    @State private var items = [Item(id: 1), Item(id: 2), Item(id: 3)]
    var body: some View {
        VStack {
            ForEach($items) { $item in
                Button("Remove \(item.id)") { items.removeAll { $0.id == item.id } }
            }
        }
    }
}
#Preview { V() }
"#;
    run(|| {
        let mut s = inline(source);
        s.render();
        assert!(s.tap("Remove 2"));
        let r = s.render();
        assert!(r.find("Remove 1").is_some() && r.find("Remove 3").is_some());
        assert!(r.find("Remove 2").is_none());
        assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    });
}
