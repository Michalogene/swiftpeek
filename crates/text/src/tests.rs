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
            ..body()
        };
        let l = ts.layout("Hello", &spec, TextOptions::default());
        assert!((px3(l.height) - h).abs() < 0.01, "{size}: {}", l.height);
        let two = ts.layout("a\nb", &spec, TextOptions::default());
        assert!((two.height - 2.0 * size * SF_LINE_HEIGHT).abs() < 1e-3);
    }
}
