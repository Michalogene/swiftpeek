//! Stage 13c: the iOS 26 (Liquid Glass) theme, chosen by the device's iOS major or by the
//! `ios` option, and the glass styles. Stage 13d: the recorded iOS 26 frames, the landscape
//! glass bars and grouped toolbar items.

#![allow(clippy::unwrap_used, clippy::float_cmp)]

use swiftpeek_index::ProjectIndex;

use super::*;
use crate::tree::{Draw, Fill, ShapeKind};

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

fn on(device: &str) -> RenderOptions {
    RenderOptions {
        device: swiftpeek_devices::by_id(device).unwrap(),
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
    panic!("no text {s:?}");
}

/// Frames of the nodes named `name`, in tree order.
fn frames(r: &Rendered, name: &str) -> Vec<Rect> {
    r.tree
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.name == name)
        .map(|(i, _)| r.frames[i])
        .collect()
}

/// The shapes of the nodes named `name`, in tree order.
fn shapes(r: &Rendered, name: &str) -> Vec<(ShapeKind, Option<Fill>)> {
    r.tree
        .nodes
        .iter()
        .filter(|n| n.name == name)
        .filter_map(|n| match &n.draw {
            Draw::Shape { shape, fill, .. } => Some((*shape, fill.clone())),
            _ => None,
        })
        .collect()
}

const LIST: &str = r#"
import SwiftUI
struct V: View {
    var body: some View {
        List {
            Section("Header") {
                Text("One")
                Text("Two")
            }
        }
        .listStyle(.insetGrouped)
    }
}
#Preview { V() }
"#;

#[test]
fn the_theme_follows_the_device_and_the_ios_option() {
    assert_eq!(on("iphone-16-pro").ios_major(), 18);
    assert_eq!(on("iphone-17-pro").ios_major(), 26);
    let forced = RenderOptions {
        ios: Some(18),
        ..on("iphone-17-pro")
    };
    assert_eq!(forced.ios_major(), 18);
    let gap = |r: &Rendered| ((text(r, "Two").y - text(r, "One").y) * 100.0).round() / 100.0;
    // Rows are 44 pt apart on iOS 18 and 52 pt on iOS 26.
    assert_eq!(gap(&render(LIST, on("iphone-16-pro"))), 44.0);
    assert_eq!(gap(&render(LIST, on("iphone-17-pro"))), 52.0);
    assert_eq!(gap(&render(LIST, forced)), 44.0);
    let ios26_on_16 = RenderOptions {
        ios: Some(26),
        ..on("iphone-16-pro")
    };
    assert_eq!(gap(&render(LIST, ios26_on_16)), 52.0);
}

#[test]
fn ios26_section_headers_are_not_uppercased_and_cards_are_rounder() {
    let texts = |r: &Rendered| -> Vec<String> {
        r.tree
            .nodes
            .iter()
            .filter_map(|n| match &n.draw {
                Draw::Text(t) => Some(t.text.clone()),
                _ => None,
            })
            .collect()
    };
    let old = render(LIST, on("iphone-16-pro"));
    let new = render(LIST, on("iphone-17-pro"));
    assert!(texts(&old).contains(&"HEADER".to_owned()));
    assert!(texts(&new).contains(&"Header".to_owned()));
    let radius = |r: &Rendered| {
        r.tree
            .nodes
            .iter()
            .find_map(|n| match &n.draw {
                Draw::Clip(ShapeKind::RoundedRect { radius, .. }) => Some(*radius),
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(radius(&old), 10.0);
    assert_eq!(radius(&new), 26.0);
}

#[test]
fn ios26_renews_the_vivid_system_colors() {
    let blue = |ios| system_color_for("blue", Scheme::Light, ios).unwrap();
    assert_eq!(blue(18).hex(), "#007affff");
    assert_eq!(blue(26).hex(), "#0088ffff");
    let dark = system_color_for("blue", Scheme::Dark, 26).unwrap();
    assert_eq!(dark.hex(), "#0091ffff");
    // Grays, labels and backgrounds are unchanged.
    for name in [
        "label",
        "systemGray",
        "systemGroupedBackground",
        "separator",
    ] {
        for scheme in [Scheme::Light, Scheme::Dark] {
            assert_eq!(
                system_color_for(name, scheme, 26),
                system_color(name, scheme),
                "{name}"
            );
        }
    }
}

const BUTTONS: &str = r#"
import SwiftUI
struct V: View {
    var body: some View {
        VStack {
            Button("Bordered") {}.buttonStyle(.bordered)
            Button("Glass") {}.buttonStyle(.glass)
            Button("Prominent") {}.buttonStyle(.glassProminent)
            Text("Effect").padding().glassEffect(.regular.tint(.red), in: .rect(cornerRadius: 12))
            Toggle("Switch", isOn: .constant(true))
        }
    }
}
#Preview { V() }
"#;

#[test]
fn glass_styles_draw_on_glass_in_both_themes() {
    for device in ["iphone-16-pro", "iphone-17-pro"] {
        let r = render(BUTTONS, on(device));
        assert!(r.diagnostics.is_empty(), "{device}: {:?}", r.diagnostics);
        let glass = shapes(&r, "Glass");
        assert_eq!(glass.len(), 3, "{device}");
        // Buttons are capsules, the effect takes the given shape.
        assert_eq!(glass[0].0, ShapeKind::Capsule);
        assert_eq!(glass[1].0, ShapeKind::Capsule);
        assert!(
            matches!(glass[2].0, ShapeKind::RoundedRect { radius, .. } if radius == 12.0),
            "{:?}",
            glass[2].0
        );
        // The prominent one is tinted with the accent color, the effect with its tint.
        let accent = system_color_for("blue", Scheme::Light, on(device).ios_major());
        assert_eq!(glass[1].1, accent.map(Fill::Color), "{device}");
        let red = system_color_for("red", Scheme::Light, on(device).ios_major());
        assert_eq!(glass[2].1, red.map(Fill::Color), "{device}");
        // A glass button is as high as a bordered one (34.33 pt in the iOS 26.2 Simulator).
        let bordered = frames(&r, "ButtonBackground")[0].height;
        let glass = frames(&r, "Glass")[0].height;
        assert!((bordered - glass).abs() < 0.01, "{bordered} {glass}");
        assert!((glass - 103.0 / 3.0).abs() < 0.01, "{glass}");
    }
}

#[test]
fn ios26_controls_change_shape() {
    let old = render(BUTTONS, on("iphone-16-pro"));
    let new = render(BUTTONS, on("iphone-17-pro"));
    // `.bordered`: a tinted rounded rectangle, then a gray capsule.
    let bg = |r: &Rendered| shapes(r, "ButtonBackground")[0].clone();
    assert!(matches!(bg(&old).0, ShapeKind::RoundedRect { .. }));
    assert_eq!(bg(&new).0, ShapeKind::Capsule);
    assert_eq!(
        bg(&new).1,
        system_color("secondarySystemFill", Scheme::Light).map(Fill::Color)
    );
    // The switch is 51 × 31 with a round knob, then 63 × 28 with a pill.
    let switch = |r: &Rendered| frames(r, "Switch")[0];
    assert_eq!((switch(&old).width, switch(&old).height), (51.0, 31.0));
    assert_eq!((switch(&new).width, switch(&new).height), (63.0, 28.0));
    let knob = |r: &Rendered| {
        r.tree
            .nodes
            .iter()
            .find_map(|n| match n.draw {
                Draw::Switch { knob, .. } => Some(knob),
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(knob(&old), 27.0);
    assert_eq!(knob(&new), 37.0);
}

const TABS: &str = r#"
import SwiftUI
struct V: View {
    var body: some View {
        TabView {
            NavigationStack {
                List { Text("Row") }
                    .navigationTitle("Title")
                    .toolbar {
                        ToolbarItem(placement: .topBarLeading) {
                            Button { } label: { Image(systemName: "plus") }
                        }
                        ToolbarItem(placement: .topBarTrailing) { Button("Edit") {} }
                    }
            }
            .tabItem { Label("Home", systemImage: "house") }
            Text("Second").tabItem { Label("Settings", systemImage: "gearshape") }
            Text("Third").tabItem { Label("Profile", systemImage: "person") }
        }
    }
}
#Preview { V() }
"#;

#[test]
fn ios26_bars_float_on_glass() {
    let r = render(TABS, on("iphone-17-pro-max"));
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    let glass = frames(&r, "Glass");
    // Two bar items and the tab bar.
    assert_eq!(glass.len(), 3, "{glass:?}");
    let (plus, edit, tab_bar) = (glass[0], glass[1], glass[2]);
    // Bar items: 44 pt glass from the top safe-area inset, 20 pt from the screen edges; an
    // icon gets a circle.
    assert_eq!(
        (plus.x, plus.y, plus.width, plus.height),
        (20.0, 62.0, 44.0, 44.0)
    );
    assert_eq!((edit.max_x(), edit.y, edit.height), (420.0, 62.0, 44.0));
    assert!(edit.width > 44.0);
    // The tab bar: a 62 pt capsule, 94 pt buttons 86 pt apart and 4 pt insets, centred,
    // 21 pt above the screen bottom (recorded: 188 pt for two tabs, iOS 26.2).
    assert_eq!(tab_bar.height, 62.0);
    assert_eq!(tab_bar.width, 3.0 * 86.0 + 16.0);
    let pill = frames(&r, "TabSelection")[0];
    assert_eq!((pill.width, pill.height), (94.0, 54.0));
    assert_eq!(tab_bar.x, (440.0 - tab_bar.width) / 2.0);
    assert_eq!(956.0 - tab_bar.max_y(), 21.0);
    // The selected tab sits in a pill; the content's safe area is unchanged.
    assert_eq!(frames(&r, "TabSelection").len(), 1);
    let content = frames(&r, "TabContent")[0];
    assert_eq!(content.max_y(), 956.0 - 83.0);
    // The iOS 18 theme keeps the full-width bar with its hairline and no glass.
    let old = render(TABS, on("iphone-16-pro"));
    assert!(frames(&old, "Glass").is_empty());
    assert_eq!(frames(&old, "BarBackground").len(), 1);
}

#[test]
fn ios26_bars_follow_the_recorded_frames() {
    // iPhone 17 Pro (402 pt): the layout margin is 16 pt (recorded: the icon platter at
    // 342…386, the large title at x 16, the large bar 62…168).
    let r = render(TABS, on("iphone-17-pro"));
    let glass = frames(&r, "Glass");
    let (plus, edit) = (glass[0], glass[1]);
    assert_eq!((plus.x, plus.y, plus.width), (16.0, 62.0, 44.0));
    assert_eq!(edit.max_x(), 386.0);
    let title = text(&r, "Title");
    assert_eq!(title.x, 16.0);
    assert_eq!(title.y, 62.0 + 54.0 + 11.0 / 3.0);
    // The bar button's frame is its glass less 4 pt: 36 pt high, the label 12 pt inside.
    let button = frames(&r, "Button")
        .into_iter()
        .find(|f| f.height == 36.0 && f.width > 44.0)
        .unwrap();
    assert_eq!((button.y, button.max_x()), (66.0, 382.0));
    assert_eq!(text(&r, "Edit").x, button.x + 12.0);
    // An inline bar is 54 pt high: the content starts at 116.
    let inline = r#"
import SwiftUI
struct V: View {
    var body: some View {
        NavigationStack {
            Color.red.navigationTitle("Inline").navigationBarTitleDisplayMode(.inline)
        }
    }
}
#Preview { V() }
"#;
    let r = render(inline, on("iphone-17-pro"));
    let t = text(&r, "Inline");
    // Centred on the 44 pt row (recorded: the label's centre at 84), to the pixel.
    assert!((t.y + t.height / 2.0 - (62.0 + 22.0)).abs() < 0.5, "{t:?}");
    let content = frames(&r, "Color")[0];
    assert_eq!(content.y, 116.0);
}

#[test]
fn ios26_landscape_bars_are_compact_glass() {
    let options = RenderOptions {
        device: swiftpeek_devices::by_id("iphone-17-pro")
            .unwrap()
            .oriented(swiftpeek_devices::Orientation::Landscape),
        ..RenderOptions::default()
    };
    let r = render(TABS, options);
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    let glass = frames(&r, "Glass");
    assert_eq!(glass.len(), 3, "{glass:?}");
    let (plus, edit, tab_bar) = (glass[0], glass[1], glass[2]);
    // The bar starts 24 pt below the top (no top inset), its items 38 pt from the screen
    // edges, inside the 62 pt side insets.
    assert_eq!((plus.x, plus.y, plus.height), (38.0, 24.0, 44.0));
    assert_eq!(edit.max_x(), 874.0 - 38.0);
    // The tab bar: a 44 pt capsule at the top of a 44 pt bar above the 20 pt inset, centred,
    // buttons 36 pt high with the title beside the icon; the content stops at the bar.
    assert_eq!((tab_bar.y, tab_bar.height), (338.0, 44.0));
    assert!((tab_bar.x + tab_bar.width / 2.0 - 437.0).abs() < 0.5);
    let pill = frames(&r, "TabSelection")[0];
    assert_eq!((pill.y, pill.height), (342.0, 36.0));
    let home = text(&r, "Home");
    assert!(home.x > pill.x + 20.0, "the title sits beside the icon");
    assert_eq!(frames(&r, "TabContent")[0].max_y(), 338.0);
}

#[test]
fn ios26_grouped_toolbar_items_share_one_capsule() {
    let source = r#"
import SwiftUI
struct V: View {
    var body: some View {
        NavigationStack {
            Text("Body")
                .toolbar {
                    ToolbarItemGroup(placement: .topBarTrailing) {
                        Button("Add", systemImage: "plus") {}
                        Button("Share", systemImage: "square.and.arrow.up") {}
                    }
                    ToolbarItemGroup(placement: .bottomBar) {
                        Button("Share", systemImage: "square.and.arrow.up") {}
                        Button("Delete", systemImage: "trash") {}
                    }
                }
        }
    }
}
#Preview { V() }
"#;
    let r = render(source, on("iphone-17-pro"));
    let glass = frames(&r, "Glass");
    assert_eq!(glass.len(), 2, "one capsule per group: {glass:?}");
    let (top, bottom) = (glass[0], glass[1]);
    assert_eq!((top.max_x(), top.y, top.height), (386.0, 62.0, 44.0));
    assert!(top.width > 2.0 * 36.0);
    // The bottom group sits at the leading margin, its glass hanging 7 pt below the top of
    // the 49 pt bar (recorded: the bottom item's frame at 804…840).
    assert_eq!((bottom.x, bottom.y, bottom.height), (16.0, 798.0, 48.0));
}

#[test]
fn liquid_glass_gallery_matches_its_goldens() {
    let file = tests::repo().join("fixtures/themes/LiquidGlass.swift");
    let failures = swiftpeek_interp::on_large_stack(move || {
        let mut failures = Vec::new();
        for (preview, name, scheme) in [
            (0, "controls", Scheme::Light),
            (1, "navigation", Scheme::Light),
            (1, "navigation_dark", Scheme::Dark),
        ] {
            let options = RenderOptions {
                scheme,
                ..on("iphone-17-pro")
            };
            let r = tests::render_file(&file, preview, options);
            assert!(r.diagnostics.is_empty(), "{name}: {:?}", r.diagnostics);
            if scheme == Scheme::Light {
                insta::assert_snapshot!(format!("liquid_glass_{name}"), r.layout_dump());
            }
            if let Err(e) = tests::check_golden(&format!("themes/{name}"), &r.frame) {
                failures.push(e);
            }
        }
        failures
    })
    .unwrap();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn implicit_shape_functions_resolve_next_to_shape_properties() {
    // `Shape.rect` (a property) and `Shape.rect(cornerRadius:)` (a method) share a name.
    let source = r#"
import SwiftUI
struct V: View {
    var body: some View {
        VStack {
            Text("A").padding().clipShape(.rect(cornerRadius: 12))
            Text("B").padding().clipShape(.rect)
            Text("C").padding().background(.red, in: .rect(cornerRadius: 6, style: .circular))
        }
    }
}
#Preview { V() }
"#;
    let r = render(source, on("iphone-16-pro"));
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    let clips: Vec<ShapeKind> = r
        .tree
        .nodes
        .iter()
        .filter_map(|n| match n.draw {
            Draw::Clip(s) => Some(s),
            _ => None,
        })
        .collect();
    assert_eq!(
        clips,
        vec![
            ShapeKind::RoundedRect {
                radius: 12.0,
                continuous: true
            },
            ShapeKind::Rect
        ]
    );
    let rounded = r.tree.nodes.iter().any(|n| {
        matches!(
            n.draw,
            Draw::Shape {
                shape: ShapeKind::RoundedRect {
                    radius: 6.0,
                    continuous: false
                },
                ..
            }
        )
    });
    assert!(rounded);
}
