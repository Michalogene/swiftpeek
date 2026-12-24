//! The iOS Dynamic Type tables.
//!
//! Size, weight, line height (leading) and tracking of each text style at each size category
//! (`DynamicTypeSize`), from Apple's Human Interface Guidelines, Typography → Specifications →
//! "iOS, iPadOS Dynamic Type sizes" (xSmall … AX5, checked 2026-12-11 and 2026-12-16), and
//! the tracking table for SF Pro. The default category, `large`, keeps the HIG tracking of
//! each style; the other categories take the SF Pro tracking of their point size.

use crate::{Design, FontSpec};

/// A text style (`Font.TextStyle`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextStyle {
    /// `.largeTitle`.
    LargeTitle,
    /// `.title`.
    Title,
    /// `.title2`.
    Title2,
    /// `.title3`.
    Title3,
    /// `.headline`.
    Headline,
    /// `.subheadline`.
    Subheadline,
    /// `.body`.
    Body,
    /// `.callout`.
    Callout,
    /// `.footnote`.
    Footnote,
    /// `.caption`.
    Caption,
    /// `.caption2`.
    Caption2,
}

impl TextStyle {
    /// Every style, largest first.
    pub const ALL: [Self; 11] = [
        Self::LargeTitle,
        Self::Title,
        Self::Title2,
        Self::Title3,
        Self::Headline,
        Self::Body,
        Self::Callout,
        Self::Subheadline,
        Self::Footnote,
        Self::Caption,
        Self::Caption2,
    ];

    /// The style named like SwiftUI's static member (`largeTitle`, `headline`…).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "largeTitle" => Self::LargeTitle,
            "title" => Self::Title,
            "title2" => Self::Title2,
            "title3" => Self::Title3,
            "headline" => Self::Headline,
            "subheadline" => Self::Subheadline,
            "body" => Self::Body,
            "callout" => Self::Callout,
            "footnote" => Self::Footnote,
            "caption" => Self::Caption,
            "caption2" => Self::Caption2,
            _ => return None,
        })
    }
}

/// A Dynamic Type size category (`DynamicTypeSize`, UIKit's `UIContentSizeCategory`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum DynamicTypeSize {
    /// `.xSmall` (`extraSmall`).
    XSmall,
    /// `.small`.
    Small,
    /// `.medium`.
    Medium,
    /// `.large`, the default.
    #[default]
    Large,
    /// `.xLarge` (`extraLarge`).
    XLarge,
    /// `.xxLarge` (`extraExtraLarge`).
    XxLarge,
    /// `.xxxLarge` (`extraExtraExtraLarge`), the largest size of the Settings slider.
    XxxLarge,
    /// `.accessibility1` (`accessibilityMedium`).
    Accessibility1,
    /// `.accessibility2` (`accessibilityLarge`).
    Accessibility2,
    /// `.accessibility3` (`accessibilityExtraLarge`).
    Accessibility3,
    /// `.accessibility4` (`accessibilityExtraExtraLarge`).
    Accessibility4,
    /// `.accessibility5` (`accessibilityExtraExtraExtraLarge`).
    Accessibility5,
}

impl DynamicTypeSize {
    /// Every size, smallest first.
    pub const ALL: [Self; 12] = [
        Self::XSmall,
        Self::Small,
        Self::Medium,
        Self::Large,
        Self::XLarge,
        Self::XxLarge,
        Self::XxxLarge,
        Self::Accessibility1,
        Self::Accessibility2,
        Self::Accessibility3,
        Self::Accessibility4,
        Self::Accessibility5,
    ];

    /// The SwiftUI name (`xSmall`, `large`, `accessibility3`…).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::XSmall => "xSmall",
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
            Self::XLarge => "xLarge",
            Self::XxLarge => "xxLarge",
            Self::XxxLarge => "xxxLarge",
            Self::Accessibility1 => "accessibility1",
            Self::Accessibility2 => "accessibility2",
            Self::Accessibility3 => "accessibility3",
            Self::Accessibility4 => "accessibility4",
            Self::Accessibility5 => "accessibility5",
        }
    }

    /// UIKit's `UIContentSizeCategory` name (`extraSmall`, `accessibilityMedium`…), also
    /// SwiftUI's `ContentSizeCategory` member.
    #[must_use]
    pub const fn uikit_name(self) -> &'static str {
        match self {
            Self::XSmall => "extraSmall",
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
            Self::XLarge => "extraLarge",
            Self::XxLarge => "extraExtraLarge",
            Self::XxxLarge => "extraExtraExtraLarge",
            Self::Accessibility1 => "accessibilityMedium",
            Self::Accessibility2 => "accessibilityLarge",
            Self::Accessibility3 => "accessibilityExtraLarge",
            Self::Accessibility4 => "accessibilityExtraExtraLarge",
            Self::Accessibility5 => "accessibilityExtraExtraExtraLarge",
        }
    }

    /// Parses a SwiftUI name, a UIKit / `ContentSizeCategory` name, or `ax1` … `ax5`
    /// (ASCII case-insensitive).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| {
            name.eq_ignore_ascii_case(s.as_str())
                || name.eq_ignore_ascii_case(s.uikit_name())
                || s.index()
                    .checked_sub(6)
                    .is_some_and(|k| name.eq_ignore_ascii_case(&format!("ax{k}")))
        })
    }

    /// Position in [`Self::ALL`].
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// `true` for the five accessibility sizes (`isAccessibilitySize`).
    #[must_use]
    pub const fn is_accessibility(self) -> bool {
        self.index() >= Self::Accessibility1.index()
    }
}

/// `(size, leading)` of every style at every size category, in the order of
/// [`TextStyle::ALL`] (largeTitle, title, title2, title3, headline, body, callout,
/// subheadline, footnote, caption, caption2) and [`DynamicTypeSize::ALL`] (HIG, "iOS, iPadOS
/// Dynamic Type sizes").
const SIZES: [[(f32, f32); 11]; 12] = [
    // xSmall
    [
        (31.0, 38.0),
        (25.0, 31.0),
        (19.0, 24.0),
        (17.0, 22.0),
        (14.0, 19.0),
        (14.0, 19.0),
        (13.0, 18.0),
        (12.0, 16.0),
        (12.0, 16.0),
        (11.0, 13.0),
        (11.0, 13.0),
    ],
    // small
    [
        (32.0, 39.0),
        (26.0, 32.0),
        (20.0, 25.0),
        (18.0, 23.0),
        (15.0, 20.0),
        (15.0, 20.0),
        (14.0, 19.0),
        (13.0, 18.0),
        (12.0, 16.0),
        (11.0, 13.0),
        (11.0, 13.0),
    ],
    // medium
    [
        (33.0, 40.0),
        (27.0, 33.0),
        (21.0, 26.0),
        (19.0, 24.0),
        (16.0, 21.0),
        (16.0, 21.0),
        (15.0, 20.0),
        (14.0, 19.0),
        (12.0, 16.0),
        (11.0, 13.0),
        (11.0, 13.0),
    ],
    // large (default)
    [
        (34.0, 41.0),
        (28.0, 34.0),
        (22.0, 28.0),
        (20.0, 25.0),
        (17.0, 22.0),
        (17.0, 22.0),
        (16.0, 21.0),
        (15.0, 20.0),
        (13.0, 18.0),
        (12.0, 16.0),
        (11.0, 13.0),
    ],
    // xLarge
    [
        (36.0, 43.0),
        (30.0, 37.0),
        (24.0, 30.0),
        (22.0, 28.0),
        (19.0, 24.0),
        (19.0, 24.0),
        (18.0, 23.0),
        (17.0, 22.0),
        (15.0, 20.0),
        (14.0, 19.0),
        (13.0, 18.0),
    ],
    // xxLarge
    [
        (38.0, 46.0),
        (32.0, 39.0),
        (26.0, 32.0),
        (24.0, 30.0),
        (21.0, 26.0),
        (21.0, 26.0),
        (20.0, 25.0),
        (19.0, 24.0),
        (17.0, 22.0),
        (16.0, 21.0),
        (15.0, 20.0),
    ],
    // xxxLarge
    [
        (40.0, 48.0),
        (34.0, 41.0),
        (28.0, 34.0),
        (26.0, 32.0),
        (23.0, 29.0),
        (23.0, 29.0),
        (22.0, 28.0),
        (21.0, 28.0),
        (19.0, 24.0),
        (18.0, 23.0),
        (17.0, 22.0),
    ],
    // accessibility1
    [
        (44.0, 52.0),
        (38.0, 46.0),
        (34.0, 41.0),
        (31.0, 38.0),
        (28.0, 34.0),
        (28.0, 34.0),
        (26.0, 32.0),
        (25.0, 31.0),
        (23.0, 29.0),
        (22.0, 28.0),
        (20.0, 25.0),
    ],
    // accessibility2
    [
        (48.0, 57.0),
        (43.0, 51.0),
        (39.0, 47.0),
        (37.0, 44.0),
        (33.0, 40.0),
        (33.0, 40.0),
        (32.0, 39.0),
        (30.0, 37.0),
        (27.0, 33.0),
        (26.0, 32.0),
        (24.0, 29.0),
    ],
    // accessibility3
    [
        (52.0, 61.0),
        (48.0, 57.0),
        (44.0, 52.0),
        (43.0, 51.0),
        (40.0, 48.0),
        (40.0, 48.0),
        (38.0, 46.0),
        (36.0, 43.0),
        (33.0, 40.0),
        (32.0, 39.0),
        (29.0, 35.0),
    ],
    // accessibility4
    [
        (56.0, 66.0),
        (53.0, 62.0),
        (50.0, 59.0),
        (49.0, 58.0),
        (47.0, 56.0),
        (47.0, 56.0),
        (44.0, 52.0),
        (42.0, 50.0),
        (38.0, 46.0),
        (37.0, 44.0),
        (34.0, 41.0),
    ],
    // accessibility5
    [
        (60.0, 70.0),
        (58.0, 68.0),
        (56.0, 66.0),
        (55.0, 65.0),
        (53.0, 62.0),
        (53.0, 62.0),
        (51.0, 60.0),
        (49.0, 58.0),
        (44.0, 52.0),
        (43.0, 51.0),
        (40.0, 48.0),
    ],
];

/// Position of `style` in [`TextStyle::ALL`].
const fn style_index(style: TextStyle) -> usize {
    match style {
        TextStyle::LargeTitle => 0,
        TextStyle::Title => 1,
        TextStyle::Title2 => 2,
        TextStyle::Title3 => 3,
        TextStyle::Headline => 4,
        TextStyle::Body => 5,
        TextStyle::Callout => 6,
        TextStyle::Subheadline => 7,
        TextStyle::Footnote => 8,
        TextStyle::Caption => 9,
        TextStyle::Caption2 => 10,
    }
}

/// `(size, leading)` of `style` at `size`.
fn size_row(style: TextStyle, size: DynamicTypeSize) -> (f32, f32) {
    // Both indices come from exhaustive enums, so the lookup always succeeds; the body
    // size of the default category is a harmless fallback.
    SIZES
        .get(size.index())
        .and_then(|row| row.get(style_index(style)))
        .copied()
        .unwrap_or((17.0, 22.0))
}

/// The font of a text style at a size category.
#[must_use]
pub fn style_spec_at(style: TextStyle, size: DynamicTypeSize) -> FontSpec {
    if size == DynamicTypeSize::Large {
        return style_spec(style);
    }
    let (points, leading) = size_row(style, size);
    FontSpec {
        size: points,
        line_height: Some(leading),
        line_spacing: 0.0,
        tracking: tracking_for_size(points),
        ..style_spec(style)
    }
}

/// A value scaled with Dynamic Type like `UIFontMetrics(forTextStyle:).scaledValue(for:)`
/// (`@ScaledMetric`, `Font.custom(_:size:relativeTo:)`): multiplied by the growth of
/// `relative_to`'s point size from the default size category.
#[must_use]
pub fn scaled_value(value: f32, size: DynamicTypeSize, relative_to: TextStyle) -> f32 {
    if size == DynamicTypeSize::Large || !value.is_finite() {
        return value;
    }
    let base = size_row(relative_to, DynamicTypeSize::Large).0;
    value * size_row(relative_to, size).0 / base
}

/// `(size, weight, leading, tracking)` per style.
const fn row(style: TextStyle) -> (f32, f32, f32, f32) {
    match style {
        TextStyle::LargeTitle => (34.0, 400.0, 41.0, 0.40),
        TextStyle::Title => (28.0, 400.0, 34.0, 0.38),
        TextStyle::Title2 => (22.0, 400.0, 28.0, -0.26),
        TextStyle::Title3 => (20.0, 400.0, 25.0, -0.45),
        TextStyle::Headline => (17.0, 600.0, 22.0, -0.43),
        TextStyle::Body => (17.0, 400.0, 22.0, -0.43),
        TextStyle::Callout => (16.0, 400.0, 21.0, -0.31),
        TextStyle::Subheadline => (15.0, 400.0, 20.0, -0.23),
        TextStyle::Footnote => (13.0, 400.0, 18.0, -0.08),
        TextStyle::Caption => (12.0, 400.0, 16.0, 0.0),
        TextStyle::Caption2 => (11.0, 400.0, 13.0, 0.06),
    }
}

/// The font of a text style at the default size category.
#[must_use]
pub const fn style_spec(style: TextStyle) -> FontSpec {
    let (size, weight, leading, tracking) = row(style);
    FontSpec {
        size,
        weight,
        design: Design::Default,
        italic: false,
        tracking,
        line_height: Some(leading),
        line_spacing: 0.0,
        monospaced_digits: false,
        language: crate::Language::Other,
        face: None,
    }
}

/// The extra tracking, in points per character, that brings the bundled Inter to SF Pro's
/// advance widths at `size` and `weight` (Stage 13d, ADR-0024): measured on
/// `fixtures/layout/L39_TextWidths` ("Hamburg 42", 10 characters, in the iOS 26.2 Simulator:
/// the same widths on all six devices). It is added to the SF tracking of the size.
///
/// From 22 pt SF switches to its Display cut, narrower than Inter, so Inter is 3–5 % too wide
/// in every weight; below, the semibold and bold Inter faces are 1–4 % narrower than SF Pro
/// Text's and the regular one matches (within 0.07 pt per character, left alone). Sizes and
/// weights between the rows are interpolated; below 11 pt the 11 pt row applies, above 56 pt
/// the 56 pt row grows with the size; weights outside 400…700 use the nearest row.
#[must_use]
pub fn inter_tracking(size: f32, weight: f32) -> f32 {
    // Sizes of the rows and the corrections at regular (400), semibold (600) and bold (700).
    const SIZES: [f32; 13] = [
        11.0, 12.0, 13.0, 15.0, 17.0, 20.0, 22.0, 24.0, 28.0, 34.0, 40.0, 48.0, 56.0,
    ];
    const REGULAR: [f32; 13] = [
        0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -0.37, -0.70, -0.83, -0.73, -0.80, -1.0, -1.2,
    ];
    const SEMIBOLD: [f32; 13] = [
        0.13, 0.13, 0.13, 0.17, 0.27, 0.17, -0.10, -0.43, -0.60, -0.47, -0.57, -0.63, -0.80,
    ];
    const BOLD: [f32; 13] = [
        0.20, 0.23, 0.27, 0.30, 0.40, 0.33, 0.03, -0.27, -0.40, -0.30, -0.33, -0.40, -0.53,
    ];
    if !size.is_finite() || !weight.is_finite() || size <= 0.0 {
        return 0.0;
    }
    let row = |table: &[f32; 13]| -> f32 {
        let mut prev: Option<(f32, f32)> = None;
        for (&s, &t) in SIZES.iter().zip(table) {
            match prev {
                None if size <= s => return t,
                Some((s0, t0)) if size <= s => return t0 + (t - t0) * (size - s0) / (s - s0),
                _ => prev = Some((s, t)),
            }
        }
        // Above the last row the correction grows with the size.
        prev.map_or(0.0, |(s, t)| t * size / s)
    };
    let w = weight.clamp(400.0, 700.0);
    if w <= 600.0 {
        let f = (w - 400.0) / 200.0;
        row(&REGULAR) + (row(&SEMIBOLD) - row(&REGULAR)) * f
    } else {
        let f = (w - 600.0) / 100.0;
        row(&SEMIBOLD) + (row(&BOLD) - row(&SEMIBOLD)) * f
    }
}

/// SF Pro tracking for an arbitrary point size (`Font.system(size:)`), interpolated from
/// Apple's tracking table; sizes outside 6…96 pt use the nearest end.
#[must_use]
pub fn tracking_for_size(size: f32) -> f32 {
    // (size, tracking in points) from the SF Pro tracking table.
    const TABLE: [(f32, f32); 22] = [
        (6.0, 0.24),
        (8.0, 0.21),
        (10.0, 0.12),
        (11.0, 0.06),
        (12.0, 0.0),
        (13.0, -0.08),
        (14.0, -0.15),
        (15.0, -0.23),
        (16.0, -0.31),
        (17.0, -0.43),
        (18.0, -0.44),
        (19.0, -0.45),
        (20.0, -0.45),
        (22.0, -0.26),
        (24.0, 0.07),
        (28.0, 0.38),
        (32.0, 0.41),
        (36.0, 0.37),
        (48.0, 0.35),
        (56.0, 0.34),
        (72.0, 0.29),
        (96.0, 0.23),
    ];
    if !size.is_finite() {
        return 0.0;
    }
    let Some((&first, rest)) = TABLE.split_first() else {
        return 0.0;
    };
    let mut prev = first;
    if size <= prev.0 {
        return prev.1;
    }
    for &(s, t) in rest {
        if size <= s {
            let f = (size - prev.0) / (s - prev.0);
            return prev.1 + (t - prev.1) * f;
        }
        prev = (s, t);
    }
    prev.1
}
