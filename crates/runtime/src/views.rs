//! Registry views: the dispatch from a registry value to its node(s), plus text, images,
//! stacks, shapes, colors, scroll views and navigation links. Controls live in `controls.rs`,
//! lists in `list.rs`, system bars in `bars.rs`, all with the `ios18` metrics of `theme.rs`.

use swiftpeek_index::{Category, Severity};
use swiftpeek_interp::Value;
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Alignment, Axis, HAlign, Kind, Size, VAlign};
use swiftpeek_render::Color;

use std::rc::Rc;

use crate::build::{Builder, Env, children_of, member_name, quote, stack_alignment};
use crate::interact::{Action, Dest};
use crate::preferences::{Deferred, Wait};
use crate::style::{self, number};
use crate::tree::{Draw, Fill, ImageDraw, NodeId, ShapeKind, ViewNode, num};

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
        if member == "init" {
            if let Some(plain) = crate::styles::from_configuration(n) {
                return self.native_view(&plain, v, env, path);
            }
            if let Some(id) = self.custom_control(n, env, &p) {
                return vec![id];
            }
        }
        match (ty, member) {
            ("TupleView" | "_ConditionalContent", _) | ("ForEach", "array") => {
                let kids = children_of(n);
                self.children(&kids, env, path)
            }
            ("Text", _) => {
                vec![self.text_view(n, env, path)]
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
                | "UnevenRoundedRectangle"
                | "AnyShape"
                | "ContainerRelativeShape",
                _,
            ) => {
                let shape = self.shape_of(v, env).unwrap_or(ShapeKind::Rect);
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
            // There is no photo library: the picker is a button that picks nothing.
            ("Button", "init") | ("PhotosPicker", "init") => {
                vec![self.button(n, env, &p, &n.ty)]
            }
            ("Link" | "ShareLink" | "EditButton" | "PasteButton" | "RenameButton", _) => {
                vec![self.link_like(n, env, &p, ty)]
            }
            ("Menu", _) => vec![self.menu(n, env, &p)],
            ("Toggle", "init") => vec![self.toggle(n, env, &p)],
            ("Label", "init") => vec![self.label(n, env, &p)],
            ("List" | "Form", "init") => vec![self.list(n, env, &p, ty)],
            ("Section", "init") if let Some(place) = env.section => {
                vec![self.placed_section(n, env, &p, place)]
            }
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
                let reader = vec![(Rc::from("reader"), Value::str(&p))];
                let proxy = Value::native("ScrollViewProxy", "init", None, reader);
                match n.arg("content").cloned() {
                    Some(f) => {
                        let content = self.interp.call_closure(&f, vec![proxy]);
                        self.build(&content, env, &p)
                    }
                    None => Vec::new(),
                }
            }
            ("_WidgetContainer", "init") => {
                let content = n.arg("content").cloned().unwrap_or(Value::Void);
                vec![self.widget_container(n, &content, env, &p)]
            }
            ("AccessoryWidgetBackground", "init") => {
                let fill = Fill::Color(env.color("tertiarySystemFill"));
                vec![self.shape_node(ShapeKind::Rect, Some(fill), &p, "AccessoryWidgetBackground")]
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
                        wait: Wait::Reader,
                        content: c,
                        env: env.clone(),
                        path: p,
                    });
                }
                vec![node]
            }
            ("_PlacedView", _) => match n.arg("node") {
                Some(Value::Int(i)) => usize::try_from(*i).into_iter().collect(),
                _ => Vec::new(),
            },
            ("MeshGradient", "init") => match self.mesh_gradient(n, env, &p) {
                Some(node) => vec![node],
                None => vec![self.placeholder("MeshGradient", env, &p)],
            },
            ("Canvas", "init") => vec![self.canvas_view(n, env, &p)],
            ("TimelineView", "init") => {
                let schedule = n.arg("schedule").cloned().unwrap_or(Value::Nil);
                let date = self.interp.timeline_date(&schedule);
                let context = self
                    .interp
                    .prelude_struct("TimelineViewDefaultContext", vec![("date", date)]);
                self.called(n, vec![context], env, &p)
            }
            // At rest, like the modifiers (ADR-0018).
            ("PhaseAnimator", "init") => {
                let first = match n.arg("phases").cloned() {
                    Some(v) => self.interp.for_each_items(&v).into_iter().next(),
                    None => None,
                };
                match first {
                    Some(phase) => self.called(n, vec![phase], env, &p),
                    None => Vec::new(),
                }
            }
            ("KeyframeAnimator", "init") => {
                let value = n.arg("initialValue").cloned().unwrap_or(Value::Nil);
                self.called(n, vec![value], env, &p)
            }
            ("AsyncImage", "init") => vec![self.async_image(n, env, &p)],
            ("_LayoutView", _) => vec![self.layout_view(n.recv.as_ref(), n, env, &p)],
            ("ViewThatFits", "init") => {
                let axes: Vec<String> = match n.arg("axes").or_else(|| n.arg("in")) {
                    Some(Value::Array(a)) => {
                        a.iter().filter_map(|v| member_name(Some(v))).collect()
                    }
                    Some(other) => member_name(Some(other)).into_iter().collect(),
                    None => vec!["horizontal".to_owned(), "vertical".to_owned()],
                };
                let has = |x: &str| axes.iter().any(|a| a == x || a == "all");
                let kids = match n.arg("content").cloned() {
                    Some(c) => self.build_arg(&c, env, &p),
                    None => Vec::new(),
                };
                vec![self.container(
                    &p,
                    "ViewThatFits",
                    Kind::FirstFit {
                        horizontal: has("horizontal"),
                        vertical: has("vertical"),
                    },
                    kids,
                )]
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
            ("Chart", "init") => vec![self.chart(n, env, &p)],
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
            ("Grid", "init") => {
                let alignment = n
                    .arg("alignment")
                    .and_then(style::alignment)
                    .unwrap_or_default();
                let kids = match n.arg("content").cloned() {
                    Some(c) => self.build_arg(&c, env, &p),
                    None => Vec::new(),
                };
                let id = self.container(
                    &p,
                    "Grid",
                    Kind::EagerGrid {
                        alignment,
                        horizontal_spacing: n.arg("horizontalSpacing").and_then(number),
                        vertical_spacing: n.arg("verticalSpacing").and_then(number),
                    },
                    kids,
                );
                vec![id]
            }
            ("GridRow", "init") => {
                let alignment = n.arg("alignment").and_then(style::alignment).map(|a| a.v);
                let kids = match n.arg("content").cloned() {
                    Some(c) => self.build_arg(&c, env, &p),
                    None => Vec::new(),
                };
                vec![self.container(&p, "GridRow", Kind::GridRow { alignment }, kids)]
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
                value_env.quiet_foreground = true;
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

    /// `AsyncImage`: SwiftPeek never loads from the network (deterministic, offline), so the
    /// image shows its placeholder: the `placeholder` closure, the content closure called with
    /// `AsyncImagePhase.empty`, or a gray fill that takes the proposed size.
    fn async_image(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        self.diag(
            "view.async-image",
            Severity::Info,
            Category::Asset,
            "`AsyncImage` does not load from the network in SwiftPeek; it shows its placeholder."
                .to_owned(),
        );
        let content = if let Some(ph) = n.arg("placeholder").cloned() {
            Some(self.build_arg(&ph, env, &format!("{p}/placeholder")))
        } else if let Some(c) = n.arg("content").cloned() {
            let phase = Value::native("AsyncImagePhase", "empty", None, Vec::new());
            let v = self.interp.call_closure(&c, vec![phase]);
            Some(self.build(&v, env, &format!("{p}/empty")))
        } else {
            None
        };
        match content {
            Some(kids) => self.container(p, "AsyncImage", Kind::Passthrough, kids),
            None => {
                let fill = Fill::Color(env.color("secondarySystemFill"));
                let id = self.shape_node(ShapeKind::Rect, Some(fill), p, "AsyncImage");
                self.prop(id, "", "placeholder".to_owned());
                id
            }
        }
    }

    /// `layout { content }`: a built-in layout (`HStackLayout`, `AnyLayout`…) becomes its
    /// container; a user `Layout` a custom layout node run by the interpreter.
    fn layout_view(
        &mut self,
        layout: Option<&Value>,
        n: &NativeValue,
        env: &Env,
        p: &str,
    ) -> NodeId {
        let mut layout = layout.cloned();
        // `AnyLayout(HStackLayout())`: the wrapped layout.
        for _ in 0..8 {
            match &layout {
                Some(Value::Native(l)) if &*l.ty == "AnyLayout" => {
                    layout = l
                        .arg("layout")
                        .or_else(|| l.args.first().map(|a| &a.1))
                        .cloned();
                }
                _ => break,
            }
        }
        let kids = match n.arg("content").cloned() {
            Some(c) => self.build_arg(&c, env, p),
            None => Vec::new(),
        };
        match &layout {
            Some(Value::Native(l)) => {
                let spacing = l.arg("spacing").and_then(number);
                let alignment = l.arg("alignment").and_then(style::alignment);
                let (name, kind) = match &*l.ty {
                    "HStackLayout" => (
                        "HStackLayout",
                        Kind::Stack {
                            axis: Axis::Horizontal,
                            alignment: Alignment::new(
                                HAlign::Center,
                                alignment.map_or(VAlign::Center, |a| a.v),
                            ),
                            spacing,
                        },
                    ),
                    "VStackLayout" => (
                        "VStackLayout",
                        Kind::Stack {
                            axis: Axis::Vertical,
                            alignment: Alignment::new(
                                alignment.map_or(HAlign::Center, |a| a.h),
                                VAlign::Center,
                            ),
                            spacing,
                        },
                    ),
                    "GridLayout" => (
                        "GridLayout",
                        Kind::EagerGrid {
                            alignment: alignment.unwrap_or_default(),
                            horizontal_spacing: l.arg("horizontalSpacing").and_then(number),
                            vertical_spacing: l.arg("verticalSpacing").and_then(number),
                        },
                    ),
                    _ => (
                        "ZStackLayout",
                        Kind::ZStack {
                            alignment: alignment.unwrap_or_default(),
                        },
                    ),
                };
                self.container(p, name, kind, kids)
            }
            Some(v @ (Value::Struct(_) | Value::Object(_) | Value::Enum(_))) => {
                let name = self
                    .interp
                    .user_view_name(v)
                    .or_else(|| self.interp.type_name_of(v))
                    .map_or_else(|| "Layout".to_owned(), |s| s.to_string());
                let values = kids.iter().map(|&k| self.layout_values_of(k)).collect();
                let id = self.container(p, &name, Kind::Custom, kids);
                self.layouts.insert(id, (v.clone(), values));
                id
            }
            _ => self.container(
                p,
                "ZStackLayout",
                Kind::ZStack {
                    alignment: Alignment::CENTER,
                },
                kids,
            ),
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
        if ty.starts_with("Lazy")
            && let Some(node) = self.tree.nodes.get_mut(id)
        {
            node.fill = Some(swiftpeek_layout::CrossFill {
                horizontal: axis == Axis::Vertical,
                vertical: axis == Axis::Horizontal,
                alignment,
            });
        }
        id
    }

    /// An image made by the program.
    fn drawn_image(&mut self, d: &style::Drawn, path: &str) -> NodeId {
        let image = std::sync::Arc::new(d.picture());
        #[allow(clippy::cast_precision_loss)]
        let size = Size::new(image.width as f32 / d.scale, image.height as f32 / d.scale);
        let index = self.tree.images.len();
        self.tree.images.push(ImageDraw::Raster {
            image: std::sync::Arc::clone(&image),
            original: image,
        });
        let mut node = ViewNode::new(
            format!("{path}:Image"),
            "Image",
            Kind::Leaf,
            Draw::Image { image: index },
        );
        node.intrinsic = Some(size);
        self.push(node)
    }

    fn image(&mut self, n: &NativeValue, env: &Env, path: &str) -> NodeId {
        if let Some(Value::Str(name)) = n.arg("systemName") {
            return self.symbol_node(&name.clone(), env, path, None);
        }
        // `Image(_:)`, `Image(decorative:)`, `Image(.logo)`, `Image(uiImage: UIImage(named:))`.
        let name = match style::image_source(&Value::Native(Rc::new(n.clone()))) {
            Some(style::ImageSource::Drawn(d)) => return self.drawn_image(&d, path),
            Some(style::ImageSource::Symbol(symbol)) => {
                return self.symbol_node(&symbol, env, path, None);
            }
            Some(style::ImageSource::Asset(name)) => Some(name),
            None => None,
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
        let dark = env.scheme == style::Scheme::Dark;
        match self.assets.image(&name, dark) {
            Ok(Some(asset)) => {
                let (w, h) = asset.picture.size();
                let tint = asset.template.then(|| env.foreground_fill());
                let draw = match asset.picture {
                    crate::assets::Picture::Raster(image, _) => ImageDraw::Raster {
                        image: tint.as_ref().map_or_else(
                            || std::sync::Arc::clone(&image),
                            |t| tinted(&image, t.main_color()),
                        ),
                        original: image,
                    },
                    crate::assets::Picture::Vector(image) => {
                        if !image.notes.is_empty() {
                            self.diag(
                                "asset.approximated",
                                Severity::Info,
                                Category::Asset,
                                format!(
                                    "Image asset `{name}` uses {} which SwiftPeek does not draw yet.",
                                    image.notes.join(", ")
                                ),
                            );
                        }
                        ImageDraw::Vector { image, tint }
                    }
                };
                let index = self.tree.images.len();
                self.tree.images.push(draw);
                let mut node = ViewNode::new(
                    format!("{path}:Image"),
                    "Image",
                    Kind::Leaf,
                    Draw::Image { image: index },
                );
                node.intrinsic = Some(Size::new(w, h));
                node.props.push((String::new(), quote(&name)));
                self.push(node)
            }
            Err(reason) => {
                self.diag(
                    "asset.unsupported",
                    Severity::Warning,
                    Category::Asset,
                    format!("Image asset `{name}` cannot be drawn: {reason}; it renders as a placeholder."),
                );
                self.placeholder(&name, env, path)
            }
            Ok(None) => {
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
        // The badge of the label stands before the chevron.
        if let Some(b) = self.row.badge.take() {
            row.push(self.row_badge(&b, env, p));
        }
        let chevron_env = Self::symbol_env(env, 13.0, Some(600.0));
        let fill = Fill::Color(env.color("tertiaryLabel"));
        row.push(self.symbol_node(
            env.chevron(true),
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
    /// The views `content(args…)` makes.
    fn called(&mut self, n: &NativeValue, args: Vec<Value>, env: &Env, p: &str) -> Vec<NodeId> {
        let Some(content) = n.arg("content").cloned() else {
            return Vec::new();
        };
        let content = self.interp.call_closure(&content, args);
        self.build(&content, env, p)
    }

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
        // `.contentMargins`: the content is inset; scroll views inside it are not.
        let margins = env.content_margins;
        let inner;
        let child_env = if margins == swiftpeek_layout::Insets::default() && env.scroll.is_none() {
            env
        } else {
            inner = Env {
                content_margins: swiftpeek_layout::Insets::default(),
                scroll: None,
                ..env.clone()
            };
            &inner
        };
        let kids = match n.arg("content").cloned() {
            Some(c) => self.build_arg(&c, child_env, p),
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
        let content = if margins == swiftpeek_layout::Insets::default() {
            content
        } else {
            self.wrap(
                content,
                ".contentMargins",
                Kind::Padding(margins),
                Draw::None,
            )
        };
        let offset = self.ui.scroll_offsets.get(p).copied().unwrap_or((0.0, 0.0));
        let options = env.scroll.as_deref().cloned().unwrap_or_default();
        // Content shorter than the view starts at its edge, except in a view that scrolls
        // both ways, which centres it (iOS 18 Simulator, L46).
        let rest = if horizontal && vertical { 0.5 } else { 0.0 };
        let anchor = options.align.unwrap_or((rest, rest));
        let clips = !options.unclipped;
        let id = self.container(
            p,
            "ScrollView",
            Kind::Scroll {
                horizontal,
                vertical,
                offset,
                anchor,
            },
            vec![content],
        );
        self.register_scroll(id, options, margins);
        if let Some(node) = self.tree.nodes.get_mut(id)
            && clips
        {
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

/// `image` with each pixel repeated, up to about 1024 pixels wide.
pub(crate) fn enlarged(
    image: &std::sync::Arc<swiftpeek_render::Image>,
) -> std::sync::Arc<swiftpeek_render::Image> {
    let by = (1024 / image.width.max(image.height).max(1)).max(1) as usize;
    if by == 1 {
        return std::sync::Arc::clone(image);
    }
    let row = image.width as usize * 4;
    let mut rgba = Vec::with_capacity(image.rgba.len() * by * by);
    for line in image.rgba.chunks_exact(row.max(4)) {
        let wide: Vec<u8> = (line.as_chunks::<4>().0.iter())
            .flat_map(|p| p.iter().copied().cycle().take(4 * by))
            .collect();
        for _ in 0..by {
            rgba.extend_from_slice(&wide);
        }
    }
    let scale = u32::try_from(by).unwrap_or(1);
    std::sync::Arc::new(swiftpeek_render::Image {
        width: image.width * scale,
        height: image.height * scale,
        rgba,
    })
}

/// `image` drawn in `color` keeping its alpha (a template image).
pub(crate) fn tinted(
    image: &std::sync::Arc<swiftpeek_render::Image>,
    color: Color,
) -> std::sync::Arc<swiftpeek_render::Image> {
    let c = color.clamped();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let byte = |v: f32| (v * 255.0 + 0.5) as u8;
    let (r, g, b) = (byte(c.r), byte(c.g), byte(c.b));
    let mut out = (**image).clone();
    for [pr, pg, pb, pa] in out.rgba.as_chunks_mut::<4>().0 {
        *pr = r;
        *pg = g;
        *pb = b;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            *pa = (f32::from(*pa) * c.a + 0.5) as u8;
        }
    }
    std::sync::Arc::new(out)
}
