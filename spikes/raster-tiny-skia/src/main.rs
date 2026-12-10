//! Spike: rasterize the 3× "Settings" scene with `tiny-skia`.

use spike_common::{
    Cmd, Paint as P, Seg, font_dir_from_args, hash_pixels, load_fonts, measure, segment_count,
    settings_scene, write_png,
};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path, PathBuilder,
    Pixmap, Point, Shader, SpreadMode, Stroke, Transform,
};

enum Prepared {
    Fill(Path, Paint<'static>),
    Stroke(Path, Paint<'static>, Stroke),
}

fn color(c: spike_common::Rgba) -> Color {
    Color::from_rgba8(c.0, c.1, c.2, c.3)
}

fn path(segs: &[Seg]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    for s in segs {
        match *s {
            Seg::Move(x, y) => pb.move_to(x, y),
            Seg::Line(x, y) => pb.line_to(x, y),
            Seg::Quad(a, b, x, y) => pb.quad_to(a, b, x, y),
            Seg::Cubic(a, b, c, d, x, y) => pb.cubic_to(a, b, c, d, x, y),
            Seg::Close => pb.close(),
        }
    }
    pb.finish()
}

fn prepare(cmds: &[Cmd]) -> Vec<Prepared> {
    cmds.iter()
        .filter_map(|cmd| match cmd {
            Cmd::Fill { path: segs, paint } => {
                let mut p = Paint::default();
                p.anti_alias = true;
                match paint {
                    P::Solid(c) => p.set_color(color(*c)),
                    P::Linear {
                        x0,
                        y0,
                        x1,
                        y1,
                        from,
                        to,
                    } => {
                        p.shader = LinearGradient::new(
                            Point::from_xy(*x0, *y0),
                            Point::from_xy(*x1, *y1),
                            vec![
                                GradientStop::new(0.0, color(*from)),
                                GradientStop::new(1.0, color(*to)),
                            ],
                            SpreadMode::Pad,
                            Transform::identity(),
                        )
                        .unwrap_or(Shader::SolidColor(color(*from)));
                    }
                }
                Some(Prepared::Fill(path(segs)?, p))
            }
            Cmd::Stroke {
                path: segs,
                width,
                color: c,
            } => {
                let mut p = Paint::default();
                p.anti_alias = true;
                p.set_color(color(*c));
                let stroke = Stroke {
                    width: *width,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                };
                Some(Prepared::Stroke(path(segs)?, p, stroke))
            }
        })
        .collect()
}

fn draw(pixmap: &mut Pixmap, prepared: &[Prepared]) {
    pixmap.fill(Color::TRANSPARENT);
    for p in prepared {
        match p {
            Prepared::Fill(path, paint) => {
                pixmap.fill_path(path, paint, FillRule::Winding, Transform::identity(), None)
            }
            Prepared::Stroke(path, paint, stroke) => {
                pixmap.stroke_path(path, paint, stroke, Transform::identity(), None)
            }
        }
    }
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
    let mut pixmap = Pixmap::new(scene.width, scene.height).expect("pixmap");

    let (stats, _) = measure(30, || {
        let prepared = prepare(&scene.cmds);
        draw(&mut pixmap, &prepared);
    });
    println!("build paths + render: {stats}");
    let prepared = prepare(&scene.cmds);
    let (stats, _) = measure(30, || draw(&mut pixmap, &prepared));
    println!("render only:          {stats}");

    let h1 = hash_pixels(pixmap.data());
    draw(&mut pixmap, &prepared);
    let h2 = hash_pixels(pixmap.data());
    println!("pixel hash {h1:016x} | repeatable {}", h1 == h2);

    let out = std::env::args()
        .nth(2)
        .unwrap_or_else(|| "out-tiny-skia.png".to_owned());
    let mut rgba = Vec::with_capacity(pixmap.data().len());
    for px in pixmap.pixels() {
        let c = px.demultiply();
        rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    write_png(std::path::Path::new(&out), scene.width, scene.height, &rgba);
    println!("wrote {out}");
}
