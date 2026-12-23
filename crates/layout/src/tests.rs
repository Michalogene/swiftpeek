//! Layout tests: each case builds a small tree, lays it out on a 400 × 800 pt screen (safe
//! area inset 50 pt at the top and 30 pt at the bottom) and checks frames.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::float_cmp)]

use super::*;

/// Leaves are fake "text": `chars` glyphs of 10 × 20 pt that wrap at the proposed width.
struct FakeText {
    leaves: HashMap<NodeId, Leaf>,
    /// Custom layout nodes: a row of their children 5 pt apart, sized for `nil` proposals.
    rows: HashMap<NodeId, usize>,
    /// Calls of `custom`.
    custom_calls: usize,
}

#[derive(Clone, Copy)]
enum Leaf {
    Text(usize),
    Fixed(Size),
}

impl Measure for FakeText {
    fn measure(&mut self, node: NodeId, p: Proposal) -> Size {
        match self.leaves.get(&node).copied() {
            Some(Leaf::Text(chars)) => {
                let ideal = chars as f32 * 10.0;
                let width = p
                    .width
                    .map_or(ideal, |w| ideal.min((w / 10.0).floor() * 10.0));
                let per_line = (width / 10.0).max(1.0) as usize;
                let lines = chars.div_ceil(per_line).max(1);
                Size::new(width, lines as f32 * 20.0)
            }
            Some(Leaf::Fixed(s)) => s,
            None => Size::ZERO,
        }
    }

    fn baselines(&mut self, node: NodeId, size: Size) -> Option<(f32, f32)> {
        match self.leaves.get(&node) {
            Some(Leaf::Text(_)) => Some((16.0, size.height - 4.0)),
            _ => None,
        }
    }

    fn custom(
        &mut self,
        node: NodeId,
        _proposal: Proposal,
        place_in: Option<Size>,
        known: &[Known],
    ) -> Option<CustomAnswer> {
        let count = *self.rows.get(&node)?;
        self.custom_calls += 1;
        // Asks one size per round, like user code that depends on earlier answers.
        let mut sizes = Vec::new();
        for i in 0..count {
            match known
                .iter()
                .find(|k| k.0 == i && k.1 == Proposal::UNSPECIFIED)
            {
                Some(k) => sizes.push(k.2),
                None => {
                    return Some(CustomAnswer {
                        needs: vec![(i, Proposal::UNSPECIFIED)],
                        ..CustomAnswer::default()
                    });
                }
            }
        }
        let width = sizes.iter().map(|s| s.width).sum::<f32>() + 5.0 * (count.max(1) - 1) as f32;
        let height = sizes.iter().fold(0.0f32, |a, s| a.max(s.height));
        Some(match place_in {
            None => CustomAnswer {
                size: Some(Size::new(width, height)),
                ..CustomAnswer::default()
            },
            Some(_) => {
                let mut x = 0.0;
                let mut places = Vec::new();
                // The last subview is left unplaced (SwiftUI centres it).
                for (i, s) in sizes.iter().enumerate().take(count.saturating_sub(1)) {
                    places.push(CustomPlace {
                        index: i,
                        at: Point::new(x, 0.0),
                        anchor: (0.0, 0.0),
                        proposal: Proposal::UNSPECIFIED,
                    });
                    x += s.width + 5.0;
                }
                CustomAnswer {
                    places,
                    ..CustomAnswer::default()
                }
            }
        })
    }
}

struct B {
    tree: Tree,
    m: FakeText,
}

impl B {
    fn new() -> Self {
        Self {
            tree: Tree::new(),
            m: FakeText {
                leaves: HashMap::new(),
                rows: HashMap::new(),
                custom_calls: 0,
            },
        }
    }
    fn node(&mut self, kind: Kind, children: &[NodeId]) -> NodeId {
        let id = self.tree.push(Node::new(kind));
        for &c in children {
            self.tree.add_child(id, c);
        }
        id
    }
    fn text(&mut self, chars: usize) -> NodeId {
        let id = self.node(Kind::Leaf, &[]);
        self.m.leaves.insert(id, Leaf::Text(chars));
        id
    }
    fn flexible(&mut self) -> NodeId {
        self.node(Kind::Flexible, &[])
    }
    fn fixed(&mut self, w: f32, h: f32) -> NodeId {
        let id = self.node(Kind::Leaf, &[]);
        self.m.leaves.insert(id, Leaf::Fixed(Size::new(w, h)));
        id
    }
    fn vstack(&mut self, spacing: f32, children: &[NodeId]) -> NodeId {
        self.node(
            Kind::Stack {
                axis: Axis::Vertical,
                alignment: Alignment::CENTER,
                spacing: Some(spacing),
            },
            children,
        )
    }
    fn hstack(&mut self, spacing: f32, children: &[NodeId]) -> NodeId {
        self.node(
            Kind::Stack {
                axis: Axis::Horizontal,
                alignment: Alignment::CENTER,
                spacing: Some(spacing),
            },
            children,
        )
    }
    fn run(&mut self, root: NodeId) -> Vec<Rect> {
        let screen = Screen {
            size: Size::new(400.0, 800.0),
            safe_area: Rect::new(0.0, 50.0, 400.0, 720.0),
            scale: 2.0,
        };
        layout(&self.tree, root, &screen, &mut self.m)
    }
}

fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(x, y, w, h)
}

/// A `LazyHGrid` of two fixed 30 pt rows (10 pt apart) filling the height it is offered.
fn lazy_hgrid(b: &mut B, cells: usize) -> NodeId {
    let items: Vec<NodeId> = (0..cells).map(|_| b.fixed(60.0, 30.0)).collect();
    let spec = b.tree.grids.len();
    b.tree.grids.push(GridSpec {
        tracks: vec![
            Track {
                size: TrackSize::Fixed(30.0),
                spacing: Some(10.0),
            },
            Track {
                size: TrackSize::Fixed(30.0),
                spacing: None,
            },
        ],
        vertical: false,
        spacing: Some(10.0),
        alignment: Alignment::CENTER,
    });
    let g = b.node(Kind::Grid { spec }, &items);
    b.tree.nodes[g].fill = Some(CrossFill {
        horizontal: false,
        vertical: true,
        alignment: Alignment::CENTER,
    });
    g
}

fn hscroll(b: &mut B, content: NodeId) -> NodeId {
    b.node(
        Kind::Scroll {
            horizontal: true,
            vertical: false,
            offset: (0.0, 0.0),
            anchor: (0.0, 0.0),
        },
        &[content],
    )
}

#[test]
fn root_is_centred_in_the_safe_area() {
    let mut b = B::new();
    let t = b.text(5);
    let f = b.run(t);
    assert_eq!(f[t], r(175.0, 400.0, 50.0, 20.0));
}

#[test]
fn vstack_spacing_and_alignment() {
    let mut b = B::new();
    let a = b.text(4);
    let c = b.text(10);
    let s = b.node(
        Kind::Stack {
            axis: Axis::Vertical,
            alignment: Alignment::new(HAlign::Leading, VAlign::Center),
            spacing: Some(10.0),
        },
        &[a, c],
    );
    let f = b.run(s);
    assert_eq!(f[s], r(150.0, 385.0, 100.0, 50.0));
    assert_eq!(f[a], r(150.0, 385.0, 40.0, 20.0));
    assert_eq!(f[c], r(150.0, 415.0, 100.0, 20.0));
}

#[test]
fn spacer_pushes_to_the_edges() {
    let mut b = B::new();
    let a = b.text(3);
    let sp = b.node(Kind::Spacer { min_length: None }, &[]);
    let c = b.text(2);
    let h = b.hstack(8.0, &[a, sp, c]);
    let f = b.run(h);
    assert_eq!(f[h].width, 400.0);
    assert_eq!(f[a].x, 0.0);
    assert_eq!(f[c], r(380.0, 400.0, 20.0, 20.0));
    assert_eq!(f[sp].width, 400.0 - 30.0 - 20.0 - 16.0);
}

#[test]
fn spacer_in_vstack_fills_the_height() {
    let mut b = B::new();
    let a = b.text(3);
    let sp = b.node(Kind::Spacer { min_length: None }, &[]);
    let v = b.vstack(0.0, &[a, sp]);
    let f = b.run(v);
    assert_eq!(f[v], r(185.0, 50.0, 30.0, 720.0));
    assert_eq!(f[a].y, 50.0);
    assert_eq!(f[sp].width, 0.0);
}

#[test]
fn padding_and_fixed_frame() {
    let mut b = B::new();
    let t = b.text(4);
    let fr = b.node(
        Kind::Frame {
            width: Some(100.0),
            height: Some(60.0),
            alignment: Alignment::TOP_LEADING,
        },
        &[t],
    );
    let p = b.node(Kind::Padding(Insets::all(16.0)), &[fr]);
    let f = b.run(p);
    assert_eq!(f[p].size(), Size::new(132.0, 92.0));
    assert_eq!(f[fr].origin(), Point::new(f[p].x + 16.0, f[p].y + 16.0));
    assert_eq!(f[t].origin(), f[fr].origin());
}

#[test]
fn max_width_infinity_takes_the_proposal() {
    let mut b = B::new();
    let t = b.text(4);
    let fr = b.node(
        Kind::FlexFrame(FlexFrame {
            max_width: Some(f32::INFINITY),
            alignment: Alignment::new(HAlign::Leading, VAlign::Center),
            ..FlexFrame::default()
        }),
        &[t],
    );
    let f = b.run(fr);
    assert_eq!(f[fr], r(0.0, 400.0, 400.0, 20.0));
    assert_eq!(f[t].x, 0.0);
}

#[test]
fn min_width_grows_a_small_child() {
    let mut b = B::new();
    let t = b.text(2);
    let fr = b.node(
        Kind::FlexFrame(FlexFrame {
            min_width: Some(120.0),
            ..FlexFrame::default()
        }),
        &[t],
    );
    let f = b.run(fr);
    assert_eq!(f[fr].width, 120.0);
    assert_eq!(f[t].x, f[fr].x + 50.0);
}

#[test]
fn text_wraps_in_a_narrow_stack_and_fixed_size_unwraps() {
    let mut b = B::new();
    let long = b.text(60);
    let fr = b.node(
        Kind::Frame {
            width: Some(200.0),
            height: None,
            alignment: Alignment::CENTER,
        },
        &[long],
    );
    let f = b.run(fr);
    assert_eq!(f[long].size(), Size::new(200.0, 60.0));

    let mut b = B::new();
    let long = b.text(60);
    let fixed = b.node(
        Kind::FixedSize {
            horizontal: true,
            vertical: false,
        },
        &[long],
    );
    let fr = b.node(
        Kind::Frame {
            width: Some(200.0),
            height: None,
            alignment: Alignment::CENTER,
        },
        &[fixed],
    );
    let f = b.run(fr);
    assert_eq!(f[long].size(), Size::new(600.0, 20.0));
}

#[test]
fn least_flexible_children_are_served_first() {
    // Two texts in a 400 pt HStack: the short one keeps its ideal width, the long one wraps.
    let mut b = B::new();
    let short = b.text(5);
    let long = b.text(80);
    let h = b.hstack(0.0, &[long, short]);
    let f = b.run(h);
    assert_eq!(f[short].width, 50.0);
    assert_eq!(f[long].width, 350.0);
    assert_eq!(f[long].height, 60.0);
    assert_eq!(f[h].height, 60.0);
}

#[test]
fn text_beside_spacers_is_served_before_them() {
    // `HStack { Spacer(); Text(30 chars); Spacer() }` on 400 pt: the text keeps its 300 pt.
    let mut b = B::new();
    let s1 = b.node(Kind::Spacer { min_length: None }, &[]);
    let t = b.text(30);
    let s2 = b.node(Kind::Spacer { min_length: None }, &[]);
    let h = b.hstack(8.0, &[s1, t, s2]);
    let f = b.run(h);
    assert_eq!(f[t], r(50.0, 400.0, 300.0, 20.0));
    assert_eq!(f[s1].width, 42.0);
    assert_eq!(f[s2].width, 42.0);
}

#[test]
fn spacer_inside_a_wrapper_still_expands_along_the_stack() {
    let mut b = B::new();
    let a = b.text(3);
    let sp = b.node(Kind::Spacer { min_length: None }, &[]);
    let wrapper = b.node(Kind::Passthrough, &[sp]);
    let h = b.hstack(0.0, &[a, wrapper]);
    let f = b.run(h);
    assert_eq!(f[h].width, 400.0);
    assert_eq!(f[sp], r(30.0, 410.0, 370.0, 0.0));
}

#[test]
fn a_stack_holding_a_greedy_child_is_greedy() {
    // VStack { Text; VStack { Color } }: the inner stack takes all the remaining height.
    let mut b = B::new();
    let t = b.text(3);
    let color = b.node(Kind::Flexible, &[]);
    let framed = b.node(
        Kind::FlexFrame(FlexFrame {
            max_height: Some(f32::INFINITY),
            ..FlexFrame::default()
        }),
        &[color],
    );
    let inner = b.vstack(0.0, &[framed]);
    let outer = b.vstack(0.0, &[t, inner]);
    let f = b.run(outer);
    assert_eq!(f[outer], r(0.0, 50.0, 400.0, 720.0));
    assert_eq!(f[inner], r(0.0, 70.0, 400.0, 700.0));
}

#[test]
fn layout_priority_wins_space() {
    let mut b = B::new();
    let a = b.text(30);
    let c = b.text(30);
    b.tree.nodes[c].priority = 1.0;
    let h = b.hstack(0.0, &[a, c]);
    let f = b.run(h);
    assert_eq!(f[c].width, 300.0);
    assert_eq!(f[a].width, 100.0);
}

#[test]
fn zstack_alignment_and_flexible_shapes() {
    let mut b = B::new();
    let shape = b.node(Kind::Flexible, &[]);
    let t = b.text(3);
    let z = b.node(
        Kind::ZStack {
            alignment: Alignment::new(HAlign::Trailing, VAlign::Bottom),
        },
        &[shape, t],
    );
    let f = b.run(z);
    assert_eq!(f[z], r(0.0, 50.0, 400.0, 720.0));
    assert_eq!(f[t], r(370.0, 750.0, 30.0, 20.0));
}

#[test]
fn background_is_sized_by_its_base() {
    let mut b = B::new();
    let t = b.text(4);
    let p = b.node(Kind::Padding(Insets::all(10.0)), &[t]);
    let shape = b.node(Kind::Flexible, &[]);
    let bg = b.node(
        Kind::Background {
            alignment: Alignment::CENTER,
        },
        &[p, shape],
    );
    let f = b.run(bg);
    assert_eq!(f[shape], f[p]);
    assert_eq!(f[bg].size(), Size::new(60.0, 40.0));
}

#[test]
fn ignores_safe_area_extends_touching_frames() {
    let mut b = B::new();
    let color = b.node(Kind::Flexible, &[]);
    b.tree.nodes[color].ignores_safe_area = Edges::ALL;
    let t = b.text(3);
    let z = b.node(
        Kind::ZStack {
            alignment: Alignment::CENTER,
        },
        &[color, t],
    );
    let f = b.run(z);
    assert_eq!(f[color], r(0.0, 0.0, 400.0, 800.0));
    assert_eq!(f[z], r(0.0, 50.0, 400.0, 720.0));
}

/// `VStack { Text; Spacer(); Text }` inside a `ZStack`, the stack possibly ignoring the safe
/// area on `edges` (`extends`: a user `ignoresSafeArea()`; otherwise a frame-only extension).
fn stack_in_zstack(b: &mut B, edges: Edges, extends: bool) -> (NodeId, NodeId, NodeId, NodeId) {
    let top = b.text(3);
    let sp = b.node(Kind::Spacer { min_length: None }, &[]);
    let bottom = b.text(2);
    let v = b.vstack(0.0, &[top, sp, bottom]);
    b.tree.nodes[v].ignores_safe_area = edges;
    b.tree.nodes[v].extends_content = extends;
    let z = b.node(
        Kind::ZStack {
            alignment: Alignment::CENTER,
        },
        &[v],
    );
    (z, v, top, bottom)
}

#[test]
fn ignores_safe_area_lays_the_content_out_in_the_extended_frame() {
    let mut b = B::new();
    let (z, v, top, bottom) = stack_in_zstack(&mut b, Edges::ALL, true);
    let f = b.run(z);
    assert_eq!(f[v], r(185.0, 0.0, 30.0, 800.0));
    assert_eq!(f[top], r(185.0, 0.0, 30.0, 20.0));
    assert_eq!(f[bottom], r(190.0, 780.0, 20.0, 20.0));
    // The container that does not ignore the safe area keeps its frame.
    assert_eq!(f[z], r(185.0, 50.0, 30.0, 720.0));
}

#[test]
fn ignoring_one_edge_extends_the_content_on_that_edge_only() {
    let mut b = B::new();
    let (z, v, top, bottom) = stack_in_zstack(&mut b, Edges::TOP, true);
    let f = b.run(z);
    assert_eq!(f[v], r(185.0, 0.0, 30.0, 770.0));
    assert_eq!(f[top].y, 0.0);
    assert_eq!(f[bottom].max_y(), 770.0);
}

#[test]
fn a_frame_only_extension_keeps_the_children_in_the_safe_area() {
    let mut b = B::new();
    let (z, v, top, bottom) = stack_in_zstack(&mut b, Edges::ALL, false);
    let f = b.run(z);
    assert_eq!(f[v], r(185.0, 0.0, 30.0, 800.0));
    assert_eq!(f[top].y, 50.0);
    assert_eq!(f[bottom].max_y(), 770.0);
}

#[test]
fn content_that_does_not_grow_keeps_its_place() {
    let mut b = B::new();
    let t = b.text(3);
    b.tree.nodes[t].ignores_safe_area = Edges::ALL;
    b.tree.nodes[t].extends_content = true;
    let sp = b.node(Kind::Spacer { min_length: None }, &[]);
    let v = b.vstack(0.0, &[t, sp]);
    let f = b.run(v);
    // Its frame alone is extended to the top edge, as before.
    assert_eq!(f[t], r(185.0, 0.0, 30.0, 70.0));
    assert_eq!(f[sp].y, 70.0);
}

#[test]
fn root_ignoring_the_safe_area_gets_the_screen() {
    let mut b = B::new();
    let color = b.node(Kind::Flexible, &[]);
    b.tree.nodes[color].ignores_safe_area = Edges::ALL;
    let f = b.run(color);
    assert_eq!(f[color], r(0.0, 0.0, 400.0, 800.0));
}

#[test]
fn baseline_alignment_in_hstack() {
    let mut b = B::new();
    let big = b.fixed(40.0, 40.0);
    b.m.leaves.insert(big, Leaf::Text(4));
    let small = b.text(2);
    // Make the first child taller: two lines.
    let fr = b.node(
        Kind::Frame {
            width: Some(20.0),
            height: None,
            alignment: Alignment::CENTER,
        },
        &[big],
    );
    let h = b.node(
        Kind::Stack {
            axis: Axis::Horizontal,
            alignment: Alignment::new(HAlign::Center, VAlign::LastBaseline),
            spacing: Some(0.0),
        },
        &[fr, small],
    );
    let f = b.run(h);
    // `big` wraps on two lines (40 pt tall, last baseline 36); `small` is one line (baseline
    // 16): its top is 20 pt lower.
    assert_eq!(f[big].height, 40.0);
    assert_eq!(f[small].y - f[big].y, 20.0);
}

#[test]
fn aspect_ratio_fit_and_fill() {
    let mut b = B::new();
    let shape = b.node(Kind::Flexible, &[]);
    let ar = b.node(
        Kind::AspectRatio {
            ratio: Some(2.0),
            fill: false,
        },
        &[shape],
    );
    let f = b.run(ar);
    assert_eq!(f[ar].size(), Size::new(400.0, 200.0));

    let mut b = B::new();
    let shape = b.node(Kind::Flexible, &[]);
    let ar = b.node(
        Kind::AspectRatio {
            ratio: Some(2.0),
            fill: true,
        },
        &[shape],
    );
    let f = b.run(ar);
    assert_eq!(f[ar].size(), Size::new(1440.0, 720.0));
}

#[test]
fn a_vertical_scroll_view_takes_the_height_and_hugs_the_width() {
    let mut b = B::new();
    let items: Vec<NodeId> = (0..60).map(|_| b.fixed(100.0, 30.0)).collect();
    let v = b.vstack(0.0, &items);
    let s = b.node(
        Kind::Scroll {
            horizontal: false,
            vertical: true,
            offset: (0.0, 0.0),
            anchor: (0.0, 0.0),
        },
        &[v],
    );
    let f = b.run(s);
    assert_eq!(f[s], r(150.0, 50.0, 100.0, 720.0));
    assert_eq!(f[v].height, 1800.0);
    assert_eq!(f[v].y, 50.0);
}

#[test]
fn horizontal_scroll_view_is_as_tall_as_its_content() {
    let mut b = B::new();
    let items: Vec<NodeId> = (0..10).map(|_| b.fixed(80.0, 60.0)).collect();
    let h = b.hstack(0.0, &items);
    let s = b.node(
        Kind::Scroll {
            horizontal: true,
            vertical: false,
            offset: (0.0, 0.0),
            anchor: (0.0, 0.0),
        },
        &[h],
    );
    let f = b.run(s);
    assert_eq!(f[s].width, 400.0);
    assert_eq!(f[s].height, 60.0);
    assert_eq!(f[h].width, 800.0);
}

#[test]
fn lazy_grid_in_a_horizontal_scroll_view_fills_the_offered_height() {
    let mut b = B::new();
    let g = lazy_hgrid(&mut b, 6);
    let s = hscroll(&mut b, g);
    let f = b.run(s);
    // The scroll view and the grid take the whole safe area; the rows are centred.
    assert_eq!(f[s], r(0.0, 50.0, 400.0, 720.0));
    assert_eq!(f[g].height, 720.0);
    let first = b.tree.nodes[g].children[0];
    assert_eq!(f[first].y, 50.0 + (720.0 - 70.0) / 2.0);
}

#[test]
fn horizontal_scroll_views_are_served_first() {
    // L25 / L31 (iOS 18 Simulator): a horizontal scroll view whose lazy grid fills any height
    // is offered an equal share of the whole stack wherever it sits.
    let mut b = B::new();
    let a = b.fixed(100.0, 60.0);
    let c = b.fixed(100.0, 40.0);
    let g = lazy_hgrid(&mut b, 4);
    let s = hscroll(&mut b, g);
    let v = b.vstack(0.0, &[a, c, s]);
    let f = b.run(v);
    assert_eq!(f[s].height, 240.0);
    assert_eq!(f[v].height, 340.0);
    // First in the stack: still a third (L31 "Scroll first").
    let mut b = B::new();
    let g = lazy_hgrid(&mut b, 4);
    let s = hscroll(&mut b, g);
    let a = b.fixed(100.0, 60.0);
    let c = b.fixed(100.0, 40.0);
    let v = b.vstack(0.0, &[s, a, c]);
    let f = b.run(v);
    assert_eq!(f[s].height, 240.0);
    // Two of them before an inflexible view: a third each (L31 "Ties").
    let mut b = B::new();
    let g1 = lazy_hgrid(&mut b, 4);
    let s1 = hscroll(&mut b, g1);
    let g2 = lazy_hgrid(&mut b, 4);
    let s2 = hscroll(&mut b, g2);
    let t = b.fixed(100.0, 20.0);
    let v = b.vstack(0.0, &[s1, s2, t]);
    let f = b.run(v);
    assert_eq!((f[s1].height, f[s2].height), (240.0, 240.0));
    // With a greedy color: half each (L31 "Color and scroll").
    let mut b = B::new();
    let color = b.flexible();
    let g = lazy_hgrid(&mut b, 4);
    let s = hscroll(&mut b, g);
    let v = b.vstack(0.0, &[color, s]);
    let f = b.run(v);
    assert_eq!((f[color].height, f[s].height), (360.0, 360.0));
}

#[test]
fn lazy_stacks_are_whole_points_long() {
    let mut b = B::new();
    let t = b.fixed(36.0, 20.33);
    let s = b.node(
        Kind::Stack {
            axis: Axis::Vertical,
            alignment: Alignment::new(HAlign::Leading, VAlign::Center),
            spacing: None,
        },
        &[t],
    );
    b.tree.nodes[s].fill = Some(CrossFill {
        horizontal: true,
        vertical: false,
        alignment: Alignment::new(HAlign::Leading, VAlign::Center),
    });
    let v = b.vstack(0.0, &[s]);
    let f = b.run(v);
    assert_eq!(f[s].height, 21.0);
    assert_eq!(f[t].y, f[s].y, "content at the start");
}

#[test]
fn lazy_stack_fills_its_cross_axis() {
    let mut b = B::new();
    let t = b.text(4);
    let s = b.node(
        Kind::Stack {
            axis: Axis::Vertical,
            alignment: Alignment::new(HAlign::Leading, VAlign::Center),
            spacing: None,
        },
        &[t],
    );
    b.tree.nodes[s].fill = Some(CrossFill {
        horizontal: true,
        vertical: false,
        alignment: Alignment::new(HAlign::Leading, VAlign::Center),
    });
    let f = b.run(s);
    assert_eq!(f[s].width, 400.0);
    assert_eq!(f[s].height, 20.0);
    assert_eq!(f[t].x, 0.0);
}

#[test]
fn eager_grid_sizes_columns_by_their_widest_cell() {
    let mut b = B::new();
    let (a0, a1) = (b.text(3), b.text(8));
    let (c0, c1) = (b.text(10), b.text(2));
    let row0 = b.node(Kind::GridRow { alignment: None }, &[a0, a1]);
    let row1 = b.node(Kind::GridRow { alignment: None }, &[c0, c1]);
    let span = b.text(5);
    let divider = b.flexible();
    b.tree.nodes[divider].cell = Some(GridCell {
        unsized_horizontal: true,
        ..GridCell::default()
    });
    let g = b.node(
        Kind::EagerGrid {
            alignment: Alignment::new(HAlign::Leading, VAlign::Center),
            horizontal_spacing: Some(10.0),
            vertical_spacing: Some(4.0),
        },
        &[row0, divider, row1, span],
    );
    let fr = b.node(
        Kind::FixedSize {
            horizontal: false,
            vertical: true,
        },
        &[g],
    );
    let f = b.run(fr);
    // Columns 100 and 80 wide, 10 apart; the unsized divider spans them without widening.
    assert_eq!(f[g].width, 190.0);
    assert_eq!(f[divider].width, 190.0);
    assert_eq!(f[row1].y - f[row0].y, 20.0 + 4.0 + f[divider].height + 4.0);
    assert_eq!(f[a1].x - f[g].x, 110.0);
    assert_eq!(f[c1].x - f[g].x, 110.0);
    // A view outside a row spans every column.
    assert_eq!(f[span].x, f[g].x);
}

#[test]
fn eager_grid_column_alignment_and_spanning_cells() {
    let mut b = B::new();
    let (a0, a1) = (b.text(10), b.text(2));
    b.tree.nodes[a1].cell = Some(GridCell {
        column_alignment: Some(HAlign::Trailing),
        ..GridCell::default()
    });
    let (c0, c1) = (b.text(3), b.text(6));
    let wide = b.text(4);
    b.tree.nodes[wide].cell = Some(GridCell {
        columns: 2,
        ..GridCell::default()
    });
    let row0 = b.node(Kind::GridRow { alignment: None }, &[a0, a1]);
    let row1 = b.node(Kind::GridRow { alignment: None }, &[c0, c1]);
    let row2 = b.node(Kind::GridRow { alignment: None }, &[wide]);
    let g = b.node(
        Kind::EagerGrid {
            alignment: Alignment::CENTER,
            horizontal_spacing: Some(10.0),
            vertical_spacing: Some(0.0),
        },
        &[row0, row1, row2],
    );
    let fr = b.node(
        Kind::FixedSize {
            horizontal: true,
            vertical: true,
        },
        &[g],
    );
    let f = b.run(fr);
    assert_eq!(f[g].width, 100.0 + 10.0 + 60.0);
    // Trailing column: the 20 pt text ends at the column's edge.
    assert_eq!(f[a1].max_x(), f[g].max_x());
    assert_eq!(f[c1].max_x(), f[g].max_x());
    // Spanning both columns, centred in them.
    assert_eq!(f[wide].x - f[g].x, (170.0 - 40.0) / 2.0);
}

#[test]
fn view_that_fits_shows_the_first_child_that_fits() {
    let mut b = B::new();
    let long = b.text(50);
    let short = b.text(10);
    let v = b.node(
        Kind::FirstFit {
            horizontal: true,
            vertical: false,
        },
        &[long, short],
    );
    let fr = b.node(
        Kind::Frame {
            width: Some(200.0),
            height: None,
            alignment: Alignment::CENTER,
        },
        &[v],
    );
    let screen = Screen {
        size: Size::new(400.0, 800.0),
        safe_area: Rect::new(0.0, 50.0, 400.0, 720.0),
        scale: 2.0,
    };
    let laid = layout_detailed(&b.tree, fr, &screen, &mut b.m);
    assert_eq!(laid.choices, vec![(v, short)]);
    assert_eq!(laid.frames[v].width, 100.0);
    assert_eq!(laid.frames[long], Rect::default());
    // None fits: the last child.
    let mut b = B::new();
    let a = b.fixed(500.0, 10.0);
    let c = b.fixed(450.0, 10.0);
    let v = b.node(
        Kind::FirstFit {
            horizontal: true,
            vertical: true,
        },
        &[a, c],
    );
    let laid = layout_detailed(&b.tree, v, &screen, &mut b.m);
    assert_eq!(laid.choices, vec![(v, c)]);
}

#[test]
fn custom_layout_asks_for_subview_sizes_and_places_them() {
    let mut b = B::new();
    let a = b.fixed(40.0, 20.0);
    let c = b.fixed(60.0, 30.0);
    let last = b.fixed(10.0, 10.0);
    let l = b.node(Kind::Custom, &[a, c, last]);
    b.m.rows.insert(l, 3);
    let f = b.run(l);
    assert_eq!(f[l].size(), Size::new(120.0, 30.0));
    assert_eq!(f[a].x, f[l].x);
    assert_eq!(f[c].x, f[l].x + 45.0);
    // Unplaced: centred.
    assert_eq!(f[last].x, f[l].x + 55.0);
    assert_eq!(f[last].y, f[l].y + 10.0);
    assert!(b.m.custom_calls > 3);
    // Without an answer from the host, a custom layout is a ZStack.
    let mut b = B::new();
    let a = b.fixed(40.0, 20.0);
    let l = b.node(Kind::Custom, &[a]);
    let f = b.run(l);
    assert_eq!(f[l].size(), Size::new(40.0, 20.0));
}

#[test]
fn position_centres_the_child_on_the_point() {
    let mut b = B::new();
    let a = b.fixed(40.0, 20.0);
    let p = b.node(Kind::Position { x: 100.0, y: 50.0 }, &[a]);
    let f = b.run(p);
    assert_eq!(f[p], r(0.0, 50.0, 400.0, 720.0));
    assert_eq!(f[a], r(80.0, 90.0, 40.0, 20.0));
}

#[test]
fn scroll_offset_moves_the_content_and_is_clamped() {
    let mut b = B::new();
    let items: Vec<NodeId> = (0..60).map(|_| b.fixed(100.0, 30.0)).collect();
    let v = b.vstack(0.0, &items);
    let s = b.node(
        Kind::Scroll {
            horizontal: false,
            vertical: true,
            offset: (40.0, 300.0),
            anchor: (0.0, 0.0),
        },
        &[v],
    );
    let f = b.run(s);
    assert_eq!(f[v].y, 50.0 - 300.0);
    // Not scrollable horizontally: the offset is ignored on that axis.
    assert_eq!(f[v].x, 150.0);
    let mut b = B::new();
    let items: Vec<NodeId> = (0..60).map(|_| b.fixed(100.0, 30.0)).collect();
    let v = b.vstack(0.0, &items);
    let s = b.node(
        Kind::Scroll {
            horizontal: false,
            vertical: true,
            offset: (0.0, 1e9),
            anchor: (0.0, 0.0),
        },
        &[v],
    );
    let f = b.run(s);
    // 1800 of content in a 720 viewport: at most 1080.
    assert_eq!(f[v].y, 50.0 - 1080.0);
}

#[test]
fn adaptive_grid_fits_as_many_columns_as_possible() {
    let mut b = B::new();
    let cells: Vec<NodeId> = (0..5).map(|_| b.flexible()).collect();
    let spec = b.tree.grids.len();
    b.tree.grids.push(GridSpec {
        tracks: vec![Track {
            size: TrackSize::Adaptive {
                min: 150.0,
                max: f32::INFINITY,
            },
            spacing: Some(16.0),
        }],
        vertical: true,
        spacing: Some(16.0),
        alignment: Alignment::CENTER,
    });
    let g = b.node(Kind::Grid { spec }, &cells);
    let fr = b.node(
        Kind::FixedSize {
            horizontal: false,
            vertical: true,
        },
        &[g],
    );
    let f = b.run(fr);
    // 400 pt: two columns of (400 - 16) / 2 = 192.
    assert_eq!(f[g].width, 400.0);
    assert_eq!(f[cells[0]].width, 192.0);
    assert_eq!(f[cells[1]].x, 208.0);
    assert_eq!(f[cells[2]].x, 0.0);
    // Flexible cells answer the default height for a nil proposal: three lines of 10.
    assert_eq!(f[cells[2]].y - f[cells[0]].y, 26.0);
    assert_eq!(f[g].height, 3.0 * 10.0 + 2.0 * 16.0);
}

#[test]
fn grid_mixes_fixed_and_flexible_tracks() {
    let tracks = [
        Track {
            size: TrackSize::Fixed(50.0),
            spacing: Some(10.0),
        },
        Track {
            size: TrackSize::Flexible {
                min: 10.0,
                max: 100.0,
            },
            spacing: Some(10.0),
        },
        Track {
            size: TrackSize::Flexible {
                min: 10.0,
                max: f32::INFINITY,
            },
            spacing: None,
        },
    ];
    let t = resolve_tracks(&tracks, Some(400.0));
    assert_eq!(t[0], (50.0, 10.0));
    assert_eq!(t[1], (100.0, 10.0));
    assert_eq!(t[2], (230.0, 0.0));
    // Unspecified width: minimums.
    let t = resolve_tracks(&tracks, None);
    assert_eq!(t[1].0, 10.0);
}

#[test]
fn frames_are_rounded_to_pixels() {
    let mut b = B::new();
    let t = b.fixed(10.3, 10.3);
    let f = b.run(t);
    assert_eq!(f[t].width * 2.0, (f[t].width * 2.0).round());
    assert_eq!(f[t].x * 2.0, (f[t].x * 2.0).round());
}

#[test]
fn a_separator_is_one_pixel_thick_wherever_its_row_ends() {
    for step in 0..40u8 {
        let mut b = B::new();
        let row = b.fixed(100.0, 20.0 + f32::from(step) * 0.05);
        let line = b.node(Kind::Divider, &[]);
        let kind = Kind::RowSeparator {
            text: None,
            leading: 10.0,
            trailing: 0.0,
        };
        let lined = b.node(kind, &[row, line]);
        let f = b.run(lined);
        assert_eq!(f[line].height, 0.5, "{step}");
        assert!((f[line].max_y() - f[lined].max_y()).abs() < 0.001, "{step}");
    }
}

#[test]
fn hostile_values_never_produce_nan_or_negative_frames() {
    let mut b = B::new();
    let t = b.text(3);
    let fr = b.node(
        Kind::Frame {
            width: Some(f32::NAN),
            height: Some(-5.0),
            alignment: Alignment::CENTER,
        },
        &[t],
    );
    let p = b.node(Kind::Padding(Insets::all(f32::INFINITY)), &[fr]);
    let o = b.node(
        Kind::Offset {
            x: f32::NAN,
            y: f32::INFINITY,
        },
        &[p],
    );
    let sp = b.node(
        Kind::Spacer {
            min_length: Some(-3.0),
        },
        &[],
    );
    let h = b.hstack(f32::NAN, &[o, sp]);
    let f = b.run(h);
    for rect in f {
        for v in [rect.x, rect.y, rect.width, rect.height] {
            assert!(v.is_finite(), "{rect:?}");
        }
        assert!(rect.width >= 0.0 && rect.height >= 0.0, "{rect:?}");
    }
}

#[test]
fn deep_trees_do_not_overflow() {
    let mut b = B::new();
    let mut cur = b.text(3);
    for _ in 0..2_000 {
        cur = b.node(Kind::Padding(Insets::all(0.0)), &[cur]);
    }
    let f = on_big_stack(move || b.run(cur));
    assert_eq!(f.len(), 2_001);
}

fn on_big_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn_scoped(s, f)
            .unwrap()
            .join()
            .unwrap()
    })
}
