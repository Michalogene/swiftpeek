//! What the window draws over the device, never in screenshots: the name of the toolbar button
//! under the mouse, short messages ("Screenshot copied") and the disc that shows where the
//! screen is touched while the left button is held.
//!
//! Everything here is pure: pictures are made from numbers and composed into the window's
//! pixels (BGRA, premultiplied) inside an [`Area`].

use std::cell::RefCell;

use swiftpeek_render::{
    Color, DisplayList, Frame, Glyph, GlyphRun, Item, Paint, Rect, Shape, Size,
};
use swiftpeek_text::{FontSpec, TextOptions, TextSystem};

/// Radius of the touch disc, in points: about a fingertip.
const TOUCH_RADIUS: f32 = 22.0;
/// Text size, height and side padding of a label, in points at 100 % zoom.
const LABEL_TEXT: f32 = 12.0;
const LABEL_HEIGHT: f32 = 24.0;
const LABEL_PADDING: f32 = 11.0;
/// Room around a label for its shadow, in points at 100 % zoom.
const LABEL_MARGIN: f32 = 6.0;
/// Space between the name of a button and its shortcut, and after the icon of a message.
const LABEL_GAP: f32 = 7.0;

/// A rectangle of window pixels (`x1` / `y1` excluded).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Area {
    pub(crate) x0: i32,
    pub(crate) y0: i32,
    pub(crate) x1: i32,
    pub(crate) y1: i32,
}

impl Area {
    pub(crate) fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        let side = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);
        Self {
            x0: x,
            y0: y,
            x1: x.saturating_add(side(width)),
            y1: y.saturating_add(side(height)),
        }
    }

    pub(crate) fn intersection(self, o: Self) -> Option<Self> {
        let r = Self {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        };
        (r.x0 < r.x1 && r.y0 < r.y1).then_some(r)
    }

    /// The smallest area holding both.
    pub(crate) fn union(self, o: Self) -> Self {
        Self {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }
}

/// The window's pixels: BGRA, premultiplied, rows of `width` pixels.
#[derive(Debug)]
pub(crate) struct Canvas<'a> {
    pub(crate) pixels: &'a mut [u8],
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl Canvas<'_> {
    pub(crate) fn area(&self) -> Area {
        Area::new(0, 0, self.width, self.height)
    }

    /// Fills `area` with black of this opacity.
    pub(crate) fn clear(&mut self, area: Area, alpha: u8) {
        self.rows(area, |_, row| {
            for p in row {
                *p = [0, 0, 0, alpha];
            }
        });
    }

    /// Composes `src` (straight RGBA, rows of `width` pixels) with its corner at `(x, y)` over
    /// the pixels of `clip`.
    pub(crate) fn draw(&mut self, src: &[u8], width: u32, height: u32, at: (i32, i32), clip: Area) {
        let Some(area) = Area::new(at.0, at.1, width, height).intersection(clip) else {
            return;
        };
        let Some(area) = area.intersection(self.area()) else {
            return;
        };
        let skip = usize::try_from(area.x0 - at.0).unwrap_or(0);
        self.rows(area, |y, row| {
            let from = usize::try_from(y - at.1).unwrap_or(0) * width as usize + skip;
            let Some(src) = src.get(from * 4..(from + row.len()) * 4) else {
                return;
            };
            for (d, s) in row.iter_mut().zip(src.as_chunks::<4>().0) {
                let [r, g, b, a] = *s;
                match a {
                    0 => {}
                    255 => *d = [b, g, r, 255],
                    _ => {
                        let a = u16::from(a);
                        let over = |s: u8, d: u8| {
                            let v = (u16::from(s) * a + 127) / 255
                                + (u16::from(d) * (255 - a) + 127) / 255;
                            u8::try_from(v).unwrap_or(u8::MAX)
                        };
                        *d = [over(b, d[0]), over(g, d[1]), over(r, d[2]), over(255, d[3])];
                    }
                }
            }
        });
    }

    /// Runs `f` on the part of each row in `area`.
    fn rows(&mut self, area: Area, mut f: impl FnMut(i32, &mut [[u8; 4]])) {
        let Some(a) = area.intersection(self.area()) else {
            return;
        };
        let (width, pixels) = (self.width as usize, self.pixels.as_chunks_mut::<4>().0);
        let index = |v: i32| usize::try_from(v).unwrap_or(0);
        for y in a.y0..a.y1 {
            let row = index(y) * width;
            if let Some(r) = pixels.get_mut(row + index(a.x0)..row + index(a.x1)) {
                f(y, r);
            }
        }
    }
}

/// A picture and the pixel of the window where its corner goes.
#[derive(Debug, Clone)]
pub(crate) struct Sprite {
    pub(crate) frame: Frame,
    pub(crate) at: (i32, i32),
}

impl Sprite {
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, clip: Area) {
        let f = &self.frame;
        canvas.draw(&f.rgba, f.width, f.height, self.at, clip);
    }
}

/// The touch disc at `scale` pixels per point: grey glass in a light ring, which shows on light
/// and dark screens.
pub(crate) fn touch_disc(scale: f32) -> Frame {
    let side = 2.0 * TOUCH_RADIUS + 2.0;
    let disc = |d: f32| Shape::Ellipse(Rect::new(d, d, side - 2.0 * d, side - 2.0 * d));
    let list = DisplayList {
        size: Size::new(side, side),
        background: Color::rgb8(0, 0, 0, 0.0),
        items: vec![
            Item::Fill {
                shape: disc(1.0),
                paint: Paint::Solid(Color::rgb8(0x7c, 0x7c, 0x84, 0.34)),
            },
            Item::Stroke {
                shape: disc(1.0),
                paint: Paint::Solid(Color::rgb8(0, 0, 0, 0.16)),
                width: 1.0,
            },
            Item::Stroke {
                shape: disc(2.2),
                paint: Paint::Solid(Color::rgb8(0xff, 0xff, 0xff, 0.7)),
                width: 1.4,
            },
        ],
    };
    swiftpeek_render::rasterize(&list, scale)
}

/// `disc` centred on a pixel of the window.
pub(crate) fn centred(disc: &Frame, center: (i32, i32)) -> Area {
    let half = |v: u32| i32::try_from(v / 2).unwrap_or(0);
    Area::new(
        center.0 - half(disc.width),
        center.1 - half(disc.height),
        disc.width,
        disc.height,
    )
}

/// What a label says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Label {
    /// A symbol before the text.
    pub(crate) icon: Option<&'static str>,
    pub(crate) text: &'static str,
    /// A keyboard shortcut, dimmed after the text (may be empty).
    pub(crate) shortcut: &'static str,
}

/// A line of text laid out at [`LABEL_TEXT`] points.
#[derive(Clone)]
struct Line {
    runs: Vec<GlyphRun>,
    width: f32,
    height: f32,
}

thread_local! {
    /// The lines drawn so far: a few short strings. The text system they were laid out with is
    /// not kept.
    static LINES: RefCell<Vec<(&'static str, Line)>> = const { RefCell::new(Vec::new()) };
}

fn line(s: &'static str) -> Line {
    LINES.with(|c| {
        let mut lines = c.borrow_mut();
        if let Some((_, l)) = lines.iter().find(|(t, _)| *t == s) {
            return l.clone();
        }
        let spec = FontSpec {
            size: LABEL_TEXT,
            weight: 500.0,
            ..FontSpec::default()
        };
        let laid = TextSystem::new().layout(s, &spec, TextOptions::default());
        let l = Line {
            width: laid.width,
            height: laid.height,
            runs: laid
                .runs
                .iter()
                .map(|r| GlyphRun {
                    font: r.font.clone(),
                    size: r.size,
                    coords: r.coords.clone(),
                    skew: r.skew,
                    color: r.color,
                    glyphs: r
                        .glyphs
                        .iter()
                        .map(|g| Glyph {
                            id: g.id,
                            x: g.x,
                            y: g.y,
                        })
                        .collect(),
                })
                .collect(),
        };
        lines.push((s, l.clone()));
        l
    })
}

/// `label` in a dark pill centred on `center` (points), its top at `top`, moved to stay inside a
/// window `width` points wide. `zoom` is the zoom of the window: when it is small, the text is
/// drawn larger so that it stays readable.
pub(crate) fn label(
    label: Label,
    center: f32,
    top: f32,
    width: f32,
    zoom: f32,
    scale: f32,
) -> Sprite {
    let k = if zoom > 0.0 {
        (1.0 / zoom).clamp(1.0, 1.7)
    } else {
        1.0
    };
    let icon = label.icon.map(|_| LABEL_TEXT + 2.0);
    let text = line(label.text);
    let shortcut = (!label.shortcut.is_empty()).then(|| line(label.shortcut));
    let inner = icon.map_or(0.0, |w| w + LABEL_GAP)
        + text.width
        + shortcut.as_ref().map_or(0.0, |s| LABEL_GAP + s.width);
    let pill = Rect::new(
        LABEL_MARGIN * k,
        LABEL_MARGIN * k,
        (inner + 2.0 * LABEL_PADDING) * k,
        LABEL_HEIGHT * k,
    );
    let mut items = vec![
        Item::Shadow {
            rect: Rect::new(pill.x, pill.y + k, pill.width, pill.height),
            radius: pill.height / 2.0,
            blur: 5.0 * k,
            color: Color::rgb8(0, 0, 0, 0.3),
        },
        Item::Fill {
            shape: Shape::RoundedRect {
                rect: pill,
                radius: pill.height / 2.0,
                continuous: true,
            },
            paint: Paint::Solid(Color::rgb8(0x1c, 0x1c, 0x1e, 0.96)),
        },
    ];
    let mut x = pill.x + LABEL_PADDING * k;
    if let (Some(name), Some(side)) = (label.icon, icon) {
        let r = Rect::new(
            x,
            pill.y + (pill.height - side * k) / 2.0,
            side * k,
            side * k,
        );
        crate::window::symbol(&mut items, name, r, Color::rgb8(0x30, 0xd1, 0x58, 1.0));
        x += (side + LABEL_GAP) * k;
    }
    let mut write = |l: Line, x: f32, color: Color| {
        let y = pill.y + (pill.height - l.height * k) / 2.0;
        items.extend(l.runs.into_iter().map(|mut run| {
            run.size *= k;
            for g in &mut run.glyphs {
                (g.x, g.y) = (x + g.x * k, y + g.y * k);
            }
            Item::Glyphs {
                run,
                paint: Paint::Solid(color),
            }
        }));
    };
    let advance = (text.width + LABEL_GAP) * k;
    write(text, x, Color::WHITE);
    if let Some(s) = shortcut {
        write(s, x + advance, Color::rgb8(0xff, 0xff, 0xff, 0.55));
    }
    let size = Size::new(pill.width + 2.0 * pill.x, pill.height + 2.0 * pill.y);
    let left = (center - size.width / 2.0).min(width - size.width).max(0.0);
    let frame = swiftpeek_render::rasterize(
        &DisplayList {
            size,
            background: Color::rgb8(0, 0, 0, 0.0),
            items,
        },
        scale,
    );
    let at = |pt: f32| (pt * scale).round() as i32;
    Sprite {
        frame,
        at: (at(left), at(top - pill.y)),
    }
}
