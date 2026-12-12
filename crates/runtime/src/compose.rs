//! Small constructors the controls, lists and bars are composed from: stacks, spacers,
//! padding, frames and shape backgrounds, all as ordinary view nodes so they lay out with the
//! SwiftUI rules and show up in snapshots like hand-written SwiftUI would.

use swiftpeek_layout::{Alignment, Axis, Edges, FlexFrame, HAlign, Insets, Kind, Size, VAlign};

use crate::build::{Builder, Env};
use crate::style::{FontBase, FontDesc};
use crate::tree::{Draw, Fill, NodeId, ShapeKind, ViewNode};
use swiftpeek_text::TextStyle;

impl Builder<'_> {
    /// `HStack(alignment: v, spacing:)`.
    pub(crate) fn hstack(
        &mut self,
        path: &str,
        children: Vec<NodeId>,
        spacing: Option<f32>,
        v: VAlign,
    ) -> NodeId {
        self.container(
            path,
            "HStack",
            Kind::Stack {
                axis: Axis::Horizontal,
                alignment: Alignment::new(HAlign::Center, v),
                spacing,
            },
            children,
        )
    }

    /// `VStack(alignment: h, spacing:)`.
    pub(crate) fn vstack(
        &mut self,
        path: &str,
        children: Vec<NodeId>,
        spacing: Option<f32>,
        h: HAlign,
    ) -> NodeId {
        self.container(
            path,
            "VStack",
            Kind::Stack {
                axis: Axis::Vertical,
                alignment: Alignment::new(h, VAlign::Center),
                spacing,
            },
            children,
        )
    }

    /// `Spacer()`.
    pub(crate) fn spacer(&mut self, path: &str) -> NodeId {
        self.push(ViewNode::new(
            format!("{path}/spacer"),
            "Spacer",
            Kind::Spacer { min_length: None },
            Draw::None,
        ))
    }

    /// `.padding(insets)`.
    pub(crate) fn padded(&mut self, child: NodeId, insets: Insets) -> NodeId {
        self.wrap(child, ".padding", Kind::Padding(insets), Draw::None)
    }

    /// `.frame(width:height:)`.
    pub(crate) fn sized(
        &mut self,
        child: NodeId,
        width: Option<f32>,
        height: Option<f32>,
    ) -> NodeId {
        self.wrap(
            child,
            ".frame",
            Kind::Frame {
                width,
                height,
                alignment: Alignment::CENTER,
            },
            Draw::None,
        )
    }

    /// `.frame(maxWidth: .infinity, alignment:)`.
    pub(crate) fn full_width(&mut self, child: NodeId, h: HAlign) -> NodeId {
        self.wrap(
            child,
            ".frame",
            Kind::FlexFrame(FlexFrame {
                max_width: Some(f32::INFINITY),
                alignment: Alignment::new(h, VAlign::Center),
                ..FlexFrame::default()
            }),
            Draw::None,
        )
    }

    /// `.background(fill, in: shape)`.
    pub(crate) fn behind(
        &mut self,
        child: NodeId,
        shape: ShapeKind,
        fill: Fill,
        name: &str,
    ) -> NodeId {
        let path = format!("{}|background", self.node_id(child));
        let bg = self.shape_node(shape, Some(fill), &path, name);
        let w = self.wrap(
            child,
            ".background",
            Kind::Background {
                alignment: Alignment::CENTER,
            },
            Draw::None,
        );
        self.add_child(w, bg);
        w
    }

    /// `.background(fill.ignoresSafeArea(edges))`: a rectangle that extends under the bars.
    pub(crate) fn behind_extended(
        &mut self,
        child: NodeId,
        fill: Fill,
        edges: Edges,
        name: &str,
    ) -> NodeId {
        let path = format!("{}|background", self.node_id(child));
        let bg = self.shape_node(ShapeKind::Rect, Some(fill), &path, name);
        if let Some(node) = self.tree.nodes.get_mut(bg) {
            node.ignores_safe_area = edges;
        }
        let w = self.wrap(
            child,
            ".background",
            Kind::Background {
                alignment: Alignment::CENTER,
            },
            Draw::None,
        );
        self.add_child(w, bg);
        w
    }

    /// `.overlay(alignment:) { decoration }`.
    pub(crate) fn overlaid(
        &mut self,
        child: NodeId,
        decoration: NodeId,
        alignment: Alignment,
    ) -> NodeId {
        let w = self.wrap(child, ".overlay", Kind::Overlay { alignment }, Draw::None);
        self.add_child(w, decoration);
        w
    }

    /// A leaf of a fixed size drawing `draw`.
    pub(crate) fn fixed_leaf(&mut self, path: &str, name: &str, size: Size, draw: Draw) -> NodeId {
        let mut n = ViewNode::new(path.to_owned(), name, Kind::Leaf, draw);
        n.intrinsic = Some(size);
        self.push(n)
    }

    /// A flexible-width drawing of a fixed height (slider, progress bar).
    pub(crate) fn bar_leaf(&mut self, path: &str, name: &str, height: f32, draw: Draw) -> NodeId {
        let n = self.push(ViewNode::new(path.to_owned(), name, Kind::Flexible, draw));
        self.wrap(
            n,
            ".frame",
            Kind::Frame {
                width: None,
                height: Some(height),
                alignment: Alignment::CENTER,
            },
            Draw::None,
        )
    }

    /// A text leaf in a text style (and weight), with a color.
    pub(crate) fn styled_text(
        &mut self,
        text: &str,
        env: &Env,
        path: &str,
        style: Option<TextStyle>,
        weight: Option<f32>,
        color: Option<Fill>,
    ) -> NodeId {
        let mut e = env.clone();
        if let Some(s) = style {
            e.font = FontDesc {
                base: Some(FontBase::Style(s)),
                weight,
                ..FontDesc::default()
            };
        } else if weight.is_some() {
            e.font.weight = weight;
        }
        if let Some(c) = color {
            e.foreground = Some(c);
        }
        self.text_node(text, &e, path)
    }

    /// The env with a font size (and weight) for a symbol drawn at that size.
    pub(crate) fn symbol_env(env: &Env, size: f32, weight: Option<f32>) -> Env {
        let mut e = env.clone();
        e.font = FontDesc {
            base: Some(FontBase::Size(size)),
            weight,
            ..FontDesc::default()
        };
        e.image_scale = 1.0;
        e
    }
}
