//! What the held-out check of 0.4 (`docs/real-code.md`, Stage 20a) taught the engine, reduced
//! to small views: bars, fields, section chrome, shape booleans, gradients, QR codes, widgets,
//! symbols, and one screen per view of a preview provider.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use swiftpeek_index::{ProjectIndex, Severity};
use swiftpeek_layout::Rect;
use swiftpeek_runtime::{Assets, RenderOptions, Rendered, Session, screens};

/// Renders preview `n` of `source`, and what it warns about.
fn render_with_warnings(source: &str, n: usize) -> (Rendered, Vec<String>) {
    let source = format!("import SwiftUI\n{source}");
    swiftpeek_interp::on_large_stack(move || {
        let mut index = ProjectIndex::new("in-memory");
        index.set_file("V.swift", &source);
        let options = RenderOptions::default();
        let mut s = Session::open(&index, "V.swift", n, options, Assets::empty()).unwrap();
        let r = s.render();
        let warnings = (r.diagnostics.iter())
            .filter(|d| d.severity >= Severity::Warning)
            .map(|d| d.message.clone())
            .collect();
        (r, warnings)
    })
    .unwrap()
}

#[track_caller]
fn render(source: &str) -> Rendered {
    let (r, warnings) = render_with_warnings(source, 0);
    assert!(warnings.is_empty(), "{warnings:#?}");
    r
}

#[track_caller]
fn frame(r: &Rendered, id: &str) -> Rect {
    let n = r
        .find(id)
        .unwrap_or_else(|| panic!("{id:?} not found:\n{}", r.layout_dump()));
    r.frames[n]
}

/// The color of the pixel at `(x, y)` in points.
fn pixel(r: &Rendered, x: f32, y: f32) -> [u8; 3] {
    #[allow(clippy::cast_precision_loss)]
    let scale = r.frame.width as f32 / 402.0;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (px, py) = ((x * scale) as usize, (y * scale) as usize);
    let i = (py * r.frame.width as usize + px) * 4;
    [r.frame.rgba[i], r.frame.rgba[i + 1], r.frame.rgba[i + 2]]
}

const WHITE: [u8; 3] = [255, 255, 255];
const BLACK: [u8; 3] = [0, 0, 0];

#[test]
fn shapes_combine() {
    let r = render(
        r#"
#Preview {
    VStack(spacing: 20) {
        Rectangle().subtracting(Circle()).fill(.black).frame(width: 100, height: 100)
            .accessibilityIdentifier("minus")
        Circle().intersection(Rectangle().offset(x: 50)).fill(.black).frame(width: 100, height: 100)
            .accessibilityIdentifier("and")
        Circle().union(Rectangle().inset(by: 20)).fill(.black).frame(width: 100, height: 100)
            .accessibilityIdentifier("or")
    }
}
"#,
    );
    let at = |id: &str, x: f32, y: f32| {
        let f = frame(&r, id);
        pixel(&r, f.x + x, f.y + y)
    };
    assert_eq!(
        [at("minus", 3.0, 3.0), at("minus", 50.0, 50.0)],
        [BLACK, WHITE]
    );
    assert_eq!(
        [at("and", 30.0, 50.0), at("and", 70.0, 50.0)],
        [WHITE, BLACK]
    );
    assert_eq!([at("or", 3.0, 3.0), at("or", 50.0, 50.0)], [WHITE, BLACK]);
}

#[test]
fn a_shape_is_filled_then_stroked() {
    let r = render(
        r#"
#Preview {
    Circle().fill(.black).stroke(.white, lineWidth: 10).frame(width: 100, height: 100)
        .background(.black).accessibilityIdentifier("c")
}
"#,
    );
    let f = frame(&r, "c");
    let along = |x: f32| pixel(&r, f.x + x, f.y + 50.0);
    assert_eq!([along(2.0), along(20.0)], [WHITE, BLACK]);
}

#[test]
fn mesh_gradients_blend_their_colors() {
    let r = render(
        r#"
#Preview {
    MeshGradient(width: 2, height: 2, points: [[0, 0], [1, 0], [0, 1], [1, 1]],
                 colors: [.white, .black, .white, .black])
        .frame(width: 200, height: 100).accessibilityIdentifier("m")
}
"#,
    );
    let f = frame(&r, "m");
    let level = |x: f32| pixel(&r, f.x + x, f.y + 50.0)[0];
    assert!(
        level(4.0) > 235 && level(196.0) < 20,
        "{} {}",
        level(4.0),
        level(196.0)
    );
    assert!(level(50.0) > level(100.0) && level(100.0) > level(150.0));
}

#[test]
fn qr_codes_are_drawn() {
    let r = render(
        r#"
import CoreImage.CIFilterBuiltins
func code(_ text: String) -> UIImage {
    let filter = CIFilter.qrCodeGenerator()
    filter.message = Data(text.utf8)
    guard let output = filter.outputImage,
          let image = CIContext().createCGImage(output, from: output.extent) else { return UIImage() }
    return UIImage(cgImage: image)
}
#Preview {
    Image(uiImage: code("hi")).interpolation(.none).resizable()
        .frame(width: 230, height: 230).accessibilityIdentifier("q")
}
"#,
    );
    // 21 modules and a margin of one: the corner of the first finder pattern.
    let f = frame(&r, "q");
    let module = |x: f32, y: f32| pixel(&r, f.x + 10.0 * x + 5.0, f.y + 10.0 * y + 5.0);
    let row: Vec<bool> = (0..9_u8).map(|x| module(x.into(), 4.0) == BLACK).collect();
    assert_eq!(
        row,
        [false, true, false, true, true, true, false, true, false]
    );
}

#[test]
fn value_fields_show_the_formatted_value() {
    let r = render(
        r#"
struct Fields: View {
    @State private var rate = 1800.5
    @State private var count: Int?
    var body: some View {
        VStack {
            TextField("Rate", value: $rate, format: .currency(code: "USD"))
            TextField("Count", value: $count, format: .number)
            Text(Date.now.addingTimeInterval(5700), style: .relative)
            Text(Date.now.addingTimeInterval(95), style: .timer)
        }
    }
}
#Preview { Fields() }
"#,
    );
    let dump = r.layout_dump();
    for text in ["$1,800.50", "Count", "1 hr, 35 min", "1:35"] {
        assert!(dump.contains(text), "{text}:\n{dump}");
    }
}

#[test]
fn styles_written_as_types() {
    let r = render(
        r#"
#Preview {
    List {
        Toggle("On", isOn: .constant(true)).toggleStyle(SwitchToggleStyle(tint: .red))
        ProgressView(value: 1).progressViewStyle(LinearProgressViewStyle(tint: .black))
            .accessibilityIdentifier("bar")
        Button("Plain") {}.buttonStyle(PlainButtonStyle())
        Button(role: .cancel) {}
    }
    .listStyle(InsetGroupedListStyle())
}
"#,
    );
    let f = frame(&r, "bar");
    assert_eq!(pixel(&r, f.x + f.width / 2.0, f.y + f.height / 2.0), BLACK);
    assert!(r.layout_dump().contains("Cancel"), "{}", r.layout_dump());
}

#[test]
fn wrapped_uikit_views_are_named_placeholders() {
    let (r, warnings) = render_with_warnings(
        r#"
struct Web: UIViewRepresentable {
    func makeUIView(context: Context) -> UIView { UIView() }
    func updateUIView(_ view: UIView, context: Context) {}
}
#Preview { VStack { Web().frame(height: 40); Text("below") } }
"#,
        0,
    );
    assert_eq!(warnings.len(), 1, "{warnings:#?}");
    assert!(warnings[0].starts_with("`Web` wraps a UIKit view"));
    assert!(r.layout_dump().contains("below"));
}

#[test]
fn symbols_named_by_a_package() {
    let r = render(
        r#"
import SFSafeSymbols
#Preview { VStack { Label("Home", systemSymbol: .houseFill); Image(systemSymbol: ._1Circle) } }
"#,
    );
    let dump = r.layout_dump();
    assert!(
        dump.contains("house.fill") && dump.contains("1.circle"),
        "{dump}"
    );
}

#[test]
fn a_provider_has_one_screen_per_view() {
    let source = r#"import SwiftUI
extension View {
    func named() -> some View { ForEach(["A", "B"], id: \.self) { self.previewDisplayName($0) } }
}
struct Row: View { let n: Int; var body: some View { Group { Text("row \(n)"); Text("end") } } }
struct Row_Previews: PreviewProvider {
    static var previews: some View {
        Row(n: 1)
        Group { ForEach(2..<4) { Row(n: $0) } }.padding()
        Row(n: 9).named()
    }
}
#Preview("Stack") { Text("one"); Text("two") }
"#;
    let (labels, texts) = swiftpeek_interp::on_large_stack(move || {
        let mut index = ProjectIndex::new("in-memory");
        index.set_file("V.swift", source);
        let list = screens(&index, "V.swift", &Assets::empty());
        let labels: Vec<String> = list.into_iter().map(|s| s.label).collect();
        let texts: Vec<bool> = ["row 1", "row 2", "row 3", "row 9", "row 9", "two"]
            .iter()
            .enumerate()
            .map(|(n, text)| {
                let options = RenderOptions::default();
                let mut s = Session::open(&index, "V.swift", n, options, Assets::empty()).unwrap();
                s.render().layout_dump().contains(text)
            })
            .collect();
        assert!(
            Session::open(
                &index,
                "V.swift",
                6,
                RenderOptions::default(),
                Assets::empty()
            )
            .is_none()
        );
        (labels, texts)
    })
    .unwrap();
    assert_eq!(labels, ["Row 1", "Row 2 1", "Row 2 2", "A", "B", "Stack"]);
    assert_eq!(texts, [true; 6]);
}

#[test]
fn sections_keep_their_modifiers_and_wrappers() {
    let r = render(
        r#"
struct Extra: View { var body: some View { Section("Extra") { Text("E1"); Text("E2") } } }
#Preview {
    Form {
        Section { Text("One"); Text("Two") } header: { HStack { Text("Head"); Button("Edit") {} } }
            footer: { Text("Foot") }.disabled(false)
        Section("Dark") { Text("D1") }.listRowBackground(Color.black)
        Extra()
    }
}
"#,
    );
    insta::assert_snapshot!(r.layout_dump());
    let row = frame(&r, "D1");
    assert_eq!(pixel(&r, row.x + 200.0, row.y + 4.0), BLACK);
}

#[test]
fn bars_take_colors_items_and_labels() {
    let r = render(
        r#"
#Preview {
    NavigationView {
        Text("Body")
            .navigationTitle("Title")
            .navigationBarItems(leading: Button("Edit") {}, trailing: HStack { Button("A") {}; Button("B") {} })
            .toolbarBackground(Color.black, for: .navigationBar)
            .toolbarBackground(.visible, for: .navigationBar)
            .toolbar {
                ToolbarItemGroup(placement: .bottomBar) {
                    Button { } label: { Label("Share", systemImage: "square.and.arrow.up") }
                    Spacer()
                    Text("3 items")
                }
            }
    }
}
"#,
    );
    insta::assert_snapshot!(r.layout_dump());
    assert_eq!(pixel(&r, 201.0, 64.0), BLACK);
}

#[test]
fn widgets_are_drawn_in_their_family_size() {
    let source = r#"
import WidgetKit
struct Entry: TimelineEntry { let date: Date; let n: Int }
struct Provider: TimelineProvider {
    func placeholder(in context: Context) -> Entry { Entry(date: .now, n: 7) }
    func getSnapshot(in context: Context, completion: @escaping (Entry) -> Void) { completion(Entry(date: .now, n: 7)) }
    func getTimeline(in context: Context, completion: @escaping (Timeline<Entry>) -> Void) {
        completion(Timeline(entries: [Entry(date: .now, n: 5)], policy: .atEnd))
    }
}
struct Content: View {
    @Environment(\.widgetFamily) var family
    var entry: Entry
    var body: some View {
        VStack {
            Text(family == .systemSmall ? "small \(entry.n)" : "other \(entry.n)")
            Spacer()
        }
        .containerBackground(for: .widget) { Color.black }
    }
}
struct W: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "W", provider: Provider()) { Content(entry: $0) }
    }
}
#Preview("Small", as: .systemSmall) { W() } timeline: { Entry(date: .now, n: 1); Entry(date: .now, n: 2) }
#Preview("Medium", as: .systemMedium) { W() } timelineProvider: { Provider() }
"#;
    for (n, text) in [(0, "small 1"), (1, "other 7")] {
        let (r, warnings) = render_with_warnings(source, n);
        assert!(warnings.is_empty(), "{warnings:#?}");
        assert!(r.layout_dump().contains(text), "{}", r.layout_dump());
        // The container background fills the widget, in the middle of the screen.
        assert_eq!(pixel(&r, 201.0, 437.0), BLACK);
        assert_ne!(pixel(&r, 201.0, 700.0), BLACK);
    }
}

#[test]
fn missing_symbol_variants_are_composed() {
    let r = render(
        r#"
#Preview { Image(systemName: "hammer.circle.fill").resizable().foregroundStyle(.black)
    .frame(width: 100, height: 100).accessibilityIdentifier("s") }
"#,
    );
    let f = frame(&r, "s");
    assert_eq!(pixel(&r, f.x + 50.0, f.y + 12.0), BLACK);
    assert_eq!(pixel(&r, f.x + 3.0, f.y + 3.0), WHITE);
}

#[test]
fn a_line_beside_a_text_is_as_high_as_its_row() {
    let r = render(
        r#"
#Preview {
    ScrollView {
        HStack {
            Rectangle().frame(width: 6).accessibilityIdentifier("line")
            Color.gray.frame(width: 40, height: 50)
        }
        HStack {
            Rectangle().frame(width: 6).accessibilityIdentifier("low")
            Color.gray.frame(width: 40, height: 20)
        }
        .frame(minHeight: 60)
    }
}
"#,
    );
    assert_eq!(frame(&r, "line").height, 50.0);
    assert_eq!(frame(&r, "low").height, 60.0);
}

#[test]
fn bars_follow_the_axis_they_stand_on() {
    let r = render(
        r#"
import Charts
#Preview {
    VStack(spacing: 0) {
        Chart(1..<4) { i in
            BarMark(x: .value("X", i), y: .value("Y", 10))
        }
        .chartXScale(domain: 0...4).chartYScale(domain: 0...10)
        .chartXAxis(.hidden).chartYAxis(.hidden)
        .frame(width: 200, height: 100).accessibilityIdentifier("numbers")
        Chart(1..<4) { i in
            BarMark(x: .value("X", i), y: .value("Y", 10), width: .ratio(0.7))
        }
        .chartXScale(domain: 0...4).chartYScale(domain: 0...10)
        .chartXAxis(.hidden).chartYAxis(.hidden)
        .frame(width: 200, height: 100).accessibilityIdentifier("ratio")
        Chart(["A", "B"], id: \.self) { s in
            BarMark(x: .value("X", s), y: .value("Y", 10))
        }
        .chartYScale(domain: 0...10)
        .chartXAxis(.hidden).chartYAxis(.hidden)
        .frame(width: 200, height: 100).accessibilityIdentifier("names")
    }
}
"#,
    );
    let blue = |id: &str, x: f32, y: f32| {
        let f = frame(&r, id);
        pixel(&r, f.x + x, f.y + y) != WHITE
    };
    // 8 points at a number, nothing for a part of the band it does not have.
    let row = |id: &str, xs: [f32; 4]| xs.map(|x| blue(id, x, 50.0));
    assert_eq!(
        row("numbers", [45.0, 47.0, 53.0, 55.0]),
        [false, true, true, false]
    );
    assert_eq!(row("ratio", [47.0, 50.0, 100.0, 150.0]), [false; 4]);
    // 0.7 of a band of 100.
    assert_eq!(
        row("names", [14.0, 16.0, 84.0, 86.0]),
        [false, true, true, false]
    );
    // Rounded at the value, square at the base.
    assert!(!blue("names", 15.2, 0.2) && blue("names", 15.5, 99.5));
}

#[test]
fn buttons_and_their_fills() {
    let r = render(
        r#"
#Preview {
    VStack {
        Button { } label: { Color.clear.frame(width: 60, height: 20) }
            .buttonStyle(.bordered).accessibilityIdentifier("gray")
        Button { } label: { Color.clear.frame(width: 60, height: 20) }
            .buttonStyle(.bordered).tint(.red).accessibilityIdentifier("red")
    }
}
"#,
    );
    let fill = |id: &str| {
        let f = frame(&r, id);
        pixel(&r, f.x + 5.0, f.y + f.height / 2.0)
    };
    let [red, green, blue] = fill("gray");
    assert!(red.abs_diff(green) < 6 && green.abs_diff(blue) < 6 && red < 245);
    let [red, green, _] = fill("red");
    assert!(red > 245 && green < 235);
}

#[test]
fn every_line_is_struck_in_its_color() {
    let r = render(
        r#"
#Preview {
    Text("HHHH\nHHHH").font(.system(size: 40)).foregroundStyle(.white)
        .strikethrough(true, color: .black).accessibilityIdentifier("t")
}
"#,
    );
    let f = frame(&r, "t");
    let struck = |from: f32| {
        (0..40u8).any(|dy| pixel(&r, f.x + f.width / 2.0, f.y + from + f32::from(dy)) == BLACK)
    };
    assert!(struck(0.0) && struck(f.height / 2.0));
}

#[test]
fn a_prominent_header_is_a_title() {
    let r = render(
        r#"
#Preview {
    List {
        Section { Text("Row") } header: { Text("Today").accessibilityIdentifier("today") }
            .headerProminence(.increased)
        Section { Text("Row") } header: { Text("Later").accessibilityIdentifier("later") }
    }
}
"#,
    );
    assert!(r.layout_dump().contains("\"Today\"") && r.layout_dump().contains("\"LATER\""));
    assert!(frame(&r, "today").height > frame(&r, "later").height + 5.0);
}

#[test]
fn a_map_goes_on_under_the_bars_and_the_insets() {
    let source = r#"
import MapKit
#Preview {
    Map().accessibilityIdentifier("map")
        .safeAreaInset(edge: .top) {
            Color.black.frame(height: 50).accessibilityIdentifier("top")
        }
        .safeAreaInset(edge: .bottom) {
            Color.black.frame(height: 80).accessibilityIdentifier("bottom")
        }
}
"#;
    let (r, _) = render_with_warnings(source, 0);
    assert_eq!(frame(&r, "map"), Rect::new(0.0, 0.0, 402.0, 874.0));
    // The insets keep their place and are drawn over it.
    let (top, bottom) = (frame(&r, "top"), frame(&r, "bottom"));
    assert_eq!((top.y, bottom.max_y()), (62.0, 840.0));
    for f in [top, bottom] {
        assert_eq!(pixel(&r, 20.0, f.y + f.height / 2.0), BLACK);
    }
}

#[test]
fn a_view_that_respects_the_safe_area_stays_between_the_insets() {
    let r = render(
        r#"
#Preview {
    Color.red.frame(maxHeight: .infinity).overlay {
        GeometryReader { _ in Color.blue }.accessibilityIdentifier("inside")
    }
    .safeAreaInset(edge: .bottom) { Color.black.frame(height: 80).accessibilityIdentifier("bar") }
}
"#,
    );
    assert_eq!(frame(&r, "inside").max_y(), frame(&r, "bar").y);
}

#[test]
fn the_status_bar_contrasts_with_what_is_under_it() {
    // The battery, right of the island.
    let battery = |color: &str, scheme: &str| {
        let r = render(&format!(
            "#Preview {{ Color.{color}.ignoresSafeArea().preferredColorScheme(.{scheme}) }}"
        ));
        let l = (r.list.items.iter()).any(|i| {
            matches!(
                i,
                swiftpeek_render::Item::PushEffect(swiftpeek_render::Effect::Contrast { .. })
            )
        });
        assert!(l);
        (340..380u16)
            .map(|x| pixel(&r, f32::from(x), 32.0))
            .any(|p| {
                p == if color == "white" || color == "yellow" {
                    BLACK
                } else {
                    WHITE
                }
            })
    };
    // The home indicator stays a quiet gray over something dark.
    let r = render("#Preview { Color.black.ignoresSafeArea() }");
    assert_eq!(pixel(&r, 201.0, 863.5), [77, 77, 77]);
    for scheme in ["light", "dark"] {
        for color in ["white", "yellow", "black", "teal", "indigo"] {
            assert!(battery(color, scheme), "{color} {scheme}");
        }
    }
}

#[test]
fn scrolled_content_shows_behind_a_bottom_inset() {
    let r = render(
        r#"
#Preview {
    ScrollView { Color.red.frame(height: 2000) }
        .safeAreaInset(edge: .bottom) { Color.clear.frame(height: 80).accessibilityIdentifier("bar") }
}
"#,
    );
    let bar = frame(&r, "bar");
    let [red, green, _] = pixel(&r, 200.0, bar.y + 40.0);
    assert!(red > 200 && green < 120);
}

#[test]
fn a_first_section_without_a_header() {
    let top = |wrap: (&str, &str)| {
        let r = render(&format!(
            "#Preview {{ {} List {{ Text(\"Row\").listRowInsets(EdgeInsets()).accessibilityIdentifier(\"row\") }} {} }}",
            wrap.0, wrap.1
        ));
        frame(&r, "row").y - r.safe_area.y
    };
    // Bars start 5.67 points over the safe area; under a large title the section touches it.
    let alone = top(("", ""));
    let titled = top(("NavigationStack {", ".navigationTitle(\"T\") }"));
    let inline = top((
        "NavigationStack {",
        ".navigationTitle(\"T\").navigationBarTitleDisplayMode(.inline) }",
    ));
    assert!(
        (inline - alone - (44.0 - 5.67)).abs() < 0.5,
        "{alone} {inline}"
    );
    assert!(
        (titled - alone - (96.0 - 5.67 - 35.33)).abs() < 0.5,
        "{alone} {titled}"
    );
}

#[test]
fn separators_start_under_the_title_of_the_row() {
    let r = render(
        r#"
#Preview {
    List {
        Label("One", systemImage: "star")
        HStack { Image(systemName: "star"); Text("Two").accessibilityIdentifier("two") }
        Text("Three")
    }
}
"#,
    );
    let two = frame(&r, "two");
    // The line under the second row: gray from the text on, white before it.
    let gray = |x: f32| {
        (0..60u8).any(|dy| {
            let p = pixel(&r, x, two.max_y() + f32::from(dy) / 3.0);
            p[0] < 235 && p[0] > 150
        })
    };
    assert!(gray(two.x + 1.0) && !gray(two.x - 4.0));
}

#[test]
fn disabled_buttons_are_gray_whatever_their_style() {
    let r = render(
        r#"
#Preview {
    VStack {
        Button { } label: { Color.clear.frame(width: 60, height: 20) }
            .buttonStyle(.borderedProminent).accessibilityIdentifier("prominent")
        Button { } label: { Color.clear.frame(width: 60, height: 20) }
            .buttonStyle(.bordered).tint(.red).accessibilityIdentifier("tinted")
    }
    .disabled(true)
}
"#,
    );
    for id in ["prominent", "tinted"] {
        let f = frame(&r, id);
        let [red, green, blue] = pixel(&r, f.x + 5.0, f.y + f.height / 2.0);
        assert!(
            red.abs_diff(green) < 6 && green.abs_diff(blue) < 6 && red < 245,
            "{id}"
        );
    }
}

#[test]
fn a_button_toggle_is_filled_when_on() {
    let r = render(
        r#"
#Preview {
    VStack {
        Toggle("On", isOn: .constant(true)).toggleStyle(.button).accessibilityIdentifier("on")
        Toggle("Off", isOn: .constant(false)).toggleStyle(.button).accessibilityIdentifier("off")
    }
}
"#,
    );
    let at = |id: &str| {
        let f = frame(&r, id);
        pixel(&r, f.x + 4.0, f.y + f.height / 2.0)
    };
    assert_ne!(at("on"), WHITE);
    assert_eq!(at("off"), WHITE);
}

#[test]
fn a_text_shrinks_before_it_is_truncated() {
    let r = render(
        r#"
#Preview {
    VStack {
        Text("1,250,000").accessibilityIdentifier("ideal")
        Text("1,250,000").lineLimit(1).minimumScaleFactor(0.5)
            .accessibilityIdentifier("roomy")
        Text("1,250,000").lineLimit(1).minimumScaleFactor(0.5)
            .accessibilityIdentifier("shrunk").frame(width: 50)
        Text("1,250,000").lineLimit(1).minimumScaleFactor(0.9)
            .accessibilityIdentifier("least").frame(width: 50)
    }
}
"#,
    );
    let height = |id: &str| frame(&r, id).height;
    assert!((height("roomy") - height("ideal")).abs() < 0.01);
    // As large as the room lets it.
    let shrunk = frame(&r, "shrunk");
    assert!(shrunk.width > 48.0 && shrunk.width <= 50.34, "{shrunk:?}");
    let by = height("shrunk") / height("ideal");
    let room = 50.0 / frame(&r, "ideal").width;
    assert!((by - room).abs() < 0.05, "{by} {room}");
    // Too long even at its smallest: truncated at that size.
    assert!((height("least") / height("ideal") - 0.9).abs() < 0.03);
}

#[test]
fn private_statics_of_another_file_are_not_seen() {
    let height = |other: &str| {
        let other = format!("import SwiftUI\n{other}");
        swiftpeek_interp::on_large_stack(move || {
            let mut index = ProjectIndex::new("in-memory");
            index.set_file("Fonts.swift", &other);
            index.set_file(
                "V.swift",
                r#"import SwiftUI
extension Color { private static let ink = Color.red }
extension Color { static var mine: Color { ink } }
#Preview { Text("a").font(.footnote).background(Color.mine).accessibilityIdentifier("a") }
"#,
            );
            let options = RenderOptions::default();
            let mut s = Session::open(&index, "V.swift", 0, options, Assets::empty()).unwrap();
            let r = s.render();
            let f = frame(&r, "a");
            assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
            (f.height, pixel(&r, f.x + 0.5, f.y + 0.5))
        })
        .unwrap()
    };
    let plain = height("");
    assert!(plain.1[0] > 200 && plain.1[1] < 100, "{plain:?}");
    for other in [
        "extension Font { private static let footnote = 40.0 }",
        "private extension Font { static var footnote: Double { 40 } }",
        "extension Color { private static let ink = Color.blue\n static var b: Color { ink } }",
    ] {
        assert_eq!(height(other), plain, "{other}");
    }
}
