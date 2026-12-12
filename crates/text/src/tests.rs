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
    assert_eq!(l.height, 22.0);
    assert!(
        l.first_baseline > 14.0 && l.first_baseline < 20.0,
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
    assert_eq!(wrapped.height, 22.0 * wrapped.lines as f32);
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
