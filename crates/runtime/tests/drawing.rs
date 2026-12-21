//! Drawing of real applications (Stage 19a, ADR-0032): effects, canvases, timelines,
//! preferences and anchors, `ModifiedContent`, and the values that come through UIKit.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use swiftpeek_index::{ProjectIndex, Severity};
use swiftpeek_layout::Rect;
use swiftpeek_runtime::{Assets, RenderOptions, Rendered, Scheme, Session};

/// Renders preview 0 of `source` without any runtime warning.
fn render(source: &str, scheme: Scheme) -> Rendered {
    let source = source.to_owned();
    swiftpeek_interp::on_large_stack(move || {
        let mut index = ProjectIndex::new("in-memory");
        index.set_file("V.swift", &source);
        let options = RenderOptions {
            scheme,
            ..RenderOptions::default()
        };
        let mut s = Session::open(&index, "V.swift", 0, options, Assets::empty()).unwrap();
        let r = s.render();
        let warnings: Vec<String> = r
            .diagnostics
            .iter()
            .filter(|d| d.severity >= Severity::Warning)
            .map(ToString::to_string)
            .collect();
        assert!(warnings.is_empty(), "{warnings:#?}");
        r
    })
    .unwrap()
}

#[track_caller]
fn frame(r: &Rendered, id: &str) -> Rect {
    let n = r
        .find(id)
        .unwrap_or_else(|| panic!("{id:?} not found:\n{}", r.layout_dump()));
    r.frames[n]
}

/// The color of the pixel at `(x, y)` in points.
fn pixel(r: &Rendered, x: f32, y: f32) -> [u8; 4] {
    #[allow(clippy::cast_precision_loss)]
    let scale = r.frame.width as f32 / 402.0;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (px, py) = ((x * scale) as usize, (y * scale) as usize);
    let i = (py * r.frame.width as usize + px) * 4;
    [
        r.frame.rgba[i],
        r.frame.rgba[i + 1],
        r.frame.rgba[i + 2],
        r.frame.rgba[i + 3],
    ]
}

#[track_caller]
fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 0.5, "{a} != {b}");
}

#[test]
fn preferences_and_anchors_reach_their_readers() {
    let r = render(
        r#"
import SwiftUI
struct Widest: PreferenceKey {
    static var defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = max(value, nextValue()) }
}
struct Bounds: PreferenceKey {
    static var defaultValue: [Anchor<CGRect>] = []
    static func reduce(value: inout [Anchor<CGRect>], nextValue: () -> [Anchor<CGRect>]) { value.append(contentsOf: nextValue()) }
}
struct V: View {
    @State private var widest: CGFloat = 0
    var body: some View {
        VStack(spacing: 20) {
            Color.blue.frame(width: 90, height: 20)
                .background(GeometryReader { p in Color.clear.preference(key: Widest.self, value: p.size.width) })
            Color.blue.frame(width: 130, height: 20)
                .background(GeometryReader { p in Color.clear.preference(key: Widest.self, value: p.size.width) })
            Text("widest \(Int(widest))")
            Color.orange.frame(width: widest, height: 10).accessibilityIdentifier("measured")
            HStack(spacing: 24) {
                Color.teal.frame(width: 40, height: 30).anchorPreference(key: Bounds.self, value: .bounds) { [$0] }
                Color.teal.frame(width: 60, height: 30).accessibilityIdentifier("second")
                    .anchorPreference(key: Bounds.self, value: .bounds) { [$0] }
            }
            .overlayPreferenceValue(Bounds.self) { anchors in
                GeometryReader { proxy in
                    ForEach(0..<anchors.count, id: \.self) { i in
                        let r = proxy[anchors[i]]
                        Rectangle().stroke(.red).frame(width: r.width + 8, height: r.height + 8)
                            .accessibilityIdentifier("outline-\(i)")
                            .position(x: r.midX, y: r.midY)
                    }
                }
            }
        }
        .onPreferenceChange(Widest.self) { widest = $0 }
    }
}
#Preview { V() }
"#,
        Scheme::Light,
    );
    assert!(r.shows_text("widest 130"), "{}", r.layout_dump());
    close(frame(&r, "measured").width, 130.0);
    let (item, outline) = (frame(&r, "second"), frame(&r, "outline-1"));
    close(outline.x, item.x - 4.0);
    close(outline.y, item.y - 4.0);
    close(outline.width, item.width + 8.0);
}

#[test]
fn modified_content_and_named_spaces() {
    let r = render(
        r#"
import SwiftUI
struct Badge: ViewModifier {
    func body(content: Content) -> some View { content.padding(8).accessibilityIdentifier("badge") }
}
extension View { func badge() -> some View { ModifiedContent(content: self, modifier: Badge()) } }
struct V: View {
    var body: some View {
        VStack(spacing: 10) {
            Color.purple.frame(width: 80, height: 30).badge()
            VStack {
                GeometryReader { g in
                    Color.pink.frame(width: g.frame(in: .named("box")).minY * 4, height: 10)
                        .accessibilityIdentifier("named")
                }
                .frame(width: 200, height: 10)
                .padding(.top, 15)
            }
            .coordinateSpace(name: "box")
        }
    }
}
#Preview { V() }
"#,
        Scheme::Light,
    );
    close(frame(&r, "badge").width, 96.0);
    close(frame(&r, "named").width, 60.0);
}

#[test]
fn effects_draw_without_moving_views() {
    let r = render(
        r#"
import SwiftUI
struct V: View {
    var body: some View {
        VStack(spacing: 20) {
            Color.red.frame(width: 100, height: 100).rotationEffect(.degrees(45)).accessibilityIdentifier("turned")
            Color.green.frame(width: 100, height: 100).mask(Circle()).accessibilityIdentifier("masked")
            Text("Blur").blur(radius: 4).accessibilityIdentifier("blurred")
            ZStack { Color.yellow; Color.blue.blendMode(.multiply).padding(10) }
                .frame(width: 100, height: 40).accessibilityIdentifier("blend")
        }
    }
}
#Preview { V() }
"#,
        Scheme::Light,
    );
    let turned = frame(&r, "turned");
    close(turned.width, 100.0);
    // A corner of the frame is outside the turned square; its center is inside.
    assert_eq!(
        pixel(&r, turned.x + 4.0, turned.y + 4.0),
        [255, 255, 255, 255]
    );
    let c = pixel(&r, turned.x + 50.0, turned.y + 50.0);
    assert!(c[0] > 200 && c[1] < 80, "{c:?}");
    let masked = frame(&r, "masked");
    close(masked.width, 100.0);
    assert_eq!(
        pixel(&r, masked.x + 4.0, masked.y + 4.0),
        [255, 255, 255, 255]
    );
    let blend = frame(&r, "blend");
    // Yellow multiplied by blue is a dark green.
    let c = pixel(&r, blend.x + 50.0, blend.y + 20.0);
    assert!(c[0] < 40 && c[1] > 60 && c[1] < 160 && c[2] < 40, "{c:?}");
}

#[test]
fn canvases_draw_after_layout_and_timelines_follow_virtual_time() {
    let r = render(
        r#"
import SwiftUI
struct V: View {
    var body: some View {
        VStack(spacing: 20) {
            Canvas { context, size in
                context.fill(Path(CGRect(x: 0, y: 0, width: size.width / 2, height: size.height)), with: .color(.red))
                var c = context
                c.translateBy(x: size.width * 0.75, y: size.height / 2)
                c.fill(Path(ellipseIn: CGRect(x: -10, y: -10, width: 20, height: 20)), with: .color(.blue))
            }
            .frame(width: 200, height: 60)
            .accessibilityIdentifier("canvas")
            TimelineView(.periodic(from: .now, by: 1)) { context in
                Text(context.date, style: .time)
            }
        }
    }
}
#Preview { V() }
"#,
        Scheme::Light,
    );
    let f = frame(&r, "canvas");
    close(f.width, 200.0);
    let left = pixel(&r, f.x + 20.0, f.y + 30.0);
    assert!(left[0] > 200 && left[2] < 80, "{left:?}");
    let dot = pixel(&r, f.x + 150.0, f.y + 30.0);
    assert!(dot[2] > 200 && dot[0] < 80, "{dot:?}");
    assert_eq!(pixel(&r, f.x + 120.0, f.y + 5.0), [255, 255, 255, 255]);
    assert!(r.shows_text("9:41\u{202f}AM"), "{}", r.layout_dump());
}

const UIKIT: &str = r#"
import SwiftUI
import UIKit
struct Rank: LayoutValueKey { static let defaultValue: Int = 0 }
struct Ranked: Layout {
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        CGSize(width: 100, height: CGFloat(subviews.count) * 30)
    }
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let ranked = subviews.sorted { $0[Rank.self] < $1[Rank.self] }
        for (i, s) in ranked.enumerated() {
            s.place(at: CGPoint(x: bounds.minX, y: bounds.minY + CGFloat(i) * 30), proposal: ProposedViewSize(width: 100, height: 20))
        }
    }
}
extension UIColor {
    static let accent = UIColor { traits in traits.userInterfaceStyle == .dark ? .systemYellow : .systemPurple }
}
struct V: View {
    var styled: AttributedString {
        var a = AttributedString("Styled")
        a.foregroundColor = .orange
        return a
    }
    var body: some View {
        let red = Color.red.resolve(in: EnvironmentValues())
        var white: CGFloat = 0
        var alpha: CGFloat = 0
        _ = UIColor(white: 0.5, alpha: 0.8).getWhite(&white, alpha: &alpha)
        return ScrollView {
            VStack(alignment: .leading, spacing: 10) {
                Color(.accent).frame(width: 40, height: 40).accessibilityIdentifier("accent")
                Color.gray.frame(maxWidth: .infinity).frame(height: 4).accessibilityIdentifier("full")
                Text("red \(red.red, specifier: "%.1f") white \(white, specifier: "%.1f") alpha \(alpha, specifier: "%.1f")")
                Text(styled)
                Text(try! AttributedString(markdown: "Some **bold** text"))
                Text("Font").font(Font(UIFont.boldSystemFont(ofSize: 20)))
                Image(uiImage: UIImage(systemName: "star.fill")!)
                Ranked {
                    Color.red.layoutValue(key: Rank.self, value: 2).accessibilityIdentifier("two")
                    Color.green.layoutValue(key: Rank.self, value: 1).accessibilityIdentifier("one")
                    Color.blue.accessibilityIdentifier("zero")
                }
                Color.clear.frame(width: 60, height: 20).background().backgroundStyle(.yellow)
                    .accessibilityIdentifier("styled-background")
                Rectangle().fill(AnyShapeStyle(Color.mint)).frame(width: 20, height: 20)
            }
        }
        .contentMargins(30)
    }
}
#Preview { V() }
"#;

#[test]
fn uikit_values_draw_like_swiftui_ones() {
    let light = render(UIKIT, Scheme::Light);
    let dark = render(UIKIT, Scheme::Dark);
    for t in [
        "red 1.0 white 0.5 alpha 0.8",
        "Styled",
        "Some bold text",
        "Font",
    ] {
        assert!(light.shows_text(t), "{t:?}:\n{}", light.layout_dump());
    }
    // `dynamicProvider`: purple in light, yellow in dark.
    let a = frame(&light, "accent");
    let (l, d) = (
        pixel(&light, a.x + 20.0, a.y + 20.0),
        pixel(&dark, a.x + 20.0, a.y + 20.0),
    );
    assert!(l[2] > 180 && l[1] < 120, "{l:?}");
    assert!(d[0] > 200 && d[1] > 180 && d[2] < 60, "{d:?}");
    // `.contentMargins(30)`: the content starts 30 points into the scroll view.
    let full = frame(&light, "full");
    close(full.x, 30.0);
    close(full.width, 402.0 - 60.0);
    close(a.y, light.safe_area.y + 30.0);
    // `layoutValue`: placed by rank.
    let (zero, one, two) = (
        frame(&light, "zero"),
        frame(&light, "one"),
        frame(&light, "two"),
    );
    close(one.y - zero.y, 30.0);
    close(two.y - one.y, 30.0);
    let b = frame(&light, "styled-background");
    let y = pixel(&light, b.x + 30.0, b.y + 10.0);
    assert!(y[0] > 200 && y[1] > 180 && y[2] < 60, "{y:?}");
}

#[test]
fn open_url_actions_run_their_handler() {
    let source = r#"
        import SwiftUI
        struct Row: View {
            @Environment(\.openURL) private var openURL
            var body: some View {
                Button("Open") { openURL(URL(string: "https://example.com/a")!) }
            }
        }
        struct V: View {
            @State private var opened: [String] = []
            var body: some View {
                VStack {
                    Text("opened \(opened.joined(separator: ","))")
                    Row()
                        .environment(\.openURL, OpenURLAction { url in
                            opened.append(url.lastPathComponent)
                            return .handled
                        })
                    Row()
                }
            }
        }
        #Preview { V() }
        "#;
    swiftpeek_interp::on_large_stack(move || {
        let mut index = ProjectIndex::new("in-memory");
        index.set_file("V.swift", source);
        let mut s = Session::open(
            &index,
            "V.swift",
            0,
            RenderOptions::default(),
            Assets::empty(),
        )
        .unwrap();
        let r = s.render();
        assert!(
            r.diagnostics.iter().all(|d| d.severity < Severity::Warning),
            "{:#?}",
            r.diagnostics
        );
        assert!(s.tap("Open"), "the first row has a handler");
        let r = s.render();
        assert!(r.shows_text("opened a"), "{}", r.layout_dump());
        assert!(s.opened_urls().is_empty(), "the handler took the URL");
    })
    .unwrap();
}

#[test]
fn angles_have_their_arithmetic() {
    let r = render(
        r#"
        import SwiftUI
        struct V: View {
            var body: some View {
                let a = Angle.degrees(90) / 2
                let b = -Angle.degrees(30) + .degrees(10) * 2
                var c = Angle.zero
                c += .degrees(5)
                return Text("a \(Int(a.degrees)) b \(Int(b.degrees.rounded())) c \(Int(c.degrees.rounded()))")
                    .rotationEffect(.degrees(-20) / 8)
            }
        }
        #Preview { V() }
        "#,
        Scheme::Light,
    );
    assert!(r.shows_text("a 45 b -10 c 5"), "{}", r.layout_dump());
}
