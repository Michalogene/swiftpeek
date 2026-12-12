//! Times the stages of a render: `cargo run --release -p swiftpeek-runtime --example bench --
//! <file.swift> [iterations]`. Wall-clock timing lives here, never in the engine.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing
)]

use std::path::Path;
use std::time::Instant;

use swiftpeek_index::ProjectIndex;
use swiftpeek_runtime::{Assets, RenderOptions, Session};

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let file = Path::new(
        args.first()
            .expect("usage: bench <file.swift> [iterations]"),
    );
    let iterations: usize = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(20);
    let report = swiftpeek_interp::on_large_stack(|| {
        let t = Instant::now();
        let mut index = ProjectIndex::new(file.parent().unwrap());
        index.refresh();
        let key = file.file_name().unwrap().to_string_lossy().into_owned();
        let index_ms = ms(t);
        let t = Instant::now();
        let mut s = Session::open(&index, &key, 0, RenderOptions::default(), Assets::empty())
            .expect("no preview");
        let open_ms = ms(t);
        let t = Instant::now();
        let first = s.render();
        let first_ms = ms(t);
        // A second session: what a hot reload costs once the process is warm (API registry,
        // prelude and font already loaded).
        let t = Instant::now();
        let mut warm = Session::open(&index, &key, 0, RenderOptions::default(), Assets::empty())
            .expect("no preview");
        let _ = warm.render();
        let warm_ms = ms(t);
        let mut renders = Vec::new();
        let mut rasters = Vec::new();
        for _ in 0..iterations {
            let t = Instant::now();
            let r = s.render();
            renders.push(ms(t));
            let t = Instant::now();
            let _ = swiftpeek_render::rasterize(&r.list, 3.0);
            rasters.push(ms(t));
        }
        let t = Instant::now();
        let png = swiftpeek_render::encode_png(&first.frame).unwrap();
        let png_ms = ms(t);
        renders.sort_by(f64::total_cmp);
        rasters.sort_by(f64::total_cmp);
        format!(
            "index {index_ms:.1} ms, cold open (evaluate) {open_ms:.1} ms, first render {first_ms:.1} ms\n\
             warm evaluate + render (hot reload) {warm_ms:.1} ms\n\
             steady render: median {:.1} ms (min {:.1}); of which raster median {:.1} ms\n\
             PNG encode {png_ms:.1} ms ({} bytes), {} display items",
            renders[renders.len() / 2],
            renders[0],
            rasters[rasters.len() / 2],
            png.len(),
            first.list.items.len(),
        )
    })
    .unwrap();
    println!("{report}");
}
