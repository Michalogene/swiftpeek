//! Presentations (ROADMAP Stage 6): `sheet` / `fullScreenCover` / `popover` (a sheet on
//! iPhone), `alert`, `confirmationDialog` and menus (`Menu`, menu-style `Picker`), drawn with
//! the `ios18` look above the screen. The builder collects the presentations that are showing
//! while it builds the screen; [`Builder::present_layers`] stacks their layers on top of it.
//! Each presentation's content is built in its own [`Scope`], so `dismiss()` and the buttons of
//! alerts and dialogs close it.

use std::collections::BTreeMap;

use swiftpeek_interp::Value;
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Alignment, Edges, FlexFrame, HAlign, Insets, Kind, VAlign};
use swiftpeek_render::Color;
use swiftpeek_text::{TextAlign, TextStyle};

use crate::build::{Builder, Env, is_function, member_name};
use crate::interact::{Action, Scope, TransitionKind};
use crate::rich::{text_content, text_of_value};
use crate::style::{FontBase, FontDesc, native, number};
use crate::tree::{Draw, Fill, NodeId, ShapeKind, ViewNode};

/// Most presentations stacked at once.
const MAX_LAYERS: usize = 8;
/// Width of an alert.
const ALERT_WIDTH: f32 = 270.0;
/// Width of a menu.
const MENU_WIDTH: f32 = 250.0;

/// Kinds of presentations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PresentKind {
    /// A page sheet (also `popover` on iPhone).
    Sheet,
    /// `fullScreenCover`.
    Cover,
    /// `alert`.
    Alert,
    /// `confirmationDialog` (an action sheet).
    Dialog,
    /// A menu next to its button.
    Menu,
}

impl PresentKind {
    /// Name in the UI tree.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Sheet => "sheet",
            Self::Cover => "fullScreenCover",
            Self::Alert => "alert",
            Self::Dialog => "confirmationDialog",
            Self::Menu => "menu",
        }
    }
}

/// An item of an open menu.
#[derive(Debug, Clone)]
pub(crate) struct MenuItem {
    pub(crate) title: String,
    pub(crate) icon: Option<String>,
    pub(crate) checked: bool,
    pub(crate) destructive: bool,
    pub(crate) action: Option<Action>,
}

/// A presentation that is showing.
#[derive(Debug, Clone)]
pub(crate) struct Presentation {
    /// Identity (the modifier or menu button).
    pub(crate) key: String,
    pub(crate) kind: PresentKind,
    pub(crate) title: Option<String>,
    /// The dialog shows its title (`titleVisibility: .visible`).
    pub(crate) show_title: bool,
    /// Sheet content / alert and dialog actions.
    pub(crate) content: Option<Value>,
    pub(crate) message: Option<Value>,
    /// `sheet(item:)` item, `alert(presenting:)` data.
    pub(crate) item: Option<Value>,
    /// `isPresented` / `item` binding: closing writes `false` / `nil`.
    pub(crate) binding: Option<Value>,
    /// `onDismiss`.
    pub(crate) on_dismiss: Option<Value>,
    /// Scope of the view that declared it (runs `onDismiss`).
    pub(crate) scope: Scope,
    /// The environment at the modifier (color scheme, objects).
    pub(crate) env: Env,
    /// Items of a menu.
    pub(crate) menu: Vec<MenuItem>,
    /// The `Alert.Button`s of an `Alert` or `ActionSheet`.
    pub(crate) earlier: Vec<Value>,
}

/// A button of an alert or a dialog.
struct DialogButton {
    title: String,
    role: Option<String>,
    closure: Option<Value>,
    path: String,
}

/// A `PresentationDetent`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Detent {
    /// A part of the height of a large sheet (`.medium` is half of it).
    Fraction(f32),
    /// `.height(_:)`, in points.
    Height(f32),
}

impl Detent {
    /// The height of the sheet when a large one is `room` points high.
    pub(crate) fn height(self, room: f32) -> f32 {
        match self {
            Self::Fraction(f) => room * f.clamp(0.0, 1.0),
            Self::Height(h) => h.clamp(0.0, room.max(0.0)),
        }
    }
}

/// The detent `v` names; `None` for anything else.
pub(crate) fn detent(v: &Value) -> Option<Detent> {
    let Value::Native(n) = v else { return None };
    let amount = n.args.first().and_then(|(_, a)| number(a));
    match &*n.member {
        "medium" => Some(Detent::Fraction(0.5)),
        "large" => Some(Detent::Fraction(1.0)),
        "fraction" => amount.map(Detent::Fraction),
        "height" => amount.map(Detent::Height),
        _ => None,
    }
}

/// The buttons of an `Alert` or `ActionSheet` value.
fn earlier_buttons(a: &NativeValue) -> Vec<Value> {
    let mut out = Vec::new();
    for key in ["dismissButton", "primaryButton", "secondaryButton"] {
        out.extend(a.arg(key).filter(|b| native(b).is_some()).cloned());
    }
    if let Some(Value::Array(list)) = a.arg("buttons") {
        out.extend(list.iter().cloned());
    }
    out
}

impl Builder<'_> {
    /// Records the presentation of a `sheet` / `fullScreenCover` / `popover` / `alert` /
    /// `confirmationDialog` modifier when it is showing.
    pub(crate) fn collect_presentation(
        &mut self,
        n: &NativeValue,
        member: &str,
        env: &Env,
        path: &str,
    ) {
        let seq = self.pres_seq.entry(path.to_owned()).or_insert(0);
        *seq += 1;
        let key = format!("{path}|{member}{seq}");
        let kind = match member {
            "fullScreenCover" => PresentKind::Cover,
            "alert" => PresentKind::Alert,
            "confirmationDialog" | "actionSheet" => PresentKind::Dialog,
            _ => PresentKind::Sheet,
        };
        let (binding, item) = if let Some(b) = n.arg("isPresented").cloned() {
            if !matches!(self.interp.read_binding(&b), Value::Bool(true)) {
                return;
            }
            (Some(b), n.arg("data").cloned())
        } else if let Some(b) = n.arg("item").cloned() {
            let item = self.interp.read_binding(&b);
            if matches!(item, Value::Nil | Value::Void | Value::Opaque(_)) {
                return;
            }
            (Some(b), Some(item))
        } else {
            return;
        };
        let item = item.filter(|i| !matches!(i, Value::Nil | Value::Void));
        let title = n.arg("title").cloned().map(|t| {
            let t = self.interp.read_binding(&t);
            text_of_value(self.interp, &t)
        });
        // `alert(isPresented:error:actions:message:)`: no error, no alert.
        let error = n.arg("error").cloned();
        if matches!(error, Some(Value::Nil)) {
            return;
        }
        let title = title.or_else(|| error.as_ref().map(|e| self.interp.error_description(e)));
        let item = item.or(error);
        let mut content = n.arg("content").or_else(|| n.arg("actions")).cloned();
        let mut message = n.arg("message").cloned();
        let mut title = title;
        let mut earlier = Vec::new();
        // `alert(isPresented:) { Alert(title:message:dismissButton:) }`, `alert(item:) { … }`,
        // `actionSheet(isPresented:) { ActionSheet(title:message:buttons:) }`.
        if matches!(member, "alert" | "actionSheet")
            && let Some(c) = content.clone().filter(|_| n.arg("actions").is_none())
        {
            let alert = match &item {
                Some(item) => self.interp.call_closure(&c, vec![item.clone()]),
                None => self.content_value(&c),
            };
            if let Some(a) = native(&alert).filter(|a| matches!(&*a.ty, "Alert" | "ActionSheet")) {
                earlier = earlier_buttons(a);
                title = a
                    .arg("title")
                    .cloned()
                    .map(|t| text_of_value(self.interp, &t));
                message = a.arg("message").cloned();
                content = None;
            }
        }
        let show_title = kind != PresentKind::Dialog
            || member == "actionSheet"
            || member_name(n.arg("titleVisibility")).as_deref() == Some("visible");
        self.presentations.push(Presentation {
            key,
            kind,
            title,
            show_title,
            content,
            message,
            item,
            binding,
            on_dismiss: n.arg("onDismiss").filter(|a| is_function(a)).cloned(),
            scope: self.scope.clone(),
            env: env.clone(),
            menu: Vec::new(),
            earlier,
        });
    }

    /// `Menu`: its label as a button; tapping opens the menu of its content.
    pub(crate) fn menu(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let id = self.button(n, env, p, "Menu");
        if env.disabled {
            return id;
        }
        self.make_tappable(id, Action::OpenMenu(p.to_owned()));
        if self.ui.menus.contains(p) {
            let mut items = Vec::new();
            if let Some(c) = n.arg("content").cloned() {
                let content = self.content_value(&c);
                self.menu_items(&content, p, &mut items);
            }
            self.open_menu(p, items, env);
        }
        id
    }

    /// The items of a menu's content: buttons (with their icon and role), sections, nested
    /// content; other views become inert items with their text.
    fn menu_items(&mut self, content: &Value, key: &str, out: &mut Vec<MenuItem>) {
        let mut flat = Vec::new();
        self.flatten(content, &format!("{key}/items"), &mut flat);
        for (v, _) in flat {
            if out.len() >= 64 {
                break;
            }
            let Some(b) = native(&v) else { continue };
            match &*b.ty {
                "Button" if b.recv.is_none() => {
                    let (title, icon) = self.button_title(b);
                    let role = b.arg("role").and_then(native).map(|r| r.member.to_string());
                    out.push(MenuItem {
                        title,
                        icon,
                        checked: false,
                        destructive: role.as_deref() == Some("destructive"),
                        action: Some(Action::Run {
                            closure: b.arg("action").filter(|a| is_function(a)).cloned(),
                            close: Some(key.to_owned()),
                        }),
                    });
                }
                "Section" if b.recv.is_none() => {
                    if let Some(c) = b.arg("content").cloned() {
                        let c = self.content_value(&c);
                        self.menu_items(&c, key, out);
                    }
                }
                "Divider" => {}
                _ if b.recv.is_some() => {
                    // A modified button (`.disabled`, `.tint`…): its base.
                    if let Some(base) = b.recv.clone() {
                        self.menu_items(&base, key, out);
                    }
                }
                _ => out.push(MenuItem {
                    title: text_of_value(self.interp, &v),
                    icon: None,
                    checked: false,
                    destructive: false,
                    action: None,
                }),
            }
        }
    }

    /// Title and symbol of a button value (`title:`, `systemImage:`, a `Label` or `Text`
    /// label).
    fn button_title(&mut self, b: &NativeValue) -> (String, Option<String>) {
        let icon = match b.arg("systemImage") {
            Some(Value::Str(s)) => Some(s.to_string()),
            _ => None,
        };
        let title = match b.arg("title").or_else(|| b.arg("titleKey")) {
            Some(Value::Str(s)) => Some(s.to_string()),
            Some(Value::Native(t)) if &*t.ty == "Text" => Some(text_content(self.interp, t)),
            _ => None,
        };
        if let Some(t) = title {
            return (t, icon);
        }
        let label = match b.arg("label").cloned() {
            Some(l) => self.content_value(&l),
            None => return (String::new(), icon),
        };
        match native(&label) {
            Some(l) if &*l.ty == "Label" => {
                let t = l
                    .arg("title")
                    .cloned()
                    .map(|t| text_of_value(self.interp, &t))
                    .unwrap_or_default();
                let i = match l.arg("systemImage") {
                    Some(Value::Str(s)) => Some(s.to_string()),
                    _ => icon,
                };
                (t, i)
            }
            _ => (text_of_value(self.interp, &label), icon),
        }
    }

    /// Shows menu `key` with `items`.
    pub(crate) fn open_menu(&mut self, key: &str, menu: Vec<MenuItem>, env: &Env) {
        self.presentations.push(Presentation {
            key: key.to_owned(),
            kind: PresentKind::Menu,
            title: None,
            show_title: false,
            content: None,
            message: None,
            item: None,
            binding: None,
            on_dismiss: None,
            scope: self.scope.clone(),
            env: env.clone(),
            menu,
            earlier: Vec::new(),
        });
    }

    /// Stacks the layers of the presentations collected while building `root` (and those
    /// their contents present) above it.
    pub(crate) fn present_layers(&mut self, root: NodeId) -> NodeId {
        let mut layers = Vec::new();
        let mut i = 0;
        while i < MAX_LAYERS {
            let Some(pres) = self.presentations.get(i).cloned() else {
                break;
            };
            i += 1;
            let outer = std::mem::replace(&mut self.scope, Scope::Presentation(pres.key.clone()));
            let built = match pres.kind {
                PresentKind::Sheet | PresentKind::Cover => self.sheet_layer(&pres),
                PresentKind::Alert => self.alert_layer(&pres),
                PresentKind::Dialog => self.dialog_layer(&pres),
                PresentKind::Menu => self.menu_layer(&pres),
            };
            self.scope = outer;
            layers.extend(built);
        }
        self.presentations.truncate(i);
        if layers.is_empty() {
            return root;
        }
        let ignores = self
            .tree
            .get(root)
            .map_or(Edges::NONE, |n| n.ignores_safe_area);
        let mut kids = vec![root];
        kids.extend(layers);
        let z = self.container(
            "presentations",
            "Presentations",
            Kind::ZStack {
                alignment: Alignment::CENTER,
            },
            kids,
        );
        if let Some(n) = self.tree.nodes.get_mut(z) {
            n.ignores_safe_area = ignores;
        }
        z
    }

    /// A full-screen rectangle dimming what is below.
    fn dim(&mut self, key: &str, alpha: f32) -> NodeId {
        let d = self.shape_node(
            ShapeKind::Rect,
            Some(Fill::Color(Color::rgba(0.0, 0.0, 0.0, alpha))),
            &format!("{key}/dim"),
            "Dim",
        );
        if let Some(n) = self.tree.nodes.get_mut(d) {
            n.ignores_safe_area = Edges::ALL;
        }
        d
    }

    /// The environment presentation content starts from: the color scheme and objects of the
    /// presenting view, nothing else.
    fn presented_env(env: &Env) -> Env {
        let mut e = Env::new(env.scheme);
        e.dynamic_type = env.dynamic_type;
        e.objects.clone_from(&env.objects);
        e.values.clone_from(&env.values);
        e.tint = env.tint;
        e
    }

    /// The eased progress of a transition of presentation `key` (1 when none).
    fn presentation_progress(&self, key: &str) -> f32 {
        match &self.transition {
            Some((k, TransitionKind::Present, e)) if k == key => *e,
            _ => 1.0,
        }
    }

    /// A sheet: a card from just below the status bar to the bottom of the screen, over a
    /// dimmed screen (a full-screen cover takes the whole screen).
    fn sheet_layer(&mut self, pres: &Presentation) -> Vec<NodeId> {
        let key = &pres.key;
        let env = Self::presented_env(&pres.env);
        let content = match (&pres.content, &pres.item) {
            (Some(c), Some(item)) => self.interp.call_closure(c, vec![item.clone()]),
            (Some(c), None) => self.content_value(c),
            _ => Value::Void,
        };
        let outer = (self.detent.take(), std::mem::take(&mut self.drag_indicator));
        let kids = self.build(&content, &env, &format!("{key}/content"));
        let detent = std::mem::replace(&mut self.detent, outer.0);
        let indicator = std::mem::replace(&mut self.drag_indicator, outer.1);
        let content = match self.vstack_or_single(&format!("{key}/stack"), kids).first() {
            Some(&c) => c,
            None => self.spacer(key),
        };
        let filled = self.wrap(
            content,
            "SheetContent",
            Kind::FlexFrame(FlexFrame {
                max_width: Some(f32::INFINITY),
                max_height: Some(f32::INFINITY),
                // Like a root view, the content is centred in the sheet.
                alignment: Alignment::CENTER,
                ..FlexFrame::default()
            }),
            Draw::None,
        );
        let cover = pres.kind == PresentKind::Cover;
        let edges = if cover { Edges::ALL } else { Edges::BOTTOM };
        let card = self.behind_extended(
            filled,
            Fill::Color(env.color("systemBackground")),
            edges,
            "SheetBackground",
        );
        let card = if cover {
            card
        } else {
            let c = self.wrap(
                card,
                "Sheet",
                Kind::Passthrough,
                Draw::Clip(ShapeKind::RoundedRect {
                    radius: self.bar().sheet_radius,
                    continuous: true,
                }),
            );
            if let Some(n) = self.tree.nodes.get_mut(c) {
                n.ignores_safe_area = Edges::BOTTOM;
            }
            let b = self.bar();
            let home_button = self.screen.safe_area.max_y() >= self.screen.size.height;
            let top = if home_button {
                b.sheet_top_home_button
            } else {
                b.sheet_top
            };
            let c = if indicator {
                self.grabber(c, &env, key)
            } else {
                c
            };
            // A detent is a height above the bottom safe area, within that of a large sheet.
            let room = self.screen.safe_area.height - top;
            let top = top + detent.map_or(0.0, |d| (room - d.height(room)).max(0.0));
            let p = self.padded(c, Insets::new(top, 0.0, 0.0, 0.0));
            if let Some(n) = self.tree.nodes.get_mut(p) {
                n.ignores_safe_area = Edges::BOTTOM;
            }
            p
        };
        let e = self.presentation_progress(key);
        let card = if e < 1.0 {
            self.wrap(
                card,
                ".offset",
                Kind::Offset {
                    x: 0.0,
                    y: self.screen.size.height * (1.0 - e),
                },
                Draw::None,
            )
        } else {
            card
        };
        let mut node = ViewNode::new(
            format!("{key}/layer"),
            pres.kind.name(),
            Kind::Passthrough,
            Draw::None,
        );
        node.children.push(card);
        node.ignores_safe_area = edges;
        let layer = self.push(node);
        if cover {
            vec![layer]
        } else {
            vec![self.dim(key, 0.4 * e), layer]
        }
    }

    /// The drag indicator over the top of a sheet.
    fn grabber(&mut self, sheet: NodeId, env: &Env, key: &str) -> NodeId {
        let bar = self.shape_node(
            ShapeKind::Capsule,
            Some(Fill::Color(env.color("tertiaryLabel"))),
            &format!("{key}/grabber"),
            "Grabber",
        );
        let bar = self.sized(bar, Some(36.0), Some(5.0));
        let bar = self.padded(bar, Insets::new(5.0, 0.0, 0.0, 0.0));
        let id = self.overlaid(sheet, bar, Alignment::new(HAlign::Center, VAlign::Top));
        if let Some(n) = self.tree.nodes.get_mut(id) {
            n.ignores_safe_area = Edges::BOTTOM;
        }
        id
    }

    /// The buttons and other views of an alert's or dialog's actions.
    fn dialog_actions(
        &mut self,
        pres: &Presentation,
        env: &Env,
    ) -> (Vec<DialogButton>, Vec<NodeId>) {
        let key = &pres.key;
        let content = match (&pres.content, &pres.item) {
            (Some(c), Some(item)) if !self.interp.is_lazy_builder(c) => {
                self.interp.call_closure(c, vec![item.clone()])
            }
            (Some(c), _) => self.content_value(c),
            _ => Value::Void,
        };
        let mut flat = Vec::new();
        self.flatten(&content, &format!("{key}/actions"), &mut flat);
        let mut buttons = Vec::new();
        let mut others = Vec::new();
        for (i, b) in pres.earlier.iter().enumerate() {
            let Some(b) = native(b) else { continue };
            let role = &*b.member;
            let label = b.arg("label").cloned();
            buttons.push(DialogButton {
                title: match label {
                    Some(l) => text_of_value(self.interp, &l),
                    None => "Cancel".to_owned(),
                },
                role: matches!(role, "cancel" | "destructive").then(|| role.to_owned()),
                closure: b.arg("action").filter(|a| is_function(a)).cloned(),
                path: format!("{key}/button{i}"),
            });
        }
        for (v, path) in flat {
            match native(&v) {
                Some(b) if &*b.ty == "Button" && b.recv.is_none() => {
                    let (title, _) = self.button_title(b);
                    buttons.push(DialogButton {
                        title,
                        role: b.arg("role").and_then(native).map(|r| r.member.to_string()),
                        closure: b.arg("action").filter(|a| is_function(a)).cloned(),
                        path,
                    });
                }
                _ => {
                    let mut e = env.clone();
                    e.rounded_fields = true;
                    others.extend(self.build(&v, &e, &path));
                }
            }
        }
        (buttons, others)
    }

    /// A message closure or text, built in `env`.
    fn message_nodes(&mut self, pres: &Presentation, env: &Env) -> Vec<NodeId> {
        let Some(m) = pres.message.clone() else {
            return Vec::new();
        };
        let m = match &pres.item {
            Some(item) if !self.interp.is_lazy_builder(&m) && is_function(&m) => {
                self.interp.call_closure(&m, vec![item.clone()])
            }
            _ => self.content_value(&m),
        };
        self.build(&m, env, &format!("{}/message", pres.key))
    }

    /// One button cell of an alert or a dialog, closing it when tapped.
    fn dialog_button(
        &mut self,
        b: &DialogButton,
        key: &str,
        env: &Env,
        size: f32,
        height: f32,
        bold: bool,
    ) -> NodeId {
        let color = if b.role.as_deref() == Some("destructive") {
            env.color("red")
        } else {
            env.accent()
        };
        let mut e = env.clone();
        e.font = FontDesc {
            base: Some(FontBase::Size(size)),
            weight: bold.then_some(600.0),
            ..FontDesc::default()
        };
        e.foreground = Some(Fill::Color(color));
        e.line_limit = Some(1);
        e.text_align = TextAlign::Center;
        let t = self.text_node(&b.title, &e, &b.path);
        let cell = self.wrap(
            t,
            ".frame",
            Kind::FlexFrame(FlexFrame {
                max_width: Some(f32::INFINITY),
                min_height: Some(height),
                max_height: Some(height),
                alignment: Alignment::CENTER,
                ..FlexFrame::default()
            }),
            Draw::None,
        );
        let mut node = ViewNode::new(b.path.clone(), "Button", Kind::Passthrough, Draw::None);
        node.children.push(cell);
        if let Some(r) = &b.role {
            node.props.push(("role".to_owned(), r.clone()));
        }
        let id = self.push(node);
        self.make_tappable(
            id,
            Action::Run {
                closure: b.closure.clone(),
                close: Some(key.to_owned()),
            },
        );
        id
    }

    /// The translucent background of alerts, dialogs and menus (solid approximation).
    fn panel_fill(env: &Env) -> Fill {
        Fill::Color(if env.scheme == crate::style::Scheme::Dark {
            Color::rgb8(0x2C, 0x2C, 0x2E, 1.0)
        } else {
            Color::rgb8(0xF2, 0xF2, 0xF2, 1.0)
        })
    }

    /// A horizontal hairline.
    fn hairline(&mut self, path: &str, env: &Env) -> NodeId {
        self.push(ViewNode::new(
            format!("{path}/hairline"),
            "Divider",
            Kind::Divider,
            Draw::Divider(env.color("separator")),
        ))
    }

    /// An alert: title, message, text fields and buttons in a centered 270 pt panel.
    fn alert_layer(&mut self, pres: &Presentation) -> Vec<NodeId> {
        let key = pres.key.clone();
        let env = Self::presented_env(&pres.env);
        let (mut buttons, fields) = self.dialog_actions(pres, &env);
        if buttons.is_empty() {
            buttons.push(DialogButton {
                title: "OK".to_owned(),
                role: Some("cancel".to_owned()),
                closure: None,
                path: format!("{key}/ok"),
            });
        }
        let mut header = Vec::new();
        let mut te = env.clone();
        te.text_align = TextAlign::Center;
        if let Some(t) = pres.title.as_deref().filter(|t| !t.is_empty()) {
            let t = self.styled_text(
                t,
                &te,
                &format!("{key}/title"),
                Some(TextStyle::Headline),
                None,
                Some(Fill::Color(env.color("label"))),
            );
            header.push(t);
        }
        let mut me = te.clone();
        me.font = FontDesc {
            base: Some(FontBase::Style(TextStyle::Footnote)),
            ..FontDesc::default()
        };
        me.foreground = Some(Fill::Color(env.color("label")));
        me.quiet_foreground = true;
        header.extend(self.message_nodes(pres, &me));
        let mut column = Vec::new();
        if !header.is_empty() {
            let h = self.vstack(&format!("{key}/header"), header, Some(2.0), HAlign::Center);
            column.push(self.padded(h, Insets::new(19.0, 16.0, 15.0, 16.0)));
        }
        for f in fields {
            column.push(self.padded(f, Insets::new(0.0, 16.0, 15.0, 16.0)));
        }
        column.push(self.hairline(&format!("{key}/top"), &env));
        // Two buttons side by side (cancel leading), more stacked (cancel last).
        let cancel = buttons
            .iter()
            .position(|b| b.role.as_deref() == Some("cancel"));
        if buttons.len() == 2 {
            if cancel == Some(1) {
                buttons.swap(0, 1);
            }
            let mut row = Vec::new();
            for (i, b) in buttons.iter().enumerate() {
                if i > 0 {
                    row.push(self.hairline(&format!("{key}/sep{i}"), &env));
                }
                let bold = b.role.as_deref() == Some("cancel");
                row.push(self.dialog_button(b, &key, &env, 17.0, 44.0, bold));
            }
            let row = self.hstack(&format!("{key}/buttons"), row, Some(0.0), VAlign::Center);
            column.push(self.sized(row, None, Some(44.0)));
        } else {
            if let Some(c) = cancel {
                let b = buttons.remove(c);
                buttons.push(b);
            }
            for (i, b) in buttons.iter().enumerate() {
                if i > 0 {
                    column.push(self.hairline(&format!("{key}/sep{i}"), &env));
                }
                let bold = b.role.as_deref() == Some("cancel");
                column.push(self.dialog_button(b, &key, &env, 17.0, 44.0, bold));
            }
        }
        let panel = self.vstack(&format!("{key}/panel"), column, Some(0.0), HAlign::Center);
        let panel = self.sized(panel, Some(ALERT_WIDTH), None);
        let panel = self.behind(
            panel,
            ShapeKind::RoundedRect {
                radius: 14.0,
                continuous: true,
            },
            Self::panel_fill(&env),
            "AlertBackground",
        );
        let panel = self.wrap(
            panel,
            "Alert",
            Kind::Passthrough,
            Draw::Clip(ShapeKind::RoundedRect {
                radius: 14.0,
                continuous: true,
            }),
        );
        if let Some(t) = &pres.title {
            self.prop(panel, "title", crate::build::quote(t));
        }
        vec![self.dim(&key, 0.2), panel]
    }

    /// A confirmation dialog: an action sheet at the bottom of the screen, its buttons in one
    /// group and Cancel in another.
    fn dialog_layer(&mut self, pres: &Presentation) -> Vec<NodeId> {
        let key = pres.key.clone();
        let env = Self::presented_env(&pres.env);
        let (mut buttons, _) = self.dialog_actions(pres, &env);
        let cancel = match buttons
            .iter()
            .position(|b| b.role.as_deref() == Some("cancel"))
        {
            Some(i) => buttons.remove(i),
            None => DialogButton {
                title: "Cancel".to_owned(),
                role: Some("cancel".to_owned()),
                closure: None,
                path: format!("{key}/cancel"),
            },
        };
        let mut te = env.clone();
        te.text_align = TextAlign::Center;
        te.font = FontDesc {
            base: Some(FontBase::Style(TextStyle::Footnote)),
            ..FontDesc::default()
        };
        te.foreground = Some(Fill::Color(env.color("secondaryLabel")));
        te.quiet_foreground = true;
        let mut header = Vec::new();
        if pres.show_title
            && let Some(t) = pres.title.as_deref().filter(|t| !t.is_empty())
        {
            let mut e = te.clone();
            e.font.weight = Some(600.0);
            header.push(self.text_node(t, &e, &format!("{key}/title")));
        }
        header.extend(self.message_nodes(pres, &te));
        let mut group = Vec::new();
        if !header.is_empty() {
            let h = self.vstack(&format!("{key}/header"), header, Some(4.0), HAlign::Center);
            group.push(self.padded(h, Insets::new(14.0, 16.0, 14.0, 16.0)));
        }
        for (i, b) in buttons.iter().enumerate() {
            if i > 0 || !group.is_empty() {
                group.push(self.hairline(&format!("{key}/sep{i}"), &env));
            }
            group.push(self.dialog_button(b, &key, &env, 20.0, 57.0, false));
        }
        let mut column = Vec::new();
        if !group.is_empty() {
            let g = self.vstack(&format!("{key}/group"), group, Some(0.0), HAlign::Center);
            let g = self.behind(
                g,
                ShapeKind::RoundedRect {
                    radius: 14.0,
                    continuous: true,
                },
                Self::panel_fill(&env),
                "DialogBackground",
            );
            column.push(g);
        }
        let c = self.dialog_button(&cancel, &key, &env, 20.0, 57.0, true);
        let c = self.behind(
            c,
            ShapeKind::RoundedRect {
                radius: 14.0,
                continuous: true,
            },
            Fill::Color(env.color("secondarySystemGroupedBackground")),
            "DialogCancelBackground",
        );
        column.push(c);
        let sheet = self.vstack(&format!("{key}/sheet"), column, Some(8.0), HAlign::Center);
        let sheet = self.padded(sheet, Insets::new(0.0, 8.0, 8.0, 8.0));
        let spacer = self.spacer(&key);
        let layer = self.vstack(
            &format!("{key}/layer"),
            vec![spacer, sheet],
            Some(0.0),
            HAlign::Center,
        );
        if let Some(n) = self.tree.nodes.get_mut(layer) {
            n.name = "ConfirmationDialog".to_owned();
        }
        vec![self.dim(&key, 0.2), layer]
    }

    /// A menu: its items in a rounded panel next to the button that opened it; tapping
    /// outside closes it.
    fn menu_layer(&mut self, pres: &Presentation) -> Vec<NodeId> {
        let key = pres.key.clone();
        let env = Self::presented_env(&pres.env);
        let checks = pres.menu.iter().any(|i| i.checked);
        let mut rows = Vec::new();
        for (i, item) in pres.menu.iter().enumerate() {
            let path = format!("{key}/item{i}");
            if i > 0 {
                rows.push(self.hairline(&path, &env));
            }
            let color = if item.destructive {
                env.color("red")
            } else if item.action.is_none() {
                env.color("secondaryLabel")
            } else {
                env.color("label")
            };
            let fill = Fill::Color(color);
            let mut kids = Vec::new();
            if checks {
                let e = Self::symbol_env(&env, 15.0, Some(600.0));
                let mark = self.symbol_node(
                    "checkmark",
                    &e,
                    &format!("{path}/check"),
                    Some(fill.clone()),
                );
                let mark = self.sized(mark, Some(20.0), None);
                let mark = if item.checked {
                    mark
                } else {
                    self.wrap(mark, ".hidden", Kind::Passthrough, Draw::Hidden)
                };
                kids.push(mark);
            }
            let mut te = env.clone();
            te.line_limit = Some(1);
            kids.push(self.styled_text(
                &item.title,
                &te,
                &format!("{path}/title"),
                Some(TextStyle::Body),
                None,
                Some(fill.clone()),
            ));
            kids.push(self.spacer(&path));
            if let Some(icon) = &item.icon {
                let e = Self::symbol_env(&env, 17.0, None);
                kids.push(self.symbol_node(icon, &e, &format!("{path}/icon"), Some(fill)));
            }
            let row = self.hstack(&format!("{path}/row"), kids, Some(8.0), VAlign::Center);
            let row = self.padded(row, Insets::new(11.0, 16.0, 11.0, 16.0));
            let mut node = ViewNode::new(path.clone(), "MenuItem", Kind::Passthrough, Draw::None);
            node.children.push(row);
            node.props
                .push((String::new(), crate::build::quote(&item.title)));
            let id = self.push(node);
            if let Some(a) = item.action.clone() {
                self.make_tappable(id, a);
            }
            rows.push(id);
        }
        let panel = self.vstack(&format!("{key}/menu"), rows, Some(0.0), HAlign::Leading);
        let panel = self.sized(panel, Some(MENU_WIDTH), None);
        let panel = self.behind(
            panel,
            ShapeKind::RoundedRect {
                radius: 13.0,
                continuous: true,
            },
            Self::panel_fill(&env),
            "MenuBackground",
        );
        let panel = self.wrap(
            panel,
            ".shadow",
            Kind::Passthrough,
            Draw::Shadow {
                color: Color::rgba(0.0, 0.0, 0.0, 0.18),
                radius: 24.0,
                x: 0.0,
                y: 8.0,
            },
        );
        // Next to the button: below it, aligned on the side of the screen it is on.
        let safe = self.screen.safe_area;
        let w = self.screen.size.width;
        let anchor = self.ui.anchors.get(&key).copied().unwrap_or(safe);
        let x = if anchor.x + anchor.width / 2.0 > w / 2.0 {
            anchor.max_x() - MENU_WIDTH
        } else {
            anchor.x
        };
        let x = x.clamp(8.0, (w - MENU_WIDTH - 8.0).max(8.0));
        let y = anchor.max_y() + 6.0;
        let panel = self.wrap(
            panel,
            ".offset",
            Kind::Offset {
                x: x - safe.x,
                y: y - safe.y,
            },
            Draw::None,
        );
        let catcher = self.shape_node(
            ShapeKind::Rect,
            Some(Fill::Color(Color::CLEAR)),
            &format!("{key}/outside"),
            "MenuDismiss",
        );
        if let Some(n) = self.tree.nodes.get_mut(catcher) {
            n.ignores_safe_area = Edges::ALL;
        }
        self.make_tappable(catcher, Action::Close(key.clone()));
        let layer = self.container(
            &format!("{key}/layer"),
            "Menu",
            Kind::ZStack {
                alignment: Alignment::new(HAlign::Leading, VAlign::Top),
            },
            vec![catcher, panel],
        );
        vec![layer]
    }
}

/// Presentation keys by the node path that declared them (counts presentation modifiers
/// per view so that several alerts on one view get distinct keys).
pub(crate) type PresentationSeq = BTreeMap<String, usize>;
