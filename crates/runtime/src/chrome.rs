//! System chrome drawn over the content (the `ios18` look): status bar (time, signal,
//! battery), Dynamic Island or notch and home indicator, from the device profile. SwiftPeek
//! draws them itself — no Apple artwork (ARCHITECTURE §8). In landscape iPhones hide the
//! status bar; the cutout is on the left edge.

use swiftpeek_devices::{DeviceProfile, HomeAffordance, TopCutout};
use swiftpeek_render::{Color, Effect, Glyph, GlyphRun, Item, Paint, Rect, Shape};
use swiftpeek_text::{FontSpec, TextOptions, TextSystem};

fn rect(r: swiftpeek_devices::Rect) -> Rect {
    Rect::new(r.x, r.y, r.width, r.height)
}

/// What the program hides of the system chrome.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Hidden {
    /// The status bar.
    pub(crate) status: bool,
    /// The home indicator.
    pub(crate) home: bool,
}

/// Appends the chrome of `device` to `items`.
pub(crate) fn draw(
    device: &DeviceProfile,
    hidden: Hidden,
    text: &mut TextSystem,
    items: &mut Vec<Item>,
) {
    if device.status_bar_height > 0.0 && !hidden.status {
        status_bar(device, text, items);
    }
    match device.top_cutout {
        TopCutout::DynamicIsland { frame, .. } => {
            let f = rect(frame);
            items.push(Item::Fill {
                shape: Shape::RoundedRect {
                    rect: f,
                    radius: f.width.min(f.height) / 2.0,
                    continuous: false,
                },
                paint: Paint::Solid(Color::BLACK),
            });
        }
        TopCutout::Notch { frame, .. } => {
            // Only the inner corners are rounded: the shape runs past the screen edge.
            let f = rect(frame);
            let grown = if device.is_landscape() {
                Rect::new(f.x - NOTCH_RADIUS, f.y, f.width + NOTCH_RADIUS, f.height)
            } else {
                Rect::new(f.x, f.y - NOTCH_RADIUS, f.width, f.height + NOTCH_RADIUS)
            };
            items.push(Item::Fill {
                shape: Shape::RoundedRect {
                    rect: grown,
                    radius: NOTCH_RADIUS,
                    continuous: true,
                },
                paint: Paint::Solid(Color::BLACK),
            });
        }
        TopCutout::None => {}
    }
    if let HomeAffordance::HomeIndicator { frame, .. } = device.home
        && !hidden.home
    {
        let f = rect(frame);
        items.push(Item::PushEffect(Effect::Contrast {
            area: f,
            light: INDICATOR,
        }));
        items.push(Item::Fill {
            shape: Shape::RoundedRect {
                rect: f,
                radius: f.height / 2.0,
                continuous: false,
            },
            paint: Paint::Solid(Color::BLACK),
        });
        items.push(Item::Pop);
    }
}

/// The home indicator over something dark, whatever it is (iOS 18.6 Simulator).
const INDICATOR: Color = Color::rgba(0.3, 0.3, 0.3, 1.0);

/// Corner radius of the lower corners of a notch. **Estimated**.
const NOTCH_RADIUS: f32 = 20.0;

/// The time, signal bars and battery, on both sides of the cutout. Each side is black or white
/// after what is under it, whatever the appearance: `UIStatusBarStyle.default` since iOS 17.
fn status_bar(device: &DeviceProfile, text: &mut TextSystem, items: &mut Vec<Item>) {
    let fg = Color::BLACK;
    let width = device.screen.width;
    let bar = device.status_bar_height;
    // Status bar content is centred on the island (or in the bar) vertically.
    let (center_y, left_x, right_x) = match device.top_cutout {
        TopCutout::DynamicIsland { frame, .. } => {
            let f = rect(frame);
            (f.y + f.height / 2.0, f.x / 2.0, (f.max_x() + width) / 2.0)
        }
        // The status bar of notched phones is centred in the bar beside the notch.
        TopCutout::Notch { frame, .. } => {
            let f = rect(frame);
            (bar / 2.0, f.x / 2.0, (f.max_x() + width) / 2.0)
        }
        TopCutout::None => (bar / 2.0, width / 2.0, width - 30.0),
    };
    // Time.
    let spec = FontSpec {
        size: if bar > 30.0 { 17.0 } else { 12.0 },
        weight: 600.0,
        tracking: -0.43,
        line_height: None,
        line_spacing: 0.0,
        ..FontSpec::default()
    };
    let l = text.layout("9:41", &spec, TextOptions::default());
    let ox = left_x - l.width / 2.0;
    let oy = center_y - l.height / 2.0;
    let area = Rect::new(ox, oy, l.width, l.height);
    items.push(Item::PushEffect(Effect::Contrast {
        area,
        light: Color::WHITE,
    }));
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
    items.push(Item::Pop);
    // Battery (right) and signal bars (left of it).
    let k = if bar > 30.0 { 1.0 } else { 0.8 };
    let bw = 25.0 * k;
    let bh = 12.0 * k;
    let bx = right_x + 10.0 * k - bw / 2.0;
    let by = center_y - bh / 2.0;
    let sx = bx - 30.0 * k;
    let area = Rect::new(sx, by, bx + bw - sx, bh);
    items.push(Item::PushEffect(Effect::Contrast {
        area,
        light: Color::WHITE,
    }));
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
    items.push(Item::Pop);
}
