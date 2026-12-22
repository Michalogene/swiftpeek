//! `hig.contrast`: the WCAG 2 contrast ratio of each text against the pixels actually drawn
//! behind it.
//!
//! The screen is rasterized once without its glyphs (scale 2, deterministic); for each text,
//! its color — opacity of the view and its ancestors applied — is composited over the
//! background pixels sampled under its visible frame, and the ratio is taken at the 10th
//! percentile of the samples, so a gradient or an image behind the text is judged by its
//! worst part without one stray pixel deciding. Luminance uses an 8-bit lookup table (no
//! `powf`), so results are identical on every platform.

use swiftpeek_index::Severity;
use swiftpeek_render::{Color, DisplayList, Frame, Item};
use swiftpeek_runtime::{Draw, Fill, Scheme, system_color};

use crate::context::{Context, pt, short};
use crate::{CONTRAST, Finding};

/// Scale of the background raster.
const SCALE: f32 = 2.0;
/// Most samples per text, horizontally and vertically.
const SAMPLES_X: usize = 24;
const SAMPLES_Y: usize = 8;
/// WCAG AA ratios: normal text, large text (also the floor for any text).
const AA_NORMAL: f32 = 4.5;
const AA_LARGE: f32 = 3.0;

/// Linear-light value of each 8-bit sRGB channel value (IEC 61966-2-1).
// Nine significant digits: each literal rounds to the f32 nearest the exact value.
#[rustfmt::skip]
#[allow(clippy::excessive_precision, clippy::unreadable_literal)]
const LINEAR: [f32; 256] = [
    0.0, 0.000303526984, 0.000607053967, 0.000910580951, 0.00121410793, 0.00151763492, 0.0018211619, 0.00212468888,
    0.00242821587, 0.00273174285, 0.00303526984, 0.00334653576, 0.00367650732, 0.00402471702, 0.00439144204, 0.00477695348,
    0.0051815167, 0.00560539162, 0.00604883302, 0.00651209079, 0.00699541019, 0.00749903204, 0.00802319299, 0.00856812562,
    0.0091340587, 0.00972121732, 0.010329823, 0.010960094, 0.0116122452, 0.0122864884, 0.0129830323, 0.013702083,
    0.0144438436, 0.0152085144, 0.0159962934, 0.0168073758, 0.0176419545, 0.0185002201, 0.019382361, 0.0202885631,
    0.0212190104, 0.0221738848, 0.0231533662, 0.0241576324, 0.0251868596, 0.0262412219, 0.0273208916, 0.0284260395,
    0.0295568344, 0.0307134437, 0.0318960331, 0.0331047666, 0.0343398068, 0.0356013149, 0.0368894504, 0.0382043716,
    0.0395462353, 0.0409151969, 0.0423114106, 0.0437350293, 0.0451862044, 0.0466650863, 0.0481718242, 0.049706566,
    0.0512694584, 0.052860647, 0.0544802764, 0.05612849, 0.0578054302, 0.0595112382, 0.0612460542, 0.0630100177,
    0.0648032667, 0.0666259386, 0.0684781698, 0.0703600957, 0.0722718507, 0.0742135684, 0.0761853815, 0.0781874218,
    0.0802198203, 0.0822827071, 0.0843762115, 0.086500462, 0.0886555863, 0.0908417112, 0.0930589628, 0.0953074666,
    0.0975873471, 0.0998987282, 0.102241733, 0.104616484, 0.107023103, 0.109461711, 0.111932428, 0.114435374,
    0.116970668, 0.119538428, 0.122138772, 0.124771818, 0.12743768, 0.130136477, 0.132868322, 0.13563333,
    0.138431615, 0.141263291, 0.144128471, 0.147027266, 0.14995979, 0.152926152, 0.155926464, 0.158960835,
    0.162029376, 0.165132195, 0.1682694, 0.171441101, 0.174647404, 0.177888416, 0.181164244, 0.184474995,
    0.187820772, 0.191201683, 0.19461783, 0.19806932, 0.201556254, 0.205078736, 0.20863687, 0.212230757,
    0.2158605, 0.2195262, 0.223227957, 0.226965874, 0.230740049, 0.234550582, 0.238397574, 0.242281122,
    0.246201327, 0.250158285, 0.254152094, 0.258182853, 0.262250658, 0.266355605, 0.270497791, 0.274677312,
    0.278894263, 0.28314874, 0.287440838, 0.29177065, 0.296138271, 0.300543794, 0.304987314, 0.309468923,
    0.313988713, 0.318546778, 0.323143209, 0.327778098, 0.332451536, 0.337163615, 0.341914425, 0.346704056,
    0.3515326, 0.356400144, 0.36130678, 0.366252596, 0.37123768, 0.376262123, 0.381326011, 0.386429434,
    0.391572478, 0.396755231, 0.40197778, 0.407240212, 0.412542613, 0.417885071, 0.42326767, 0.428690497,
    0.434153636, 0.439657174, 0.445201195, 0.450785783, 0.456411023, 0.462077, 0.467783796, 0.473531496,
    0.479320183, 0.48514994, 0.49102085, 0.496932995, 0.502886458, 0.508881321, 0.514917665, 0.520995573,
    0.527115126, 0.533276404, 0.539479489, 0.545724461, 0.552011402, 0.55834039, 0.564711506, 0.571124829,
    0.57758044, 0.584078418, 0.590618841, 0.597201788, 0.603827339, 0.610495571, 0.617206562, 0.623960392,
    0.630757136, 0.637596874, 0.644479682, 0.651405637, 0.658374817, 0.665387298, 0.672443157, 0.67954247,
    0.686685312, 0.693871761, 0.701101892, 0.70837578, 0.715693501, 0.723055129, 0.73046074, 0.737910409,
    0.74540421, 0.752942217, 0.760524505, 0.768151147, 0.775822218, 0.783537792, 0.79129794, 0.799102738,
    0.806952258, 0.814846572, 0.822785754, 0.830769877, 0.838799012, 0.846873232, 0.854992608, 0.863157213,
    0.871367119, 0.879622397, 0.887923118, 0.896269353, 0.904661174, 0.913098652, 0.921581856, 0.930110858,
    0.938685728, 0.947306537, 0.955973353, 0.964686248, 0.97344529, 0.98225055, 0.991102097, 1.0,
];

/// Relative luminance of an 8-bit sRGB color (WCAG 2).
#[must_use]
pub fn relative_luminance(rgb: [u8; 3]) -> f32 {
    let l = |c: u8| LINEAR.get(usize::from(c)).copied().unwrap_or(0.0);
    0.2126 * l(rgb[0]) + 0.7152 * l(rgb[1]) + 0.0722 * l(rgb[2])
}

/// WCAG 2 contrast ratio of two 8-bit sRGB colors, 1…21.
#[must_use]
pub fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// The app's screen without its glyphs and without the system chrome.
fn background(list: &DisplayList, content_len: usize) -> Frame {
    let items: Vec<Item> = list
        .items
        .iter()
        .take(content_len)
        .filter(|i| !matches!(i, Item::Glyphs { .. }))
        .cloned()
        .collect();
    let bare = DisplayList {
        size: list.size,
        background: list.background,
        items,
    };
    swiftpeek_render::rasterize(&bare, SCALE)
}

/// Names of the system colors whose use is Apple's design, not the app's.
const SYSTEM_COLORS: &[&str] = &[
    "label",
    "secondaryLabel",
    "tertiaryLabel",
    "quaternaryLabel",
    "placeholderText",
    "link",
    "systemBlue",
    "systemGreen",
    "systemRed",
    "systemOrange",
    "systemYellow",
    "systemPink",
    "systemPurple",
    "systemTeal",
    "systemIndigo",
    "systemMint",
    "systemCyan",
    "systemBrown",
    "systemGray",
    "systemGray2",
    "systemGray3",
];

/// The system colors of [`SYSTEM_COLORS`] in both appearances, as `#rrggbbaa`.
fn system_colors() -> Vec<String> {
    let mut out = Vec::new();
    for scheme in [Scheme::Light, Scheme::Dark] {
        for name in SYSTEM_COLORS {
            if let Some(c) = system_color(name, scheme) {
                out.push(c.hex());
            }
        }
    }
    out
}

/// `fg` (straight alpha) over the opaque pixel `bg`, as 8-bit sRGB.
fn over(fg: Color, bg: [u8; 3]) -> [u8; 3] {
    let c = fg.clamped();
    let mix = |f: f32, b: u8| {
        let v = f * 255.0 * c.a + f32::from(b) * (1.0 - c.a);
        // Rounded to the nearest 8-bit value, as the rasterizer stores it.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let q = v.round().clamp(0.0, 255.0) as u8;
        q
    };
    [mix(c.r, bg[0]), mix(c.g, bg[1]), mix(c.b, bg[2])]
}

fn colors(fill: &Fill) -> Vec<Color> {
    match fill {
        Fill::Color(c) => vec![*c],
        Fill::Material { .. } => vec![fill.main_color()],
        Fill::Linear { stops, .. } | Fill::Radial { stops, .. } | Fill::Angular { stops, .. } => {
            stops.iter().map(|s| s.1).collect()
        }
    }
}

/// The pixel of `frame` at `(x, y)` points, if inside.
fn pixel(frame: &Frame, x: f32, y: f32) -> Option<[u8; 3]> {
    if !(x.is_finite() && y.is_finite()) || x < 0.0 || y < 0.0 {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (px, py) = ((x * SCALE) as u32, (y * SCALE) as u32);
    if px >= frame.width || py >= frame.height {
        return None;
    }
    let i = (py as usize * frame.width as usize + px as usize) * 4;
    match frame.rgba.get(i..i + 3)? {
        &[r, g, b] => Some([r, g, b]),
        _ => None,
    }
}

#[allow(clippy::cast_precision_loss)]
pub(crate) fn check(cx: &Context<'_>) -> Vec<Finding> {
    let mut candidates = Vec::new();
    for &id in &cx.order {
        let Some(n) = cx.node(id) else { continue };
        let Draw::Text(t) = &n.draw else { continue };
        if t.text.trim().is_empty()
            || !cx.is(&cx.top, id)
            || cx.is(&cx.chrome, id)
            || cx.is(&cx.control, id)
            || cx.is(&cx.field, id)
            || cx.is(&cx.disabled, id)
        {
            continue;
        }
        let Some(vis) = cx.visible(id) else { continue };
        if vis.width < 2.0 || vis.height < 2.0 {
            continue;
        }
        candidates.push((id, vis, t));
    }
    if candidates.is_empty() {
        return Vec::new();
    }
    let bg = background(&cx.r.list, cx.r.content_len);
    let system = system_colors();
    let mut out = Vec::new();
    for (id, vis, t) in candidates {
        let alpha = cx.opacity.get(id).copied().unwrap_or(1.0);
        let fgs: Vec<Color> = colors(&t.fill)
            .into_iter()
            .map(|c| c.with_opacity(alpha))
            .filter(|c| c.a > 0.01)
            .collect();
        if fgs.is_empty() {
            continue;
        }
        let nx = SAMPLES_X.min(((vis.width * SCALE) as usize).max(1));
        let ny = SAMPLES_Y.min(((vis.height * SCALE) as usize).max(1));
        let mut ratios = Vec::with_capacity(nx * ny);
        for j in 0..ny {
            for i in 0..nx {
                let x = vis.x + (i as f32 + 0.5) * vis.width / nx as f32;
                let y = vis.y + (j as f32 + 0.5) * vis.height / ny as f32;
                let Some(b) = pixel(&bg, x, y) else { continue };
                let worst = fgs
                    .iter()
                    .map(|&c| contrast_ratio(over(c, b), b))
                    .fold(f32::INFINITY, f32::min);
                ratios.push(worst);
            }
        }
        if ratios.is_empty() {
            continue;
        }
        ratios.sort_by(f32::total_cmp);
        let ratio = ratios.get(ratios.len() / 10).copied().unwrap_or(21.0);
        let large = t.font.size >= 18.0 || (t.font.size >= 14.0 && t.font.weight >= 700.0);
        let need = if large { AA_LARGE } else { AA_NORMAL };
        if ratio >= need {
            continue;
        }
        // Apple's own label and tint colors sit between 3:1 and 4.5:1 on purpose
        // (`secondaryLabel` is 3.4:1 on white): only report them below the 3:1 floor.
        if ratio >= AA_LARGE && colors(&t.fill).iter().all(|c| system.contains(&c.hex())) {
            continue;
        }
        let severity = if ratio < AA_LARGE {
            Severity::Warning
        } else {
            Severity::Info
        };
        let shown = pt(ratio);
        let size = if large {
            "large text".to_owned()
        } else {
            format!("{} pt text", pt(t.font.size))
        };
        out.push(Finding {
            code: CONTRAST,
            severity,
            message: format!(
                "Text “{}” has a contrast ratio of {shown}:1 against what is drawn behind it; {size} needs at least {}:1.",
                short(&t.text, 40),
                pt(need)
            ),
            hint: Some(
                "Use a stronger foreground (`.primary`, a darker or lighter color) or a calmer background behind the text; check both appearances.".to_owned(),
            ),
            node: id,
            rect: vis,
            tag: format!("{shown}:1"),
            source: cx.source(id),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_contrast_ratios() {
        let r = |a, b| (contrast_ratio(a, b) * 100.0).round() / 100.0;
        assert_eq!(r([0, 0, 0], [255, 255, 255]), 21.0);
        assert_eq!(r([255, 255, 255], [255, 255, 255]), 1.0);
        // #777777 on white: the classic 4.48:1 that fails AA.
        assert_eq!(r([0x77, 0x77, 0x77], [255, 255, 255]), 4.48);
        // iOS systemBlue on white.
        assert_eq!(r([0, 122, 255], [255, 255, 255]), 4.02);
        assert!(relative_luminance([255, 0, 0]) > 0.21);
    }

    #[test]
    fn translucent_text_is_composited() {
        // secondaryLabel (60, 60, 67, 0.6) over white.
        let c = over(Color::rgb8(60, 60, 67, 0.6), [255, 255, 255]);
        assert_eq!(c, [138, 138, 142]);
    }
}
