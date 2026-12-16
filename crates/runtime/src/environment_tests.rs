//! Stage 13a: Dynamic Type sizes, landscape and the size classes the program reads.

#![allow(clippy::unwrap_used, clippy::float_cmp)]

use swiftpeek_devices::Orientation;
use swiftpeek_index::ProjectIndex;

use super::*;
use crate::tree::Draw;

fn session(source: &str, options: RenderOptions) -> Session {
    let mut index = ProjectIndex::new("in-memory");
    index.set_file("Inline.swift", source);
    Session::open(&index, "Inline.swift", 0, options, Assets::empty()).unwrap()
}

fn render(source: &str, options: RenderOptions) -> Rendered {
    swiftpeek_interp::on_large_stack({
        let source = source.to_owned();
        move || session(&source, options).render()
    })
    .unwrap()
}

/// The font size and frame of the text `s`.
fn text(r: &Rendered, s: &str) -> (f32, Rect) {
    for (i, n) in r.tree.nodes.iter().enumerate() {
        if let Draw::Text(t) = &n.draw
            && t.text == s
        {
            return (t.font.size, r.frames[i]);
        }
    }
    panic!("no text {s:?}")
}

fn at(dt: DynamicTypeSize) -> RenderOptions {
    RenderOptions {
        dynamic_type: dt,
        ..RenderOptions::default()
    }
}

fn landscape(id: &str) -> RenderOptions {
    RenderOptions {
        device: swiftpeek_devices::by_id_oriented(id, Orientation::Landscape).unwrap(),
        ..RenderOptions::default()
    }
}

const STYLES: &str = r#"
import SwiftUI
struct V: View {
    var body: some View {
        VStack {
            Text("body")
            Text("title").font(.title)
            Text("fixed").font(.system(size: 17))
            Text("custom").font(.custom("Avenir", size: 20))
            Text("custom fixed").font(.custom("Avenir", fixedSize: 20))
            Text("relative").font(.custom("Avenir", size: 20, relativeTo: .title))
            Text("clamped").dynamicTypeSize(...DynamicTypeSize.xLarge)
            Text("raised").dynamicTypeSize(.accessibility2 ... .accessibility5)
            Text("set").dynamicTypeSize(.xSmall)
        }
    }
}
#Preview { V() }
"#;

#[test]
fn text_styles_follow_the_dynamic_type_size() {
    let large = render(STYLES, at(DynamicTypeSize::Large));
    assert_eq!(text(&large, "body").0, 17.0);
    assert_eq!(text(&large, "title").0, 28.0);
    assert_eq!(text(&large, "custom").0, 20.0);
    assert_eq!(text(&large, "clamped").0, 17.0);
    assert_eq!(
        text(&large, "raised").0,
        33.0,
        "clamped up to accessibility2"
    );
    assert_eq!(text(&large, "set").0, 14.0);

    let ax3 = render(STYLES, at(DynamicTypeSize::Accessibility3));
    assert_eq!(text(&ax3, "body").0, 40.0);
    assert_eq!(text(&ax3, "title").0, 48.0);
    // Fixed sizes do not grow; custom fonts grow with the body (or their style).
    assert_eq!(text(&ax3, "fixed").0, 17.0);
    assert_eq!(text(&ax3, "custom fixed").0, 20.0);
    assert!((text(&ax3, "custom").0 - 20.0 * 40.0 / 17.0).abs() < 1e-3);
    assert!((text(&ax3, "relative").0 - 20.0 * 48.0 / 28.0).abs() < 1e-3);
    // `...xLarge` caps the size, `.xSmall` sets it.
    assert_eq!(text(&ax3, "clamped").0, 19.0);
    assert_eq!(text(&ax3, "raised").0, 40.0);
    assert_eq!(text(&ax3, "set").0, 14.0);
    // Taller lines.
    assert!(text(&ax3, "body").1.height > text(&large, "body").1.height * 2.0);
}

#[test]
fn the_program_reads_the_dynamic_type_size_and_size_classes() {
    let src = r#"
import SwiftUI
struct V: View {
    @Environment(\.dynamicTypeSize) var size
    @Environment(\.verticalSizeClass) var vertical
    @Environment(\.horizontalSizeClass) var horizontal
    var body: some View {
        VStack {
            Text(size.isAccessibilitySize ? "accessible" : "standard")
            Text(size >= .xLarge ? "big" : "small")
            Text(size == .large ? "default" : "custom")
            Text(vertical == .compact ? "short" : "tall")
            Text(horizontal == .regular ? "wide" : "narrow")
        }
    }
}
#Preview { V() }
"#;
    let has = |r: &Rendered, s: &str| {
        r.tree
            .nodes
            .iter()
            .any(|n| matches!(&n.draw, Draw::Text(t) if t.text == s))
    };
    let r = render(src, RenderOptions::default());
    for s in ["standard", "small", "default", "tall", "narrow"] {
        assert!(has(&r, s), "{s}");
    }
    let r = render(src, at(DynamicTypeSize::Accessibility1));
    for s in ["accessible", "big", "custom"] {
        assert!(has(&r, s), "{s}");
    }
    let r = render(src, landscape("iphone-16-pro"));
    assert!(has(&r, "short") && has(&r, "narrow"));
    let r = render(src, landscape("iphone-17-pro-max"));
    assert!(has(&r, "short") && has(&r, "wide"));
}

#[test]
fn bars_keep_their_size_and_large_titles_grow() {
    let src = r#"
import SwiftUI
struct V: View {
    var body: some View {
        NavigationStack {
            Text("content")
                .navigationTitle("Title")
                .toolbar { Button("Edit") {} }
        }
    }
}
struct I: View {
    var body: some View {
        NavigationStack {
            Text("inline").navigationTitle("Inline").navigationBarTitleDisplayMode(.inline)
        }
    }
}
#Preview { V() }
"#;
    let large = render(src, at(DynamicTypeSize::Large));
    let ax = render(src, at(DynamicTypeSize::Accessibility2));
    assert_eq!(text(&ax, "Edit").0, text(&large, "Edit").0, "bar buttons");
    assert!(
        text(&ax, "Title").0 > text(&large, "Title").0,
        "large title"
    );
    assert!(text(&ax, "content").0 > text(&large, "content").0);
}

#[test]
fn landscape_has_compact_bars_and_side_insets() {
    let src = r#"
import SwiftUI
struct V: View {
    var body: some View {
        TabView {
            NavigationStack {
                Text("content").navigationTitle("Title")
            }
            .tabItem { Label("Home", systemImage: "house") }
        }
    }
}
#Preview { V() }
"#;
    let portrait = render(src, RenderOptions::default());
    let r = render(src, landscape("iphone-16-pro"));
    assert_eq!(r.list.size, Size::new(874.0, 402.0));
    let (title, frame) = text(&r, "Title");
    // The title is inline (headline) in the 44 pt bar at the top (recorded in the iOS 18.6
    // Simulator), not a large title.
    assert_eq!(title, 17.0);
    assert!(frame.y >= 0.0 && frame.max_y() <= 44.0, "{frame:?}");
    assert!(text(&portrait, "Title").0 > 30.0);
    // The tab title sits beside its icon in a 32 pt bar above the 21 pt inset.
    let (_, home) = text(&r, "Home");
    assert!(
        home.y > 402.0 - 21.0 - 32.0 && home.max_y() < 402.0 - 21.0,
        "{home:?}"
    );
    // Content stays inside the side insets.
    let (_, content) = text(&r, "content");
    assert!(content.x >= 62.0 && content.max_x() <= 874.0 - 62.0);
}

#[test]
fn switching_orientation_and_text_size_keeps_state() {
    let src = r#"
import SwiftUI
struct V: View {
    @State var n = 0
    var body: some View { Button("Count \(n)") { n += 1 } }
}
#Preview { V() }
"#;
    swiftpeek_interp::on_large_stack(move || {
        let mut s = session(src, RenderOptions::default());
        let r = s.render();
        let (_, f) = text(&r, "Count 0");
        assert!(s.tap_at(Point::new(f.x + 2.0, f.y + 2.0)));
        s.set_device(s.options().device.oriented(Orientation::Landscape));
        s.set_dynamic_type(DynamicTypeSize::XxxLarge);
        let r = s.render();
        let (size, _) = text(&r, "Count 1");
        assert_eq!(size, 23.0);
        assert_eq!(r.list.size.width, 874.0);
    })
    .unwrap();
}
