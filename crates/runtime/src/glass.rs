//! Liquid Glass (iOS 26, ADR-0022) as flat paint: a translucent fill, tinted on request, a
//! hairline rim and a soft shadow. Nothing behind the glass is blurred or refracted: the
//! engine stays deterministic and CPU-cheap, and what matters for previews (frames, shapes,
//! contrast of the content) is kept.

use swiftpeek_render::Color;

use swiftpeek_interp::Value;

use crate::build::{Builder, Env};
use crate::style::Scheme;
use crate::tree::{Draw, Fill, NodeId, ShapeKind, ViewNode};
use swiftpeek_layout::{Alignment, FlexFrame, Insets, Kind, VAlign};

/// The kind of glass (`Glass.regular`, `.clear`, `.identity`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum GlassKind {
    /// The default, frosted material.
    #[default]
    Regular,
    /// The more transparent variant.
    Clear,
    /// No glass at all.
    Identity,
}

impl Builder<'_> {
    /// A glass shape that fills its frame: `kind`, optionally tinted (a prominent glass
    /// button, `Glass.tint(_:)`).
    pub(crate) fn glass_node(
        &mut self,
        shape: ShapeKind,
        kind: GlassKind,
        tint: Option<Color>,
        env: &Env,
        path: &str,
    ) -> NodeId {
        let g = self.theme.glass;
        let dark = env.scheme == Scheme::Dark;
        let base = match (kind, dark) {
            (GlassKind::Identity, _) => Color::CLEAR,
            (GlassKind::Clear, false) => g.clear_light,
            (GlassKind::Clear, true) => g.clear_dark,
            (GlassKind::Regular, false) => g.fill_light,
            (GlassKind::Regular, true) => g.fill_dark,
        };
        let fill = match tint {
            Some(t) if kind != GlassKind::Identity => t.with_opacity(g.tint_opacity),
            _ => base,
        };
        let rim = if dark { g.rim_dark } else { g.rim_light };
        let stroke = (kind != GlassKind::Identity && g.rim_width > 0.0).then_some((
            Fill::Color(rim),
            g.rim_width,
            true,
        ));
        let mut n = ViewNode::new(
            format!("{path}:Glass"),
            "Glass",
            Kind::Flexible,
            Draw::Shape {
                shape,
                fill: Some(Fill::Color(fill)),
                stroke,
                style: None,
            },
        );
        if let ShapeKind::RoundedRect { radius, .. } = shape {
            n.props
                .push(("cornerRadius".to_owned(), crate::tree::num(radius)));
        }
        let glass = self.push(n);
        if kind == GlassKind::Identity || g.shadow.a <= 0.0 {
            return glass;
        }
        self.wrap(
            glass,
            ".shadow",
            Kind::Passthrough,
            Draw::Shadow {
                color: g.shadow,
                radius: g.shadow_radius,
                x: 0.0,
                y: g.shadow_y,
            },
        )
    }

    /// The kind and tint of a `Glass` value (`.regular`, `.clear.tint(.blue)`,
    /// `.regular.interactive()`); `.regular` when absent or unknown.
    pub(crate) fn glass_of(&mut self, v: Option<&Value>, env: &Env) -> (GlassKind, Option<Color>) {
        let mut kind = GlassKind::Regular;
        let mut tint = None;
        let mut cur = v.cloned();
        // Walk the chain of modifiers down to the static member (bounded by its length).
        for _ in 0..8 {
            let Some(Value::Native(n)) = cur else { break };
            match &*n.member {
                "regular" => kind = GlassKind::Regular,
                "clear" => kind = GlassKind::Clear,
                "identity" => kind = GlassKind::Identity,
                // The outermost tint wins (`.tint(.red).tint(.blue)` is blue).
                "tint" if tint.is_none() => {
                    tint = n
                        .args
                        .first()
                        .and_then(|(_, c)| self.color_of(&c.clone(), env));
                }
                _ => {}
            }
            cur = n.recv.clone();
        }
        (kind, tint)
    }

    /// `content` on a glass shape: `.glassEffect(_:in:)` and the glass button styles.
    pub(crate) fn on_glass(
        &mut self,
        content: NodeId,
        shape: ShapeKind,
        kind: GlassKind,
        tint: Option<Color>,
        env: &Env,
    ) -> NodeId {
        let path = format!("{}|glass", self.node_id(content));
        let glass = self.glass_node(shape, kind, tint, env, &path);
        let w = self.wrap(
            content,
            ".glassEffect",
            Kind::Background {
                alignment: Alignment::CENTER,
            },
            Draw::None,
        );
        self.add_child(w, glass);
        w
    }
}

impl Builder<'_> {
    /// Whether the subtree of `id` draws symbols and no text (an icon-only bar item gets a
    /// glass circle, a titled one a capsule).
    pub(crate) fn is_symbol_only(&self, id: NodeId) -> bool {
        let mut stack = vec![id];
        let mut symbol = false;
        let mut steps = 0;
        while let Some(n) = stack.pop() {
            steps += 1;
            if steps > 256 {
                return false;
            }
            let Some(node) = self.tree.get(n) else {
                continue;
            };
            match node.draw {
                Draw::Text(_) => return false,
                Draw::Symbol { .. } => symbol = true,
                _ => {}
            }
            stack.extend(node.children.iter().copied());
        }
        symbol
    }

    /// An iOS 26 bar item on glass: a `height` circle around an icon, else a capsule
    /// `height` high, `inset` larger than the item on each side (a bar button's frame is
    /// already padded around its label).
    pub(crate) fn glass_bar_item(
        &mut self,
        item: NodeId,
        height: f32,
        inset: f32,
        env: &Env,
    ) -> NodeId {
        let (content, shape) = if self.is_symbol_only(item) {
            let framed = self.wrap(
                item,
                ".frame",
                Kind::Frame {
                    width: Some(height),
                    height: Some(height),
                    alignment: Alignment::CENTER,
                },
                Draw::None,
            );
            (framed, ShapeKind::Circle)
        } else {
            let padded = self.padded(item, Insets::new(0.0, inset, 0.0, inset));
            let framed = self.wrap(
                padded,
                ".frame",
                Kind::FlexFrame(FlexFrame {
                    min_width: Some(height),
                    min_height: Some(height),
                    max_height: Some(height),
                    alignment: Alignment::CENTER,
                    ..FlexFrame::default()
                }),
                Draw::None,
            );
            (framed, ShapeKind::Capsule)
        };
        self.on_glass(content, shape, GlassKind::Regular, None, env)
    }

    /// The views of one `ToolbarItemGroup` on a single iOS 26 glass capsule, `height` high:
    /// icons in square cells as high as a button frame, titled items side by side, the
    /// group `inset` from the capsule's ends. A single view gets its own glass
    /// ([`Self::glass_bar_item`]).
    pub(crate) fn glass_bar_group(
        &mut self,
        items: Vec<NodeId>,
        height: f32,
        inset: f32,
        env: &Env,
        path: &str,
    ) -> NodeId {
        if items.len() == 1
            && let Some(&only) = items.first()
        {
            return self.glass_bar_item(only, height, inset, env);
        }
        let cell = (height - 2.0 * inset).max(0.0);
        let mut cells = Vec::with_capacity(items.len());
        for item in items {
            cells.push(if self.is_symbol_only(item) {
                self.sized(item, Some(cell + inset), Some(cell))
            } else {
                item
            });
        }
        let row = self.hstack(path, cells, Some(0.0), VAlign::Center);
        let padded = self.padded(row, Insets::new(0.0, inset, 0.0, inset));
        let framed = self.wrap(
            padded,
            ".frame",
            Kind::FlexFrame(FlexFrame {
                min_width: Some(height),
                min_height: Some(height),
                max_height: Some(height),
                alignment: Alignment::CENTER,
                ..FlexFrame::default()
            }),
            Draw::None,
        );
        self.on_glass(framed, ShapeKind::Capsule, GlassKind::Regular, None, env)
    }
}
