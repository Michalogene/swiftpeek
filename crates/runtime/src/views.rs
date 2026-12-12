//! Registry views: text, images, stacks, shapes, colors and the static look of the controls
//! and containers Stage 4 needs (buttons, toggles, labels, lists, navigation stacks). Stage 5
//! refines the look of controls and lists; Stage 6 makes them interactive beyond taps.

use swiftpeek_index::{Category, Severity};
use swiftpeek_interp::Value;
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Alignment, Axis, FlexFrame, HAlign, Insets, Kind, Size, VAlign};
use swiftpeek_render::Color;
use swiftpeek_text::TextStyle;

use crate::build::{
    Builder, ButtonStyle, Deferred, Env, children_of, is_closure, quote, stack_alignment,
    text_content,
};
use crate::style::{self, FontBase, native, number};
use crate::tree::{Draw, Fill, NodeId, ShapeKind, ViewNode, num};

/// Height of the navigation bar below the status bar.
pub(crate) const NAV_BAR_HEIGHT: f32 = 44.0;
/// Size of a toggle switch.
pub(crate) const SWITCH_SIZE: Size = Size::new(51.0, 31.0);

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
            ("Button", "init") => vec![self.button(n, env, &p)],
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
            ("NavigationLink", "init") => {
                let mut kids = Vec::new();
                if let Some(Value::Str(t)) = n.arg("title") {
                    kids.push(self.text_node(&t.clone(), env, &p));
                } else if let Some(l) = n.arg("label").cloned() {
                    kids = self.build_arg(&l, env, &p);
                }
                if env.in_list {
                    let mut row = kids;
                    let sp = self.push(ViewNode::new(
                        format!("{p}/spacer"),
                        "Spacer",
                        Kind::Spacer { min_length: None },
                        Draw::None,
                    ));
                    row.push(sp);
                    let mut chevron_env = env.clone();
                    chevron_env.font = style::FontDesc {
                        base: Some(FontBase::Size(14.0)),
                        weight: Some(600.0),
                        ..style::FontDesc::default()
                    };
                    let fill = Fill::Color(env.color("tertiaryLabel"));
                    row.push(self.symbol_node(
                        "chevron.right",
                        &chevron_env,
                        &format!("{p}/chevron"),
                        Some(fill),
                    ));
                    return vec![self.container(
                        &p,
                        "NavigationLink",
                        Kind::Stack {
                            axis: Axis::Horizontal,
                            alignment: Alignment::CENTER,
                            spacing: None,
                        },
                        row,
                    )];
                }
                self.vstack_or_single(&p, kids)
            }
            ("TabView", "init") => {
                self.diag(
                    "view.partial",
                    Severity::Info,
                    Category::Layout,
                    "`TabView` shows its first tab without a tab bar until Stage 6.".to_owned(),
                );
                let mut items = Vec::new();
                if let Some(c) = n.arg("content").cloned() {
                    let content = self.content_value(&c);
                    self.flatten(&content, &p, &mut items);
                }
                match items.into_iter().next() {
                    Some((first, fp)) => self.build(&first, env, &fp),
                    None => Vec::new(),
                }
            }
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

    fn section_part(&mut self, v: &Value, env: &Env, p: &str) -> Vec<NodeId> {
        match v {
            Value::Str(s) => vec![self.text_node(&s.clone(), env, p)],
            other => self.build_arg(other, env, p),
        }
    }

    /// The text or builder label of a control: `title:` string or `label:` content.
    fn control_label(&mut self, n: &NativeValue, env: &Env, p: &str) -> Vec<NodeId> {
        let mut kids = Vec::new();
        let title = match n.arg("title").or_else(|| n.arg("titleKey")) {
            Some(Value::Str(s)) => Some(s.to_string()),
            Some(Value::Native(t)) if &*t.ty == "Text" => Some(text_content(self.interp, t)),
            _ => None,
        };
        if let Some(icon) = match n.arg("systemImage") {
            Some(Value::Str(s)) => Some(s.to_string()),
            _ => None,
        } {
            let label_title = title.clone().unwrap_or_default();
            let icon_node = self.symbol_node(&icon, env, &format!("{p}/icon"), None);
            let text = self.text_node(&label_title, env, &format!("{p}/title"));
            let s = self.container(
                &format!("{p}/label"),
                "Label",
                Kind::Stack {
                    axis: Axis::Horizontal,
                    alignment: Alignment::CENTER,
                    spacing: Some(8.0),
                },
                vec![icon_node, text],
            );
            return vec![s];
        }
        if let Some(t) = title {
            kids.push(self.text_node(&t, env, &format!("{p}/title")));
        } else if let Some(l) = n.arg("label").cloned() {
            kids = self.build_arg(&l, env, &format!("{p}/label"));
        }
        kids
    }

    fn button(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let destructive = n
            .arg("role")
            .and_then(native)
            .is_some_and(|r| &*r.member == "destructive");
        let tint = if destructive {
            env.color("red")
        } else {
            env.accent()
        };
        let style = if env.in_list && env.button_style == ButtonStyle::Automatic {
            ButtonStyle::Plain
        } else {
            env.button_style
        };
        let mut label_env = env.clone();
        let disabled_fg = env.color("tertiaryLabel");
        label_env.foreground = Some(Fill::Color(match style {
            _ if env.disabled => disabled_fg,
            ButtonStyle::Prominent => Color::WHITE,
            _ => match &env.foreground {
                Some(f) if !env.in_list && style == ButtonStyle::Plain => f.main_color(),
                _ => tint,
            },
        }));
        if style == ButtonStyle::Plain
            && let Some(f) = &env.foreground
            && !env.disabled
        {
            label_env.foreground = Some(f.clone());
        }
        let label = self.control_label(n, &label_env, p);
        let label = self.vstack_or_single(&format!("{p}/content"), label);
        let mut root = match label.first() {
            Some(&l) => l,
            None => self.push(ViewNode::new(
                format!("{p}/empty"),
                "EmptyView",
                Kind::Passthrough,
                Draw::None,
            )),
        };
        if matches!(style, ButtonStyle::Bordered | ButtonStyle::Prominent) {
            let fill = match style {
                _ if env.disabled => Fill::Color(env.color("tertiarySystemFill")),
                ButtonStyle::Prominent => Fill::Color(tint),
                _ => Fill::Color(tint.with_opacity(0.15)),
            };
            let shape = if env.capsule_buttons {
                ShapeKind::Capsule
            } else {
                ShapeKind::RoundedRect {
                    radius: 8.0,
                    continuous: true,
                }
            };
            let padded = self.wrap(
                root,
                ".padding",
                Kind::Padding(Insets::new(7.0, 12.0, 7.0, 12.0)),
                Draw::None,
            );
            let bg = self.shape_node(
                shape,
                Some(fill),
                &format!("{p}/background"),
                "ButtonBackground",
            );
            let w = self.wrap(
                padded,
                ".background",
                Kind::Background {
                    alignment: Alignment::CENTER,
                },
                Draw::None,
            );
            self.add_child(w, bg);
            root = w;
        }
        let mut node = ViewNode::new(p.to_owned(), "Button", Kind::Passthrough, Draw::None);
        node.children.push(root);
        node.tappable = !env.disabled;
        if destructive {
            node.props
                .push(("role".to_owned(), "destructive".to_owned()));
        }
        if env.disabled {
            node.props.push(("disabled".to_owned(), "true".to_owned()));
        }
        let id = self.push(node);
        if let Some(action) = n.arg("action").filter(|a| is_closure(a)).cloned() {
            self.actions.insert(p.to_owned(), action);
        }
        id
    }

    fn toggle(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let binding = n.arg("isOn").cloned();
        let on = binding
            .as_ref()
            .map(|b| self.interp.read_binding(b))
            .is_some_and(|v| matches!(v, Value::Bool(true)));
        let mut row = self.control_label(n, env, p);
        row.push(self.push(ViewNode::new(
            format!("{p}/spacer"),
            "Spacer",
            Kind::Spacer { min_length: None },
            Draw::None,
        )));
        let tint = env.tint.unwrap_or_else(|| env.color("green"));
        let off = env.color("secondarySystemFill");
        let mut sw = ViewNode::new(
            format!("{p}/switch"),
            "Switch",
            Kind::Leaf,
            Draw::Switch { on, tint, off },
        );
        sw.intrinsic = Some(SWITCH_SIZE);
        row.push(self.push(sw));
        let mut node = ViewNode::new(
            p.to_owned(),
            "Toggle",
            Kind::Stack {
                axis: Axis::Horizontal,
                alignment: Alignment::CENTER,
                spacing: None,
            },
            Draw::None,
        );
        node.children = row;
        node.props.push(("isOn".to_owned(), on.to_string()));
        node.tappable = !env.disabled && binding.is_some();
        let id = self.push(node);
        if let Some(b) = binding {
            self.toggles.insert(p.to_owned(), b);
        }
        id
    }

    fn label(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let title = match n.arg("title") {
            Some(Value::Str(s)) => self.text_node(&s.clone(), env, &format!("{p}/title")),
            Some(other) => {
                let other = other.clone();
                let kids = self.build_arg(&other, env, &format!("{p}/title"));
                self.vstack_or_single(&format!("{p}/title"), kids)
                    .first()
                    .copied()
                    .unwrap_or_else(|| self.text_node("", env, p))
            }
            None => self.text_node("", env, p),
        };
        let icon_fill = env.in_list.then(|| Fill::Color(env.accent()));
        let icon = match (n.arg("systemImage"), n.arg("image"), n.arg("icon")) {
            (Some(Value::Str(s)), _, _) => {
                Some(self.symbol_node(&s.clone(), env, &format!("{p}/icon"), icon_fill))
            }
            (_, Some(Value::Str(s)), _) => {
                let img = Value::native(
                    "Image",
                    "init",
                    None,
                    vec![("name".into(), Value::Str(s.clone()))],
                );
                self.build(&img, env, &format!("{p}/icon")).first().copied()
            }
            (_, _, Some(i)) => {
                let i = i.clone();
                self.build_arg(&i, env, &format!("{p}/icon"))
                    .first()
                    .copied()
            }
            _ => None,
        };
        let mut kids = Vec::new();
        kids.extend(icon);
        kids.push(title);
        let id = self.container(
            p,
            "Label",
            Kind::Stack {
                axis: Axis::Horizontal,
                alignment: Alignment::CENTER,
                spacing: Some(if env.in_list { 12.0 } else { 8.0 }),
            },
            kids,
        );
        if let Some(Value::Str(s)) = n.arg("title") {
            self.prop(id, "", quote(s));
        }
        id
    }

    fn text_field(&mut self, n: &NativeValue, env: &Env, p: &str, secure: bool) -> NodeId {
        let value = n
            .arg("text")
            .map(|b| self.interp.read_binding(b))
            .and_then(|v| match v {
                Value::Str(s) if !s.is_empty() => Some(s.to_string()),
                _ => None,
            });
        let prompt = match (n.arg("prompt"), n.arg("title")) {
            (Some(Value::Native(t)), _) if &*t.ty == "Text" => text_content(self.interp, t),
            (_, Some(Value::Str(s))) => s.to_string(),
            _ => String::new(),
        };
        let mut e = env.clone();
        let text = match value {
            Some(v) if secure => "•".repeat(v.chars().count().min(64)),
            Some(v) => v,
            None => {
                e.foreground = Some(Fill::Color(env.color("placeholderText")));
                prompt
            }
        };
        let t = self.text_node(&text, &e, p);
        let w = self.wrap(
            t,
            if secure { "SecureField" } else { "TextField" },
            Kind::FlexFrame(FlexFrame {
                max_width: Some(f32::INFINITY),
                alignment: Alignment::new(HAlign::Leading, VAlign::Center),
                ..FlexFrame::default()
            }),
            Draw::None,
        );
        self.prop(w, "text", quote(&text));
        w
    }

    fn scroll(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let horizontal = n.arg("axes").map(style::edges).is_some_and(|_| false)
            || n.arg("axes")
                .and_then(native)
                .is_some_and(|a| &*a.member == "horizontal");
        let kids = match n.arg("content").cloned() {
            Some(c) => self.build_arg(&c, env, p),
            None => Vec::new(),
        };
        let axis = if horizontal {
            Axis::Horizontal
        } else {
            Axis::Vertical
        };
        let content = self.container(
            &format!("{p}/content"),
            if horizontal { "HStack" } else { "VStack" },
            Kind::Stack {
                axis,
                alignment: Alignment::CENTER,
                spacing: None,
            },
            kids,
        );
        let id = self.container(
            p,
            "ScrollView",
            Kind::Scroll {
                horizontal,
                vertical: !horizontal,
            },
            vec![content],
        );
        if let Some(node) = self.tree.nodes.get_mut(id) {
            node.draw = Draw::Clip(ShapeKind::Rect);
        }
        id
    }

    /// `List` / `Form`: an inset-grouped list (iOS default style).
    fn list(&mut self, n: &NativeValue, env: &Env, p: &str, ty: &str) -> NodeId {
        let mut e = env.clone();
        e.in_list = true;
        // Elements: rows and sections, in order.
        let mut items: Vec<(Value, String)> = Vec::new();
        if n.arg("data").is_some() {
            items = self.rows(n, p);
        } else if let Some(c) = n.arg("content").cloned() {
            let content = self.content_value(&c);
            self.flatten(&content, p, &mut items);
        }
        let mut sections: Vec<NodeId> = Vec::new();
        let mut loose: Vec<(Value, String)> = Vec::new();
        for (item, ip) in items {
            let is_section =
                matches!(&item, Value::Native(s) if &*s.ty == "Section" && &*s.member == "init");
            if is_section {
                if !loose.is_empty() {
                    let rows = std::mem::take(&mut loose);
                    let s = self.section(
                        &rows,
                        None,
                        None,
                        &e,
                        &format!("{p}/section{}", sections.len()),
                    );
                    sections.push(s);
                }
                if let Value::Native(s) = &item {
                    let mut rows = Vec::new();
                    if let Some(c) = s.arg("content").cloned() {
                        let content = self.content_value(&c);
                        self.flatten(&content, &ip, &mut rows);
                    }
                    let header = s.arg("header").or_else(|| s.arg("title")).cloned();
                    let footer = s.arg("footer").cloned();
                    let node = self.section(&rows, header.as_ref(), footer.as_ref(), &e, &ip);
                    sections.push(node);
                }
            } else {
                loose.push((item, ip));
            }
        }
        if !loose.is_empty() {
            let s = self.section(
                &loose,
                None,
                None,
                &e,
                &format!("{p}/section{}", sections.len()),
            );
            sections.push(s);
        }
        let column = self.container(
            &format!("{p}/content"),
            "VStack",
            Kind::Stack {
                axis: Axis::Vertical,
                alignment: Alignment::new(HAlign::Leading, VAlign::Center),
                spacing: Some(35.0),
            },
            sections,
        );
        let padded = self.wrap(
            column,
            ".padding",
            Kind::Padding(Insets::new(20.0, 0.0, 20.0, 0.0)),
            Draw::None,
        );
        let scroll = self.container(
            p,
            ty,
            Kind::Scroll {
                horizontal: false,
                vertical: true,
            },
            vec![padded],
        );
        let bg = Fill::Color(env.color("systemGroupedBackground"));
        let bg_node = self.shape_node(
            ShapeKind::Rect,
            Some(bg),
            &format!("{p}/background"),
            "ListBackground",
        );
        if let Some(node) = self.tree.nodes.get_mut(bg_node) {
            node.ignores_safe_area = swiftpeek_layout::Edges::ALL;
        }
        let w = self.wrap(
            scroll,
            ".background",
            Kind::Background {
                alignment: Alignment::CENTER,
            },
            Draw::None,
        );
        self.add_child(w, bg_node);
        w
    }

    /// One inset-grouped section: optional header, rows on a rounded card, optional footer.
    fn section(
        &mut self,
        rows: &[(Value, String)],
        header: Option<&Value>,
        footer: Option<&Value>,
        env: &Env,
        p: &str,
    ) -> NodeId {
        let mut cells: Vec<NodeId> = Vec::new();
        for (i, (row, rp)) in rows.iter().enumerate() {
            let built = self.build(row, env, rp);
            for (j, node) in built.into_iter().enumerate() {
                if i + j > 0 {
                    let d = self.push(ViewNode::new(
                        format!("{rp}/separator{j}"),
                        "Divider",
                        Kind::Divider,
                        Draw::Divider(env.color("separator")),
                    ));
                    let d = self.wrap(
                        d,
                        ".padding",
                        Kind::Padding(Insets::new(0.0, 16.0, 0.0, 0.0)),
                        Draw::None,
                    );
                    cells.push(d);
                }
                let padded = self.wrap(
                    node,
                    ".padding",
                    Kind::Padding(Insets::new(11.0, 16.0, 11.0, 16.0)),
                    Draw::None,
                );
                let cell = self.wrap(
                    padded,
                    "Row",
                    Kind::FlexFrame(FlexFrame {
                        min_height: Some(44.0),
                        max_width: Some(f32::INFINITY),
                        alignment: Alignment::new(HAlign::Leading, VAlign::Center),
                        ..FlexFrame::default()
                    }),
                    Draw::None,
                );
                cells.push(cell);
            }
        }
        let card = self.container(
            &format!("{p}/rows"),
            "VStack",
            Kind::Stack {
                axis: Axis::Vertical,
                alignment: Alignment::new(HAlign::Leading, VAlign::Center),
                spacing: Some(0.0),
            },
            cells,
        );
        let card_bg = Fill::Color(env.color("secondarySystemGroupedBackground"));
        let bg = self.shape_node(
            ShapeKind::RoundedRect {
                radius: 10.0,
                continuous: true,
            },
            Some(card_bg),
            &format!("{p}/card"),
            "SectionBackground",
        );
        let carded = self.wrap(
            card,
            ".background",
            Kind::Background {
                alignment: Alignment::CENTER,
            },
            Draw::None,
        );
        self.add_child(carded, bg);
        let clipped = self.wrap(
            carded,
            ".clipShape",
            Kind::Passthrough,
            Draw::Clip(ShapeKind::RoundedRect {
                radius: 10.0,
                continuous: true,
            }),
        );
        let mut parts = Vec::new();
        let mut caption_env = env.clone();
        caption_env.in_list = false;
        caption_env.font = style::FontDesc {
            base: Some(FontBase::Style(TextStyle::Footnote)),
            ..style::FontDesc::default()
        };
        caption_env.foreground = Some(Fill::Color(env.color("secondaryLabel")));
        if let Some(h) = header {
            let mut header_env = caption_env.clone();
            header_env.uppercase = Some(true);
            let kids = self.section_part(h, &header_env, &format!("{p}/header"));
            for k in kids {
                parts.push(self.wrap(
                    k,
                    ".padding",
                    Kind::Padding(Insets::new(0.0, 16.0, 7.0, 16.0)),
                    Draw::None,
                ));
            }
        }
        parts.push(clipped);
        if let Some(f) = footer {
            let kids = self.section_part(f, &caption_env, &format!("{p}/footer"));
            for k in kids {
                parts.push(self.wrap(
                    k,
                    ".padding",
                    Kind::Padding(Insets::new(7.0, 16.0, 0.0, 16.0)),
                    Draw::None,
                ));
            }
        }
        let section = self.container(
            p,
            "Section",
            Kind::Stack {
                axis: Axis::Vertical,
                alignment: Alignment::new(HAlign::Leading, VAlign::Center),
                spacing: Some(0.0),
            },
            parts,
        );
        self.wrap(
            section,
            ".padding",
            Kind::Padding(Insets::new(0.0, 20.0, 0.0, 20.0)),
            Draw::None,
        )
    }

    /// `NavigationStack`: a navigation bar (large title when the root sets one) above the
    /// root content, which fills the rest of the screen.
    fn navigation(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let outer_title = self.nav_title.take();
        let content = n.arg("root").or_else(|| n.arg("content")).cloned();
        let kids = match content {
            Some(c) => self.build_arg(&c, env, &format!("{p}/root")),
            None => Vec::new(),
        };
        let title = self.nav_title.take();
        self.nav_title = outer_title;
        let is_list = kids.len() == 1
            && kids
                .first()
                .and_then(|&k| self.tree.get(k))
                .is_some_and(|node| {
                    node.id.ends_with(":List")
                        || node.id.ends_with(":Form")
                        || node.name == ".background"
                });
        let content = self.vstack_or_single(&format!("{p}/content"), kids);
        let content = match content.first() {
            Some(&c) => c,
            None => self.push(ViewNode::new(
                format!("{p}/empty"),
                "EmptyView",
                Kind::Passthrough,
                Draw::None,
            )),
        };
        let filled = self.wrap(
            content,
            "Content",
            Kind::FlexFrame(FlexFrame {
                max_width: Some(f32::INFINITY),
                max_height: Some(f32::INFINITY),
                ..FlexFrame::default()
            }),
            Draw::None,
        );
        // The bar: 44 pt, plus the large title.
        let bar_space = self.push(ViewNode::new(
            format!("{p}/bar"),
            "NavigationBar",
            Kind::Frame {
                width: None,
                height: Some(NAV_BAR_HEIGHT),
                alignment: Alignment::CENTER,
            },
            Draw::None,
        ));
        let mut column = vec![bar_space];
        if let Some(t) = &title {
            let mut te = env.clone();
            te.foreground = None;
            te.font = style::FontDesc {
                base: Some(FontBase::Style(TextStyle::LargeTitle)),
                weight: Some(700.0),
                ..style::FontDesc::default()
            };
            te.line_limit = Some(1);
            let text = self.text_node(t, &te, &format!("{p}/title"));
            let padded = self.wrap(
                text,
                ".padding",
                Kind::Padding(Insets::new(3.0, 16.0, 8.0, 16.0)),
                Draw::None,
            );
            let full = self.wrap(
                padded,
                "LargeTitle",
                Kind::FlexFrame(FlexFrame {
                    max_width: Some(f32::INFINITY),
                    alignment: Alignment::new(HAlign::Leading, VAlign::Center),
                    ..FlexFrame::default()
                }),
                Draw::None,
            );
            column.push(full);
        }
        column.push(filled);
        let stack = self.container(
            p,
            "NavigationStack",
            Kind::Stack {
                axis: Axis::Vertical,
                alignment: Alignment::new(HAlign::Leading, VAlign::Center),
                spacing: Some(0.0),
            },
            column,
        );
        if let Some(t) = &title {
            self.prop(stack, "title", quote(t));
        }
        let bg_color = if is_list {
            env.color("systemGroupedBackground")
        } else {
            env.color("systemBackground")
        };
        let bg = self.shape_node(
            ShapeKind::Rect,
            Some(Fill::Color(bg_color)),
            &format!("{p}/background"),
            "NavigationBackground",
        );
        if let Some(node) = self.tree.nodes.get_mut(bg) {
            node.ignores_safe_area = swiftpeek_layout::Edges::ALL;
        }
        let w = self.wrap(
            stack,
            ".background",
            Kind::Background {
                alignment: Alignment::CENTER,
            },
            Draw::None,
        );
        self.add_child(w, bg);
        w
    }
}
