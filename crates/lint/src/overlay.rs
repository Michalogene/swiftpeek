//! Drawing findings over a screen: a tinted outline per finding and a small tag. The window
//! draws them on its own copy of the display list, so screenshots never contain them.

use swiftpeek_layout::{Point, Rect, Size};
use swiftpeek_render::{Color, DisplayList, Item, Paint, Shape};
use swiftpeek_text::{FontSpec, TextOptions, TextSystem};

use crate::{CONTRAST, Finding, OFFSCREEN, OVERLAP, SAFE_AREA, TEXT_TRUNCATED, TOUCH_TARGET};

/// Tag text size, in points.
const TAG_SIZE: f32 = 10.0;
/// Horizontal and vertical padding of a tag.
const TAG_PAD: (f32, f32) = (4.0, 1.5);

/// The color of a finding's code (iOS system colors, readable in both appearances).
#[must_use]
pub fn overlay_color(code: &str) -> Color {
    match code {
        c if c == TOUCH_TARGET => Color::rgb8(255, 149, 0, 1.0),
        c if c == SAFE_AREA => Color::rgb8(255, 59, 48, 1.0),
        c if c == OFFSCREEN => Color::rgb8(255, 45, 85, 1.0),
        c if c == CONTRAST => Color::rgb8(175, 82, 222, 1.0),
        c if c == TEXT_TRUNCATED => Color::rgb8(204, 153, 0, 1.0),
        c if c == OVERLAP => Color::rgb8(0, 122, 255, 1.0),
        _ => Color::rgb8(142, 142, 147, 1.0),
    }
}

/// Draws `findings` over `list` (in their order: later ones on top).
pub fn overlay(list: &mut DisplayList, findings: &[Finding], text: &mut TextSystem) {
    for f in findings {
        callout(list, f.rect, &f.tag, overlay_color(f.code), text);
    }
}

/// Draws one tinted outline of `rect` (moved inside the screen) with the chip `tag` above
/// it (none when empty): the HIG overlay's findings and the accessibility inspector's stops.
pub fn callout(list: &mut DisplayList, rect: Rect, tag: &str, color: Color, text: &mut TextSystem) {
    let screen = list.size;
    let spec = FontSpec {
        size: TAG_SIZE,
        weight: 600.0,
        ..FontSpec::default()
    };
    let r = clamp_rect(rect, screen);
    list.items.push(Item::Fill {
        shape: Shape::Rect(r),
        paint: Paint::Solid(color.with_opacity(0.14)),
    });
    list.items.push(Item::Stroke {
        shape: Shape::Rect(r),
        paint: Paint::Solid(color),
        width: 1.5,
    });
    if tag.is_empty() {
        return;
    }
    let l = text.layout(tag, &spec, TextOptions::default());
    let chip = Size::new(l.width + 2.0 * TAG_PAD.0, l.height + 2.0 * TAG_PAD.1);
    let x = r.x.min(screen.width - chip.width).max(0.0);
    let y = if r.y - chip.height >= 0.0 {
        r.y - chip.height
    } else {
        (r.y).min(screen.height - chip.height).max(0.0)
    };
    list.items.push(Item::Fill {
        shape: Shape::RoundedRect {
            rect: Rect::new(x, y, chip.width, chip.height),
            radius: chip.height / 2.0,
            continuous: true,
        },
        paint: Paint::Solid(color),
    });
    swiftpeek_runtime::bezel::push_text(
        &mut list.items,
        text,
        tag,
        &spec,
        TextOptions::default(),
        Point::new(x + TAG_PAD.0, y + TAG_PAD.1),
        Color::WHITE,
    );
}

/// `r` moved inside the screen where it sticks out (an offscreen view is outlined at the
/// edge it went past), at least 2 pt in each direction.
fn clamp_rect(r: Rect, screen: Size) -> Rect {
    let w = r.width.clamp(2.0, screen.width.max(2.0));
    let h = r.height.clamp(2.0, screen.height.max(2.0));
    let x = r.x.clamp(0.0, (screen.width - w).max(0.0));
    let y = r.y.clamp(0.0, (screen.height - h).max(0.0));
    Rect::new(x, y, w, h)
}
