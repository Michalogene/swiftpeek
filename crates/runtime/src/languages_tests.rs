//! Emoji, Chinese, Japanese and Korean (ADR-0036), with the small fonts of `fixtures/fonts` in the
//! place of the ones of Windows: no test depends on the fonts of the machine.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::sync::Arc;

use swiftpeek_index::ProjectIndex;
use swiftpeek_text::{FallbackFile, FallbackFont, FallbackFonts};

use super::tests::{check_golden, repo};
use super::*;

/// The fonts of `fixtures/fonts`.
struct TestFonts;

impl FallbackFonts for TestFonts {
    fn font(&self, font: FallbackFont, bold: bool) -> Option<FallbackFile> {
        let name = match (font, bold) {
            (FallbackFont::Emoji, _) => "TestEmoji",
            (FallbackFont::Japanese, false) => "TestJapanese",
            (FallbackFont::Japanese, true) => "TestJapanese-Bold",
            (FallbackFont::SimplifiedChinese, false) => "TestSimplified",
            (FallbackFont::TraditionalChinese, false) => "TestTraditional",
            (FallbackFont::Korean, false) => "TestKorean",
            _ => return None,
        };
        let path = repo().join(format!("fixtures/fonts/{name}.ttf"));
        Some(FallbackFile::new(Arc::new(std::fs::read(path).unwrap()), 0))
    }
}

/// A session on `source`, with the test fonts or with the bundled ones alone.
fn session(source: &str, fonts: bool, options: RenderOptions) -> Session {
    let mut index = ProjectIndex::new(repo().join("target/inline"));
    index.set_file("Inline.swift", source);
    let mut s = Session::open(&index, "Inline.swift", 0, options, Assets::empty()).unwrap();
    if fonts {
        s.set_fallback_fonts(Arc::new(TestFonts));
    }
    s
}

fn languages() -> String {
    std::fs::read_to_string(repo().join("fixtures/languages/Languages.swift")).unwrap()
}

fn missing(r: &Rendered) -> Vec<&Diagnostic> {
    r.diagnostics
        .iter()
        .filter(|d| d.code == "font.missing-glyph")
        .collect()
}

#[test]
fn the_languages_screen_matches_its_goldens() {
    let source = languages();
    let mut failures = Vec::new();
    for (scheme, name) in [(Scheme::Light, "light"), (Scheme::Dark, "dark")] {
        let options = RenderOptions {
            scheme,
            ..RenderOptions::default()
        };
        let r = session(&source, true, options).render();
        if let Err(e) = check_golden(&format!("languages/{name}"), &r.frame) {
            failures.push(e);
        }
        assert_eq!(missing(&r).len(), 0, "{:#?}", r.diagnostics);
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn characters_without_a_font_are_reported_once_where_they_are() {
    let source = "import SwiftUI\n#Preview {\n    VStack {\n        Text(\"plain, é, →\")\n        Text(\"日本 and 日\")\n        Text(\"👍 ok\")\n    }\n}\n";
    let mut s = session(source, false, RenderOptions::default());
    let first = s.render();
    let of = |r: &Rendered| {
        missing(r)
            .iter()
            .map(|d| (d.range.map(|r| r.start.line), d.message.clone()))
            .collect::<Vec<_>>()
    };
    let found = of(&first);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(found[0].1.contains("U+65E5") && found[0].1.contains("U+672C"));
    assert!(found[1].1.contains("U+1F44D"), "{found:#?}");
    assert_ne!(found[0].0, found[1].0, "each at its own place");
    assert!(missing(&first).iter().all(|d| d.hint.is_some()));
    // The layouts of the second render come from the cache: the report stays.
    assert_eq!(of(&s.render()), found);
    // With the fonts nothing is missing.
    let r = session(source, true, RenderOptions::default()).render();
    assert!(of(&r).is_empty(), "{:#?}", of(&r));
}

/// Pixels of `frame` that are neither gray nor transparent.
fn colored(frame: &Frame) -> usize {
    frame
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0].abs_diff(p[1]) > 12 || p[1].abs_diff(p[2]) > 12)
        .count()
}

#[test]
fn emoji_keep_their_colors_and_take_the_opacity_of_the_text() {
    let frame = |modifier: &str| {
        let source = format!(
            "import SwiftUI\n#Preview {{ Text(\"👍\").font(.system(size: 80)){modifier} }}\n"
        );
        let options = RenderOptions {
            chrome: false,
            ..RenderOptions::default()
        };
        session(&source, true, options).render().frame
    };
    let plain = frame("");
    assert!(colored(&plain) > 1000, "{}", colored(&plain));
    // An opaque text color does not tint an emoji.
    assert_eq!(plain, frame(".foregroundStyle(.green)"));
    // A translucent one lets the background through.
    let faded = frame(".foregroundStyle(.green.opacity(0.25))");
    assert_ne!(plain, faded);
    assert!(colored(&faded) > 0);
    let strongest = |f: &Frame| {
        f.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[0].abs_diff(p[2]))
            .max()
            .unwrap()
    };
    assert!(strongest(&faded) < strongest(&plain) / 2);
}

#[test]
fn han_characters_follow_the_locale_of_the_preview() {
    let source = "import SwiftUI\n#Preview { Text(\"直\").font(.system(size: 80)) }\n";
    let mut s = session(source, true, RenderOptions::default());
    let mut frames = Vec::new();
    for id in ["ja_JP", "zh_CN", "zh_TW", "ko_KR"] {
        s.set_locale(locale::by_id(id).unwrap(), false);
        frames.push(s.render().frame);
    }
    for (i, a) in frames.iter().enumerate() {
        for b in &frames[i + 1..] {
            assert_ne!(a, b);
        }
    }
    // The same text in the language of a part of the screen.
    let part = "import SwiftUI\n#Preview { Text(\"直\").font(.system(size: 80)).environment(\\.locale, Locale(identifier: \"zh-Hant\")) }\n";
    assert_eq!(
        session(part, true, RenderOptions::default()).render().frame,
        frames[2]
    );
}

#[test]
fn typing_and_deleting_emoji_in_a_field() {
    let source = "import SwiftUI\nstruct F: View {\n    @State private var t = \"\"\n    var body: some View { TextField(\"名前\", text: $t).accessibilityIdentifier(\"f\") }\n}\n#Preview { F() }\n";
    let mut s = session(source, true, RenderOptions::default());
    s.render();
    let value = |s: &mut Session| {
        let r = s.render();
        let id = r.tree.nodes[r.find("f").unwrap()].id.clone();
        s.field_value(&id)
    };
    assert!(s.type_text(Some("f"), "東京 👨‍👩‍👧‍👦", false, false));
    s.settle();
    assert_eq!(value(&mut s).as_deref(), Some("東京 👨‍👩‍👧‍👦"));
    assert!(s.key(Key::Backspace));
    s.settle();
    assert_eq!(value(&mut s).as_deref(), Some("東京 "));
    assert_eq!(missing(&s.render()).len(), 0);
}
