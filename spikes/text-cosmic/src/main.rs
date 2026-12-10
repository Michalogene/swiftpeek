//! Spike: lay out the text workload with `cosmic-text` (fonts registered explicitly, no system
//! fonts; the locale is fixed to avoid `sys-locale`).

use cosmic_text::fontdb;
use cosmic_text::{Attrs, Buffer, Family, FontSystem, LetterSpacing, Metrics, Shaping, Weight};
use spike_common::{
    Fnv, TextResult, font_description, font_dir_from_args, load_fonts, measure, text_workload,
};

fn main() {
    let dir = font_dir_from_args();
    let fonts = load_fonts(&dir);
    println!("font: {}", font_description(&fonts.regular));

    let setup = std::time::Instant::now();
    let mut db = fontdb::Database::new();
    db.load_font_data(fonts.regular.clone());
    db.load_font_data(fonts.semibold.clone());
    let mut font_system = FontSystem::new_with_locale_and_db("en-US".to_owned(), db);
    println!(
        "setup (font registration): {:.3} ms",
        setup.elapsed().as_secs_f64() * 1e3
    );

    let items = text_workload();
    let mut run = || -> TextResult {
        let mut out = TextResult::default();
        let mut hash = Fnv::default();
        for (i, item) in items.iter().enumerate() {
            let mut attrs = Attrs::new()
                .family(Family::Name("Inter"))
                .weight(if item.bold {
                    Weight::SEMIBOLD
                } else {
                    Weight::NORMAL
                });
            // cosmic-text letter spacing is in em.
            attrs.letter_spacing_opt = Some(LetterSpacing(item.tracking / item.size));
            let mut buffer =
                Buffer::new(&mut font_system, Metrics::new(item.size, item.line_height));
            buffer.set_size(item.max_width, None);
            buffer.set_text(item.text, &attrs, Shaping::Advanced, None);
            buffer.shape_until_scroll(&mut font_system, false);
            let mut width: f32 = 0.0;
            let mut height: f32 = 0.0;
            for run in buffer.layout_runs() {
                out.lines += 1;
                width = width.max(run.line_w);
                height = height.max(run.line_top + run.line_height);
                for g in run.glyphs {
                    out.glyphs += 1;
                    hash.u32(u32::from(g.glyph_id));
                    hash.coord(g.x);
                    hash.coord(run.line_y + g.y);
                }
            }
            if i == 0 {
                out.first_width = width;
            }
            if item.text.starts_with("SwiftPeek renders") {
                out.paragraph_height = height;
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
