//! The iOS Dynamic Type table at the default size category ("Large").
//!
//! Size, weight, line height (leading) and tracking of each text style, from Apple's Human
//! Interface Guidelines, Typography → Specifications → "iOS, iPadOS Dynamic Type sizes" (Large)
//! and the tracking table for SF Pro (checked 2026-12-11). Other size categories arrive with
//! Stage 13.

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
        monospaced_digits: false,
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
