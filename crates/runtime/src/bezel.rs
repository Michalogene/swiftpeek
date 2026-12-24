//! The device frame drawn around a screen (window chrome and `screenshot {frame: true}`), the
//! last-good-render banner and the empty screen of the window (ARCHITECTURE §4.9, ADR-0012).
//!
//! SwiftPeek draws a generic phone from the public dimensions of the device profile: a satin
//! metal band with side buttons and antenna lines, black glass, the camera in the cutout and, on
//! home-button devices, chins with a home button. The metal and the glass are shaded by
//! [`crate::chassis`]; no Apple artwork is used (ARCHITECTURE §8). A landscape device is the
//! portrait one turned a quarter counter-clockwise (the top of the phone on the left), under the
//! same light.

use swiftpeek_devices::{DeviceProfile, HomeAffordance, TopCutout};
use swiftpeek_layout::{Rect, Size};
use swiftpeek_render::{
    Affine, Color, DisplayList, Frame, Glyph, GlyphRun, Item, Paint, Point, Shape, Stop,
};
use swiftpeek_text::{FontSpec, TextAlign, TextOptions, TextSystem};

use crate::chassis::{self, Body, Button};
use crate::style::Scheme;

/// Room around the body for the shadow and the side buttons, in points.
const MARGIN: f32 = 32.0;
/// Width of the metal seen from the front, in points. With the border it makes the 14.5 pt that
/// the published width of an iPhone 16 Pro leaves on each side of its display.
const BAND: f32 = 6.5;
/// Black border around the screen of edge-to-edge devices, in points.
const BORDER: f32 = 8.0;
/// Side border and chins of home-button devices, in points.
const SE_SIDE: f32 = 16.0;
const SE_CHIN: f32 = 74.0;

/// Where things are in a framed device, in points from the top-left corner of the image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BezelGeometry {
    /// Size of the whole image (body, buttons and shadow margin).
    pub size: Size,
    /// The phone body (metal band included).
    pub body: Rect,
    /// Corner radius of the body.
    pub body_radius: f32,
    /// The screen.
    pub screen: Rect,
}

/// The frame geometry of `device`.
#[must_use]
pub fn geometry(device: &DeviceProfile) -> BezelGeometry {
    let g = upright_geometry(device);
    if device.is_landscape() {
        let width = g.size.width;
        BezelGeometry {
            size: Size::new(g.size.height, g.size.width),
            body: turn(g.body, width),
            body_radius: g.body_radius,
            screen: turn(g.screen, width),
        }
    } else {
        g
    }
}

/// A rectangle of an upright image `width` points wide, turned with the phone.
fn turn(r: Rect, width: f32) -> Rect {
    Rect::new(r.y, width - r.x - r.width, r.height, r.width)
}

fn turn_point(p: Point, width: f32) -> Point {
    Point::new(p.y, width - p.x)
}

/// The frame geometry of `device` held upright.
fn upright_geometry(device: &DeviceProfile) -> BezelGeometry {
    let (w, h) = if device.is_landscape() {
        (device.screen.height, device.screen.width)
    } else {
        (device.screen.width, device.screen.height)
    };
    let (side, top, bottom, radius) = match device.home {
        HomeAffordance::HomeButton => (SE_SIDE, SE_CHIN, SE_CHIN, 54.0),
        HomeAffordance::HomeIndicator { .. } => (
            BORDER,
            BORDER,
            BORDER,
            device.display_corner_radius + BORDER + BAND,
        ),
    };
    let body = Rect::new(
        MARGIN,
        MARGIN,
        w + 2.0 * (side + BAND),
        h + top + bottom + 2.0 * BAND,
    );
    BezelGeometry {
        size: Size::new(body.width + 2.0 * MARGIN, body.height + 2.0 * MARGIN),
        body,
        body_radius: radius,
        screen: Rect::new(MARGIN + BAND + side, MARGIN + BAND + top, w, h),
    }
}

/// Pixel offset of the screen in a frame rendered at `scale` (screens are pasted on the
/// pixel grid, never resampled).
#[must_use]
pub fn screen_origin_px(device: &DeviceProfile, scale: f32) -> (u32, u32) {
    let g = geometry(device);
    (px(g.screen.x, scale), px(g.screen.y, scale))
}

fn px(pt: f32, scale: f32) -> u32 {
    let v = (pt * scale).round();
    if v.is_finite() && v > 0.0 {
        v as u32
    } else {
        0
    }
}

/// Pixels of an image `pt` points long, as the rasterizer counts them.
fn px_up(pt: f32, scale: f32) -> u32 {
    (pt * scale)
        .ceil()
        .clamp(1.0, swiftpeek_render::MAX_FRAME_SIDE as f32) as u32
}

/// `screen` (a frame of `device`'s screen rendered at `scale`) inside a drawn device frame,
/// on a transparent background with a soft shadow.
#[must_use]
pub fn framed(screen: &Frame, device: &'static DeviceProfile, scale: f32) -> Frame {
    Bezel::new(device, scale).around(screen)
}

/// The device frame of one device at one scale, drawn once: a window puts it around every
/// picture of its screen. Only what is around the screen is kept, a few hundred kilobytes.
#[derive(Debug, Clone)]
pub struct Bezel {
    device: &'static DeviceProfile,
    scale: f32,
    width: usize,
    /// Pixel offset of the screen.
    origin: (usize, usize),
    rows: Vec<Row>,
    /// Opacity of the shadow, row after row: before the body, then after it.
    shadow: Vec<u8>,
    /// The pixels between the shadow and the screen, row after row, with how much of each the
    /// screen covers (0–255: the smooth edge of its corners).
    around: Vec<([u8; 4], u8)>,
    /// The hardware in front of the display and the pixel of the screen where it goes.
    cutout: Option<(Frame, u32, u32)>,
}

/// Where the parts of a row of a [`Bezel`] end, from left to right: shadow, body, screen, body,
/// shadow. A row that does not cross the screen has no second half.
#[derive(Debug, Clone, Copy)]
struct Row {
    shadow: usize,
    /// The pixels from here to `screen_end` are covered by the screen entirely.
    screen: usize,
    screen_end: usize,
    shadow_again: usize,
}

impl Row {
    fn of(body: &[[u8; 4]], mask: &[[u8; 4]]) -> Self {
        let width = body.len();
        // The rounded screen is one run of pixels in every row.
        let full = |m: &[u8; 4]| m[3] == 255;
        let screen = mask.iter().position(full).unwrap_or(width);
        let screen_end = mask.iter().rposition(full).map_or(width, |i| i + 1);
        let drawn = |(b, m): (&[u8; 4], &[u8; 4])| b[..3] != [0; 3] || m[3] > 0;
        let shadow = body.iter().zip(mask).position(drawn).unwrap_or(width);
        let last = body.iter().zip(mask).rposition(drawn);
        Self {
            shadow: shadow.min(screen),
            screen,
            screen_end,
            shadow_again: last.map_or(width, |i| i + 1).max(screen_end),
        }
    }
}

impl Bezel {
    /// Draws the frame of `device` at `scale` pixels per point.
    #[must_use]
    pub fn new(device: &'static DeviceProfile, scale: f32) -> Self {
        let g = geometry(device);
        let asked = scale;
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let (ox, oy) = screen_origin_px(device, scale);
        // The screen rectangle snapped to the pixel grid, in points.
        let pixels = |pt: f32| (pt * scale).ceil() / scale;
        let screen_rect = Rect::new(
            ox as f32 / scale,
            oy as f32 / scale,
            pixels(device.screen.width),
            pixels(device.screen.height),
        );
        let picture = |items: Vec<Item>| {
            let list = DisplayList {
                size: g.size,
                background: Color::CLEAR,
                items,
            };
            swiftpeek_render::rasterize(&list, scale)
        };
        let (width, height) = (px_up(g.size.width, scale), px_up(g.size.height, scale));
        let mut body = chassis::draw(width, height, &phone(device), scale);
        if matches!(device.home, HomeAffordance::HomeButton) {
            overlay(&mut body, &picture(home_button_front(device)));
        }
        // Coverage of the screen's rounded corners.
        let mask = swiftpeek_render::rasterize(
            &DisplayList {
                size: g.size,
                background: Color::rgb8(0, 0, 0, 0.0),
                items: vec![Item::Fill {
                    shape: screen_shape(device, screen_rect),
                    paint: Paint::Solid(Color::WHITE),
                }],
            },
            scale,
        );
        let width = body.width as usize;
        let mut rows = Vec::with_capacity(body.height as usize);
        let (mut shadow, mut around) = (Vec::new(), Vec::new());
        let lines = body.rgba.chunks_exact((width * 4).max(1));
        for (body, mask) in lines.zip(mask.rgba.chunks_exact((width * 4).max(1))) {
            let (body, mask) = (body.as_chunks::<4>().0, mask.as_chunks::<4>().0);
            let row = Row::of(body, mask);
            for (x, (b, m)) in body.iter().zip(mask).enumerate() {
                if x < row.shadow || x >= row.shadow_again {
                    shadow.push(b[3]);
                } else if x < row.screen || x >= row.screen_end {
                    around.push((*b, m[3]));
                }
            }
            rows.push(row);
        }
        shadow.shrink_to_fit();
        around.shrink_to_fit();
        Self {
            device,
            scale: asked,
            width,
            origin: (ox as usize, oy as usize),
            rows,
            shadow,
            around,
            cutout: cutout(device, scale),
        }
    }

    /// `true` when this is the frame of `device` at `scale`.
    #[must_use]
    pub fn is_for(&self, device: &DeviceProfile, scale: f32) -> bool {
        self.device.id == device.id
            && self.device.orientation == device.orientation
            && self.scale.to_bits() == scale.to_bits()
    }

    /// `screen` (a frame of the device's screen at the same scale) inside the device frame.
    #[must_use]
    pub fn around(&self, screen: &Frame) -> Frame {
        let (width, (ox, oy)) = (self.width, self.origin);
        let screen_row = (screen.width as usize * 4).max(1);
        let mut rgba = Vec::with_capacity(width * self.rows.len() * 4);
        let mut around = self.around.iter();
        let mut shadow = self.shadow.iter();
        for (y, row) in self.rows.iter().enumerate() {
            let source = y
                .checked_sub(oy)
                .and_then(|y| screen.rgba.chunks_exact(screen_row).nth(y))
                .map_or(&[][..], |row| row.as_chunks::<4>().0);
            let pixel = |x: usize| x.checked_sub(ox).and_then(|x| source.get(x));
            let mut edge = |xs: std::ops::Range<usize>, rgba: &mut Vec<u8>| {
                for (x, &(mut p, coverage)) in xs.zip(&mut around) {
                    if coverage > 0
                        && let Some(s) = pixel(x)
                    {
                        over(&mut p, *s, u32::from(coverage));
                    }
                    rgba.extend_from_slice(&p);
                }
            };
            let mut shade = |n: usize, rgba: &mut Vec<u8>| {
                rgba.extend(shadow.by_ref().take(n).flat_map(|a| [0, 0, 0, *a]));
            };
            shade(row.shadow, &mut rgba);
            edge(row.shadow..row.screen, &mut rgba);
            for x in row.screen..row.screen_end {
                let mut p = GLASS;
                if let Some(s) = pixel(x) {
                    if s[3] == 255 {
                        p = *s;
                    } else {
                        over(&mut p, *s, 255);
                    }
                }
                rgba.extend_from_slice(&p);
            }
            edge(row.screen_end..row.shadow_again, &mut rgba);
            shade(width - row.shadow_again, &mut rgba);
        }
        let mut frame = Frame {
            width: u32::try_from(width).unwrap_or(0),
            height: u32::try_from(self.rows.len()).unwrap_or(0),
            rgba,
        };
        if let Some((top, x, y)) = &self.cutout {
            let at = |o: usize, d: u32| u32::try_from(o).unwrap_or(0).saturating_add(d);
            blend_at(&mut frame, top, at(ox, *x), at(oy, *y));
        }
        frame
    }
}

/// The black glass around the screen (opaque).
const GLASS: [u8; 4] = [3, 3, 4, 255];

/// The hardware in front of the display, the island or notch and its camera, with the pixel of
/// the screen where it goes.
fn cutout(device: &DeviceProfile, scale: f32) -> Option<(Frame, u32, u32)> {
    let f = device.top_cutout.frame()?;
    let f = Rect::new(f.x, f.y, f.width, f.height);
    let (x, y) = ((f.x * scale).floor(), (f.y * scale).floor());
    let mut items = vec![Item::PushTransform(Affine::translate(
        -x / scale,
        -y / scale,
    ))];
    items.extend(crate::chrome::cutout(device));
    // The camera is at the right of the phone held upright, so at the top in landscape.
    let (thickness, inward) = match device.top_cutout {
        TopCutout::Notch { .. } => (f.width.min(f.height), 1.4),
        _ => (f.width.min(f.height), 0.5),
    };
    let center = if device.is_landscape() {
        Point::new(f.x + thickness / 2.0, f.y + thickness * inward)
    } else {
        Point::new(f.max_x() - thickness * inward, f.y + thickness / 2.0)
    };
    let disc = |center: Point, r: f32| {
        Shape::Ellipse(Rect::new(center.x - r, center.y - r, 2.0 * r, 2.0 * r))
    };
    items.push(Item::Fill {
        shape: disc(center, 5.6),
        paint: Paint::Radial {
            center,
            start_radius: 0.0,
            end_radius: 5.6,
            stops: vec![
                stop(0.0, 0x06, 0x08, 0x10, 1.0),
                stop(0.45, 0x16, 0x1d, 0x33, 1.0),
                stop(0.8, 0x0b, 0x0e, 0x18, 1.0),
                stop(1.0, 0x10, 0x11, 0x14, 1.0),
            ],
        },
    });
    items.push(Item::Fill {
        shape: disc(Point::new(center.x - 1.6, center.y - 1.6), 1.0),
        paint: Paint::Solid(Color::rgb8(0x9c, 0xb2, 0xe0, 0.45)),
    });
    items.push(Item::Pop);
    let list = DisplayList {
        size: Size::new(f.width + 1.0, f.height + 1.0),
        background: Color::rgb8(0, 0, 0, 0.0),
        items,
    };
    Some((
        swiftpeek_render::rasterize(&list, scale),
        x.max(0.0) as u32,
        y.max(0.0) as u32,
    ))
}

fn stop(offset: f32, r: u8, g: u8, b: u8, alpha: f32) -> Stop {
    Stop {
        offset,
        color: Color::rgb8(r, g, b, alpha),
    }
}

fn screen_shape(device: &DeviceProfile, r: Rect) -> Shape {
    if device.display_corner_radius > 0.0 {
        Shape::RoundedRect {
            rect: r,
            radius: device.display_corner_radius,
            continuous: true,
        }
    } else {
        Shape::Rect(r)
    }
}

/// How far the side buttons stand out of the body, in points.
const BUTTON: f32 = 2.9;

/// The metal and glass of `device`, in points of the image.
fn phone(device: &DeviceProfile) -> Body {
    let upright = upright_geometry(device);
    let b = upright.body;
    // Down the body, as parts of its height: action and volume on the left, side button on the
    // right. Position (left side or not, top, length).
    let places: [(bool, f32, f32); 4] = match device.home {
        HomeAffordance::HomeButton => [
            (true, 0.16, 0.045),
            (true, 0.25, 0.08),
            (true, 0.35, 0.08),
            (false, 0.25, 0.08),
        ],
        HomeAffordance::HomeIndicator { .. } => [
            (true, 0.176, 0.042),
            (true, 0.252, 0.072),
            (true, 0.342, 0.072),
            (false, 0.278, 0.112),
        ],
    };
    let mut buttons: Vec<Button> = places
        .iter()
        .map(|&(left, y, len)| Button {
            rect: Rect::new(
                if left { b.x - BUTTON } else { b.max_x() },
                b.y + y * b.height,
                BUTTON,
                len * b.height,
            ),
            out: Point::new(if left { -1.0 } else { 1.0 }, 0.0),
        })
        .collect();
    // The antenna lines are on both sides near the ends, and across the top and the bottom.
    let end = upright.body_radius * 1.42;
    let mut antennas = vec![
        Point::new(b.x, b.y + end),
        Point::new(b.max_x(), b.y + end),
        Point::new(b.x, b.max_y() - end),
        Point::new(b.max_x(), b.max_y() - end),
        Point::new(b.max_x() - end, b.y),
        Point::new(b.x + end, b.max_y()),
    ];
    if device.is_landscape() {
        let width = upright.size.width;
        for button in &mut buttons {
            button.rect = turn(button.rect, width);
            // A direction turns like a point, without the shift.
            button.out = Point::new(button.out.y, -button.out.x);
        }
        for at in &mut antennas {
            *at = turn_point(*at, width);
        }
    }
    let g = geometry(device);
    let (outline, radius, offset) = match device.home {
        HomeAffordance::HomeButton => (inset(g.body, BAND), g.body_radius - BAND, BAND),
        HomeAffordance::HomeIndicator { .. } => {
            (g.screen, device.display_corner_radius, BORDER + BAND)
        }
    };
    Body {
        outline,
        radius,
        offset,
        band: BAND,
        buttons,
        antennas,
    }
}

/// The earpiece, the front camera and the home button of the devices that have chins.
fn home_button_front(device: &DeviceProfile) -> Vec<Item> {
    let g = upright_geometry(device);
    let (b, screen) = (g.body, g.screen);
    let place = |r: Rect| {
        if device.is_landscape() {
            turn(r, g.size.width)
        } else {
            r
        }
    };
    let cx = b.x + b.width / 2.0;
    let speaker_y = (b.y + screen.y) / 2.0;
    let speaker = place(Rect::new(cx - 24.0, speaker_y - 3.0, 48.0, 6.0));
    let camera = place(Rect::new(cx - 44.0, speaker_y - 4.0, 8.0, 8.0));
    let (hy, r) = ((screen.max_y() + b.max_y()) / 2.0, 24.0);
    let home = place(Rect::new(cx - r, hy - r, 2.0 * r, 2.0 * r));
    // A polished ring around a shallow dish: lit from the top left like the rest.
    let ring = |near: f32, middle: f32, far: f32| Paint::Linear {
        start: Point::new(home.x, home.y),
        end: Point::new(home.max_x(), home.max_y()),
        stops: vec![
            stop(0.0, 0xd9, 0xd4, 0xcb, near),
            stop(0.45, 0xb0, 0xab, 0xa3, middle),
            stop(1.0, 0xe4, 0xdf, 0xd6, far),
        ],
    };
    vec![
        Item::Fill {
            shape: Shape::RoundedRect {
                rect: speaker,
                radius: 3.0,
                continuous: false,
            },
            paint: Paint::Linear {
                start: Point::new(speaker.x, speaker.y),
                end: Point::new(speaker.x, speaker.max_y()),
                stops: vec![
                    stop(0.0, 0x05, 0x05, 0x06, 1.0),
                    stop(0.7, 0x24, 0x24, 0x26, 1.0),
                    stop(1.0, 0x3a, 0x3a, 0x3c, 1.0),
                ],
            },
        },
        Item::Fill {
            shape: Shape::Ellipse(camera),
            paint: Paint::Solid(Color::rgb8(0x16, 0x1a, 0x28, 1.0)),
        },
        Item::Fill {
            shape: Shape::Ellipse(home),
            paint: Paint::Linear {
                start: Point::new(home.x, home.y),
                end: Point::new(home.max_x(), home.max_y()),
                stops: vec![
                    stop(0.0, 0x04, 0x04, 0x05, 1.0),
                    stop(1.0, 0x1b, 0x1b, 0x1d, 1.0),
                ],
            },
        },
        Item::Stroke {
            shape: Shape::Ellipse(home),
            paint: ring(0.42, 0.62, 0.95),
            width: 2.0,
        },
        Item::Stroke {
            shape: Shape::Ellipse(inset(home, 1.3)),
            paint: Paint::Solid(Color::rgb8(0, 0, 0, 0.55)),
            width: 0.8,
        },
    ]
}

fn inset(r: Rect, d: f32) -> Rect {
    Rect::new(r.x + d, r.y + d, r.width - 2.0 * d, r.height - 2.0 * d)
}

/// `src` (straight alpha) with extra coverage `m` (0–255) over `dst` (straight alpha).
pub(crate) fn over(dst: &mut [u8], src: [u8; 4], m: u32) {
    let sa = u32::from(src[3]) * m / 255;
    let da = u32::from(dst.get(3).copied().unwrap_or(0));
    let out_a = sa + da * (255 - sa) / 255;
    if out_a == 0 {
        return;
    }
    for (i, &s) in src.iter().take(3).enumerate() {
        if let Some(c) = dst.get_mut(i) {
            let num = u32::from(s) * sa + u32::from(*c) * da * (255 - sa) / 255;
            *c = u8::try_from(num / out_a).unwrap_or(u8::MAX);
        }
    }
    if let Some(a) = dst.get_mut(3) {
        *a = u8::try_from(out_a).unwrap_or(u8::MAX);
    }
}

/// Composites `top` (same size, straight alpha) over `dst`.
pub fn overlay(dst: &mut Frame, top: &Frame) {
    if dst.width == top.width && dst.height == top.height {
        blend_at(dst, top, 0, 0);
    }
}

/// Composites `top` (straight alpha) over `dst` at `(ox, oy)`.
fn blend_at(dst: &mut Frame, top: &Frame, ox: u32, oy: u32) {
    let (dst_row, top_row) = (dst.width as usize * 4, top.width as usize * 4);
    if dst_row == 0 || top_row == 0 {
        return;
    }
    let rows = dst.rgba.chunks_exact_mut(dst_row).skip(oy as usize);
    for (d, s) in rows.zip(top.rgba.chunks_exact(top_row)) {
        let d = d.as_chunks_mut::<4>().0.iter_mut().skip(ox as usize);
        for (d, s) in d.zip(s.as_chunks::<4>().0) {
            if s[3] > 0 {
                over(d, *s, 255);
            }
        }
    }
}

/// Appends glyph items for `text` laid out with `spec` / `options` at `origin`.
pub fn push_text(
    items: &mut Vec<Item>,
    text: &mut TextSystem,
    s: &str,
    spec: &FontSpec,
    options: TextOptions,
    origin: Point,
    color: Color,
) -> Size {
    let l = text.layout(s, spec, options);
    items.extend(crate::paint::badges(&l, origin, &Paint::Solid(color)));
    for run in &l.runs {
        items.push(Item::Glyphs {
            run: GlyphRun {
                font: run.font.clone(),
                size: run.size,
                coords: run.coords.clone(),
                skew: run.skew,
                color: run.color,
                glyphs: run
                    .glyphs
                    .iter()
                    .map(|g| Glyph {
                        id: g.id,
                        x: origin.x + g.x,
                        y: origin.y + g.y,
                    })
                    .collect(),
            },
            paint: Paint::Solid(color),
        });
    }
    Size::new(l.width, l.height)
}

/// Draws the last-good-render banner over the top of a screen display list: the preview is
/// stale because the file has errors; `message` is the first one.
pub fn banner(
    list: &mut DisplayList,
    device: &DeviceProfile,
    message: &str,
    text: &mut TextSystem,
) {
    // Inside the safe area: in landscape it keeps clear of the rounded corners and the
    // cutout.
    let safe = device.safe_rect();
    let top = safe.y + 6.0;
    let width = safe.width - 24.0;
    let spec = FontSpec {
        size: 13.0,
        weight: 600.0,
        ..FontSpec::default()
    };
    let body = FontSpec {
        size: 12.0,
        ..FontSpec::default()
    };
    let options = TextOptions {
        max_width: Some(width - 24.0),
        line_limit: Some(3),
        align: TextAlign::Leading,
    };
    let title = "Showing the last good render";
    let t = text.layout(title, &spec, options);
    let m = text.layout(message, &body, options);
    let height = 10.0 + t.height + 2.0 + m.height + 10.0;
    let rect = Rect::new(safe.x + 12.0, top, width, height);
    list.items.push(Item::Shadow {
        rect: Rect::new(rect.x, rect.y + 2.0, rect.width, rect.height),
        radius: 14.0,
        blur: 10.0,
        color: Color::rgb8(0, 0, 0, 0.25),
    });
    list.items.push(Item::Fill {
        shape: Shape::RoundedRect {
            rect,
            radius: 14.0,
            continuous: true,
        },
        paint: Paint::Solid(Color::rgb8(0xff, 0xd6, 0x0a, 0.97)),
    });
    let ink = Color::rgb8(0x1c, 0x1c, 0x1e, 1.0);
    push_text(
        &mut list.items,
        text,
        title,
        &spec,
        options,
        Point::new(rect.x + 12.0, rect.y + 10.0),
        ink,
    );
    push_text(
        &mut list.items,
        text,
        message,
        &body,
        options,
        Point::new(rect.x + 12.0, rect.y + 12.0 + t.height),
        ink,
    );
}

/// A screen of `device` showing centred lines of text (the window before a preview is
/// open, or when the preview cannot be shown): a title then smaller lines.
#[must_use]
pub fn message_screen(
    device: &DeviceProfile,
    scheme: Scheme,
    title: &str,
    lines: &[&str],
    text: &mut TextSystem,
) -> DisplayList {
    let (bg, fg, dim) = match scheme {
        Scheme::Light => (
            Color::rgb8(0xf2, 0xf2, 0xf7, 1.0),
            Color::BLACK,
            Color::rgb8(0x3c, 0x3c, 0x43, 0.6),
        ),
        Scheme::Dark => (
            Color::BLACK,
            Color::WHITE,
            Color::rgb8(0xeb, 0xeb, 0xf5, 0.6),
        ),
    };
    let size = Size::new(device.screen.width, device.screen.height);
    let width = size.width - 48.0;
    let options = TextOptions {
        max_width: Some(width),
        line_limit: Some(6),
        align: TextAlign::Center,
    };
    let title_spec = FontSpec {
        size: 22.0,
        weight: 700.0,
        ..FontSpec::default()
    };
    let line_spec = FontSpec {
        size: 15.0,
        ..FontSpec::default()
    };
    let t = text.layout(title, &title_spec, options);
    let (th, tw) = (t.height, t.width);
    let ls: Vec<(f32, f32)> = lines
        .iter()
        .map(|l| {
            let m = text.layout(l, &line_spec, options);
            (m.height, m.width)
        })
        .collect();
    let total = th + ls.iter().map(|(h, _)| h + 10.0).sum::<f32>();
    let center = |w: f32| ((size.width - w) / 2.0).max(0.0);
    let mut y = (size.height - total) / 2.0;
    let mut items = Vec::new();
    push_text(
        &mut items,
        text,
        title,
        &title_spec,
        options,
        Point::new(center(tw), y),
        fg,
    );
    y += th + 10.0;
    for (l, (h, w)) in lines.iter().zip(&ls) {
        push_text(
            &mut items,
            text,
            l,
            &line_spec,
            options,
            Point::new(center(*w), y),
            dim,
        );
        y += h + 10.0;
    }
    DisplayList {
        size,
        background: bg,
        items,
    }
}
