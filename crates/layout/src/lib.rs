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
    /// `padding`.
    Padding(Insets),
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
    },
    /// `LazyVGrid` / `LazyHGrid`: children in tracks described by [`Tree::grids`]`[spec]`.
    Grid {
        /// Index into [`Tree::grids`].
        spec: usize,
    },
    /// `GeometryReader`: takes the proposed size, children at the top-leading corner.
    Geometry,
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

/// Lays out `tree` from `root` on `screen`; returns the absolute frame of every node (nodes
/// not reached keep an empty frame at the origin).
pub fn layout(tree: &Tree, root: NodeId, screen: &Screen, measure: &mut dyn Measure) -> Vec<Rect> {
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
    let mut frames = engine.frames;
    for (id, node) in tree.nodes.iter().enumerate() {
        if !node.ignores_safe_area.is_empty()
            && id != root
            && let Some(f) = frames.get_mut(id)
        {
            *f = extend_to_screen(*f, screen.safe_area, full, node.ignores_safe_area);
        }
    }
    for f in &mut frames {
        *f = sanitize_rect(*f).rounded(screen.scale);
    }
    frames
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

    /// Size and child placements of a container for proposal `p`.
    fn arrange(&mut self, id: NodeId, p: Proposal, depth: usize) -> (Size, Vec<Placement>) {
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
                let sizes: Vec<Size> = children.iter().map(|&c| self.size(c, p, d)).collect();
                let w = sizes.iter().fold(0.0f32, |a, s| a.max(s.width));
                let h = sizes.iter().fold(0.0f32, |a, s| a.max(s.height));
                let size = Size::new(w, h);
                let places = self.aligned(children, &sizes, size, alignment, p, d);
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
            Kind::Padding(insets) => {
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
                // tall as its content (within the proposal), like a carousel in a VStack.
                let height = match p.height.filter(|h| h.is_finite()) {
                    Some(h) if horizontal && !vertical => content.height.min(h),
                    Some(h) => h,
                    None => content.height,
                };
                let size = Size::new(
                    p.width.filter(|w| w.is_finite()).unwrap_or(content.width),
                    height,
                );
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
                let places = children
                    .iter()
                    .zip(&sizes)
                    .map(|(&c, s)| {
                        let x = if horizontal {
                            -dx
                        } else {
                            align_h(HAlign::Center, size.width, s.width)
                        };
                        let y = if vertical {
                            -dy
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
        }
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
                    let tier = u8::from(flex.is_finite() && !self.is_spacer(c));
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
                    group.sort_by(|a, b| a.flex.total_cmp(&b.flex).then(a.i.cmp(&b.i)));
                    let mut avail = (remaining - lower).max(0.0);
                    let mut count = group.len();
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
        let cross_size = match (axis, alignment.v) {
            (Axis::Horizontal, VAlign::FirstBaseline | VAlign::LastBaseline) => {
                let last = alignment.v == VAlign::LastBaseline;
                let mut above = 0.0f32;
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
        let top = baselines
            .as_ref()
            .map_or(0.0, |b| b.iter().fold(0.0f32, |a, v| a.max(*v)));
        for (i, &c) in children.iter().enumerate() {
            let s = sizes.get(i).copied().unwrap_or_default();
            let pp = props.get(i).copied().unwrap_or_default();
            let origin = match axis {
                Axis::Vertical => Point::new(align_h(alignment.h, size.width, s.width), pos),
                Axis::Horizontal => {
                    let y = match &baselines {
                        Some(b) => top - b.get(i).copied().unwrap_or(0.0),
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
        let places = match children.first() {
            Some(&c) => self.aligned(&[c], &[cs], size, f.alignment, cp, d),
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
        if let Some(f) = self.frames.get_mut(id) {
            *f = Rect::from_origin_size(origin, size.sanitized());
        }
        for (c, rel, cp) in places {
            self.place(
                c,
                Point::new(origin.x + rel.x, origin.y + rel.y),
                cp,
                depth + 1,
            );
        }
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
