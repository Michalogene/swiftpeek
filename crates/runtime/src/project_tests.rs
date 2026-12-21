//! Project resources (Stage 14a): asset catalogs (color sets, PNG / JPEG / SVG / PDF image sets),
//! the generated asset symbols and the project's fonts, on `fixtures/projects/BrandApp`.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::float_cmp)]

use std::path::PathBuf;

use swiftpeek_index::{ProjectIndex, Severity};
use swiftpeek_render::Color;

use super::tests::{check_golden, render_file, repo};
use super::*;

fn brand_dir() -> PathBuf {
    repo().join("fixtures/projects/BrandApp/Sources/BrandApp")
}

fn se(scheme: Scheme) -> RenderOptions {
    RenderOptions {
        device: swiftpeek_devices::by_id("iphone-se-3").unwrap(),
        scheme,
        ..RenderOptions::default()
    }
}

fn brand(scheme: Scheme) -> Rendered {
    let file = brand_dir().join("BrandCard.swift");
    swiftpeek_interp::on_large_stack(move || render_file(&file, 0, se(scheme))).unwrap()
}

/// An inline file rendered with the BrandApp resources.
fn inline(source: &str, scheme: Scheme) -> Rendered {
    let source = source.to_owned();
    swiftpeek_interp::on_large_stack(move || {
        let mut index = ProjectIndex::new(repo().join("target/inline"));
        index.set_file("Inline.swift", &source);
        let assets = Assets::scan(&brand_dir());
        let mut s = Session::open(&index, "Inline.swift", 0, se(scheme), assets).unwrap();
        s.render()
    })
    .unwrap()
}

fn text<'a>(r: &'a Rendered, s: &str) -> &'a TextDraw {
    r.tree
        .nodes
        .iter()
        .find_map(|n| match &n.draw {
            Draw::Text(t) if t.text == s => Some(t),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no text {s:?}"))
}

fn shape_fills(r: &Rendered) -> Vec<Fill> {
    r.tree
        .nodes
        .iter()
        .filter_map(|n| match &n.draw {
            Draw::Shape { fill: Some(f), .. } => Some(f.clone()),
            _ => None,
        })
        .collect()
}

fn codes(r: &Rendered) -> Vec<(&'static str, Severity)> {
    let mut v: Vec<_> = r.diagnostics.iter().map(|d| (d.code, d.severity)).collect();
    v.sort_by_key(|(c, _)| *c);
    v
}

fn rgb(r: f32, g: f32, b: f32) -> Fill {
    Fill::Color(Color::rgba(r, g, b, 1.0))
}

fn hex(r: u8, g: u8, b: u8) -> Fill {
    Fill::Color(Color::rgb8(r, g, b, 1.0))
}

#[test]
fn the_scan_finds_catalogs_namespaces_and_fonts() {
    let a = Assets::scan(&brand_dir());
    assert_eq!(
        a.names(),
        ["Icons/star", "badge", "hero", "logo", "photo"],
        "app icons are not images"
    );
    assert_eq!(
        a.color_names(),
        ["BrandPrimary", "Highlight", "SurfaceColor", "brand-accent"]
    );
    let fonts = a.fonts();
    let names: Vec<&str> = fonts
        .faces()
        .iter()
        .map(|f| f.postscript.as_str())
        .collect();
    assert_eq!(names, ["PeekTest-Bold", "PeekTest-Regular"]);
    assert!(a.unreadable_fonts().is_empty());

    let s = a.symbols();
    let colors: Vec<(&str, &str)> = s
        .colors
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(
        colors,
        [
            ("brandAccent", "brand-accent"),
            ("brandPrimary", "BrandPrimary"),
            ("highlight", "Highlight"),
            ("surface", "SurfaceColor"),
        ]
    );
    assert_eq!(s.images.get("star").map(String::as_str), Some("Icons/star"));
    assert_eq!(
        s.images.get("Icons.star").map(String::as_str),
        Some("Icons/star"),
        "a folder that provides a namespace nests its symbols"
    );
    assert_eq!(s.images.get("logo").map(String::as_str), Some("logo"));
}

#[test]
fn color_sets_resolve_per_appearance() {
    let a = Assets::scan(&brand_dir());
    let c = |name: &str, dark: bool| match a.color(name, dark) {
        Some(AssetColor::Rgba(c)) => Fill::Color(c),
        other => panic!("{name}: {other:?}"),
    };
    // Float components; the high-contrast variant is ignored.
    assert_eq!(c("BrandPrimary", false), rgb(0.9, 0.2, 0.4));
    assert_eq!(c("BrandPrimary", true), rgb(1.0, 0.45, 0.6));
    // Hexadecimal components; lookups ignore case.
    assert_eq!(c("brand-accent", false), hex(0x1F, 0x7A, 0x9C));
    assert_eq!(c("Brand-Accent", true), hex(0x6E, 0xC8, 0xE0));
    // 8-bit integers, the sRGB entry wins over display P3; gray gamma in dark.
    assert_eq!(c("SurfaceColor", false), hex(245, 240, 232));
    assert_eq!(c("SurfaceColor", true), rgb(0.18, 0.18, 0.18));
    // A reference to a system color.
    assert_eq!(
        a.color("Highlight", false),
        Some(AssetColor::System("systemOrange".to_owned()))
    );
    assert_eq!(a.color("Nope", false), None);
}

#[test]
fn image_sets_pick_the_format_appearance_and_scale() {
    let a = Assets::scan(&brand_dir());
    let pic = |name: &str, dark: bool| a.image(name, dark).unwrap().unwrap();
    assert!(matches!(pic("logo", false).picture, Picture::Vector(_)));
    assert!(matches!(pic("badge", false).picture, Picture::Vector(_)));
    let star = pic("Icons/star", false);
    assert!(star.template, "template rendering intent");
    assert!(!pic("logo", false).template);
    // The PDF page size, in points.
    assert_eq!(pic("badge", false).picture.size(), (40.0, 40.0));
    // 96×48 pixels at @2x.
    let (Picture::Raster(light, ls), Picture::Raster(dark, ds)) =
        (pic("hero", false).picture, pic("hero", true).picture)
    else {
        panic!("hero is a PNG");
    };
    assert_eq!((light.width, light.height, ls), (96, 48, 2.0));
    assert_eq!(pic("hero", false).picture.size(), (48.0, 24.0));
    assert_eq!(ds, 2.0);
    assert_ne!(
        light.rgba, dark.rgba,
        "the dark appearance has its own file"
    );
    // A CMYK JPEG (Stage 14b): decoded at its size.
    let Picture::Raster(photo, scale) = pic("photo", false).picture else {
        panic!("photo is a JPEG");
    };
    assert_eq!((photo.width, photo.height, scale), (60, 30, 1.0));
    // A missing name is not an error.
    assert!(a.image("nothing", false).unwrap().is_none());
}

#[test]
fn symbol_names_follow_xcode() {
    let s = |n: &str| symbol_name(n, &["Color", "Colour"]);
    assert_eq!(s("brand-accent").as_deref(), Some("brandAccent"));
    assert_eq!(s("SurfaceColor").as_deref(), Some("surface"));
    assert_eq!(s("Color").as_deref(), Some("color"), "a lone suffix stays");
    assert_eq!(s("URLIcon").as_deref(), Some("urlIcon"));
    assert_eq!(s("icon_URL_big").as_deref(), Some("iconURLBig"));
    assert_eq!(s("1x").as_deref(), Some("_1x"));
    assert_eq!(s("Icons/star").as_deref(), Some("star"));
    assert_eq!(s("my sky 2").as_deref(), Some("mySky2"));
    assert_eq!(s("--").as_deref(), None);
    assert_eq!(
        symbol_name("HeroImage", &["Image"]).as_deref(),
        Some("hero")
    );
}

#[test]
fn broken_resources_degrade_to_diagnostics() {
    let root = repo().join("target/test-broken-assets");
    let _ = std::fs::remove_dir_all(&root);
    let cat = root.join("Assets.xcassets");
    for (path, bytes) in [
        ("Fonts/Bad.ttf", b"not a font".as_slice()),
        ("Fonts/Empty.otf", b"".as_slice()),
        ("Assets.xcassets/Contents.json", b"{}".as_slice()),
        (
            "Assets.xcassets/Junk.colorset/Contents.json",
            b"{ \"colors\": [ {".as_slice(),
        ),
        (
            "Assets.xcassets/NoJson.imageset/x.png",
            b"\x89PNG broken".as_slice(),
        ),
        (
            "Assets.xcassets/Svg.imageset/Contents.json",
            br#"{"images":[{"filename":"a.svg","idiom":"universal"}]}"#.as_slice(),
        ),
        ("Assets.xcassets/Svg.imageset/a.svg", b"<svg><<<".as_slice()),
        (
            "Assets.xcassets/Pdf.imageset/Contents.json",
            br#"{"images":[{"filename":"a.pdf","idiom":"universal"}]}"#.as_slice(),
        ),
        (
            "Assets.xcassets/Pdf.imageset/a.pdf",
            b"%PDF-1.4 garbage".as_slice(),
        ),
        (
            "Assets.xcassets/Jpeg.imageset/Contents.json",
            br#"{"images":[{"filename":"a.jpg","idiom":"universal"}]}"#.as_slice(),
        ),
        (
            "Assets.xcassets/Jpeg.imageset/a.jpg",
            b"\xff\xd8\xff\xe0 truncated".as_slice(),
        ),
        (
            "Assets.xcassets/Heic.imageset/Contents.json",
            br#"{"images":[{"filename":"a.heic","idiom":"universal"}]}"#.as_slice(),
        ),
        (
            "Assets.xcassets/Heic.imageset/a.heic",
            b"ftypheic".as_slice(),
        ),
        ("loose.jpg", b"\xff\xd8 not a jpeg".as_slice()),
    ] {
        let p = root.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }
    assert!(cat.is_dir());
    let a = Assets::scan(&root);
    assert_eq!(a.unreadable_fonts().len(), 2, "{:?}", a.unreadable_fonts());
    assert!(a.fonts().is_empty());
    // A broken color set has no color; images that cannot be read say why.
    assert_eq!(a.color("Junk", false), None);
    assert!(a.image("Heic", false).unwrap_err().contains("HEIC"));
    assert!(a.image("Jpeg", false).unwrap_err().contains("decoded"));
    assert!(a.image("loose", false).unwrap_err().contains("decoded"));
    for name in ["Svg", "Pdf", "NoJson", "Jpeg", "Heic", "loose"] {
        match a.image(name, false) {
            Err(_) | Ok(None) => {}
            Ok(Some(_)) => panic!("{name} should not draw"),
        }
    }
    // Rendering with them never fails.
    let source = r#"
        import SwiftUI
        struct V: View {
            var body: some View {
                VStack { Image("Svg"); Image("Pdf"); Image("NoJson"); Image("Jpeg"); Image("loose.jpg"); Color("Junk") }
            }
        }
        #Preview { V() }
    "#;
    let mut index = ProjectIndex::new(repo().join("target/inline"));
    index.set_file("Inline.swift", source);
    let r = swiftpeek_interp::on_large_stack(move || {
        let mut s = Session::open(&index, "Inline.swift", 0, se(Scheme::Light), a).unwrap();
        s.render()
    })
    .unwrap();
    assert!(
        r.diagnostics.iter().all(|d| d.severity != Severity::Error),
        "{:?}",
        r.diagnostics
    );
    assert!(r.diagnostics.iter().any(|d| d.code == "asset.missing"));
}

#[test]
fn the_brand_card_uses_the_project_resources() {
    let r = brand(Scheme::Light);
    let fonts = Assets::scan(&brand_dir()).fonts();
    // Fonts: by PostScript name, and by family (regular face); others stand in for Inter.
    let title = text(&r, "PEEK BRAND");
    let face = fonts.face(title.font.face.unwrap()).unwrap();
    assert_eq!(face.postscript, "PeekTest-Bold");
    assert_eq!(title.font.size, 24.0);
    assert_eq!(title.fill, rgb(0.9, 0.2, 0.4));
    let sub = text(&r, "Custom fonts 42");
    let face = fonts.face(sub.font.face.unwrap()).unwrap();
    assert_eq!(face.postscript, "PeekTest-Regular");
    assert_eq!(sub.fill, hex(0x1F, 0x7A, 0x9C), "`.brandAccent` symbol");
    assert_eq!(text(&r, "Avenir stands in").font.face, None);
    assert_eq!(text(&r, "Unknown font").font.face, None);

    // `Color.highlight` → systemOrange, `Color(.surface)` behind it.
    let orange = inline(
        "import SwiftUI\n#Preview { Text(\"o\").foregroundStyle(.orange) }",
        Scheme::Light,
    );
    assert_eq!(text(&r, "Asset colors").fill, text(&orange, "o").fill);
    let fills = shape_fills(&r);
    assert!(fills.contains(&hex(245, 240, 232)), "{fills:?}");
    // The missing color renders gray.
    assert!(fills.contains(&hex(0x8E, 0x8E, 0x93)), "{fills:?}");

    // Images: logo, two stars (template tinted, then original), badge, hero.
    let kinds: Vec<&str> = r
        .tree
        .images
        .iter()
        .map(|i| match i {
            ImageDraw::Vector { tint: Some(_), .. } => "vector-tinted",
            ImageDraw::Vector { tint: None, .. } => "vector",
            ImageDraw::Raster { .. } => "raster",
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "vector",
            "vector-tinted",
            "vector",
            "vector",
            "raster",
            "raster"
        ]
    );
    let ImageDraw::Vector { tint, .. } = &r.tree.images[1] else {
        unreachable!()
    };
    assert_eq!(tint.as_ref(), Some(&rgb(0.9, 0.2, 0.4)));

    assert_eq!(
        codes(&r),
        [
            ("asset.missing", Severity::Warning),
            ("font.missing", Severity::Warning),
            ("font.substituted", Severity::Info),
        ],
        "{:#?}",
        r.diagnostics
    );
}

#[test]
fn the_brand_card_follows_the_dark_appearance() {
    let light = brand(Scheme::Light);
    let dark = brand(Scheme::Dark);
    assert_eq!(text(&dark, "PEEK BRAND").fill, rgb(1.0, 0.45, 0.6));
    assert_eq!(text(&dark, "Custom fonts 42").fill, hex(0x6E, 0xC8, 0xE0));
    assert!(shape_fills(&dark).contains(&rgb(0.18, 0.18, 0.18)));
    // logo, star, star, badge, hero, photo.
    let hero = |r: &Rendered| match r.tree.images.get(4) {
        Some(ImageDraw::Raster { image, .. }) => image.clone(),
        other => panic!("{other:?}"),
    };
    assert_ne!(hero(&light).rgba, hero(&dark).rgba);
}

#[test]
fn renderingmode_and_symbols_work_inline() {
    let r = inline(
        r#"
        import SwiftUI
        #Preview {
            VStack {
                Image(.star).renderingMode(.template).foregroundStyle(.green)
                Image(.logo).renderingMode(.template)
                Image("hero").renderingMode(.template).foregroundStyle(Color.brandPrimary)
                Image("hero").renderingMode(.template).renderingMode(.original)
                Text("t").foregroundStyle(Color(.brandAccent))
                Text("u").foregroundStyle(Color(UIColor(named: "BrandPrimary")!))
                Image(uiImage: UIImage(named: "badge")!)
            }
        }
        "#,
        Scheme::Light,
    );
    let errors: Vec<_> = r
        .diagnostics
        .iter()
        .filter(|d| d.severity != Severity::Info)
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let imgs = &r.tree.images;
    assert_eq!(imgs.len(), 5);
    assert!(matches!(&imgs[0], ImageDraw::Vector { tint: Some(_), .. }));
    assert!(matches!(&imgs[1], ImageDraw::Vector { tint: Some(_), .. }));
    let (
        ImageDraw::Raster {
            image: t,
            original: o,
        },
        ImageDraw::Raster { image: back, .. },
    ) = (&imgs[2], &imgs[3])
    else {
        panic!("{imgs:?}")
    };
    assert_ne!(t.rgba, o.rgba, "the template raster is tinted");
    assert_eq!(back.rgba, o.rgba, "`.original` restores the pixels");
    assert!(matches!(&imgs[4], ImageDraw::Vector { tint: None, .. }));
    assert_eq!(text(&r, "t").fill, hex(0x1F, 0x7A, 0x9C));
    assert_eq!(text(&r, "u").fill, rgb(0.9, 0.2, 0.4));
}

/// Stage 19a: images and colors of the project that come through UIKit (ADR-0032).
#[test]
fn uikit_images_and_colors_use_the_project_resources() {
    let source = r#"
        import SwiftUI
        import UIKit
        struct V: View {
            var body: some View {
                let badge = UIImage(named: "badge")!
                let brand = Color(.brandPrimary).resolve(in: EnvironmentValues())
                VStack {
                    Image(uiImage: UIImage(resource: .logo))
                    Image(uiImage: badge.withRenderingMode(.alwaysTemplate))
                    Image(ImageResource(name: "hero", bundle: .main))
                    Image(uiImage: UIImage(systemName: "heart.fill")!)
                    Image(ImageResource.Icons.star)
                    Image(uiImage: UIImage(resource: .Icons.star))
                    Text("size \(Int(badge.size.width))x\(Int(badge.size.height))")
                    Text("brand \(brand.red, specifier: "%.1f") \(brand.green, specifier: "%.1f")")
                }
            }
        }
        #Preview { V() }
        "#;
    let r = inline(source, Scheme::Light);
    let errors: Vec<_> = r
        .diagnostics
        .iter()
        .filter(|d| d.severity != Severity::Info)
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    assert_eq!(r.tree.images.len(), 5, "{:?}", r.tree.images);
    assert!(r.find("heart.fill").is_some(), "{}", r.layout_dump());
    assert!(r.shows_text("brand 0.9 0.2"), "{}", r.layout_dump());
    let size = r
        .tree
        .nodes
        .iter()
        .find_map(|n| match &n.draw {
            Draw::Text(t) if t.text.starts_with("size ") => Some(t.text.clone()),
            _ => None,
        })
        .unwrap();
    assert_ne!(size, "size 0x0");
}

#[test]
fn brand_card_goldens() {
    let mut failures = Vec::new();
    for (scheme, name) in [(Scheme::Light, "light"), (Scheme::Dark, "dark")] {
        let r = brand(scheme);
        if let Err(e) = check_golden(&format!("projects/brand-card-{name}"), &r.frame) {
            failures.push(e);
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn the_brand_card_is_deterministic() {
    let a = brand(Scheme::Light);
    let b = brand(Scheme::Light);
    assert_eq!(a.frame.rgba, b.frame.rgba);
}

#[test]
fn the_resource_fuzz_check_holds_on_the_fixtures_and_garbage() {
    use crate::check::{AssetInput, check_assets};
    let res = brand_dir().join("Resources");
    let cat = res.join("Assets.xcassets");
    let inputs = [
        (AssetInput::Svg, cat.join("logo.imageset/logo.svg")),
        (AssetInput::Pdf, cat.join("badge.imageset/badge.pdf")),
        (AssetInput::Png, cat.join("hero.imageset/hero-dark@2x.png")),
        (AssetInput::Jpeg, cat.join("photo.imageset/photo.jpg")),
        (
            AssetInput::ImageSet,
            cat.join("hero.imageset/Contents.json"),
        ),
        (
            AssetInput::ColorSet,
            cat.join("SurfaceColor.colorset/Contents.json"),
        ),
        (AssetInput::Font, res.join("Fonts/PeekTest-Bold.ttf")),
    ];
    let dir = repo().join("target/test-check-assets");
    for (kind, path) in inputs {
        assert_eq!(AssetInput::of(&path), Some(kind), "{}", path.display());
        let bytes = std::fs::read(&path).unwrap();
        let half = bytes.get(..bytes.len() / 2).unwrap().to_vec();
        for input in [bytes, half, b"\xff garbage <<".to_vec(), Vec::new()] {
            let dir = dir.clone();
            let r =
                swiftpeek_interp::on_large_stack(move || check_assets(&dir, kind, &input, true))
                    .unwrap();
            assert_eq!(r, Ok(()), "{kind:?}");
        }
    }
}

#[test]
fn style_shortcuts_of_asset_colors_do_not_loop() {
    // Backyard Birds: a `Color` static made from the generated symbol, and a `ShapeStyle`
    // shortcut of the same name that only applies where `Self == Color`.
    let source = r#"
        import SwiftUI
        import UIKit
        extension Color {
            static let brandPrimary = Color(.brandPrimary)
        }
        extension ShapeStyle where Self == Color {
            static var brandPrimary: Color { .brandPrimary }
        }
        struct V: View {
            var body: some View {
                VStack {
                    Rectangle().fill(.brandPrimary).frame(width: 40, height: 40)
                    Text("ok").foregroundStyle(Color(UIColor(.brandPrimary)))
                }
            }
        }
        #Preview { V() }
        "#;
    let r = inline(source, Scheme::Light);
    let errors: Vec<_> = r
        .diagnostics
        .iter()
        .filter(|d| d.severity != Severity::Info)
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    assert!(r.shows_text("ok"));
}
