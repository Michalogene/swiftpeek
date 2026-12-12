//! System chrome drawn over the content (the `ios18` look): status bar (time, signal,
//! battery), Dynamic Island and home indicator, from the device profile. SwiftPeek draws
//! them itself — no Apple artwork (ARCHITECTURE §8).

use swiftpeek_devices::{DeviceProfile, HomeAffordance, TopCutout};
use swiftpeek_render::{Color, Glyph, GlyphRun, Item, Paint, Rect, Shape};
use swiftpeek_text::{FontSpec, TextOptions, TextSystem};

use crate::style::Scheme;

fn rect(r: swiftpeek_devices::Rect) -> Rect {
    Rect::new(r.x, r.y, r.width, r.height)
}

/// Appends the chrome of `device` to `items`.
pub(crate) fn draw(
    device: &DeviceProfile,
    scheme: Scheme,
    text: &mut TextSystem,
    items: &mut Vec<Item>,
) {
    let fg = match scheme {
        Scheme::Light => Color::BLACK,
        Scheme::Dark => Color::WHITE,
    };
    let width = device.screen.width;
    let bar = device.status_bar_height;
    // Status bar content is centred on the island (or in the bar) vertically.
    let (center_y, left_x, right_x) = match device.top_cutout {
        TopCutout::DynamicIsland { frame, .. } => {
            let f = rect(frame);
            (f.y + f.height / 2.0, f.x / 2.0, (f.max_x() + width) / 2.0)
        }
        TopCutout::None => (bar / 2.0, width / 2.0, width - 30.0),
    };
    // Time.
    let spec = FontSpec {
        size: if bar > 30.0 { 17.0 } else { 12.0 },
        weight: 600.0,
        tracking: -0.43,
        line_height: None,
        ..FontSpec::default()
    };
    let l = text.layout("9:41", &spec, TextOptions::default());
    let ox = left_x - l.width / 2.0;
    let oy = center_y - l.height / 2.0;
    for run in &l.runs {
        items.push(Item::Glyphs {
            run: GlyphRun {
                font: run.font.clone(),
                size: run.size,
                coords: run.coords.clone(),
                skew: run.skew,
                glyphs: run
                    .glyphs
                    .iter()
                    .map(|g| Glyph {
                        id: g.id,
                        x: ox + g.x,
                        y: oy + g.y,
                    })
                    .collect(),
            },
            paint: Paint::Solid(fg),
        });
    }
    // Battery (right) and signal bars (left of it).
    let k = if bar > 30.0 { 1.0 } else { 0.8 };
    let bw = 25.0 * k;
    let bh = 12.0 * k;
    let bx = right_x + 10.0 * k - bw / 2.0;
    let by = center_y - bh / 2.0;
    items.push(Item::Stroke {
        shape: Shape::RoundedRect {
            rect: Rect::new(bx, by, bw, bh),
            radius: 3.5 * k,
            continuous: true,
        },
        paint: Paint::Solid(fg.with_opacity(0.4)),
        width: 1.0,
    });
    items.push(Item::Fill {
        shape: Shape::RoundedRect {
            rect: Rect::new(bx + 2.0, by + 2.0, bw - 4.0, bh - 4.0),
            radius: 2.0 * k,
            continuous: true,
        },
        paint: Paint::Solid(fg),
    });
    items.push(Item::Fill {
        shape: Shape::RoundedRect {
            rect: Rect::new(bx + bw + 1.0, center_y - 2.0 * k, 1.5 * k, 4.0 * k),
            radius: 0.75 * k,
            continuous: false,
        },
        paint: Paint::Solid(fg.with_opacity(0.4)),
    });
    let sx = bx - 30.0 * k;
    for i in 0..4u8 {
        let h = (3.5 + f32::from(i) * 2.5) * k;
        items.push(Item::Fill {
            shape: Shape::RoundedRect {
                rect: Rect::new(sx + f32::from(i) * 4.5 * k, by + bh - h, 3.0 * k, h),
                radius: 1.0 * k,
                continuous: false,
            },
            paint: Paint::Solid(fg),
        });
    }
    if let TopCutout::DynamicIsland { frame, .. } = device.top_cutout {
        let f = rect(frame);
        items.push(Item::Fill {
            shape: Shape::RoundedRect {
                rect: f,
                radius: f.height / 2.0,
                continuous: false,
            },
            paint: Paint::Solid(Color::BLACK),
        });
    }
    if let HomeAffordance::HomeIndicator { frame, .. } = device.home {
        let f = rect(frame);
        items.push(Item::Fill {
            shape: Shape::RoundedRect {
                rect: f,
                radius: f.height / 2.0,
                continuous: false,
            },
            paint: Paint::Solid(fg),
        });
    }
}
