//! Shared workload for the Stage 1 spikes: a text workload (labels + paragraphs) and a
//! library-neutral display list of a realistic iOS "Settings" screen at 3× (1206 × 2622 px),
//! with glyph outlines extracted from Inter through `skrifa`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};

// ---------------------------------------------------------------------------------------------
// Fonts

/// Inter files used by the spikes (static instances; the variable Inter 4 is vendored later).
pub struct Fonts {
    pub regular: Vec<u8>,
    pub semibold: Vec<u8>,
    pub dir: PathBuf,
}

/// Loads `Inter-Regular.otf` and `Inter-SemiBold.otf` (or `.ttf`) from `dir`.
pub fn load_fonts(dir: &Path) -> Fonts {
    let read = |stem: &str| -> Vec<u8> {
        for ext in ["otf", "ttf"] {
            let p = dir.join(format!("{stem}.{ext}"));
            if let Ok(b) = std::fs::read(&p) {
                return b;
            }
        }
        panic!("cannot find {stem}.otf/.ttf in {}", dir.display());
    };
    Fonts {
        regular: read("Inter-Regular"),
        semibold: read("Inter-SemiBold"),
        dir: dir.to_owned(),
    }
}

/// Font directory from the first CLI argument or `SPIKE_FONT_DIR`.
pub fn font_dir_from_args() -> PathBuf {
    std::env::args()
        .nth(1)
        .or_else(|| std::env::var("SPIKE_FONT_DIR").ok())
        .map(PathBuf::from)
        .expect("usage: <spike> <font-dir> (or set SPIKE_FONT_DIR)")
}

/// "Family / version" of a font, from its `name` table.
pub fn font_description(data: &[u8]) -> String {
    let font = FontRef::new(data).expect("font");
    let get = |id| {
        font.localized_strings(id)
            .english_or_first()
            .map(|s| s.chars().collect::<String>())
            .unwrap_or_default()
    };
    format!(
        "{} {} ({})",
        get(skrifa::string::StringId::FAMILY_NAME),
        get(skrifa::string::StringId::SUBFAMILY_NAME),
        get(skrifa::string::StringId::VERSION_STRING)
    )
}

// ---------------------------------------------------------------------------------------------
// Text workload

/// One text item to lay out.
pub struct TextItem {
    pub text: &'static str,
    /// Font size in points.
    pub size: f32,
    /// `true` for SemiBold, `false` for Regular.
    pub bold: bool,
    /// Tracking in points (iOS Dynamic Type values).
    pub tracking: f32,
    /// Line height in points.
    pub line_height: f32,
    /// Wrap width in points, `None` = single line.
    pub max_width: Option<f32>,
}

const PARAGRAPH_EN: &str = "SwiftPeek renders SwiftUI screens on Windows without a Mac. Every frame is deterministic, so screenshots taken by an agent are identical across machines; layout follows the propose-and-respond protocol, and text is shaped with the bundled Inter family at the sizes of the iOS Dynamic Type table.";
const PARAGRAPH_INTL: &str = "Café crème, naïve façade — Ελληνικά κείμενα, кириллический текст и «кавычки», Ünïcödé ŝtrïñgš ﬁ ﬂ, 12 345,67 € · 3½ × 2¼ — “quotes” and ‘apostrophes’.";
const PARAGRAPH_FOOTER: &str = "Text size applies to apps that support Dynamic Type. Turn on Larger Accessibility Sizes in Accessibility settings for even larger text.";

/// The text of one screen: ~30 labels at iOS text styles + 3 wrapped paragraphs.
pub fn text_workload() -> Vec<TextItem> {
    let mut items = Vec::new();
    let label = |text, size, bold, tracking, line_height| TextItem {
        text,
        size,
        bold,
        tracking,
        line_height,
        max_width: None,
    };
    // Large title, headline, body, callout, subheadline, footnote, caption (iOS 18 table).
    items.push(label("Settings", 34.0, true, 0.40, 41.0));
    items.push(label("9:41", 17.0, true, -0.43, 22.0));
    for name in [
        "Airplane Mode",
        "Wi-Fi",
        "Bluetooth",
        "Cellular",
        "Personal Hotspot",
        "Notifications",
        "Sounds & Haptics",
        "Focus",
        "Screen Time",
        "General",
        "Control Center",
        "Display & Brightness",
        "Home Screen & App Library",
        "Accessibility",
        "Wallpaper",
        "StandBy",
        "Siri & Search",
        "Face ID & Passcode",
        "Emergency SOS",
        "Exposure Notifications",
        "Battery",
        "Privacy & Security",
    ] {
        items.push(label(name, 17.0, false, -0.43, 22.0));
    }
    items.push(label("Taylor Morgan", 22.0, true, -0.26, 28.0));
    items.push(label(
        "Account, iCloud, Media & Purchases",
        15.0,
        false,
        -0.23,
        20.0,
    ));
    items.push(label("Not Connected", 17.0, false, -0.43, 22.0));
    items.push(label("Home Wi-Fi 5G", 17.0, false, -0.43, 22.0));
    items.push(label("NOTIFICATIONS", 13.0, false, -0.08, 18.0));
    items.push(label("Caption 12 pt", 12.0, false, 0.0, 16.0));
    let para = |text, size, tracking, line_height, width| TextItem {
        text,
        size,
        bold: false,
        tracking,
        line_height,
        max_width: Some(width),
    };
    items.push(para(PARAGRAPH_EN, 17.0, -0.43, 22.0, 370.0));
    items.push(para(PARAGRAPH_INTL, 17.0, -0.43, 22.0, 370.0));
    items.push(para(PARAGRAPH_FOOTER, 13.0, -0.08, 18.0, 338.0));
    items
}

/// Result of laying out the text workload once.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct TextResult {
    pub glyphs: usize,
    pub lines: usize,
    /// FNV-1a over glyph ids and positions quantized to 1/64 pt.
    pub hash: u64,
    /// Width of the first label ("Settings", 34 pt semibold) in points.
    pub first_width: f32,
    /// Height of the English paragraph in points.
    pub paragraph_height: f32,
}

/// Incremental FNV-1a.
#[derive(Debug, Clone, Copy)]
pub struct Fnv(pub u64);

impl Default for Fnv {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    pub fn bytes(&mut self, b: &[u8]) {
        for &x in b {
            self.0 ^= u64::from(x);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
    pub fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }
    /// Hashes a coordinate quantized to 1/64.
    pub fn coord(&mut self, v: f32) {
        self.bytes(&((v * 64.0).round() as i32).to_le_bytes());
    }
}

// ---------------------------------------------------------------------------------------------
// Timing

/// Timing statistics in milliseconds.
#[derive(Debug, Clone, Copy)]
pub struct Stats {
    pub first: f64,
    pub min: f64,
    pub median: f64,
    pub p95: f64,
    pub runs: usize,
}

/// Runs `f` once (cold) and then `runs` times, returning statistics.
pub fn measure<T>(runs: usize, mut f: impl FnMut() -> T) -> (Stats, T) {
    let t = Instant::now();
    let mut last = f();
    let first = t.elapsed().as_secs_f64() * 1e3;
    let mut times = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t = Instant::now();
        last = f();
        times.push(t.elapsed().as_secs_f64() * 1e3);
    }
    times.sort_by(f64::total_cmp);
    let pick = |q: f64| times[((times.len() - 1) as f64 * q).round() as usize];
    (
        Stats {
            first,
            min: times[0],
            median: pick(0.5),
            p95: pick(0.95),
            runs,
        },
        last,
    )
}

impl std::fmt::Display for Stats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "first {:.3} ms | min {:.3} ms | median {:.3} ms | p95 {:.3} ms ({} runs)",
            self.first, self.min, self.median, self.p95, self.runs
        )
    }
}

// ---------------------------------------------------------------------------------------------
// Display list

/// Straight-alpha RGBA color.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

/// Path segment in device pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

/// A paint.
#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    Solid(Rgba),
    /// Linear gradient from `(x0, y0)` to `(x1, y1)` with two stops.
    Linear {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        from: Rgba,
        to: Rgba,
    },
}

/// A drawing command.
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    /// Non-zero fill.
    Fill { path: Vec<Seg>, paint: Paint },
    /// Stroke with round caps / joins.
    Stroke {
        path: Vec<Seg>,
        width: f32,
        color: Rgba,
    },
}

/// The scene and its statistics.
pub struct Scene {
    pub width: u32,
    pub height: u32,
    pub cmds: Vec<Cmd>,
    pub glyphs: usize,
}

/// Rounded rectangle (circular corners, cubic approximation).
pub fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<Seg> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let k = 0.552_284_8 * r;
    let (x1, y1) = (x + w, y + h);
    vec![
        Seg::Move(x + r, y),
        Seg::Line(x1 - r, y),
        Seg::Cubic(x1 - r + k, y, x1, y + r - k, x1, y + r),
        Seg::Line(x1, y1 - r),
        Seg::Cubic(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1),
        Seg::Line(x + r, y1),
        Seg::Cubic(x + r - k, y1, x, y1 - r + k, x, y1 - r),
        Seg::Line(x, y + r),
        Seg::Cubic(x, y + r - k, x + r - k, y, x + r, y),
        Seg::Close,
    ]
}

/// Plain rectangle.
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Vec<Seg> {
    vec![
        Seg::Move(x, y),
        Seg::Line(x + w, y),
        Seg::Line(x + w, y + h),
        Seg::Line(x, y + h),
        Seg::Close,
    ]
}

struct Pen<'a> {
    out: &'a mut Vec<Seg>,
    ox: f32,
    oy: f32,
}

impl OutlinePen for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.out.push(Seg::Move(self.ox + x, self.oy - y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.out.push(Seg::Line(self.ox + x, self.oy - y));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.out.push(Seg::Quad(
            self.ox + cx,
            self.oy - cy,
            self.ox + x,
            self.oy - y,
        ));
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.out.push(Seg::Cubic(
            self.ox + a,
            self.oy - b,
            self.ox + c,
            self.oy - d,
            self.ox + x,
            self.oy - y,
        ));
    }
    fn close(&mut self) {
        self.out.push(Seg::Close);
    }
}

struct TextPainter<'f> {
    regular: FontRef<'f>,
    semibold: FontRef<'f>,
    scale: f32,
    glyphs: usize,
}

impl TextPainter<'_> {
    /// Adds `text` at (`x`, baseline `y`) in points; returns the advance in points.
    /// Simple left-to-right layout from `hmtx` (no shaping: enough for a raster benchmark).
    fn text(
        &mut self,
        cmds: &mut Vec<Cmd>,
        text: &str,
        x: f32,
        y: f32,
        size: f32,
        bold: bool,
        color: Rgba,
    ) -> f32 {
        let font = if bold { &self.semibold } else { &self.regular };
        let px = size * self.scale;
        let charmap = font.charmap();
        let outlines = font.outline_glyphs();
        let metrics = font.glyph_metrics(Size::new(px), LocationRef::default());
        let mut path = Vec::new();
        let mut pen_x = x * self.scale;
        for ch in text.chars() {
            let gid = charmap.map(ch).unwrap_or(GlyphId::NOTDEF);
            if let Some(glyph) = outlines.get(gid) {
                let mut pen = Pen {
                    out: &mut path,
                    ox: pen_x,
                    oy: y * self.scale,
                };
                let settings = DrawSettings::unhinted(Size::new(px), LocationRef::default());
                let _ = glyph.draw(settings, &mut pen);
                if !ch.is_whitespace() {
                    self.glyphs += 1;
                }
            }
            pen_x += metrics.advance_width(gid).unwrap_or(0.0) - 0.02 * px;
        }
        if !path.is_empty() {
            cmds.push(Cmd::Fill {
                path,
                paint: Paint::Solid(color),
            });
        }
        pen_x / self.scale - x
    }

    /// Wraps `text` greedily at `width` points; returns the number of lines.
    fn paragraph(
        &mut self,
        cmds: &mut Vec<Cmd>,
        text: &str,
        x: f32,
        y: f32,
        width: f32,
        size: f32,
        leading: f32,
        color: Rgba,
    ) -> usize {
        let font = self.regular.clone();
        let charmap = font.charmap();
        let metrics = font.glyph_metrics(Size::new(size), LocationRef::default());
        let measure = |s: &str| -> f32 {
            s.chars()
                .map(|c| {
                    metrics
                        .advance_width(charmap.map(c).unwrap_or(GlyphId::NOTDEF))
                        .unwrap_or(0.0)
                })
                .sum()
        };
        let mut line = String::new();
        let mut lines = 0;
        for word in text.split(' ') {
            let candidate = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if measure(&candidate) > width && !line.is_empty() {
                self.text(
                    cmds,
                    &line,
                    x,
                    y + lines as f32 * leading,
                    size,
                    false,
                    color,
                );
                lines += 1;
                line = word.to_owned();
            } else {
                line = candidate;
            }
        }
        if !line.is_empty() {
            self.text(
                cmds,
                &line,
                x,
                y + lines as f32 * leading,
                size,
                false,
                color,
            );
            lines += 1;
        }
        lines
    }
}

/// Builds the "Settings" screen display list at `scale` (3 for iPhone 16 Pro).
pub fn settings_scene(fonts: &Fonts, scale: f32) -> Scene {
    let (w_pt, h_pt) = (402.0_f32, 874.0_f32);
    let s = scale;
    let mut cmds = Vec::new();
    let mut tp = TextPainter {
        regular: FontRef::new(&fonts.regular).expect("regular"),
        semibold: FontRef::new(&fonts.semibold).expect("semibold"),
        scale: s,
        glyphs: 0,
    };
    let black = Rgba(0, 0, 0, 255);
    let gray = Rgba(60, 60, 67, 153);
    let white = Rgba(255, 255, 255, 255);
    let separator = Rgba(60, 60, 67, 74);
    let fill = |cmds: &mut Vec<Cmd>, path, c| {
        cmds.push(Cmd::Fill {
            path,
            paint: Paint::Solid(c),
        })
    };

    // Background.
    fill(
        &mut cmds,
        rect(0.0, 0.0, w_pt * s, h_pt * s),
        Rgba(242, 242, 247, 255),
    );
    // Status bar: time, battery, signal bars.
    tp.text(&mut cmds, "9:41", 51.0, 37.0, 17.0, true, black);
    fill(
        &mut cmds,
        rounded_rect(330.0 * s, 26.0 * s, 25.0 * s, 12.0 * s, 3.5 * s),
        black,
    );
    for i in 0..4 {
        let h = 4.0 + 2.5 * i as f32;
        fill(
            &mut cmds,
            rounded_rect(
                (296.0 + 5.0 * i as f32) * s,
                (38.0 - h) * s,
                3.0 * s,
                h * s,
                1.0 * s,
            ),
            black,
        );
    }
    // Dynamic Island.
    fill(
        &mut cmds,
        rounded_rect(138.0 * s, 14.0 * s, 126.0 * s, 37.0 * s, 18.5 * s),
        black,
    );
    // Large title and search field.
    tp.text(&mut cmds, "Settings", 16.0, 106.0, 34.0, true, black);
    fill(
        &mut cmds,
        rounded_rect(16.0 * s, 120.0 * s, 370.0 * s, 36.0 * s, 10.0 * s),
        Rgba(118, 118, 128, 31),
    );
    tp.text(&mut cmds, "Search", 44.0, 144.0, 17.0, false, gray);
    cmds.push(Cmd::Stroke {
        path: vec![
            Seg::Move(30.0 * s, 132.0 * s),
            Seg::Line(36.0 * s, 144.0 * s),
        ],
        width: 2.0 * s,
        color: gray,
    });

    // Profile card with a soft layered shadow and a gradient avatar.
    let (cx, cy, cw, ch) = (16.0, 172.0, 370.0, 76.0);
    for i in (1..=6).rev() {
        let spread = i as f32 * 1.5;
        fill(
            &mut cmds,
            rounded_rect(
                (cx - spread) * s,
                (cy - spread + 2.0) * s,
                (cw + 2.0 * spread) * s,
                (ch + 2.0 * spread) * s,
                (10.0 + spread) * s,
            ),
            Rgba(0, 0, 0, 4),
        );
    }
    fill(
        &mut cmds,
        rounded_rect(cx * s, cy * s, cw * s, ch * s, 10.0 * s),
        white,
    );
    cmds.push(Cmd::Fill {
        path: rounded_rect(32.0 * s, 182.0 * s, 56.0 * s, 56.0 * s, 28.0 * s),
        paint: Paint::Linear {
            x0: 32.0 * s,
            y0: 182.0 * s,
            x1: 88.0 * s,
            y1: 238.0 * s,
            from: Rgba(255, 149, 0, 255),
            to: Rgba(255, 45, 85, 255),
        },
    });
    tp.text(&mut cmds, "TM", 45.0, 218.0, 22.0, true, white);
    tp.text(&mut cmds, "Taylor Morgan", 100.0, 206.0, 22.0, true, black);
    tp.text(
        &mut cmds,
        "Account, iCloud, Media & Purchases",
        100.0,
        228.0,
        15.0,
        false,
        gray,
    );

    // Grouped cells.
    let colors = [
        Rgba(255, 149, 0, 255),
        Rgba(0, 122, 255, 255),
        Rgba(0, 122, 255, 255),
        Rgba(52, 199, 89, 255),
        Rgba(52, 199, 89, 255),
        Rgba(255, 59, 48, 255),
        Rgba(255, 45, 85, 255),
        Rgba(88, 86, 214, 255),
        Rgba(88, 86, 214, 255),
        Rgba(142, 142, 147, 255),
        Rgba(142, 142, 147, 255),
        Rgba(0, 122, 255, 255),
        Rgba(0, 122, 255, 255),
        Rgba(0, 122, 255, 255),
        Rgba(50, 173, 230, 255),
        Rgba(0, 0, 0, 255),
    ];
    let groups: [&[&str]; 3] = [
        &[
            "Airplane Mode",
            "Wi-Fi",
            "Bluetooth",
            "Cellular",
            "Personal Hotspot",
        ],
        &["Notifications", "Sounds & Haptics", "Focus", "Screen Time"],
        &[
            "General",
            "Control Center",
            "Display & Brightness",
            "Home Screen & App Library",
            "Accessibility",
            "Wallpaper",
            "StandBy",
        ],
    ];
    let row_h = 44.0;
    let mut y = 268.0;
    let mut color_i = 0;
    for (gi, group) in groups.iter().enumerate() {
        let gh = row_h * group.len() as f32;
        fill(
            &mut cmds,
            rounded_rect(16.0 * s, y * s, 370.0 * s, gh * s, 10.0 * s),
            white,
        );
        for (ri, name) in group.iter().enumerate() {
            let ry = y + ri as f32 * row_h;
            let c = colors[color_i % colors.len()];
            color_i += 1;
            fill(
                &mut cmds,
                rounded_rect(32.0 * s, (ry + 7.5) * s, 29.0 * s, 29.0 * s, 7.0 * s),
                c,
            );
            // Icon glyph: a white circle stands in for the symbol.
            fill(
                &mut cmds,
                rounded_rect(40.0 * s, (ry + 15.5) * s, 13.0 * s, 13.0 * s, 6.5 * s),
                white,
            );
            tp.text(&mut cmds, name, 76.0, ry + 28.0, 17.0, false, black);
            if gi == 0 && ri == 1 {
                tp.text(
                    &mut cmds,
                    "Home Wi-Fi 5G",
                    238.0,
                    ry + 28.0,
                    17.0,
                    false,
                    gray,
                );
            }
            if gi == 0 && ri == 0 {
                // Toggle (on).
                fill(
                    &mut cmds,
                    rounded_rect(315.0 * s, (ry + 6.5) * s, 51.0 * s, 31.0 * s, 15.5 * s),
                    Rgba(52, 199, 89, 255),
                );
                fill(
                    &mut cmds,
                    rounded_rect(337.0 * s, (ry + 8.5) * s, 27.0 * s, 27.0 * s, 13.5 * s),
                    white,
                );
            } else {
                cmds.push(Cmd::Stroke {
                    path: vec![
                        Seg::Move(366.0 * s, (ry + 16.0) * s),
                        Seg::Line(371.0 * s, (ry + 22.0) * s),
                        Seg::Line(366.0 * s, (ry + 28.0) * s),
                    ],
                    width: 2.0 * s,
                    color: Rgba(60, 60, 67, 77),
                });
            }
            if ri + 1 < group.len() {
                fill(
                    &mut cmds,
                    rect(76.0 * s, (ry + row_h) * s - 1.0, 310.0 * s, 1.0),
                    separator,
                );
            }
        }
        y += gh;
        if gi == 1 {
            let lines = tp.paragraph(
                &mut cmds,
                PARAGRAPH_FOOTER,
                32.0,
                y + 20.0,
                338.0,
                13.0,
                18.0,
                gray,
            );
            y += 20.0 + 18.0 * lines as f32;
        } else {
            y += 35.0;
        }
    }
    let lines = tp.paragraph(
        &mut cmds,
        PARAGRAPH_EN,
        32.0,
        y + 4.0,
        338.0,
        13.0,
        18.0,
        gray,
    );
    y += 4.0 + 18.0 * lines as f32;
    tp.paragraph(
        &mut cmds,
        PARAGRAPH_INTL,
        32.0,
        y + 12.0,
        338.0,
        13.0,
        18.0,
        gray,
    );

    // Tab bar on a translucent fill and the home indicator.
    fill(
        &mut cmds,
        rect(0.0, 791.0 * s, w_pt * s, 83.0 * s),
        Rgba(249, 249, 249, 240),
    );
    fill(&mut cmds, rect(0.0, 791.0 * s, w_pt * s, 1.0), separator);
    for (i, label) in ["Favorites", "Recents", "Contacts", "Keypad", "Voicemail"]
        .iter()
        .enumerate()
    {
        let tx = 8.0 + i as f32 * 78.0;
        fill(
            &mut cmds,
            rounded_rect((tx + 27.0) * s, 799.0 * s, 24.0 * s, 24.0 * s, 6.0 * s),
            if i == 0 {
                Rgba(0, 122, 255, 255)
            } else {
                Rgba(153, 153, 153, 255)
            },
        );
        tp.text(
            &mut cmds,
            label,
            tx + 10.0,
            838.0,
            10.0,
            true,
            if i == 0 {
                Rgba(0, 122, 255, 255)
            } else {
                Rgba(153, 153, 153, 255)
            },
        );
    }
    fill(
        &mut cmds,
        rounded_rect(134.0 * s, 861.0 * s, 134.0 * s, 5.0 * s, 2.5 * s),
        black,
    );

    Scene {
        width: (w_pt * s) as u32,
        height: (h_pt * s) as u32,
        cmds,
        glyphs: tp.glyphs,
    }
}

/// FNV-1a of pixel bytes.
pub fn hash_pixels(bytes: &[u8]) -> u64 {
    let mut h = Fnv::default();
    h.bytes(bytes);
    h.0
}

/// Writes premultiplied-or-straight RGBA8 to a PNG (the caller converts).
pub fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) {
    let file = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .expect("png header")
        .write_image_data(rgba)
        .expect("png data");
}

/// Number of path segments in a scene.
pub fn segment_count(scene: &Scene) -> usize {
    scene
        .cmds
        .iter()
        .map(|c| match c {
            Cmd::Fill { path, .. } | Cmd::Stroke { path, .. } => path.len(),
        })
        .sum()
}
