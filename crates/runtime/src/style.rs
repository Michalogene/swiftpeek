//! Resolution of registry values into drawing data: system colors (light and dark), shape
//! styles and gradients, fonts, alignments, edges and unit points.

use std::rc::Rc;

use swiftpeek_interp::Value;
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Alignment, Edges, HAlign, Insets, VAlign};
use swiftpeek_render::Color;
use swiftpeek_text::{
    Design, DynamicTypeSize, FontSpec, TextStyle, scaled_value, style_spec_at, tracking_for_size,
};

use crate::tree::{Fill, ShapeKind, UnitPoint};

/// Light or dark appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Scheme {
    /// Light.
    #[default]
    Light,
    /// Dark.
    Dark,
}

impl Scheme {
    /// `light` / `dark`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// The registry native behind a value.
pub(crate) fn native(v: &Value) -> Option<&Rc<NativeValue>> {
    match v {
        Value::Native(n) => Some(n),
        _ => None,
    }
}

/// A number argument.
pub(crate) fn number(v: &Value) -> Option<f32> {
    match v {
        Value::Int(i) => Some(*i as f32),
        Value::Double(d) if d.is_finite() => Some(*d as f32),
        Value::Double(d) if d.is_infinite() => Some(if *d > 0.0 { f32::INFINITY } else { 0.0 }),
        _ => None,
    }
}

/// Clockwise quarter turns (0…3) of an `Angle` that is a multiple of 90°
/// (`.degrees(-90)`, `.radians(.pi / 2)`, `Angle(degrees: 180)`); `None` for other angles.
pub(crate) fn quarter_turns(v: &Value) -> Option<u8> {
    let n = native(v)?;
    let degrees = match (n.member.as_ref(), n.arg("degrees"), n.arg("radians")) {
        (_, Some(d), _) => f64::from(number(d)?),
        (_, None, Some(r)) => f64::from(number(r)?) * 180.0 / std::f64::consts::PI,
        ("zero", None, None) => 0.0,
        _ => return None,
    };
    let quarters = degrees / 90.0;
    let rounded = quarters.round();
    if (quarters - rounded).abs() > 1e-4 || !rounded.is_finite() || rounded.abs() > 1e6 {
        return None;
    }
    #[allow(clippy::cast_possible_truncation)]
    let q = (rounded as i64).rem_euclid(4);
    u8::try_from(q).ok()
}

/// An `Angle` in turns.
pub(crate) fn angle_turns(v: &Value) -> Option<f32> {
    let n = native(v)?;
    let degrees = match swiftpeek_interp::geometry::member(n, "degrees")? {
        Value::Double(d) if d.is_finite() => d,
        _ => return None,
    };
    #[allow(clippy::cast_possible_truncation)]
    let turns = (degrees / 360.0) as f32;
    Some(turns)
}

fn hex(rgb: u32, a: f32) -> Color {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color::rgb8(r, g, b, a)
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::rgb8(r, g, b, a)
}

/// A system color by SwiftUI / UIKit name, in `scheme` (iOS 17 values).
#[must_use]
pub fn system_color(name: &str, scheme: Scheme) -> Option<Color> {
    let dark = scheme == Scheme::Dark;
    let pick = |l: Color, d: Color| if dark { d } else { l };
    Some(match name {
        "black" => Color::BLACK,
        "white" => Color::WHITE,
        "clear" => Color::CLEAR,
        "red" | "systemRed" => pick(hex(0xFF3B30, 1.0), hex(0xFF453A, 1.0)),
        "orange" | "systemOrange" => pick(hex(0xFF9500, 1.0), hex(0xFF9F0A, 1.0)),
        "yellow" | "systemYellow" => pick(hex(0xFFCC00, 1.0), hex(0xFFD60A, 1.0)),
        "green" | "systemGreen" => pick(hex(0x34C759, 1.0), hex(0x30D158, 1.0)),
        "mint" | "systemMint" => pick(hex(0x00C7BE, 1.0), hex(0x63E6E2, 1.0)),
        "teal" | "systemTeal" => pick(hex(0x30B0C7, 1.0), hex(0x40CBE0, 1.0)),
        "cyan" | "systemCyan" => pick(hex(0x32ADE6, 1.0), hex(0x64D2FF, 1.0)),
        "blue" | "systemBlue" | "accentColor" | "tint" | "link" => {
            pick(hex(0x007AFF, 1.0), hex(0x0A84FF, 1.0))
        }
        "indigo" | "systemIndigo" => pick(hex(0x5856D6, 1.0), hex(0x5E5CE6, 1.0)),
        "purple" | "systemPurple" => pick(hex(0xAF52DE, 1.0), hex(0xBF5AF2, 1.0)),
        "pink" | "systemPink" => pick(hex(0xFF2D55, 1.0), hex(0xFF375F, 1.0)),
        "brown" | "systemBrown" => pick(hex(0xA2845E, 1.0), hex(0xAC8E68, 1.0)),
        "gray" | "grey" | "systemGray" => hex(0x8E8E93, 1.0),
        "systemGray2" => pick(hex(0xAEAEB2, 1.0), hex(0x636366, 1.0)),
        "systemGray3" => pick(hex(0xC7C7CC, 1.0), hex(0x48484A, 1.0)),
        "systemGray4" => pick(hex(0xD1D1D6, 1.0), hex(0x3A3A3C, 1.0)),
        "systemGray5" => pick(hex(0xE5E5EA, 1.0), hex(0x2C2C2E, 1.0)),
        "systemGray6" => pick(hex(0xF2F2F7, 1.0), hex(0x1C1C1E, 1.0)),
        "primary" | "label" => pick(Color::BLACK, Color::WHITE),
        "lightGray" => hex(0xAAAAAA, 1.0),
        "darkGray" => hex(0x555555, 1.0),
        "magenta" => hex(0xFF00FF, 1.0),
        "lightText" => Color::rgba(1.0, 1.0, 1.0, 0.6),
        "darkText" => Color::BLACK,
        "tintColor" => return system_color("systemBlue", scheme),
        "secondary" | "secondaryLabel" => pick(rgba(60, 60, 67, 0.6), rgba(235, 235, 245, 0.6)),
        "tertiary" | "tertiaryLabel" | "placeholderText" => {
            pick(rgba(60, 60, 67, 0.3), rgba(235, 235, 245, 0.3))
        }
        "quaternary" | "quaternaryLabel" => pick(rgba(60, 60, 67, 0.18), rgba(235, 235, 245, 0.16)),
        "quinary" => pick(rgba(60, 60, 67, 0.1), rgba(235, 235, 245, 0.1)),
        "systemBackground" | "background" => pick(Color::WHITE, Color::BLACK),
        "secondarySystemBackground" => pick(hex(0xF2F2F7, 1.0), hex(0x1C1C1E, 1.0)),
        "tertiarySystemBackground" => pick(Color::WHITE, hex(0x2C2C2E, 1.0)),
        "systemGroupedBackground" => pick(hex(0xF2F2F7, 1.0), Color::BLACK),
        "secondarySystemGroupedBackground" => pick(Color::WHITE, hex(0x1C1C1E, 1.0)),
        "tertiarySystemGroupedBackground" => pick(hex(0xF2F2F7, 1.0), hex(0x2C2C2E, 1.0)),
        "separator" => pick(rgba(60, 60, 67, 0.29), rgba(84, 84, 88, 0.6)),
        "opaqueSeparator" => pick(hex(0xC6C6C8, 1.0), hex(0x38383A, 1.0)),
        "systemFill" | "fill" => pick(rgba(120, 120, 128, 0.2), rgba(120, 120, 128, 0.36)),
        "secondarySystemFill" => pick(rgba(120, 120, 128, 0.16), rgba(120, 120, 128, 0.32)),
        "tertiarySystemFill" => pick(rgba(118, 118, 128, 0.12), rgba(118, 118, 128, 0.24)),
        "quaternarySystemFill" => pick(rgba(116, 116, 128, 0.08), rgba(118, 118, 128, 0.18)),
        _ => return None,
    })
}

/// A system color as iOS `ios` draws it: iOS 26 renewed the vivid colors (HIG iOS 26
/// palette; blue `#0088FF` / `#0091FF` and green measured in the iOS 26.2 Simulator, Stage
/// 13c); the gray, label, background, separator and fill colors are unchanged.
#[must_use]
pub fn system_color_for(name: &str, scheme: Scheme, ios: u8) -> Option<Color> {
    if ios >= 26 {
        let dark = scheme == Scheme::Dark;
        let pick = |l: u32, d: u32| hex(if dark { d } else { l }, 1.0);
        let c = match name {
            "red" | "systemRed" => Some(pick(0xFF383C, 0xFF4245)),
            "orange" | "systemOrange" => Some(pick(0xFF8D28, 0xFF9230)),
            "yellow" | "systemYellow" => Some(pick(0xFFCC00, 0xFFD600)),
            "green" | "systemGreen" => Some(pick(0x34C759, 0x30D158)),
            "mint" | "systemMint" => Some(pick(0x00C8B3, 0x00DAC3)),
            "teal" | "systemTeal" => Some(pick(0x00C3D0, 0x00D2E0)),
            "cyan" | "systemCyan" => Some(pick(0x00C0E8, 0x3CD3FE)),
            "blue" | "systemBlue" | "accentColor" | "tint" | "link" => {
                Some(pick(0x0088FF, 0x0091FF))
            }
            "indigo" | "systemIndigo" => Some(pick(0x6155F5, 0x6D7CFF)),
            "purple" | "systemPurple" => Some(pick(0xCB30E0, 0xDB34F2)),
            "pink" | "systemPink" => Some(pick(0xFF2D55, 0xFF375F)),
            "brown" | "systemBrown" => Some(pick(0xAC7F5E, 0xB78A66)),
            _ => None,
        };
        if c.is_some() {
            return c;
        }
    }
    system_color(name, scheme)
}

/// HSB → RGB (all components in `0…1`).
fn hsb(h: f32, s: f32, b: f32) -> (f32, f32, f32) {
    let h = (h.rem_euclid(1.0)) * 6.0;
    let c = b * s;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let (r, g, bl) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = b - c;
    (r + m, g + m, bl + m)
}

/// Context for resolving styles: appearance, current foreground and tint, the project's
/// color assets.
#[derive(Debug, Clone)]
pub(crate) struct StyleCtx<'a> {
    pub(crate) scheme: Scheme,
    /// The project's assets (`Color("Brand")`); `None`: no catalog colors.
    pub(crate) assets: Option<&'a crate::assets::Assets>,
    /// The iOS major whose palette system colors take.
    pub(crate) ios: u8,
    pub(crate) foreground: Option<Fill>,
    /// `.backgroundStyle(_:)`.
    pub(crate) background: Option<Fill>,
    pub(crate) tint: Color,
}

/// Why a style could not be fully resolved (reported as a diagnostic by the caller).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StyleIssue {
    /// A named color from the asset catalog.
    MissingColorAsset(String),
    /// Approximated (material, angular gradient…).
    Approximated(String),
    /// `Font.custom` names a font the project does not ship.
    MissingFont(String),
    /// `Font.custom` names an iOS system font SwiftPeek cannot bundle.
    SystemFont(String),
}

/// Resolves a `Color` value.
pub(crate) fn color(v: &Value, cx: &StyleCtx<'_>, issues: &mut Vec<StyleIssue>) -> Option<Color> {
    match fill(v, cx, issues)? {
        Fill::Color(c) => Some(c),
        other => Some(other.main_color()),
    }
}

pub(crate) fn arg_f(n: &NativeValue, name: &str) -> Option<f32> {
    n.arg(name).and_then(number)
}

/// Resolves a `ShapeStyle` value: colors, hierarchical styles, gradients, materials.
pub(crate) fn fill(v: &Value, cx: &StyleCtx<'_>, issues: &mut Vec<StyleIssue>) -> Option<Fill> {
    // `Color.Resolved` (prelude): red, green, blue, opacity.
    if let Value::Struct(s) = v
        && s.ty.name.ends_with("Resolved")
    {
        let part = |k: &str| s.fields.get(s.ty.field_index(k)?).and_then(number);
        let c = Color::rgba(
            part("red")?,
            part("green")?,
            part("blue")?,
            part("opacity")?,
        );
        return Some(Fill::Color(c.clamped()));
    }
    let n = native(v)?;
    let ty: &str = &n.ty;
    let member: &str = &n.member;
    // Modifiers of styles: `.opacity`, `.secondary` of a color, `.gradient`.
    if let Some(recv) = n.recv.as_ref() {
        match member {
            "opacity" => {
                let base = fill(recv, cx, issues)?;
                let o = n.args.first().and_then(|(_, a)| number(a)).unwrap_or(1.0);
                return Some(base.with_opacity(o));
            }
            // `.background.secondary`: the system's backgrounds, not a transparent one.
            "secondary" | "tertiary" | "quaternary" | "quinary"
                if cx.background.is_none()
                    && matches!(recv, Value::Native(b) if &*b.ty == "BackgroundStyle") =>
            {
                let name = if member == "secondary" {
                    "secondarySystemBackground"
                } else {
                    "tertiarySystemBackground"
                };
                return system_color(name, cx.scheme).map(Fill::Color);
            }
            "secondary" | "tertiary" | "quaternary" | "quinary" => {
                let base = fill(recv, cx, issues)?;
                let o = match member {
                    "secondary" => 0.6,
                    "tertiary" => 0.3,
                    "quaternary" => 0.18,
                    _ => 0.1,
                };
                return Some(base.with_opacity(o));
            }
            "gradient" => {
                let base = fill(recv, cx, issues)?.main_color();
                let lighter = Color::rgba(
                    base.r + (1.0 - base.r) * 0.12,
                    base.g + (1.0 - base.g) * 0.12,
                    base.b + (1.0 - base.b) * 0.12,
                    base.a,
                );
                return Some(Fill::Linear {
                    stops: vec![(0.0, lighter), (1.0, base)],
                    start: UnitPoint::new(0.5, 0.0),
                    end: UnitPoint::new(0.5, 1.0),
                });
            }
            "mix" => {
                let a = fill(recv, cx, issues)?.main_color();
                let b = n
                    .arg("color")
                    .and_then(|c| color(c, cx, issues))
                    .unwrap_or(a);
                let t = arg_f(n, "fraction").unwrap_or(0.5).clamp(0.0, 1.0);
                let l = |x: f32, y: f32| x + (y - x) * t;
                return Some(Fill::Color(Color::rgba(
                    l(a.r, b.r),
                    l(a.g, b.g),
                    l(a.b, b.b),
                    l(a.a, b.a),
                )));
            }
            "withAlphaComponent" => {
                let mut c = fill(recv, cx, issues)?.main_color();
                let a = n.args.first().and_then(|(_, a)| number(a)).unwrap_or(1.0);
                c.a = if a.is_nan() { 1.0 } else { a.clamp(0.0, 1.0) };
                return Some(Fill::Color(c));
            }
            "shadow" | "cgColor" | "resolvedColor" => return fill(recv, cx, issues),
            _ => {}
        }
    }
    match (ty, member) {
        ("Color" | "UIColor" | "ColorResource", "init") => {
            // `Color("Brand")`, `UIColor(named: "Brand")`: a color set of the catalogs.
            let named = match n.arg("name").or_else(|| n.arg("named")) {
                Some(Value::Str(name)) => Some(name),
                _ => None,
            };
            if let Some(name) = named {
                let found = cx
                    .assets
                    .and_then(|a| a.color(name, cx.scheme == Scheme::Dark));
                return Some(Fill::Color(match found {
                    Some(crate::assets::AssetColor::Rgba(c)) => c,
                    Some(crate::assets::AssetColor::System(s)) => {
                        system_color_for(&s, cx.scheme, cx.ios).unwrap_or(hex(0x8E8E93, 1.0))
                    }
                    None => {
                        issues.push(StyleIssue::MissingColorAsset(name.to_string()));
                        hex(0x8E8E93, 1.0)
                    }
                }));
            }
            for key in ["uiColor", "color", "cgColor", "resource", "resolved"] {
                if let Some(inner) = n.arg(key) {
                    return fill(inner, cx, issues);
                }
            }
            // `UIColor(dynamicProvider:)`, its closure run for each appearance.
            if let (Some(light), Some(dark)) = (n.arg("light"), n.arg("dark")) {
                let pick = if cx.scheme == Scheme::Dark {
                    dark
                } else {
                    light
                };
                return fill(pick, cx, issues);
            }
            let o = arg_f(n, "opacity")
                .or_else(|| arg_f(n, "alpha"))
                .unwrap_or(1.0);
            if let (Some(r), Some(g), Some(b)) =
                (arg_f(n, "red"), arg_f(n, "green"), arg_f(n, "blue"))
            {
                return Some(Fill::Color(Color::rgba(r, g, b, o).clamped()));
            }
            if let Some(w) = arg_f(n, "white") {
                return Some(Fill::Color(Color::rgba(w, w, w, o).clamped()));
            }
            if let (Some(h), Some(s), Some(b)) = (
                arg_f(n, "hue"),
                arg_f(n, "saturation"),
                arg_f(n, "brightness"),
            ) {
                let (r, g, bl) = hsb(h, s.clamp(0.0, 1.0), b.clamp(0.0, 1.0));
                return Some(Fill::Color(Color::rgba(r, g, bl, o).clamped()));
            }
            None
        }
        ("Color" | "UIColor", name) => system_color_for(name, cx.scheme, cx.ios).map(Fill::Color),
        ("HierarchicalShapeStyle", level) => {
            let base = cx.foreground.clone().unwrap_or_else(|| {
                Fill::Color(system_color("primary", cx.scheme).unwrap_or(Color::BLACK))
            });
            let is_label = matches!(&base, Fill::Color(c) if *c == system_color("primary", cx.scheme).unwrap_or(Color::BLACK));
            if level == "primary" {
                return Some(base);
            }
            if is_label {
                return system_color(level, cx.scheme).map(Fill::Color);
            }
            let o = match level {
                "secondary" => 0.6,
                "tertiary" => 0.3,
                "quaternary" => 0.18,
                _ => 0.1,
            };
            Some(base.with_opacity(o))
        }
        ("AnyShapeStyle", _) => fill(&n.args.first()?.1, cx, issues),
        ("TintShapeStyle", _) => Some(Fill::Color(cx.tint)),
        ("ForegroundStyle", _) => Some(cx.foreground.clone().unwrap_or_else(|| {
            Fill::Color(system_color("primary", cx.scheme).unwrap_or(Color::BLACK))
        })),
        ("BackgroundStyle", _) => match &cx.background {
            Some(f) => Some(f.clone()),
            None => system_color("systemBackground", cx.scheme).map(Fill::Color),
        },
        ("SeparatorShapeStyle", _) => system_color("separator", cx.scheme).map(Fill::Color),
        ("FillShapeStyle", _) => system_color("systemFill", cx.scheme).map(Fill::Color),
        ("Material", name) => {
            let a = match name {
                "ultraThinMaterial" => 0.55,
                "thinMaterial" => 0.7,
                "regularMaterial" | "bar" => 0.8,
                _ => 0.9,
            };
            Some(Fill::Material {
                tint: match cx.scheme {
                    Scheme::Light => Color::rgba(0.97, 0.97, 0.97, a),
                    Scheme::Dark => Color::rgba(0.15, 0.15, 0.16, a),
                },
                opacity: 1.0,
            })
        }
        ("LinearGradient", _) => {
            let stops = gradient_stops(n, cx, issues);
            let start = n
                .arg("startPoint")
                .and_then(unit_point)
                .unwrap_or(UnitPoint::new(0.5, 0.0));
            let end = n
                .arg("endPoint")
                .and_then(unit_point)
                .unwrap_or(UnitPoint::new(0.5, 1.0));
            Some(Fill::Linear { stops, start, end })
        }
        ("RadialGradient", _) => {
            let stops = gradient_stops(n, cx, issues);
            Some(Fill::Radial {
                stops,
                center: n
                    .arg("center")
                    .and_then(unit_point)
                    .unwrap_or(UnitPoint::new(0.5, 0.5)),
                start_radius: arg_f(n, "startRadius").unwrap_or(0.0),
                end_radius: arg_f(n, "endRadius").unwrap_or(100.0),
            })
        }
        ("AngularGradient", _) => {
            let stops = gradient_stops(n, cx, issues);
            let angle = |k: &str| n.arg(k).and_then(angle_turns);
            let start = angle("startAngle")
                .or_else(|| angle("angle"))
                .unwrap_or(0.0);
            let end = angle("endAngle").unwrap_or(start);
            // Without angles (or with equal ones): a full turn.
            let end = if end == start { start + 1.0 } else { end };
            Some(Fill::Angular {
                stops,
                center: n
                    .arg("center")
                    .and_then(unit_point)
                    .unwrap_or(UnitPoint::new(0.5, 0.5)),
                start,
                end,
            })
        }
        ("EllipticalGradient", _) => {
            issues.push(StyleIssue::Approximated(format!("`{ty}`")));
            let stops = gradient_stops(n, cx, issues);
            Some(Fill::Linear {
                stops,
                start: UnitPoint::new(0.0, 0.5),
                end: UnitPoint::new(1.0, 0.5),
            })
        }
        ("AnyGradient" | "Gradient", _) => {
            let stops = gradient_stops(n, cx, issues);
            Some(Fill::Linear {
                stops,
                start: UnitPoint::new(0.5, 0.0),
                end: UnitPoint::new(0.5, 1.0),
            })
        }
        _ => None,
    }
}

/// Stops of a gradient from `colors:`, `stops:` or `gradient:`.
fn gradient_stops(
    n: &NativeValue,
    cx: &StyleCtx<'_>,
    issues: &mut Vec<StyleIssue>,
) -> Vec<(f32, Color)> {
    if let Some(Value::Native(g)) = n.arg("gradient") {
        return gradient_stops(g, cx, issues);
    }
    if let Some(Value::Array(colors)) = n.arg("colors") {
        let cs: Vec<Color> = colors.iter().filter_map(|c| color(c, cx, issues)).collect();
        let last = cs.len().saturating_sub(1).max(1) as f32;
        return cs
            .into_iter()
            .enumerate()
            .map(|(i, c)| (i as f32 / last, c))
            .collect();
    }
    if let Some(Value::Array(stops)) = n.arg("stops") {
        return stops
            .iter()
            .filter_map(|s| {
                let s = native(s)?;
                let c = color(s.arg("color")?, cx, issues)?;
                Some((s.arg("location").and_then(number).unwrap_or(0.0), c))
            })
            .collect();
    }
    Vec::new()
}

/// A `UnitPoint` value.
pub(crate) fn unit_point(v: &Value) -> Option<UnitPoint> {
    let n = native(v)?;
    Some(match &*n.member {
        "init" => UnitPoint::new(arg_f(n, "x")?, arg_f(n, "y")?),
        "zero" | "topLeading" => UnitPoint::new(0.0, 0.0),
        "center" => UnitPoint::new(0.5, 0.5),
        "leading" => UnitPoint::new(0.0, 0.5),
        "trailing" => UnitPoint::new(1.0, 0.5),
        "top" => UnitPoint::new(0.5, 0.0),
        "bottom" => UnitPoint::new(0.5, 1.0),
        "topTrailing" => UnitPoint::new(1.0, 0.0),
        "bottomLeading" => UnitPoint::new(0.0, 1.0),
        "bottomTrailing" => UnitPoint::new(1.0, 1.0),
        _ => return None,
    })
}

/// An `Alignment`, `HorizontalAlignment` or `VerticalAlignment` value.
pub(crate) fn alignment(v: &Value) -> Option<Alignment> {
    let n = native(v)?;
    let m: &str = &n.member;
    let h = |a| Alignment::new(a, VAlign::Center);
    let v_ = |a| Alignment::new(HAlign::Center, a);
    Some(match (&*n.ty, m) {
        ("HorizontalAlignment", "leading") => h(HAlign::Leading),
        ("HorizontalAlignment", "trailing") => h(HAlign::Trailing),
        ("HorizontalAlignment", _) => h(HAlign::Center),
        ("VerticalAlignment", "top") => v_(VAlign::Top),
        ("VerticalAlignment", "bottom") => v_(VAlign::Bottom),
        ("VerticalAlignment", "firstTextBaseline") => v_(VAlign::FirstBaseline),
        ("VerticalAlignment", "lastTextBaseline") => v_(VAlign::LastBaseline),
        ("VerticalAlignment", _) => v_(VAlign::Center),
        (_, "center") => Alignment::CENTER,
        (_, "leading") => Alignment::new(HAlign::Leading, VAlign::Center),
        (_, "trailing") => Alignment::new(HAlign::Trailing, VAlign::Center),
        (_, "top") => Alignment::new(HAlign::Center, VAlign::Top),
        (_, "bottom") => Alignment::new(HAlign::Center, VAlign::Bottom),
        (_, "topLeading") => Alignment::new(HAlign::Leading, VAlign::Top),
        (_, "topTrailing") => Alignment::new(HAlign::Trailing, VAlign::Top),
        (_, "bottomLeading") => Alignment::new(HAlign::Leading, VAlign::Bottom),
        (_, "bottomTrailing") => Alignment::new(HAlign::Trailing, VAlign::Bottom),
        (_, "leadingFirstTextBaseline") => Alignment::new(HAlign::Leading, VAlign::FirstBaseline),
        (_, "centerFirstTextBaseline") => Alignment::new(HAlign::Center, VAlign::FirstBaseline),
        (_, "trailingFirstTextBaseline") => Alignment::new(HAlign::Trailing, VAlign::FirstBaseline),
        (_, "leadingLastTextBaseline") => Alignment::new(HAlign::Leading, VAlign::LastBaseline),
        (_, "centerLastTextBaseline") => Alignment::new(HAlign::Center, VAlign::LastBaseline),
        (_, "trailingLastTextBaseline") => Alignment::new(HAlign::Trailing, VAlign::LastBaseline),
        (_, "firstTextBaseline") => Alignment::new(HAlign::Center, VAlign::FirstBaseline),
        (_, "lastTextBaseline") => Alignment::new(HAlign::Center, VAlign::LastBaseline),
        _ => return None,
    })
}

/// An `Edge.Set` value (a single member or an array of members).
pub(crate) fn edges(v: &Value) -> Edges {
    match v {
        Value::Array(items) => items.iter().fold(Edges::NONE, |a, e| a.union(edges(e))),
        Value::Native(n) => match &*n.member {
            "all" => Edges::ALL,
            "top" => Edges::TOP,
            "bottom" => Edges::BOTTOM,
            "leading" => Edges::LEADING,
            "trailing" => Edges::TRAILING,
            "horizontal" => Edges::HORIZONTAL,
            "vertical" => Edges::VERTICAL,
            _ => Edges::NONE,
        },
        _ => Edges::NONE,
    }
}

/// `EdgeInsets(top:leading:bottom:trailing:)`.
pub(crate) fn insets(v: &Value) -> Option<Insets> {
    let n = native(v)?;
    (&*n.ty == "EdgeInsets").then(|| {
        Insets::new(
            arg_f(n, "top").unwrap_or(0.0),
            arg_f(n, "leading").unwrap_or(0.0),
            arg_f(n, "bottom").unwrap_or(0.0),
            arg_f(n, "trailing").unwrap_or(0.0),
        )
    })
}

/// A shape value (`Circle()`, `RoundedRectangle(cornerRadius: 12)`, `.capsule`).
pub(crate) fn shape(v: &Value) -> Option<ShapeKind> {
    let n = native(v)?;
    // A styled shape (`Circle().fill(.red)`) used as a shape.
    if let Some(recv) = n.recv.as_ref()
        && n.member.as_ref() != "init"
    {
        return shape(recv);
    }
    let continuous = |n: &NativeValue| !matches!(n.arg("style"), Some(Value::Native(s)) if &*s.member == "circular");
    Some(match (&*n.ty, &*n.member) {
        (_, "rect") if n.arg("cornerRadius").is_some() => ShapeKind::RoundedRect {
            radius: arg_f(n, "cornerRadius").unwrap_or(0.0),
            continuous: continuous(n),
        },
        ("Rectangle", _) | (_, "rect") => ShapeKind::Rect,
        ("RoundedRectangle", "init") => {
            let radius = arg_f(n, "cornerRadius")
                .or_else(|| {
                    n.arg("cornerSize")
                        .and_then(native)
                        .and_then(|s| arg_f(s, "width"))
                })
                .unwrap_or(0.0);
            ShapeKind::RoundedRect {
                radius,
                continuous: continuous(n),
            }
        }
        ("UnevenRoundedRectangle", _) => {
            let radius = [
                "topLeadingRadius",
                "topTrailingRadius",
                "bottomLeadingRadius",
                "bottomTrailingRadius",
            ]
            .iter()
            .filter_map(|k| arg_f(n, k))
            .fold(0.0f32, f32::max);
            ShapeKind::RoundedRect {
                radius,
                continuous: continuous(n),
            }
        }
        ("Circle", _) | (_, "circle") => ShapeKind::Circle,
        ("Ellipse", _) | (_, "ellipse") => ShapeKind::Ellipse,
        ("Capsule", _) | (_, "capsule") => ShapeKind::Capsule,
        _ => return None,
    })
}

/// A `Font` value, unresolved: a base and the modifiers applied to it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct FontDesc {
    /// Text style or explicit size.
    pub(crate) base: Option<FontBase>,
    /// Weight override.
    pub(crate) weight: Option<f32>,
    /// Design override.
    pub(crate) design: Option<Design>,
    /// Italic.
    pub(crate) italic: bool,
    /// Tabular digits.
    pub(crate) monospaced_digits: bool,
    /// A face of the project's fonts (`Font.custom`).
    pub(crate) face: Option<FaceRef>,
}

/// A project font face chosen by `Font.custom` and its own weight and slant (the defaults
/// `.bold()` / `.italic()` change).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FaceRef {
    pub(crate) id: swiftpeek_text::FaceId,
    pub(crate) weight: f32,
    pub(crate) italic: bool,
}

/// Families installed on iOS that SwiftPeek cannot bundle (Apple's or licensed fonts):
/// `Font.custom` with one of them falls back to the bundled font, reported as info.
const IOS_FAMILIES: &[&str] = &[
    "americantypewriter",
    "arial",
    "arialroundedmtbold",
    "avenir",
    "avenirnext",
    "avenirnextcondensed",
    "baskerville",
    "bodoni72",
    "bradleyhand",
    "chalkboardse",
    "chalkduster",
    "charter",
    "cochin",
    "copperplate",
    "courier",
    "couriernew",
    "damascus",
    "didot",
    "euphemiaucas",
    "futura",
    "georgia",
    "gillsans",
    "helvetica",
    "helveticaneue",
    "hoeflertext",
    "kailasa",
    "markerfelt",
    "menlo",
    "newyork",
    "noteworthy",
    "optima",
    "palatino",
    "papyrus",
    "partylet",
    "rockwell",
    "savoyelet",
    "sfcompact",
    "sfmono",
    "sfpro",
    "sfprodisplay",
    "sfprorounded",
    "sfprotext",
    "snellroundhand",
    "symbol",
    "timesnewroman",
    "trebuchetms",
    "verdana",
    "zapfino",
];

/// `name` is (a face of) a font family that ships with iOS.
fn ios_font(name: &str) -> bool {
    let family = name.split('-').next().unwrap_or(name);
    let key: String = family
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    key.starts_with('.') || IOS_FAMILIES.contains(&key.as_str())
}

/// The base of a font.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum FontBase {
    /// A Dynamic Type style.
    Style(TextStyle),
    /// A fixed size.
    Size(f32),
    /// A size that grows with Dynamic Type like `relative_to` (`Font.custom(_:size:)` scales
    /// relative to the body).
    Scaled(f32, TextStyle),
}

/// The Dynamic Type size named by a `DynamicTypeSize` or `ContentSizeCategory` value.
pub(crate) fn dynamic_type_size(v: &Value) -> Option<DynamicTypeSize> {
    let n = native(v)?;
    if n.recv.is_some() {
        return None;
    }
    DynamicTypeSize::from_name(&n.member)
}

/// `.dynamicTypeSize(_:)`: a size, or a range (`...DynamicTypeSize.xxLarge`,
/// `.large ... .accessibility2`) the environment's size is clamped to.
pub(crate) fn clamp_dynamic_type(v: &Value, current: DynamicTypeSize) -> DynamicTypeSize {
    if let Value::Range(r) = v {
        let mut out = current;
        if let Some(lo) = r.lower.as_ref().and_then(dynamic_type_size) {
            out = out.max(lo);
        }
        if let Some(hi) = r.upper.as_ref().and_then(dynamic_type_size) {
            let hi = if r.closed {
                hi
            } else {
                // `..<x`: the size below `x`.
                DynamicTypeSize::ALL
                    .get(hi.index().saturating_sub(1))
                    .copied()
                    .unwrap_or(hi)
            };
            out = out.min(hi);
        }
        return out;
    }
    dynamic_type_size(v).unwrap_or(current)
}

/// A `Font.Weight` value as 100…900.
pub(crate) fn weight(v: &Value) -> Option<f32> {
    let n = native(v)?;
    Some(match &*n.member {
        "ultraLight" => 100.0,
        "thin" => 200.0,
        "light" => 300.0,
        "regular" => 400.0,
        "medium" => 500.0,
        "semibold" => 600.0,
        "bold" => 700.0,
        "heavy" => 800.0,
        "black" => 900.0,
        _ => return None,
    })
}

/// A `Font.Design` value.
pub(crate) fn design(v: &Value) -> Option<Design> {
    let n = native(v)?;
    Some(match &*n.member {
        "default" => Design::Default,
        "rounded" => Design::Rounded,
        "serif" => Design::Serif,
        "monospaced" => Design::Monospaced,
        _ => return None,
    })
}

/// Resolves a `Font` value (`.headline`, `.system(size:weight:design:)`, `.title.bold()`,
/// `.custom("Avenir-Heavy", size: 17)` with the project's `fonts`…).
pub(crate) fn font(
    v: &Value,
    fonts: &swiftpeek_text::FontTable,
    issues: &mut Vec<StyleIssue>,
) -> Option<FontDesc> {
    let n = native(v)?;
    if &*n.ty != "Font" {
        return None;
    }
    if let Some(recv) = n.recv.as_ref() {
        let mut base = font(recv, fonts, issues)?;
        match &*n.member {
            "weight" => base.weight = n.args.first().and_then(|(_, a)| weight(a)).or(base.weight),
            "bold" => base.weight = Some(700.0),
            "italic" => base.italic = true,
            "monospacedDigit" => base.monospaced_digits = true,
            "monospaced" => base.design = Some(Design::Monospaced),
            _ => {}
        }
        return Some(base);
    }
    let member: &str = &n.member;
    if let Some(style) = TextStyle::from_name(member) {
        return Some(FontDesc {
            base: Some(FontBase::Style(style)),
            ..FontDesc::default()
        });
    }
    match member {
        // `Font(uiFont)`: the font a prelude `UIFont` stands for.
        "init" => match n.arg("font") {
            Some(Value::Struct(s)) => {
                font(s.fields.get(s.ty.field_index("_font")?)?, fonts, issues)
            }
            Some(inner) => font(inner, fonts, issues),
            None => None,
        },
        "system" => {
            let base = if let Some(size) = arg_f(n, "size") {
                FontBase::Size(size)
            } else if let Some(Value::Native(s)) = n.arg("style") {
                FontBase::Style(TextStyle::from_name(&s.member).unwrap_or(TextStyle::Body))
            } else {
                FontBase::Style(TextStyle::Body)
            };
            Some(FontDesc {
                base: Some(base),
                weight: n.arg("weight").and_then(weight),
                design: n.arg("design").and_then(design),
                ..FontDesc::default()
            })
        }
        "custom" => {
            let base = if let Some(size) = arg_f(n, "fixedSize") {
                FontBase::Size(size)
            } else {
                let relative = n
                    .arg("relativeTo")
                    .or_else(|| n.arg("textStyle"))
                    .and_then(native)
                    .and_then(|s| TextStyle::from_name(&s.member))
                    .unwrap_or(TextStyle::Body);
                FontBase::Scaled(arg_f(n, "size").unwrap_or(17.0), relative)
            };
            let face = match n.arg("name") {
                Some(Value::Str(name)) => match fonts.find(name) {
                    Some(id) => fonts.face(id).map(|f| FaceRef {
                        id,
                        weight: f.weight,
                        italic: f.italic,
                    }),
                    None => {
                        issues.push(if ios_font(name) {
                            StyleIssue::SystemFont(name.to_string())
                        } else {
                            StyleIssue::MissingFont(name.to_string())
                        });
                        None
                    }
                },
                _ => None,
            };
            Some(FontDesc {
                base: Some(base),
                face,
                ..FontDesc::default()
            })
        }
        _ => None,
    }
}

impl FontDesc {
    /// The resolved font (environment overrides already merged into `self`) at Dynamic Type
    /// size `dt`.
    pub(crate) fn spec(&self, dt: DynamicTypeSize) -> FontSpec {
        let base = match self.base {
            Some(FontBase::Scaled(size, relative)) => {
                Some(FontBase::Size(scaled_value(size, dt, relative)))
            }
            other => other,
        };
        let mut spec = match base {
            Some(FontBase::Style(s)) => style_spec_at(s, dt),
            Some(FontBase::Scaled(size, _) | FontBase::Size(size)) => {
                let size = if size.is_finite() {
                    size.clamp(1.0, 1000.0)
                } else {
                    17.0
                };
                FontSpec {
                    size,
                    weight: 400.0,
                    design: Design::Default,
                    italic: false,
                    // SF's optical tracking; a project font has none.
                    tracking: if self.face.is_some() {
                        0.0
                    } else {
                        tracking_for_size(size)
                    },
                    line_height: None,
                    line_spacing: 0.0,
                    monospaced_digits: false,
                    face: None,
                    language: swiftpeek_text::Language::Other,
                }
            }
            None => style_spec_at(TextStyle::Body, dt),
        };
        if let Some(face) = self.face {
            spec.face = Some(face.id);
            spec.weight = face.weight;
            spec.italic = face.italic;
        }
        if let Some(w) = self.weight {
            spec.weight = w;
        }
        if let Some(d) = self.design
            && self.face.is_none()
        {
            spec.design = d;
        }
        // SF Pro Rounded has no italic: iOS draws it upright.
        spec.italic = (spec.italic || self.italic) && spec.design != Design::Rounded;
        spec.monospaced_digits |= self.monospaced_digits;
        spec
    }
}

/// Black and white pixels: a square of `side` modules stretched to `size` pixels, `scale`
/// pixels per point.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Drawn {
    pub(crate) modules: Vec<bool>,
    pub(crate) side: usize,
    pub(crate) size: (u32, u32),
    pub(crate) scale: f32,
}

impl Drawn {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn of(v: &Value, scale: f32) -> Option<Self> {
        let Value::Struct(s) = v else { return None };
        let field = |name: &str| s.fields.get(s.ty.field_index(name)?);
        let Some(Value::Str(pixels)) = field("_pixels") else {
            return None;
        };
        let modules: Vec<bool> = pixels.chars().map(|c| c == '1').collect();
        let side = modules.len().isqrt();
        let extent = field("extent").and_then(crate::canvas::rect);
        let length = |name: &str, extent: Option<f32>| {
            let v = field(name).and_then(number).or(extent)?;
            (v >= 1.0).then(|| v.min(2048.0) as u32)
        };
        let size = (
            length("width", extent.map(|r| r.width))?,
            length("height", extent.map(|r| r.height))?,
        );
        (side > 0).then_some(Self {
            modules,
            side,
            size,
            scale: scale.max(0.01),
        })
    }

    /// The pixels.
    pub(crate) fn picture(&self) -> swiftpeek_render::Image {
        let (width, height) = self.size;
        let mut rgba = Vec::new();
        let at = |i: u32, n: u32| (i as usize * self.side) / (n.max(1) as usize);
        for y in 0..height {
            for x in 0..width {
                let i = at(y, height) * self.side + at(x, width);
                let black = self.modules.get(i).copied().unwrap_or(false);
                let v = if black { 0 } else { 255 };
                rgba.extend([v, v, v, 255]);
            }
        }
        swiftpeek_render::Image {
            width,
            height,
            rgba,
        }
    }
}

/// Where an image value comes from: an asset of the project or an SF Symbol.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ImageSource {
    /// `Image("logo")`, `Image(.logo)`, `UIImage(named:)`, `UIImage(resource:)`.
    Asset(String),
    /// `UIImage(systemName:)`.
    Symbol(String),
    /// A picture the program made (`CGImage`, `CIImage`).
    Drawn(Drawn),
}

/// The source of an image value: an asset name, an `ImageResource`, a `UIImage` (also after
/// `withRenderingMode`, `withTintColor`…).
pub(crate) fn image_source(v: &Value) -> Option<ImageSource> {
    match v {
        Value::Str(s) => Some(ImageSource::Asset(s.to_string())),
        Value::Native(n) => match (&*n.ty, &*n.member) {
            ("ImageResource", "init") => match n.arg("name") {
                Some(Value::Str(s)) => Some(ImageSource::Asset(s.to_string())),
                _ => None,
            },
            ("UIImage" | "Image", "init") => {
                if let Some(Value::Str(s)) = n.arg("systemName") {
                    return Some(ImageSource::Symbol(s.to_string()));
                }
                if let Some(image) = ["cgImage", "ciImage"].iter().find_map(|k| n.arg(k)) {
                    let scale = n.arg("scale").and_then(number).unwrap_or(1.0);
                    return Drawn::of(image, scale).map(ImageSource::Drawn);
                }
                ["name", "resource", "uiImage"]
                    .into_iter()
                    .find_map(|k| n.arg(k).and_then(image_source))
            }
            ("UIImage", _) => n.recv.as_ref().and_then(image_source),
            _ => None,
        },
        _ => None,
    }
}

/// What the interpreter asks the engine about colors and images (`color.resolve(in:)`,
/// `uiColor.getRed(…)`, `uiImage.size`), answered from the project's assets.
pub(crate) fn style_reader(
    assets: crate::assets::Assets,
    ios: u8,
) -> swiftpeek_interp::StyleReader {
    let assets = Rc::new(assets);
    let images = Rc::clone(&assets);
    swiftpeek_interp::StyleReader {
        color: Rc::new(move |v, dark| {
            let scheme = if dark { Scheme::Dark } else { Scheme::Light };
            let cx = StyleCtx {
                scheme,
                assets: Some(&assets),
                ios,
                foreground: None,
                background: None,
                tint: system_color_for("blue", scheme, ios).unwrap_or(Color::BLACK),
            };
            let c = color(v, &cx, &mut Vec::new())?;
            Some([c.r, c.g, c.b, c.a].map(f64::from))
        }),
        image: Rc::new(move |v| match image_source(v)? {
            ImageSource::Asset(name) => {
                let asset = images.image(&name, false).ok()??;
                let (w, h) = asset.picture.size();
                Some((f64::from(w), f64::from(h)))
            }
            // A symbol at the body size.
            ImageSource::Symbol(_) => Some((20.0, 20.0)),
            ImageSource::Drawn(d) => {
                let points = |v: u32| f64::from(v) / f64::from(d.scale);
                Some((points(d.size.0), points(d.size.1)))
            }
        }),
    }
}
