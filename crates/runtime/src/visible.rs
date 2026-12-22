//! Visible frames: the part of each node's frame that can actually be seen on screen.
//!
//! Layout frames say where a view *is*; the visible frame says what of it is *drawn*: its
//! frame cut by the clips of its ancestors (`.clipped()`, `clipShape`, scroll views and lists,
//! a placeholder's own bounds) and by the screen. A `scaledToFill` image in a 200 pt high
//! `.clipped()` frame has a 370 × 370 layout frame but a 200 pt high visible frame; a row
//! scrolled out of its list has a frame but no visible frame.
//!
//! Clip shapes are approximated by their frame (a rounded rectangle clips like its bounds),
//! which is what agents need to aim at and what the HIG checks measure.

use swiftpeek_layout::{Kind, Rect, Size};

use crate::tree::{Draw, NodeId, ViewTree};

/// Which clips cut the visible frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clips {
    /// The screen bounds.
    pub screen: bool,
    /// Scroll views and lists (their viewport).
    pub scroll: bool,
    /// Other clips: `.clipped()`, `clipShape`, presentation cards.
    pub shapes: bool,
}

impl Clips {
    /// Every clip.
    pub const ALL: Self = Self {
        screen: true,
        scroll: true,
        shapes: true,
    };
    /// The screen and the scroll viewports only (not the clip shapes of views).
    pub const SCREEN_AND_SCROLL: Self = Self {
        screen: true,
        scroll: true,
        shapes: false,
    };
    /// Nothing but hiding (frames of visible nodes as laid out).
    pub const NONE: Self = Self {
        screen: false,
        scroll: false,
        shapes: false,
    };
}

/// The intersection of `a` and `b`; `None` when they do not touch. Touching edges give a
/// zero-size rectangle, so a zero-size view inside a clip stays visible.
#[must_use]
pub fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let finite =
        |r: Rect| r.x.is_finite() && r.y.is_finite() && r.width.is_finite() && r.height.is_finite();
    if !finite(a) || !finite(b) {
        return None;
    }
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = a.max_x().min(b.max_x());
    let y1 = a.max_y().min(b.max_y());
    if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) || x1 < x0 || y1 < y0
    {
        return None;
    }
    Some(Rect::new(x0, y0, x1 - x0, y1 - y0))
}

/// The parent of every node reachable from the root (`None` for the root and for nodes that
/// cannot be reached).
#[must_use]
pub fn parents(tree: &ViewTree) -> Vec<Option<NodeId>> {
    crate::interact::parents(tree)
}

/// The visible frame of every node of `tree` (see the module documentation); `safe_bottom`
/// is the bottom of the safe area: a vertical scroll view that reaches it shows its content
/// down to the bottom of the screen, as the painter draws it.
#[must_use]
pub fn frames(
    tree: &ViewTree,
    frames: &[Rect],
    screen: Size,
    safe_bottom: f32,
    clips: Clips,
) -> Vec<Option<Rect>> {
    let mut out: Vec<Option<Rect>> = vec![None; tree.nodes.len()];
    let Some(root) = tree.root else {
        return out;
    };
    let unbounded = Rect::new(-1.0e7, -1.0e7, 2.0e7, 2.0e7);
    let start = if clips.screen {
        Rect::new(0.0, 0.0, screen.width, screen.height)
    } else {
        unbounded
    };
    let mut seen = vec![false; tree.nodes.len()];
    let mut stack: Vec<(NodeId, Rect, usize)> = vec![(root, start, 0)];
    while let Some((id, clip, depth)) = stack.pop() {
        let Some(n) = tree.get(id) else { continue };
        if depth > 400 || seen.get(id).copied().unwrap_or(true) {
            continue;
        }
        if let Some(s) = seen.get_mut(id) {
            *s = true;
        }
        match n.draw {
            Draw::Hidden => continue,
            Draw::Opacity(o) if o.is_nan() || o <= 0.0 => continue,
            _ => {}
        }
        let f = frames.get(id).copied().unwrap_or_default();
        let own = intersect(f, clip);
        if let Some(slot) = out.get_mut(id) {
            *slot = own;
        }
        let inner = match n.draw {
            Draw::Clip(_) => {
                let scroll = matches!(n.layout, Kind::Scroll { .. });
                if (scroll && clips.scroll) || (!scroll && clips.shapes) {
                    let mut c = f;
                    // Same rule as the painter: a vertical scroll view reaching the bottom of
                    // the safe area shows its content under the home indicator.
                    if let Kind::Scroll { vertical: true, .. } = n.layout
                        && (f.max_y() - safe_bottom).abs() < 0.5
                    {
                        c.height = (screen.height - f.y).max(f.height);
                    }
                    intersect(c, clip)
                } else {
                    Some(clip)
                }
            }
            Draw::Placeholder { .. } if clips.shapes => intersect(f, clip),
            _ => Some(clip),
        };
        // A clip that leaves nothing hides the whole subtree.
        let Some(inner) = inner else { continue };
        for &c in n.children.iter().rev() {
            stack.push((c, inner, depth + 1));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::{ShapeKind, ViewNode};

    fn node(name: &str, layout: Kind, draw: Draw, children: Vec<NodeId>) -> ViewNode {
        let mut n = ViewNode::new(name.to_owned(), name, layout, draw);
        n.children = children;
        n
    }

    #[test]
    fn intersect_handles_touching_and_disjoint_rects() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert_eq!(
            intersect(a, Rect::new(5.0, 5.0, 10.0, 10.0)),
            Some(Rect::new(5.0, 5.0, 5.0, 5.0))
        );
        assert_eq!(
            intersect(a, Rect::new(10.0, 0.0, 5.0, 5.0)),
            Some(Rect::new(10.0, 0.0, 0.0, 5.0))
        );
        assert_eq!(intersect(a, Rect::new(11.0, 0.0, 5.0, 5.0)), None);
        assert_eq!(intersect(a, Rect::new(f32::NAN, 0.0, 5.0, 5.0)), None);
    }

    /// root (screen) → clipped frame (0, 100, 400, 200) → image (−7, −7…363, 370 × 370);
    /// a hidden child; a scroll view whose second row is scrolled out.
    fn sample() -> (ViewTree, Vec<Rect>) {
        let mut t = ViewTree::default();
        let image = t.push(node("Image", Kind::Leaf, Draw::None, vec![]));
        let clipped = t.push(node(
            ".clipped",
            Kind::Passthrough,
            Draw::Clip(ShapeKind::Rect),
            vec![image],
        ));
        let hidden_leaf = t.push(node("Text", Kind::Leaf, Draw::None, vec![]));
        let hidden = t.push(node(
            ".hidden",
            Kind::Passthrough,
            Draw::Hidden,
            vec![hidden_leaf],
        ));
        let row1 = t.push(node("Row1", Kind::Leaf, Draw::None, vec![]));
        let row2 = t.push(node("Row2", Kind::Leaf, Draw::None, vec![]));
        let content = t.push(node(
            "Content",
            Kind::Passthrough,
            Draw::None,
            vec![row1, row2],
        ));
        let scroll = t.push(node(
            "ScrollView",
            Kind::Scroll {
                horizontal: false,
                vertical: true,
                offset: (0.0, 0.0),
                anchor: (0.0, 0.0),
            },
            Draw::Clip(ShapeKind::Rect),
            vec![content],
        ));
        let wide = t.push(node("Wide", Kind::Leaf, Draw::None, vec![]));
        let root = t.push(node(
            "Root",
            Kind::Passthrough,
            Draw::None,
            vec![clipped, hidden, scroll, wide],
        ));
        t.root = Some(root);
        let mut f = vec![Rect::default(); t.nodes.len()];
        f[image] = Rect::new(-7.0, -7.0, 370.0, 370.0);
        f[clipped] = Rect::new(0.0, 100.0, 400.0, 200.0);
        f[hidden_leaf] = Rect::new(0.0, 0.0, 50.0, 20.0);
        f[hidden] = f[hidden_leaf];
        f[scroll] = Rect::new(0.0, 400.0, 400.0, 100.0);
        f[content] = Rect::new(0.0, 400.0, 400.0, 200.0);
        f[row1] = Rect::new(0.0, 400.0, 400.0, 100.0);
        f[row2] = Rect::new(0.0, 500.0, 400.0, 100.0);
        f[wide] = Rect::new(300.0, 700.0, 200.0, 20.0);
        f[root] = Rect::new(0.0, 0.0, 400.0, 800.0);
        (t, f)
    }

    #[test]
    fn clips_scroll_viewports_hidden_nodes_and_the_screen() {
        let (t, f) = sample();
        let v = frames(&t, &f, Size::new(400.0, 800.0), 760.0, Clips::ALL);
        // The image is cut to the clipped frame.
        assert_eq!(v[0], Some(Rect::new(0.0, 100.0, 363.0, 200.0)));
        // Hidden subtree.
        assert_eq!(v[2], None);
        assert_eq!(v[3], None);
        // Row 1 shows, row 2 touches the viewport edge only (zero height).
        assert_eq!(v[4], Some(Rect::new(0.0, 400.0, 400.0, 100.0)));
        assert_eq!(v[5], Some(Rect::new(0.0, 500.0, 400.0, 0.0)));
        // Cut by the screen's right edge.
        assert_eq!(v[8], Some(Rect::new(300.0, 700.0, 100.0, 20.0)));
    }

    #[test]
    fn clip_kinds_can_be_left_out() {
        let (t, f) = sample();
        let v = frames(
            &t,
            &f,
            Size::new(400.0, 800.0),
            760.0,
            Clips::SCREEN_AND_SCROLL,
        );
        assert_eq!(v[0], Some(Rect::new(0.0, 0.0, 363.0, 363.0)));
        let v = frames(&t, &f, Size::new(400.0, 800.0), 760.0, Clips::NONE);
        assert_eq!(v[0], Some(Rect::new(-7.0, -7.0, 370.0, 370.0)));
        assert_eq!(v[5], Some(Rect::new(0.0, 500.0, 400.0, 100.0)));
        assert_eq!(v[2], None);
    }

    #[test]
    fn a_scroll_view_reaching_the_safe_bottom_shows_content_under_the_home_indicator() {
        let (t, mut f) = sample();
        // The scroll view ends at the safe bottom (500): its content shows down to 800.
        let v = frames(&t, &f, Size::new(400.0, 800.0), 500.0, Clips::ALL);
        assert_eq!(v[5], Some(Rect::new(0.0, 500.0, 400.0, 100.0)));
        f[7] = Rect::new(0.0, 400.0, 400.0, 50.0);
        let v = frames(&t, &f, Size::new(400.0, 800.0), 500.0, Clips::ALL);
        // A scroll view that stops short of it clips at its own bottom.
        assert_eq!(v[5], None);
    }
}
