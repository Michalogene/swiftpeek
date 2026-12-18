//! Target resources and incremental scans (Stage 14b): the Shop and DesignKit packages and the
//! XcodeShop project of `fixtures/projects/` — loose PNG / JPEG images, target catalogs,
//! `Bundle.module` files, a local package's resources, rescans that reuse what did not change.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::float_cmp)]

use std::path::{Path, PathBuf};

use swiftpeek_index::{ProjectIndex, Scope, Severity};
use swiftpeek_render::Color;

use super::tests::{check_golden, repo};
use super::*;

fn projects() -> PathBuf {
    std::fs::canonicalize(repo().join("fixtures/projects")).unwrap()
}

fn se(scheme: Scheme) -> RenderOptions {
    RenderOptions {
        device: swiftpeek_devices::by_id("iphone-se-3").unwrap(),
        scheme,
        ..RenderOptions::default()
    }
}

/// The first preview of `rel`, with the index and resources of its target.
fn render(rel: &str, scheme: Scheme) -> Rendered {
    let file = projects().join(rel);
    swiftpeek_interp::on_large_stack(move || {
        let index = ProjectIndex::open(&file);
        let key = index.key_of(&file).unwrap();
        let assets = Assets::for_scope(index.scope(), None);
        render_preview(&index, &key, 0, se(scheme), assets).unwrap()
    })
    .unwrap()
}

/// An in-memory file of the ShopUI target, rendered with its scope.
fn inline_in_shop(source: &str) -> Rendered {
    let source = source.to_owned();
    let file = projects().join("Shop/Sources/ShopUI/ProductCard.swift");
    swiftpeek_interp::on_large_stack(move || {
        let mut index = ProjectIndex::with_scope(Scope::detect(&file).unwrap());
        index.refresh();
        index.set_file("Shop/Sources/ShopUI/Inline.swift", &source);
        let assets = Assets::for_scope(index.scope(), None);
        let mut s = Session::open(
            &index,
            "Shop/Sources/ShopUI/Inline.swift",
            0,
            se(Scheme::Light),
            assets,
        )
        .unwrap();
        s.render()
    })
    .unwrap()
}

fn texts(r: &Rendered) -> Vec<(String, Fill)> {
    r.tree
        .nodes
        .iter()
        .filter_map(|n| match &n.draw {
            Draw::Text(t) => Some((t.text.clone(), t.fill.clone())),
            _ => None,
        })
        .collect()
}

fn fill_of<'a>(r: &'a [(String, Fill)], s: &str) -> &'a Fill {
    &r.iter()
        .find(|(t, _)| t == s)
        .unwrap_or_else(|| panic!("no text {s:?} in {r:?}"))
        .1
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

fn rgb(r: f32, g: f32, b: f32) -> Fill {
    Fill::Color(Color::rgba(r, g, b, 1.0))
}

fn rasters(r: &Rendered) -> Vec<(u32, u32)> {
    r.tree
        .images
        .iter()
        .filter_map(|i| match i {
            ImageDraw::Raster { image, .. } => Some((image.width, image.height)),
            ImageDraw::Vector { .. } => None,
        })
        .collect()
}

#[test]
fn the_scope_resources_are_the_targets_own_first() {
    let file = projects().join("Shop/Sources/ShopUI/ProductCard.swift");
    let a = Assets::for_scope(&Scope::detect(&file).unwrap(), None);
    assert_eq!(a.loose_names(), ["banner", "photo", "sunset"]);
    // ShopUI's `accent` and DesignKit's `pill`; Legacy's red `accent` is not in the scope.
    assert_eq!(a.color_names(), ["accent", "pill"]);
    assert_eq!(
        a.color("accent", false),
        Some(AssetColor::Rgba(Color::rgba(0.1, 0.45, 0.3, 1.0)))
    );
    for f in ["catalog.json", "Photos/photo.jpg", "banner@2x.png"] {
        assert!(a.files().contains(&f.to_owned()), "{f}: {:?}", a.files());
    }
    // Swift sources and excluded files (`exclude: ["Notes.md"]`) are not resources.
    assert!(a.files().iter().all(|f| !f.ends_with(".swift")));
    assert!(!a.files().contains(&"Notes.md".to_owned()));
    // The @2x banner wins; a loose image is also found by its file name.
    let banner = a.image("banner", false).unwrap().unwrap();
    let Picture::Raster(img, scale) = &banner.picture else {
        panic!("banner is a PNG")
    };
    assert_eq!((img.width, img.height, *scale), (240, 40, 2.0));
    assert_eq!(banner.picture.size(), (120.0, 20.0));
    assert!(a.image("sunset.jpg", false).unwrap().is_some());
    assert!(
        a.image("SUNSET", false).unwrap().is_some(),
        "case-insensitive"
    );
    assert!(a.image("banner.gif", false).unwrap().is_none());
}

#[test]
fn the_shop_card_draws_with_its_target_and_package_resources() {
    let r = render("Shop/Sources/ShopUI/ProductCard.swift", Scheme::Light);
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    let t = texts(&r);
    assert_eq!(fill_of(&t, "Peek Lamp"), &rgb(0.1, 0.45, 0.3));
    // `Bundle.module.url(forResource: "catalog", withExtension: "json")` is found.
    fill_of(&t, "catalog bundled");
    fill_of(&t, "$49");
    // DesignKit's `pill` color behind its button.
    assert!(shape_fills(&r).contains(&rgb(0.2, 0.25, 0.8)));
    // Banner @2x, baseline and progressive JPEGs.
    assert_eq!(rasters(&r), [(240, 40), (160, 120), (160, 120)]);
    let dark = render("Shop/Sources/ShopUI/ProductCard.swift", Scheme::Dark);
    assert_eq!(fill_of(&texts(&dark), "Peek Lamp"), &rgb(0.45, 0.85, 0.65));
    assert!(shape_fills(&dark).contains(&rgb(0.45, 0.5, 1.0)));
}

#[test]
fn the_xcode_app_draws_with_its_build_phase_resources() {
    let r = render("XcodeShop/XcodeShop/ContentView.swift", Scheme::Light);
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    let t = texts(&r);
    assert_eq!(fill_of(&t, "Peek Store"), &rgb(0.8, 0.3, 0.1));
    fill_of(&t, "12 items");
    assert!(shape_fills(&r).contains(&rgb(0.2, 0.25, 0.8)));
    assert_eq!(rasters(&r), [(320, 180)]);
}

#[test]
fn bundle_lookups_follow_the_target_files() {
    let r = inline_in_shop(
        r#"
        import SwiftUI
        struct Probe: View {
            var body: some View {
                VStack {
                    Text(Bundle.module.url(forResource: "missing", withExtension: "json") == nil ? "missing nil" : "missing found")
                    Text(Bundle.main.path(forResource: "photo", ofType: "jpg", inDirectory: "Photos") ?? "no path")
                    Text(Bundle.module.url(forResource: "catalog.json", withExtension: nil)?.lastPathComponent ?? "none")
                    Text(Bundle(for: Probe.self).bundleIdentifier ?? "no id")
                    Image(uiImage: UIImage(named: "banner", in: .module, with: nil)!)
                }
            }
        }
        #Preview { Probe() }
    "#,
    );
    let t: Vec<String> = texts(&r).into_iter().map(|(s, _)| s).collect();
    assert_eq!(
        t,
        [
            "missing nil",
            "/SwiftPeek/Preview.app/Photos/photo.jpg",
            "catalog.json",
            "swiftpeek.preview.module"
        ]
    );
    assert_eq!(rasters(&r), [(240, 40)]);
    assert!(
        r.diagnostics.iter().all(|d| d.severity == Severity::Info),
        "{:#?}",
        r.diagnostics
    );
}

#[test]
fn target_goldens() {
    let mut failures = Vec::new();
    for (rel, scheme, name) in [
        (
            "Shop/Sources/ShopUI/ProductCard.swift",
            Scheme::Light,
            "shop-card-light",
        ),
        (
            "Shop/Sources/ShopUI/ProductCard.swift",
            Scheme::Dark,
            "shop-card-dark",
        ),
        (
            "XcodeShop/XcodeShop/ContentView.swift",
            Scheme::Light,
            "xcode-shop-light",
        ),
    ] {
        let r = render(rel, scheme);
        if let Err(e) = check_golden(&format!("projects/{name}"), &r.frame) {
            failures.push(e);
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// FNV-1a of decoded pixels.
fn pixels_hash(path: &Path) -> (u32, u32, u64) {
    let img = swiftpeek_render::decode_jpeg(&std::fs::read(path).unwrap()).unwrap();
    (
        img.width,
        img.height,
        swiftpeek_index::content_hash(&img.rgba),
    )
}

#[test]
fn jpeg_decoding_is_the_same_on_every_machine() {
    // Recorded on Windows x86-64; CI checks the same values on Linux (scalar integer paths
    // only: zune-jpeg is built without its SIMD features, ADR-0026).
    let p = projects();
    let got = [
        pixels_hash(&p.join("Shop/Sources/ShopUI/Resources/Photos/photo.jpg")),
        pixels_hash(&p.join("Shop/Sources/ShopUI/Resources/sunset.jpg")),
        pixels_hash(&p.join("XcodeShop/XcodeShop/hero.jpg")),
        pixels_hash(
            &p.join("BrandApp/Sources/BrandApp/Resources/Assets.xcassets/photo.imageset/photo.jpg"),
        ),
    ];
    assert_eq!(got, JPEG_HASHES, "{got:x?}");
}

const JPEG_HASHES: [(u32, u32, u64); 4] = [
    (160, 120, 0x2b46_664d_6067_b08e),
    (160, 120, 0xaa79_ce7c_0d03_79b6),
    (320, 180, 0xf3df_a4e7_fcf2_d0e4),
    (60, 30, 0x0ae1_998b_9f1a_2ac4),
];

/// Copies a directory tree.
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &target);
        } else {
            std::fs::copy(e.path(), target).unwrap();
        }
    }
}

#[test]
fn rescans_reuse_what_did_not_change() {
    let root = repo().join("target/test-rescan");
    let _ = std::fs::remove_dir_all(&root);
    copy_dir(&projects().join("Shop"), &root.join("Shop"));
    copy_dir(&projects().join("DesignKit"), &root.join("DesignKit"));
    let root = std::fs::canonicalize(&root).unwrap();
    let ui = root.join("Shop/Sources/ShopUI");
    let scope = Scope::detect(&ui.join("ProductCard.swift")).unwrap();

    let first = Assets::for_scope(&scope, None);
    assert_eq!(first.stats().sets_read, 2);
    assert_eq!(first.stats().sets_reused, 0);
    assert!(first.image("banner", false).unwrap().is_some());
    assert!(first.image("photo", false).unwrap().is_some());

    // Nothing changed: no set is read again, the decoded images are kept.
    let second = Assets::for_scope(&scope, Some(&first));
    let st = second.stats();
    assert_eq!((st.sets_read, st.sets_reused), (0, 2));
    assert!(st.fonts_reused);
    assert_eq!(st.images_kept, 2);
    assert_eq!(second.color("accent", false), first.color("accent", false));

    // A color set changes: only it is read again.
    std::fs::write(
        ui.join("Resources/Colors.xcassets/accent.colorset/Contents.json"),
        r#"{ "colors": [ { "idiom": "universal", "color": { "color-space": "srgb",
            "components": { "red": "0.000", "green": "0.000", "blue": "1.000", "alpha": "1.000" } } } ] }"#,
    )
    .unwrap();
    // A loose image is replaced (different size): its decoded copy is dropped.
    std::fs::copy(
        ui.join("Resources/banner.png"),
        ui.join("Resources/banner@2x.png"),
    )
    .unwrap();
    // A font is added.
    std::fs::copy(
        repo()
            .join("fixtures/projects/BrandApp/Sources/BrandApp/Resources/Fonts/PeekTest-Bold.ttf"),
        ui.join("Resources/PeekTest-Bold.ttf"),
    )
    .unwrap();
    let third = Assets::for_scope(&scope, Some(&second));
    let st = third.stats();
    assert_eq!((st.sets_read, st.sets_reused), (1, 1));
    assert!(!st.fonts_reused);
    assert_eq!(st.images_kept, 1, "the photo only");
    assert_eq!(
        third.color("accent", false),
        Some(AssetColor::Rgba(Color::rgba(0.0, 0.0, 1.0, 1.0)))
    );
    let Picture::Raster(img, _) = third.image("banner", false).unwrap().unwrap().picture else {
        panic!("banner is a PNG")
    };
    assert_eq!(img.width, 120);
    assert_eq!(third.fonts().faces().len(), 1);
    let fourth = Assets::for_scope(&scope, Some(&third));
    assert!(fourth.stats().fonts_reused);
    assert_eq!(fourth.fonts().faces().len(), 1);
}
