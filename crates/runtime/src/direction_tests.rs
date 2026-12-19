//! Stage 13b: right-to-left layout, locales and the environment values a subtree reads.

#![allow(clippy::unwrap_used, clippy::float_cmp)]

use swiftpeek_index::ProjectIndex;

use super::*;
use crate::tree::Draw;

fn render(source: &str, options: RenderOptions) -> Rendered {
    swiftpeek_interp::on_large_stack({
        let source = source.to_owned();
        move || {
            let mut index = ProjectIndex::new("in-memory");
            index.set_file("Inline.swift", &source);
            Session::open(&index, "Inline.swift", 0, options, Assets::empty())
                .unwrap()
                .render()
        }
    })
    .unwrap()
}

fn arabic() -> RenderOptions {
    RenderOptions {
        locale: locale::by_id("ar").unwrap(),
        right_to_left: true,
        ..RenderOptions::default()
    }
}

/// The frame of the text `s`.
fn text(r: &Rendered, s: &str) -> Rect {
    for (i, n) in r.tree.nodes.iter().enumerate() {
        if let Draw::Text(t) = &n.draw
            && t.text == s
        {
            return r.frames[i];
        }
    }
    panic!("no text {s:?} in {:?}", r.layout_dump())
}

fn has_text(r: &Rendered, s: &str) -> bool {
    r.tree
        .nodes
        .iter()
        .any(|n| matches!(&n.draw, Draw::Text(t) if t.text == s))
}

const ROW: &str = r#"
import SwiftUI
struct V: View {
    var body: some View {
        VStack(alignment: .leading) {
            HStack {
                Text("first")
                Text("second")
            }
            Text("leading")
            HStack {
                Text("left")
                Text("right")
            }
            .environment(\.layoutDirection, .leftToRight)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.leading, 20)
    }
}
#Preview { V() }
"#;

#[test]
fn a_right_to_left_session_mirrors_stacks_alignment_and_padding() {
    let ltr = render(ROW, RenderOptions::default());
    let rtl = render(ROW, arabic());
    let width = RenderOptions::default().device.screen.width;
    // Every frame is the mirror image of its left-to-right frame...
    for s in ["first", "second", "leading"] {
        let (a, b) = (text(&ltr, s), text(&rtl, s));
        assert!((b.x - (width - a.max_x())).abs() < 0.01, "{s}: {a:?} {b:?}");
        assert_eq!(a.y, b.y);
    }
    // ...so the first item of a stack is on the right, the leading padding on the right.
    assert!(text(&rtl, "first").x > text(&rtl, "second").x);
    assert!(text(&rtl, "leading").max_x() <= width - 20.0 + 0.01);
    // A left-to-right island keeps its order, at the leading (right) edge of the screen.
    assert!(text(&rtl, "left").x < text(&rtl, "right").x);
    assert!(text(&rtl, "right").max_x() > width / 2.0);
}

#[test]
fn controls_and_chevrons_point_the_other_way() {
    let src = r#"
import SwiftUI
struct V: View {
    var body: some View {
        NavigationStack {
            List {
                NavigationLink("Next") { Text("Detail") }
                Label("Forward", systemImage: "chevron.forward")
                Image(systemName: "chevron.right")
            }
            .navigationTitle("Title")
        }
    }
}
#Preview { V() }
"#;
    let symbols = |r: &Rendered| -> Vec<String> {
        r.tree
            .nodes
            .iter()
            .filter_map(|n| match &n.draw {
                Draw::Symbol { name, .. } => Some(name.clone()),
                _ => None,
            })
            .collect()
    };
    let ltr = symbols(&render(src, RenderOptions::default()));
    let rtl = symbols(&render(src, arabic()));
    // The disclosure chevron and `*.forward` names flip; an explicit `chevron.right` stays.
    assert_eq!(ltr, ["chevron.right", "chevron.forward", "chevron.right"]);
    assert_eq!(rtl, ["chevron.left", "chevron.backward", "chevron.right"]);
}

#[test]
fn a_right_to_left_switch_has_its_knob_on_the_left() {
    let src = r#"
import SwiftUI
struct V: View {
    var body: some View {
        Toggle("On", isOn: .constant(true)).labelsHidden()
    }
}
#Preview { V() }
"#;
    let knob_x = |r: &Rendered| {
        // The knob: the white ellipse.
        r.list
            .items
            .iter()
            .find_map(|i| match i {
                swiftpeek_render::Item::Fill {
                    shape: swiftpeek_render::Shape::Ellipse(e),
                    paint: swiftpeek_render::Paint::Solid(c),
                } if *c == Color::WHITE => Some(e.x + e.width / 2.0),
                _ => None,
            })
            .unwrap()
    };
    let switch = |r: &Rendered| {
        r.tree
            .nodes
            .iter()
            .position(|n| matches!(n.draw, Draw::Switch { .. }))
            .map(|i| r.frames[i])
            .unwrap()
    };
    let ltr = render(src, RenderOptions::default());
    let rtl = render(src, arabic());
    assert!(knob_x(&ltr) > switch(&ltr).x + switch(&ltr).width / 2.0);
    assert!(knob_x(&rtl) < switch(&rtl).x + switch(&rtl).width / 2.0);
}

#[test]
fn the_program_formats_and_reads_in_the_locale() {
    let src = r#"
import SwiftUI
struct Probe: View {
    @Environment(\.layoutDirection) var direction
    @Environment(\.locale) var locale
    var body: some View {
        Text("\(direction == .rightToLeft ? "rtl" : "ltr") \(locale.identifier)")
    }
}
struct V: View {
    var body: some View {
        VStack {
            Probe()
            Text(1234.5.formatted())
            Text(0.25, format: .percent)
            Text(Date(timeIntervalSince1970: 0).formatted(date: .long, time: .omitted))
            VStack {
                // `formatted()` uses `Locale.current`; `Text(_:format:)` the environment.
                Text(1234.5.formatted())
                Text(1234.5, format: .number)
                Probe()
            }
            .environment(\.locale, Locale(identifier: "de_DE"))
            .environment(\.layoutDirection, .leftToRight)
        }
    }
}
#Preview { V() }
"#;
    let fr = render(
        src,
        RenderOptions {
            locale: locale::by_id("fr_FR").unwrap(),
            ..RenderOptions::default()
        },
    );
    for s in [
        "ltr fr_FR",
        "1\u{202f}234,5",
        "25\u{202f}%",
        "1 janvier 1970",
        "1.234,5",
        "ltr de_DE",
    ] {
        assert!(has_text(&fr, s), "{s:?} missing:\n{}", fr.layout_dump());
    }
    let ar = render(src, arabic());
    for s in ["rtl ar", "١٬٢٣٤٫٥", "ltr de_DE"] {
        assert!(has_text(&ar, s), "{s:?} missing:\n{}", ar.layout_dump());
    }
}

#[test]
fn a_subtree_reads_its_own_dynamic_type_size() {
    let src = r#"
import SwiftUI
struct Probe: View {
    @Environment(\.dynamicTypeSize) var size
    var body: some View {
        Text(size.isAccessibilitySize ? "accessibility" : "standard")
    }
}
struct V: View {
    var body: some View {
        VStack {
            Probe()
            Probe().dynamicTypeSize(.accessibility2)
        }
    }
}
#Preview { V() }
"#;
    let r = render(src, RenderOptions::default());
    assert!(has_text(&r, "standard"));
    assert!(has_text(&r, "accessibility"));
}

#[test]
fn switching_the_locale_keeps_the_state() {
    let src = r#"
import SwiftUI
struct V: View {
    @State private var count = 0
    var body: some View {
        Button("Count \(count)") { count += 1 }
    }
}
#Preview { V() }
"#;
    swiftpeek_interp::on_large_stack(|| {
        let mut index = ProjectIndex::new("in-memory");
        index.set_file("Inline.swift", src);
        let mut s = Session::open(
            &index,
            "Inline.swift",
            0,
            RenderOptions::default(),
            Assets::empty(),
        )
        .unwrap();
        s.render();
        assert!(s.tap("Count 0"));
        s.set_locale(locale::by_id("he").unwrap(), true);
        let r = s.render();
        assert!(has_text(&r, "Count 1"));
        assert!(r.tree.root.and_then(|i| r.tree.get(i)).unwrap().rtl == Some(true));
    })
    .unwrap();
}

#[test]
fn a_right_to_left_scroll_view_starts_on_the_right_and_follows_the_finger() {
    let src = r#"
import SwiftUI
struct V: View {
    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 0) {
                ForEach(0..<10) { i in
                    Text("Item \(i)").frame(width: 100)
                }
            }
        }
    }
}
#Preview { V() }
"#;
    swiftpeek_interp::on_large_stack(|| {
        let mut index = ProjectIndex::new("in-memory");
        index.set_file("Inline.swift", src);
        let mut s = Session::open(&index, "Inline.swift", 0, arabic(), Assets::empty()).unwrap();
        let r = s.render();
        let width = s.options().device.screen.width;
        // The first item is at the right edge.
        let first = text(&r, "Item 0");
        assert!(first.max_x() > width - 100.0, "{first:?}");
        // A finger moving right reveals the items further on (to the left).
        let y = first.y + 5.0;
        assert!(s.drag(Point::new(100.0, y), Point::new(250.0, y)));
        let r = s.render();
        assert!(text(&r, "Item 0").x > first.x + 100.0);
        // Moving back left returns to the start; it cannot go past it.
        assert!(s.drag(Point::new(250.0, y), Point::new(100.0, y)));
        assert!(!s.drag(Point::new(250.0, y), Point::new(100.0, y)));
    })
    .unwrap();
}

/// The y of the first text under a large title `title`.
fn under_title(title: &str, device: &str, ios: Option<u8>, modifier: &str) -> f32 {
    let src = format!(
        r#"
import SwiftUI
struct V: View {{
    var body: some View {{
        NavigationStack {{
            VStack(spacing: 0) {{
                Text("content")
                Spacer()
            }}
            .navigationTitle("{title}")
            {modifier}
        }}
    }}
}}
#Preview {{ V() }}
"#
    );
    let options = RenderOptions {
        device: swiftpeek_devices::by_id(device).unwrap(),
        ios,
        ..RenderOptions::default()
    };
    text(&render(&src, options), "content").y
}

#[test]
fn a_large_title_takes_52_points_and_more_in_arabic_script() {
    let inline = ".navigationBarTitleDisplayMode(.inline)";
    for (device, growth) in [
        ("iphone-16-pro", 17.0 / 3.0),
        ("iphone-16e", 17.0 / 3.0),
        ("iphone-17-pro", 17.0 / 3.0),
        ("iphone-se-3", 5.5),
    ] {
        for ios in [Some(18), Some(26)] {
            let bar = under_title("Title", device, ios, inline);
            let latin = under_title("Title", device, ios, "");
            let arabic = under_title("العنوان", device, ios, "");
            let case = format!("{device} {ios:?}: {bar} {latin} {arabic}");
            assert!((latin - bar - 52.0).abs() < 0.01, "{case}");
            assert!((arabic - latin - growth).abs() < 0.01, "{case}");
            // An inline title stays in the 44 pt bar.
            let inline_arabic = under_title("العنوان", device, ios, inline);
            assert!((inline_arabic - bar).abs() < 0.01, "{case}");
        }
    }
}

#[test]
fn a_swiftui_text_keeps_its_line_height_in_arabic_script() {
    let src = r#"
import SwiftUI
#Preview { VStack { Text("Hello"); Text("مرحبا") } }
"#;
    let r = render(src, RenderOptions::default());
    assert_eq!(text(&r, "Hello").height, text(&r, "مرحبا").height);
}
