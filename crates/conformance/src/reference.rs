//! The reference the harness records in the iOS Simulator (`swiftpeek-conformance/1`).
//!
//! ```json
//! {
//!   "format": "swiftpeek-conformance/1",
//!   "device": "iphone-16-pro",
//!   "system": { "name": "iOS", "version": "18.4", "model": "iPhone 16 Pro", "xcode": "16.4" },
//!   "screen": { "width": 402, "height": 874, "scale": 3, "cornerRadius": 55 },
//!   "safeArea": { "top": 62, "left": 0, "bottom": 34, "right": 0 },
//!   "statusBar": [0, 0, 402, 54],
//!   "chrome": { "navigationBar": [0, 62, 402, 44] },
//!   "fonts": [{ "style": "body", "pointSize": 17, "lineHeight": 20.29,
//!               "ascender": 16.2, "descender": -4.1, "leading": 0 }],
//!   "fixtures": [{ "file": "layout/L01_VStackAlignment.swift", "preview": 0, "status": "ok",
//!                  "frames": [{ "id": "leading-1", "frame": [115, 230.33, 60, 20.33],
//!                               "ax": [115, 230.33, 60, 20.33] }] }]
//! }
//! ```
//! Frames are `[x, y, width, height]` in points, in window coordinates (the SwiftUI global
//! coordinate space of the root hosting controller). `ax` is the accessibility frame of the
//! element with the same identifier, when there is one (a cross-check of the probe).

use serde_json::Value;
use swiftpeek_layout::Rect;

/// Format tag of the reference files.
pub const FORMAT: &str = "swiftpeek-conformance/1";

/// What the harness recorded on one simulated device.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reference {
    /// SwiftPeek device profile id.
    pub device: String,
    /// `iOS 18.4 · iPhone 16 Pro · Xcode 16.4`, as recorded.
    pub system: String,
    /// Screen size and scale.
    pub screen: Option<ScreenInfo>,
    /// Safe-area insets of the key window: top, left, bottom, right.
    pub safe_area: Option<[f32; 4]>,
    /// Status bar frame.
    pub status_bar: Option<Rect>,
    /// Named system bar frames (`navigationBar`, `navigationBarLarge`, `tabBar`, `toolbar`).
    pub chrome: Vec<(String, Rect)>,
    /// Font metrics of the text styles at the default size category.
    pub fonts: Vec<FontMetrics>,
    /// Per-preview frames.
    pub fixtures: Vec<RefFixture>,
}

/// Screen of the simulated device.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScreenInfo {
    /// Width in points.
    pub width: f32,
    /// Height in points.
    pub height: f32,
    /// Pixels per point.
    pub scale: f32,
    /// Display corner radius, when the simulator exposes it.
    pub corner_radius: Option<f32>,
}

/// `UIFont.preferredFont(forTextStyle:)` metrics.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FontMetrics {
    /// SwiftUI style name (`largeTitle`, `body`…).
    pub style: String,
    /// Point size.
    pub point_size: f32,
    /// Line height (ascender − descender + leading).
    pub line_height: f32,
    /// Ascender.
    pub ascender: f32,
    /// Descender (negative).
    pub descender: f32,
    /// Leading.
    pub leading: f32,
}

/// One preview as the simulator laid it out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RefFixture {
    /// Fixture path under `fixtures/`.
    pub file: String,
    /// Preview index.
    pub preview: usize,
    /// `ok`, or why the preview was not measured.
    pub status: String,
    /// The frames of the identified views (several for an identifier used more than once).
    pub frames: Vec<RefFrame>,
}

/// The frame of one identified view.
#[derive(Debug, Clone, PartialEq)]
pub struct RefFrame {
    /// Accessibility identifier.
    pub id: String,
    /// Global frame recorded by the probe.
    pub frame: Rect,
    /// Accessibility frame of an element with that identifier.
    pub ax: Option<Rect>,
}

/// Parses a reference file.
///
/// # Errors
/// Invalid JSON, another format, or a missing device.
pub fn parse(text: &str) -> Result<Reference, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("invalid JSON: {e}"))?;
    let format = v.get("format").and_then(Value::as_str).unwrap_or("");
    if format != FORMAT {
        return Err(format!("format is {format:?}, expected {FORMAT:?}"));
    }
    let device = v
        .get("device")
        .and_then(Value::as_str)
        .ok_or("missing \"device\"")?
        .to_owned();
    let system = v.get("system").map_or_else(String::new, |s| {
        let field = |k: &str| s.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        let mut parts = Vec::new();
        let os = format!("{} {}", field("name"), field("version"));
        if !os.trim().is_empty() {
            parts.push(os.trim().to_owned());
        }
        for k in ["model", "xcode"] {
            let f = field(k);
            if !f.is_empty() {
                parts.push(if k == "xcode" {
                    format!("Xcode {f}")
                } else {
                    f
                });
            }
        }
        parts.join(" · ")
    });
    let screen = v.get("screen").map(|s| ScreenInfo {
        width: num(s.get("width")),
        height: num(s.get("height")),
        scale: num(s.get("scale")),
        corner_radius: s.get("cornerRadius").and_then(Value::as_f64).map(to_f32),
    });
    let safe_area = v.get("safeArea").map(|s| {
        [
            num(s.get("top")),
            num(s.get("left")),
            num(s.get("bottom")),
            num(s.get("right")),
        ]
    });
    let chrome = v
        .get("chrome")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(k, r)| rect(r).map(|r| (k.clone(), r)))
                .collect()
        })
        .unwrap_or_default();
    let fonts = array(&v, "fonts")
        .iter()
        .map(|f| FontMetrics {
            style: f
                .get("style")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            point_size: num(f.get("pointSize")),
            line_height: num(f.get("lineHeight")),
            ascender: num(f.get("ascender")),
            descender: num(f.get("descender")),
            leading: num(f.get("leading")),
        })
        .collect();
    let fixtures = array(&v, "fixtures")
        .iter()
        .map(|f| RefFixture {
            file: f
                .get("file")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            preview: f
                .get("preview")
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(0),
            status: f
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("ok")
                .to_owned(),
            frames: array(f, "frames")
                .iter()
                .filter_map(|e| {
                    Some(RefFrame {
                        id: e.get("id")?.as_str()?.to_owned(),
                        frame: rect(e.get("frame")?)?,
                        ax: e.get("ax").and_then(rect),
                    })
                })
                .collect(),
        })
        .collect();
    Ok(Reference {
        device,
        system,
        screen,
        safe_area,
        status_bar: v.get("statusBar").and_then(rect),
        chrome,
        fonts,
        fixtures,
    })
}

fn array<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

#[allow(clippy::cast_possible_truncation)]
fn to_f32(v: f64) -> f32 {
    if v.is_finite() { v as f32 } else { 0.0 }
}

fn num(v: Option<&Value>) -> f32 {
    v.and_then(Value::as_f64).map_or(0.0, to_f32)
}

/// `[x, y, width, height]`.
fn rect(v: &Value) -> Option<Rect> {
    let a = v.as_array()?;
    let n = |i: usize| a.get(i).and_then(Value::as_f64).map(to_f32);
    if a.len() != 4 {
        return None;
    }
    Some(Rect::new(n(0)?, n(1)?, n(2)?, n(3)?))
}
