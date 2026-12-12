//! Registry views: the dispatch from a registry value to its node(s), plus text, images,
//! stacks, shapes, colors, scroll views and navigation links. Controls live in `controls.rs`,
//! lists in `list.rs`, system bars in `bars.rs`, all with the `ios18` metrics of `theme.rs`.

use swiftpeek_index::{Category, Severity};
use swiftpeek_interp::Value;
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Alignment, Axis, HAlign, Kind, Size, VAlign};
use swiftpeek_render::Color;

use std::rc::Rc;

use crate::build::{
    Builder, Deferred, Env, children_of, member_name, quote, stack_alignment, text_content,
};
use crate::interact::{Action, Dest};
use crate::style::{self, number};
use crate::tree::{Draw, Fill, NodeId, ShapeKind, ViewNode, num};

impl Builder<'_> {
    /// A registry value in view position.
    pub(crate) fn native_view(
        &mut self,
        n: &NativeValue,
        v: &Value,
        env: &Env,
        path: &str,
    ) -> Vec<NodeId> {
        let ty: &str = &n.ty;
        let member: &str = &n.member;
        let p = format!("{path}:{ty}");
        match (ty, member) {
            ("TupleView" | "_ConditionalContent", _) | ("ForEach", "array") => {
                let kids = children_of(n);
                self.children(&kids, env, path)
            }
            ("Text", _) => {
                let text = text_content(self.interp, n);
                vec![self.text_node(&text, env, path)]
            }
            ("ForEach", "init") => {
                let rows = self.rows(n, path);
                let mut out = Vec::new();
                for (row, rp) in rows {
                    out.extend(self.build(&row, env, &rp));
                }
                out
            }
            ("Group", _) | ("AnyView", _) => {
                let content = n.arg("content").or_else(|| n.arg("view")).cloned();
                match content {
                    Some(c) => self.build_arg(&c, env, &format!("{path}:Group")),
                    None => Vec::new(),
                }
            }
            ("EmptyView", _) => Vec::new(),
            ("VStack" | "LazyVStack", "init") => vec![self.stack(n, Axis::Vertical, env, &p, ty)],
            ("HStack" | "LazyHStack", "init") => {
                vec![self.stack(n, Axis::Horizontal, env, &p, ty)]
            }
            ("ZStack", "init") => {
                let alignment = n
                    .arg("alignment")
                    .and_then(style::alignment)
                    .unwrap_or_default();
                let kids = match n.arg("content").cloned() {
                    Some(c) => self.build_arg(&c, env, &p),
                    None => Vec::new(),
                };
                vec![self.container(&p, "ZStack", Kind::ZStack { alignment }, kids)]
            }
            ("Spacer", _) => {
                let min = n.arg("minLength").and_then(number);
                let mut node =
                    ViewNode::new(p, "Spacer", Kind::Spacer { min_length: min }, Draw::None);
                if let Some(m) = min {
                    node.props.push(("minLength".to_owned(), num(m)));
                }
                vec![self.push(node)]
            }
            ("Divider", _) => {
                let c = env.color("separator");
                vec![self.push(ViewNode::new(p, "Divider", Kind::Divider, Draw::Divider(c)))]
            }
            ("Image", _) => vec![self.image(n, env, path)],
            (
                "Rectangle"
                | "RoundedRectangle"
                | "Circle"
                | "Capsule"
                | "Ellipse"
                | "UnevenRoundedRectangle",
                _,
            ) => {
                let shape = style::shape(v).unwrap_or(ShapeKind::Rect);
                vec![self.shape_node(shape, Some(env.foreground_fill()), path, ty)]
            }
            (
                "Color" | "LinearGradient" | "RadialGradient" | "AngularGradient"
                | "EllipticalGradient" | "Material" | "AnyGradient",
                _,
            ) => {
                let fill = self.fill_of(v, env).unwrap_or(Fill::Color(Color::CLEAR));
                let id = self.shape_node(ShapeKind::Rect, Some(fill.clone()), path, ty);
                self.prop(id, "", fill.describe());
                vec![id]
            }
            ("Button", "init") => vec![self.button(n, env, &p, "Button")],
            ("Link" | "ShareLink" | "EditButton" | "PasteButton" | "RenameButton", _) => {
                vec![self.link_like(n, env, &p, ty)]
            }
            ("Menu", _) => vec![self.menu(n, env, &p)],
            ("Toggle", "init") => vec![self.toggle(n, env, &p)],
            ("Label", "init") => vec![self.label(n, env, &p)],
            ("List" | "Form", "init") => vec![self.list(n, env, &p, ty)],
            ("Section", "init") => {
                // Outside a list: header, content and footer stacked.
                let mut kids = Vec::new();
                for key in ["header", "title"] {
                    if let Some(h) = n.arg(key).cloned() {
                        kids.extend(self.section_part(&h, env, &format!("{p}/header")));
                    }
                }
                if let Some(c) = n.arg("content").cloned() {
                    kids.extend(self.build_arg(&c, env, &format!("{p}/content")));
                }
                if let Some(f) = n.arg("footer").cloned() {
                    kids.extend(self.section_part(&f, env, &format!("{p}/footer")));
                }
                self.vstack_or_single(&p, kids)
            }
            ("NavigationStack" | "NavigationView", "init") => vec![self.navigation(n, env, &p)],
            ("NavigationSplitView", _) => {
                let content = n.arg("detail").or_else(|| n.arg("sidebar")).cloned();
                match content {
                    Some(c) => self.build_arg(&c, env, &p),
                    None => Vec::new(),
                }
            }
            ("ScrollView", "init") => vec![self.scroll(n, env, &p)],
            ("ScrollViewReader", _) => {
                let proxy = Value::native("ScrollViewProxy", "init", None, Vec::new());
                match n.arg("content").cloned() {
                    Some(f) => {
                        let content = self.interp.call_closure(&f, vec![proxy]);
                        self.build(&content, env, &p)
                    }
                    None => Vec::new(),
                }
            }
            ("GeometryReader", "init") => {
                let node = self.push(ViewNode::new(
                    p.clone(),
                    "GeometryReader",
                    Kind::Geometry,
                    Draw::None,
                ));
                if let Some(c) = n.arg("content").cloned() {
                    self.deferred.push(Deferred {
                        node,
                        content: c,
                        env: env.clone(),
                        path: p,
                    });
                }
                vec![node]
            }
            ("NavigationLink", "init") => vec![self.navigation_link(n, env, &p)],
            ("TabView", "init") => vec![self.tab_view(n, env, &p)],
            ("Tab", _) => {
                // A `Tab` outside a `TabView`: its content.
                match n.arg("content").cloned() {
                    Some(c) => self.build_arg(&c, env, &p),
                    None => Vec::new(),
                }
            }
            ("Picker", "init") => self.picker(n, env, &p),
            ("Slider", "init") => vec![self.slider(n, env, &p)],
            ("Stepper", "init") => vec![self.stepper(n, env, &p)],
            ("ProgressView", "init") => vec![self.progress(n, env, &p)],
            ("Gauge", "init") => vec![self.gauge(n, env, &p)],
            ("DatePicker", "init") => vec![self.date_picker(n, env, &p)],
            ("ColorPicker", "init") => vec![self.color_picker(n, env, &p)],
            ("ContentUnavailableView", _) => vec![self.content_unavailable(n, env, &p)],
            ("TextEditor", "init") => vec![self.text_editor(n, env, &p)],
            ("DisclosureGroup", "init") => self.disclosure(n, env, &p),
            ("GroupBox", "init") => vec![self.group_box(n, env, &p)],
            ("ControlGroup", "init") => {
                let kids = match n.arg("content").cloned() {
                    Some(c) => self.build_arg(&c, env, &p),
                    None => Vec::new(),
                };
                vec![self.hstack(&p, kids, None, VAlign::Center)]
            }
            ("LazyVGrid", "init") => vec![self.grid(n, env, &p, true)],
            ("LazyHGrid", "init") => vec![self.grid(n, env, &p, false)],
            ("TextField" | "SecureField", "init") => {
                vec![self.text_field(n, env, &p, ty == "SecureField")]
            }
            ("LabeledContent", "init") => {
                let mut row = Vec::new();
                if let Some(Value::Str(t)) = n.arg("title") {
                    row.push(self.text_node(&t.clone(), env, &format!("{p}/title")));
                } else if let Some(l) = n.arg("label").cloned() {
                    row.extend(self.build_arg(&l, env, &format!("{p}/title")));
                }
                row.push(self.push(ViewNode::new(
                    format!("{p}/spacer"),
                    "Spacer",
                    Kind::Spacer { min_length: None },
                    Draw::None,
                )));
                let mut value_env = env.clone();
                value_env.foreground = Some(Fill::Color(env.color("secondaryLabel")));
                if let Some(Value::Str(s)) = n.arg("value") {
                    row.push(self.text_node(&s.clone(), &value_env, &format!("{p}/value")));
                } else if let (Some(input), Some(format)) = (n.arg("value"), n.arg("format")) {
                    let s = self.interp.format_value(input, format);
                    row.push(self.text_node(&s, &value_env, &format!("{p}/value")));
                } else if let Some(c) = n.arg("content").cloned() {
                    row.extend(self.build_arg(&c, &value_env, &format!("{p}/value")));
                }
                vec![self.container(
                    &p,
                    "LabeledContent",
                    Kind::Stack {
                        axis: Axis::Horizontal,
                        alignment: Alignment::new(HAlign::Center, VAlign::FirstBaseline),
                        spacing: None,
                    },
                    row,
                )]
            }
            _ => {
                if self.interp.is_view_value(v) {
                    self.diag(
                        "view.unsupported",
                        Severity::Info,
                        Category::Layout,
                        format!("`{ty}` is not rendered yet; it shows a placeholder."),
                    );
                    vec![self.placeholder(ty, env, path)]
                } else {
                    let text = self.interp.describe_value(v);
                    self.diag(
                        "view.not-a-view",
                        Severity::Warning,
                        Category::Layout,
                        format!("`{text}` is used as a view; it renders as a placeholder."),
                    );
                    vec![self.placeholder("Not a view", env, path)]
                }
            }
        }
    }

    fn stack(&mut self, n: &NativeValue, axis: Axis, env: &Env, p: &str, ty: &str) -> NodeId {
        let alignment = stack_alignment(n, axis);
        let spacing = n.arg("spacing").and_then(number);
        let kids = match n.arg("content").cloned() {
            Some(c) => self.build_arg(&c, env, p),
            None => Vec::new(),
        };
        let name = if ty.starts_with("Lazy") {
            ty.trim_start_matches("Lazy")
        } else {
            ty
        };
        let id = self.container(
            p,
            name,
            Kind::Stack {
                axis,
                alignment,
                spacing,
            },
            kids,
        );
        if let Some(s) = spacing {
            self.prop(id, "spacing", num(s));
        }
        id
    }

    fn image(&mut self, n: &NativeValue, env: &Env, path: &str) -> NodeId {
        if let Some(Value::Str(name)) = n.arg("systemName") {
            return self.symbol_node(&name.clone(), env, path, None);
        }
        let name = match n.arg("name") {
            Some(Value::Str(s)) => Some(s.to_string()),
            _ => None,
        };
        let Some(name) = name else {
            self.diag(
                "view.unsupported",
                Severity::Info,
                Category::Asset,
                "This `Image` initializer is not rendered yet (UIImage, CGImage…); it shows a placeholder.".to_owned(),
            );
            return self.placeholder("Image", env, path);
        };
        match self.assets.image(&name) {
            Some((image, scale)) => {
                let size = Size::new(image.width as f32 / scale, image.height as f32 / scale);
                let index = self.tree.images.len();
                self.tree.images.push(image);
                let mut node = ViewNode::new(
                    format!("{path}:Image"),
                    "Image",
                    Kind::Leaf,
                    Draw::Image { image: index },
                );
                node.intrinsic = Some(size);
                node.props.push((String::new(), quote(&name)));
                self.push(node)
            }
            None => {
                self.diag(
                    "asset.missing",
                    Severity::Warning,
                    Category::Asset,
                    format!("Image asset `{name}` was not found in the project's asset catalogs; it renders as a placeholder."),
                );
                self.placeholder(&name, env, path)
            }
        }
    }

    /// Controls that look like a plain button with a default label: `EditButton` ("Edit"),
    /// `ShareLink` ("Share" with its icon), `PasteButton`, `RenameButton`, `Link`.
    fn link_like(&mut self, n: &NativeValue, env: &Env, p: &str, ty: &str) -> NodeId {
        let has_label = n.arg("title").is_some() || n.arg("label").is_some();
        let (title, icon) = match ty {
            "EditButton" => ("Edit", None),
            "ShareLink" => ("Share", Some("square.and.arrow.up")),
            "PasteButton" => ("Paste", Some("doc.on.clipboard")),
            "RenameButton" => ("Rename", Some("pencil")),
            _ => ("", None),
        };
        if has_label && !(ty == "ShareLink" && n.arg("label").is_none()) {
            return self.button(n, env, p, ty);
        }
        let mut args: Vec<(Rc<str>, Value)> = Vec::new();
        let t = match n.arg("title") {
            Some(v) => v.clone(),
            None => Value::Str(title.into()),
        };
        args.push((Rc::from("title"), t));
        if let Some(i) = icon {
            args.push((Rc::from("systemImage"), Value::Str(i.into())));
        }
        let synthesized = Value::native(ty, "init", None, args);
        match &synthesized {
            Value::Native(s) => self.button(s, env, p, ty),
            _ => self.placeholder(ty, env, p),
        }
    }

    /// `NavigationLink`: its label; in a list, followed by a disclosure chevron.
    fn navigation_link(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let mut kids = Vec::new();
        if let Some(Value::Str(t)) = n.arg("title") {
            kids.push(self.text_node(&t.clone(), env, p));
        } else if let Some(l) = n.arg("label").cloned() {
            kids = self.build_arg(&l, env, p);
        }
        if !env.in_list {
            let content = self.vstack_or_single(&format!("{p}/content"), kids);
            let mut node = ViewNode::new(
                p.to_owned(),
                "NavigationLink",
                Kind::Passthrough,
                Draw::None,
            );
            node.children = content;
            let id = self.push(node);
            if let Some(a) = self.link_action(n, env, p) {
                self.make_tappable(id, a);
            }
            return id;
        }
        // The label takes the row's width, the chevron sits at the trailing edge.
        let label = match self.vstack_or_single(&format!("{p}/label"), kids).first() {
            Some(&l) => l,
            None => self.spacer(p),
        };
        let mut row = vec![self.full_width(label, HAlign::Leading)];
        let chevron_env = Self::symbol_env(env, 13.0, Some(600.0));
        let fill = Fill::Color(env.color("tertiaryLabel"));
        row.push(self.symbol_node(
            "chevron.right",
            &chevron_env,
            &format!("{p}/chevron"),
            Some(fill),
        ));
        let id = self.container(
            p,
            "NavigationLink",
            Kind::Stack {
                axis: Axis::Horizontal,
                alignment: Alignment::CENTER,
                spacing: Some(8.0),
            },
            row,
        );
        if let Some(a) = self.link_action(n, env, p) {
            self.make_tappable(id, a);
        }
        id
    }

    /// What tapping a `NavigationLink` does: push its destination (a view, or a value shown
    /// by `navigationDestination(for:)`) on the enclosing navigation stack.
    fn link_action(&mut self, n: &NativeValue, env: &Env, p: &str) -> Option<Action> {
        if env.disabled {
            return None;
        }
        let stack = self.nav_ctx.last()?.path.clone();
        let dest = if let Some(d) = n.arg("destination") {
            Dest::View(d.clone())
        } else {
            let v = n.arg("value")?;
            if matches!(v, Value::Nil | Value::Void) {
                return None;
            }
            Dest::Value(v.clone())
        };
        Some(Action::Push {
            stack,
            dest,
            origin: p.to_owned(),
        })
    }

    /// `ScrollView`: a clipped viewport over its stacked content, scrolled by the offset the
    /// session keeps for this path (`Session::scroll`).
    fn scroll(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let mut axes: Vec<String> = Vec::new();
        match n.arg("axes") {
            Some(Value::Array(a) | Value::Set(a)) => {
                axes.extend(a.iter().filter_map(|v| member_name(Some(v))));
            }
            Some(other) => axes.extend(member_name(Some(other))),
            None => {}
        }
        let horizontal = axes.iter().any(|a| a == "horizontal" || a == "all");
        let vertical = axes.is_empty() || axes.iter().any(|a| a == "vertical" || a == "all");
        let kids = match n.arg("content").cloned() {
            Some(c) => self.build_arg(&c, env, p),
            None => Vec::new(),
        };
        let axis = if horizontal && !vertical {
            Axis::Horizontal
        } else {
            Axis::Vertical
        };
        let content = self.container(
            &format!("{p}/content"),
            if axis == Axis::Horizontal {
                "HStack"
            } else {
                "VStack"
            },
            Kind::Stack {
                axis,
                alignment: Alignment::CENTER,
                spacing: None,
            },
            kids,
        );
        let offset = self.ui.scroll_offsets.get(p).copied().unwrap_or((0.0, 0.0));
        let id = self.container(
            p,
            "ScrollView",
            Kind::Scroll {
                horizontal,
                vertical,
                offset,
            },
            vec![content],
        );
        if let Some(node) = self.tree.nodes.get_mut(id) {
            node.draw = Draw::Clip(ShapeKind::Rect);
        }
        if horizontal {
            self.prop(
                id,
                "axes",
                if vertical { "all" } else { "horizontal" }.to_owned(),
            );
        }
        if offset != (0.0, 0.0) {
            self.prop(
                id,
                "offset",
                format!("({}, {})", num(offset.0), num(offset.1)),
            );
        }
        id
    }
}
