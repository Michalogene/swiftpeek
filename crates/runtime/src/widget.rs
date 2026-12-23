//! Widget previews (ADR-0034): the view of a widget in a container of its family's size, with
//! its content margins and its container background, centered on the screen as in Xcode's
//! canvas.

use swiftpeek_interp::Value;
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Alignment, FlexFrame, Insets, Kind};

use crate::build::{Builder, Env, member_name};
use crate::tree::{Draw, Fill, NodeId, ShapeKind, ViewNode};

/// Corner radius of a widget on the Home Screen. **Estimated**.
const RADIUS: f32 = 22.0;
/// The default content margins of a widget (WidgetKit, iOS 17).
const MARGIN: f32 = 16.0;

/// The sizes of the Home Screen families by portrait screen width: small and medium height,
/// medium width, large height (Human Interface Guidelines, Widgets; the width of the 402 and
/// 440 pt screens is not listed there and takes the nearest smaller one).
const SIZES: [(f32, f32, f32, f32); 7] = [
    (430.0, 170.0, 364.0, 382.0),
    (414.0, 169.0, 360.0, 379.0),
    (390.0, 158.0, 338.0, 354.0),
    (375.0, 155.0, 329.0, 345.0),
    (360.0, 155.0, 329.0, 345.0),
    (320.0, 141.0, 292.0, 311.0),
    (0.0, 141.0, 292.0, 311.0),
];

/// The size of `family` on a screen `width` points wide, and whether it is on the Home Screen.
fn family_size(family: &str, width: f32) -> (f32, Option<f32>, bool) {
    let (_, small, medium, large) = SIZES
        .iter()
        .copied()
        .find(|s| width >= s.0)
        .unwrap_or((0.0, 141.0, 292.0, 311.0));
    match family {
        "systemSmall" => (small, Some(small), true),
        "systemLarge" => (medium, Some(large), true),
        // An iPad family: as wide as the screen allows.
        "systemExtraLarge" => (medium, Some(large), true),
        "accessoryCircular" | "accessoryCorner" => (72.0, Some(72.0), false),
        "accessoryRectangular" => (160.0, Some(72.0), false),
        "accessoryInline" => (234.0, Some(26.0), false),
        // A Live Activity on the Lock Screen: as high as its content.
        "activity" => (width - 28.0, None, true),
        _ => (medium, Some(small), true),
    }
}

impl Builder<'_> {
    /// `_WidgetContainer(family:margins:content:)`, and a view with
    /// `.previewContext(WidgetPreviewContext(family:))`.
    pub(crate) fn widget_container(
        &mut self,
        n: &NativeValue,
        content: &Value,
        env: &Env,
        p: &str,
    ) -> NodeId {
        let family = match n.arg("family") {
            Some(Value::Str(s)) => s.to_string(),
            f => member_name(f).unwrap_or_else(|| "systemMedium".to_owned()),
        };
        let margins = !matches!(n.arg("margins"), Some(Value::Bool(false)));
        let screen = self.screen.size;
        let (width, height, home) = family_size(&family, screen.width.min(screen.height));
        let mut e = env.clone();
        if let Some(f) = n.arg("family").filter(|f| matches!(f, Value::Native(_))) {
            let f = f.clone();
            self.set_value(&mut e, "widgetFamily", f);
        }
        let outer = self.widget_background.replace(None);
        let outer_env = self.interp.set_environment(e.values.clone());
        let kids = self.build_arg(content, &e, &format!("{p}/content"));
        self.interp.set_environment(outer_env);
        let background = std::mem::replace(&mut self.widget_background, outer).flatten();
        let content = match self.vstack_or_single(&format!("{p}/views"), kids).first() {
            Some(&c) => c,
            None => self.push(ViewNode::new(
                format!("{p}/empty"),
                "EmptyView",
                Kind::Passthrough,
                Draw::None,
            )),
        };
        let m = if margins && home { MARGIN } else { 0.0 };
        let padded = self.padded(content, Insets::new(m, m, m, m));
        let framed = self.wrap(
            padded,
            ".frame",
            Kind::FlexFrame(FlexFrame {
                min_width: Some(width),
                max_width: Some(width),
                min_height: height,
                max_height: height,
                alignment: Alignment::CENTER,
                ..FlexFrame::default()
            }),
            Draw::None,
        );
        let mut out = framed;
        if let Some(b) = background.filter(|_| home) {
            let w = self.wrap(
                out,
                ".containerBackground",
                Kind::Background {
                    alignment: Alignment::CENTER,
                },
                Draw::None,
            );
            self.add_child(w, b);
            out = w;
        }
        if home {
            let shape = ShapeKind::RoundedRect {
                radius: RADIUS,
                continuous: true,
            };
            let fill = Fill::Color(env.color("secondarySystemGroupedBackground"));
            out = self.behind(out, shape, fill, "WidgetBackground");
            out = self.wrap(out, "Widget", Kind::Passthrough, Draw::Clip(shape));
        }
        self.prop(out, "family", family);
        // The canvas around it.
        let area = self.wrap(
            out,
            "WidgetCanvas",
            Kind::FlexFrame(FlexFrame {
                max_width: Some(f32::INFINITY),
                max_height: Some(f32::INFINITY),
                alignment: Alignment::CENTER,
                ..FlexFrame::default()
            }),
            Draw::None,
        );
        if home {
            let canvas = Fill::Color(env.color("systemGroupedBackground"));
            self.behind_extended(
                area,
                canvas,
                swiftpeek_layout::Edges::ALL,
                "CanvasBackground",
            )
        } else {
            area
        }
    }

    /// `.containerBackground(for:alignment:content:)`, `.containerBackground(_:for:)`: the
    /// background of the widget, or of the navigation screen around.
    pub(crate) fn container_background(
        &mut self,
        n: &NativeValue,
        base: &Value,
        env: &Env,
        path: &str,
    ) -> Vec<NodeId> {
        let kids = self.build(base, env, path);
        let placement = member_name(n.arg("container")).unwrap_or_default();
        if placement == "widget" {
            if matches!(self.widget_background, Some(None)) {
                let node = if let Some(content) = n.arg("content").cloned() {
                    let nodes =
                        self.build_arg(&content, env, &format!("{path}|containerBackground"));
                    self.vstack_or_single(&format!("{path}|containerBackgrounds"), nodes)
                        .first()
                        .copied()
                } else {
                    n.arg("style")
                        .cloned()
                        .and_then(|s| self.fill_of(&s, env))
                        .map(|f| {
                            let id = format!("{path}|containerBackground");
                            self.shape_node(ShapeKind::Rect, Some(f), &id, "Rectangle")
                        })
                };
                self.widget_background = Some(node);
            }
            return kids;
        }
        let Some(fill) = n.arg("style").cloned().and_then(|s| self.fill_of(&s, env)) else {
            return kids;
        };
        let edges = swiftpeek_layout::Edges::ALL;
        kids.into_iter()
            .map(|k| self.behind_extended(k, fill.clone(), edges, "ContainerBackground"))
            .collect()
    }
}
