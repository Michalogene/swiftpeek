//! Device profiles: logical screen size, scale, safe areas, display corner radius and cutouts.
//!
//! Every number carries a [`Confidence`] and the profile lists its [`Source`]s. Apple publishes
//! the screen size, scale and pixel resolution; safe-area insets and the status-bar height are
//! read from the iOS Simulator / devices by the community; the display corner radius and the
//! Dynamic Island frame are **not** published by Apple and are estimates until the differential
//! harness of Stage 11 measures them in the iOS Simulator. See `docs/devices.md`.
//!
//! All geometry is in points (pt), in the profile's [`Orientation`]: the constants are
//! portrait; [`landscape`] derives the landscape profile of a device (the top of the device on
//! the left, UIKit's `landscapeRight`), and [`ALL_LANDSCAPE`] lists them.

#![forbid(unsafe_code)]

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// A size in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    /// Width in points.
    pub width: f32,
    /// Height in points.
    pub height: f32,
}

/// A rectangle in points, origin at the top-left corner of the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

/// Edge insets in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Insets {
    /// Top inset.
    pub top: f32,
    /// Leading (left in LTR) inset.
    pub left: f32,
    /// Bottom inset.
    pub bottom: f32,
    /// Trailing (right in LTR) inset.
    pub right: f32,
}

impl Insets {
    /// Builds insets from top, left, bottom, right.
    #[must_use]
    pub const fn new(top: f32, left: f32, bottom: f32, right: f32) -> Self {
        Self {
            top,
            left,
            bottom,
            right,
        }
    }
}

/// How much a value can be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confidence {
    /// Published by Apple (technical specifications, developer documentation).
    Official,
    /// Measured on devices / the iOS Simulator and reported consistently by several sources.
    Measured,
    /// Not published; an estimate to be verified by the Stage 11 simulator harness.
    Estimated,
}

/// How the device is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Orientation {
    /// Upright (the profile constants).
    #[default]
    Portrait,
    /// Turned a quarter counter-clockwise: the top of the device (the Dynamic Island, the
    /// notch, the earpiece) is on the left and the home button on the right (UIKit's
    /// `landscapeRight`).
    Landscape,
}

impl Orientation {
    /// `portrait` or `landscape`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Portrait => "portrait",
            Self::Landscape => "landscape",
        }
    }

    /// Parses `portrait` / `landscape` (case-insensitive).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        if name.eq_ignore_ascii_case("portrait") {
            Some(Self::Portrait)
        } else if name.eq_ignore_ascii_case("landscape") {
            Some(Self::Landscape)
        } else {
            None
        }
    }
}

/// The hardware cutout at the top of the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TopCutout {
    /// No cutout (devices with a home button and a classic status bar).
    None,
    /// Dynamic Island: a capsule drawn in black over the screen content.
    DynamicIsland {
        /// Frame of the capsule.
        frame: Rect,
        /// Confidence of the frame.
        confidence: Confidence,
    },
    /// Notch (TrueDepth camera housing): a black shape hanging from the top edge, with
    /// rounded lower corners.
    Notch {
        /// Frame of the notch (its top edge is the top of the screen).
        frame: Rect,
        /// Confidence of the frame.
        confidence: Confidence,
    },
}

impl TopCutout {
    /// The frame of the cutout, if any.
    #[must_use]
    pub const fn frame(&self) -> Option<Rect> {
        match *self {
            Self::None => None,
            Self::DynamicIsland { frame, .. } | Self::Notch { frame, .. } => Some(frame),
        }
    }
}

/// How the user goes home; decides whether a home indicator is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HomeAffordance {
    /// Physical home button below the screen: nothing drawn on screen.
    HomeButton,
    /// Home indicator bar drawn over the content at the bottom of the screen.
    HomeIndicator {
        /// Frame of the bar.
        frame: Rect,
        /// Confidence of the frame.
        confidence: Confidence,
    },
}

/// A reference backing some values of a profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source {
    /// Which values this source backs.
    pub covers: &'static str,
    /// Where to read it.
    pub url: &'static str,
}

/// A device profile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeviceProfile {
    /// Stable identifier used by the CLI and MCP (`--device iphone-16-pro`).
    pub id: &'static str,
    /// Human-readable name.
    pub name: &'static str,
    /// How the device is held; the geometry below is in this orientation.
    pub orientation: Orientation,
    /// Logical screen size in points.
    pub screen: Size,
    /// Native scale factor (pixels per point).
    pub scale: u8,
    /// Native resolution in pixels (width, height).
    pub pixels: (u32, u32),
    /// Safe-area insets in portrait.
    pub safe_area_portrait: Insets,
    /// Safe-area insets in landscape (top of the device on the left).
    pub safe_area_landscape: Insets,
    /// Height of the status bar (0 in landscape: iPhones hide it).
    pub status_bar_height: f32,
    /// Top of a navigation bar (UIKit's `UINavigationBar` frame); on Dynamic Island phones
    /// it is above the safe-area top in portrait.
    pub navigation_bar_top: f32,
    /// Confidence of [`Self::navigation_bar_top`].
    pub navigation_bar_top_confidence: Confidence,
    /// Radius of the display's rounded corners (0 for square displays).
    pub display_corner_radius: f32,
    /// Confidence of [`Self::display_corner_radius`].
    pub display_corner_radius_confidence: Confidence,
    /// Hardware cutout at the top of the screen.
    pub top_cutout: TopCutout,
    /// Home button or home indicator.
    pub home: HomeAffordance,
    /// The iOS major the device is previewed with by default, which picks the chrome theme
    /// (ADR-0022): 18 for the phones the iOS 18 references were recorded on, 26 for the
    /// iPhone 17 family and the Air, which only run iOS 26 (Liquid Glass).
    pub ios: u8,
    /// References for the numbers above.
    pub sources: &'static [Source],
}

impl DeviceProfile {
    /// Native pixel size computed from points × scale.
    #[must_use]
    pub fn pixel_size_from_points(&self) -> (u32, u32) {
        let s = f32::from(self.scale);
        // Screen sizes are whole points, so the products are exact integers.
        (
            pt_to_px(self.screen.width * s),
            pt_to_px(self.screen.height * s),
        )
    }

    /// The safe-area insets in the profile's orientation.
    #[must_use]
    pub const fn safe_area(&self) -> Insets {
        match self.orientation {
            Orientation::Portrait => self.safe_area_portrait,
            Orientation::Landscape => self.safe_area_landscape,
        }
    }

    /// The safe-area rectangle in the profile's orientation.
    #[must_use]
    pub fn safe_rect(&self) -> Rect {
        let i = self.safe_area();
        Rect {
            x: i.left,
            y: i.top,
            width: self.screen.width - i.left - i.right,
            height: self.screen.height - i.top - i.bottom,
        }
    }

    /// `true` in landscape: iPhones have a compact vertical size class there (32 pt tab and tool bars,
    /// no large titles).
    #[must_use]
    pub const fn is_landscape(&self) -> bool {
        matches!(self.orientation, Orientation::Landscape)
    }

    /// The same device held in `orientation` (built-in devices only; another profile is
    /// returned unchanged when it is not built in).
    #[must_use]
    pub fn oriented(&'static self, orientation: Orientation) -> &'static Self {
        by_id_oriented(self.id, orientation).unwrap_or(self)
    }
}

/// Width of the home indicator in landscape (it is longer than in portrait). **Estimated**.
pub const LANDSCAPE_HOME_INDICATOR_WIDTH: f32 = 214.0;

/// A portrait rectangle of a screen `width` points wide, turned with the device into
/// landscape (the top edge goes to the left).
const fn rotate(r: Rect, width: f32) -> Rect {
    Rect {
        x: r.y,
        y: width - r.x - r.width,
        width: r.height,
        height: r.width,
    }
}

/// The landscape profile of a portrait profile `p` (returned unchanged when it already is
/// landscape): screen and pixels swapped, landscape safe area, no status bar (iPhones hide
/// it in landscape), navigation bar at the top, the cutout turned to the left edge and the
/// home indicator along the new bottom edge, centred and [`LANDSCAPE_HOME_INDICATOR_WIDTH`]
/// long, at its portrait distance from the edge.
#[must_use]
pub const fn landscape(p: DeviceProfile) -> DeviceProfile {
    if p.is_landscape() {
        return p;
    }
    let (w, h) = (p.screen.width, p.screen.height);
    let top_cutout = match p.top_cutout {
        TopCutout::None => TopCutout::None,
        TopCutout::DynamicIsland { frame, confidence } => TopCutout::DynamicIsland {
            frame: rotate(frame, w),
            confidence,
        },
        TopCutout::Notch { frame, confidence } => TopCutout::Notch {
            frame: rotate(frame, w),
            confidence,
        },
    };
    let home = match p.home {
        HomeAffordance::HomeButton => HomeAffordance::HomeButton,
        HomeAffordance::HomeIndicator { frame, .. } => {
            let gap = h - frame.y - frame.height;
            HomeAffordance::HomeIndicator {
                frame: Rect {
                    x: (h - LANDSCAPE_HOME_INDICATOR_WIDTH) / 2.0,
                    y: w - gap - frame.height,
                    width: LANDSCAPE_HOME_INDICATOR_WIDTH,
                    height: frame.height,
                },
                confidence: Confidence::Estimated,
            }
        }
    };
    DeviceProfile {
        orientation: Orientation::Landscape,
        screen: Size {
            width: h,
            height: w,
        },
        pixels: (p.pixels.1, p.pixels.0),
        status_bar_height: 0.0,
        navigation_bar_top: 0.0,
        navigation_bar_top_confidence: Confidence::Estimated,
        top_cutout,
        home,
        ..p
    }
}

fn pt_to_px(v: f32) -> u32 {
    if v.is_finite() && v >= 0.0 {
        // Values are small whole numbers (≤ 3000); the cast cannot truncate meaningfully.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let px = v.round() as u32;
        px
    } else {
        0
    }
}

/// iPhone 16 Pro (6.3", 2024) — the default device.
pub const IPHONE_16_PRO: DeviceProfile = DeviceProfile {
    id: "iphone-16-pro",
    name: "iPhone 16 Pro",
    orientation: Orientation::Portrait,
    screen: Size {
        width: 402.0,
        height: 874.0,
    },
    scale: 3,
    pixels: (1206, 2622),
    safe_area_portrait: Insets::new(62.0, 0.0, 34.0, 0.0),
    safe_area_landscape: Insets::new(0.0, 62.0, 21.0, 62.0),
    status_bar_height: 54.0,
    // Measured by the conformance harness (iOS 18.6): the bar spans 56.33…100.33 (169 px @3x).
    navigation_bar_top: 169.0 / 3.0,
    navigation_bar_top_confidence: Confidence::Measured,
    // The private `UIScreen._displayCornerRadius`, measured by the conformance harness
    // (iOS 18.6 Simulator, fixtures/conformance/iphone-16-pro.json); Apple does not publish it.
    // The harness also confirmed the safe areas and the 54 pt status bar.
    display_corner_radius: 62.0,
    display_corner_radius_confidence: Confidence::Measured,
    top_cutout: TopCutout::DynamicIsland {
        // Estimated from the 126 × 37 pt capsule of the 14/15 Pro family, centred horizontally,
        // shifted down by the 3 pt that the top safe-area inset grew on the 16 Pro (59 → 62).
        frame: Rect {
            x: 138.0,
            y: 14.0,
            width: 126.0,
            height: 37.0,
        },
        confidence: Confidence::Estimated,
    },
    home: HomeAffordance::HomeIndicator {
        // 134 × 5 pt bar, 8 pt above the bottom edge (iOS Simulator measurement, all Face ID
        // iPhones of this width class).
        frame: Rect {
            x: 134.0,
            y: 861.0,
            width: 134.0,
            height: 5.0,
        },
        confidence: Confidence::Estimated,
    },
    ios: 18,
    sources: &[
        Source {
            covers: "screen 402×874 pt, scale 3, 1206×2622 px, safe areas, status bar 54 pt",
            url: "https://useyourloaf.com/blog/iphone-16-screen-sizes/",
        },
        Source {
            covers: "1206×2622 px at 460 ppi (official)",
            url: "https://www.apple.com/iphone-16-pro/specs/",
        },
        Source {
            covers: "corner radius is not published by Apple",
            url: "https://developer.apple.com/forums/thread/762419",
        },
        Source {
            covers: "corner radius 62 pt, safe areas and status bar measured in the iOS 18.6 \
                     Simulator (fixtures/conformance/iphone-16-pro.json)",
            url: "https://github.com/Michalogene/swiftpeek/tree/main/fixtures/conformance",
        },
    ],
};

/// iPhone SE (3rd generation, 2022) — the small, home-button device.
pub const IPHONE_SE_3: DeviceProfile = DeviceProfile {
    id: "iphone-se-3",
    name: "iPhone SE (3rd generation)",
    orientation: Orientation::Portrait,
    screen: Size {
        width: 375.0,
        height: 667.0,
    },
    scale: 2,
    pixels: (750, 1334),
    safe_area_portrait: Insets::new(20.0, 0.0, 0.0, 0.0),
    // The status bar is hidden in landscape on iPhone: no insets at all.
    safe_area_landscape: Insets::new(0.0, 0.0, 0.0, 0.0),
    status_bar_height: 20.0,
    navigation_bar_top: 20.0,
    navigation_bar_top_confidence: Confidence::Measured,
    display_corner_radius: 0.0,
    display_corner_radius_confidence: Confidence::Official,
    top_cutout: TopCutout::None,
    home: HomeAffordance::HomeButton,
    ios: 18,
    sources: &[
        Source {
            covers: "screen 375×667 pt @2x (4.7\" class)",
            url: "https://useyourloaf.com/blog/iphone-16-screen-sizes/",
        },
        Source {
            covers: "native resolution 750×1334 px",
            url: "https://gist.github.com/ricsantos/e7baee6885626b9cb87c021a5097623f",
        },
        Source {
            covers: "top safe-area inset 20 pt (status bar)",
            url: "https://developer.apple.com/forums/thread/794554",
        },
    ],
};

const USE_YOUR_LOAF_17: Source = Source {
    covers: "screen sizes, scale, safe areas (portrait and landscape) of the iPhone 17 family \
             and the iPhone Air",
    url: "https://useyourloaf.com/blog/iphone-17-screen-sizes/",
};

const RECORDED_26: Source = Source {
    covers: "corner radius 62 pt, safe areas (portrait and landscape) and status bar measured in \
             the iOS 26.2 Simulator (fixtures/conformance/iphone-17-pro.json, \
             iphone-17-pro-max.json, iphone-air.json)",
    url: "https://github.com/Michalogene/swiftpeek/tree/main/fixtures/conformance",
};

const CORNER_NOT_PUBLISHED: Source = Source {
    covers: "corner radius is not published by Apple",
    url: "https://developer.apple.com/forums/thread/762419",
};

/// A Dynamic Island phone of the 2024–2025 Pro design (iPhone 16 Pro geometry scaled to its
/// screen): 126 × 37 pt capsule centred 14 pt below the top edge (`island_y`), home
/// indicator 134 × 5 pt 8 pt above the bottom edge. The screen, scale, safe areas and display
/// corner radius are recorded by the conformance harness (iOS 26.2, Stage 13d); the cutout and
/// the home indicator are **estimated**.
#[allow(clippy::too_many_arguments)]
const fn island_phone(
    id: &'static str,
    name: &'static str,
    screen: Size,
    pixels: (u32, u32),
    safe_area_portrait: Insets,
    safe_area_landscape: Insets,
    island_y: f32,
    sources: &'static [Source],
) -> DeviceProfile {
    DeviceProfile {
        id,
        name,
        orientation: Orientation::Portrait,
        screen,
        scale: 3,
        pixels,
        safe_area_portrait,
        safe_area_landscape,
        status_bar_height: 54.0,
        // The iPhone 16 Pro's bar sits 5.67 pt above the safe-area top (measured); assumed
        // the same on the other Dynamic Island phones.
        navigation_bar_top: safe_area_portrait.top - 17.0 / 3.0,
        navigation_bar_top_confidence: Confidence::Estimated,
        display_corner_radius: 62.0,
        display_corner_radius_confidence: Confidence::Measured,
        top_cutout: TopCutout::DynamicIsland {
            frame: Rect {
                x: (screen.width - 126.0) / 2.0,
                y: island_y,
                width: 126.0,
                height: 37.0,
            },
            confidence: Confidence::Estimated,
        },
        home: HomeAffordance::HomeIndicator {
            frame: Rect {
                x: (screen.width - 134.0) / 2.0,
                y: screen.height - 13.0,
                width: 134.0,
                height: 5.0,
            },
            confidence: Confidence::Estimated,
        },
        // Only the 2025 phones use this constructor; they ship with iOS 26.
        ios: 26,
        sources,
    }
}

/// iPhone 17 Pro (6.3", 2025): the iPhone 16 Pro's screen and insets.
pub const IPHONE_17_PRO: DeviceProfile = island_phone(
    "iphone-17-pro",
    "iPhone 17 Pro",
    Size {
        width: 402.0,
        height: 874.0,
    },
    (1206, 2622),
    Insets::new(62.0, 0.0, 34.0, 0.0),
    // Recorded (iOS 26.2): no top inset in landscape, 20 pt at the bottom.
    Insets::new(0.0, 62.0, 20.0, 62.0),
    14.0,
    &[USE_YOUR_LOAF_17, CORNER_NOT_PUBLISHED, RECORDED_26],
);

/// iPhone 17 Pro Max (6.9", 2025).
pub const IPHONE_17_PRO_MAX: DeviceProfile = island_phone(
    "iphone-17-pro-max",
    "iPhone 17 Pro Max",
    Size {
        width: 440.0,
        height: 956.0,
    },
    (1320, 2868),
    Insets::new(62.0, 0.0, 34.0, 0.0),
    // Recorded (iOS 26.2): no top inset in landscape, 20 pt at the bottom.
    Insets::new(0.0, 62.0, 20.0, 62.0),
    14.0,
    &[USE_YOUR_LOAF_17, CORNER_NOT_PUBLISHED, RECORDED_26],
);

/// iPhone Air (6.5", 2025): a taller top inset (68 pt) for its lower-set camera; the island
/// is assumed 6 pt lower than on the Pro phones.
pub const IPHONE_AIR: DeviceProfile = island_phone(
    "iphone-air",
    "iPhone Air",
    Size {
        width: 420.0,
        height: 912.0,
    },
    (1260, 2736),
    Insets::new(68.0, 0.0, 34.0, 0.0),
    // Recorded (iOS 26.2): no top inset in landscape, 20 pt at the bottom.
    Insets::new(0.0, 68.0, 20.0, 68.0),
    20.0,
    &[USE_YOUR_LOAF_17, CORNER_NOT_PUBLISHED, RECORDED_26],
);

/// iPhone 16e (6.1", 2025): the iPhone 14's 390 × 844 pt screen with a notch.
pub const IPHONE_16E: DeviceProfile = DeviceProfile {
    id: "iphone-16e",
    name: "iPhone 16e",
    orientation: Orientation::Portrait,
    screen: Size {
        width: 390.0,
        height: 844.0,
    },
    scale: 3,
    pixels: (1170, 2532),
    safe_area_portrait: Insets::new(47.0, 0.0, 34.0, 0.0),
    safe_area_landscape: Insets::new(0.0, 47.0, 21.0, 47.0),
    status_bar_height: 47.0,
    // Notched phones put the navigation bar right below the status bar (recorded by the
    // conformance harness, iOS 18.6, Stage 13b).
    navigation_bar_top: 47.0,
    navigation_bar_top_confidence: Confidence::Measured,
    // The private `_displayCornerRadius`, recorded by the harness (iOS 18.6).
    display_corner_radius: 47.33,
    display_corner_radius_confidence: Confidence::Measured,
    top_cutout: TopCutout::Notch {
        // The iPhone 13 / 14 notch, about 162 × 34 pt, centred.
        frame: Rect {
            x: 114.0,
            y: 0.0,
            width: 162.0,
            height: 34.0,
        },
        confidence: Confidence::Estimated,
    },
    home: HomeAffordance::HomeIndicator {
        frame: Rect {
            x: 128.0,
            y: 831.0,
            width: 134.0,
            height: 5.0,
        },
        confidence: Confidence::Estimated,
    },
    ios: 18,
    sources: &[
        Source {
            covers: "screen 390×844 pt @3x, 1170×2532 px, safe areas 47/34 portrait and \
                     0/47/21/47 landscape, 47 pt status bar (iPhone 14 class)",
            url: "https://useyourloaf.com/blog/iphone-16-screen-sizes/",
        },
        Source {
            covers: "1170×2532 px (official)",
            url: "https://www.apple.com/iphone-16e/specs/",
        },
        CORNER_NOT_PUBLISHED,
    ],
};

const ALL_PORTRAIT: [DeviceProfile; 6] = [
    IPHONE_16_PRO,
    IPHONE_SE_3,
    IPHONE_16E,
    IPHONE_17_PRO,
    IPHONE_17_PRO_MAX,
    IPHONE_AIR,
];

/// All built-in profiles, portrait; the first one is the default.
pub const ALL: &[DeviceProfile] = &ALL_PORTRAIT;

/// The landscape profiles of [`ALL`], in the same order.
/// (`landscape_profiles_turn_the_portrait_ones` checks the order.)
pub const ALL_LANDSCAPE: &[DeviceProfile] = &[
    landscape(IPHONE_16_PRO),
    landscape(IPHONE_SE_3),
    landscape(IPHONE_16E),
    landscape(IPHONE_17_PRO),
    landscape(IPHONE_17_PRO_MAX),
    landscape(IPHONE_AIR),
];

/// The default device.
#[must_use]
pub fn default_device() -> &'static DeviceProfile {
    &ALL_PORTRAIT[0]
}

/// Looks a portrait profile up by id, case-insensitively.
#[must_use]
pub fn by_id(id: &str) -> Option<&'static DeviceProfile> {
    by_id_oriented(id, Orientation::Portrait)
}

/// Looks a profile up by id (case-insensitively) in `orientation`.
#[must_use]
pub fn by_id_oriented(id: &str, orientation: Orientation) -> Option<&'static DeviceProfile> {
    let all = match orientation {
        Orientation::Portrait => ALL,
        Orientation::Landscape => ALL_LANDSCAPE,
    };
    all.iter().find(|d| d.id.eq_ignore_ascii_case(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_match_points_times_scale() {
        for d in ALL {
            assert_eq!(d.pixel_size_from_points(), d.pixels, "{}", d.id);
        }
    }

    #[test]
    fn ids_are_unique_and_lookup_works() {
        for (i, a) in ALL.iter().enumerate() {
            for b in ALL.iter().skip(i + 1) {
                assert_ne!(a.id, b.id);
            }
            assert_eq!(by_id(&a.id.to_uppercase()), Some(a));
        }
        assert!(by_id("iphone-1").is_none());
        assert_eq!(default_device().id, "iphone-16-pro");
    }

    fn every_profile() -> impl Iterator<Item = &'static DeviceProfile> {
        ALL.iter().chain(ALL_LANDSCAPE)
    }

    #[test]
    fn geometry_is_inside_the_screen() {
        for d in every_profile() {
            let o = d.orientation.as_str();
            let safe = d.safe_rect();
            assert!(safe.width > 0.0 && safe.height > 0.0, "{} {o}", d.id);
            assert!(d.status_bar_height <= d.safe_area().top, "{} {o}", d.id);
            assert!(
                d.display_corner_radius * 2.0 < d.screen.width,
                "{} {o}",
                d.id
            );
            assert!(
                d.display_corner_radius * 2.0 < d.screen.height,
                "{} {o}",
                d.id
            );
            if let Some(frame) = d.top_cutout.frame() {
                let inside = frame.x >= 0.0
                    && frame.y >= 0.0
                    && frame.x + frame.width <= d.screen.width
                    && frame.y + frame.height <= d.screen.height;
                assert!(inside, "{} {o}", d.id);
                if d.is_landscape() {
                    // On the left edge, inside the left inset, centred vertically.
                    assert!(frame.x + frame.width <= d.safe_area().left, "{} {o}", d.id);
                    let centre = frame.y + frame.height / 2.0;
                    assert!(
                        (centre - d.screen.height / 2.0).abs() < 0.01,
                        "{} {o}",
                        d.id
                    );
                } else {
                    assert!(frame.y + frame.height <= d.safe_area().top, "{} {o}", d.id);
                    let centre = frame.x + frame.width / 2.0;
                    assert!((centre - d.screen.width / 2.0).abs() < 0.01, "{} {o}", d.id);
                }
            }
            if let HomeAffordance::HomeIndicator { frame, .. } = d.home {
                let bottom = d.screen.height - d.safe_area().bottom;
                assert!(frame.y >= bottom, "{} {o}", d.id);
                assert!(frame.y + frame.height <= d.screen.height, "{} {o}", d.id);
                let centre = frame.x + frame.width / 2.0;
                assert!((centre - d.screen.width / 2.0).abs() < 0.01, "{} {o}", d.id);
            }
            assert!(!d.sources.is_empty(), "{}", d.id);
        }
    }

    #[test]
    fn landscape_profiles_turn_the_portrait_ones() {
        assert_eq!(ALL.len(), ALL_LANDSCAPE.len());
        for (p, l) in ALL.iter().zip(ALL_LANDSCAPE) {
            assert_eq!((p.id, p.orientation), (l.id, Orientation::Portrait));
            assert_eq!(l.orientation, Orientation::Landscape);
            assert_eq!(l.screen.width, p.screen.height);
            assert_eq!(l.screen.height, p.screen.width);
            assert_eq!(l.pixels, (p.pixels.1, p.pixels.0));
            assert_eq!(l.pixel_size_from_points(), l.pixels, "{}", l.id);
            assert_eq!(l.safe_area(), p.safe_area_landscape);
            assert_eq!(l.status_bar_height, 0.0);
            assert_eq!(landscape(*l), *l, "already landscape");
            assert_eq!(p.oriented(Orientation::Landscape), l);
            assert_eq!(l.oriented(Orientation::Portrait), p);
            assert_eq!(
                by_id_oriented(&p.id.to_uppercase(), Orientation::Landscape),
                Some(l)
            );
        }
        // The 16 Pro's island on the left edge, centred on the 402 pt high screen.
        let l = ALL_LANDSCAPE[0];
        assert_eq!(
            l.top_cutout.frame(),
            Some(Rect {
                x: 14.0,
                y: 138.0,
                width: 37.0,
                height: 126.0
            })
        );
        assert_eq!(
            Orientation::from_name("Landscape"),
            Some(Orientation::Landscape)
        );
        assert_eq!(Orientation::from_name("sideways"), None);
    }

    #[test]
    fn new_devices_have_their_published_screens() {
        let screen = |id: &str| {
            let d = by_id(id).unwrap();
            (
                d.screen.width,
                d.screen.height,
                d.scale,
                d.safe_area_portrait.top,
            )
        };
        assert_eq!(screen("iphone-16e"), (390.0, 844.0, 3, 47.0));
        assert_eq!(screen("iphone-17-pro"), (402.0, 874.0, 3, 62.0));
        assert_eq!(screen("iphone-17-pro-max"), (440.0, 956.0, 3, 62.0));
        assert_eq!(screen("iphone-air"), (420.0, 912.0, 3, 68.0));
        // iOS 26 landscape insets (recorded in the iOS 26.2 Simulator), top-left-bottom-right.
        assert_eq!(
            by_id("iphone-17-pro").unwrap().safe_area_landscape,
            Insets::new(0.0, 62.0, 20.0, 62.0)
        );
        assert_eq!(
            by_id("iphone-air").unwrap().safe_area_landscape,
            Insets::new(0.0, 68.0, 20.0, 68.0)
        );
        assert!(matches!(
            by_id("iphone-16e").unwrap().top_cutout,
            TopCutout::Notch { .. }
        ));
    }

    #[test]
    fn home_button_devices_have_no_bottom_inset() {
        for d in every_profile() {
            if d.home == HomeAffordance::HomeButton {
                assert_eq!(d.safe_area().bottom, 0.0, "{}", d.id);
                assert_eq!(d.top_cutout, TopCutout::None, "{}", d.id);
            }
        }
    }
}
