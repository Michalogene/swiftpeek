//! Spike: rasterize the 3× "Settings" scene with `vello_cpu` (single-threaded), comparing the
//! detected SIMD level with the baseline level for determinism.

use spike_common::{
    Cmd, Paint as P, Rgba, Seg, font_dir_from_args, hash_pixels, load_fonts, measure,
    segment_count, settings_scene, write_png,
};
use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::{BezPath, Cap, Join, Stroke};
use vello_cpu::peniko::{ColorStop, Gradient};
use vello_cpu::{Level, Pixmap, RenderContext, RenderSettings, Resources};

fn color(c: Rgba) -> AlphaColor<Srgb> {
    AlphaColor::from_rgba8(c.0, c.1, c.2, c.3)
}

fn path(segs: &[Seg]) -> BezPath {
    let mut p = BezPath::new();
    let f = |v: f32| f64::from(v);
    for s in segs {
        match *s {
            Seg::Move(x, y) => p.move_to((f(x), f(y))),
            Seg::Line(x, y) => p.line_to((f(x), f(y))),
            Seg::Quad(a, b, x, y) => p.quad_to((f(a), f(b)), (f(x), f(y))),
            Seg::Cubic(a, b, c, d, x, y) => p.curve_to((f(a), f(b)), (f(c), f(d)), (f(x), f(y))),
            Seg::Close => p.close_path(),
        }
    }
    p
}

enum Prepared {
    Fill(BezPath, P),
    Stroke(BezPath, f32, Rgba),
}

fn prepare(cmds: &[Cmd]) -> Vec<Prepared> {
    cmds.iter()
        .map(|cmd| match cmd {
            Cmd::Fill { path: segs, paint } => Prepared::Fill(path(segs), paint.clone()),
            Cmd::Stroke {
                path: segs,
                width,
                color,
            } => Prepared::Stroke(path(segs), *width, *color),
        })
        .collect()
}

fn draw(
    ctx: &mut RenderContext,
    pixmap: &mut Pixmap,
    resources: &mut Resources,
    prepared: &[Prepared],
) {
    ctx.reset();
    for p in prepared {
        match p {
            Prepared::Fill(path, paint) => {
                match paint {
                    P::Solid(c) => ctx.set_paint(color(*c)),
                    P::Linear {
                        x0,
                        y0,
                        x1,
                        y1,
                        from,
                        to,
                    } => ctx.set_paint(
                        Gradient::new_linear(
                            (f64::from(*x0), f64::from(*y0)),
                            (f64::from(*x1), f64::from(*y1)),
                        )
                        .with_stops([
                            ColorStop::from((0.0, color(*from))),
                            ColorStop::from((1.0, color(*to))),
                        ]),
                    ),
                }
                ctx.fill_path(path);
            }
            Prepared::Stroke(path, width, c) => {
                ctx.set_paint(color(*c));
                ctx.set_stroke(
                    Stroke::new(f64::from(*width))
                        .with_caps(Cap::Round)
                        .with_join(Join::Round),
                );
                ctx.stroke_path(path);
            }
        }
    }
    ctx.flush();
    ctx.render(&mut *pixmap, resources);
}

fn run(
    label: &str,
    level: Level,
    scene: &spike_common::Scene,
    png: Option<&str>,
) -> (u64, Vec<u8>) {
    let (w, h) = (scene.width as u16, scene.height as u16);
    let mut ctx = RenderContext::new_with(
        w,
        h,
        RenderSettings {
            level,
            num_threads: 0,
        },
    );
    let mut pixmap = Pixmap::new(w, h);
    let mut resources = Resources::new();
    let (stats, _) = measure(30, || {
        let prepared = prepare(&scene.cmds);
        draw(&mut ctx, &mut pixmap, &mut resources, &prepared);
    });
    println!("[{label} {level:?}] build paths + render: {stats}");
    let prepared = prepare(&scene.cmds);
    let (stats, _) = measure(30, || {
        draw(&mut ctx, &mut pixmap, &mut resources, &prepared)
    });
    println!("[{label} {level:?}] render only:          {stats}");
    let h1 = hash_pixels(pixmap.data_as_u8_slice());
    draw(&mut ctx, &mut pixmap, &mut resources, &prepared);
    let h2 = hash_pixels(pixmap.data_as_u8_slice());
    println!("[{label}] pixel hash {h1:016x} | repeatable {}", h1 == h2);
    let rgba = pixmap.take_rgba8(vello_cpu::peniko::ImageAlphaType::Alpha);
    if let Some(out) = png {
        write_png(std::path::Path::new(out), scene.width, scene.height, &rgba);
        println!("wrote {out}");
    }
    (h1, rgba)
}

fn diff(label: &str, a: &[u8], b: &[u8]) {
    let mut max = 0u8;
    let mut pixels = 0usize;
    for (pa, pb) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
        let d = pa
            .iter()
            .zip(pb)
            .map(|(x, y)| x.abs_diff(*y))
            .max()
            .unwrap_or(0);
        max = max.max(d);
        if d > 0 {
            pixels += 1;
        }
    }
    println!(
        "{label}: {pixels} differing pixels ({:.3} %), max channel difference {max}",
        100.0 * pixels as f64 / (a.len() / 4) as f64
    );
}

fn main() {
    let fonts = load_fonts(&font_dir_from_args());
    let scene = settings_scene(&fonts, 3.0);
    println!(
        "scene: {}x{} px, {} commands, {} path segments, {} glyphs",
        scene.width,
        scene.height,
        scene.cmds.len(),
        segment_count(&scene),
        scene.glyphs
    );
    let out = std::env::args()
        .nth(2)
        .unwrap_or_else(|| "out-vello-cpu.png".to_owned());
    let detected = Level::try_detect().unwrap_or(Level::baseline());
    let (a, pa) = run("detected", detected, &scene, Some(&out));
    let (b, pb) = run("baseline", Level::baseline(), &scene, None);
    let (c, pc) = run("fallback", Level::fallback(), &scene, None);
    println!(
        "same pixels detected/baseline: {} | baseline/fallback: {}",
        a == b,
        b == c
    );
    diff("detected vs baseline", &pa, &pb);
    diff("baseline vs fallback", &pb, &pc);
}
