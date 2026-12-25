//! The resolved view tree: one node per SwiftUI view or modifier that matters for layout or
//! drawing, with its structural identity, its layout behaviour and what it draws. It is plain
//! data (no interpreter value), so it can be laid out, painted, snapshotted and serialized.

use swiftpeek_layout::{Edges, Kind};
use swiftpeek_render::{Affine, Blend, Color, ColorMatrix, PathEl, StrokeStyle};
use swiftpeek_text::{FontSpec, TextAlign};

/// Index of a node in a [`ViewTree`].
pub type NodeId = usize;

/// A point in unit coordinates of a frame (`UnitPoint`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitPoint {
    /// 0 = leading edge, 1 = trailing edge.
    pub x: f32,
    /// 0 = top edge, 1 = bottom edge.
    pub y: f32,
}

impl UnitPoint {
    /// A unit point.
    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// A resolved `ShapeStyle`.
#[derive(Debug, Clone, PartialEq)]
pub enum Fill {
    /// A color.
    Color(Color),
    /// `LinearGradient` in unit coordinates of the filled frame.
    Linear {
        /// Stops `(offset, color)`.
        stops: Vec<(f32, Color)>,
        /// Start point.
        start: UnitPoint,
        /// End point.
        end: UnitPoint,
    },
    /// `RadialGradient`.
    Radial {
        /// Stops `(offset, color)`.
        stops: Vec<(f32, Color)>,
        /// Centre.
        center: UnitPoint,
        /// Start radius in points.
        start_radius: f32,
        /// End radius in points.
        end_radius: f32,
    },
    /// `AngularGradient`.
    Angular {
        /// Stops `(offset, color)`.
        stops: Vec<(f32, Color)>,
        /// Centre.
        center: UnitPoint,
        /// Start angle, in turns clockwise from the trailing side.
        start: f32,
        /// End angle, in turns.
        end: f32,
    },
    /// `Material`: what is behind, blurred under a tint.
    Material {
        /// The tint over the blurred background.
        tint: Color,
        /// Opacity of the whole.
        opacity: f32,
    },
}

impl Fill {
    /// The fill with its opacity multiplied by `o`.
    #[must_use]
    pub fn with_opacity(&self, o: f32) -> Self {
        match self {
            Self::Color(c) => Self::Color(c.with_opacity(o)),
            Self::Material { tint, opacity } => Self::Material {
                tint: *tint,
                opacity: opacity * o,
            },
            Self::Linear { stops, start, end } => Self::Linear {
                stops: stops.iter().map(|(p, c)| (*p, c.with_opacity(o))).collect(),
                start: *start,
                end: *end,
            },
            Self::Radial {
                stops,
                center,
                start_radius,
                end_radius,
            } => Self::Radial {
                stops: stops.iter().map(|(p, c)| (*p, c.with_opacity(o))).collect(),
                center: *center,
                start_radius: *start_radius,
                end_radius: *end_radius,
            },
            Self::Angular {
                stops,
                center,
                start,
                end,
            } => Self::Angular {
                stops: stops.iter().map(|(p, c)| (*p, c.with_opacity(o))).collect(),
                center: *center,
                start: *start,
                end: *end,
            },
        }
    }

    /// A representative color (the solid color, or the first stop).
    #[must_use]
    pub fn main_color(&self) -> Color {
        match self {
            Self::Color(c) => *c,
            Self::Material { tint, opacity } => tint.with_opacity(*opacity),
            Self::Linear { stops, .. }
            | Self::Radial { stops, .. }
            | Self::Angular { stops, .. } => stops.first().map_or(Color::CLEAR, |s| s.1),
        }
    }

    /// Turns a gradient with the square it fills, by quarter turns clockwise.
    pub(crate) fn turn(&mut self, quarters: u8) {
        for _ in 0..quarters % 4 {
            let turned = |p: &mut UnitPoint| *p = UnitPoint::new(1.0 - p.y, p.x);
            match self {
                Self::Color(_) | Self::Material { .. } => {}
                Self::Linear { start, end, .. } => {
                    turned(start);
                    turned(end);
                }
                Self::Radial { center, .. } => turned(center),
                Self::Angular {
                    center, start, end, ..
                } => {
                    turned(center);
                    *start += 0.25;
                    *end += 0.25;
                }
            }
        }
    }

    /// Short text for snapshots.
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Self::Color(c) => c.hex(),
            Self::Material { tint, opacity } => {
                format!("material({})", tint.with_opacity(*opacity).hex())
            }
            Self::Linear { stops, .. } => format!(
                "linear({})",
                stops
                    .iter()
                    .map(|s| s.1.hex())
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            Self::Radial { stops, .. } => format!(
                "radial({})",
                stops
                    .iter()
                    .map(|s| s.1.hex())
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            Self::Angular { stops, .. } => format!(
                "angular({})",
                stops
                    .iter()
                    .map(|s| s.1.hex())
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
        }
    }
}

/// A shape, resolved against the frame of the view that draws it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShapeKind {
    /// `Rectangle`.
    Rect,
    /// `RoundedRectangle(cornerRadius:style:)`.
    RoundedRect {
        /// Radius.
        radius: f32,
        /// `.continuous` corners.
        continuous: bool,
    },
    /// `Circle`: the largest circle centred in the frame.
    Circle,
    /// `Ellipse`.
    Ellipse,
    /// `Capsule`.
    Capsule,
    /// `Circle().trim(from:to:)` / `Ellipse().trim(from:to:)`: an open arc of the outline,
    /// which starts at the trailing edge and runs clockwise (SwiftUI's path order).
    Arc {
        /// `Circle` (the largest circle centred in the frame) rather than `Ellipse`.
        circle: bool,
        /// Trim start and end, `0 ≤ from ≤ to ≤ 1`.
        from: f32,
        /// See `from`.
        to: f32,
        /// Quarter turns clockwise from `rotationEffect` (multiples of 90°): the start point
        /// moves, which is exact for circles.
        turns: u8,
        /// `StrokeStyle(lineCap: .round)`.
        round_caps: bool,
    },
    /// Any other shape (`Path`, a shape of the project, a transformed or trimmed shape): its
    /// outline in [`ViewTree::paths`], known once the view has its frame.
    Path(usize),
}

/// The outline of a [`ShapeKind::Path`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PathShape {
    /// The outline, relative to the origin of the frame it was made for.
    pub elements: Vec<PathEl>,
    /// The size of that frame.
    pub size: swiftpeek_layout::Size,
    /// `FillStyle(eoFill: true)`.
    pub even_odd: bool,
}

impl ShapeKind {
    /// `self` trimmed to `from…to` (fractions of the outline); `None` for shapes whose trim is
    /// not drawn (rectangles, capsules: the whole outline stays).
    #[must_use]
    pub fn trimmed(self, from: f32, to: f32) -> Option<Self> {
        let clamp = |v: f32| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        let (from, to) = (clamp(from), clamp(to));
        match self {
            Self::Circle | Self::Ellipse => Some(Self::Arc {
                circle: self == Self::Circle,
                from,
                to: to.max(from),
                turns: 0,
                round_caps: false,
            }),
            Self::Arc {
                circle,
                from: f0,
                to: t0,
                turns,
                round_caps,
            } => {
                // A trim of a trim is relative to the trimmed part.
                let span = t0 - f0;
                Some(Self::Arc {
                    circle,
                    from: f0 + span * from,
                    to: f0 + span * to.max(from),
                    turns,
                    round_caps,
                })
            }
            _ => None,
        }
    }
    /// Short name for snapshots.
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Self::Rect => "Rectangle".to_owned(),
            Self::RoundedRect { radius, continuous } => format!(
                "RoundedRectangle({}{})",
                num(*radius),
                if *continuous { ", continuous" } else { "" }
            ),
            Self::Circle => "Circle".to_owned(),
            Self::Ellipse => "Ellipse".to_owned(),
            Self::Capsule => "Capsule".to_owned(),
            Self::Arc {
                circle,
                from,
                to,
                turns,
                round_caps,
            } => format!(
                "{}.trim({}, {}){}{}",
                if *circle { "Circle" } else { "Ellipse" },
                num(*from),
                num(*to),
                if *turns > 0 {
                    format!(" turns {turns}")
                } else {
                    String::new()
                },
                if *round_caps { " round" } else { "" }
            ),
            Self::Path(_) => "Path".to_owned(),
        }
    }
}

/// A paragraph to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct TextDraw {
    /// The string.
    pub text: String,
    /// Font.
    pub font: FontSpec,
    /// Color or gradient.
    pub fill: Fill,
    /// `multilineTextAlignment`.
    pub align: TextAlign,
    /// `lineLimit`.
    pub line_limit: Option<usize>,
    /// `minimumScaleFactor`: how small the font may get before the text is truncated.
    pub min_scale: f32,
    /// Underline.
    pub underline: bool,
    /// Strikethrough.
    pub strikethrough: bool,
    /// `underline(color:)`, `strikethrough(color:)`: other colors than the text's.
    pub line_fills: [Option<Fill>; 2],
    /// `underline(pattern:)`, `strikethrough(pattern:)`.
    pub line_patterns: [LinePattern; 2],
    /// The parts with a style of their own (Markdown, `Text + Text`, `AttributedString`), from
    /// the start to the end of the string. Empty: the whole text has the style above.
    pub runs: Vec<TextRun>,
}

/// `Text.LineStyle.Pattern`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LinePattern {
    /// One line.
    #[default]
    Solid,
    /// `.dot`.
    Dot,
    /// `.dash`.
    Dash,
    /// `.dashDot`.
    DashDot,
    /// `.dashDotDot`.
    DashDotDot,
}

impl LinePattern {
    /// Lengths of its marks and gaps, alternately, in thicknesses of the line.
    pub(crate) fn lengths(self) -> &'static [f32] {
        match self {
            Self::Solid => &[],
            Self::Dot => &[3.0, 3.0],
            Self::Dash => &[10.0, 5.0],
            Self::DashDot => &[10.0, 3.0, 3.0, 3.0],
            Self::DashDotDot => &[10.0, 3.0, 3.0, 3.0, 3.0, 3.0],
        }
    }
}

/// A part of a paragraph with its own style.
#[derive(Debug, Clone, PartialEq)]
pub struct TextRun {
    /// Byte offset of its end in the string; it starts where the one before ends.
    pub end: usize,
    /// Font.
    pub font: FontSpec,
    /// Color or gradient.
    pub fill: Fill,
    /// Underline.
    pub underline: bool,
    /// Strikethrough.
    pub strikethrough: bool,
    /// See [`TextDraw::line_fills`].
    pub line_fills: [Option<Fill>; 2],
    /// `underline(pattern:)`, `strikethrough(pattern:)`.
    pub line_patterns: [LinePattern; 2],
    /// `AttributedString.backgroundColor`.
    pub background: Option<Fill>,
}

/// A value on a chart axis (`PlottableValue`).
#[derive(Debug, Clone, PartialEq)]
pub enum ChartValue {
    /// A quantity.
    Num(f64),
    /// A category (strings, dates, enum cases), placed in order of first appearance.
    Cat(String),
}

/// The kind of a Swift Charts mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkKind {
    /// `BarMark`.
    Bar,
    /// `LineMark`.
    Line,
    /// `PointMark`.
    Point,
    /// `AreaMark`.
    Area,
    /// `RuleMark`.
    Rule,
    /// `RectangleMark`.
    Rectangle,
    /// `SectorMark`.
    Sector,
}

/// A `MarkDimension`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MarkSize {
    /// `.automatic`.
    Auto,
    /// `.fixed(_:)`, in points.
    Fixed(f32),
    /// `.ratio(_:)` of the band (or of the radius for a sector).
    Ratio(f32),
    /// `.inset(_:)` from the band edges.
    Inset(f32),
}

/// One resolved mark of a chart.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartMark {
    /// Kind.
    pub kind: MarkKind,
    /// `x` (or `xStart`).
    pub x: Option<ChartValue>,
    /// `xEnd`.
    pub x_end: Option<ChartValue>,
    /// `y` (or `yStart`).
    pub y: Option<ChartValue>,
    /// `yEnd`.
    pub y_end: Option<ChartValue>,
    /// The angle value of a `SectorMark`.
    pub angle: f64,
    /// Resolved style (explicit, series color or the default).
    pub fill: Fill,
    /// Series (`foregroundStyle(by:)`, `series:`): lines and areas connect within a series.
    pub series: Option<String>,
    /// `position(by:)`: bars of a category side by side instead of stacked.
    pub group: Option<String>,
    /// `cornerRadius` (`None`: the end of a bar is a little rounded).
    pub corner: Option<f32>,
    /// Line width of lines and rules.
    pub line_width: f32,
    /// Dashes and gaps of lines and rules (empty: solid).
    pub dash: Vec<f32>,
    /// `interpolationMethod`.
    pub curve: Curve,
    /// Diameter of the point symbol (points, or lines with `symbol`).
    pub symbol: Option<f32>,
    /// The symbol is a ring (`.symbol(.circle)` on a line).
    pub ring: bool,
    /// `width:` of bars and rectangles.
    pub width: MarkSize,
    /// `height:` of bars and rectangles.
    pub height: MarkSize,
    /// `innerRadius:` of a sector.
    pub inner: MarkSize,
    /// `outerRadius:` of a sector.
    pub outer: MarkSize,
    /// `angularInset:` of a sector, in points.
    pub inset: f32,
    /// Bars and areas of a category stack (`stacking: .standard`).
    pub stacked: bool,
}

/// How a line or an area goes from one point to the next (`InterpolationMethod`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    /// Straight segments.
    Linear,
    /// A centripetal Catmull-Rom spline.
    CatmullRom,
    /// A cardinal spline.
    Cardinal,
    /// A cubic that keeps the monotonicity of the data.
    Monotone,
    /// Steps at the start, the middle or the end of each interval.
    StepStart,
    /// See [`Self::StepStart`].
    StepCenter,
    /// See [`Self::StepStart`].
    StepEnd,
}

/// The values an axis of numbers marks (`AxisMarks(values:)`).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum TickPick {
    /// Round values, about three intervals.
    #[default]
    Auto,
    /// About this many round values.
    Count(usize),
    /// The multiples of a step.
    Stride(f64),
    /// These values.
    Values(Vec<f64>),
}

/// One mark of an axis of numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct NumTick {
    /// The value.
    pub value: f64,
    /// Whether a grid line is drawn.
    pub grid: bool,
    /// The grid line goes on beside the labels.
    pub tick: bool,
    /// The label (`None`: no label).
    pub label: Option<String>,
}

/// What an `AxisMarks` asks of an axis of numbers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NumAxis {
    /// The values marked.
    pub pick: TickPick,
    /// What its content shows for each value (`None`: a grid line and the number).
    pub marks: Option<Vec<NumTick>>,
}

/// One mark of a category axis: the category, its grid line and its label.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartTick {
    /// The category.
    pub value: String,
    /// `AxisGridLine`.
    pub grid: bool,
    /// The grid line goes on beside the labels.
    pub tick: bool,
    /// `AxisValueLabel`.
    pub label: Option<String>,
    /// The label is in the middle of the category (names), not after its line (dates).
    pub centered: bool,
}

/// A `Chart`, drawn into its frame (axes, grid, marks, legend).
#[derive(Debug, Clone, PartialEq)]
pub struct ChartDraw {
    /// The marks an `AxisMarks` gives a category x axis (`None`: automatic).
    pub x_ticks: Option<Vec<ChartTick>>,
    /// The marks an `AxisMarks` gives a category y axis (`None`: automatic).
    pub y_ticks: Option<Vec<ChartTick>>,
    /// The marks of an x axis of numbers.
    pub x_num: NumAxis,
    /// The marks of a y axis of numbers.
    pub y_num: NumAxis,
    /// `chartXAxisLabel`.
    pub x_title: Option<String>,
    /// `chartYAxisLabel`.
    pub y_title: Option<String>,
    /// Marks, in declaration order.
    pub marks: Vec<ChartMark>,
    /// The x axis is shown.
    pub x_axis: bool,
    /// The y axis is shown.
    pub y_axis: bool,
    /// The y labels are on the leading side (`AxisMarks(position: .leading)`).
    pub y_leading: bool,
    /// `chartXScale(domain:)`.
    pub x_domain: Option<(f64, f64)>,
    /// `chartYScale(domain:)`.
    pub y_domain: Option<(f64, f64)>,
    /// The automatic numeric scales include zero.
    pub x_zero: bool,
    /// The automatic numeric scales include zero.
    pub y_zero: bool,
    /// Legend entries (empty: no legend).
    pub legend: Vec<(String, Fill)>,
    /// Font of axis labels and legend.
    pub label_font: FontSpec,
    /// Color of axis labels and legend.
    pub label: Color,
    /// Grid lines.
    pub grid: Color,
    /// Background behind the chart (cuts between sectors).
    pub background: Color,
}

/// What a node draws (its children are drawn after, except decorations of a background).
#[derive(Debug, Clone, PartialEq)]
pub enum Draw {
    /// Nothing (containers, layout modifiers).
    None,
    /// Text.
    Text(TextDraw),
    /// A filled and/or stroked shape.
    Shape {
        /// Geometry.
        shape: ShapeKind,
        /// Fill.
        fill: Option<Fill>,
        /// Stroke: style, width, inset inside the frame (`strokeBorder`).
        stroke: Option<(Fill, f32, bool)>,
        /// Caps, joins and dashes of the stroke, when they are not the default ones.
        style: Option<Box<StrokeStyle>>,
    },
    /// An image asset drawn into the frame.
    Image {
        /// Index into [`ViewTree::images`].
        image: usize,
    },
    /// An SF Symbol, drawn with the free glyph its name maps to (`crates/symbols`).
    Symbol {
        /// Symbol name.
        name: String,
        /// Color.
        fill: Fill,
        /// Weight of the surrounding font.
        weight: f32,
        /// Baseline offset from the bottom of the frame, as a fraction of its height (the
        /// iOS Simulator metrics of the name, ADR-0019; 0.18 for unmeasured names).
        baseline: f32,
    },
    /// A hairline divider.
    Divider(Color),
    /// A toggle switch.
    Switch {
        /// On.
        on: bool,
        /// Track color when on.
        tint: Color,
        /// Track color when off.
        off: Color,
        /// Track size (width, height).
        track: (f32, f32),
        /// Knob width (its height is the track's less 4 pt; wider than high: a pill).
        knob: f32,
    },
    /// A `Slider` track and knob (the value is a fraction of the bounds).
    Slider {
        /// Position of the knob, 0…1.
        fraction: f32,
        /// Filled part of the track.
        tint: Color,
        /// Rest of the track.
        track: Color,
        /// Knob size (width, height; equal: a circle, else a pill).
        knob: (f32, f32),
        /// Track thickness.
        thickness: f32,
    },
    /// A linear `ProgressView` / `Gauge` bar.
    Progress {
        /// Filled fraction, 0…1.
        fraction: f32,
        /// Filled part.
        tint: Color,
        /// Track.
        track: Color,
    },
    /// An indeterminate circular `ProgressView`.
    Spinner {
        /// Spoke color.
        color: Color,
    },
    /// A circular `Gauge` ring.
    Ring {
        /// Filled fraction, 0…1, clockwise from the top.
        fraction: f32,
        /// Filled arc.
        tint: Color,
        /// Track.
        track: Color,
        /// Line width.
        width: f32,
        /// `.accessoryCircular`: a ring open at the bottom, with a dot at the value.
        open: bool,
    },
    /// A Swift Charts chart.
    Chart(Box<ChartDraw>),
    /// A placeholder for something SwiftPeek cannot render.
    Placeholder {
        /// Short label.
        label: String,
        /// Color scheme is dark.
        dark: bool,
    },
    /// Draw the children with an opacity.
    Opacity(f32),
    /// Clip the children to a shape.
    Clip(ShapeKind),
    /// `.shadow`: each thing the children draw casts one.
    Shadows {
        /// Color.
        color: Color,
        /// Blur radius.
        radius: f32,
        /// Offset x.
        x: f32,
        /// Offset y.
        y: f32,
    },
    /// The shadow of a panel or a control: one, with the shape of its first background.
    Shadow {
        /// Color.
        color: Color,
        /// Blur radius.
        radius: f32,
        /// Offset x.
        x: f32,
        /// Offset y.
        y: f32,
    },
    /// Not drawn (`hidden()`), still laid out.
    Hidden,
    /// `scaleEffect`: the children are drawn scaled about a point of the frame (`anchor`, in
    /// unit coordinates); the layout does not change.
    Scale {
        /// Horizontal factor.
        x: f32,
        /// Vertical factor.
        y: f32,
        /// Anchor, `(0.5, 0.5)` for the centre.
        anchor: (f32, f32),
    },
    /// `rotationEffect`, `rotation3DEffect`, `transformEffect`: the children are drawn through
    /// a transform about a point of the frame; the layout does not change.
    Transform {
        /// The transform.
        matrix: Affine,
        /// Anchor, in unit coordinates.
        anchor: (f32, f32),
    },
    /// `blur`: the radius.
    Blur(f32),
    /// `brightness`, `contrast`, `saturation`, `colorMultiply`…
    Colors(Box<ColorMatrix>),
    /// `blendMode` (`Normal`: a `compositingGroup`).
    Blend(Blend),
    /// `mask`: the first child is drawn where the others are opaque.
    Mask,
    /// `Canvas`: commands of [`ViewTree::drawings`].
    Canvas(usize),
}

/// A node of the view tree.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewNode {
    /// Structural identity (path of builder positions, types and explicit ids).
    pub id: String,
    /// Display name (`Text`, `VStack`, `.padding`, `MyView`…).
    pub name: String,
    /// Arguments shown in snapshots and the UI tree.
    pub props: Vec<(String, String)>,
    /// Layout behaviour.
    pub layout: Kind,
    /// `layoutPriority`.
    pub priority: f32,
    /// `ignoresSafeArea` edges.
    pub ignores_safe_area: Edges,
    /// The content is laid out again in the extended frame (a user `ignoresSafeArea()`);
    /// `false`: only the frame grows (backgrounds and system chrome).
    pub extends_content: bool,
    /// The content of a screen between its bars ([`swiftpeek_layout::Node::safe_region`]).
    pub safe_region: bool,
    /// Drawn over its siblings, and touched before them, wherever it stands among them (the
    /// bars of a screen, over the content that reaches under them).
    pub in_front: bool,
    /// Lazy stacks and grids fill their cross axis.
    pub fill: Option<swiftpeek_layout::CrossFill>,
    /// `Grid` cell options (`gridCellColumns`…).
    pub cell: Option<swiftpeek_layout::GridCell>,
    /// Drawing.
    pub draw: Draw,
    /// Children in order.
    pub children: Vec<NodeId>,
    /// The node can be tapped (a button action is registered for it).
    pub tappable: bool,
    /// Size of a leaf that is not text (symbols, images, switches); `None`: zero.
    pub intrinsic: Option<swiftpeek_layout::Size>,
    /// `accessibilityIdentifier` (MCP targets `{ "id": … }`).
    pub identifier: Option<String>,
    /// The call in the program that produced the node (the view or modifier expression);
    /// `None` for nodes made by the runtime alone (bars, list chrome) or by user views.
    pub source: Option<SourceLoc>,
    /// The layout direction changes at this node (`Some(true)`: right to left): the root
    /// of a right-to-left session, or the first nodes under `.environment(\.layoutDirection,
    /// _)` (ADR-0021). The subtree is laid out left to right, then mirrored.
    pub rtl: Option<bool>,
}

/// A place in the program: file key (relative to the project root) and line / column range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLoc {
    /// File key.
    pub file: String,
    /// Range of the expression.
    pub range: swiftpeek_syntax::Range,
}

impl SourceLoc {
    /// `File.swift:24:17` (start position).
    #[must_use]
    pub fn short(&self) -> String {
        format!(
            "{}:{}:{}",
            self.file, self.range.start.line, self.range.start.column
        )
    }
}

impl ViewNode {
    /// A node.
    #[must_use]
    pub fn new(id: String, name: &str, layout: Kind, draw: Draw) -> Self {
        Self {
            id,
            name: name.to_owned(),
            props: Vec::new(),
            layout,
            priority: 0.0,
            ignores_safe_area: Edges::NONE,
            extends_content: false,
            safe_region: false,
            in_front: false,
            fill: None,
            cell: None,
            draw,
            children: Vec::new(),
            tappable: false,
            intrinsic: None,
            identifier: None,
            source: None,
            rtl: None,
        }
    }
}

/// The view tree of a screen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ViewTree {
    /// Nodes.
    pub nodes: Vec<ViewNode>,
    /// Grid descriptions referenced by [`swiftpeek_layout::Kind::Grid`] nodes.
    pub grids: Vec<swiftpeek_layout::GridSpec>,
    /// The root.
    pub root: Option<NodeId>,
    /// Image assets referenced by [`Draw::Image`].
    pub images: Vec<ImageDraw>,
    /// Outlines referenced by [`ShapeKind::Path`].
    pub paths: Vec<PathShape>,
    /// What each [`Draw::Canvas`] draws, from the origin of its frame.
    pub drawings: Vec<Vec<swiftpeek_render::Item>>,
}

/// What a [`Draw::Image`] draws.
#[derive(Debug, Clone, PartialEq)]
pub enum ImageDraw {
    /// Pixels stretched to the frame (already tinted when drawn as a template).
    Raster {
        /// The pixels drawn.
        image: std::sync::Arc<swiftpeek_render::Image>,
        /// The asset's own pixels (`renderingMode(.original)`).
        original: std::sync::Arc<swiftpeek_render::Image>,
    },
    /// A vector asset (SVG / PDF) scaled to the frame.
    Vector {
        /// The paths.
        image: std::sync::Arc<swiftpeek_vector::VectorImage>,
        /// Drawn in this style instead of its own colors (a template).
        tint: Option<Fill>,
    },
}

impl ViewTree {
    /// Adds a node.
    pub fn push(&mut self, node: ViewNode) -> NodeId {
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    /// `children` in drawing order: those in front of their siblings last
    /// ([`ViewNode::in_front`]).
    #[must_use]
    pub fn painted(&self, children: &[NodeId]) -> Vec<NodeId> {
        let front = |c: &NodeId| self.get(*c).is_some_and(|n| n.in_front);
        let (over, mut out): (Vec<NodeId>, Vec<NodeId>) = children.iter().copied().partition(front);
        out.extend(over);
        out
    }

    /// The node `id`.
    #[must_use]
    pub fn get(&self, id: NodeId) -> Option<&ViewNode> {
        self.nodes.get(id)
    }

    /// Indented text dump (snapshots and `--tree` debugging): name, props, then children.
    #[must_use]
    pub fn dump(&self, frames: Option<&[swiftpeek_layout::Rect]>) -> String {
        let mut out = String::new();
        if let Some(root) = self.root {
            self.dump_node(root, 0, frames, &mut out);
        }
        out
    }

    fn dump_node(
        &self,
        id: NodeId,
        depth: usize,
        frames: Option<&[swiftpeek_layout::Rect]>,
        out: &mut String,
    ) {
        let Some(n) = self.nodes.get(id) else {
            return;
        };
        if depth > 200 {
            return;
        }
        for _ in 0..depth {
            out.push_str("  ");
        }
        out.push_str(&n.name);
        if !n.props.is_empty() {
            let p: Vec<String> = n
                .props
                .iter()
                .map(|(k, v)| {
                    if k.is_empty() {
                        v.clone()
                    } else {
                        format!("{k}: {v}")
                    }
                })
                .collect();
            out.push('(');
            out.push_str(&p.join(", "));
            out.push(')');
        }
        if let Some(ident) = &n.identifier {
            out.push_str(" #");
            out.push_str(ident);
        }
        match n.rtl {
            Some(true) => out.push_str(" [rtl]"),
            Some(false) => out.push_str(" [ltr]"),
            None => {}
        }
        if let Some(f) = frames.and_then(|f| f.get(id)) {
            out.push_str(&format!(
                " @ {} {} {}×{}",
                num(f.x),
                num(f.y),
                num(f.width),
                num(f.height)
            ));
        }
        out.push('\n');
        for &c in &n.children {
            self.dump_node(c, depth + 1, frames, out);
        }
    }
}

/// A number with at most two decimals and no trailing zeros (deterministic text).
#[must_use]
pub fn num(v: f32) -> String {
    if !v.is_finite() {
        return "0".to_owned();
    }
    let r = (f64::from(v) * 100.0).round() / 100.0;
    let s = format!("{r:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}
