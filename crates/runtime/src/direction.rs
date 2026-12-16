//! Right-to-left layout (ADR-0021).
//!
//! SwiftUI lays a right-to-left subtree out as the mirror image of its left-to-right layout:
//! stacks run from the right, leading alignments and paddings are on the right, offsets and
//! positions are mirrored, while text, images and shapes are drawn unmirrored. SwiftPeek lays
//! every subtree out left to right, then [`mirror`] reflects the frames of each right-to-left
//! subtree about its root; a left-to-right subtree inside it is reflected back about its own
//! frame, so it keeps its internal order. Drawing what is directional inside one node
//! (switches, sliders, progress bars) is the painter's job (`Painter::rtl`).

use swiftpeek_layout::Rect;

use crate::tree::{NodeId, ViewTree};

/// Deepest subtree mirrored (the tree is much shallower in practice).
const MAX_DEPTH: usize = 400;

/// A horizontal map of frames: `x ↦ x + b`, or, flipped, `x ↦ b − (x + width)`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Map {
    flip: bool,
    b: f32,
}

impl Map {
    const IDENTITY: Self = Self {
        flip: false,
        b: 0.0,
    };

    fn apply(self, r: Rect) -> Rect {
        let x = if self.flip {
            self.b - r.x - r.width
        } else {
            r.x + self.b
        };
        Rect::new(x, r.y, r.width, r.height)
    }

    /// `self ∘ reflection about the vertical centre line of f`.
    fn reflect_within(self, f: Rect) -> Self {
        let b_r = 2.0 * f.x + f.width;
        if self.flip {
            Self {
                flip: false,
                b: self.b - b_r,
            }
        } else {
            Self {
                flip: true,
                b: b_r + self.b,
            }
        }
    }
}

/// Mirrors the frames of every right-to-left subtree under `root` (frames laid out left to
/// right, absolute).
pub(crate) fn mirror(tree: &ViewTree, root: NodeId, frames: &mut [Rect]) {
    if !tree.nodes.iter().any(|n| n.rtl.is_some()) {
        return;
    }
    let laid = frames.to_vec();
    visit(tree, root, &laid, frames, Map::IDENTITY, false, 0);
}

/// The nodes under the root laid out right to left.
pub(crate) fn right_to_left_nodes(tree: &ViewTree) -> Vec<NodeId> {
    let mut out = Vec::new();
    if !tree.nodes.iter().any(|n| n.rtl == Some(true)) {
        return out;
    }
    let mut stack: Vec<(NodeId, bool, usize)> =
        tree.root.map(|r| (r, false, 0)).into_iter().collect();
    while let Some((id, parent_rtl, depth)) = stack.pop() {
        let Some(n) = tree.get(id) else { continue };
        if depth > MAX_DEPTH {
            continue;
        }
        let rtl = n.rtl.unwrap_or(parent_rtl);
        if rtl {
            out.push(id);
        }
        stack.extend(n.children.iter().map(|&c| (c, rtl, depth + 1)));
    }
    out
}

fn visit(
    tree: &ViewTree,
    id: NodeId,
    laid: &[Rect],
    frames: &mut [Rect],
    map: Map,
    parent_rtl: bool,
    depth: usize,
) {
    let (Some(n), Some(&old)) = (tree.get(id), laid.get(id)) else {
        return;
    };
    if depth > MAX_DEPTH {
        return;
    }
    if let Some(f) = frames.get_mut(id) {
        *f = map.apply(old);
    }
    let rtl = n.rtl.unwrap_or(parent_rtl);
    let inner = if rtl == parent_rtl {
        map
    } else {
        map.reflect_within(old)
    };
    for &c in &n.children {
        visit(tree, c, laid, frames, inner, rtl, depth + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::{Draw, ViewNode};
    use swiftpeek_layout::Kind;

    fn tree(nodes: Vec<(Option<bool>, Vec<NodeId>)>) -> ViewTree {
        let mut t = ViewTree::default();
        for (i, (rtl, children)) in nodes.into_iter().enumerate() {
            let mut n = ViewNode::new(format!("{i}"), "Node", Kind::Leaf, Draw::None);
            n.rtl = rtl;
            n.children = children;
            t.push(n);
        }
        t.root = Some(0);
        t
    }

    #[test]
    fn a_right_to_left_root_mirrors_its_children() {
        // Root 0…100; children at 10…30 and 40…90.
        let t = tree(vec![
            (Some(true), vec![1, 2]),
            (None, vec![]),
            (None, vec![]),
        ]);
        let mut f = vec![
            Rect::new(0.0, 0.0, 100.0, 50.0),
            Rect::new(10.0, 0.0, 20.0, 10.0),
            Rect::new(40.0, 5.0, 50.0, 10.0),
        ];
        mirror(&t, 0, &mut f);
        assert_eq!(f[0], Rect::new(0.0, 0.0, 100.0, 50.0));
        assert_eq!(f[1], Rect::new(70.0, 0.0, 20.0, 10.0));
        assert_eq!(f[2], Rect::new(10.0, 5.0, 50.0, 10.0));
    }

    #[test]
    fn a_left_to_right_island_keeps_its_order() {
        // RTL root 0…100 > LTR node 0…60 > leaves 0…20 and 30…60.
        let t = tree(vec![
            (Some(true), vec![1]),
            (Some(false), vec![2, 3]),
            (None, vec![]),
            (None, vec![]),
        ]);
        let mut f = vec![
            Rect::new(0.0, 0.0, 100.0, 10.0),
            Rect::new(0.0, 0.0, 60.0, 10.0),
            Rect::new(0.0, 0.0, 20.0, 10.0),
            Rect::new(30.0, 0.0, 30.0, 10.0),
        ];
        mirror(&t, 0, &mut f);
        // The island moves to the right edge, its leaves keep their left-to-right order.
        assert_eq!(f[1], Rect::new(40.0, 0.0, 60.0, 10.0));
        assert_eq!(f[2], Rect::new(40.0, 0.0, 20.0, 10.0));
        assert_eq!(f[3], Rect::new(70.0, 0.0, 30.0, 10.0));
    }

    #[test]
    fn nested_right_to_left_mirrors_once() {
        let t = tree(vec![
            (Some(true), vec![1]),
            (Some(true), vec![2]),
            (None, vec![]),
        ]);
        let mut f = vec![
            Rect::new(0.0, 0.0, 100.0, 10.0),
            Rect::new(0.0, 0.0, 50.0, 10.0),
            Rect::new(0.0, 0.0, 10.0, 10.0),
        ];
        mirror(&t, 0, &mut f);
        assert_eq!(f[1], Rect::new(50.0, 0.0, 50.0, 10.0));
        assert_eq!(f[2], Rect::new(90.0, 0.0, 10.0, 10.0));
    }

    #[test]
    fn left_to_right_trees_are_untouched() {
        let t = tree(vec![(None, vec![1]), (None, vec![])]);
        let before = vec![
            Rect::new(0.0, 0.0, 100.0, 10.0),
            Rect::new(5.0, 0.0, 10.0, 10.0),
        ];
        let mut f = before.clone();
        mirror(&t, 0, &mut f);
        assert_eq!(f, before);
    }
}
