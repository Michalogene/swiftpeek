//! Layout tests: each case builds a small tree, lays it out on a 400 × 800 pt screen (safe
//! area inset 50 pt at the top and 30 pt at the bottom) and checks frames.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::float_cmp)]

use super::*;

/// Leaves are fake "text": `chars` glyphs of 10 × 20 pt that wrap at the proposed width.
struct FakeText {
    leaves: HashMap<NodeId, Leaf>,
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
fn scroll_view_proposes_nil_and_takes_the_proposal() {
    let mut b = B::new();
    let items: Vec<NodeId> = (0..60).map(|_| b.fixed(100.0, 30.0)).collect();
    let v = b.vstack(0.0, &items);
    let s = b.node(
        Kind::Scroll {
            horizontal: false,
            vertical: true,
            offset: (0.0, 0.0),
        },
        &[v],
    );
    let f = b.run(s);
    assert_eq!(f[s], r(0.0, 50.0, 400.0, 720.0));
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
        },
        &[h],
    );
    let f = b.run(s);
    assert_eq!(f[s].width, 400.0);
    assert_eq!(f[s].height, 60.0);
    assert_eq!(f[h].width, 800.0);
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
