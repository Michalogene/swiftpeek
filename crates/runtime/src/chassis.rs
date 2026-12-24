//! The metal and glass of the device frame, shaded pixel by pixel (ADR-0012 §4).
//!
//! Gradients and strokes look like a drawing whatever their colors, because nothing in them
//! depends on the shape. Here the band has a cross-section (a round edge, a polished chamfer, a
//! joint, then the curved edge of the glass), each pixel of it has a normal, and the normal
//! decides which part of a small photo studio the metal reflects: a large soft box on the left,
//! one above, a strip on the right, a floor. The boxes stand at a finite distance, so
//! reflections slide along the sides and turn around the corners as they do on an object. The
//! studio does not turn with the phone: in landscape the light still comes from the top left.
//!
//! The light changes slowly along the outline, so it is computed first for a few hundred places of
//! it ([`Lighting`]) and looked up for each pixel; brushing, joints and lines are added per pixel.
//!
//! Everything is `+ − × ÷ √` on `f32`, exact IEEE operations: the same pixels on every machine
//! (libm functions differ in the last bit, ADR-0008 §7).

use swiftpeek_layout::{Point, Rect};
use swiftpeek_render::{Frame, PathEl, uneven_outline};

/// The parts of a phone body, in points of the final image.
#[derive(Debug, Clone)]
pub(crate) struct Body {
    /// The outline everything is measured from: the display of edge-to-edge devices, so that
    /// the border has the same width all around, or the glass of the others.
    pub(crate) outline: Rect,
    /// Its corner radius (continuous corners).
    pub(crate) radius: f32,
    /// From the outline out to the silhouette.
    pub(crate) offset: f32,
    /// Width of the metal seen from the front.
    pub(crate) band: f32,
    /// The side buttons.
    pub(crate) buttons: Vec<Button>,
    /// The antenna lines: a point of the silhouette for each.
    pub(crate) antennas: Vec<Point>,
}

/// A side button: the part that stands out of the body, and the direction out of the body.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Button {
    pub(crate) rect: Rect,
    pub(crate) out: Point,
}

#[derive(Debug, Clone, Copy)]
struct V3 {
    x: f32,
    y: f32,
    z: f32,
}

/// Linear light, red green blue.
type Rgb = [f32; 3];

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

// ---------------------------------------------------------------------------------------------
// Distance to the outline
// ---------------------------------------------------------------------------------------------

/// A point of the corner curve with its normal and the length of the curve up to it, and the
/// piece that goes from it to the next one.
#[derive(Debug, Clone, Copy, Default)]
struct Knot {
    x: f32,
    y: f32,
    nx: f32,
    ny: f32,
    along: f32,
    /// To the next knot, and that vector divided by its squared length.
    to: (f32, f32),
    over: (f32, f32),
}

impl Knot {
    /// The nearest point of the piece: squared distance, position on the piece (0–1).
    fn nearest(&self, x: f32, y: f32) -> (f32, f32) {
        let (dx, dy) = (x - self.x, y - self.y);
        let t = (dx * self.over.0 + dy * self.over.1).clamp(0.0, 1.0);
        let (ex, ey) = (dx - self.to.0 * t, dy - self.to.1 * t);
        (ex * ex + ey * ey, t)
    }
}

/// Where a point is relative to the outline.
#[derive(Debug, Clone, Copy)]
struct Near {
    /// Distance to the outline, positive outside.
    distance: f32,
    /// The normal of the outline there, out of the body.
    normal: (f32, f32),
    /// Length along the outline from the middle of the nearest vertical side.
    along: f32,
    /// Which quarter of the outline, 0–3.
    quarter: usize,
    /// On a side, not in a corner.
    straight: bool,
}

/// The outline as a distance field. The four corners are the same curve: one is kept, for a
/// point folded into the lower right quarter.
#[derive(Debug)]
struct Outline {
    center: Point,
    half: (f32, f32),
    /// Where the corner curve leaves the sides, from the centre.
    start: (f32, f32),
    knots: Vec<Knot>,
    /// The knot to start looking from, by direction from `start`.
    hints: [usize; HINTS],
}

const HINTS: usize = 64;
/// Pieces of each curve of the corner.
const STEPS: u8 = 12;

impl Outline {
    fn new(rect: Rect, radius: f32) -> Self {
        let half = (rect.width / 2.0, rect.height / 2.0);
        let centered = Rect::new(-half.0, -half.1, rect.width, rect.height);
        let mut points: Vec<(f32, f32)> = Vec::new();
        let mut last = Point::new(0.0, 0.0);
        for el in uneven_outline(centered, [radius; 4], true) {
            match el {
                PathEl::MoveTo(p) | PathEl::LineTo(p) => {
                    points.push((p.x, p.y));
                    last = p;
                }
                PathEl::QuadTo(c, p) => {
                    for i in 1..=STEPS {
                        let t = f32::from(i) / f32::from(STEPS);
                        let (a, b, c2) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
                        points.push((
                            a * last.x + b * c.x + c2 * p.x,
                            a * last.y + b * c.y + c2 * p.y,
                        ));
                    }
                    last = p;
                }
                PathEl::CurveTo(c, d, p) => {
                    for i in 1..=STEPS {
                        let t = f32::from(i) / f32::from(STEPS);
                        let s = 1.0 - t;
                        let (k0, k1, k2, k3) =
                            (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
                        points.push((
                            k0 * last.x + k1 * c.x + k2 * d.x + k3 * p.x,
                            k0 * last.y + k1 * c.y + k2 * d.y + k3 * p.y,
                        ));
                    }
                    last = p;
                }
                PathEl::Close => {}
            }
        }
        // Down the right side, around the corner, along the bottom: `y − x` only grows.
        points.retain(|p| p.0 > 0.0 && p.1 > 0.0);
        points.sort_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)));
        points.dedup_by(|a, b| (a.0 - b.0).abs() + (a.1 - b.1).abs() < 0.02);
        if points.is_empty() {
            points.push(half);
        }
        let first = points.first().copied().unwrap_or(half);
        let end = points.last().copied().unwrap_or(half);
        let mut knots: Vec<Knot> = Vec::with_capacity(points.len());
        for (i, &(x, y)) in points.iter().enumerate() {
            let before = i.checked_sub(1).and_then(|i| points.get(i));
            let after = points.get(i + 1);
            let (nx, ny) = match (before, after) {
                (Some(a), Some(b)) => {
                    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                    let len = (dx * dx + dy * dy).sqrt().max(1e-6);
                    (dy / len, -dx / len)
                }
                (None, _) => (1.0, 0.0),
                (_, None) => (0.0, 1.0),
            };
            let along = knots.last().map_or(0.0, |k| {
                k.along + ((x - k.x) * (x - k.x) + (y - k.y) * (y - k.y)).sqrt()
            });
            let to = after.map_or((0.0, 0.0), |b| (b.0 - x, b.1 - y));
            let over = 1.0 / (to.0 * to.0 + to.1 * to.1).max(1e-9);
            knots.push(Knot {
                x,
                y,
                nx,
                ny,
                along,
                to,
                over: (to.0 * over, to.1 * over),
            });
        }
        let start = (end.0.min(half.0), first.1.min(half.1));
        let mut hints = [0; HINTS];
        let direction = |x: f32, y: f32| {
            let (x, y) = ((x - start.0).max(0.0), (y - start.1).max(0.0));
            y / (x + y).max(1e-6)
        };
        for (i, hint) in hints.iter_mut().enumerate() {
            let t = (i as f32 + 0.5) / HINTS as f32;
            *hint = knots
                .iter()
                .position(|k| direction(k.x, k.y) >= t)
                .unwrap_or(knots.len())
                .saturating_sub(1);
        }
        Self {
            center: Point::new(rect.x + half.0, rect.y + half.1),
            half,
            start,
            knots,
            hints,
        }
    }

    fn near(&self, p: Point) -> Near {
        let (fx, fy) = (p.x - self.center.x, p.y - self.center.y);
        let (x, y) = (fx.abs(), fy.abs());
        let quarter = usize::from(fx < 0.0) + 2 * usize::from(fy < 0.0);
        let unfold = |nx: f32, ny: f32| {
            (
                if fx < 0.0 { -nx } else { nx },
                if fy < 0.0 { -ny } else { ny },
            )
        };
        if y <= self.start.1 {
            return Near {
                distance: x - self.half.0,
                normal: unfold(1.0, 0.0),
                along: y,
                quarter,
                straight: true,
            };
        }
        let turn = self.knots.last().map_or(0.0, |k| k.along);
        if x <= self.start.0 {
            return Near {
                distance: y - self.half.1,
                normal: unfold(0.0, 1.0),
                along: self.start.1 + turn + self.start.0 - x,
                quarter,
                straight: true,
            };
        }
        let (qx, qy) = (x - self.start.0, y - self.start.1);
        let hint = (qy / (qx + qy).max(1e-6) * HINTS as f32) as usize;
        let mut at = self.hints.get(hint.min(HINTS - 1)).copied().unwrap_or(0);
        // Squared distance and position on a piece; the last knot starts none.
        let last = self.knots.len().saturating_sub(1);
        let piece = |i: usize| match self.knots.get(i) {
            Some(k) if i < last || i == 0 => k.nearest(x, y),
            _ => (f32::INFINITY, 0.0),
        };
        let mut best = piece(at);
        // The curve is convex: from the hint, the distance only decreases towards the nearest.
        loop {
            let next = piece(at + 1);
            if next.0 < best.0 {
                (at, best) = (at + 1, next);
                continue;
            }
            let Some(i) = at.checked_sub(1) else { break };
            let previous = piece(i);
            if previous.0 < best.0 {
                (at, best) = (i, previous);
            } else {
                break;
            }
        }
        let a = self.knots.get(at).copied().unwrap_or_default();
        let b = self.knots.get(at + 1).copied().unwrap_or(a);
        let t = best.1;
        let (nx, ny) = (mix(a.nx, b.nx, t), mix(a.ny, b.ny, t));
        let len = (nx * nx + ny * ny).sqrt().max(1e-6);
        let (nx, ny) = (nx / len, ny / len);
        Near {
            distance: (x - mix(a.x, b.x, t)) * nx + (y - mix(a.y, b.y, t)) * ny,
            normal: unfold(nx, ny),
            along: self.start.1 + mix(a.along, b.along, t),
            quarter,
            straight: false,
        }
    }

    /// Length of a quarter of the outline.
    fn quarter_length(&self) -> f32 {
        self.start.1 + self.knots.last().map_or(0.0, |k| k.along) + self.start.0
    }

    /// The point `along` a quarter of the outline and the normal there, from the centre.
    fn place(&self, quarter: usize, along: f32) -> ((f32, f32), (f32, f32)) {
        let turn = self.knots.last().map_or(0.0, |k| k.along);
        let around = along - self.start.1;
        let (point, normal) = if around <= 0.0 {
            ((self.half.0, along), (1.0, 0.0))
        } else if around >= turn {
            ((self.start.0 + turn - around, self.half.1), (0.0, 1.0))
        } else {
            let i = self.knots.partition_point(|k| k.along <= around);
            let b = self.knots.get(i).copied().unwrap_or_default();
            let a = i.checked_sub(1).and_then(|i| self.knots.get(i));
            let a = a.copied().unwrap_or(b);
            let t = (around - a.along) / (b.along - a.along).max(1e-6);
            let (nx, ny) = (mix(a.nx, b.nx, t), mix(a.ny, b.ny, t));
            let len = (nx * nx + ny * ny).sqrt().max(1e-6);
            ((mix(a.x, b.x, t), mix(a.y, b.y, t)), (nx / len, ny / len))
        };
        let sign = |flip: bool| if flip { -1.0 } else { 1.0 };
        let (sx, sy) = (sign(quarter & 1 == 1), sign(quarter & 2 == 2));
        ((point.0 * sx, point.1 * sy), (normal.0 * sx, normal.1 * sy))
    }
}

// ---------------------------------------------------------------------------------------------
// The studio
// ---------------------------------------------------------------------------------------------

/// A soft box: a rectangle of light on one of the walls. Lengths are in half heights of the
/// phone, from its centre, `z` towards the viewer.
struct SoftBox {
    /// The wall is at this `x` (or `y` when `above`).
    wall: f32,
    above: bool,
    /// Middle and half size along the wall.
    along: (f32, f32),
    /// Middle and half size in depth.
    depth: (f32, f32),
    /// How far its edges fade.
    soft: f32,
    light: f32,
}

const STUDIO: [SoftBox; 5] = [
    // The key light: large, on the left, high.
    SoftBox {
        wall: -2.1,
        above: false,
        along: (-0.72, 0.86),
        depth: (1.05, 0.95),
        soft: 0.42,
        light: 2.9,
    },
    // Above, from the left to the middle.
    SoftBox {
        wall: -2.3,
        above: true,
        along: (-0.35, 0.75),
        depth: (1.1, 0.9),
        soft: 0.4,
        light: 2.4,
    },
    // A narrow strip on the right that draws the far side.
    SoftBox {
        wall: 1.9,
        above: false,
        along: (0.02, 0.62),
        depth: (0.62, 0.26),
        soft: 0.22,
        light: 2.4,
    },
    // Low on the right, faint: the lower corner does not sink.
    SoftBox {
        wall: 2.2,
        above: false,
        along: (1.35, 0.45),
        depth: (0.9, 0.5),
        soft: 0.4,
        light: 0.8,
    },
    // The bounce of the desk.
    SoftBox {
        wall: 2.0,
        above: true,
        along: (0.1, 0.5),
        depth: (0.7, 0.35),
        soft: 0.45,
        light: 0.85,
    },
];

/// The light that arrives at `at` (from the centre of the phone) along the direction `r`.
fn studio(at: (f32, f32), r: V3) -> f32 {
    // Walls: lighter above, a dark desk behind the phone.
    let mut light =
        mix(0.10, 0.34, smooth(-0.9, 0.9, -r.y)) * mix(0.35, 1.0, smooth(-0.9, 0.2, r.z));
    // The room behind the viewer is a little lighter than the walls.
    light += 0.10 * smooth(0.3, 1.0, r.z);
    for b in &STUDIO {
        let (toward, sideways, from, across) = if b.above {
            (r.y, r.x, at.1, at.0)
        } else {
            (r.x, r.y, at.0, at.1)
        };
        let far = b.wall - from;
        if toward * far <= 1e-3 {
            continue;
        }
        let t = far / toward;
        let edge = |hit: f32, (middle, half): (f32, f32)| {
            1.0 - smooth(half - b.soft * half, half + b.soft, (hit - middle).abs())
        };
        light += b.light * edge(across + sideways * t, b.along) * edge(r.z * t, b.depth);
    }
    light
}

/// The mirror direction for a viewer in front of the phone.
fn mirror(n: V3) -> V3 {
    V3 {
        x: 2.0 * n.z * n.x,
        y: 2.0 * n.z * n.y,
        z: 2.0 * n.z * n.z - 1.0,
    }
}

/// The normal that leans by `lean` (−1…1, the sine of the angle) towards `dir`.
fn leaning(dir: (f32, f32), lean: f32) -> V3 {
    let lean = lean.clamp(-0.999, 0.999);
    V3 {
        x: dir.0 * lean,
        y: dir.1 * lean,
        z: (1.0 - lean * lean).sqrt(),
    }
}

// ---------------------------------------------------------------------------------------------
// Materials
// ---------------------------------------------------------------------------------------------

/// Bare titanium: what it keeps of white light.
const TITANIUM: Rgb = [0.565, 0.538, 0.500];
/// The plastic of the antenna lines.
const PLASTIC: Rgb = [0.300, 0.285, 0.265];
/// The glass is black behind: a trace of blue.
const GLASS: Rgb = [0.000_14, 0.000_14, 0.000_25];

/// A number from 0 to 1 for a cell of a grid.
fn hash(x: i32, y: i32) -> f32 {
    let mut h =
        x.cast_unsigned().wrapping_mul(0x9e37_79b1) ^ y.cast_unsigned().wrapping_mul(0x85eb_ca77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    (h >> 8) as f32 / 16_777_216.0
}

/// Smooth noise from −1 to 1.
fn noise(x: f32, y: f32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    #[allow(clippy::cast_possible_truncation)]
    let (ix, iy) = (fx as i32, fy as i32);
    let (tx, ty) = (x - fx, y - fy);
    let (tx, ty) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
    let top = mix(hash(ix, iy), hash(ix.wrapping_add(1), iy), tx);
    let below = iy.wrapping_add(1);
    let bottom = mix(hash(ix, below), hash(ix.wrapping_add(1), below), tx);
    mix(top, bottom, ty) * 2.0 - 1.0
}

/// The light satin metal sends to the viewer. It is brushed along the outline, which spreads
/// reflections across it: the mean over normals that lean more and less.
fn satin(at: (f32, f32), dir: (f32, f32), lean: f32) -> f32 {
    let tap = |by: f32| studio(at, mirror(leaning(dir, lean + by)));
    let glossy = 0.5 * tap(0.0) + 0.25 * (tap(-0.10) + tap(0.10));
    let wide = 0.5 * (tap(-0.30) + tap(0.30));
    0.66 * glossy + 0.34 * wide
}

/// Titanium under `light`. Edges seen at a grazing angle reflect more, and whiter.
fn titanium(light: f32, lean: f32) -> Rgb {
    let grazing = lean * lean * lean * lean * lean * lean;
    TITANIUM.map(|c| mix(c, 0.92, grazing * 0.35) * light)
}

/// Where the parts of the band end, from the silhouette (0) to the glass (1).
const CHAMFER: f32 = 0.84;
/// The dark joint between the metal and the glass, in points.
const JOINT: f32 = 0.45;
/// How far the edge of the glass is curved, in points.
const CURVE: f32 = 1.9;

/// How much the round edge leans outwards, from the silhouette (0) to the chamfer (1).
fn edge_lean(t: f32) -> f32 {
    1.0 - 0.90 * t
}

/// The light on the metal and the edge of the glass, for places along the outline.
#[derive(Debug)]
struct Lighting {
    /// Places in a quarter of the outline.
    places: usize,
    light: Vec<[f32; EDGE + POLISHED + CURVED]>,
}

/// Columns of [`Lighting`]: across the round edge, the chamfer and the curve of the glass.
const EDGE: usize = 30;
const POLISHED: usize = 5;
const CURVED: usize = 9;
/// Points between two places.
const PLACE: f32 = 3.0;

impl Lighting {
    fn new(outline: &Outline, offset: f32, unit: f32) -> Self {
        let places = (outline.quarter_length() / PLACE).ceil().clamp(1.0, 4096.0) as usize + 1;
        let share = |i: usize, n: usize| i as f32 / (n - 1) as f32;
        let light = (0..4 * places)
            .map(|i| {
                let along = (i % places) as f32 * PLACE;
                let ((x, y), dir) = outline.place(i / places, along);
                let at = ((x + dir.0 * offset) / unit, (y + dir.1 * offset) / unit);
                let mut row = [0.0; EDGE + POLISHED + CURVED];
                for (i, light) in row.iter_mut().enumerate() {
                    *light = if i < EDGE {
                        // The brushing: fine lines that go on for a while.
                        let line = i as f32 * 3.0;
                        let brushing = 0.050 * noise(along * 0.022, line)
                            + 0.030 * noise(along * 0.07 + 40.0, line + 300.0);
                        satin(at, dir, edge_lean(share(i, EDGE))) * (1.0 + brushing)
                    } else if i < EDGE + POLISHED {
                        let lean = mix(-0.34, -0.62, share(i - EDGE, POLISHED));
                        studio(at, mirror(leaning(dir, lean)))
                    } else {
                        let c = 1.0 - share(i - EDGE - POLISHED, CURVED);
                        let n = leaning(dir, 0.80 * c * c);
                        // Glass reflects 4 % of the light face on, all of it at a grazing angle.
                        let k = 1.0 - n.z;
                        let fresnel = 0.040 + 0.96 * k * k * k * k * k;
                        fresnel * studio(at, mirror(n)) * smooth(0.0, 0.25, c)
                    };
                }
                row
            })
            .collect();
        Self { places, light }
    }

    /// The light at `t` (0–1) across the part of `columns` columns that starts at `first`.
    fn look(&self, near: Near, first: usize, columns: usize, t: f32) -> f32 {
        let split = |v: f32, last: usize| {
            let v = v.clamp(0.0, last as f32);
            let i = (v as usize).min(last.saturating_sub(1));
            (i, v - i as f32)
        };
        let (place, along) = split(near.along / PLACE, self.places - 1);
        let (column, across) = split(t * (columns - 1) as f32, columns - 1);
        let column = first + column;
        let row = |i: usize| {
            let row = self.light.get(near.quarter * self.places + i);
            let at = |c: usize| row.and_then(|r| r.get(c)).copied().unwrap_or(0.0);
            mix(at(column), at(column + 1), across)
        };
        mix(row(place), row(place + 1), along)
    }
}

struct Shader<'a> {
    body: &'a Body,
    outline: Outline,
    lighting: Lighting,
    /// Points per half height of the phone.
    unit: f32,
    /// The antenna lines: quarter of the outline, place along it.
    antennas: Vec<(usize, f32)>,
    /// The buttons: quarter of the outline, places along it.
    slots: Vec<(usize, f32, f32)>,
}

/// A color and how much of the sample it covers.
type Sample = (Rgb, f32);

impl Shader<'_> {
    fn at(&self, p: Point) -> (f32, f32) {
        (
            (p.x - self.outline.center.x) / self.unit,
            (p.y - self.outline.center.y) / self.unit,
        )
    }

    /// The body at `p`, `depth` points inside the silhouette.
    fn body(&self, p: Point, near: Near, depth: f32) -> Rgb {
        let band = self.body.band;
        let u = depth.max(0.0) / band;
        if u < CHAMFER {
            // A round edge: sideways at the silhouette, facing the viewer at the chamfer.
            let t = u / CHAMFER;
            let light = self.lighting.look(near, 0, EDGE, t);
            let mut c = titanium(light, edge_lean(t));
            let line = self.antenna(near);
            if line > 0.0 {
                for (c, plastic) in c.iter_mut().zip(PLASTIC) {
                    *c = mix(*c, plastic * (0.16 + 0.62 * light), line);
                }
            }
            // The room does not reach the very edge: a phone lies on something.
            let rim = mix(0.50, 1.0, smooth(0.0, 0.18, u));
            // Buttons sit in a slot of the side.
            let slot = if u < 0.3 {
                1.0 - 0.5 * self.beside_button(near) * (1.0 - smooth(0.0, 0.3, u))
            } else {
                1.0
            };
            return c.map(|c| c * rim * slot);
        }
        if u < 1.0 {
            // The chamfer is polished and leans the other way, towards the glass: bright on
            // the side away from the light, dark on the near one.
            let t = (u - CHAMFER) / (1.0 - CHAMFER);
            let light = self.lighting.look(near, EDGE, POLISHED, t);
            let edge = 1.0 - smooth(0.72, 1.0, t) * 0.85;
            return TITANIUM.map(|c| (c * 1.25 * light + 0.02) * edge);
        }
        let depth = depth - band - JOINT;
        if depth < 0.0 {
            return [0.000_6; 3];
        }
        let curved = if depth < CURVE {
            0.9 * self
                .lighting
                .look(near, EDGE + POLISHED, CURVED, depth / CURVE)
        } else {
            0.0
        };
        // The room behind the viewer, faint: black glass is not a hole.
        let at = self.at(p);
        let sheen = 0.003_0 * smooth(1.5, -1.2, at.1 + 0.55 * at.0);
        GLASS.map(|g| g + curved + sheen)
    }

    /// How much of this place is an antenna line.
    fn antenna(&self, near: Near) -> f32 {
        let mut line = 0.0_f32;
        for &(quarter, along) in &self.antennas {
            if quarter == near.quarter && (along - near.along).abs() < 1.6 {
                line = line.max(1.0 - smooth(1.0, 1.6, (along - near.along).abs()));
            }
        }
        0.9 * line
    }

    /// 1 beside a button, 0 away from its ends.
    fn beside_button(&self, near: Near) -> f32 {
        let mut beside = 0.0_f32;
        for &(quarter, from, to) in &self.slots {
            if quarter == near.quarter {
                let gap = (from - near.along).max(near.along - to);
                beside = beside.max(1.0 - smooth(0.0, 1.6, gap));
            }
        }
        beside
    }

    /// The button under `p`, `outside` points out of the silhouette (negative inside).
    fn button(&self, p: Point, outside: f32) -> Option<Sample> {
        const CORNER: f32 = 1.5;
        const FILLET: f32 = 1.25;
        self.body.buttons.iter().find_map(|b| {
            let r = b.rect;
            // The button goes on under the body.
            let (cx, cy) = (
                r.x + r.width / 2.0 - b.out.x * 3.0,
                r.y + r.height / 2.0 - b.out.y * 3.0,
            );
            let (hx, hy) = (
                r.width / 2.0 + 3.0 * b.out.x.abs(),
                r.height / 2.0 + 3.0 * b.out.y.abs(),
            );
            let (dx, dy) = (p.x - cx, p.y - cy);
            let (qx, qy) = (dx.abs() - hx + CORNER, dy.abs() - hy + CORNER);
            let (ox, oy) = (qx.max(0.0), qy.max(0.0));
            let round = (ox * ox + oy * oy).sqrt();
            let distance = round + qx.max(qy).min(0.0) - CORNER;
            if distance > 1.0 {
                return None;
            }
            // Which way its edge faces here.
            let (nx, ny) = if round > 1e-4 {
                (ox / round, oy / round)
            } else if qx > qy {
                (1.0, 0.0)
            } else {
                (0.0, 1.0)
            };
            let dir = (
                if dx < 0.0 { -nx } else { nx },
                if dy < 0.0 { -ny } else { ny },
            );
            let inside = -distance;
            let w = 1.0 - (inside / FILLET).clamp(0.0, 1.0);
            let along = if b.out.x == 0.0 { dx } else { dy };
            let brushing = 1.0 + 0.04 * noise(along * 0.05 + 9.0, inside * 3.0);
            // Most of what is seen faces the viewer a little outwards, like the round edge of the
            // body; the fillet leans further, but never as far as the horizon.
            let lean = 0.52 + 0.30 * w * w;
            let facing = (mix(b.out.x, dir.0, w), mix(b.out.y, dir.1, w));
            let len = (facing.0 * facing.0 + facing.1 * facing.1).sqrt().max(1e-3);
            let facing = (facing.0 / len, facing.1 / len);
            let light = satin(self.at(p), facing, lean) * brushing;
            // It comes out of a slot: dark where it leaves the body.
            let shade = mix(0.10, 0.88, smooth(0.1, 1.5, outside))
                * mix(0.72, 1.0, smooth(0.0, 0.6, inside));
            Some((titanium(light, lean).map(|c| c * shade), 1.0))
        })
    }
}

/// How bright 1.0 is, and a shoulder that keeps highlights from clipping. Displays are close
/// enough to a square root.
fn tone(c: f32) -> f32 {
    let c = c.max(0.0) * 0.92;
    let c = c * (1.0 + c * 0.18) / (1.0 + c * 0.62);
    c.min(1.0).sqrt()
}

/// The layers of the shadow on the desktop, away from the light: shift, blur, darkness. A wide
/// soft one, a tighter one, and the line of contact that sets the phone down.
const SHADOWS: [(f32, f32, f32, f32); 3] = [
    (2.0, 7.0, 10.5, 0.42),
    (1.2, 3.0, 4.2, 0.30),
    (0.4, 0.9, 1.2, 0.36),
];

/// How dark the desktop is at `p`, 0–1. Past 2.2 times the blur there is nothing left: the
/// shadow never reaches the edge of the image.
fn shadow(outline: &Outline, offset: f32, p: Point) -> f32 {
    let mut light = 1.0;
    for (dx, dy, blur, dark) in SHADOWS {
        let d = outline.near(Point::new(p.x - dx, p.y - dy)).distance - offset;
        let t = (0.5 - d / (4.4 * blur)).clamp(0.0, 1.0);
        light *= 1.0 - dark * (t * t * t * (t * (6.0 * t - 15.0) + 10.0));
    }
    1.0 - light
}

/// The body and its shadow, in an image of `width` × `height` pixels, `scale` per point.
/// What the screen will cover is left empty.
pub(crate) fn draw(width: u32, height: u32, body: &Body, scale: f32) -> Frame {
    let mut frame = Frame {
        width,
        height,
        rgba: vec![0; width as usize * height as usize * 4],
    };
    let outline = Outline::new(body.outline, body.radius);
    let unit = (body.outline.height.max(body.outline.width) / 2.0 + body.offset).max(1.0);
    let antennas = body.antennas.iter().map(|p| {
        let near = outline.near(*p);
        (near.quarter, near.along)
    });
    let slots = body.buttons.iter().map(|b| {
        let r = b.rect;
        let (from, to) = (
            outline.near(Point::new(r.x, r.y)),
            outline.near(Point::new(r.max_x(), r.max_y())),
        );
        (
            from.quarter,
            from.along.min(to.along),
            from.along.max(to.along),
        )
    });
    let shader = Shader {
        antennas: antennas.collect(),
        slots: slots.collect(),
        lighting: Lighting::new(&outline, body.offset, unit),
        body,
        outline,
        unit,
    };
    // Details are thinner than a pixel: each one is the mean of a few samples.
    let side: u8 = if scale < 1.75 { 3 } else { 2 };
    let row = (width as usize * 4).max(1);
    let pixel = 1.0 / scale;
    let reach = body
        .buttons
        .iter()
        .fold(0.0_f32, |m, b| m.max(b.rect.width.min(b.rect.height) + 1.0));
    // Where the display goes right up to the outline, nothing is drawn inside it.
    let edge_to_edge = body.offset > body.band + 1.0;
    let center = shader.outline.center;
    let inner = |from: f32, half: f32, x: f32| (x - from).abs() < half - 2.0 * pixel;
    for (y, row) in frame.rgba.chunks_exact_mut(row).enumerate() {
        let py = (y as f32 + 0.5) * pixel;
        let beside = edge_to_edge && inner(center.y, shader.outline.start.1, py);
        for (x, dst) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let px = (x as f32 + 0.5) * pixel;
            if beside && inner(center.x, shader.outline.half.0, px) {
                continue;
            }
            let near = shader.outline.near(Point::new(px, py));
            let outside = near.distance - body.offset;
            if edge_to_edge && near.distance < -2.0 * pixel {
                continue;
            }
            if outside > -pixel {
                let dark = shadow(&shader.outline, body.offset, Point::new(px, py));
                dst[3] = (dark * 255.0 + 0.5) as u8;
            }
            // Only a button stands out of the silhouette.
            let button = outside > -pixel && shader.beside_button(near) > 0.0;
            if outside > if button { reach + pixel } else { pixel } {
                continue;
            }
            let flat = outside < -body.band - JOINT - CURVE - pixel;
            let mut sum = [0.0_f32; 3];
            let mut alpha = 0.0_f32;
            let mut add = |(c, a): Sample, weight: f32| {
                for (s, c) in sum.iter_mut().zip(c) {
                    *s += tone(c) * a * weight;
                }
                alpha += a * weight;
            };
            if flat {
                let p = Point::new(px, py);
                add((shader.body(p, near, -outside), 1.0), 1.0);
            } else {
                // Along a side nothing changes within a pixel, but at the ends of a button.
                let across = near.straight && !button;
                let (columns, rows) = match (across, near.normal.0 == 0.0) {
                    (false, _) => (side, side),
                    (true, false) => (side, 1),
                    (true, true) => (1, side),
                };
                let weight = 1.0 / f32::from(columns * rows);
                let place = |i: u8, n: u8| (f32::from(i) + 0.5) / f32::from(n) - 0.5;
                for i in 0..columns {
                    for j in 0..rows {
                        let p =
                            Point::new(px + place(i, columns) * pixel, py + place(j, rows) * pixel);
                        let near = shader.outline.near(p);
                        let outside = near.distance - body.offset;
                        // The silhouette is smooth however few samples there are.
                        let inside = (0.5 - outside * scale * f32::from(side)).clamp(0.0, 1.0);
                        if inside > 0.0 {
                            add((shader.body(p, near, -outside), inside), weight);
                        }
                        if button
                            && inside < 1.0
                            && let Some((c, a)) = shader.button(p, outside)
                        {
                            add((c, a * (1.0 - inside)), weight);
                        }
                    }
                }
            }
            if alpha <= 0.002 {
                continue;
            }
            // A trace of grain, so that slow gradients have no steps.
            #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
            let grain = (hash(x as i32, y as i32 + 7919) - 0.5) * 1.6;
            let byte = |c: f32| (c / alpha * 255.0 + grain + 0.5).clamp(0.0, 255.0) as u8;
            let [r, g, b] = sum;
            let src = [byte(r), byte(g), byte(b), 255];
            let coverage = (alpha.min(1.0) * 255.0 + 0.5) as u32;
            crate::bezel::over(dst, src, coverage);
        }
    }
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outline() -> Outline {
        Outline::new(Rect::new(40.0, 50.0, 400.0, 800.0), 60.0)
    }

    #[test]
    fn distances_are_those_of_the_outline() {
        let o = outline();
        let near = |x: f32, y: f32| o.near(Point::new(x, y));
        // Beside the four sides, inside and outside.
        for (x, y, distance, normal) in [
            (45.0, 400.0, -5.0, (-1.0, 0.0)),
            (450.0, 500.0, 10.0, (1.0, 0.0)),
            (240.0, 47.0, 3.0, (0.0, -1.0)),
            (200.0, 846.0, -4.0, (0.0, 1.0)),
        ] {
            let n = near(x, y);
            assert!((n.distance - distance).abs() < 1e-3, "{x} {y}: {n:?}");
            assert_eq!(n.normal, normal);
            assert!(n.straight);
        }
        // Around a corner: walking out along the normal adds to the distance, on every quarter.
        for (quarter, sx, sy) in [
            (0, 1.0, 1.0),
            (1, -1.0, 1.0),
            (2, 1.0, -1.0),
            (3, -1.0, -1.0),
        ] {
            for i in 0..40 {
                let along = o.start.1 + i as f32 * 3.0;
                let ((x, y), (nx, ny)) = o.place(quarter, along);
                assert!(x * sx > 0.0 && y * sy > 0.0);
                assert!((nx * nx + ny * ny - 1.0).abs() < 1e-3);
                for d in [-6.0, 0.5, 14.0] {
                    let p = Point::new(o.center.x + x + nx * d, o.center.y + y + ny * d);
                    let n = o.near(p);
                    assert!((n.distance - d).abs() < 0.12, "{along} {d}: {n:?}");
                    assert!((n.along - along).abs() < 0.6, "{along} {d}: {n:?}");
                    assert_eq!(n.quarter, quarter);
                }
            }
        }
    }

    #[test]
    fn square_and_empty_outlines_are_drawn() {
        for (rect, radius) in [
            (Rect::new(10.0, 10.0, 60.0, 90.0), 0.0),
            (Rect::new(10.0, 10.0, 60.0, 90.0), 400.0),
            (Rect::new(10.0, 10.0, 0.0, 0.0), 0.0),
            (Rect::new(f32::NAN, 0.0, f32::INFINITY, 5.0), f32::NAN),
        ] {
            let body = Body {
                outline: rect,
                radius,
                offset: 6.0,
                band: 6.0,
                buttons: vec![Button {
                    rect: Rect::new(70.0, 30.0, 3.0, 20.0),
                    out: Point::new(1.0, 0.0),
                }],
                antennas: vec![Point::new(76.0, 60.0)],
            };
            let f = draw(80, 110, &body, 1.0);
            assert_eq!(f.rgba.len(), 80 * 110 * 4);
        }
    }

    /// The light comes from the top left, and the metal is not a flat color.
    #[test]
    fn metal_is_lit_from_the_top_left() {
        let body = Body {
            outline: Rect::new(40.0, 40.0, 400.0, 800.0),
            radius: 60.0,
            offset: 14.5,
            band: 6.5,
            buttons: Vec::new(),
            antennas: Vec::new(),
        };
        let f = draw(480, 880, &body, 1.0);
        let at = |x: usize, y: usize| {
            let i = (y * 480 + x) * 4;
            (u32::from(f.rgba[i + 1]), f.rgba[i + 3])
        };
        // The middle of the band: high on the left, low on the left.
        let (high, low) = (at(29, 220), at(29, 780));
        assert_eq!((high.1, low.1), (255, 255));
        assert!(high.0 > low.0 + 40, "{high:?} {low:?}");
        // Across it: darker at the silhouette than in the middle, dark again at the glass.
        assert!(at(26, 220).0 < high.0 && at(33, 220).0 < high.0);
        // The polished chamfer: bright on the far side only.
        let (left, right) = (at(31, 220).0, (447..450).map(|x| at(x, 220).0).max());
        assert!(right.is_some_and(|r| r > left), "{left} {right:?}");
        // The shadow falls below, and never reaches the edge.
        assert!(at(240, 860).1 > at(240, 20).1);
        assert_eq!(at(0, 879).1, 0);
        // The inside is left to the screen.
        assert_eq!(at(240, 440), (0, 0));
    }

    #[test]
    fn noise_stays_in_range() {
        for i in -200..200 {
            let v = noise(i as f32 * 0.37, i as f32 * -1.13);
            assert!((-1.0..=1.0).contains(&v), "{v}");
        }
    }
}
