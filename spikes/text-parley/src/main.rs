//! Spike: lay out the text workload with `parley` (fonts registered explicitly, no system fonts).

use std::sync::Arc;

use parley::fontique::{Blob, Collection, CollectionOptions, SourceCache};
use parley::{
    FontContext, FontFamily, FontWeight, Layout, LayoutContext, LineHeight, PositionedLayoutItem,
    StyleProperty,
};
use spike_common::{
    Fnv, TextResult, font_description, font_dir_from_args, load_fonts, measure, text_workload,
};

fn main() {
    let dir = font_dir_from_args();
    let fonts = load_fonts(&dir);
    println!("font: {}", font_description(&fonts.regular));

    let setup = std::time::Instant::now();
    let mut font_cx = FontContext {
        collection: Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        }),
        source_cache: SourceCache::default(),
    };
    for data in [&fonts.regular, &fonts.semibold] {
        let blob = Blob::new(Arc::new(data.clone()));
        font_cx.collection.register_fonts(blob, None);
    }
    let mut layout_cx: LayoutContext<()> = LayoutContext::new();
    println!(
        "setup (font registration): {:.3} ms",
        setup.elapsed().as_secs_f64() * 1e3
    );

    let items = text_workload();
    let mut run = || -> TextResult {
        let mut out = TextResult::default();
        let mut hash = Fnv::default();
        for (i, item) in items.iter().enumerate() {
            let mut b = layout_cx.ranged_builder(&mut font_cx, item.text, 1.0, false);
            b.push_default(StyleProperty::FontFamily(FontFamily::named("Inter")));
            b.push_default(StyleProperty::FontSize(item.size));
            b.push_default(StyleProperty::FontWeight(if item.bold {
                FontWeight::SEMI_BOLD
            } else {
                FontWeight::NORMAL
            }));
            b.push_default(StyleProperty::LetterSpacing(item.tracking));
            b.push_default(StyleProperty::LineHeight(LineHeight::Absolute(
                item.line_height,
            )));
            let mut layout: Layout<()> = b.build(item.text);
            layout.break_all_lines(item.max_width);
            for line in layout.lines() {
                out.lines += 1;
                for it in line.items() {
                    if let PositionedLayoutItem::GlyphRun(run) = it {
                        for g in run.positioned_glyphs() {
                            out.glyphs += 1;
                            hash.u32(g.id);
                            hash.coord(g.x);
                            hash.coord(g.y);
                        }
                    }
                }
            }
            if i == 0 {
                out.first_width = layout.width();
            }
            if item.text.starts_with("SwiftPeek renders") {
                out.paragraph_height = layout.height();
            }
        }
        out.hash = hash.0;
        out
    };
    let (stats, result) = measure(200, &mut run);
    let again = run();
    println!("layout of the full workload: {stats}");
    println!(
        "glyphs {} | lines {} | 'Settings' width {:.2} pt | paragraph height {:.2} pt | hash {:016x} | repeatable {}",
        result.glyphs,
        result.lines,
        result.first_width,
        result.paragraph_height,
        result.hash,
        again == result
    );
}
