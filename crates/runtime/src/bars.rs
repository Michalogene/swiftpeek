//! System bars as part of the `ios18` theme: the navigation bar (large or inline title,
//! toolbar items, search field, bottom toolbar) and `TabView` (tab bar or page style with its
//! index dots). The static look only: pushing screens, switching tabs and editing the search
//! text are Stage 6.

use swiftpeek_interp::Value;
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Alignment, Edges, FlexFrame, HAlign, Insets, Kind, VAlign};
use swiftpeek_render::Color;
use swiftpeek_text::TextStyle;

use crate::build::{Builder, Env, ToolbarEntry, member_name, quote, text_of_value};
use crate::style::{FontBase, FontDesc};
use crate::tree::{Draw, Fill, NodeId, ShapeKind, ViewNode};

/// One tab of a `TabView`.
struct TabItem {
    title: String,
    icon: Option<String>,
    tag: Option<Value>,
    badge: Option<String>,
    content: Value,
    path: String,
}

impl Builder<'_> {
    /// `NavigationStack`: navigation bar (toolbar items, inline or large title, search field)
    /// above the root content, which fills the rest of the screen; a bottom toolbar if any.
    pub(crate) fn navigation(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let outer_title = self.nav_title.take();
        let outer_inline = self.nav_inline.take();
        let outer_toolbar = std::mem::take(&mut self.toolbar);
        let outer_search = self.search_prompt.take();
        let content = n.arg("root").or_else(|| n.arg("content")).cloned();
        let kids = match content {
            Some(c) => self.build_arg(&c, env, &format!("{p}/root")),
            None => Vec::new(),
        };
        let title = self.nav_title.take();
        let inline = self.nav_inline.take().unwrap_or(false);
        let toolbar = std::mem::replace(&mut self.toolbar, outer_toolbar);
        let search = self.search_prompt.take();
        self.nav_title = outer_title;
        self.nav_inline = outer_inline;
        self.search_prompt = outer_search;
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
        let (top, bottom): (Vec<ToolbarEntry>, Vec<ToolbarEntry>) = toolbar
            .into_iter()
            .filter(|t| t.placement != "keyboard")
            .partition(|t| !matches!(t.placement.as_str(), "bottomBar" | "status"));
        let bar = self.nav_bar(title.as_deref(), inline, &top, env, p);
        let mut column = vec![bar];
        let b = self.theme.bar;
        if let Some(t) = title.as_deref().filter(|_| !inline) {
            let mut te = env.clone();
            te.foreground = None;
            te.font = FontDesc {
                base: Some(FontBase::Style(TextStyle::LargeTitle)),
                weight: Some(700.0),
                ..FontDesc::default()
            };
            te.line_limit = Some(1);
            let text = self.text_node(t, &te, &format!("{p}/title"));
            let padded = self.padded(text, b.large_title_insets);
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
        if let Some(prompt) = &search {
            column.push(self.search_field(prompt, env, p));
        }
        column.push(filled);
        if !bottom.is_empty() {
            column.push(self.bottom_bar(&bottom, env, p));
        }
        let stack = self.container(
            p,
            "NavigationStack",
            Kind::Stack {
                axis: swiftpeek_layout::Axis::Vertical,
                alignment: Alignment::new(HAlign::Leading, VAlign::Center),
                spacing: Some(0.0),
            },
            column,
        );
        if let Some(t) = &title {
            self.prop(stack, "title", quote(t));
        }
        if inline {
            self.prop(stack, "titleDisplayMode", "inline".to_owned());
        }
        let bg_color = if is_list {
            env.color("systemGroupedBackground")
        } else {
            env.color("systemBackground")
        };
        self.behind_extended(
            stack,
            Fill::Color(bg_color),
            Edges::ALL,
            "NavigationBackground",
        )
    }

    /// The 44 pt bar: leading and trailing toolbar items, and the inline title or the
    /// `.principal` item in the middle.
    fn nav_bar(
        &mut self,
        title: Option<&str>,
        inline: bool,
        items: &[ToolbarEntry],
        env: &Env,
        p: &str,
    ) -> NodeId {
        let b = self.theme.bar;
        let mut bar_env = env.clone();
        bar_env.in_bar = true;
        bar_env.in_list = false;
        bar_env.foreground = None;
        bar_env.font = FontDesc::default();
        let mut leading = Vec::new();
        let mut trailing = Vec::new();
        let mut principal = Vec::new();
        for it in items {
            let mut e = bar_env.clone();
            if it.placement == "confirmationAction" {
                e.font.weight = Some(600.0);
            }
            let kids = self.build_arg(&it.content, &e, &it.path);
            match it.placement.as_str() {
                "topBarLeading" | "navigationBarLeading" | "cancellationAction" | "navigation" => {
                    leading.extend(kids);
                }
                "principal" => principal.extend(kids),
                _ => trailing.extend(kids),
            }
        }
        let leading = self.hstack(
            &format!("{p}/bar/leading"),
            leading,
            Some(b.bar_item_spacing),
            VAlign::Center,
        );
        let sp = self.spacer(&format!("{p}/bar"));
        let trailing = self.hstack(
            &format!("{p}/bar/trailing"),
            trailing,
            Some(b.bar_item_spacing),
            VAlign::Center,
        );
        let row = self.hstack(
            &format!("{p}/bar/row"),
            vec![leading, sp, trailing],
            Some(0.0),
            VAlign::Center,
        );
        let row = self.padded(
            row,
            Insets::new(0.0, b.bar_item_margin, 0.0, b.bar_item_margin),
        );
        let row = self.wrap(
            row,
            "NavigationBar",
            Kind::FlexFrame(FlexFrame {
                max_width: Some(f32::INFINITY),
                min_height: Some(b.nav_bar_height),
                max_height: Some(b.nav_bar_height),
                alignment: Alignment::CENTER,
                ..FlexFrame::default()
            }),
            Draw::None,
        );
        let center = if principal.is_empty() {
            match title.filter(|_| inline) {
                Some(t) => {
                    let mut te = env.clone();
                    te.foreground = None;
                    te.line_limit = Some(1);
                    te.font = FontDesc {
                        base: Some(FontBase::Style(TextStyle::Headline)),
                        ..FontDesc::default()
                    };
                    Some(self.text_node(t, &te, &format!("{p}/inlineTitle")))
                }
                None => None,
            }
        } else {
            self.vstack_or_single(&format!("{p}/principal"), principal)
                .first()
                .copied()
        };
        match center {
            Some(c) => {
                let c = self.padded(c, Insets::new(0.0, 80.0, 0.0, 80.0));
                self.overlaid(row, c, Alignment::CENTER)
            }
            None => row,
        }
    }

    /// The search field of `.searchable` (static).
    fn search_field(&mut self, prompt: &str, env: &Env, p: &str) -> NodeId {
        let secondary = Fill::Color(env.color("secondaryLabel"));
        let e = Self::symbol_env(env, 15.0, Some(500.0));
        let icon = self.symbol_node(
            "magnifyingglass",
            &e,
            &format!("{p}/search/icon"),
            Some(secondary.clone()),
        );
        let mut te = env.clone();
        te.line_limit = Some(1);
        let text = self.styled_text(
            prompt,
            &te,
            &format!("{p}/search/prompt"),
            Some(TextStyle::Body),
            None,
            Some(secondary),
        );
        let row = self.hstack(
            &format!("{p}/search/row"),
            vec![icon, text],
            Some(6.0),
            VAlign::Center,
        );
        let row = self.padded(row, Insets::new(0.0, 8.0, 0.0, 8.0));
        let row = self.wrap(
            row,
            "SearchField",
            Kind::FlexFrame(FlexFrame {
                max_width: Some(f32::INFINITY),
                min_height: Some(36.0),
                max_height: Some(36.0),
                alignment: Alignment::new(HAlign::Leading, VAlign::Center),
                ..FlexFrame::default()
            }),
            Draw::None,
        );
        let field = self.behind(
            row,
            ShapeKind::RoundedRect {
                radius: 10.0,
                continuous: true,
            },
            Fill::Color(env.color("tertiarySystemFill")),
            "SearchFieldBackground",
        );
        self.prop(field, "prompt", quote(prompt));
        self.padded(field, Insets::new(0.0, 16.0, 10.0, 16.0))
    }

    /// The bottom toolbar: its items spread across a translucent bar.
    fn bottom_bar(&mut self, items: &[ToolbarEntry], env: &Env, p: &str) -> NodeId {
        let b = self.theme.bar;
        let mut e = env.clone();
        e.in_bar = true;
        e.in_list = false;
        e.foreground = None;
        e.font = FontDesc::default();
        // Separate items spread across the bar; the views of one group sit side by side from
        // the leading edge (unless the group has its own spacers); a single view is centred.
        let mut kids = Vec::new();
        for (i, it) in items.iter().enumerate() {
            if i > 0 {
                kids.push(self.spacer(&format!("{}/gap", it.path)));
            }
            let built = self.build_arg(&it.content, &e, &it.path);
            if built.len() > 1 {
                let group = self.hstack(
                    &format!("{}/group", it.path),
                    built,
                    Some(b.bar_item_spacing),
                    VAlign::Center,
                );
                kids.push(group);
            } else {
                kids.extend(built);
            }
        }
        let has_spacer = |b: &Self, k: &NodeId| {
            b.tree
                .get(*k)
                .is_some_and(|n| matches!(n.layout, Kind::Spacer { .. }))
        };
        if kids.len() == 1 {
            let single_group = kids
                .first()
                .and_then(|&k| self.tree.get(k))
                .is_some_and(|n| {
                    n.id.ends_with("/group") && !n.children.iter().any(|c| has_spacer(self, c))
                });
            let last = self.spacer(&format!("{p}/bottom/trail"));
            if single_group {
                kids.push(last);
            } else {
                let first = self.spacer(&format!("{p}/bottom/lead"));
                kids.insert(0, first);
                kids.push(last);
            }
        }
        let row = self.hstack(&format!("{p}/bottom"), kids, Some(0.0), VAlign::Center);
        let row = self.padded(
            row,
            Insets::new(0.0, b.bar_item_margin, 0.0, b.bar_item_margin),
        );
        let row = self.wrap(
            row,
            "BottomBar",
            Kind::FlexFrame(FlexFrame {
                max_width: Some(f32::INFINITY),
                min_height: Some(b.bottom_bar_height),
                max_height: Some(b.bottom_bar_height),
                alignment: Alignment::CENTER,
                ..FlexFrame::default()
            }),
            Draw::None,
        );
        self.with_bar_chrome(row, env)
    }

    /// A bar background that extends under the home indicator, with a top hairline.
    fn with_bar_chrome(&mut self, bar: NodeId, env: &Env) -> NodeId {
        let w = self.behind_extended(bar, Self::bar_fill(env), Edges::BOTTOM, "BarBackground");
        let path = format!("{}|hairline", self.node_id(bar));
        let line = self.push(ViewNode::new(
            path,
            "Divider",
            Kind::Divider,
            Draw::Divider(env.color("separator")),
        ));
        self.overlaid(w, line, Alignment::new(HAlign::Center, VAlign::Top))
    }

    /// The tabs of a `TabView`: `Tab(…)` values, or views with `.tabItem { … }`.
    fn tab_items(&mut self, n: &NativeValue, p: &str) -> Vec<TabItem> {
        let mut items = Vec::new();
        if let Some(c) = n.arg("content").cloned() {
            let content = self.content_value(&c);
            self.flatten(&content, p, &mut items);
        }
        let mut out = Vec::new();
        for (item, path) in items {
            if let Value::Native(t) = &item
                && &*t.ty == "Tab"
                && t.recv.is_none()
            {
                let (title, icon, tag, content) = self.tab_of(t);
                out.push(TabItem {
                    title,
                    icon,
                    tag,
                    badge: None,
                    content,
                    path,
                });
                continue;
            }
            // A view with `.tabItem`, `.tag` and `.badge` somewhere in its modifier chain.
            let mut title = String::new();
            let mut icon = None;
            let mut tag = None;
            let mut badge = None;
            let mut cur = item.clone();
            for _ in 0..32 {
                let Value::Native(m) = &cur else { break };
                let Some(recv) = m.recv.clone() else { break };
                match &*m.member {
                    "tabItem" => {
                        if let Some(c) = m.args.first().map(|a| a.1.clone()) {
                            let label = self.content_value(&c);
                            let (t, i) = self.tab_label(&label);
                            title = t;
                            icon = i;
                        }
                    }
                    "tag" => tag = m.args.first().map(|a| a.1.clone()),
                    "badge" => {
                        badge = match m.args.first().map(|a| &a.1) {
                            Some(Value::Int(0)) | Some(Value::Nil) | None => None,
                            Some(v) => {
                                let v = v.clone();
                                Some(text_of_value(self.interp, &v))
                            }
                        };
                    }
                    _ => {}
                }
                cur = recv;
            }
            // `Tab(…) { … }.badge(n)`: the tab itself under the modifiers.
            let mut content = item;
            if let Value::Native(t) = &cur
                && &*t.ty == "Tab"
                && t.recv.is_none()
            {
                let base = self.tab_of(t);
                title = base.0;
                icon = base.1;
                tag = tag.or(base.2);
                content = base.3;
            }
            out.push(TabItem {
                title,
                icon,
                tag,
                badge,
                content,
                path,
            });
        }
        out
    }

    /// Title, symbol, value and content of a `Tab`.
    fn tab_of(&mut self, t: &NativeValue) -> (String, Option<String>, Option<Value>, Value) {
        let title = match t.arg("title") {
            Some(v) => text_of_value(self.interp, &v.clone()),
            None => String::new(),
        };
        let icon = match t.arg("systemImage") {
            Some(Value::Str(s)) => Some(s.to_string()),
            _ => (member_name(t.arg("role")).as_deref() == Some("search"))
                .then(|| "magnifyingglass".to_owned()),
        };
        (
            title,
            icon,
            t.arg("value").cloned(),
            t.arg("content").cloned().unwrap_or(Value::Void),
        )
    }

    /// Title and symbol of a `.tabItem` label (`Label`, or `Image` + `Text`).
    fn tab_label(&mut self, v: &Value) -> (String, Option<String>) {
        match v {
            Value::Native(l) if &*l.ty == "Label" => {
                let title = l
                    .arg("title")
                    .cloned()
                    .map(|t| text_of_value(self.interp, &t))
                    .unwrap_or_default();
                let icon = match l.arg("systemImage") {
                    Some(Value::Str(s)) => Some(s.to_string()),
                    _ => None,
                };
                (title, icon)
            }
            Value::Native(t) if &*t.ty == "Text" => (text_of_value(self.interp, v), None),
            Value::Native(i) if &*i.ty == "Image" => (
                String::new(),
                match i.arg("systemName") {
                    Some(Value::Str(s)) => Some(s.to_string()),
                    _ => None,
                },
            ),
            Value::Native(t) if matches!(&*t.ty, "TupleView" | "_ConditionalContent") => {
                let mut title = String::new();
                let mut icon = None;
                for c in crate::build::children_of(t) {
                    let (tt, ii) = self.tab_label(&c);
                    if title.is_empty() {
                        title = tt;
                    }
                    if icon.is_none() {
                        icon = ii;
                    }
                }
                (title, icon)
            }
            Value::Native(m) if m.recv.is_some() => {
                let r = m.recv.clone().unwrap_or(Value::Void);
                self.tab_label(&r)
            }
            _ => (String::new(), None),
        }
    }

    /// `TabView`: the selected tab above a tab bar, or the selected page with index dots.
    pub(crate) fn tab_view(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let items = self.tab_items(n, p);
        let selected = n.arg("selection").map(|b| self.interp.read_binding(b));
        let key = selected.as_ref().map(|s| self.interp.describe_value(s));
        let mut index = 0;
        for (i, it) in items.iter().enumerate() {
            let k = it.tag.as_ref().map(|t| self.interp.describe_value(t));
            if k.is_some() && k == key {
                index = i;
                break;
            }
        }
        let content = match items.get(index) {
            Some(it) => {
                let c = it.content.clone();
                let path = it.path.clone();
                self.build_arg(&c, env, &path)
            }
            None => Vec::new(),
        };
        let content = match self
            .vstack_or_single(&format!("{p}/selected"), content)
            .first()
        {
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
            "TabContent",
            Kind::FlexFrame(FlexFrame {
                max_width: Some(f32::INFINITY),
                max_height: Some(f32::INFINITY),
                ..FlexFrame::default()
            }),
            Draw::None,
        );
        let id = if env.page_tabs {
            let dots = self.page_dots(items.len(), index, env, p);
            self.overlaid(filled, dots, Alignment::new(HAlign::Center, VAlign::Bottom))
        } else {
            let bar = self.tab_bar(&items, index, env, p);
            self.vstack(p, vec![filled, bar], Some(0.0), HAlign::Center)
        };
        if let Some(node) = self.tree.nodes.get_mut(id) {
            node.name = "TabView".to_owned();
        }
        self.prop(id, "selected", index.to_string());
        id
    }

    /// The tab bar: one icon (the `.fill` variant when mapped) and title per tab.
    fn tab_bar(&mut self, items: &[TabItem], selected: usize, env: &Env, p: &str) -> NodeId {
        let b = self.theme.bar;
        let mut cells = Vec::new();
        for (i, it) in items.iter().enumerate() {
            let color = if i == selected {
                env.accent()
            } else {
                env.color("systemGray")
            };
            let fill = Fill::Color(color);
            let mut kids = Vec::new();
            if let Some(icon) = &it.icon {
                let filled = format!("{icon}.fill");
                let name = if swiftpeek_symbols::contains(&filled) {
                    filled
                } else {
                    icon.clone()
                };
                let e = Self::symbol_env(env, b.tab_icon_size, None);
                let mut sym = self.symbol_node(
                    &name,
                    &e,
                    &format!("{}/tabIcon", it.path),
                    Some(fill.clone()),
                );
                if let Some(badge) = &it.badge {
                    let mut be = env.clone();
                    be.font = FontDesc {
                        base: Some(FontBase::Size(13.0)),
                        weight: Some(500.0),
                        ..FontDesc::default()
                    };
                    be.foreground = Some(Fill::Color(Color::WHITE));
                    be.line_limit = Some(1);
                    let t = self.text_node(badge, &be, &format!("{}/badge", it.path));
                    let t = self.padded(t, Insets::new(1.0, 6.0, 1.0, 6.0));
                    let t = self.wrap(
                        t,
                        ".frame",
                        Kind::FlexFrame(FlexFrame {
                            min_width: Some(18.0),
                            ..FlexFrame::default()
                        }),
                        Draw::None,
                    );
                    let t = self.behind(
                        t,
                        ShapeKind::Capsule,
                        Fill::Color(env.color("red")),
                        "Badge",
                    );
                    let t = self.wrap(t, ".offset", Kind::Offset { x: 12.0, y: -4.0 }, Draw::None);
                    sym = self.overlaid(sym, t, Alignment::new(HAlign::Trailing, VAlign::Top));
                }
                kids.push(sym);
            }
            let mut te = env.clone();
            te.font = FontDesc {
                base: Some(FontBase::Size(b.tab_title_size)),
                weight: Some(500.0),
                ..FontDesc::default()
            };
            te.foreground = Some(fill);
            te.line_limit = Some(1);
            kids.push(self.text_node(&it.title, &te, &format!("{}/tabTitle", it.path)));
            let cell = self.vstack(&format!("{}/tab", it.path), kids, Some(2.0), HAlign::Center);
            let cell = self.full_width(cell, HAlign::Center);
            if let Some(node) = self.tree.nodes.get_mut(cell) {
                node.tappable = false;
            }
            cells.push(cell);
        }
        let row = self.hstack(&format!("{p}/tabBar"), cells, Some(0.0), VAlign::Top);
        let row = self.padded(row, Insets::new(6.0, 0.0, 0.0, 0.0));
        let row = self.wrap(
            row,
            "TabBar",
            Kind::FlexFrame(FlexFrame {
                max_width: Some(f32::INFINITY),
                min_height: Some(b.tab_bar_height),
                max_height: Some(b.tab_bar_height),
                alignment: Alignment::new(HAlign::Center, VAlign::Top),
                ..FlexFrame::default()
            }),
            Draw::None,
        );
        self.with_bar_chrome(row, env)
    }

    /// The page indicator of a page-style `TabView`.
    fn page_dots(&mut self, count: usize, selected: usize, env: &Env, p: &str) -> NodeId {
        let d = self.theme.bar.page_dot;
        let mut dots = Vec::new();
        for i in 0..count.min(32) {
            let alpha = if i == selected { 1.0 } else { 0.35 };
            let dot = self.shape_node(
                ShapeKind::Circle,
                Some(Fill::Color(Color::WHITE.with_opacity(alpha))),
                &format!("{p}/dot{i}"),
                "PageDot",
            );
            dots.push(self.sized(dot, Some(d), Some(d)));
        }
        let row = self.hstack(&format!("{p}/dots"), dots, Some(d), VAlign::Center);
        let row = if env.page_dots_background {
            let padded = self.padded(row, Insets::new(6.0, 10.0, 6.0, 10.0));
            self.behind(
                padded,
                ShapeKind::Capsule,
                Fill::Color(Color::rgba(0.0, 0.0, 0.0, 0.25)),
                "PageIndicatorBackground",
            )
        } else {
            row
        };
        self.padded(row, Insets::new(0.0, 0.0, 12.0, 0.0))
    }
}
