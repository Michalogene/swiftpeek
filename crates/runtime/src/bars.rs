//! System bars as part of the `ios18` theme: the navigation bar (large or inline title,
//! toolbar items, search field, bottom toolbar) and `TabView` (tab bar or page style with its
//! index dots). The static look only: pushing screens, switching tabs and editing the search
//! text are Stage 6.

use swiftpeek_interp::Value;
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Alignment, Edges, FlexFrame, HAlign, Insets, Kind, VAlign};
use swiftpeek_render::Color;
use swiftpeek_text::{
    DynamicTypeSize, SF_ARABIC_LABEL_LINE_HEIGHT, SF_LINE_HEIGHT, TextStyle, has_arabic_script,
    style_spec,
};

use crate::build::{
    BarOpts, BarSide, Builder, Env, NavCtx, Search, ToolbarEntry, member_name, quote, type_key,
};
use crate::interact::{Action, Dest, Registered, Scope, ScreenSource, TransitionKind};
use crate::rich::text_of_value;
use crate::style::{FontBase, FontDesc};
use crate::tree::{Draw, Fill, NodeId, ShapeKind, ViewNode};
use swiftpeek_index::{Category, Severity};

/// Most screens of one navigation stack.
const MAX_SCREENS: usize = 32;

/// What building one screen of a navigation stack collected.
struct ScreenParts {
    kids: Vec<NodeId>,
    title: Option<String>,
    inline: bool,
    toolbar: Vec<ToolbarEntry>,
    search: Option<Search>,
    back_hidden: bool,
    bars: BarOpts,
    appear_mark: usize,
    disappear_mark: usize,
}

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
    /// `NavigationStack`: the navigation state machine (ARCHITECTURE §4.4). The root and every
    /// pushed screen (`path` binding values through `navigationDestination(for:)`, links
    /// pushed by taps, presented `navigationDestination(isPresented:)`) are built, so their
    /// state stays alive; the top screen is shown under its navigation bar (back button with
    /// the previous screen's title, toolbar items, inline or large title, search field), its
    /// content filling the rest of the screen; a bottom toolbar if any.
    pub(crate) fn navigation(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let outer_title = self.nav_title.take();
        let outer_inline = self.nav_inline.take();
        let outer_toolbar = std::mem::take(&mut self.toolbar);
        let outer_search = self.search.take();
        let outer_back = std::mem::take(&mut self.back_hidden);
        let outer_bars = std::mem::take(&mut self.bars);
        self.nav_ctx.push(NavCtx {
            path: p.to_owned(),
            ..NavCtx::default()
        });
        let content = n
            .arg("root")
            .or_else(|| n.arg("content"))
            .cloned()
            .unwrap_or(Value::Void);
        let root_scope = self.scope.clone();
        let mut screens = vec![self.screen(&content, env, &format!("{p}/root"), root_scope)];
        let mut sources = Vec::new();

        // Values of the `path` binding, each through its `navigationDestination(for:)`.
        let path_binding = n
            .arg("path")
            .filter(|b| matches!(b, Value::Binding(_)))
            .cloned();
        let bound_values = match &path_binding {
            Some(b) => self.path_elements(b),
            None => Vec::new(),
        };
        let mut state = self.ui.nav.remove(p).unwrap_or_default();
        let mut keep = true;
        let mut bound = Vec::new();
        for (i, v) in bound_values.iter().enumerate().take(MAX_SCREENS) {
            let desc = self.interp.describe_value(v);
            let serial = match state.bound.get(i) {
                Some((d, s)) if keep && *d == desc => *s,
                _ => {
                    keep = false;
                    self.ui.next_serial()
                }
            };
            bound.push((desc, serial));
            let view = self.destination_view(v);
            let scope = Scope::Screen {
                stack: p.to_owned(),
                depth: screens.len(),
            };
            screens.push(self.screen(&view, env, &format!("{p}/screen{serial}"), scope));
            sources.push(ScreenSource::Bound(i));
        }
        state.bound = bound;

        // Destinations pushed by links (refreshed from the link when it was rebuilt).
        let mut entries = std::mem::take(&mut state.entries);
        entries.truncate(MAX_SCREENS);
        for (i, e) in entries.iter_mut().enumerate() {
            if let Some(Registered {
                action: Action::Push { dest, .. },
                ..
            }) = self.actions.get(&e.origin)
            {
                e.dest = dest.clone();
            }
            let view = match &e.dest {
                Dest::View(v) => v.clone(),
                Dest::Value(v) => self.destination_view(v),
            };
            let scope = Scope::Screen {
                stack: p.to_owned(),
                depth: screens.len(),
            };
            let serial = e.serial;
            screens.push(self.screen(&view, env, &format!("{p}/screen{serial}"), scope));
            sources.push(ScreenSource::Entry(i));
        }
        state.entries = entries;

        // `navigationDestination(isPresented:)` / `(item:)` that are presenting.
        let mut k = 0;
        while screens.len() <= MAX_SCREENS {
            let Some(pd) = self
                .nav_ctx
                .last()
                .and_then(|c| c.presented.get(k))
                .cloned()
            else {
                break;
            };
            k += 1;
            let view = match &pd.item {
                Some(item) => self.interp.call_closure(&pd.content, vec![item.clone()]),
                None => pd.content.clone(),
            };
            let scope = Scope::Screen {
                stack: p.to_owned(),
                depth: screens.len(),
            };
            screens.push(self.screen(&view, env, &format!("{}|screen", pd.origin), scope));
            sources.push(ScreenSource::Presented {
                binding: pd.binding,
                item: pd.item.is_some(),
            });
        }
        state.path = path_binding;
        state.screens = sources;
        self.ui.nav.insert(p.to_owned(), state);
        self.nav_ctx.pop();
        self.nav_title = outer_title;
        self.nav_inline = outer_inline;
        self.toolbar = outer_toolbar;
        self.search = outer_search;
        self.back_hidden = outer_back;
        self.bars = outer_bars;

        // Screens below the top are kept alive but are not on screen: no `onAppear` for them.
        let depth = screens.len() - 1;
        if let (Some(first), Some(top)) = (screens.first(), screens.last()) {
            let (a0, a1) = (first.appear_mark, top.appear_mark);
            let (d0, d1) = (first.disappear_mark, top.disappear_mark);
            if a1 > a0 && a1 <= self.appear.len() {
                self.appear.drain(a0..a1);
            }
            if d1 > d0 && d1 <= self.disappear.len() {
                self.disappear.drain(d0..d1);
            }
        }
        let back = if depth >= 1 {
            screens
                .get(depth - 1)
                .map(|s| s.title.clone().unwrap_or_else(|| "Back".to_owned()))
        } else {
            None
        };
        let Some(top) = screens.pop() else {
            return self.push(ViewNode::new(
                format!("{p}/empty"),
                "EmptyView",
                Kind::Passthrough,
                Draw::None,
            ));
        };
        // The tab bar belongs to the `TabView` around the stack.
        if self.bars.tab.hidden.is_none() {
            self.bars.tab = top.bars.tab.clone();
        }
        let look = top.bars.nav.clone();
        let bar_hidden = look.hidden == Some(true);
        let mut nav_env = env.clone();
        if let Some(s) = look.scheme {
            nav_env.scheme = s;
        }
        let back = back.filter(|_| !top.back_hidden);
        let is_list = self.is_list_content(&top.kids);
        let mut filled = self.screen_content(top.kids, &format!("{p}/content"));
        // A push in progress: the previous screen slides away under the new one.
        if let Some((key, TransitionKind::Push, e)) = self.transition.clone()
            && key == p
            && let Some(prev) = screens.pop()
        {
            let w = self.screen.size.width;
            let prev_list = self.is_list_content(&prev.kids);
            let prev_content = self.screen_content(prev.kids, &format!("{p}/previous"));
            let prev_bg = Self::screen_bg(env, prev_list);
            let prev_content =
                self.behind_extended(prev_content, prev_bg, Edges::ALL, "ScreenBackground");
            let prev_content = self.wrap(
                prev_content,
                ".offset",
                Kind::Offset {
                    x: -0.3 * w * e,
                    y: 0.0,
                },
                Draw::None,
            );
            let top_bg = Self::screen_bg(env, is_list);
            let top_content = self.behind_extended(filled, top_bg, Edges::ALL, "ScreenBackground");
            let top_content = self.wrap(
                top_content,
                ".offset",
                Kind::Offset {
                    x: w * (1.0 - e),
                    y: 0.0,
                },
                Draw::None,
            );
            filled = self.container(
                &format!("{p}/transition"),
                "ZStack",
                Kind::ZStack {
                    alignment: Alignment::CENTER,
                },
                vec![prev_content, top_content],
            );
        }
        let title = top.title;
        // No large titles in a compact vertical size class (landscape iPhone).
        let inline = top.inline || self.compact_height;
        let (top_items, bottom): (Vec<ToolbarEntry>, Vec<ToolbarEntry>) = top
            .toolbar
            .into_iter()
            .filter(|t| t.placement != "keyboard")
            .partition(|t| !matches!(t.placement.as_str(), "bottomBar" | "status"));
        let mut column = Vec::new();
        if !bar_hidden {
            column.push(self.nav_bar(
                title.as_deref(),
                inline,
                &top_items,
                back.as_deref(),
                &nav_env,
                p,
            ));
        }
        let b = self.bar();
        if let Some(t) = title.as_deref().filter(|_| !inline && !bar_hidden) {
            let mut te = nav_env.clone();
            te.foreground = None;
            te.font = FontDesc {
                base: Some(FontBase::Style(TextStyle::LargeTitle)),
                weight: Some(700.0),
                ..FontDesc::default()
            };
            te.line_limit = Some(1);
            let text = self.text_node(t, &te, &format!("{p}/title"));
            let insets = self.large_title_insets(t, te.font_spec().size);
            let padded = self.padded(text, insets);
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
        if let Some(search) = top.search.as_ref().filter(|_| !bar_hidden) {
            let mut pinned = nav_env.clone();
            pinned.dynamic_type = DynamicTypeSize::Large;
            let large = title.is_some() && !inline;
            column.push(self.search_field(search, &pinned, p, large));
        }
        if let Some(fill) = look.background().filter(|_| !bar_hidden) {
            let bars = self.vstack(
                &format!("{p}/bars"),
                std::mem::take(&mut column),
                Some(0.0),
                HAlign::Leading,
            );
            column.push(self.behind_extended(bars, fill, Edges::TOP, "ToolbarBackground"));
        }
        for &c in &column {
            self.bring_to_front(c);
        }
        column.push(filled);
        if !bottom.is_empty() && top.bars.bottom.hidden != Some(true) {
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
        if depth > 0 {
            self.prop(stack, "depth", depth.to_string());
        }
        // iOS 26 starts the navigation bar at the top safe-area inset.
        let lift = if b.glass.is_some() || bar_hidden {
            0.0
        } else {
            self.screen.safe_area.y - self.nav_bar_top
        };
        let stack = if lift > 0.0 {
            self.wrap(stack, ".navigationBar", Kind::BarTop { lift }, Draw::None)
        } else {
            stack
        };
        self.behind_extended(
            stack,
            Self::screen_bg(env, is_list),
            Edges::ALL,
            "NavigationBackground",
        )
    }

    /// The padding of the large title `title` set at `size` points. The label is a `UILabel`:
    /// the space around it is what its line leaves of the title view at the default text size,
    /// and a line in Arabic script is taller ([`SF_ARABIC_LABEL_LINE_HEIGHT`]). That growth goes
    /// below the text, whose baseline stays where a Latin title has it (not recorded).
    fn large_title_insets(&self, title: &str, size: f32) -> Insets {
        let b = self.bar();
        let scale = self.scale.max(1.0);
        let line = |size: f32, per_em: f32| (size * per_em * scale).ceil() / scale;
        let default_size = style_spec(TextStyle::LargeTitle).size;
        let space = (b.large_title_height - line(default_size, SF_LINE_HEIGHT)).max(0.0);
        let top = (space / 2.0 - b.large_title_lift).max(0.0);
        let growth = if has_arabic_script(title) {
            line(size, SF_ARABIC_LABEL_LINE_HEIGHT) - line(size, SF_LINE_HEIGHT)
        } else {
            0.0
        };
        let margin = b.large_title_margin;
        Insets::new(top, margin, space - top + growth, margin)
    }

    /// Builds one screen of a navigation stack in `scope`, collecting its title, toolbar,
    /// search field and back-button option.
    fn screen(&mut self, content: &Value, env: &Env, path: &str, scope: Scope) -> ScreenParts {
        let outer_scope = std::mem::replace(&mut self.scope, scope);
        let appear_mark = self.appear.len();
        let lists = self.list_tops.len();
        let disappear_mark = self.disappear.len();
        self.nav_title = None;
        self.nav_inline = None;
        self.toolbar.clear();
        self.search = None;
        self.back_hidden = false;
        self.bars = BarOpts::default();
        let kids = self.build_arg(content, env, path);
        let parts = ScreenParts {
            kids,
            title: self.nav_title.take(),
            inline: self.nav_inline.take().unwrap_or(false),
            toolbar: std::mem::take(&mut self.toolbar),
            search: self.search.take(),
            back_hidden: std::mem::take(&mut self.back_hidden),
            bars: std::mem::take(&mut self.bars),
            appear_mark,
            disappear_mark,
        };
        if parts.title.is_some() && !parts.inline && !self.compact_height {
            self.lists_under_large_title(lists);
        }
        self.scope = outer_scope;
        parts
    }

    /// The elements of a `path` binding: an array, or a `NavigationPath`.
    fn path_elements(&mut self, b: &Value) -> Vec<Value> {
        let v = self.interp.read_binding(b);
        let v = match &v {
            Value::Array(_) => v,
            Value::Struct(_) => self.interp.read_member(&v, "elements"),
            _ => return Vec::new(),
        };
        match v {
            Value::Array(items) => items.iter().cloned().collect(),
            _ => Vec::new(),
        }
    }

    /// The view `navigationDestination(for:)` builds for a pushed value (a placeholder and a
    /// warning when no destination matches its type).
    fn destination_view(&mut self, v: &Value) -> Value {
        let key = type_key(self.interp, v);
        let dest = self
            .nav_ctx
            .last()
            .and_then(|c| c.destinations.iter().rev().find(|(k, _)| *k == key))
            .map(|(_, f)| f.clone());
        match dest {
            Some(f) => self.interp.call_closure(&f, vec![v.clone()]),
            None => {
                self.diag(
                    "navigation.no-destination",
                    Severity::Warning,
                    Category::Runtime,
                    format!(
                        "A value of type `{key}` was pushed but no `navigationDestination(for: {key}.self)` is declared in the stack; the screen shows a placeholder."
                    ),
                );
                self.interp
                    .opaque_value(format!("No destination for `{key}`"))
            }
        }
    }

    /// `true` if the content of a screen is a list or form (grouped background).
    fn is_list_content(&self, kids: &[NodeId]) -> bool {
        let [first] = kids else { return false };
        let mut k = *first;
        for _ in 0..16 {
            let Some(node) = self.tree.get(k) else {
                return false;
            };
            if node.id.ends_with(":List")
                || node.id.ends_with(":Form")
                || node.name == ".background"
            {
                return true;
            }
            // A bar added by `.safeAreaInset` does not change what the screen is made of.
            let content = if node.name == ".safeAreaInset" {
                node.children
                    .iter()
                    .find(|&&c| self.tree.get(c).is_some_and(|n| n.name == ".frame"))
            } else {
                None
            };
            k = match (content, node.children.as_slice()) {
                (Some(&c), _) => c,
                (None, [only]) if node.name == ".frame" || node.id.ends_with("|safeAreaInset") => {
                    *only
                }
                _ => return false,
            };
        }
        false
    }

    /// The content of a screen, filling the space under the bars.
    fn screen_content(&mut self, kids: Vec<NodeId>, path: &str) -> NodeId {
        let content = self.vstack_or_single(path, kids);
        let content = match content.first() {
            Some(&c) => c,
            None => self.push(ViewNode::new(
                format!("{path}/empty"),
                "EmptyView",
                Kind::Passthrough,
                Draw::None,
            )),
        };
        self.screen_area(content, "Content")
    }

    /// `content` in the area a screen's bars leave it: as large as proposed, whatever the
    /// content needs, and a safe area of its own.
    fn screen_area(&mut self, content: NodeId, name: &str) -> NodeId {
        let id = self.wrap(
            content,
            name,
            Kind::FlexFrame(FlexFrame {
                min_width: Some(0.0),
                min_height: Some(0.0),
                max_width: Some(f32::INFINITY),
                max_height: Some(f32::INFINITY),
                ..FlexFrame::default()
            }),
            Draw::None,
        );
        if let Some(node) = self.tree.nodes.get_mut(id) {
            node.safe_region = true;
        }
        id
    }

    /// Draws `id` over its siblings ([`ViewNode::in_front`]).
    fn bring_to_front(&mut self, id: NodeId) {
        if let Some(node) = self.tree.nodes.get_mut(id) {
            node.in_front = true;
        }
    }

    /// The background of a screen: grouped for lists and forms.
    fn screen_bg(env: &Env, is_list: bool) -> Fill {
        Fill::Color(if is_list {
            env.color("systemGroupedBackground")
        } else {
            env.color("systemBackground")
        })
    }

    /// The 44 pt bar: leading and trailing toolbar items, and the inline title or the
    /// `.principal` item in the middle.
    fn nav_bar(
        &mut self,
        title: Option<&str>,
        inline: bool,
        items: &[ToolbarEntry],
        back: Option<&str>,
        env: &Env,
        p: &str,
    ) -> NodeId {
        let b = self.bar();
        let mut bar_env = env.clone();
        bar_env.in_bar = true;
        // UIKit bars keep their size at every Dynamic Type size (large titles grow).
        bar_env.dynamic_type = DynamicTypeSize::Large;
        bar_env.in_list = false;
        bar_env.foreground = None;
        bar_env.font = FontDesc::default();
        let mut leading = Vec::new();
        let mut trailing = Vec::new();
        let mut principal = Vec::new();
        if let Some(back) = back {
            leading.push(self.back_button(back, env, p));
        }
        if b.glass.is_some() && bar_env.tint.is_none() {
            // iOS 26 draws bar items in the label color on their glass.
            bar_env.tint = Some(env.color("label"));
        }
        for it in items {
            let mut e = bar_env.clone();
            e.bar_side = match it.placement.as_str() {
                "topBarLeading" | "navigationBarLeading" | "cancellationAction" | "navigation" => {
                    BarSide::Leading
                }
                "principal" => BarSide::Middle,
                _ => BarSide::Trailing,
            };
            if it.placement == "confirmationAction" {
                e.font.weight = Some(600.0);
            }
            let mut kids = self.build_arg(&it.content, &e, &it.path);
            if let Some(g) = b.glass {
                // iOS 26: the views of one group share a capsule.
                let path = format!("{}/glassGroup", it.path);
                kids = vec![self.glass_bar_group(kids, g.item_height, g.item_inset, &e, &path)];
            }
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
        // iOS 26: a 44 pt item row with space below it (and above it in landscape, where
        // the bar starts below the screen top although the safe area does not).
        let (row_height, above, below) = match b.glass {
            Some(g) if self.compact_height => (g.item_height, g.compact.nav_top, g.bar_bottom),
            Some(g) => (g.item_height, 0.0, g.bar_bottom),
            None => (b.nav_bar_height, 0.0, 0.0),
        };
        let row = self.wrap(
            row,
            "NavigationBar",
            Kind::FlexFrame(FlexFrame {
                max_width: Some(f32::INFINITY),
                min_height: Some(row_height),
                max_height: Some(row_height),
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
        let row = match center {
            Some(c) => {
                let c = self.padded(c, Insets::new(0.0, 80.0, 0.0, 80.0));
                self.overlaid(row, c, Alignment::CENTER)
            }
            None => row,
        };
        if above > 0.0 || below > 0.0 {
            self.padded(row, Insets::new(above, 0.0, below, 0.0))
        } else {
            row
        }
    }

    /// The back button: a chevron and the previous screen's title, in the tint color.
    fn back_button(&mut self, title: &str, env: &Env, p: &str) -> NodeId {
        let glass = self.bar().glass;
        let tint = Fill::Color(match (glass, env.tint) {
            (Some(_), None) => env.color("label"),
            _ => env.accent(),
        });
        let e = Self::symbol_env(env, 17.0, Some(600.0));
        let chevron = self.symbol_node(
            env.chevron(false),
            &e,
            &format!("{p}/back/chevron"),
            Some(tint.clone()),
        );
        let row = if let Some(g) = glass {
            // iOS 26: a chevron alone in a glass circle (the title is in the tree only).
            self.glass_bar_item(chevron, g.item_height, g.item_inset, env)
        } else {
            let mut te = env.clone();
            te.line_limit = Some(1);
            let text = self.styled_text(
                title,
                &te,
                &format!("{p}/back/title"),
                Some(TextStyle::Body),
                None,
                Some(tint),
            );
            self.hstack(
                &format!("{p}/back/row"),
                vec![chevron, text],
                Some(3.0),
                VAlign::Center,
            )
        };
        let mut node = ViewNode::new(
            format!("{p}/back"),
            "BackButton",
            Kind::Passthrough,
            Draw::None,
        );
        node.children.push(row);
        node.props.push((String::new(), quote(title)));
        let id = self.push(node);
        self.make_tappable(
            id,
            Action::Pop {
                stack: p.to_owned(),
            },
        );
        id
    }

    /// The search field of `.searchable`: the bound text (or the prompt), editable.
    fn search_field(&mut self, search: &Search, env: &Env, p: &str, large: bool) -> NodeId {
        let b = self.bar();
        let sm = b.search;
        let prompt = search.prompt.as_str();
        let secondary = Fill::Color(env.color("secondaryLabel"));
        let e = Self::symbol_env(env, sm.icon_size, Some(500.0));
        let icon = self.symbol_node(
            "magnifyingglass",
            &e,
            &format!("{p}/search/icon"),
            Some(Fill::Color(env.color(sm.icon_color))),
        );
        let id = format!("{p}/search");
        let value = match &search.binding {
            Some(b) => match self.interp.read_binding(b) {
                Value::Str(s) => s.to_string(),
                _ => String::new(),
            },
            None => String::new(),
        };
        let focused = search.binding.is_some() && self.field_focused(&id, env);
        let mut te = env.clone();
        te.line_limit = Some(1);
        te.font = FontDesc {
            base: Some(FontBase::Style(TextStyle::Body)),
            ..FontDesc::default()
        };
        te.foreground = None;
        let text = self.field_text(
            &id,
            &value,
            prompt,
            false,
            focused,
            &te,
            secondary,
            &format!("{p}/search/prompt"),
        );
        let row = self.hstack(
            &format!("{p}/search/row"),
            vec![icon, text],
            Some(6.0),
            VAlign::Center,
        );
        let row = self.padded(row, Insets::new(0.0, sm.padding, 0.0, sm.padding));
        let row = self.wrap(
            row,
            "SearchField",
            Kind::FlexFrame(FlexFrame {
                max_width: Some(f32::INFINITY),
                min_height: Some(sm.height),
                max_height: Some(sm.height),
                alignment: Alignment::new(HAlign::Leading, VAlign::Center),
                ..FlexFrame::default()
            }),
            Draw::None,
        );
        let field = self.behind(
            row,
            ShapeKind::RoundedRect {
                radius: sm.radius,
                continuous: true,
            },
            Fill::Color(env.color(sm.fill)),
            "SearchFieldBackground",
        );
        self.prop(field, "prompt", quote(prompt));
        let mut insets = sm.insets;
        if !large && b.glass.is_none() {
            // Under an inline title the field is lower in the same height.
            insets.top += 14.0 / 3.0;
            insets.bottom -= 14.0 / 3.0;
        }
        let padded = self.padded(field, insets);
        let mut node = ViewNode::new(id.clone(), "SearchField", Kind::Passthrough, Draw::None);
        node.children.push(padded);
        node.props.push(("text".to_owned(), quote(&value)));
        let node = self.push(node);
        if let Some(b) = &search.binding {
            self.register_field(&id, (b.clone(), None), env, false);
            self.make_tappable(node, Action::Focus(id.clone()));
        }
        node
    }

    /// The bottom toolbar: its items spread across a translucent bar.
    fn bottom_bar(&mut self, items: &[ToolbarEntry], env: &Env, p: &str) -> NodeId {
        let b = self.bar();
        let mut e = env.clone();
        e.in_bar = true;
        e.dynamic_type = DynamicTypeSize::Large;
        e.in_list = false;
        e.foreground = None;
        e.font = FontDesc::default();
        if b.glass.is_some() && e.tint.is_none() {
            e.tint = Some(env.color("label"));
        }
        // Separate items spread across the bar; the views of one group sit side by side from
        // the leading edge (unless the group has its own spacers); a single view is centred.
        let mut kids = Vec::new();
        for (i, it) in items.iter().enumerate() {
            if i > 0 {
                kids.push(self.spacer(&format!("{}/gap", it.path)));
            }
            let mut built = self.build_arg(&it.content, &e, &it.path);
            if let Some(g) = b.glass {
                // The bar button's frame is centred on taller glass than in the top bar.
                let frame = g.item_height - 2.0 * g.item_inset;
                let inset = ((g.bottom_item_height - frame) / 2.0).max(0.0);
                let path = format!("{}/glassGroup", it.path);
                built = vec![self.glass_bar_group(built, g.bottom_item_height, inset, &e, &path)];
            }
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
                    // A group (on one glass capsule in iOS 26) sits at the leading edge.
                    (n.id.ends_with("/group") || n.id.contains("/glassGroup"))
                        && !n.children.iter().any(|c| has_spacer(self, c))
                });
            // A group with its own spacers fills the bar.
            let spread = (kids.first().and_then(|&k| self.tree.get(k)))
                .is_some_and(|n| n.children.iter().any(|c| has_spacer(self, c)));
            let last = self.spacer(&format!("{p}/bottom/trail"));
            if spread {
            } else if single_group {
                kids.push(last);
            } else {
                let first = self.spacer(&format!("{p}/bottom/lead"));
                kids.insert(0, first);
                kids.push(last);
            }
        }
        let row = self.hstack(&format!("{p}/bottom"), kids, Some(0.0), VAlign::Center);
        // iOS 26 (portrait): the glass hangs from near the bar's top into the bottom inset.
        let (top, valign) = match b.glass {
            Some(g) if !self.compact_height && !env.above_tab_bar => {
                (g.bottom_item_top, VAlign::Top)
            }
            _ => (0.0, VAlign::Center),
        };
        // iOS 18: the items are centred a little under the middle of the bar.
        let drop = if b.glass.is_some() || self.compact_height {
            0.0
        } else {
            14.0 / 3.0
        };
        let row = self.padded(
            row,
            Insets::new(top + drop, b.bar_item_margin, 0.0, b.bar_item_margin),
        );
        let row = self.wrap(
            row,
            "BottomBar",
            Kind::FlexFrame(FlexFrame {
                max_width: Some(f32::INFINITY),
                min_height: Some(b.bottom_bar_height),
                max_height: Some(b.bottom_bar_height),
                alignment: Alignment::new(HAlign::Center, valign),
                ..FlexFrame::default()
            }),
            Draw::None,
        );
        if b.glass.is_some() {
            // iOS 26 toolbars have no background: the items float on their glass.
            return row;
        }
        self.with_bar_chrome(row, env)
    }

    /// A bar background that extends under the home indicator, with a top hairline.
    fn with_bar_chrome(&mut self, bar: NodeId, env: &Env) -> NodeId {
        // The background runs under the bottom inset and, in landscape, the side insets.
        let edges = Edges(Edges::BOTTOM.0 | Edges::HORIZONTAL.0);
        let w = self.behind_extended(bar, Self::bar_fill(env), edges, "BarBackground");
        let path = format!("{}|hairline", self.node_id(bar));
        let line = self.push(ViewNode::new(
            path,
            "Divider",
            Kind::Divider,
            Draw::Divider(env.color("separator")),
        ));
        if let Some(n) = self.tree.nodes.get_mut(line) {
            n.ignores_safe_area = Edges::HORIZONTAL;
        }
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
                tag: tag.or_else(|| self.implicit_tag(&path)),
                badge,
                content,
                path,
            });
        }
        out
    }

    /// Title, symbol, value and content of a `Tab`.
    fn tab_of(&mut self, t: &NativeValue) -> (String, Option<String>, Option<Value>, Value) {
        // `Tab { … } label: { Label("Home", systemImage: "house") }`.
        let label = t.arg("label").cloned().map(|l| {
            let l = self.content_value(&l);
            self.tab_label(&l)
        });
        let search = member_name(t.arg("role")).as_deref() == Some("search");
        let title = match (t.arg("title"), &label) {
            (Some(v), _) => text_of_value(self.interp, &v.clone()),
            (_, Some((title, _))) => title.clone(),
            _ if search => "Search".to_owned(),
            _ => String::new(),
        };
        let icon = match (t.arg("systemImage"), label.and_then(|l| l.1)) {
            (Some(Value::Str(s)), _) => Some(s.to_string()),
            (_, Some(icon)) => Some(icon),
            _ => search.then(|| "magnifyingglass".to_owned()),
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
        let binding = n
            .arg("selection")
            .filter(|b| matches!(b, Value::Binding(_)))
            .cloned();
        let mut index = 0;
        if let Some(b) = &binding {
            let selected = self.interp.read_binding(b);
            let key = self.interp.describe_value(&selected);
            for (i, it) in items.iter().enumerate() {
                let k = it.tag.as_ref().map(|t| self.interp.describe_value(t));
                if k.as_deref() == Some(key.as_str()) {
                    index = i;
                    break;
                }
            }
        } else {
            index = self.ui.tabs.get(p).copied().unwrap_or(0);
        }
        let index = index.min(items.len().saturating_sub(1));
        // Every tab is built so that its state lives on; only the selected one is shown, and
        // the others present nothing and run no `onAppear`.
        let outer_bars = std::mem::take(&mut self.bars);
        let mut shown_bars = BarOpts::default();
        let mut content = Vec::new();
        let mut tab_env = env.clone();
        tab_env.above_tab_bar = !env.page_tabs;
        for (i, it) in items.iter().enumerate() {
            let c = it.content.clone();
            let path = it.path.clone();
            if i == index {
                self.bars = BarOpts::default();
                content = self.build_arg(&c, &tab_env, &path);
                shown_bars = std::mem::take(&mut self.bars);
            } else {
                // Its nodes are dropped: only its state matters.
                let mark = self.tree.nodes.len();
                self.hidden_tab += 1;
                let _ = self.build_arg(&c, &tab_env, &path);
                self.hidden_tab -= 1;
                self.tree.nodes.truncate(mark);
                self.deferred.retain(|d| d.node < mark);
            }
        }
        // The bars of the screen in the tab other than the tab bar are not this view's.
        self.bars = outer_bars;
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
        let filled = self.screen_area(content, "TabContent");
        let id = if env.page_tabs && env.page_dots_hidden {
            self.vstack(p, vec![filled], Some(0.0), HAlign::Center)
        } else if env.page_tabs {
            let dots = self.page_dots(items.len(), index, env, p);
            self.overlaid(filled, dots, Alignment::new(HAlign::Center, VAlign::Bottom))
        } else if shown_bars.tab.hidden == Some(true) {
            self.vstack(p, vec![filled], Some(0.0), HAlign::Center)
        } else {
            let mut bar_env = env.clone();
            if let Some(s) = shown_bars.tab.scheme {
                bar_env.scheme = s;
            }
            let mut bar = self.tab_bar(&items, index, binding.as_ref(), &bar_env, p);
            if let Some(fill) = shown_bars.tab.background()
                && self.bar().glass.is_none()
            {
                bar = self.behind_extended(bar, fill, Edges::BOTTOM, "ToolbarBackground");
            }
            if self.bar().glass.is_some() {
                // The floating tab bar shows the screen's background around it.
                let fill = self
                    .screen_fill(filled)
                    .unwrap_or_else(|| Fill::Color(env.color("systemBackground")));
                bar = self.behind_extended(bar, fill, Edges::ALL, "TabBarBackdrop");
            }
            self.vstack(p, vec![filled, bar], Some(0.0), HAlign::Center)
        };
        if let Some(node) = self.tree.nodes.get_mut(id) {
            node.name = "TabView".to_owned();
        }
        self.prop(id, "selected", index.to_string());
        id
    }

    /// The fill of the first screen background under `id` (a navigation stack's).
    fn screen_fill(&self, id: NodeId) -> Option<Fill> {
        let mut stack = vec![id];
        let mut steps = 0;
        while let Some(n) = stack.pop() {
            steps += 1;
            if steps > 512 {
                return None;
            }
            let node = self.tree.get(n)?;
            if matches!(
                node.name.as_str(),
                "NavigationBackground" | "ScreenBackground"
            ) && let Draw::Shape { fill: Some(f), .. } = &node.draw
            {
                return Some(f.clone());
            }
            // Children in reverse so the depth-first walk visits them in order.
            stack.extend(node.children.iter().rev().copied());
        }
        None
    }

    /// The tab bar: one icon (the `.fill` variant when mapped) and title per tab.
    fn tab_bar(
        &mut self,
        items: &[TabItem],
        selected: usize,
        binding: Option<&Value>,
        env: &Env,
        p: &str,
    ) -> NodeId {
        let b = self.bar();
        // iOS 26: a floating glass capsule (in landscape too, fitted to its buttons).
        let floating = b.glass;
        let mut cells = Vec::new();
        for (i, it) in items.iter().enumerate() {
            let color = if i == selected {
                env.accent()
            } else {
                env.color(b.tab_unselected)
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
                let sym = self.symbol_node(
                    &name,
                    &e,
                    &format!("{}/tabIcon", it.path),
                    Some(fill.clone()),
                );
                // UIKit centres tab icons in a box of one height so the titles line up
                // whatever each symbol's own height (ADR-0019).
                let box_height = (b.tab_icon_size * 1.1 * self.scale).round() / self.scale;
                let mut sym = self.wrap(
                    sym,
                    ".frame",
                    Kind::Frame {
                        width: None,
                        height: Some(box_height),
                        alignment: Alignment::CENTER,
                    },
                    Draw::None,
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
            // Compact tab bars (landscape) put the title beside the icon.
            let cell = if self.compact_height {
                let spacing = match floating {
                    Some(g) => g.compact.tab_item_spacing,
                    None => b.compact.tab_item_spacing,
                };
                self.hstack(
                    &format!("{}/tab", it.path),
                    kids,
                    Some(spacing),
                    VAlign::Center,
                )
            } else {
                self.vstack(&format!("{}/tab", it.path), kids, Some(2.0), HAlign::Center)
            };
            let cell = match floating {
                Some(g) => {
                    // Portrait: buttons of one width; landscape: fitted to the icon and title.
                    let (width, cell) = if self.compact_height {
                        (None, self.padded(cell, g.compact.tab_padding))
                    } else {
                        (Some(g.tab_width), cell)
                    };
                    let framed = self.wrap(
                        cell,
                        ".frame",
                        Kind::Frame {
                            width,
                            height: Some(g.tab_bar_height - 2.0 * g.tab_inset),
                            alignment: Alignment::CENTER,
                        },
                        Draw::None,
                    );
                    if i == selected {
                        self.behind(
                            framed,
                            ShapeKind::Capsule,
                            Fill::Color(env.color(g.tab_pill)),
                            "TabSelection",
                        )
                    } else {
                        framed
                    }
                }
                None => self.full_width(cell, HAlign::Center),
            };
            let mut node = ViewNode::new(
                format!("{}/tabItem", it.path),
                "TabItem",
                Kind::Passthrough,
                Draw::None,
            );
            node.children.push(cell);
            node.props.push((String::new(), quote(&it.title)));
            if i == selected {
                node.props.push(("selected".to_owned(), "true".to_owned()));
            }
            let cell = self.push(node);
            self.make_tappable(
                cell,
                Action::SelectTab {
                    key: p.to_owned(),
                    binding: binding.cloned(),
                    tag: it.tag.clone(),
                    index: i,
                },
            );
            cells.push(cell);
        }
        if let Some(g) = floating {
            // Portrait buttons overlap (94 pt wide, 86 pt apart in the iOS 26.2 Simulator);
            // landscape ones are 4 pt apart.
            let spacing = if self.compact_height {
                g.compact.tab_spacing
            } else {
                -g.tab_overlap
            };
            let row = self.hstack(&format!("{p}/tabBar"), cells, Some(spacing), VAlign::Center);
            let i = g.tab_inset;
            let row = self.padded(row, Insets::new(i, i, i, i));
            let capsule = self.on_glass(
                row,
                ShapeKind::Capsule,
                crate::glass::GlassKind::Regular,
                None,
                env,
            );
            // Portrait: the capsule hangs from the top of the 49 pt bar into the bottom inset
            // (21 pt above the screen bottom), so the content's safe area is unchanged.
            // Landscape: a 44 pt capsule fills the 44 pt bar above the 20 pt inset.
            return self.wrap(
                capsule,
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
        }
        let (top_pad, valign) = if self.compact_height {
            (0.0, VAlign::Center)
        } else {
            (6.0, VAlign::Top)
        };
        let row = self.hstack(&format!("{p}/tabBar"), cells, Some(0.0), valign);
        let row = self.padded(row, Insets::new(top_pad, 0.0, 0.0, 0.0));
        let row = self.wrap(
            row,
            "TabBar",
            Kind::FlexFrame(FlexFrame {
                max_width: Some(f32::INFINITY),
                min_height: Some(b.tab_bar_height),
                max_height: Some(b.tab_bar_height),
                alignment: Alignment::new(HAlign::Center, valign),
                ..FlexFrame::default()
            }),
            Draw::None,
        );
        self.with_bar_chrome(row, env)
    }

    /// The page indicator of a page-style `TabView`.
    fn page_dots(&mut self, count: usize, selected: usize, env: &Env, p: &str) -> NodeId {
        let d = self.bar().page_dot;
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
