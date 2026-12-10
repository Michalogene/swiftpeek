//! Size baseline: links the stack chosen in Stage 1 and exercises every part so nothing is
//! stripped. Usage: `spike-size-baseline <font-dir>`; prints a summary line.

use std::sync::Arc;

use parley::fontique::{Blob, Collection, CollectionOptions, SourceCache};
use parley::{FontContext, FontFamily, Layout, LayoutContext, PositionedLayoutItem, StyleProperty};
use vello_cpu::color::AlphaColor;
use vello_cpu::kurbo::{Affine, Rect, RoundedRect, Shape};
use vello_cpu::{Glyph, Level, Pixmap, RenderContext, RenderSettings, Resources};

const SWIFT: &str =
    include_str!("../../../fixtures/acceptance/01_two_screen_app/ContentView.swift");

fn main() {
    // 1. Parse.
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_swift::LANGUAGE.into())
        .expect("language");
    let tree = parser.parse(SWIFT, None).expect("tree");
    let nodes = tree.root_node().descendant_count();

    // 2. Lay out text.
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("font dir"));
    let data = std::fs::read(dir.join("Inter-Regular.otf")).expect("font");
    let mut fcx = FontContext {
        collection: Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        }),
        source_cache: SourceCache::default(),
    };
    fcx.collection
        .register_fonts(Blob::new(Arc::new(data)), None);
    let mut lcx: LayoutContext<()> = LayoutContext::new();
    let text = "Tasks — Buy milk, Call Alice";
    let mut b = lcx.ranged_builder(&mut fcx, text, 3.0, true);
    b.push_default(StyleProperty::FontFamily(FontFamily::named("Inter")));
    b.push_default(StyleProperty::FontSize(17.0));
    let mut layout: Layout<()> = b.build(text);
    layout.break_all_lines(Some(370.0 * 3.0));

    // 3. Rasterize with the deterministic scalar level.
    let (w, h) = (402u16 * 3, 120u16);
    let mut ctx = RenderContext::new_with(
        w,
        h,
        RenderSettings {
            level: Level::fallback(),
            num_threads: 0,
        },
    );
    let mut resources = Resources::new();
    ctx.set_paint(AlphaColor::from_rgba8(242, 242, 247, 255));
    ctx.fill_rect(&Rect::new(0.0, 0.0, f64::from(w), f64::from(h)));
    ctx.set_paint(AlphaColor::from_rgba8(255, 255, 255, 255));
    ctx.fill_path(&RoundedRect::new(48.0, 10.0, 1158.0, 110.0, 30.0).to_path(0.1));
    ctx.set_paint(AlphaColor::from_rgba8(0, 0, 0, 255));
    let mut glyphs = 0;
    for line in layout.lines() {
        for item in line.items() {
            if let PositionedLayoutItem::GlyphRun(run) = item {
                let font = run.run().font().clone();
                let gs: Vec<Glyph> = run
                    .positioned_glyphs()
                    .map(|g| Glyph {
                        id: g.id,
                        x: g.x + 96.0,
                        y: g.y + 40.0,
                    })
                    .collect();
                glyphs += gs.len();
                ctx.set_transform(Affine::IDENTITY);
                let _ = ctx
                    .glyph_run(&mut resources, &font)
                    .font_size(run.run().font_size())
                    .fill_glyphs(gs.into_iter());
            }
        }
    }
    let mut pixmap = Pixmap::new(w, h);
    ctx.flush();
    ctx.render(&mut pixmap, &mut resources);

    // 4. Encode a PNG in memory.
    let rgba = pixmap.take_rgba8(vello_cpu::peniko::ImageAlphaType::Alpha);
    let mut png_bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png_bytes, u32::from(w), u32::from(h));
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .expect("header")
            .write_image_data(&rgba)
            .expect("data");
    }
    println!(
        "cst nodes {nodes} | glyphs {glyphs} | png {} bytes",
        png_bytes.len()
    );
}
