//! Text layout tests with the bundled Inter.

#![allow(clippy::unwrap_used, clippy::float_cmp)]

use super::*;

fn body() -> FontSpec {
    style_spec(TextStyle::Body)
}

#[test]
fn the_bundled_font_is_found_and_shapes_text() {
    let mut ts = TextSystem::new();
    let l = ts.layout("Hello, world", &body(), TextOptions::default());
    assert_eq!(l.lines, 1);
    let glyphs: usize = l.runs.iter().map(|r| r.glyphs.len()).sum();
    assert_eq!(glyphs, 12);
    assert!(l.width > 80.0 && l.width < 110.0, "{}", l.width);
    assert!(
        (l.height - 17.0 * SF_LINE_HEIGHT).abs() < 1e-4,
        "{}",
        l.height
    );
    assert!(
        (l.first_baseline - 17.0 * SF_ASCENT).abs() < 1e-4,
        "{}",
        l.first_baseline
    );
    assert!(
        l.runs
            .iter()
            .all(|r| r.size == 17.0 && !r.coords.is_empty())
    );
}

/// The width of `text` on one line.
fn lines_width(text: &str) -> f32 {
    TextSystem::new()
        .layout(text, &body(), TextOptions::default())
        .width
}

#[test]
fn a_paragraph_does_not_end_with_a_lone_word() {
    let mut ts = TextSystem::new();
    let mut lines = |text: &str, width: f32| {
        let options = TextOptions {
            max_width: Some(width),
            ..TextOptions::default()
        };
        let l = ts.layout(text, &body(), options);
        // The glyphs of each line.
        let mut lines: Vec<(f32, usize)> = Vec::new();
        for g in l.runs.iter().flat_map(|r| &r.glyphs) {
            match lines.iter_mut().find(|(y, _)| *y == g.y) {
                Some((_, n)) => *n += 1,
                None => lines.push((g.y, 1)),
            }
        }
        lines.iter().map(|(_, n)| *n).collect::<Vec<_>>()
    };
    // "Select sky, subject or background in one | tap" gives its "one" away.
    let text = "Select sky, subject or background in one tap";
    let pushed = lines(text, 320.0);
    assert_eq!(pushed.len(), 2);
    assert!((7..=8).contains(&pushed[1]), "{pushed:?}");
    // Every paragraph on its own, and nothing to give away in a line of one word.
    let two = lines(&format!("{text}\n{text}"), 320.0);
    assert_eq!(two.len(), 4);
    assert!((7..=8).contains(&two[1]) && two[1] == two[3], "{two:?}");
    assert_eq!(lines("Extraordinary circumstances", 130.0).len(), 2);
    // A long last word stays alone, and so does one whose line would dwarf the one above it.
    let mut breaks = |above: &str, last: &str| {
        let width = lines_width(above) + 1.0;
        lines(&format!("{above} {last}"), width)
    };
    let glyphs = |t: &str| t.chars().filter(|c| *c != ' ').count();
    for (above, last, pushed) in [
        ("Some words go beautiful", "Fieldmark", true),
        ("Some words go beautiful", "adjustments", false),
        ("Some words go to", "adjustments", false),
        ("Go to", "x", true),
        ("Go DNG", "x", false),
        ("Welcome narrow", "column.", true),
        ("Welcome beautiful", "column.", false),
        ("Welcome beautiful", "tap", true),
    ] {
        let got = breaks(above, last);
        assert_eq!(got.len(), 2, "{above} {last}");
        let alone = got[1] <= glyphs(last) + 1;
        assert_eq!(alone, !pushed, "{above} {last}: {got:?}");
    }
}

#[test]
fn wrapping_and_line_limit() {
    let mut ts = TextSystem::new();
    let text = "SwiftPeek renders SwiftUI screens on Windows without a Mac, deterministically.";
    let one = ts.layout(text, &body(), TextOptions::default());
    let wrapped = ts.layout(
        text,
        &body(),
        TextOptions {
            max_width: Some(150.0),
            ..TextOptions::default()
        },
    );
    assert!(wrapped.lines >= 3, "{}", wrapped.lines);
    assert!(wrapped.width <= 150.0);
    let expected = 22.0 * (wrapped.lines - 1) as f32 + 17.0 * SF_LINE_HEIGHT;
    assert!(
        (wrapped.height - expected).abs() < 1e-3,
        "{}",
        wrapped.height
    );
    assert_eq!(
        wrapped.last_baseline - wrapped.first_baseline,
        22.0 * (wrapped.lines - 1) as f32
    );
    assert!(one.width > 150.0);
    let limited = ts.layout(
        text,
        &body(),
        TextOptions {
            max_width: Some(150.0),
            line_limit: Some(2),
            ..TextOptions::default()
        },
    );
    assert_eq!(limited.lines, 2);
    assert!(limited.truncated);
}

#[test]
fn weight_and_size_change_the_width() {
    let mut ts = TextSystem::new();
    let regular = ts.layout("Settings", &body(), TextOptions::default()).width;
    let bold = ts
        .layout(
            "Settings",
            &FontSpec {
                weight: 700.0,
                ..body()
            },
            TextOptions::default(),
        )
        .width;
    let large = ts
        .layout(
            "Settings",
            &style_spec(TextStyle::LargeTitle),
            TextOptions::default(),
        )
        .width;
    assert!(bold > regular, "{bold} > {regular}");
    assert!(large > bold * 1.5);
}

#[test]
fn layout_is_deterministic() {
    let text = "Orders (6) — “Leave at door” 1Z999A…";
    let a = TextSystem::new().layout(text, &body(), TextOptions::default());
    let b = TextSystem::new().layout(text, &body(), TextOptions::default());
    let flat = |l: &TextLayout| {
        l.runs
            .iter()
            .flat_map(|r| {
                r.glyphs
                    .iter()
                    .map(|g| (g.id, g.x.to_bits(), g.y.to_bits()))
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(flat(&a), flat(&b));
    assert_eq!(a.width.to_bits(), b.width.to_bits());
}

#[test]
fn hostile_inputs_are_total() {
    let mut ts = TextSystem::new();
    let spec = FontSpec {
        size: f32::NAN,
        weight: f32::INFINITY,
        tracking: f32::NAN,
        line_height: Some(-3.0),
        ..body()
    };
    let l = ts.layout("", &spec, TextOptions::default());
    assert!(l.width.is_finite() && l.height.is_finite());
    let l = ts.layout(
        "x\u{0}\u{202e}\n\n\t😀",
        &spec,
        TextOptions {
            max_width: Some(f32::NAN),
            line_limit: Some(0),
            align: TextAlign::Center,
        },
    );
    assert!(l.width.is_finite() && l.height.is_finite());
    let long = "word ".repeat(20_000);
    let l = ts.layout(
        &long,
        &body(),
        TextOptions {
            max_width: Some(100.0),
            line_limit: Some(1),
            ..TextOptions::default()
        },
    );
    assert_eq!(l.lines, 1);
}

#[test]
fn italic_is_synthesized_and_digits_can_be_tabular() {
    let mut ts = TextSystem::new();
    let italic = ts.layout(
        "Leave",
        &FontSpec {
            italic: true,
            ..body()
        },
        TextOptions::default(),
    );
    assert!(italic.runs.iter().all(|r| r.skew.is_some()));
    let spec = FontSpec {
        monospaced_digits: true,
        ..body()
    };
    let ones = ts.layout("111", &spec, TextOptions::default()).width;
    let eights = ts.layout("888", &spec, TextOptions::default()).width;
    assert!((ones - eights).abs() < 0.01, "{ones} vs {eights}");
}

#[test]
fn inter_tracking_follows_the_recorded_widths() {
    // Rows measured on L39_TextWidths (Stage 13d).
    assert_eq!(inter_tracking(17.0, 400.0), 0.0);
    assert_eq!(inter_tracking(28.0, 400.0), -0.83);
    assert_eq!(inter_tracking(17.0, 600.0), 0.27);
    assert_eq!(inter_tracking(17.0, 700.0), 0.4);
    // Interpolated between sizes and weights, clamped outside the rows.
    let t = inter_tracking(31.0, 400.0);
    assert!(t < -0.73 && t > -0.83, "{t}");
    let w = inter_tracking(17.0, 500.0);
    assert!((w - 0.135).abs() < 1e-4, "{w}");
    assert_eq!(inter_tracking(8.0, 900.0), inter_tracking(11.0, 700.0));
    assert!((inter_tracking(112.0, 400.0) - 2.0 * -1.2).abs() < 1e-4);
    assert_eq!(inter_tracking(f32::NAN, 400.0), 0.0);
    assert_eq!(inter_tracking(17.0, f32::INFINITY), 0.0);
    assert_eq!(inter_tracking(-3.0, 400.0), 0.0);
}

#[test]
fn inter_tracking_applies_to_the_default_design_only() {
    let mut ts = TextSystem::new();
    let spec = FontSpec {
        size: 34.0,
        weight: 400.0,
        tracking: 0.0,
        ..FontSpec::default()
    };
    let wide = ts.layout("Hamburg 42", &spec, TextOptions::default()).width;
    let rounded = ts
        .layout(
            "Hamburg 42",
            &FontSpec {
                design: Design::Rounded,
                ..spec
            },
            TextOptions::default(),
        )
        .width;
    // 10 characters, 0.73 pt each narrower than the uncalibrated (rounded) Inter.
    assert!((rounded - wide - 7.3).abs() < 0.5, "{wide} {rounded}");
}

#[test]
fn tracking_table_interpolates() {
    assert_eq!(tracking_for_size(17.0), -0.43);
    assert_eq!(tracking_for_size(2.0), 0.24);
    assert_eq!(tracking_for_size(200.0), 0.23);
    assert_eq!(tracking_for_size(f32::NAN), 0.0);
    let t = tracking_for_size(30.0);
    assert!(t > 0.38 && t < 0.41);
}

/// Rounds up to a 3x pixel, like the runtime's `ceil_px`.
fn px3(v: f32) -> f32 {
    (v * 3.0 - 1e-3).ceil() / 3.0
}

#[test]
fn heights_match_swiftui_text_styles() {
    // iOS 18.6 Simulator, iPhone 16 Pro (Stage 11b): one line of each style.
    let measured = [
        (TextStyle::LargeTitle, 40.67),
        (TextStyle::Title, 33.67),
        (TextStyle::Title2, 26.33),
        (TextStyle::Title3, 24.0),
        (TextStyle::Body, 20.33),
        (TextStyle::Callout, 19.33),
        (TextStyle::Subheadline, 18.0),
        (TextStyle::Footnote, 15.67),
        (TextStyle::Caption, 14.33),
        (TextStyle::Caption2, 13.33),
    ];
    let mut ts = TextSystem::new();
    for (style, h) in measured {
        let l = ts.layout("Hello", &style_spec(style), TextOptions::default());
        assert!((px3(l.height) - h).abs() < 0.01, "{style:?}: {}", l.height);
    }
}

#[test]
fn multi_line_body_has_no_leading_after_the_last_line() {
    // Measured: body 2 lines 42.33, 3 lines 64.33, 5 lines 108.33.
    let mut ts = TextSystem::new();
    for (text, h) in [
        ("a\nb", 42.33),
        ("a\nb\nc", 64.33),
        ("a\nb\nc\nd\ne", 108.33),
    ] {
        let l = ts.layout(text, &body(), TextOptions::default());
        assert!((px3(l.height) - h).abs() < 0.01, "{text:?}: {}", l.height);
    }
}

#[test]
fn system_size_fonts_have_no_leading() {
    // Measured: Font.system(size: 20) → 24, 28 → 33.67.
    let mut ts = TextSystem::new();
    for (size, h) in [(20.0, 24.0), (28.0, 33.67)] {
        let spec = FontSpec {
            size,
            line_height: None,
            line_spacing: 0.0,
            ..body()
        };
        let l = ts.layout("Hello", &spec, TextOptions::default());
        assert!((px3(l.height) - h).abs() < 0.01, "{size}: {}", l.height);
        let two = ts.layout("a\nb", &spec, TextOptions::default());
        assert!((two.height - 2.0 * size * SF_LINE_HEIGHT).abs() < 1e-3);
    }
}

#[test]
fn dynamic_type_sizes_grow_every_style() {
    use crate::{DynamicTypeSize as D, TextStyle, scaled_value, style_spec, style_spec_at};
    for style in TextStyle::ALL {
        // `large` is the default table, unchanged.
        assert_eq!(style_spec_at(style, D::Large), style_spec(style));
        let mut prev = 0.0;
        for size in D::ALL {
            let spec = style_spec_at(style, size);
            assert!(spec.size >= prev, "{style:?} at {size:?}");
            assert!(
                spec.line_height.unwrap() > spec.size,
                "{style:?} at {size:?}"
            );
            assert_eq!(spec.weight, style_spec(style).weight);
            prev = spec.size;
        }
    }
    // HIG rows.
    let body = |s| {
        let f = style_spec_at(TextStyle::Body, s);
        (f.size, f.line_height.unwrap())
    };
    assert_eq!(body(D::XSmall), (14.0, 19.0));
    assert_eq!(body(D::XxxLarge), (23.0, 29.0));
    assert_eq!(body(D::Accessibility5), (53.0, 62.0));
    assert_eq!(
        style_spec_at(TextStyle::LargeTitle, D::Accessibility3).size,
        52.0
    );
    assert_eq!(style_spec_at(TextStyle::Caption2, D::Medium).size, 11.0);
    // Scaled metrics follow the body (or the given style).
    assert_eq!(scaled_value(34.0, D::Large, TextStyle::Body), 34.0);
    assert!((scaled_value(17.0, D::Accessibility1, TextStyle::Body) - 28.0).abs() < 1e-4);
    assert!((scaled_value(10.0, D::XSmall, TextStyle::Title) - 10.0 * 25.0 / 28.0).abs() < 1e-4);
}

#[test]
fn dynamic_type_names_parse() {
    use crate::DynamicTypeSize as D;
    for s in D::ALL {
        assert_eq!(D::from_name(s.as_str()), Some(s));
        assert_eq!(D::from_name(s.uikit_name()), Some(s));
    }
    assert_eq!(D::from_name("AX3"), Some(D::Accessibility3));
    assert_eq!(D::from_name("XXXLARGE"), Some(D::XxxLarge));
    assert_eq!(D::from_name("ax6"), None);
    assert_eq!(D::from_name("huge"), None);
    assert!(D::Accessibility1.is_accessibility() && !D::XxxLarge.is_accessibility());
    assert_eq!(D::default(), D::Large);
}

fn peek_table() -> FontTable {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/projects/BrandApp/Sources/BrandApp/Resources/Fonts");
    let mut table = FontTable::new();
    for name in ["PeekTest-Bold.ttf", "PeekTest-Regular.ttf"] {
        let bytes = std::fs::read(dir.join(name)).unwrap();
        assert_eq!(table.add(name, bytes), 1, "{name}");
    }
    table
}

#[test]
fn project_fonts_are_found_by_postscript_full_and_family_name() {
    let table = peek_table();
    assert_eq!(table.faces().len(), 2);
    let bold = &table.faces()[0];
    assert_eq!(bold.family, "Peek Test");
    assert_eq!(bold.postscript, "PeekTest-Bold");
    assert_eq!(bold.full, "Peek Test Bold");
    assert_eq!(bold.weight, 700.0);
    assert!(!bold.italic);
    assert!((bold.ascent - 0.8).abs() < 1e-6 && (bold.descent - 0.2).abs() < 1e-6);
    assert!((bold.line_height() - 1.1).abs() < 1e-6);
    assert_eq!(table.find("PeekTest-Bold"), Some(FaceId(0)));
    assert_eq!(table.find("Peek Test Regular"), Some(FaceId(1)));
    // A family name selects its upright face closest to regular.
    assert_eq!(table.find("Peek Test"), Some(FaceId(1)));
    // Loosely: case, spaces, hyphens.
    assert_eq!(table.find("peektest-regular"), Some(FaceId(1)));
    assert_eq!(table.find("PeekTest"), Some(FaceId(1)));
    assert_eq!(table.find("Avenir"), None);
    assert_eq!(table.find(""), None);
}

#[test]
fn garbage_is_not_a_font() {
    let mut table = FontTable::new();
    assert_eq!(table.add("x.ttf", b"not a font at all".to_vec()), 0);
    assert_eq!(table.add("empty.ttf", Vec::new()), 0);
    let mut truncated = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../../fixtures/projects/BrandApp/Sources/BrandApp/Resources/Fonts/PeekTest-Regular.ttf",
    ))
    .unwrap();
    truncated.truncate(300);
    let _ = table.add("cut.ttf", truncated);
    assert!(table.files().len() <= 1);
}

#[test]
fn project_fonts_shape_with_their_own_metrics_and_no_calibration() {
    let mut ts = TextSystem::new();
    ts.set_project_fonts(Arc::new(peek_table()));
    let spec = FontSpec {
        size: 20.0,
        weight: 400.0,
        tracking: 0.0,
        line_height: None,
        line_spacing: 0.0,
        face: Some(FaceId(1)),
        ..FontSpec::default()
    };
    let l = ts.layout("AB", &spec, TextOptions::default());
    // A 460 + B 510 units per 1000 em at 20 pt, no Inter tracking.
    assert!((l.width - 19.4).abs() < 0.01, "{}", l.width);
    assert!((l.height - 22.0).abs() < 1e-4, "{}", l.height);
    assert!(
        (l.first_baseline - 16.0).abs() < 1e-4,
        "{}",
        l.first_baseline
    );
    // The bold face of the family is picked by weight (wider glyphs: +40 units each).
    let bold = ts.layout(
        "AB",
        &FontSpec {
            weight: 700.0,
            ..spec
        },
        TextOptions::default(),
    );
    assert!((bold.width - 21.0).abs() < 0.01, "{}", bold.width);
    // Characters the face lacks fall back to the bundled faces.
    let mixed = ts.layout("A\u{e9}", &spec, TextOptions::default());
    assert_eq!(mixed.runs.len(), 2);
    // Two lines are a line height apart.
    let two = ts.layout(
        "AB AB",
        &spec,
        TextOptions {
            max_width: Some(25.0),
            ..TextOptions::default()
        },
    );
    assert_eq!(two.lines, 2);
    assert!((two.height - 44.0).abs() < 1e-4, "{}", two.height);
    // An unknown face id is the bundled font.
    let unknown = ts.layout(
        "AB",
        &FontSpec {
            face: Some(FaceId(9)),
            ..spec
        },
        TextOptions::default(),
    );
    let inter = ts.layout(
        "AB",
        &FontSpec { face: None, ..spec },
        TextOptions::default(),
    );
    assert_eq!(unknown.width, inter.width);
}

#[test]
fn arabic_script_is_detected_by_its_blocks() {
    for s in ["العنوان", "Title ٣", "a\u{0750}", "\u{FEFC}"] {
        assert!(has_arabic_script(s), "{s}");
    }
    for s in ["", "Title 3", "כותרת", "日本語", "é…", "\u{FEFF}"] {
        assert!(!has_arabic_script(s), "{s}");
    }
}

/// A word wider than its text goes on on the next line, or is cut short on a single one, like
/// in the iOS 18.6 Simulator ("$3,040.0|0" and "$1,80…" in a narrow row).
#[test]
fn a_word_wider_than_its_text_breaks() {
    let mut ts = TextSystem::new();
    let at = |ts: &mut TextSystem, line_limit| {
        ts.layout(
            "$1,800.00",
            &body(),
            TextOptions {
                max_width: Some(60.0),
                line_limit,
                ..TextOptions::default()
            },
        )
    };
    let two = at(&mut ts, None);
    assert_eq!(two.lines, 2);
    assert!(two.width <= 60.0 && !two.truncated);
    let one = at(&mut ts, Some(1));
    assert_eq!(one.lines, 1);
    assert!(one.width <= 60.0 && one.truncated);
}

/// The fonts of `fixtures/fonts` in the place of the ones of Windows, and what was asked for.
#[derive(Default)]
struct TestFonts(std::sync::Mutex<Vec<(FallbackFont, bool)>>);

impl FallbackFonts for TestFonts {
    fn font(&self, font: FallbackFont, bold: bool) -> Option<FallbackFile> {
        self.0.lock().unwrap().push((font, bold));
        let name = match (font, bold) {
            (FallbackFont::Emoji, _) => "TestEmoji",
            (FallbackFont::Japanese, false) => "TestJapanese",
            (FallbackFont::Japanese, true) => "TestJapanese-Bold",
            (FallbackFont::SimplifiedChinese, false) => "TestSimplified",
            (FallbackFont::TraditionalChinese, false) => "TestTraditional",
            (FallbackFont::Korean, false) => "TestKorean",
            _ => return None,
        };
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/fonts");
        let bytes = std::fs::read(format!("{folder}/{name}.ttf")).unwrap();
        Some(FallbackFile::new(Arc::new(bytes), 0))
    }
}

fn with_fonts() -> (Arc<TestFonts>, TextSystem) {
    let fonts = Arc::new(TestFonts::default());
    (Arc::clone(&fonts), TextSystem::with_fallback(fonts))
}

fn asked(fonts: &TestFonts) -> Vec<(FallbackFont, bool)> {
    fonts.0.lock().unwrap().clone()
}

/// The fonts a text is drawn with, in order (`Inter` for the bundled ones).
fn families(l: &TextLayout) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for run in &l.runs {
        let font = read_fonts::FontRef::from_index(run.font.data.as_ref(), run.font.index).unwrap();
        let name = read_fonts::TableProvider::name(&font).unwrap();
        let family = name
            .name_record()
            .iter()
            .find(|r| r.name_id() == read_fonts::types::NameId::FAMILY_NAME)
            .unwrap()
            .string(name.string_data())
            .unwrap()
            .to_string();
        let family = family.replace("SwiftPeek Test ", "");
        let family = family.replace(" Variable", "");
        if out.last() != Some(&family) {
            out.push(family);
        }
    }
    out
}

/// The lines of `text` at `width` points of 10 points: how many characters of one em each has.
fn ems(ts: &mut TextSystem, text: &str, width: f32) -> Vec<usize> {
    let spec = FontSpec {
        size: 10.0,
        tracking: tracking_for_size(10.0),
        ..body()
    };
    let options = TextOptions {
        max_width: Some(width * 10.0 + 0.1),
        ..TextOptions::default()
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    ts.layout(text, &spec, options)
        .extents
        .iter()
        .map(|(_, w)| (w / 10.0).round() as usize)
        .collect()
}

#[test]
fn a_text_the_bundled_fonts_have_opens_no_other_font() {
    let (fonts, mut ts) = with_fonts();
    let text = "Café — “ça va”, Ωμέγα, привет, שלום, مرحبا → ❤ ✓ © \u{200B}\u{FEFF}";
    let l = ts.layout(text, &body(), TextOptions::default());
    assert_eq!(asked(&fonts), []);
    assert!(l.missing.is_empty(), "{:?}", l.missing);
    let plain = TextSystem::new().layout(text, &body(), TextOptions::default());
    assert_eq!((l.width, l.height), (plain.width, plain.height));
    assert_eq!(l.runs.len(), plain.runs.len());
    for (a, b) in l.runs.iter().zip(&plain.runs) {
        assert_eq!(a.glyphs, b.glyphs);
        assert!(!a.color);
    }
}

#[test]
fn an_emoji_sequence_is_one_glyph_in_color() {
    let (fonts, mut ts) = with_fonts();
    for text in ["😀", "❤️", "👍🏿", "👨‍👩", "1️⃣", "1⃣", "🇫🇷", "⬜", "✅"]
    {
        let l = ts.layout(text, &body(), TextOptions::default());
        assert_eq!(families(&l), ["Emoji"], "{text}");
        assert_eq!(l.runs[0].glyphs.len(), 1, "{text}");
        assert!(l.runs[0].color, "{text}");
        assert!((l.width - 1.2 * 17.0).abs() < 0.01, "{text} {}", l.width);
        assert_eq!(l.height, 17.0 * SF_LINE_HEIGHT);
        assert!(l.missing.is_empty(), "{text} {:?}", l.missing);
    }
    // Opened once, and nothing else with it.
    assert_eq!(asked(&fonts), [(FallbackFont::Emoji, false)]);
    // Without asking for an emoji, or asking for a text: Inter's own heart, and plain digits.
    for text in ["❤", "❤\u{FE0E}", "1", "#1 *"] {
        let l = ts.layout(text, &body(), TextOptions::default());
        assert_eq!(families(&l), ["Inter"], "{text}");
    }
    // Neither the slant nor the tracking of the text takes an emoji apart.
    let spec = FontSpec {
        italic: true,
        tracking: 4.0,
        ..body()
    };
    let l = ts.layout("a👨‍👩b", &spec, TextOptions::default());
    let skews: Vec<bool> = l.runs.iter().map(|r| r.skew.is_some()).collect();
    assert_eq!(skews, [true, false, true]);
    assert_eq!(l.runs[1].glyphs.len(), 1);
}

#[test]
fn a_flag_the_emoji_font_does_not_have_is_its_letters_on_a_plate() {
    let (_, mut ts) = with_fonts();
    let size = 17.0;
    // Germany, Germany again and Scotland; France is in the font.
    let scotland = "🏴\u{E0067}\u{E0062}\u{E0073}\u{E0063}\u{E0074}\u{E007F}";
    let text = format!("🇩🇪🇩🇪🇫🇷{scotland}");
    let l = ts.layout(&text, &body(), TextOptions::default());
    assert_eq!(l.badges.len(), 3);
    assert!(l.missing.is_empty(), "{:?}", l.missing);
    let letters: usize = l
        .runs
        .iter()
        .filter(|r| !r.color)
        .map(|r| r.glyphs.len())
        .sum();
    assert_eq!(letters, 2 + 2 + 3);
    let advance = (3.0 * FLAG_ADVANCE + 1.2) * size;
    assert!((l.width - advance).abs() < 0.2, "{} {advance}", l.width);
    for b in &l.badges {
        assert!(b.x >= 0.0 && b.x + b.width <= l.width + 0.1, "{b:?}");
        assert!(b.y >= 0.0 && b.y + b.height <= l.height, "{b:?}");
    }
    assert!(l.badges[1].x >= l.badges[0].x + l.badges[0].width);
    // The font has one of its two letters, which is not a flag either.
    let l = ts.layout("🇰🇷", &body(), TextOptions::default());
    assert_eq!((l.badges.len(), l.missing.len()), (1, 0));
    // The same on a machine without any emoji font.
    let alone = TextSystem::new().layout("🇩🇪", &body(), TextOptions::default());
    assert_eq!((alone.badges.len(), alone.missing.len()), (1, 0));
    // Half a flag is not one.
    let half = TextSystem::new().layout("🇩", &body(), TextOptions::default());
    assert_eq!((half.badges.len(), half.missing.len()), (0, 1));
}

#[test]
fn han_characters_follow_the_language() {
    let (_, mut ts) = with_fonts();
    let mut font = |text: &str, language: Language| {
        let spec = FontSpec { language, ..body() };
        families(&ts.layout(text, &spec, TextOptions::default()))
    };
    assert_eq!(font("直", Language::Japanese), ["Japanese"]);
    assert_eq!(font("直", Language::SimplifiedChinese), ["Simplified"]);
    assert_eq!(font("直", Language::TraditionalChinese), ["Traditional"]);
    assert_eq!(font("直", Language::Korean), ["Korean"]);
    // Another language: the text tells.
    assert_eq!(font("直", Language::Other), ["Simplified"]);
    assert_eq!(font("日本のかな。", Language::Other), ["Japanese"]);
    assert_eq!(font("漢한국", Language::Other), ["Korean"]);
    assert_eq!(font("漢ㄅ", Language::Other), ["Traditional"]);
    // A character the font of the language does not have comes from another one.
    assert_eq!(font("漢汉", Language::Japanese), ["Japanese", "Simplified"]);
    // The language of the text system, unless the text has its own.
    ts.set_language(Language::TraditionalChinese);
    let l = ts.layout("直", &body(), TextOptions::default());
    assert_eq!(families(&l), ["Traditional"]);
    for (id, language) in [
        ("ja_JP", Language::Japanese),
        ("zh_CN", Language::SimplifiedChinese),
        ("zh", Language::SimplifiedChinese),
        ("zh-Hant-HK", Language::TraditionalChinese),
        ("zh_TW", Language::TraditionalChinese),
        ("zh-Hans-HK", Language::SimplifiedChinese),
        ("ko", Language::Korean),
        ("en_US", Language::Other),
    ] {
        assert_eq!(Language::of_locale(id), language, "{id}");
    }
}

#[test]
fn east_asian_text_takes_the_weight_and_the_spacing_asked_for() {
    let (fonts, mut ts) = with_fonts();
    let width = |ts: &mut TextSystem, spec: &FontSpec| {
        ts.layout("日本", spec, TextOptions::default()).width
    };
    // One em each: SF's tracking is not for these fonts, the program's is.
    assert!((width(&mut ts, &body()) - 34.0).abs() < 0.01);
    let spaced = FontSpec {
        tracking: body().tracking + 3.0,
        ..body()
    };
    assert!((width(&mut ts, &spaced) - 40.0).abs() < 0.05);
    let bold = FontSpec {
        weight: 700.0,
        ..body()
    };
    ts.layout("かな", &bold, TextOptions::default());
    assert!(asked(&fonts).contains(&(FallbackFont::Japanese, true)));
    // No bold file: the regular one.
    let l = ts.layout("한국", &bold, TextOptions::default());
    assert_eq!(families(&l), ["Korean"]);
}

#[test]
fn lines_break_where_east_asian_text_allows_it() {
    let (_, mut ts) = with_fonts();
    // Between any two characters, but a line does not start with 。 nor 、.
    assert_eq!(ems(&mut ts, "日本語日本語日本", 3.0), [3, 3, 2]);
    assert_eq!(ems(&mut ts, "日本語。日本語", 3.0), [2, 3, 2]);
    assert_eq!(ems(&mut ts, "中文字、中文字", 3.0), [2, 3, 2]);
    // Korean breaks between words, unless one is longer than the line.
    let words = ems(&mut ts, "한국어 미리보기", 6.0);
    assert_eq!(words.len(), 2);
    assert_eq!(words[1], 4);
    assert_eq!(ems(&mut ts, "가나다라마바사", 3.0), [3, 3, 1]);
}

#[test]
fn a_truncated_text_keeps_its_fonts() {
    let (_, mut ts) = with_fonts();
    // Only the end of the text tells that it is Japanese.
    let options = TextOptions {
        max_width: Some(60.0),
        line_limit: Some(1),
        ..TextOptions::default()
    };
    let l = ts.layout("日本東京直かな", &body(), options);
    assert!(l.truncated);
    assert_eq!(families(&l), ["Japanese", "Inter"]);
}

#[test]
fn characters_no_font_has_are_listed() {
    let (_, mut ts) = with_fonts();
    // Thai, a private character (an SF Symbol pasted in a text), an emoji the font lacks.
    let text = "ก a \u{100248} 😀 🦄 ก\n\t\u{200B}";
    let l = ts.layout(text, &body(), TextOptions::default());
    assert_eq!(l.missing, ['ก', '\u{100248}', '🦄']);
    let mut plain = TextSystem::new();
    let l = plain.layout("1️⃣ ❤️‍🔥 👍🏿 日", &body(), TextOptions::default());
    assert_eq!(l.missing, ['\u{20E3}', '🔥', '👍', '日']);
    // Also from a layout made before.
    plain.take_missing();
    plain.layout("1️⃣ ❤️‍🔥 👍🏿 日", &body(), TextOptions::default());
    assert_eq!(plain.take_missing().len(), 4);
    assert!(plain.take_missing().is_empty());
}

#[test]
fn a_font_that_is_not_one_is_left_out() {
    struct Broken;
    impl FallbackFonts for Broken {
        fn font(&self, _: FallbackFont, _: bool) -> Option<FallbackFile> {
            Some(FallbackFile::new(Arc::new(vec![0u8; 64]), 3))
        }
    }
    let mut ts = TextSystem::with_fallback(Arc::new(Broken));
    let l = ts.layout("日本 😀 🇩🇪", &body(), TextOptions::default());
    assert_eq!(l.missing, ['日', '本', '😀']);
    assert_eq!(l.badges.len(), 1);
}
