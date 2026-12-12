//! Geometry in points: sizes, points, rectangles, insets, proposals and alignments.

/// A size in points.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

impl Size {
    /// The zero size.
    pub const ZERO: Self = Self::new(0.0, 0.0);

    /// A size.
    #[must_use]
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }

    /// The dimension along `axis`.
    #[must_use]
    pub fn main(self, axis: Axis) -> f32 {
        match axis {
            Axis::Horizontal => self.width,
            Axis::Vertical => self.height,
        }
    }

    /// The dimension across `axis`.
    #[must_use]
    pub fn cross(self, axis: Axis) -> f32 {
        self.main(axis.other())
    }

    /// A size from main / cross dimensions along `axis`.
    #[must_use]
    pub fn from_axis(axis: Axis, main: f32, cross: f32) -> Self {
        match axis {
            Axis::Horizontal => Self::new(main, cross),
            Axis::Vertical => Self::new(cross, main),
        }
    }

    /// Replaces infinite or NaN dimensions by 0 and negative ones by 0.
    #[must_use]
    pub fn sanitized(self) -> Self {
        Self::new(finite(self.width), finite(self.height))
    }
}

/// A non-negative finite value (NaN, infinities and negatives become 0).
#[must_use]
pub fn finite(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

/// A point in points.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    /// Horizontal coordinate.
    pub x: f32,
    /// Vertical coordinate.
    pub y: f32,
}

impl Point {
    /// A point.
    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// A rectangle in points (origin at the top-left corner).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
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

impl Rect {
    /// A rectangle.
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// A rectangle from an origin and a size.
    #[must_use]
    pub const fn from_origin_size(origin: Point, size: Size) -> Self {
        Self::new(origin.x, origin.y, size.width, size.height)
    }

    /// The origin.
    #[must_use]
    pub const fn origin(&self) -> Point {
        Point::new(self.x, self.y)
    }

    /// The size.
    #[must_use]
    pub const fn size(&self) -> Size {
        Size::new(self.width, self.height)
    }

    /// Right edge.
    #[must_use]
    pub fn max_x(&self) -> f32 {
        self.x + self.width
    }

    /// Bottom edge.
    #[must_use]
    pub fn max_y(&self) -> f32 {
        self.y + self.height
    }

    /// The rectangle moved by `(dx, dy)`.
    #[must_use]
    pub fn offset(&self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.width, self.height)
    }

    /// The rectangle shrunk by `insets` (never negative).
    #[must_use]
    pub fn inset(&self, insets: Insets) -> Self {
        Self::new(
            self.x + insets.leading,
            self.y + insets.top,
            (self.width - insets.leading - insets.trailing).max(0.0),
            (self.height - insets.top - insets.bottom).max(0.0),
        )
    }

    /// Edges rounded to the pixel grid of `scale` (pixels per point), like SwiftUI.
    #[must_use]
    pub fn rounded(&self, scale: f32) -> Self {
        let s = if scale > 0.0 { scale } else { 1.0 };
        let r = |v: f32| (v * s).round() / s;
        let (x0, y0) = (r(self.x), r(self.y));
        let (x1, y1) = (r(self.x + self.width), r(self.y + self.height));
        Self::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
    }
}

/// Edge insets in points (leading = left in left-to-right layouts).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Insets {
    /// Top.
    pub top: f32,
    /// Leading.
    pub leading: f32,
    /// Bottom.
    pub bottom: f32,
    /// Trailing.
    pub trailing: f32,
}

impl Insets {
    /// Insets.
    #[must_use]
    pub const fn new(top: f32, leading: f32, bottom: f32, trailing: f32) -> Self {
        Self {
            top,
            leading,
            bottom,
            trailing,
        }
    }

    /// The same inset on every edge.
    #[must_use]
    pub const fn all(v: f32) -> Self {
        Self::new(v, v, v, v)
    }

    /// Total horizontal inset.
    #[must_use]
    pub fn horizontal(&self) -> f32 {
        self.leading + self.trailing
    }

    /// Total vertical inset.
    #[must_use]
    pub fn vertical(&self) -> f32 {
        self.top + self.bottom
    }
}

/// A layout axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Axis {
    /// Left to right.
    Horizontal,
    /// Top to bottom.
    Vertical,
}

impl Axis {
    /// The other axis.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }
}

/// A size proposed by a parent (SwiftUI's `ProposedViewSize`): each dimension is unspecified
/// (`None`, "ideal size"), finite, or infinite.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Proposal {
    /// Proposed width.
    pub width: Option<f32>,
    /// Proposed height.
    pub height: Option<f32>,
}

impl Proposal {
    /// Both dimensions unspecified (the ideal size).
    pub const UNSPECIFIED: Self = Self {
        width: None,
        height: None,
    };
    /// Zero in both dimensions (the minimum size).
    pub const ZERO: Self = Self {
        width: Some(0.0),
        height: Some(0.0),
    };
    /// Infinite in both dimensions (the maximum size).
    pub const INFINITY: Self = Self {
        width: Some(f32::INFINITY),
        height: Some(f32::INFINITY),
    };

    /// A proposal.
    #[must_use]
    pub const fn new(width: Option<f32>, height: Option<f32>) -> Self {
        Self { width, height }
    }

    /// A fully specified proposal.
    #[must_use]
    pub const fn size(size: Size) -> Self {
        Self::new(Some(size.width), Some(size.height))
    }

    /// The proposal along `axis`.
    #[must_use]
    pub fn main(self, axis: Axis) -> Option<f32> {
        match axis {
            Axis::Horizontal => self.width,
            Axis::Vertical => self.height,
        }
    }

    /// A proposal from main / cross dimensions along `axis`.
    #[must_use]
    pub fn from_axis(axis: Axis, main: Option<f32>, cross: Option<f32>) -> Self {
        match axis {
            Axis::Horizontal => Self::new(main, cross),
            Axis::Vertical => Self::new(cross, main),
        }
    }

    /// Unspecified dimensions replaced by `default`.
    #[must_use]
    pub fn or(self, default: Size) -> Size {
        Size::new(
            self.width.unwrap_or(default.width),
            self.height.unwrap_or(default.height),
        )
    }

    /// A key for caches (bit patterns; `None` is a NaN payload no proposal uses).
    pub(crate) fn key(self) -> (u32, u32) {
        let k = |v: Option<f32>| v.map_or(u32::MAX, f32::to_bits);
        (k(self.width), k(self.height))
    }
}

/// Horizontal alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HAlign {
    /// Leading edge.
    Leading,
    /// Centre.
    #[default]
    Center,
    /// Trailing edge.
    Trailing,
}

/// Vertical alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VAlign {
    /// Top edge.
    Top,
    /// Centre.
    #[default]
    Center,
    /// Bottom edge.
    Bottom,
    /// Baseline of the first line of text.
    FirstBaseline,
    /// Baseline of the last line of text.
    LastBaseline,
}

/// A two-dimensional alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Alignment {
    /// Horizontal part.
    pub h: HAlign,
    /// Vertical part.
    pub v: VAlign,
}

impl Alignment {
    /// Centre.
    pub const CENTER: Self = Self::new(HAlign::Center, VAlign::Center);
    /// Top leading corner.
    pub const TOP_LEADING: Self = Self::new(HAlign::Leading, VAlign::Top);

    /// An alignment.
    #[must_use]
    pub const fn new(h: HAlign, v: VAlign) -> Self {
        Self { h, v }
    }
}

/// Offset of a child of width `child` aligned with `align` in a container of width `outer`.
#[must_use]
pub fn align_h(align: HAlign, outer: f32, child: f32) -> f32 {
    match align {
        HAlign::Leading => 0.0,
        HAlign::Center => (outer - child) / 2.0,
        HAlign::Trailing => outer - child,
    }
}

/// Offset of a child of height `child` aligned with `align` in a container of height `outer`
/// (baselines are resolved by the caller; here they fall back to the top edge).
#[must_use]
pub fn align_v(align: VAlign, outer: f32, child: f32) -> f32 {
    match align {
        VAlign::Top | VAlign::FirstBaseline | VAlign::LastBaseline => 0.0,
        VAlign::Center => (outer - child) / 2.0,
        VAlign::Bottom => outer - child,
    }
}

/// Safe-area edges a view ignores (bit set).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Edges(pub u8);

impl Edges {
    /// No edge.
    pub const NONE: Self = Self(0);
    /// Top edge.
    pub const TOP: Self = Self(1);
    /// Leading edge.
    pub const LEADING: Self = Self(2);
    /// Bottom edge.
    pub const BOTTOM: Self = Self(4);
    /// Trailing edge.
    pub const TRAILING: Self = Self(8);
    /// Every edge.
    pub const ALL: Self = Self(15);
    /// Left and right.
    pub const HORIZONTAL: Self = Self(2 | 8);
    /// Top and bottom.
    pub const VERTICAL: Self = Self(1 | 4);

    /// `true` if every edge of `other` is in `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0 && other.0 != 0
    }

    /// The union.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// `true` if empty.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}
