//! Device profiles: logical screen size, scale, safe areas, display corner radius and cutouts.
//!
//! Every number carries a [`Confidence`] and the profile lists its [`Source`]s. Apple publishes
//! the screen size, scale and pixel resolution; safe-area insets and the status-bar height are
//! read from the iOS Simulator / devices by the community; the display corner radius and the
//! Dynamic Island frame are **not** published by Apple and are estimates until the differential
//! harness of Stage 11 measures them in the iOS Simulator. See `docs/devices.md`.
//!
//! All geometry is in points (pt) in the portrait orientation unless stated otherwise.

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
    /// Logical screen size in points, portrait.
    pub screen: Size,
    /// Native scale factor (pixels per point).
    pub scale: u8,
    /// Native resolution in pixels, portrait (width, height).
    pub pixels: (u32, u32),
    /// Safe-area insets in portrait.
    pub safe_area_portrait: Insets,
    /// Safe-area insets in landscape (home button / island on the left).
    pub safe_area_landscape: Insets,
    /// Height of the status bar in portrait.
    pub status_bar_height: f32,
    /// Top of a navigation bar in portrait (UIKit's `UINavigationBar` frame); on Dynamic
    /// Island phones it is above the safe-area top.
    pub navigation_bar_top: f32,
    /// Radius of the display's rounded corners (0 for square displays).
    pub display_corner_radius: f32,
    /// Confidence of [`Self::display_corner_radius`].
    pub display_corner_radius_confidence: Confidence,
    /// Hardware cutout at the top of the screen.
    pub top_cutout: TopCutout,
    /// Home button or home indicator.
    pub home: HomeAffordance,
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

    /// The safe-area rectangle in portrait.
    #[must_use]
    pub fn safe_rect_portrait(&self) -> Rect {
        let i = self.safe_area_portrait;
        Rect {
            x: i.left,
            y: i.top,
            width: self.screen.width - i.left - i.right,
            height: self.screen.height - i.top - i.bottom,
        }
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
    display_corner_radius: 0.0,
    display_corner_radius_confidence: Confidence::Official,
    top_cutout: TopCutout::None,
    home: HomeAffordance::HomeButton,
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

/// All built-in profiles; the first one is the default.
pub const ALL: &[DeviceProfile] = &[IPHONE_16_PRO, IPHONE_SE_3];

/// The default device.
#[must_use]
pub fn default_device() -> &'static DeviceProfile {
    &IPHONE_16_PRO
}

/// Looks a profile up by id, case-insensitively.
#[must_use]
pub fn by_id(id: &str) -> Option<&'static DeviceProfile> {
    ALL.iter().find(|d| d.id.eq_ignore_ascii_case(id))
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

    #[test]
    fn geometry_is_inside_the_screen() {
        for d in ALL {
            let safe = d.safe_rect_portrait();
            assert!(safe.width > 0.0 && safe.height > 0.0, "{}", d.id);
            assert!(d.status_bar_height <= d.safe_area_portrait.top, "{}", d.id);
            assert!(d.display_corner_radius * 2.0 < d.screen.width, "{}", d.id);
            if let TopCutout::DynamicIsland { frame, .. } = d.top_cutout {
                assert!(
                    frame.y + frame.height <= d.safe_area_portrait.top,
                    "{}",
                    d.id
                );
                let centre = frame.x + frame.width / 2.0;
                assert!((centre - d.screen.width / 2.0).abs() < 0.01, "{}", d.id);
            }
            if let HomeAffordance::HomeIndicator { frame, .. } = d.home {
                assert!(
                    frame.y >= d.screen.height - d.safe_area_portrait.bottom,
                    "{}",
                    d.id
                );
                assert!(frame.y + frame.height <= d.screen.height, "{}", d.id);
                let centre = frame.x + frame.width / 2.0;
                assert!((centre - d.screen.width / 2.0).abs() < 0.01, "{}", d.id);
            }
            assert!(!d.sources.is_empty(), "{}", d.id);
        }
    }

    #[test]
    fn home_button_devices_have_no_bottom_inset() {
        for d in ALL {
            if d.home == HomeAffordance::HomeButton {
                assert_eq!(d.safe_area_portrait.bottom, 0.0, "{}", d.id);
                assert_eq!(d.top_cutout, TopCutout::None, "{}", d.id);
            }
        }
    }
}
