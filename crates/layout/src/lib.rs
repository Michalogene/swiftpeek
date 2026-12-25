//! SwiftUI's two-phase layout protocol (propose / respond / place) and the built-in containers.
//!
//! A [`Tree`] of [`Node`]s describes the layout-relevant structure of a screen: stacks, frames,
//! padding, spacers, shapes, and leaves whose size the host measures through [`Measure`]
//! (text, images, fixed-size controls). [`layout`] proposes the screen's safe area to the root,
//! lets every node answer a size for the proposal it receives, places children, and returns the
//! absolute frame of every node rounded to the pixel grid like SwiftUI.
//!
//! The algorithms follow SwiftUI's observable behaviour (ARCHITECTURE §4.5): stacks distribute
//! space to the least flexible children first, in `layoutPriority` groups; `frame` has a fixed
//! and a flexible form; `fixedSize` proposes `nil`; backgrounds and overlays are sized by their
//! base. Every function is total: sizes are never NaN or negative, and infinite answers (used
//! only to probe flexibility) never reach a frame.

#![forbid(unsafe_code)]

mod geometry;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

pub use crate::geometry::{
    Alignment, Axis, Edges, HAlign, Insets, Point, Proposal, Rect, Size, VAlign, align_h, align_v,
    finite,
};

/// Name of this crate, used by `swiftpeek --version --verbose` and diagnostics.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Index of a node in a [`Tree`].
pub type NodeId = usize;

/// Default spacing between the children of a stack and default `Spacer` minimum length.
pub const DEFAULT_SPACING: f32 = 8.0;

/// Default spacing between two texts that follow each other in a `VStack` (measured in the
/// iOS 18 Simulator: body text over body text, Stage 11b). SwiftUI derives it from the texts'
/// spacing preferences; other pairs keep [`DEFAULT_SPACING`].
pub const TEXT_TEXT_SPACING: f32 = 2.0;

/// Size a flexible view (shape, color) answers for an unspecified proposal.
pub const DEFAULT_FLEXIBLE_SIZE: f32 = 10.0;

/// Maximum nesting the engine follows; deeper nodes answer a zero size.
pub const MAX_DEPTH: usize = 256;

/// The flexible form of `frame(minWidth:idealWidth:maxWidth:minHeight:idealHeight:maxHeight:)`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FlexFrame {
    /// Minimum width.
    pub min_width: Option<f32>,
    /// Ideal width.
    pub ideal_width: Option<f32>,
    /// Maximum width.
    pub max_width: Option<f32>,
    /// Minimum height.
    pub min_height: Option<f32>,
    /// Ideal height.
    pub ideal_height: Option<f32>,
    /// Maximum height.
    pub max_height: Option<f32>,
    /// Alignment of the child.
    pub alignment: Alignment,
}

/// What a node does in layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// A view measured by the host ([`Measure::measure`]): text, images, fixed controls.
    Leaf,
    /// A view that takes the proposed size (shapes, colors, gradients, placeholders).
    Flexible,
    /// A view that takes the largest square in the proposed size (`Circle`).
    Square,
    /// `Spacer(minLength:)`.
    Spacer {
        /// Minimum length (default [`DEFAULT_SPACING`]).
        min_length: Option<f32>,
    },
    /// `Divider()`: a hairline across the parent stack's axis.
    Divider,
    /// `VStack` / `HStack`: children along `axis`.
    Stack {
        /// Main axis.
        axis: Axis,
        /// Cross-axis alignment (`h` for a vertical stack, `v` for a horizontal one).
        alignment: Alignment,
        /// Spacing between children (default [`DEFAULT_SPACING`]).
        spacing: Option<f32>,
    },
    /// `ZStack`: children on top of each other.
    ZStack {
        /// Alignment of the children.
        alignment: Alignment,
    },
    /// Space around the content of a control or a system view.
    Padding(Insets),
    /// `.padding(…)` in the code: like [`Self::Padding`], but a list row measures its insets
    /// from its outer edge, whatever is inside.
    Margin(Insets),
    /// A list row over its separator: child 0 is the row, child 1 a line along its bottom edge
    /// that starts where the text `text` of the row does.
    RowSeparator {
        /// The node of the text (`None`: the line starts at `leading`).
        text: Option<NodeId>,
        /// Where the line of a row without a text starts.
        leading: f32,
        /// Between the end of the line and the edge.
        trailing: f32,
    },
    /// The padding of a list row, like SwiftUI's spacing preferences: `insets` on every edge,
    /// and at least `text` between the top / bottom edge and the nearest text inside (a body
    /// row is 11 pt from its text but 4 pt from a taller icon or a `Color`).
    RowPadding {
        /// Minimum insets.
        insets: Insets,
        /// Minimum vertical distance from the edge to a text.
        text: f32,
    },
    /// `frame(width:height:alignment:)`.
    Frame {
        /// Fixed width.
        width: Option<f32>,
        /// Fixed height.
        height: Option<f32>,
        /// Alignment of the child.
        alignment: Alignment,
    },
    /// `frame(minWidth:…)`.
    FlexFrame(FlexFrame),
    /// `fixedSize(horizontal:vertical:)`.
    FixedSize {
        /// Ideal width.
        horizontal: bool,
        /// Ideal height.
        vertical: bool,
    },
    /// `background`: child 0 is the base, the others are proposed its size.
    Background {
        /// Alignment of the decorations.
        alignment: Alignment,
    },
    /// `overlay`: child 0 is the base, the others are proposed its size.
    Overlay {
        /// Alignment of the decorations.
        alignment: Alignment,
    },
    /// `offset`: moves the child without changing the layout.
    Offset {
        /// Horizontal shift.
        x: f32,
        /// Vertical shift.
        y: f32,
    },
    /// `position(x:y:)`: takes the proposed size and puts its child's centre at `(x, y)`.
    Position {
        /// Horizontal position of the child's centre.
        x: f32,
        /// Vertical position of the child's centre.
        y: f32,
    },
    /// `aspectRatio(_:contentMode:)`.
    AspectRatio {
        /// Width / height (`None`: the child's ideal ratio).
        ratio: Option<f32>,
        /// `.fill` rather than `.fit`.
        fill: bool,
    },
    /// A modifier that does not change layout (opacity, clip, foreground…): one child.
    Passthrough,
    /// A navigation stack: like [`Kind::Passthrough`], but when its frame starts at the top of
    /// the safe area it rises by `lift` and lays its content out in the taller frame (UIKit
    /// puts the navigation bar 56.33 pt from the top on the iPhone 16 Pro, above the 62 pt
    /// safe-area inset).
    BarTop {
        /// Points above the safe-area top.
        lift: f32,
    },
    /// `ScrollView`: proposes `nil` along its scroll axes, takes the proposed size and shifts
    /// its content by the scroll offset (clamped to the content).
    Scroll {
        /// Scrolls horizontally.
        horizontal: bool,
        /// Scrolls vertically.
        vertical: bool,
        /// Requested content offset `(x, y)` in points (positive: scrolled towards the end).
        offset: (f32, f32),
        /// Where content shorter than the view sits along the scroll axes (`(0, 0)`: at the
        /// start, `(1, 1)`: at the end; `defaultScrollAnchor`).
        anchor: (f32, f32),
    },
    /// `LazyVGrid` / `LazyHGrid`: children in tracks described by [`Tree::grids`]`[spec]`.
    Grid {
        /// Index into [`Tree::grids`].
        spec: usize,
    },
    /// `GeometryReader`: takes the proposed size, children at the top-leading corner.
    Geometry,
    /// `Grid`: children are rows ([`Kind::GridRow`]) whose cells line up in columns, or views
    /// that span every column. Columns are as wide as their widest cell, rows as tall as their
    /// tallest one; the space a proposal leaves is shared like in a stack.
    EagerGrid {
        /// Alignment of the cells in their slots.
        alignment: Alignment,
        /// Spacing between columns (`nil`: [`DEFAULT_SPACING`]).
        horizontal_spacing: Option<f32>,
        /// Spacing between rows (`nil`: [`DEFAULT_SPACING`]).
        vertical_spacing: Option<f32>,
    },
    /// `ViewThatFits`: the first child whose ideal size fits the proposal on the constrained
    /// axes (the last child when none fits) is laid out; the others are not placed
    /// ([`Laid::choices`]).
    FirstFit {
        /// The width is constrained.
        horizontal: bool,
        /// The height is constrained.
        vertical: bool,
    },
    /// A custom `Layout`: the host answers its size and placements ([`Measure::custom`]); a
    /// `ZStack` when the host has no answer.
    Custom,
    /// `GridRow`: one row of a [`Kind::EagerGrid`] (placed by the grid); outside a grid it is
    /// a horizontal stack.
    GridRow {
        /// Vertical alignment of the row's cells (`nil`: the grid's).
        alignment: Option<VAlign>,
    },
}

/// A cell's options in a `Grid` (`gridCellColumns`, `gridCellUnsizedAxes`,
/// `gridColumnAlignment`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridCell {
    /// Number of columns the cell spans (at least 1).
    pub columns: u16,
    /// The cell takes its slot's width without sizing its column.
    pub unsized_horizontal: bool,
    /// The cell takes its row's height without sizing it.
    pub unsized_vertical: bool,
    /// Horizontal alignment of the whole column.
    pub column_alignment: Option<HAlign>,
}

impl Default for GridCell {
    fn default() -> Self {
        Self {
            columns: 1,
            unsized_horizontal: false,
            unsized_vertical: false,
            column_alignment: None,
        }
    }
}

/// Lazy stacks and grids fill their cross axis: they answer at least the finite proposal on
/// the axes given and align their content inside (measured in the iOS 18 Simulator, Stage 12:
/// a `LazyHGrid` of two 30 pt rows in a horizontal scroll view is as tall as the space it is
/// offered).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrossFill {
    /// Fills the proposed width.
    pub horizontal: bool,
    /// Fills the proposed height.
    pub vertical: bool,
    /// Alignment of the content in the filled frame.
    pub alignment: Alignment,
}

/// A layout node.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Behaviour.
    pub kind: Kind,
    /// Children in order.
    pub children: Vec<NodeId>,
    /// `layoutPriority` (default 0).
    pub priority: f32,
    /// Safe-area edges this view extends into (`ignoresSafeArea`).
    pub ignores_safe_area: Edges,
    /// The view lays its content out again in the extended frame, so its children reach the
    /// screen edges too (a view modified by `ignoresSafeArea()`). `false`: only the frame
    /// grows after layout (backgrounds, system chrome).
    pub extends_content: bool,
    /// The content of a screen between its bars: the safe area of its descendants is its own
    /// frame, and what ignores it reaches under the bars, to the edges of the parent's frame
    /// (and to the screen edges where that frame touches the outer safe area).
    pub safe_region: bool,
    /// The node fills its cross axis ([`CrossFill`]).
    pub fill: Option<CrossFill>,
    /// Grid cell options (on the cell or a modifier wrapping it).
    pub cell: Option<GridCell>,
}

impl Node {
    /// A node without children.
    #[must_use]
    pub const fn new(kind: Kind) -> Self {
        Self {
            kind,
            children: Vec::new(),
            priority: 0.0,
            ignores_safe_area: Edges::NONE,
            extends_content: false,
            safe_region: false,
            fill: None,
            cell: None,
        }
    }
}

/// The size of one grid track (`GridItem.Size`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TrackSize {
    /// `.fixed(length)`.
    Fixed(f32),
    /// `.flexible(minimum:maximum:)`.
    Flexible {
        /// Minimum.
        min: f32,
        /// Maximum.
        max: f32,
    },
    /// `.adaptive(minimum:maximum:)`: as many tracks of at least `min` as fit.
    Adaptive {
        /// Minimum.
        min: f32,
        /// Maximum.
        max: f32,
    },
}

/// One `GridItem`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Track {
    /// Size.
    pub size: TrackSize,
    /// Spacing after this track (`nil`: [`DEFAULT_SPACING`]).
    pub spacing: Option<f32>,
}

/// A lazy grid: its tracks (columns of a vertical grid, rows of a horizontal one).
#[derive(Debug, Clone, PartialEq)]
pub struct GridSpec {
    /// Tracks across the grid.
    pub tracks: Vec<Track>,
    /// The grid grows downwards (`LazyVGrid`); `false`: rightwards (`LazyHGrid`).
    pub vertical: bool,
    /// Spacing between consecutive lines along the growth axis (`nil`: default).
    pub spacing: Option<f32>,
    /// Alignment of each cell in its slot.
    pub alignment: Alignment,
}

/// An arena of layout nodes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tree {
    /// Nodes by id.
    pub nodes: Vec<Node>,
    /// Grid descriptions referenced by [`Kind::Grid`].
    pub grids: Vec<GridSpec>,
}

impl Tree {
    /// An empty tree.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a node and returns its id.
    pub fn push(&mut self, node: Node) -> NodeId {
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    /// Appends `child` to the children of `parent`.
    pub fn add_child(&mut self, parent: NodeId, child: NodeId) {
        if let Some(p) = self.nodes.get_mut(parent) {
            p.children.push(child);
        }
    }

    /// The node `id`.
    #[must_use]
    pub fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id)
    }
}

/// A subview size known to a custom layout: subview index, proposal, size.
pub type Known = (usize, Proposal, Size);

/// A placement made by a custom layout's `placeSubviews`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CustomPlace {
    /// Subview index.
    pub index: usize,
    /// Position in the layout's bounds (origin at the layout's top-leading corner).
    pub at: Point,
    /// Unit point of the subview put at `at`.
    pub anchor: (f32, f32),
    /// Proposal the subview is placed with.
    pub proposal: Proposal,
}

/// The host's answer for a custom layout.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CustomAnswer {
    /// Its size (`sizeThatFits`); `None` when asked to place, or when the layout failed.
    pub size: Option<Size>,
    /// Subview sizes the layout asked for that were not in `known`: the engine computes them
    /// and asks again.
    pub needs: Vec<(usize, Proposal)>,
    /// Placements (`placeSubviews`).
    pub places: Vec<CustomPlace>,
}

/// Maximum rounds of questions a custom layout gets per call.
pub const MAX_CUSTOM_ROUNDS: usize = 8;

/// Sizes of the leaves, answered by the host.
pub trait Measure {
    /// The size of leaf `node` for `proposal`.
    fn measure(&mut self, node: NodeId, proposal: Proposal) -> Size;

    /// First and last baselines of leaf `node` laid out at `size`, from its top edge
    /// (`None`: the view has no text; its bottom edge is used).
    fn baselines(&mut self, node: NodeId, size: Size) -> Option<(f32, f32)> {
        let _ = (node, size);
        None
    }

    /// `true` if leaf `node` is a text (stacks put [`TEXT_TEXT_SPACING`] between two texts).
    fn is_text(&mut self, node: NodeId) -> bool {
        let _ = node;
        false
    }

    /// Runs the custom layout of node `node` ([`Kind::Custom`]) for `proposal`: its size
    /// (`place_in == None`) or its placements in bounds of size `place_in`, with the subview
    /// sizes `known`. `None`: no custom layout (the node is laid out like a `ZStack`).
    fn custom(
        &mut self,
        node: NodeId,
        proposal: Proposal,
        place_in: Option<Size>,
        known: &[Known],
    ) -> Option<CustomAnswer> {
        let _ = (node, proposal, place_in, known);
        None
    }
}

/// The screen a tree is laid out on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    /// Full screen size.
    pub size: Size,
    /// Safe area inside the screen.
    pub safe_area: Rect,
    /// Pixels per point (frames are rounded to `1 / scale`).
    pub scale: f32,
}

/// The result of [`layout_detailed`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Laid {
    /// Absolute frame of every node (nodes not reached keep an empty frame at the origin).
    pub frames: Vec<Rect>,
    /// For each [`Kind::FirstFit`] node placed: the child it shows.
    pub choices: Vec<(NodeId, NodeId)>,
}

/// Lays out `tree` from `root` on `screen`; returns the absolute frame of every node (nodes
/// not reached keep an empty frame at the origin).
pub fn layout(tree: &Tree, root: NodeId, screen: &Screen, measure: &mut dyn Measure) -> Vec<Rect> {
    layout_detailed(tree, root, screen, measure).frames
}

/// [`layout`], also reporting which child each `ViewThatFits` shows.
pub fn layout_detailed(
    tree: &Tree,
    root: NodeId,
    screen: &Screen,
    measure: &mut dyn Measure,
) -> Laid {
    let full = Rect::from_origin_size(Point::default(), screen.size);
    let mut engine = Engine::new(tree, measure, screen.scale);
    engine.safe = Some((screen.safe_area, full));
    let ignores = tree.get(root).map_or(Edges::NONE, |n| n.ignores_safe_area);
    let area = expand(screen.safe_area, full, ignores);
    let proposal = Proposal::size(area.size());
    let size = engine.size(root, proposal, 0).sanitized();
    let origin = Point::new(
        area.x + align_h(HAlign::Center, area.width, size.width),
        area.y + align_v(VAlign::Center, area.height, size.height),
    );
    engine.place(root, origin, proposal, 0);
    let engine_choices = std::mem::take(&mut engine.choices);
    let mut frames = engine.frames;
    let pixel = 1.0 / screen.scale.max(f32::MIN_POSITIVE);
    // The start of the last pixel before the edge `end`.
    let last = |end: f32| ((end * screen.scale).round() - 1.0) / screen.scale;
    for (id, f) in frames.iter_mut().enumerate() {
        let exact = sanitize_rect(*f);
        *f = exact.rounded(screen.scale);
        // A line half a pixel off the grid would be lost or twice as thick.
        if tree
            .get(id)
            .is_some_and(|n| matches!(n.kind, Kind::Divider))
        {
            let thin = |side: f32| (side - pixel).abs() < pixel / 8.0;
            if thin(exact.height) && !thin(f.height) {
                let y = last(exact.max_y());
                *f = Rect::new(f.x, y, f.width, pixel);
            } else if thin(exact.width) && !thin(f.width) {
                let x = last(exact.max_x());
                *f = Rect::new(x, f.y, pixel, f.height);
            }
        }
    }
    Laid {
        frames,
        choices: engine_choices,
    }
}

/// The `Divider` that `id` is, seen through modifiers.
fn divider_in(tree: &Tree, mut id: NodeId) -> Option<NodeId> {
    for _ in 0..MAX_DEPTH {
        let n = tree.nodes.get(id)?;
        match n.kind {
            Kind::Divider => return Some(id),
            Kind::Passthrough
            | Kind::Margin(_)
            | Kind::Padding(_)
            | Kind::Frame { .. }
            | Kind::FlexFrame(_)
                if n.children.len() == 1 => {}
            Kind::Background { .. } | Kind::Overlay { .. } | Kind::Offset { .. } => {}
            _ => return None,
        }
        id = *n.children.first()?;
    }
    None
}

/// The size `node` answers for `proposal` (for hosts that need a single measurement).
pub fn size_that_fits(
    tree: &Tree,
    node: NodeId,
    proposal: Proposal,
    scale: f32,
    measure: &mut dyn Measure,
) -> Size {
    Engine::new(tree, measure, scale)
        .size(node, proposal, 0)
        .sanitized()
}

fn sanitize_rect(r: Rect) -> Rect {
    let c = |v: f32| if v.is_finite() { v } else { 0.0 };
    Rect::new(c(r.x), c(r.y), finite(r.width), finite(r.height))
}

/// Lengths and trailing gaps of grid tracks for the space `across` (SwiftUI's resolution:
/// fixed tracks first, adaptive tracks expanded into as many tracks of their minimum as fit,
/// the remaining space shared by flexible tracks within their bounds).
fn resolve_tracks(tracks: &[Track], across: Option<f32>) -> Vec<(f32, f32)> {
    let gap = |t: &Track| t.spacing.unwrap_or(DEFAULT_SPACING).max(0.0);
    let pos = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
    let available = across.filter(|a| a.is_finite()).map(|a| a.max(0.0));
    // Space left for an adaptive track: everything minus the other tracks' minimums.
    let mins: f32 = tracks
        .iter()
        .map(|t| match t.size {
            TrackSize::Fixed(f) => pos(f) + gap(t),
            TrackSize::Flexible { min, .. } => pos(min) + gap(t),
            TrackSize::Adaptive { .. } => 0.0,
        })
        .sum();
    // (length, max, gap, fixed)
    let mut expanded: Vec<(f32, f32, f32, bool)> = Vec::new();
    for t in tracks.iter().take(64) {
        match t.size {
            TrackSize::Fixed(f) => expanded.push((pos(f), pos(f), gap(t), true)),
            TrackSize::Flexible { min, max } => {
                expanded.push((pos(min), max.max(min).max(0.0), gap(t), false));
            }
            TrackSize::Adaptive { min, max } => {
                let min = pos(min).max(1.0);
                let count = match available {
                    Some(a) => {
                        let room = (a - mins + gap(t)).max(0.0);
                        ((room / (min + gap(t))).floor() as usize).clamp(1, 64)
                    }
                    None => 1,
                };
                for _ in 0..count {
                    expanded.push((min, max.max(min), gap(t), false));
                }
            }
        }
    }
    if expanded.is_empty() {
        return vec![(available.unwrap_or(0.0), 0.0)];
    }
    if let Some(a) = available {
        let used: f32 = expanded.iter().map(|t| t.0).sum::<f32>()
            + expanded.iter().map(|t| t.2).sum::<f32>()
            - expanded.last().map_or(0.0, |t| t.2);
        let mut extra = (a - used).max(0.0);
        // Share the extra space among flexible tracks, smallest maximum first.
        let mut order: Vec<usize> = (0..expanded.len())
            .filter(|&i| expanded.get(i).is_some_and(|t| !t.3))
            .collect();
        order.sort_by(|&x, &y| {
            let mx = expanded.get(x).map_or(0.0, |t| t.1 - t.0);
            let my = expanded.get(y).map_or(0.0, |t| t.1 - t.0);
            mx.total_cmp(&my)
        });
        let mut left = order.len();
        for i in order {
            let share = if left > 0 { extra / left as f32 } else { 0.0 };
            if let Some(t) = expanded.get_mut(i) {
                let grow = share.min((t.1 - t.0).max(0.0));
                t.0 += grow;
                extra -= grow;
            }
            left = left.saturating_sub(1);
        }
    }
    let n = expanded.len();
    expanded
        .into_iter()
        .enumerate()
        .map(|(i, t)| (t.0, if i + 1 == n { 0.0 } else { t.2 }))
        .collect()
}

/// `area` grown to the edges of `full` on the `edges` given.
fn expand(area: Rect, full: Rect, edges: Edges) -> Rect {
    let x0 = if edges.contains(Edges::LEADING) {
        full.x
    } else {
        area.x
    };
    let y0 = if edges.contains(Edges::TOP) {
        full.y
    } else {
        area.y
    };
    let x1 = if edges.contains(Edges::TRAILING) {
        full.max_x()
    } else {
        area.max_x()
    };
    let y1 = if edges.contains(Edges::BOTTOM) {
        full.max_y()
    } else {
        area.max_y()
    };
    Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

/// A frame that touches the safe area on an ignored edge is extended to the screen edge.
fn extend_to_screen(f: Rect, safe: Rect, full: Rect, edges: Edges) -> Rect {
    const EPS: f32 = 0.5;
    let mut grow = Edges::NONE;
    if f.y <= safe.y + EPS {
        grow = grow.union(Edges::TOP);
    }
    if f.x <= safe.x + EPS {
        grow = grow.union(Edges::LEADING);
    }
    if f.max_y() >= safe.max_y() - EPS {
        grow = grow.union(Edges::BOTTOM);
    }
    if f.max_x() >= safe.max_x() - EPS {
        grow = grow.union(Edges::TRAILING);
    }
    let edges = Edges(edges.0 & grow.0);
    let x0 = if edges.contains(Edges::LEADING) {
        full.x.min(f.x)
    } else {
        f.x
    };
    let y0 = if edges.contains(Edges::TOP) {
        full.y.min(f.y)
    } else {
        f.y
    };
    let x1 = if edges.contains(Edges::TRAILING) {
        full.max_x().max(f.max_x())
    } else {
        f.max_x()
    };
    let y1 = if edges.contains(Edges::BOTTOM) {
        full.max_y().max(f.max_y())
    } else {
        f.max_y()
    };
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// A child placement: id, origin relative to the parent, proposal it was sized with.
type Placement = (NodeId, Point, Proposal);
/// A container's size with its children's placements.
type Arranged = (Size, Vec<Placement>);

struct Engine<'a> {
    tree: &'a Tree,
    m: &'a mut dyn Measure,
    scale: f32,
    cache: HashMap<(NodeId, (u32, u32)), Size>,
    /// The axis of the stack each node is a direct child of.
    stack_axis: Vec<Option<Axis>>,
    frames: Vec<Rect>,
    /// Safe area and full screen, when placing (views that extend their content need them).
    safe: Option<(Rect, Rect)>,
    /// The bounds the next placed node's safe region can be left to ([`Node::safe_region`]).
    region: Option<Rect>,
    /// Size and cell placements of each `GridRow`, set when its grid is arranged.
    rows: HashMap<NodeId, (Size, Vec<Placement>)>,
    /// The child each placed `ViewThatFits` shows.
    choices: Vec<(NodeId, NodeId)>,
    /// Arrangements of custom layouts by node and proposal (their host code runs once).
    customs: HashMap<(NodeId, (u32, u32)), Arranged>,
}

impl<'a> Engine<'a> {
    fn new(tree: &'a Tree, m: &'a mut dyn Measure, scale: f32) -> Self {
        let mut stack_axis = vec![None; tree.nodes.len()];
        for node in &tree.nodes {
            if let Kind::Stack { axis, .. } = node.kind {
                for &c in &node.children {
                    // Through transparent wrappers (a user view whose body is a `Spacer`).
                    let mut cur = Some(c);
                    let mut steps = 0;
                    // `Divider().frame(height: 20)`: still across the stack.
                    if let Some(line) = divider_in(tree, c)
                        && let Some(slot) = stack_axis.get_mut(line)
                    {
                        *slot = Some(axis);
                    }
                    while let Some(id) = cur
                        && steps < MAX_DEPTH
                    {
                        steps += 1;
                        let Some(slot) = stack_axis.get_mut(id) else {
                            break;
                        };
                        *slot = Some(axis);
                        cur = match tree.nodes.get(id) {
                            Some(Node {
                                kind: Kind::Passthrough,
                                children,
                                ..
                            }) if children.len() == 1 => children.first().copied(),
                            _ => None,
                        };
                    }
                }
            }
        }
        Self {
            tree,
            m,
            scale: if scale > 0.0 { scale } else { 1.0 },
            cache: HashMap::new(),
            stack_axis,
            frames: vec![Rect::default(); tree.nodes.len()],
            safe: None,
            region: None,
            rows: HashMap::new(),
            choices: Vec::new(),
            customs: HashMap::new(),
        }
    }

    fn node(&self, id: NodeId) -> Option<&'a Node> {
        self.tree.nodes.get(id)
    }

    /// `layoutPriority` of `id`: like other layout values it passes through modifiers
    /// (`.layoutPriority(1).background(…)`), so the first non-zero value down the chain of
    /// single-content wrappers counts.
    fn priority(&self, id: NodeId) -> f32 {
        let mut cur = id;
        for _ in 0..MAX_DEPTH {
            let Some(n) = self.node(cur) else { return 0.0 };
            if n.priority != 0.0 {
                return n.priority;
            }
            let wrapper = matches!(
                n.kind,
                Kind::Passthrough
                    | Kind::Padding(_)
                    | Kind::Margin(_)
                    | Kind::Frame { .. }
                    | Kind::FlexFrame(_)
                    | Kind::FixedSize { .. }
                    | Kind::Background { .. }
                    | Kind::Overlay { .. }
                    | Kind::Offset { .. }
                    | Kind::AspectRatio { .. }
            );
            match n.children.first() {
                Some(&c)
                    if wrapper
                        && (n.children.len() == 1 || !matches!(n.kind, Kind::Passthrough)) =>
                {
                    cur = c
                }
                _ => return 0.0,
            }
        }
        0.0
    }

    /// `true` if `id` is a `Spacer`, possibly inside transparent wrappers.
    /// `true` if `id` is a horizontal-only scroll view, seen through modifiers that do not fix
    /// its height (padding, backgrounds, overlays, offsets).
    fn is_horizontal_scroll(&self, id: NodeId) -> bool {
        let mut cur = id;
        for _ in 0..MAX_DEPTH {
            let Some(n) = self.node(cur) else {
                return false;
            };
            match n.kind {
                Kind::Scroll {
                    horizontal: true,
                    vertical: false,
                    ..
                } => return true,
                Kind::Passthrough
                | Kind::Padding(_)
                | Kind::Margin(_)
                | Kind::Background { .. }
                | Kind::Overlay { .. }
                | Kind::Offset { .. } => match n.children.first() {
                    Some(&c) => cur = c,
                    None => return false,
                },
                _ => return false,
            }
        }
        false
    }

    fn is_spacer(&self, id: NodeId) -> bool {
        let mut cur = id;
        for _ in 0..MAX_DEPTH {
            match self.node(cur) {
                Some(Node {
                    kind: Kind::Spacer { .. },
                    ..
                }) => return true,
                Some(Node {
                    kind: Kind::Passthrough,
                    children,
                    ..
                }) if children.len() == 1 => match children.first() {
                    Some(&c) => cur = c,
                    None => return false,
                },
                _ => return false,
            }
        }
        false
    }

    /// Top and bottom of the texts inside `id` laid out for `p`, from its top edge (`None`: no
    /// text).
    fn text_span(&mut self, id: NodeId, p: Proposal, depth: usize) -> Option<(f32, f32)> {
        if depth > MAX_DEPTH {
            return None;
        }
        let node = self.node(id)?;
        match node.kind {
            Kind::Leaf => {
                if self.m.is_text(id) {
                    let s = self.size(id, p, depth);
                    Some((0.0, finite(s.height)))
                } else {
                    None
                }
            }
            Kind::Flexible | Kind::Square | Kind::Spacer { .. } | Kind::Divider => None,
            Kind::Margin(insets) if insets.vertical() > 0.0 => {
                let s = self.size(id, p, depth);
                Some((0.0, finite(s.height)))
            }
            _ => {
                let (_, places) = self.arrange(id, p, depth);
                let mut span: Option<(f32, f32)> = None;
                for (c, origin, cp) in places {
                    if let Some((t, b)) = self.text_span(c, cp, depth + 1) {
                        let (t, b) = (origin.y + t, origin.y + b);
                        span = Some(span.map_or((t, b), |(st, sb)| (st.min(t), sb.max(b))));
                    }
                }
                span
            }
        }
    }

    /// How far from the leading edge of `id`, laid out for `p`, the node `target` inside it is.
    fn leading_of(&mut self, id: NodeId, target: NodeId, p: Proposal, depth: usize) -> Option<f32> {
        if id == target {
            return Some(0.0);
        }
        if depth > MAX_DEPTH || self.node(id)?.children.is_empty() {
            return None;
        }
        let (_, places) = self.arrange(id, p, depth);
        places.into_iter().find_map(|(c, origin, cp)| {
            let x = self.leading_of(c, target, cp, depth + 1)?;
            Some(origin.x + x)
        })
    }

    /// `true` if the top (`bottom == false`) or bottom edge of `id` is a text: through
    /// modifiers that keep their content's spacing and through the first / last child of a
    /// vertical stack.
    fn edge_is_text(&mut self, id: NodeId, bottom: bool) -> bool {
        let mut cur = id;
        for _ in 0..MAX_DEPTH {
            let Some(n) = self.node(cur) else {
                return false;
            };
            let next = match n.kind {
                Kind::Leaf => return self.m.is_text(cur),
                Kind::Passthrough if n.children.len() == 1 => n.children.first(),
                Kind::Background { .. }
                | Kind::Overlay { .. }
                | Kind::Offset { .. }
                | Kind::FixedSize { .. } => n.children.first(),
                Kind::Stack {
                    axis: Axis::Vertical,
                    ..
                } if bottom => n.children.last(),
                Kind::Stack {
                    axis: Axis::Vertical,
                    ..
                } => n.children.first(),
                _ => None,
            };
            match next {
                Some(&c) => cur = c,
                None => return false,
            }
        }
        false
    }

    /// The size `id` answers for `p` (cached; may be infinite when probing flexibility).
    fn size(&mut self, id: NodeId, p: Proposal, depth: usize) -> Size {
        if depth > MAX_DEPTH {
            return Size::ZERO;
        }
        let key = (id, p.key());
        if let Some(s) = self.cache.get(&key) {
            return *s;
        }
        let s = self.compute(id, p, depth);
        let clean = |v: f32| if v.is_nan() || v < 0.0 { 0.0 } else { v };
        let s = Size::new(clean(s.width), clean(s.height));
        self.cache.insert(key, s);
        s
    }

    fn compute(&mut self, id: NodeId, p: Proposal, depth: usize) -> Size {
        let Some(node) = self.node(id) else {
            return Size::ZERO;
        };
        match node.kind {
            Kind::Leaf => {
                let p = Proposal::new(
                    p.width.filter(|w| w.is_finite()),
                    p.height.filter(|h| h.is_finite()),
                );
                self.m.measure(id, p)
            }
            Kind::Flexible => p.or(Size::new(DEFAULT_FLEXIBLE_SIZE, DEFAULT_FLEXIBLE_SIZE)),
            Kind::Square => {
                let s = p.or(Size::new(DEFAULT_FLEXIBLE_SIZE, DEFAULT_FLEXIBLE_SIZE));
                let side = s.width.min(s.height);
                Size::new(side, side)
            }
            Kind::Spacer { min_length } => {
                let min = min_length.unwrap_or(DEFAULT_SPACING).max(0.0);
                match self.stack_axis.get(id).copied().flatten() {
                    Some(axis) => {
                        let main = p.main(axis).map_or(min, |v| v.max(min));
                        Size::from_axis(axis, main, 0.0)
                    }
                    None => Size::new(
                        p.width.map_or(min, |v| v.max(min)),
                        p.height.map_or(min, |v| v.max(min)),
                    ),
                }
            }
            Kind::Divider => {
                let thickness = 1.0 / self.scale;
                match self.stack_axis.get(id).copied().flatten() {
                    Some(Axis::Horizontal) => Size::new(thickness, p.height.unwrap_or(0.0)),
                    _ => Size::new(p.width.unwrap_or(0.0), thickness),
                }
            }
            _ => self.arrange(id, p, depth).0,
        }
    }

    /// Size and child placements of a container for proposal `p` (with its cross-axis fill).
    fn arrange(&mut self, id: NodeId, p: Proposal, depth: usize) -> (Size, Vec<Placement>) {
        let (size, mut places) = self.arrange_kind(id, p, depth);
        let Some(node) = self.node(id) else {
            return (size, places);
        };
        let Some(f) = node.fill else {
            return (size, places);
        };
        // A lazy stack is a whole number of points long on its axis, its content at the start
        // (iOS 18 Simulator, L31: a `LazyVStack` holding a 20.33 pt text is 21 pt high, a
        // `LazyHStack` holding a 32.67 pt text is 33 pt wide).
        let size = match node.kind {
            Kind::Stack { axis, .. } => {
                let whole = |v: f32| {
                    if v.is_finite() {
                        (v - 0.01).ceil().max(v)
                    } else {
                        v
                    }
                };
                match axis {
                    Axis::Vertical => Size::new(size.width, whole(size.height)),
                    Axis::Horizontal => Size::new(whole(size.width), size.height),
                }
            }
            _ => size,
        };
        let grow = |on: bool, v: f32, pv: Option<f32>| match pv {
            Some(pv) if on && pv.is_finite() && v.is_finite() => v.max(pv),
            _ => v,
        };
        let filled = Size::new(
            grow(f.horizontal, size.width, p.width),
            grow(f.vertical, size.height, p.height),
        );
        let v = match f.alignment.v {
            VAlign::FirstBaseline | VAlign::LastBaseline => VAlign::Center,
            v => v,
        };
        let dx = align_h(f.alignment.h, filled.width, size.width);
        let dy = align_v(v, filled.height, size.height);
        for (_, origin, _) in &mut places {
            origin.x += dx;
            origin.y += dy;
        }
        (filled, places)
    }

    /// Size and child placements of a container for proposal `p`, by kind.
    fn arrange_kind(&mut self, id: NodeId, p: Proposal, depth: usize) -> (Size, Vec<Placement>) {
        let Some(node) = self.node(id) else {
            return (Size::ZERO, Vec::new());
        };
        let d = depth + 1;
        let children = &node.children;
        match node.kind {
            Kind::Leaf | Kind::Flexible | Kind::Square | Kind::Spacer { .. } | Kind::Divider => {
                (self.size(id, p, depth), Vec::new())
            }
            Kind::Stack {
                axis,
                alignment,
                spacing,
            } => self.stack(children, axis, alignment, spacing, p, d),
            Kind::ZStack { alignment } => {
                let mut sizes: Vec<Size> = children.iter().map(|&c| self.size(c, p, d)).collect();
                let w = sizes.iter().fold(0.0f32, |a, s| a.max(s.width));
                let h = sizes.iter().fold(0.0f32, |a, s| a.max(s.height));
                let size = Size::new(w, h);
                // Offered no length, it offers its own to its children, like a stack does
                // across its axis (iOS 18.6 Simulator, L49).
                let or = |offered: Option<f32>, own: f32| {
                    offered.or(Some(own).filter(|l| l.is_finite()))
                };
                let p = Proposal::new(or(p.width, w), or(p.height, h));
                for (s, &c) in sizes.iter_mut().zip(children) {
                    *s = self.size(c, p, d);
                }
                let places = self.aligned(children, &sizes, size, alignment, p, d);
                (size, places)
            }
            Kind::RowSeparator {
                text,
                leading,
                trailing,
            } => {
                let Some(&row) = children.first() else {
                    return (Size::ZERO, Vec::new());
                };
                let size = self.size(row, p, d);
                let mut places = vec![(row, Point::new(0.0, 0.0), p)];
                if let Some(&line) = children.get(1) {
                    let from = text
                        .and_then(|t| self.leading_of(row, t, p, d))
                        .unwrap_or(leading);
                    let width = finite(size.width - from - trailing);
                    let lp = Proposal::new(Some(width), None);
                    let h = self.size(line, lp, d).height;
                    places.push((line, Point::new(from, size.height - h), lp));
                }
                (size, places)
            }
            Kind::RowPadding { insets, text } => {
                let shrink = |v: Option<f32>, by: f32| v.map(|v| (v - by).max(0.0));
                let cp = Proposal::new(
                    shrink(p.width, insets.horizontal()),
                    shrink(p.height, insets.vertical()),
                );
                let Some(&child) = children.first() else {
                    return (
                        Size::new(insets.horizontal(), insets.vertical()),
                        Vec::new(),
                    );
                };
                let cs = self.size(child, cp, d);
                let (top, bottom) = match self.text_span(child, cp, d) {
                    Some((t, b)) if cs.height.is_finite() => (
                        insets.top.max(text - t),
                        insets.bottom.max(text - (cs.height - b)),
                    ),
                    _ => (insets.top, insets.bottom),
                };
                let size = Size::new(cs.width + insets.horizontal(), cs.height + top + bottom);
                (size, vec![(child, Point::new(insets.leading, top), cp)])
            }
            Kind::Padding(insets) | Kind::Margin(insets) => {
                let shrink = |v: Option<f32>, by: f32| v.map(|v| (v - by).max(0.0));
                let cp = Proposal::new(
                    shrink(p.width, insets.horizontal()),
                    shrink(p.height, insets.vertical()),
                );
                let Some(&child) = children.first() else {
                    return (
                        Size::new(insets.horizontal(), insets.vertical()),
                        Vec::new(),
                    );
                };
                let cs = self.size(child, cp, d);
                let size = Size::new(
                    cs.width + insets.horizontal(),
                    cs.height + insets.vertical(),
                );
                (
                    size,
                    vec![(child, Point::new(insets.leading, insets.top), cp)],
                )
            }
            Kind::Frame {
                width,
                height,
                alignment,
            } => {
                let cp = Proposal::new(
                    width.map(|w| w.max(0.0)).or(p.width),
                    height.map(|h| h.max(0.0)).or(p.height),
                );
                let Some(&child) = children.first() else {
                    let size = Size::new(width.unwrap_or(0.0), height.unwrap_or(0.0));
                    return (size, Vec::new());
                };
                let cs = self.size(child, cp, d);
                let size = Size::new(
                    width.map_or(cs.width, |w| w.max(0.0)),
                    height.map_or(cs.height, |h| h.max(0.0)),
                );
                let places = self.aligned(&[child], &[cs], size, alignment, cp, d);
                (size, places)
            }
            Kind::FlexFrame(f) => self.flex_frame(children, &f, p, d),
            Kind::FixedSize {
                horizontal,
                vertical,
            } => {
                let cp = Proposal::new(
                    if horizontal { None } else { p.width },
                    if vertical { None } else { p.height },
                );
                self.single(children, cp, d)
            }
            Kind::Background { alignment } | Kind::Overlay { alignment } => {
                let Some((&base, decorations)) = children.split_first() else {
                    return (Size::ZERO, Vec::new());
                };
                let bs = self.size(base, p, d);
                let dp = Proposal::size(bs);
                let mut places = vec![(base, Point::default(), p)];
                let sizes: Vec<Size> = decorations.iter().map(|&c| self.size(c, dp, d)).collect();
                places.extend(self.aligned(decorations, &sizes, bs, alignment, dp, d));
                (bs, places)
            }
            Kind::Offset { x, y } => {
                let (size, mut places) = self.single(children, p, d);
                for (_, origin, _) in &mut places {
                    origin.x += if x.is_finite() { x } else { 0.0 };
                    origin.y += if y.is_finite() { y } else { 0.0 };
                }
                (size, places)
            }
            Kind::Passthrough | Kind::BarTop { .. } => self.single(children, p, d),
            Kind::Position { x, y } => {
                let Some(&child) = children.first() else {
                    return (p.or(Size::ZERO), Vec::new());
                };
                let cs = self.size(child, p, d);
                let size = Size::new(
                    p.width
                        .filter(|w| w.is_finite())
                        .unwrap_or(finite(cs.width)),
                    p.height
                        .filter(|h| h.is_finite())
                        .unwrap_or(finite(cs.height)),
                );
                let fx = |v: f32| if v.is_finite() { v } else { 0.0 };
                let origin = Point::new(
                    fx(x) - finite(cs.width) / 2.0,
                    fx(y) - finite(cs.height) / 2.0,
                );
                (size, vec![(child, origin, p)])
            }
            Kind::AspectRatio { ratio, fill } => {
                let Some(&child) = children.first() else {
                    return (Size::ZERO, Vec::new());
                };
                let ideal = self.size(child, Proposal::UNSPECIFIED, d);
                let r = ratio
                    .filter(|r| r.is_finite() && *r > 0.0)
                    .or_else(|| (ideal.height > 0.0).then(|| ideal.width / ideal.height))
                    .filter(|r| r.is_finite() && *r > 0.0)
                    .unwrap_or(1.0);
                let target = aspect_target(p, r, fill, ideal);
                let cp = Proposal::size(target);
                let cs = self.size(child, cp, d);
                (cs, vec![(child, Point::default(), cp)])
            }
            Kind::Scroll {
                horizontal,
                vertical,
                offset,
                anchor,
            } => {
                let cp = Proposal::new(
                    if horizontal { None } else { p.width },
                    if vertical { None } else { p.height },
                );
                let sizes: Vec<Size> = children.iter().map(|&c| self.size(c, cp, d)).collect();
                let content = Size::new(
                    sizes.iter().fold(0.0f32, |a, s| a.max(s.width)),
                    sizes.iter().fold(0.0f32, |a, s| a.max(s.height)),
                );
                // A scroll view takes the proposal, except that a horizontal-only one is as
                // tall as its content for the proposed height (a carousel in a VStack; a lazy
                // grid inside fills the height it is offered). It does not shrink below its
                // content, so its flexibility is its content's (iOS 18 Simulator, Stage 12).
                let height = match p.height.filter(|h| h.is_finite()) {
                    Some(_) if horizontal && !vertical => content.height,
                    Some(h) => h,
                    None => content.height,
                };
                // The same across a vertical-only one: it is as wide as its content for the
                // proposed width, margins included (iOS 18 Simulator, L45 and L46).
                let width = match p.width.filter(|w| w.is_finite()) {
                    Some(_) if vertical && !horizontal => content.width,
                    Some(w) => w,
                    None => content.width,
                };
                let size = Size::new(width, height);
                let clamp = |o: f32, content: f32, view: f32| {
                    if o.is_finite() {
                        o.clamp(0.0, (content - view).max(0.0))
                    } else {
                        0.0
                    }
                };
                let dx = if horizontal {
                    clamp(offset.0, content.width, size.width)
                } else {
                    0.0
                };
                let dy = if vertical {
                    clamp(offset.1, content.height, size.height)
                } else {
                    0.0
                };
                let room = |view: f32, content: f32, a: f32| (view - content).max(0.0) * a;
                let places = children
                    .iter()
                    .zip(&sizes)
                    .map(|(&c, s)| {
                        let x = if horizontal {
                            room(size.width, s.width, anchor.0) - dx
                        } else {
                            align_h(HAlign::Center, size.width, s.width)
                        };
                        let y = if vertical {
                            room(size.height, s.height, anchor.1) - dy
                        } else {
                            align_v(VAlign::Center, size.height, s.height)
                        };
                        (c, Point::new(x, y), cp)
                    })
                    .collect();
                (size, places)
            }
            Kind::Grid { spec } => match self.tree.grids.get(spec) {
                Some(g) => self.grid(children, g, p, d),
                None => (Size::ZERO, Vec::new()),
            },
            Kind::Geometry => {
                let size = p.or(Size::new(DEFAULT_FLEXIBLE_SIZE, DEFAULT_FLEXIBLE_SIZE));
                let cp = Proposal::size(size);
                let places = children
                    .iter()
                    .map(|&c| (c, Point::default(), cp))
                    .collect();
                (size, places)
            }
            Kind::EagerGrid {
                alignment,
                horizontal_spacing,
                vertical_spacing,
            } => self.eager_grid(
                children,
                alignment,
                horizontal_spacing,
                vertical_spacing,
                p,
                d,
            ),
            Kind::FirstFit {
                horizontal,
                vertical,
            } => {
                let Some(&last) = children.last() else {
                    return (Size::ZERO, Vec::new());
                };
                let ideal = Proposal::new(
                    if horizontal { None } else { p.width },
                    if vertical { None } else { p.height },
                );
                let fits = |limit: Option<f32>, v: f32| match limit {
                    Some(l) if l.is_finite() => v <= l + 0.01,
                    _ => true,
                };
                let mut chosen = last;
                for &c in children {
                    let s = self.size(c, ideal, d);
                    if (!horizontal || fits(p.width, s.width))
                        && (!vertical || fits(p.height, s.height))
                    {
                        chosen = c;
                        break;
                    }
                }
                let cs = self.size(chosen, p, d);
                (cs, vec![(chosen, Point::default(), p)])
            }
            Kind::Custom => {
                if let Some(r) = self.customs.get(&(id, p.key())) {
                    return r.clone();
                }
                let r = self.custom(id, children, p, d);
                self.customs.insert((id, p.key()), r.clone());
                r
            }
            Kind::GridRow { alignment } => match self.rows.get(&id) {
                Some(r) => r.clone(),
                None => self.stack(
                    children,
                    Axis::Horizontal,
                    Alignment::new(HAlign::Center, alignment.unwrap_or(VAlign::Center)),
                    None,
                    p,
                    d,
                ),
            },
        }
    }

    /// One call of a custom layout, asking again while it needs subview sizes it lacks.
    fn custom_call(
        &mut self,
        id: NodeId,
        children: &[NodeId],
        p: Proposal,
        place_in: Option<Size>,
        known: &mut Vec<Known>,
        d: usize,
    ) -> Option<CustomAnswer> {
        let mut answer = None;
        for _ in 0..MAX_CUSTOM_ROUNDS {
            let a = self.m.custom(id, p, place_in, known)?;
            if a.needs.is_empty() {
                return Some(a);
            }
            for &(i, q) in a.needs.iter().take(64) {
                let size = match children.get(i) {
                    Some(&c) => self.size(c, q, d),
                    None => Size::ZERO,
                };
                known.push((i, q, size));
            }
            answer = Some(a);
        }
        answer
    }

    /// A custom `Layout`: its size from `sizeThatFits`, its children where `placeSubviews`
    /// puts them (subviews it does not place are centred, like SwiftUI).
    fn custom(
        &mut self,
        id: NodeId,
        children: &[NodeId],
        p: Proposal,
        d: usize,
    ) -> (Size, Vec<Placement>) {
        let mut known = Vec::new();
        let size = self
            .custom_call(id, children, p, None, &mut known, d)
            .and_then(|a| a.size);
        let Some(size) = size else {
            return self.arrange_zstack(children, Alignment::CENTER, p, d);
        };
        let size = Size::new(finite(size.width), finite(size.height));
        let places = self
            .custom_call(id, children, p, Some(size), &mut known, d)
            .map(|a| a.places)
            .unwrap_or_default();
        let mut out: Vec<Placement> = Vec::with_capacity(children.len());
        let mut placed = vec![false; children.len()];
        for cp in places {
            let (Some(&c), Some(flag)) = (children.get(cp.index), placed.get_mut(cp.index)) else {
                continue;
            };
            if *flag {
                continue;
            }
            *flag = true;
            let cs = self.size(c, cp.proposal, d);
            let (ax, ay) = cp.anchor;
            let ax = if ax.is_finite() { ax } else { 0.0 };
            let ay = if ay.is_finite() { ay } else { 0.0 };
            let x = cp.at.x - ax * finite(cs.width);
            let y = cp.at.y - ay * finite(cs.height);
            let x = if x.is_finite() { x } else { 0.0 };
            let y = if y.is_finite() { y } else { 0.0 };
            out.push((c, Point::new(x, y), cp.proposal));
        }
        for (i, &c) in children.iter().enumerate() {
            if placed.get(i).copied().unwrap_or(true) {
                continue;
            }
            let cp = Proposal::UNSPECIFIED;
            let cs = self.size(c, cp, d);
            let x = align_h(HAlign::Center, size.width, finite(cs.width));
            let y = align_v(VAlign::Center, size.height, finite(cs.height));
            out.push((c, Point::new(x, y), cp));
        }
        (size, out)
    }

    fn arrange_zstack(
        &mut self,
        children: &[NodeId],
        alignment: Alignment,
        p: Proposal,
        d: usize,
    ) -> (Size, Vec<Placement>) {
        let sizes: Vec<Size> = children.iter().map(|&c| self.size(c, p, d)).collect();
        let w = sizes.iter().fold(0.0f32, |a, s| a.max(s.width));
        let h = sizes.iter().fold(0.0f32, |a, s| a.max(s.height));
        let size = Size::new(w, h);
        let places = self.aligned(children, &sizes, size, alignment, p, d);
        (size, places)
    }

    /// The grid options of `id`: on the node or down its chain of single-content wrappers.
    fn cell(&self, id: NodeId) -> GridCell {
        let mut cur = id;
        for _ in 0..MAX_DEPTH {
            let Some(n) = self.node(cur) else { break };
            if let Some(c) = n.cell {
                return c;
            }
            let wrapper = matches!(
                n.kind,
                Kind::Passthrough
                    | Kind::Padding(_)
                    | Kind::Margin(_)
                    | Kind::Frame { .. }
                    | Kind::FlexFrame(_)
                    | Kind::FixedSize { .. }
                    | Kind::Background { .. }
                    | Kind::Overlay { .. }
                    | Kind::Offset { .. }
                    | Kind::AspectRatio { .. }
            );
            match n.children.first() {
                Some(&c) if wrapper => cur = c,
                _ => break,
            }
        }
        GridCell::default()
    }

    /// Lengths of tracks (columns or rows) that share `avail` like a stack: each track is
    /// sized by its cells (`size_of(cell, proposal) -> length`); the least flexible tracks
    /// are served first. `None`: every track takes its cells' ideal length.
    fn share_tracks(
        &mut self,
        tracks: &[Vec<(NodeId, f32)>],
        avail: Option<f32>,
        along_width: bool,
        d: usize,
    ) -> Vec<f32> {
        // `(cell, other-axis proposal)`: the cell is proposed `len` along the axis measured.
        let measure = |e: &mut Self, cells: &[(NodeId, f32)], len: Option<f32>| -> f32 {
            cells
                .iter()
                .map(|&(c, other)| {
                    let other = Some(other).filter(|o| o.is_finite());
                    let prop = if along_width {
                        Proposal::new(len, other)
                    } else {
                        Proposal::new(other, len)
                    };
                    let s = e.size(c, prop, d);
                    finite(if along_width { s.width } else { s.height })
                })
                .fold(0.0f32, f32::max)
        };
        let n = tracks.len();
        let mut out = vec![0.0f32; n];
        match avail {
            Some(a) if a.is_finite() => {
                let mut order: Vec<(usize, f32)> = tracks
                    .iter()
                    .enumerate()
                    .map(|(i, cells)| {
                        let lo = measure(self, cells, Some(0.0));
                        let hi = cells
                            .iter()
                            .map(|&(c, other)| {
                                let other = Some(other).filter(|o| o.is_finite());
                                let prop = if along_width {
                                    Proposal::new(Some(f32::INFINITY), other)
                                } else {
                                    Proposal::new(other, Some(f32::INFINITY))
                                };
                                let s = self.size(c, prop, d);
                                if along_width { s.width } else { s.height }
                            })
                            .fold(0.0f32, f32::max);
                        (i, hi - lo)
                    })
                    .collect();
                order.sort_by(|x, y| x.1.total_cmp(&y.1).then(x.0.cmp(&y.0)));
                let mut remaining = a.max(0.0);
                let mut count = n;
                for (i, _) in order {
                    let share = remaining / count.max(1) as f32;
                    let len = match tracks.get(i) {
                        Some(cells) if !cells.is_empty() => measure(self, cells, Some(share)),
                        _ => 0.0,
                    };
                    if let Some(o) = out.get_mut(i) {
                        *o = len;
                    }
                    remaining = (remaining - len).max(0.0);
                    count = count.saturating_sub(1);
                }
            }
            other => {
                for (i, cells) in tracks.iter().enumerate() {
                    if let Some(o) = out.get_mut(i) {
                        *o = measure(self, cells, other);
                    }
                }
            }
        }
        out
    }

    /// `Grid`: column widths from the cells of each column, row heights from the cells of each
    /// row, then every cell aligned in its slot. Each `GridRow`'s placements are kept for its
    /// own arrangement.
    fn eager_grid(
        &mut self,
        children: &[NodeId],
        alignment: Alignment,
        horizontal_spacing: Option<f32>,
        vertical_spacing: Option<f32>,
        p: Proposal,
        d: usize,
    ) -> (Size, Vec<Placement>) {
        const MAX_COLUMNS: usize = 64;
        let hs = horizontal_spacing
            .filter(|v| v.is_finite())
            .unwrap_or(DEFAULT_SPACING)
            .max(0.0);
        let vs = vertical_spacing
            .filter(|v| v.is_finite())
            .unwrap_or(DEFAULT_SPACING)
            .max(0.0);
        // Rows: (row node or None for a spanning view, cells with (first column, span)).
        struct Row {
            node: Option<NodeId>,
            align: Option<VAlign>,
            cells: Vec<(NodeId, usize, usize, GridCell)>,
        }
        let mut rows: Vec<Row> = Vec::with_capacity(children.len());
        let mut columns = 0usize;
        for &c in children {
            match self.node(c) {
                Some(Node {
                    kind: Kind::GridRow { alignment },
                    children: cells,
                    ..
                }) => {
                    let mut col = 0usize;
                    let mut out = Vec::with_capacity(cells.len());
                    for &cell in cells {
                        let opts = self.cell(cell);
                        let span = usize::from(opts.columns.max(1)).min(MAX_COLUMNS);
                        if col >= MAX_COLUMNS {
                            break;
                        }
                        out.push((cell, col, span.min(MAX_COLUMNS - col), opts));
                        col += span;
                    }
                    columns = columns.max(col.min(MAX_COLUMNS));
                    rows.push(Row {
                        node: Some(c),
                        align: *alignment,
                        cells: out,
                    });
                }
                Some(_) => rows.push(Row {
                    node: None,
                    align: None,
                    cells: vec![(c, 0, 0, self.cell(c))],
                }),
                None => {}
            }
        }
        let columns = columns.max(1);
        for r in &mut rows {
            if r.node.is_none()
                && let Some(cell) = r.cells.first_mut()
            {
                cell.2 = columns;
            }
        }
        // Column alignment: the first cell of a column that sets one.
        let mut col_align: Vec<Option<HAlign>> = vec![None; columns];
        for r in &rows {
            for &(_, col, span, opts) in &r.cells {
                if span == 1
                    && let (Some(a), Some(slot)) = (opts.column_alignment, col_align.get_mut(col))
                    && slot.is_none()
                {
                    *slot = Some(a);
                }
            }
        }
        // Column widths from the single-column cells that size their column.
        let width_cells: Vec<Vec<(NodeId, f32)>> = (0..columns)
            .map(|j| {
                rows.iter()
                    .flat_map(|r| r.cells.iter())
                    .filter(|&&(_, col, span, opts)| {
                        col == j && span == 1 && !opts.unsized_horizontal
                    })
                    .map(|&(c, ..)| (c, f32::NAN))
                    .collect()
            })
            .collect();
        let avail_w = p.width.map(|w| {
            if w.is_finite() {
                (w - hs * (columns - 1) as f32).max(0.0)
            } else {
                w
            }
        });
        let col_w = self.share_tracks(&width_cells, avail_w, true, d);
        let col_x: Vec<f32> = col_w
            .iter()
            .scan(0.0f32, |x, w| {
                let at = *x;
                *x += w + hs;
                Some(at)
            })
            .collect();
        // Views outside a `GridRow` span every column and widen the grid unless their width
        // is unsized (`gridCellUnsizedAxes(.horizontal)`, the usual divider).
        let spanning_w = rows
            .iter()
            .filter(|r| r.node.is_none())
            .flat_map(|r| r.cells.iter())
            .filter(|&&(.., opts)| !opts.unsized_horizontal)
            .map(|&(c, ..)| finite(self.size(c, Proposal::new(p.width, None), d).width))
            .fold(0.0f32, f32::max);
        let columns_w = col_w.iter().sum::<f32>() + hs * (columns - 1) as f32;
        let total_w = columns_w.max(spanning_w);
        let slot_w = |col: usize, span: usize| -> f32 {
            if col == 0 && span >= columns {
                return total_w;
            }
            let end = (col + span).min(columns);
            let w: f32 = col_w.get(col..end).map_or(0.0, |s| s.iter().sum());
            w + hs * (end.saturating_sub(col).saturating_sub(1)) as f32
        };
        // Row heights from the cells that size their row, proposed their slot width.
        let height_cells: Vec<Vec<(NodeId, f32)>> = rows
            .iter()
            .map(|r| {
                r.cells
                    .iter()
                    .filter(|&&(.., opts)| !opts.unsized_vertical)
                    .map(|&(c, col, span, _)| (c, slot_w(col, span)))
                    .collect()
            })
            .collect();
        let n_rows = rows.len();
        let avail_h = p.height.map(|h| {
            if h.is_finite() {
                (h - vs * n_rows.saturating_sub(1) as f32).max(0.0)
            } else {
                h
            }
        });
        let row_h = self.share_tracks(&height_cells, avail_h, false, d);
        let mut places = Vec::with_capacity(rows.len());
        let mut y = 0.0f32;
        for (i, r) in rows.iter().enumerate() {
            let h = row_h.get(i).copied().unwrap_or(0.0);
            let v = match r.align.unwrap_or(alignment.v) {
                VAlign::FirstBaseline | VAlign::LastBaseline => VAlign::Center,
                v => v,
            };
            let mut cell_places = Vec::with_capacity(r.cells.len());
            for &(c, col, span, _) in &r.cells {
                let w = slot_w(col, span);
                let cp = Proposal::new(Some(w), Some(h));
                let cs = self.size(c, cp, d);
                let ha = if span == 1 {
                    col_align.get(col).copied().flatten().unwrap_or(alignment.h)
                } else {
                    alignment.h
                };
                let x = col_x.get(col).copied().unwrap_or(0.0) + align_h(ha, w, finite(cs.width));
                let cy = align_v(v, h, finite(cs.height));
                cell_places.push((c, Point::new(x, cy), cp));
            }
            match r.node {
                Some(row) => {
                    let size = Size::new(total_w, h);
                    self.rows.insert(row, (size, cell_places));
                    places.push((row, Point::new(0.0, y), Proposal::size(size)));
                }
                None => {
                    for (c, origin, cp) in cell_places {
                        places.push((c, Point::new(origin.x, y + origin.y), cp));
                    }
                }
            }
            y += h + vs;
        }
        let height = if n_rows == 0 { 0.0 } else { y - vs };
        (Size::new(total_w.max(0.0), height.max(0.0)), places)
    }

    /// A lazy grid: resolves the track lengths across the grid, then fills lines of
    /// `tracks.len()` cells, each line as tall (wide) as its largest cell.
    fn grid(
        &mut self,
        children: &[NodeId],
        g: &GridSpec,
        p: Proposal,
        d: usize,
    ) -> (Size, Vec<Placement>) {
        let across = if g.vertical { p.width } else { p.height };
        let tracks = resolve_tracks(&g.tracks, across);
        let n = tracks.len().max(1);
        let line_spacing = g.spacing.unwrap_or(DEFAULT_SPACING).max(0.0);
        let mut places = Vec::with_capacity(children.len());
        let mut along = 0.0f32;
        let total_across =
            tracks.iter().map(|t| t.0 + t.1).sum::<f32>() - tracks.last().map_or(0.0, |t| t.1);
        for (line_index, line) in children.chunks(n).enumerate() {
            if line_index > 0 {
                along += line_spacing;
            }
            let mut cells = Vec::with_capacity(line.len());
            let mut thickness = 0.0f32;
            for (&c, &(len, _)) in line.iter().zip(&tracks) {
                let cp = if g.vertical {
                    Proposal::new(Some(len), None)
                } else {
                    Proposal::new(None, Some(len))
                };
                let cs = self.size(c, cp, d);
                thickness = thickness.max(if g.vertical { cs.height } else { cs.width });
                cells.push((c, cs, cp));
            }
            let mut pos = 0.0f32;
            for ((c, cs, cp), &(len, gap)) in cells.into_iter().zip(&tracks) {
                let (slot, origin) = if g.vertical {
                    (Size::new(len, thickness), Point::new(pos, along))
                } else {
                    (Size::new(thickness, len), Point::new(along, pos))
                };
                let x = align_h(g.alignment.h, slot.width, cs.width);
                let y = align_v(
                    match g.alignment.v {
                        VAlign::FirstBaseline | VAlign::LastBaseline => VAlign::Center,
                        v => v,
                    },
                    slot.height,
                    cs.height,
                );
                places.push((c, Point::new(origin.x + x, origin.y + y), cp));
                pos += len + gap;
            }
            along += thickness;
        }
        let size = if g.vertical {
            Size::new(total_across.max(0.0), along)
        } else {
            Size::new(along, total_across.max(0.0))
        };
        (size, places)
    }

    fn single(&mut self, children: &[NodeId], cp: Proposal, d: usize) -> (Size, Vec<Placement>) {
        let Some(&child) = children.first() else {
            return (Size::ZERO, Vec::new());
        };
        let cs = self.size(child, cp, d);
        (cs, vec![(child, Point::default(), cp)])
    }

    /// Children aligned inside `outer` (with baseline alignment resolved).
    fn aligned(
        &mut self,
        children: &[NodeId],
        sizes: &[Size],
        outer: Size,
        alignment: Alignment,
        cp: Proposal,
        d: usize,
    ) -> Vec<Placement> {
        let baselines: Option<Vec<f32>> = match alignment.v {
            VAlign::FirstBaseline | VAlign::LastBaseline => {
                let last = alignment.v == VAlign::LastBaseline;
                Some(
                    children
                        .iter()
                        .zip(sizes)
                        .map(|(&c, &s)| self.baseline(c, cp, s, last, d))
                        .collect(),
                )
            }
            _ => None,
        };
        let top = baselines
            .as_ref()
            .map_or(0.0, |b| b.iter().fold(0.0f32, |a, v| a.max(*v)));
        children
            .iter()
            .zip(sizes)
            .enumerate()
            .map(|(i, (&c, s))| {
                let x = align_h(alignment.h, outer.width, s.width);
                let y = match &baselines {
                    Some(b) => top - b.get(i).copied().unwrap_or(0.0),
                    None => align_v(alignment.v, outer.height, s.height),
                };
                (c, Point::new(x, y), cp)
            })
            .collect()
    }

    /// Distance from the top of `id` (laid out at `size` for `p`) to its first or last
    /// baseline; views without text use their bottom edge.
    fn baseline(&mut self, id: NodeId, p: Proposal, size: Size, last: bool, depth: usize) -> f32 {
        let Some(node) = self.node(id) else {
            return size.height;
        };
        if depth > MAX_DEPTH {
            return size.height;
        }
        match node.kind {
            Kind::Leaf => self
                .m
                .baselines(id, size)
                .map_or(size.height, |(f, l)| if last { l } else { f }),
            Kind::Flexible
            | Kind::Square
            | Kind::Spacer { .. }
            | Kind::Divider
            | Kind::Geometry => size.height,
            _ => {
                let (_, places) = self.arrange(id, p, depth);
                let pick = match node.kind {
                    Kind::Stack {
                        axis: Axis::Vertical,
                        ..
                    } if last => places.last().copied(),
                    Kind::Background { .. } | Kind::Overlay { .. } => places.first().copied(),
                    _ if last => places.last().copied(),
                    _ => places.first().copied(),
                };
                match pick {
                    Some((c, origin, cp)) => {
                        let cs = self.size(c, cp, depth + 1);
                        origin.y + self.baseline(c, cp, cs, last, depth + 1)
                    }
                    None => size.height,
                }
            }
        }
    }

    /// A `VStack` / `HStack`: SwiftUI's distribution by flexibility and priority.
    fn stack(
        &mut self,
        children: &[NodeId],
        axis: Axis,
        alignment: Alignment,
        spacing: Option<f32>,
        p: Proposal,
        d: usize,
    ) -> (Size, Vec<Placement>) {
        let n = children.len();
        if n == 0 {
            return (Size::ZERO, Vec::new());
        }
        // Spacing after each child (the last one's is unused).
        let gaps: Vec<f32> = match spacing {
            Some(s) => vec![if s.is_finite() { s } else { 0.0 }; n],
            None => (0..n)
                .map(|i| {
                    let pair = children.get(i).zip(children.get(i + 1));
                    match pair {
                        Some((&a, &b))
                            if axis == Axis::Vertical
                                && self.edge_is_text(a, true)
                                && self.edge_is_text(b, false) =>
                        {
                            TEXT_TEXT_SPACING
                        }
                        _ => DEFAULT_SPACING,
                    }
                })
                .collect(),
        };
        let total_spacing: f32 = gaps.iter().take(n.saturating_sub(1)).sum();
        let cross = p.main(axis.other());
        let mut props = vec![Proposal::from_axis(axis, None, cross); n];
        let mut sizes = vec![Size::ZERO; n];
        match p.main(axis) {
            None => {
                for (i, &c) in children.iter().enumerate() {
                    if let Some(s) = sizes.get_mut(i) {
                        *s = self.size(c, Proposal::from_axis(axis, None, cross), d);
                    }
                }
            }
            Some(m) if m.is_infinite() => {
                let cp = Proposal::from_axis(axis, Some(m), cross);
                for (i, &c) in children.iter().enumerate() {
                    if let (Some(s), Some(pp)) = (sizes.get_mut(i), props.get_mut(i)) {
                        *s = self.size(c, cp, d);
                        *pp = cp;
                    }
                }
            }
            Some(m) => {
                // Flexibility: maximum minus minimum size along the axis. Children are served by
                // decreasing `layoutPriority`; inside a priority, views of finite flexibility
                // (text, fixed frames) come before spacers, which share what is left with the
                // infinitely flexible views (`HStack { Text(long); Spacer() }` keeps the text
                // on one line when it fits). Each tier is offered the remaining length minus
                // the minimum lengths of the tiers after it.
                //
                // A horizontal scroll view in a vertical stack is served before every other
                // child of its priority, with an equal share of what the whole priority has
                // (iOS 18 Simulator, L25 / L31: a carousel whose lazy grid fills any height
                // gets a third of a stack of three children wherever it sits, two of them a
                // third each, and half of a stack it shares with a `Color`). SwiftUI's
                // flexibility probe evidently ranks it below the inflexible views.
                struct Info {
                    i: usize,
                    key: (f32, u8),
                    min: f32,
                    flex: f32,
                }
                let mut info: Vec<Info> = Vec::with_capacity(n);
                for (i, &c) in children.iter().enumerate() {
                    let min = self
                        .size(c, Proposal::from_axis(axis, Some(0.0), cross), d)
                        .main(axis);
                    let max = self
                        .size(c, Proposal::from_axis(axis, Some(f32::INFINITY), cross), d)
                        .main(axis);
                    let priority = self.priority(c);
                    let priority = if priority.is_finite() { priority } else { 0.0 };
                    let flex = max - min;
                    let tier = if axis == Axis::Vertical && self.is_horizontal_scroll(c) {
                        2
                    } else {
                        u8::from(flex.is_finite() && !self.is_spacer(c))
                    };
                    info.push(Info {
                        i,
                        key: (priority, tier),
                        min,
                        flex,
                    });
                }
                let desc = |a: &(f32, u8), b: &(f32, u8)| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1));
                let mut keys: Vec<(f32, u8)> = info.iter().map(|x| x.key).collect();
                keys.sort_by(desc);
                keys.dedup();
                let mut remaining = (m - total_spacing).max(0.0);
                for key in &keys {
                    let lower: f32 = info
                        .iter()
                        .filter(|x| desc(key, &x.key).is_lt())
                        .map(|x| finite(x.min))
                        .sum();
                    let mut group: Vec<&Info> = info.iter().filter(|x| x.key == *key).collect();
                    // Least flexible first; children of equal flexibility keep their order
                    // (Stage 12c: the last-first order inferred from L25 in 12a was the
                    // first-served scroll view above; no reference depends on the tie order).
                    group.sort_by(|a, b| a.flex.total_cmp(&b.flex).then(a.i.cmp(&b.i)));
                    // The first-served tier shares the space of its whole priority group.
                    let (mut avail, mut count) = if key.1 == 2 {
                        let lower_priority: f32 = info
                            .iter()
                            .filter(|x| x.key.0 < key.0)
                            .map(|x| finite(x.min))
                            .sum();
                        let peers = info
                            .iter()
                            .filter(|x| x.key.0.total_cmp(&key.0).is_eq())
                            .count();
                        ((remaining - lower_priority).max(0.0), peers)
                    } else {
                        ((remaining - lower).max(0.0), group.len())
                    };
                    for x in group {
                        let i = x.i;
                        let share = (avail / count.max(1) as f32).max(0.0);
                        let cp = Proposal::from_axis(axis, Some(share), cross);
                        let Some(&c) = children.get(i) else { continue };
                        let s = self.size(c, cp, d);
                        let used = finite(s.main(axis));
                        avail = (avail - used).max(0.0);
                        remaining = (remaining - used).max(0.0);
                        count = count.saturating_sub(1);
                        if let (Some(slot), Some(pp)) = (sizes.get_mut(i), props.get_mut(i)) {
                            *slot = s;
                            *pp = cp;
                        }
                    }
                }
            }
        }
        // Sizes stay infinite while a parent stack probes flexibility (a stack holding a
        // greedy child is greedy too); `size()` already removed NaN.
        let main: f32 = sizes.iter().map(|s| s.main(axis)).sum::<f32>() + total_spacing;
        let mut above = 0.0f32;
        let cross_size = match (axis, alignment.v) {
            (Axis::Horizontal, VAlign::FirstBaseline | VAlign::LastBaseline) => {
                let last = alignment.v == VAlign::LastBaseline;
                let mut below = 0.0f32;
                for (i, &c) in children.iter().enumerate() {
                    let (Some(&s), Some(&pp)) = (sizes.get(i), props.get(i)) else {
                        continue;
                    };
                    let b = self.baseline(c, pp, s, last, d);
                    above = above.max(b);
                    below = below.max(finite(s.height) - b);
                }
                above + below
            }
            _ => sizes.iter().fold(0.0f32, |a, s| a.max(s.cross(axis))),
        };
        let size = Size::from_axis(axis, main, cross_size);
        // A stack that is offered no length across offers its own to its children: a line
        // beside a text is as high as the row, in a scroll view too (iOS 18.6 Simulator,
        // `conformance/probes/ProbeShapes.swift`), and on a baseline (L49), which does not move.
        if cross.is_none() && cross_size.is_finite() {
            for (i, &c) in children.iter().enumerate() {
                let (Some(s), Some(pp)) = (sizes.get_mut(i), props.get_mut(i)) else {
                    continue;
                };
                let offered = Proposal::from_axis(axis, pp.main(axis), Some(cross_size));
                let filled = self.size(c, offered, d);
                // Only what grows across the stack: its length along it is settled.
                if (filled.main(axis) - s.main(axis)).abs() < 0.01 {
                    *s = filled;
                    *pp = offered;
                }
            }
        }
        // Placement along the main axis, alignment across it.
        let mut places = Vec::with_capacity(n);
        let mut pos = 0.0f32;
        let baselines: Option<Vec<f32>> = match (axis, alignment.v) {
            (Axis::Horizontal, VAlign::FirstBaseline | VAlign::LastBaseline) => {
                let last = alignment.v == VAlign::LastBaseline;
                Some(
                    children
                        .iter()
                        .enumerate()
                        .map(|(i, &c)| {
                            let s = sizes.get(i).copied().unwrap_or_default();
                            let pp = props.get(i).copied().unwrap_or_default();
                            self.baseline(c, pp, s, last, d)
                        })
                        .collect(),
                )
            }
            _ => None,
        };
        for (i, &c) in children.iter().enumerate() {
            let s = sizes.get(i).copied().unwrap_or_default();
            let pp = props.get(i).copied().unwrap_or_default();
            let origin = match axis {
                Axis::Vertical => Point::new(align_h(alignment.h, size.width, s.width), pos),
                Axis::Horizontal => {
                    let y = match &baselines {
                        Some(b) => above - b.get(i).copied().unwrap_or(0.0),
                        None => align_v(alignment.v, size.height, s.height),
                    };
                    Point::new(pos, y)
                }
            };
            places.push((c, origin, pp));
            pos += finite(s.main(axis)) + gaps.get(i).copied().unwrap_or(0.0);
        }
        (size, places)
    }

    fn flex_frame(
        &mut self,
        children: &[NodeId],
        f: &FlexFrame,
        p: Proposal,
        d: usize,
    ) -> (Size, Vec<Placement>) {
        let clamp = |v: f32, min: Option<f32>, max: Option<f32>| {
            let mut v = v;
            if let Some(mx) = max {
                v = v.min(mx);
            }
            if let Some(mn) = min {
                v = v.max(mn);
            }
            v
        };
        let child_prop = |pv: Option<f32>, min, ideal: Option<f32>, max| match pv {
            None => ideal,
            Some(v) => Some(clamp(v, min, max)),
        };
        let cp = Proposal::new(
            child_prop(p.width, f.min_width, f.ideal_width, f.max_width),
            child_prop(p.height, f.min_height, f.ideal_height, f.max_height),
        );
        let cs = match children.first() {
            Some(&c) => self.size(c, cp, d),
            None => Size::ZERO,
        };
        let dim = |child: f32,
                   pv: Option<f32>,
                   min: Option<f32>,
                   ideal: Option<f32>,
                   max: Option<f32>| {
            if min.is_none() && max.is_none() {
                return match (pv, ideal) {
                    (None, Some(i)) => i,
                    _ => child,
                };
            }
            let proposed = pv.or(ideal).unwrap_or(child);
            let mut r = child;
            if let Some(mn) = min {
                r = mn.max(r.min(proposed));
            }
            if let Some(mx) = max {
                r = mx.min(r.max(proposed));
            }
            r
        };
        // Infinite only while a stack probes flexibility with an infinite proposal.
        let not_nan = |v: f32| if v.is_nan() { 0.0 } else { v };
        let size = Size::new(
            not_nan(dim(
                cs.width,
                p.width,
                f.min_width,
                f.ideal_width,
                f.max_width,
            )),
            not_nan(dim(
                cs.height,
                p.height,
                f.min_height,
                f.ideal_height,
                f.max_height,
            )),
        );
        // Offered no length, the frame offers its own to what it holds: with `minHeight: 60`
        // in a scroll view, a line in the row is 60 pt high (iOS 18.6 Simulator).
        let settled = |given: Option<f32>, asked: Option<f32>, bounded: bool, len: f32| match given
        {
            None if bounded && len.is_finite() => Some(len),
            _ => asked,
        };
        let cp = Proposal::new(
            settled(
                p.width,
                cp.width,
                f.min_width.or(f.max_width).is_some(),
                size.width,
            ),
            settled(
                p.height,
                cp.height,
                f.min_height.or(f.max_height).is_some(),
                size.height,
            ),
        );
        let places = match children.first() {
            Some(&c) => {
                let cs = self.size(c, cp, d);
                self.aligned(&[c], &[cs], size, f.alignment, cp, d)
            }
            None => Vec::new(),
        };
        (size, places)
    }

    /// A view modified by `ignoresSafeArea()` whose frame touches the safe area on an ignored
    /// edge is laid out again in the frame extended to the screen edge, so its content moves
    /// into the extended region (SwiftUI lays the children of such a view out in the larger
    /// frame). Only when the view accepts the larger size: content that does not grow keeps
    /// its place, and its frame alone is extended after layout.
    fn extended(
        &mut self,
        id: NodeId,
        origin: Point,
        size: Size,
        depth: usize,
    ) -> Option<(Point, Size, Vec<Placement>)> {
        const EPS: f32 = 0.5;
        let (safe, full) = self.safe?;
        let node = self.node(id)?;
        if let Kind::BarTop { lift } = node.kind {
            if !(lift.is_finite() && lift > 0.0) || origin.y > safe.y + EPS {
                return None;
            }
            let p = Proposal::size(Size::new(size.width, size.height + lift));
            let (s, places) = self.arrange(id, p, depth);
            return Some((Point::new(origin.x, origin.y - lift), s, places));
        }
        if !node.extends_content || node.ignores_safe_area.is_empty() {
            return None;
        }
        let frame = Rect::from_origin_size(origin, size.sanitized());
        let ext = extend_to_screen(frame, safe, full, node.ignores_safe_area);
        if (ext.width - frame.width).abs() < EPS && (ext.height - frame.height).abs() < EPS {
            return None;
        }
        let p = Proposal::size(ext.size());
        let (s, places) = self.arrange(id, p, depth);
        let accepts = (s.width - ext.width).abs() < EPS && (s.height - ext.height).abs() < EPS;
        accepts.then(|| (Point::new(ext.x, ext.y), s, places))
    }

    /// Records the absolute frame of `id` and places its children.
    fn place(&mut self, id: NodeId, origin: Point, p: Proposal, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        let (mut size, mut places) = self.arrange(id, p, depth);
        let mut origin = origin;
        if let Some((o, s, ps)) = self.extended(id, origin, size, depth) {
            (origin, size, places) = (o, s, ps);
        }
        let frame = Rect::from_origin_size(origin, size.sanitized());
        let outer = self.safe;
        let ignores = self.node(id).map_or(Edges::NONE, |n| n.ignores_safe_area);
        // A frame that touches the safe area grows after layout (the root was proposed the
        // whole area it ignores).
        let shown = match outer {
            Some((safe, full)) if depth > 0 && !ignores.is_empty() => {
                extend_to_screen(frame, safe, full, ignores)
            }
            _ => frame,
        };
        if let Some(f) = self.frames.get_mut(id) {
            *f = shown;
        }
        if let Some(bounds) = self.region.take() {
            self.safe = Some((frame, bounds));
        }
        if matches!(self.node(id).map(|n| n.kind), Some(Kind::FirstFit { .. }))
            && let Some(&(c, ..)) = places.first()
        {
            self.choices.push((id, c));
        }
        for (c, rel, cp) in places {
            self.region = match self.safe {
                Some((safe, full)) if self.node(c).is_some_and(|n| n.safe_region) => {
                    Some(extend_to_screen(frame, safe, full, Edges::ALL))
                }
                _ => None,
            };
            self.place(
                c,
                Point::new(origin.x + rel.x, origin.y + rel.y),
                cp,
                depth + 1,
            );
        }
        self.safe = outer;
    }
}

/// The rectangle of ratio `r` that fits in (or fills) the proposal.
fn aspect_target(p: Proposal, r: f32, fill: bool, ideal: Size) -> Size {
    let w = p.width.filter(|w| w.is_finite());
    let h = p.height.filter(|h| h.is_finite());
    match (w, h) {
        (Some(w), Some(h)) => {
            let wider = w / h.max(f32::MIN_POSITIVE) > r;
            if wider != fill {
                Size::new(h * r, h)
            } else {
                Size::new(w, w / r)
            }
        }
        (Some(w), None) => Size::new(w, w / r),
        (None, Some(h)) => Size::new(h * r, h),
        (None, None) => {
            if ideal.width > 0.0 && ideal.height > 0.0 {
                Size::new(ideal.width, ideal.width / r)
            } else {
                Size::new(DEFAULT_FLEXIBLE_SIZE * r, DEFAULT_FLEXIBLE_SIZE)
            }
        }
    }
}
