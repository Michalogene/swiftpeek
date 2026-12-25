//! The static look of controls (ROADMAP Stage 5): buttons (built-in and custom styles),
//! toggles, labels, text fields, pickers (menu, segmented, inline, wheel), sliders, steppers,
//! progress views, gauges, date and color pickers, links and menus, `ContentUnavailableView`,
//! text editors, disclosure groups, group boxes and lazy grids. Metrics come from the theme
//! (`theme.rs`). Interactive controls register an [`Action`] or a [`Field`] (Stage 6).

use std::rc::Rc;

use swiftpeek_interp::Value;
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{
    Alignment, FlexFrame, GridSpec, HAlign, Kind, Size, Track, TrackSize, VAlign,
};
use swiftpeek_render::Color;
use swiftpeek_text::{SF_LINE_HEIGHT, TextStyle};

use crate::build::{
    Builder, ButtonBorder, ButtonStyle, Env, LabelStyle, PickerStyle, ProgressStyle, ToggleStyle,
    is_function, member_name, quote,
};
use crate::interact::{Action, Field};
use crate::rich::{text_content, text_of_value};
use crate::style::{self, FontBase, FontDesc, Scheme, native, number};
use crate::tree::{Draw, Fill, NodeId, ShapeKind, ViewNode, num};

/// A `Double` from a number value.
pub(crate) fn f64_of(v: &Value) -> Option<f64> {
    match v {
        Value::Int(i) => Some(*i as f64),
        Value::Double(d) if d.is_finite() => Some(*d),
        _ => None,
    }
}

/// Bounds of a range value (`12...28`), default `0...1`.
pub(crate) fn bounds(v: Option<&Value>) -> (f64, f64) {
    match v {
        Some(Value::Range(r)) => {
            let lo = r.lower.as_ref().and_then(f64_of).unwrap_or(0.0);
            let hi = r.upper.as_ref().and_then(f64_of).unwrap_or(1.0);
            (lo, hi)
        }
        _ => (0.0, 1.0),
    }
}

/// `value` as a fraction of `lo…hi`, clamped.
fn fraction(value: f64, lo: f64, hi: f64) -> f32 {
    if hi > lo {
        #[allow(clippy::cast_possible_truncation)]
        let f = ((value - lo) / (hi - lo)).clamp(0.0, 1.0) as f32;
        f
    } else {
        0.0
    }
}

/// The background of a bordered button: `.buttonBorderShape`, else what the system draws.
fn border_shape(border: ButtonBorder, capsule: bool, radius: Option<f32>) -> ShapeKind {
    match border {
        ButtonBorder::Capsule | ButtonBorder::Circle => ShapeKind::Capsule,
        ButtonBorder::Automatic if capsule => ShapeKind::Capsule,
        ButtonBorder::Automatic => ShapeKind::RoundedRect {
            radius: radius.unwrap_or(8.0),
            continuous: true,
        },
        ButtonBorder::Rounded(own) => ShapeKind::RoundedRect {
            radius: own.or(radius).unwrap_or(8.0),
            continuous: true,
        },
    }
}

/// The insets of a `.toggleStyle(.button)` in a bar.
const BAR_TOGGLE: swiftpeek_layout::Insets = swiftpeek_layout::Insets {
    top: 8.5,
    leading: 5.0,
    bottom: 8.5,
    trailing: 5.0,
};

/// A picker option: its label value and its tag.
struct PickerOption {
    label: Value,
    tag: Option<Value>,
    path: String,
}

impl Builder<'_> {
    /// The text or builder label of a control: `title:` string or `label:` content, with the
    /// `systemImage:` icon when there is one.
    pub(crate) fn control_label(&mut self, n: &NativeValue, env: &Env, p: &str) -> Vec<NodeId> {
        let title = match n.arg("title").or_else(|| n.arg("titleKey")) {
            Some(Value::Str(s)) => Some(s.to_string()),
            Some(Value::Native(t)) if &*t.ty == "Text" => Some(text_content(self.interp, t)),
            _ => None,
        };
        if let Some(Value::Str(icon)) = n.arg("systemImage") {
            let icon = icon.to_string();
            let icon_only = env.icon_only();
            let mut bar_env = env.clone();
            // Beside its title an icon keeps the size of the text.
            if env.in_bar && icon_only {
                bar_env.image_scale = 1.3;
            }
            let icon_node = self.symbol_node(&icon, &bar_env, &format!("{p}/icon"), None);
            if icon_only {
                self.hidden_title(icon_node, title);
                return vec![icon_node];
            }
            let text = self.text_node(&title.unwrap_or_default(), env, &format!("{p}/title"));
            if env.label_style == LabelStyle::TitleOnly {
                return vec![text];
            }
            let spacing = if env.in_list {
                self.theme.list.icon_spacing
            } else {
                8.0
            };
            return vec![self.hstack(
                &format!("{p}/label"),
                vec![icon_node, text],
                Some(spacing),
                VAlign::Center,
            )];
        }
        if let Some(t) = title {
            return vec![self.text_node(&t, env, &format!("{p}/title"))];
        }
        match n.arg("label").cloned() {
            Some(l) => self.build_arg(&l, env, &format!("{p}/label")),
            // iOS 26: `Button(role: .close) { … }`.
            None => match member_name(n.arg("role")).as_deref() {
                Some("close") => vec![self.symbol_node("xmark", env, &format!("{p}/icon"), None)],
                Some("confirm") => {
                    vec![self.symbol_node("checkmark", env, &format!("{p}/icon"), None)]
                }
                Some("cancel") => vec![self.text_node("Cancel", env, &format!("{p}/title"))],
                Some("destructive") => vec![self.text_node("Delete", env, &format!("{p}/title"))],
                _ => Vec::new(),
            },
        }
    }

    /// Records the title an icon-only label does not draw: VoiceOver reads it, and a tap can
    /// name it.
    fn hidden_title(&mut self, icon: NodeId, title: Option<String>) {
        if let Some(t) = title.filter(|t| !t.is_empty()) {
            self.prop(icon, crate::HIDDEN_TITLE, quote(&t));
        }
    }

    /// The label of a control that sits beside its value (toggle, picker, stepper, date and
    /// color pickers): nothing under `.labelsHidden()`.
    fn field_label(&mut self, n: &NativeValue, env: &Env, p: &str) -> Vec<NodeId> {
        if env.labels_hidden {
            Vec::new()
        } else {
            self.control_label(n, env, p)
        }
    }

    /// `Button`, and the controls that look like one (`Link`, `Menu`, `ShareLink`,
    /// `EditButton`).
    pub(crate) fn button(&mut self, n: &NativeValue, env: &Env, p: &str, name: &str) -> NodeId {
        let role = n.arg("role").and_then(native).map(|r| r.member.to_string());
        let destructive = role.as_deref() == Some("destructive");
        if let Some(style) = env.custom_button.clone() {
            return self.custom_button(n, &style, role, env, p, name);
        }
        let tint = if destructive {
            env.color("red")
        } else {
            env.accent()
        };
        // `.plain` keeps the label's own colors; automatic buttons in lists and bars and
        // `.borderless` ones tint it.
        let explicit_plain = env.button_style == ButtonStyle::Plain;
        let style = match env.button_style {
            ButtonStyle::Automatic if env.in_list || env.in_bar => ButtonStyle::Plain,
            ButtonStyle::Borderless => ButtonStyle::Plain,
            other => other,
        };
        let mut label_env = env.clone();
        let disabled_fg = env.color("tertiaryLabel");
        let disabled_fg = if env.on_material {
            disabled_fg.with_opacity(0.55)
        } else {
            disabled_fg
        };
        label_env.foreground = Some(Fill::Color(match style {
            _ if env.disabled => disabled_fg,
            ButtonStyle::Prominent | ButtonStyle::GlassProminent => Color::WHITE,
            ButtonStyle::Glass => env.color("label"),
            _ => tint,
        }));
        // `Button(…).foregroundStyle(.red)`: the label takes it, whatever the button's style.
        if let Some(f) = &env.foreground
            && !env.quiet_foreground
        {
            label_env.foreground = Some(match f {
                Fill::Color(c) if env.disabled => Fill::Color(c.with_opacity(0.5)),
                f => f.clone(),
            });
        }
        // The lines of a label on a background are centred.
        if matches!(style, ButtonStyle::Bordered | ButtonStyle::Prominent) {
            label_env.text_align = swiftpeek_text::TextAlign::Center;
        }
        if explicit_plain && !env.disabled {
            label_env.foreground = env.foreground.clone();
        }
        // A small bordered button draws its label in the subheadline style.
        if matches!(
            style,
            ButtonStyle::Bordered
                | ButtonStyle::Prominent
                | ButtonStyle::Glass
                | ButtonStyle::GlassProminent
        ) && env.control_size == 1
            && label_env.font.base.is_none()
        {
            label_env.font.base = Some(FontBase::Style(TextStyle::Subheadline));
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
            let size = env.control_size.min(4);
            let m = self.theme.button;
            let fill = match style {
                _ if env.disabled && env.on_material => {
                    // Lighter than a light bar, black on a dark one.
                    let c = env.color("systemBackground");
                    Fill::Color(c.with_opacity(if env.scheme == Scheme::Dark {
                        1.0
                    } else {
                        0.35
                    }))
                }
                _ if env.disabled => Fill::Color(env.color(m.bordered_fill)),
                ButtonStyle::Prominent => Fill::Color(tint),
                _ => Fill::Color(match env.tint {
                    Some(tint) => tint.with_opacity(m.bordered_tint_opacity),
                    None => env.color(m.bordered_fill),
                }),
            };
            let mut insets = m.insets.get(size).copied().unwrap_or_default();
            let shape = match env.button_border {
                ButtonBorder::Circle => {
                    // As wide as it is high around a symbol.
                    if let Some(side) = self.symbol_side(root) {
                        root = self.sized(root, Some(side), Some(side));
                        insets.leading = insets.top;
                        insets.trailing = insets.bottom;
                        ShapeKind::Circle
                    } else {
                        ShapeKind::Capsule
                    }
                }
                border => border_shape(border, m.capsule, m.radius.get(size).copied()),
            };
            let padded = self.padded(root, insets);
            root = self.behind(padded, shape, fill, "ButtonBackground");
        } else if matches!(style, ButtonStyle::Glass | ButtonStyle::GlassProminent) {
            let size = env.control_size.min(4);
            let insets = self
                .theme
                .button
                .glass_insets
                .get(size)
                .copied()
                .unwrap_or_default();
            let padded = self.padded(root, insets);
            let tint = (style == ButtonStyle::GlassProminent && !env.disabled).then_some(tint);
            root = self.on_glass(
                padded,
                ShapeKind::Capsule,
                crate::glass::GlassKind::Regular,
                tint,
                env,
            );
        } else if env.in_bar {
            if let Some(g) = self.bar().glass {
                // iOS 26: a bar button's frame is its glass less 4 pt on every side, its
                // label 12 pt from the frame's sides ("Cancel" is 76.67 × 36 pt in the
                // iOS 26.2 Simulator), an icon 4 pt.
                let side = if self.is_symbol_only(root) {
                    4.0
                } else {
                    g.button_padding
                };
                let h = g.item_height - 2.0 * g.item_inset;
                root = self.padded(root, swiftpeek_layout::Insets::new(0.0, side, 0.0, side));
                root = self.wrap(
                    root,
                    ".frame",
                    Kind::Frame {
                        width: None,
                        height: Some(h),
                        alignment: Alignment::CENTER,
                    },
                    Draw::None,
                );
            } else {
                // A bar button's frame is 4 pt larger than its label on every side (iOS 18
                // Simulator: "Cancel" is 28.33 pt high at body size), but its label touches the
                // edge of the frame on the outer side of the bar.
                let (l, t) = env.bar_side.insets();
                root = self.padded(root, swiftpeek_layout::Insets::new(4.0, l, 4.0, t));
            }
        }
        let mut node = ViewNode::new(p.to_owned(), name, Kind::Passthrough, Draw::None);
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
        self.register_button(n, env, p);
        id
    }

    /// Registers the action of a button (and the presentation it closes, in alerts, dialogs
    /// and menus).
    fn register_button(&mut self, n: &NativeValue, env: &Env, p: &str) {
        if env.disabled {
            return;
        }
        let action = n.arg("action").filter(|a| is_function(a)).cloned();
        if action.is_some() || env.close.is_some() || &*n.ty == "PhotosPicker" {
            self.register(
                p,
                Action::Run {
                    closure: action,
                    close: env.close.clone(),
                },
            );
        }
    }

    /// A button drawn by a custom `ButtonStyle`: `style.makeBody(configuration:)` with the
    /// label, `isPressed: false` and the role.
    fn custom_button(
        &mut self,
        n: &NativeValue,
        style: &Value,
        role: Option<String>,
        env: &Env,
        p: &str,
        name: &str,
    ) -> NodeId {
        let label = match (n.arg("title"), n.arg("label")) {
            (Some(Value::Str(s)), _) => match n.arg("systemImage") {
                Some(icon) => Value::native(
                    "Label",
                    "init",
                    None,
                    vec![
                        (Rc::from("title"), Value::Str(s.clone())),
                        (Rc::from("systemImage"), icon.clone()),
                    ],
                ),
                None => Value::native(
                    "Text",
                    "init",
                    None,
                    vec![(Rc::from("content"), Value::Str(s.clone()))],
                ),
            },
            (_, Some(l)) => {
                let l = l.clone();
                self.content_value(&l)
            }
            _ => Value::Void,
        };
        let role = match role {
            Some(r) => Value::native("ButtonRole", &r, None, Vec::new()),
            None => Value::Nil,
        };
        let config = Value::native(
            "ButtonStyleConfiguration",
            "init",
            None,
            vec![
                (Rc::from("label"), label),
                (Rc::from("isPressed"), Value::Bool(false)),
                (Rc::from("role"), role),
            ],
        );
        let outer_values = self.interp.set_environment(env.values.clone());
        let style = self.inject(style, env);
        let style = self.bind_state(style, &format!("{p}.style"));
        let body = self
            .interp
            .call_method(&style, "makeBody", vec![("configuration", config)]);
        self.interp.set_environment(outer_values);
        let mut e = env.clone();
        e.custom_button = None;
        e.foreground = env.foreground.clone();
        let kids = self.build(&body, &e, &format!("{p}/body"));
        let kids = self.vstack_or_single(&format!("{p}/content"), kids);
        let mut node = ViewNode::new(p.to_owned(), name, Kind::Passthrough, Draw::None);
        node.children = kids;
        node.tappable = !env.disabled;
        let id = self.push(node);
        self.register_button(n, env, p);
        id
    }

    /// `Toggle`: a label and a switch (or a bordered button with `.toggleStyle(.button)`).
    pub(crate) fn toggle(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let binding = n.arg("isOn").cloned();
        let on = binding
            .as_ref()
            .map(|b| self.interp.read_binding(b))
            .is_some_and(|v| matches!(v, Value::Bool(true)));
        let content = if env.toggle_style == ToggleStyle::Button {
            let tint = env.accent();
            // Tinted like a bordered button; in a bar, a full square.
            let full = on && env.in_bar;
            let mut le = env.clone();
            le.foreground = Some(Fill::Color(if full { Color::WHITE } else { tint }));
            let label = self.control_label(n, &le, p);
            let label = self.vstack_or_single(&format!("{p}/content"), label);
            let label = match label.first() {
                Some(&l) => l,
                None => self.text_node("", env, p),
            };
            let size = env.control_size.min(4);
            let m = self.theme.button;
            let insets = m.insets.get(size).copied().unwrap_or_default();
            let bar = env.in_bar && self.bar().glass.is_none();
            let padded = self.padded(label, if bar { BAR_TOGGLE } else { insets });
            let radius = m.radius.get(size).copied().unwrap_or(8.0);
            let radius = if bar { 4.0 } else { radius };
            let shape = border_shape(env.button_border, m.capsule, Some(radius));
            if on {
                let fill = if full {
                    tint
                } else {
                    tint.with_opacity(m.bordered_tint_opacity)
                };
                self.behind(padded, shape, Fill::Color(fill), "ButtonBackground")
            } else {
                padded
            }
        } else {
            let mut row = self.field_label(n, env, p);
            // iOS 26: in a list row the toggle is as high as its label, the switch centred
            // on it (a 20.33 pt frame around a 28 pt switch in the iOS 26.2 Simulator).
            let overflow = env.in_list && self.theme.control.list_row_compact && !row.is_empty();
            // Without its label, the control is only as wide as the switch.
            if !env.labels_hidden {
                row.push(self.spacer(p));
            }
            let tint = env.tint.unwrap_or_else(|| env.color("green"));
            let off = env.color("secondarySystemFill");
            let switch = self.fixed_leaf(
                &format!("{p}/switch"),
                "Switch",
                self.theme.control.switch_size,
                Draw::Switch {
                    on,
                    tint,
                    off,
                    track: (
                        self.theme.control.switch_size.width,
                        self.theme.control.switch_size.height,
                    ),
                    knob: self.theme.control.switch_knob_width,
                },
            );
            // The label of a disabled switch keeps its color.
            let switch = if env.disabled {
                self.wrap(switch, ".opacity", Kind::Passthrough, Draw::Opacity(0.5))
            } else {
                switch
            };
            row.push(if overflow {
                self.sized(switch, None, Some(0.0))
            } else {
                switch
            });
            self.hstack(&format!("{p}/row"), row, Some(0.0), VAlign::Center)
        };
        let content = if env.disabled && env.toggle_style == ToggleStyle::Button {
            self.wrap(content, ".opacity", Kind::Passthrough, Draw::Opacity(0.4))
        } else {
            content
        };
        let mut node = ViewNode::new(p.to_owned(), "Toggle", Kind::Passthrough, Draw::None);
        node.children.push(content);
        node.props.push(("isOn".to_owned(), on.to_string()));
        node.tappable = !env.disabled && binding.is_some();
        let id = self.push(node);
        if let Some(b) = binding
            && !env.disabled
        {
            self.register(p, Action::Toggle(b));
        }
        id
    }

    /// `Label`: icon and title (in a list, the icon sits in a fixed column and takes the
    /// tint).
    pub(crate) fn label(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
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
        // In a list a label puts its icon in the icon column and tints it, in a stack and with
        // a font of its own too (iOS 18.5: `ProbeRows`).
        let row_label = env.in_list;
        let icon_fill =
            (env.in_list && env.foreground.is_none()).then(|| Fill::Color(env.accent()));
        let mut icon_env = env.clone();
        if env.in_bar && env.icon_only() {
            icon_env.image_scale = 1.3;
        } else if row_label {
            // A list row's label icon is drawn at the large scale (rows of a `Label` are
            // 27 pt high in the iOS 18 Simulator).
            icon_env.image_scale = crate::build::IMAGE_SCALE_LARGE;
        }
        let icon = match (n.arg("systemImage"), n.arg("image"), n.arg("icon")) {
            (Some(Value::Str(s)), _, _) => {
                Some(self.symbol_node(&s.clone(), &icon_env, &format!("{p}/icon"), icon_fill))
            }
            (_, Some(Value::Str(s)), _) => {
                let img = Value::native(
                    "Image",
                    "init",
                    None,
                    vec![(Rc::from("name"), Value::Str(s.clone()))],
                );
                self.build(&img, env, &format!("{p}/icon")).first().copied()
            }
            (_, _, Some(i)) => {
                let i = i.clone();
                let mut e = icon_env.clone();
                if let Some(f) = &icon_fill {
                    e.foreground = Some(f.clone());
                }
                self.build_arg(&i, &e, &format!("{p}/icon"))
                    .first()
                    .copied()
            }
            _ => None,
        };
        let icon_only = env.icon_only();
        let kids = match (icon, env.label_style) {
            (Some(i), _) if icon_only => {
                let title = match n.arg("title") {
                    Some(Value::Str(s)) => Some(s.to_string()),
                    _ => None,
                };
                self.hidden_title(i, title);
                vec![i]
            }
            (_, LabelStyle::TitleOnly) | (None, _) => vec![title],
            (Some(i), _) if row_label => {
                let column = self.theme.list.icon_width;
                // iOS 26: the row is as high as the title, the icon centred on it.
                let height = self.theme.list.label_icon_overflows.then_some(0.0);
                let i = self.sized(i, Some(column), height);
                vec![i, title]
            }
            (Some(i), _) => vec![i, title],
        };
        let spacing = if row_label {
            self.theme.list.icon_spacing
        } else {
            6.0
        };
        let id = self.container(
            p,
            "Label",
            Kind::Stack {
                axis: swiftpeek_layout::Axis::Horizontal,
                alignment: Alignment::CENTER,
                spacing: Some(spacing),
            },
            kids,
        );
        if let Some(Value::Str(s)) = n.arg("title") {
            self.prop(id, "", quote(s));
        }
        id
    }

    /// `true` if field `id` has the focus. A `focused(_:)` binding drives the focus both
    /// ways: the session focus follows it, and tapping the field writes it.
    pub(crate) fn field_focused(&mut self, id: &str, env: &Env) -> bool {
        let bound = env.focus.clone().map(|(b, eq)| {
            let v = self.interp.read_binding(&b);
            match eq {
                Some(eq) => {
                    !matches!(v, Value::Nil)
                        && self.interp.describe_value(&v) == self.interp.describe_value(&eq)
                }
                None => matches!(v, Value::Bool(true)),
            }
        });
        match bound {
            Some(true) => {
                if self.ui.focus.as_deref() != Some(id) {
                    self.ui.focus = Some(id.to_owned());
                    self.ui.carets.remove(id);
                }
                true
            }
            Some(false) => {
                if self.ui.focus.as_deref() == Some(id) {
                    self.ui.focus = None;
                }
                false
            }
            None => self.ui.focus.as_deref() == Some(id),
        }
    }

    /// Registers an editable field (typing writes `binding`).
    pub(crate) fn register_field(
        &mut self,
        id: &str,
        (binding, format): (Value, Option<Value>),
        env: &Env,
        multiline: bool,
    ) {
        if self.hidden_tab > 0 {
            return;
        }
        self.fields.insert(
            id.to_owned(),
            Field {
                binding,
                format,
                on_submit: env.on_submit.clone(),
                focus: env.focus.clone(),
                multiline,
                scope: self.scope.clone(),
            },
        );
    }

    /// The text of an editable field: the value, with the caret when focused, or the prompt
    /// in the placeholder color.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn field_text(
        &mut self,
        id: &str,
        value: &str,
        prompt: &str,
        secure: bool,
        focused: bool,
        env: &Env,
        prompt_color: Fill,
        path: &str,
    ) -> NodeId {
        // One dot per character, whatever it is made of.
        let dots = |s: &str| swiftpeek_interp::chars::graphemes(s).len().min(64);
        let shown: String = if secure {
            "•".repeat(dots(value))
        } else {
            value.to_owned()
        };
        let len = value.chars().count();
        let caret_at = if focused {
            let at = self.ui.carets.get(id).copied().unwrap_or(len).min(len);
            Some(if secure {
                dots(&value.chars().take(at).collect::<String>())
            } else {
                at
            })
        } else {
            None
        };
        let Some(at) = caret_at else {
            if shown.is_empty() {
                let mut e = env.clone();
                e.foreground = Some(prompt_color);
                return self.text_node(prompt, &e, path);
            }
            return self.text_node(&shown, env, path);
        };
        let spec = env.font_spec();
        let h = ((spec.size * 1.3) * self.scale).round() / self.scale;
        let caret = self.fixed_leaf(
            &format!("{path}/caret"),
            "Caret",
            Size::new(2.0, h),
            Draw::Shape {
                shape: ShapeKind::Rect,
                fill: Some(Fill::Color(env.accent())),
                stroke: None,
                style: None,
            },
        );
        let mut kids = Vec::new();
        if shown.is_empty() {
            kids.push(caret);
            let mut e = env.clone();
            e.foreground = Some(prompt_color);
            kids.push(self.text_node(prompt, &e, path));
        } else {
            let before: String = shown.chars().take(at).collect();
            let after: String = shown.chars().skip(at).collect();
            if !before.is_empty() {
                kids.push(self.text_node(&before, env, path));
            }
            kids.push(caret);
            if !after.is_empty() {
                kids.push(self.text_node(&after, env, &format!("{path}/after")));
            }
        }
        self.hstack(&format!("{path}/edit"), kids, Some(0.0), VAlign::Center)
    }

    /// `TextField` / `SecureField`: the text (with a caret when focused) or the prompt,
    /// filling the width; `.textFieldStyle(.roundedBorder)` adds the bordered box. Tapping
    /// focuses it; typing writes its binding.
    pub(crate) fn text_field(
        &mut self,
        n: &NativeValue,
        env: &Env,
        p: &str,
        secure: bool,
    ) -> NodeId {
        let format = n.arg("format").or_else(|| n.arg("formatter")).cloned();
        let binding = (n.arg("text").or_else(|| n.arg("value")))
            .filter(|b| matches!(b, Value::Binding(_)))
            .cloned();
        let value = binding.as_ref().map_or_else(String::new, |b| {
            crate::interact::field_text(self.interp, self.ui, p, b, format.as_ref())
        });
        let prompt = match (n.arg("prompt"), n.arg("title")) {
            (Some(Value::Native(t)), _) if &*t.ty == "Text" => text_content(self.interp, t),
            (_, Some(Value::Str(s))) => s.to_string(),
            (_, Some(Value::Native(t))) if &*t.ty == "Text" => text_content(self.interp, t),
            _ => String::new(),
        };
        let focused = binding.is_some() && self.field_focused(p, env);
        let multiline = member_name(n.arg("axis")).as_deref() == Some("vertical");
        let placeholder = n
            .arg("prompt")
            .cloned()
            .and_then(|p| self.prompt_fill(p, env))
            .unwrap_or_else(|| Fill::Color(env.color("placeholderText")));
        // Out of the focus, a line too long for its field is cut short.
        let mut line = env.clone();
        if !multiline && !focused {
            line.line_limit = Some(1);
        }
        let t = self.field_text(p, &value, &prompt, secure, focused, &line, placeholder, p);
        // A one-line field is as high as the text style's line pitch (22 pt at body in the
        // iOS 18 Simulator, where a `Text` is 20.33).
        let rounded = env.rounded_fields;
        let mut min_height = (!multiline && !rounded)
            .then(|| env.font_spec().line_height)
            .flatten();
        if multiline && env.line_min > 1 {
            // `lineLimit(3...6)` keeps the room of three lines.
            let spec = env.font_spec();
            let scale = self.scale.max(1.0);
            let line = (spec.size * SF_LINE_HEIGHT * scale).ceil() / scale;
            let pitch = spec.line_height.unwrap_or(line);
            #[allow(clippy::cast_precision_loss)]
            let more = (env.line_min - 1) as f32;
            min_height = Some(pitch.mul_add(more, line));
        }
        let mut w = self.wrap(
            t,
            ".frame",
            Kind::FlexFrame(FlexFrame {
                // A field narrower than its text scrolls it.
                min_width: Some(0.0),
                max_width: Some(f32::INFINITY),
                min_height,
                alignment: Alignment::new(
                    HAlign::Leading,
                    if multiline {
                        VAlign::Top
                    } else {
                        VAlign::Center
                    },
                ),
                ..FlexFrame::default()
            }),
            Draw::None,
        );
        if rounded {
            let c = self.theme.control;
            let padded = self.padded(w, c.rounded_field_insets);
            let shape = ShapeKind::RoundedRect {
                radius: c.rounded_field_radius,
                continuous: false,
            };
            w = self.behind(
                padded,
                shape,
                Fill::Color(env.color("systemBackground")),
                "FieldBackground",
            );
            let border = self.shape_node(shape, None, &format!("{p}|border"), "FieldBorder");
            if let Some(node) = self.tree.nodes.get_mut(border) {
                node.draw = Draw::Shape {
                    shape,
                    fill: None,
                    stroke: Some((Fill::Color(env.color("systemGray5")), 1.0, true)),
                    style: None,
                };
            }
            w = self.overlaid(w, border, Alignment::CENTER);
        }
        let shown = if secure {
            "•".repeat(swiftpeek_interp::chars::graphemes(&value).len().min(64))
        } else {
            value.clone()
        };
        let mut node = ViewNode::new(
            p.to_owned(),
            if secure { "SecureField" } else { "TextField" },
            Kind::Passthrough,
            Draw::None,
        );
        node.children.push(w);
        node.props.push((
            "text".to_owned(),
            quote(if shown.is_empty() { &prompt } else { &shown }),
        ));
        if focused {
            node.props.push(("focused".to_owned(), "true".to_owned()));
        }
        if env.disabled {
            node.props.push(("disabled".to_owned(), "true".to_owned()));
        }
        let id = self.push(node);
        if let Some(b) = binding
            && !env.disabled
        {
            self.register_field(p, (b, format), env, multiline);
            self.make_tappable(id, Action::Focus(p.to_owned()));
        }
        id
    }

    /// The options of a picker's content: label value and tag.
    fn picker_options(&mut self, n: &NativeValue, p: &str) -> Vec<PickerOption> {
        let mut items = Vec::new();
        if let Some(c) = n.arg("content").cloned() {
            let content = self.content_value(&c);
            let mut flat = Vec::new();
            self.flatten(&content, &format!("{p}/options"), &mut flat);
            // The options of a `Section`; its header is not shown.
            for (v, path) in flat {
                match &v {
                    Value::Native(s) if &*s.ty == "Section" && s.recv.is_none() => {
                        if let Some(c) = s.arg("content").cloned() {
                            let content = self.content_value(&c);
                            self.flatten(&content, &format!("{path}/Section"), &mut items);
                        }
                    }
                    _ => items.push((v, path)),
                }
            }
        }
        items
            .into_iter()
            .map(|(v, path)| {
                let mut tag = None;
                let mut cur = v.clone();
                let mut base = v;
                for _ in 0..16 {
                    let Value::Native(m) = &cur else { break };
                    let Some(recv) = m.recv.clone() else { break };
                    if &*m.member == "tag" {
                        tag = m.args.first().map(|a| a.1.clone());
                        base = recv.clone();
                    }
                    cur = recv;
                }
                PickerOption {
                    label: base,
                    tag: tag.or_else(|| self.implicit_tag(&path)),
                    path,
                }
            })
            .collect()
    }

    /// The text an option shows (`Text`, `Label` title, or a description).
    fn option_text(&mut self, v: &Value) -> String {
        match v {
            Value::Native(l) if &*l.ty == "Label" => match l.arg("title") {
                Some(t) => text_of_value(self.interp, &t.clone()),
                None => String::new(),
            },
            Value::Native(m) if m.recv.is_some() && &*m.ty != "Text" => {
                let r = m.recv.clone().unwrap_or(Value::Void);
                self.option_text(&r)
            }
            other => text_of_value(self.interp, other),
        }
    }

    /// `Picker` in its iOS styles. Inline pickers in a list return one row per option.
    pub(crate) fn picker(&mut self, n: &NativeValue, env: &Env, p: &str) -> Vec<NodeId> {
        let options = self.picker_options(n, p);
        let binding = n
            .arg("selection")
            .filter(|b| matches!(b, Value::Binding(_)) && !env.disabled)
            .cloned();
        let selected = n.arg("selection").map(|b| self.interp.read_binding(b));
        let selected_key = selected.as_ref().map(|s| self.interp.describe_value(s));
        let mut selected_index = None;
        for (i, o) in options.iter().enumerate() {
            let key = o.tag.as_ref().map(|t| self.interp.describe_value(t));
            if key.is_some() && key == selected_key {
                selected_index = Some(i);
                break;
            }
        }
        let value_text = selected_index
            .and_then(|i| options.get(i))
            .map(|o| o.label.clone())
            .map(|l| self.option_text(&l))
            .unwrap_or_default();
        match env.picker_style {
            PickerStyle::Segmented => {
                vec![self.segmented(&options, selected_index, binding.as_ref(), env, p)]
            }
            PickerStyle::Inline => {
                let mut rows = Vec::new();
                for (i, o) in options.iter().enumerate() {
                    let mut kids = self.build(&o.label, env, &o.path);
                    kids.push(self.spacer(&o.path));
                    if Some(i) == selected_index {
                        let e = Self::symbol_env(env, 17.0, Some(600.0));
                        kids.push(self.symbol_node(
                            "checkmark",
                            &e,
                            &format!("{}/check", o.path),
                            Some(Fill::Color(env.accent())),
                        ));
                    }
                    let row = self.hstack(&format!("{}/row", o.path), kids, None, VAlign::Center);
                    if let (Some(b), Some(tag)) = (&binding, &o.tag) {
                        self.make_tappable(
                            row,
                            Action::Set {
                                binding: b.clone(),
                                value: tag.clone(),
                                close: None,
                            },
                        );
                    }
                    rows.push(row);
                }
                if env.in_list {
                    rows
                } else {
                    vec![self.vstack(p, rows, Some(12.0), HAlign::Leading)]
                }
            }
            PickerStyle::Wheel => {
                vec![self.wheel(&options, selected_index, binding.as_ref(), env, p)]
            }
            PickerStyle::Menu | PickerStyle::Navigation => {
                let nav = env.picker_style == PickerStyle::Navigation;
                let secondary = Fill::Color(env.color("secondaryLabel"));
                let color = if env.in_list {
                    secondary.clone()
                } else {
                    Fill::Color(env.accent())
                };
                let value = self.styled_text(
                    &value_text,
                    env,
                    &format!("{p}/value"),
                    None,
                    None,
                    Some(color.clone()),
                );
                let (icon, icon_color) = if nav {
                    (env.chevron(true), Fill::Color(env.color("tertiaryLabel")))
                } else {
                    ("chevron.up.chevron.down", color)
                };
                let e = Self::symbol_env(env, 13.0, Some(600.0));
                let chevrons =
                    self.symbol_node(icon, &e, &format!("{p}/chevrons"), Some(icon_color));
                let menu = self.hstack(
                    &format!("{p}/menu"),
                    vec![value, chevrons],
                    Some(4.0),
                    VAlign::Center,
                );
                let node = if env.in_list {
                    let mut row = self.field_label(n, env, p);
                    row.push(self.spacer(p));
                    row.push(menu);
                    self.hstack(&format!("{p}/row"), row, None, VAlign::Center)
                } else {
                    menu
                };
                let mut picker =
                    ViewNode::new(p.to_owned(), "Picker", Kind::Passthrough, Draw::None);
                picker.children.push(node);
                picker
                    .props
                    .push(("selection".to_owned(), quote(&value_text)));
                let id = self.push(picker);
                if let Some(b) = &binding {
                    self.make_tappable(id, Action::OpenMenu(p.to_owned()));
                    if self.ui.menus.contains(p) {
                        let items: Vec<crate::present::MenuItem> = options
                            .iter()
                            .enumerate()
                            .map(|(i, o)| crate::present::MenuItem {
                                title: self.option_text(&o.label.clone()),
                                icon: None,
                                checked: Some(i) == selected_index,
                                destructive: false,
                                action: o.tag.clone().map(|tag| Action::Set {
                                    binding: b.clone(),
                                    value: tag,
                                    close: Some(p.to_owned()),
                                }),
                            })
                            .collect();
                        self.open_menu(p, items, env);
                    }
                }
                vec![id]
            }
        }
    }

    /// A segmented control: equal segments on a gray capsule-like track, the selected one on
    /// a raised white segment.
    fn segmented(
        &mut self,
        options: &[PickerOption],
        selected: Option<usize>,
        binding: Option<&Value>,
        env: &Env,
        p: &str,
    ) -> NodeId {
        let c = self.theme.control;
        let inner = c.segmented_height - 2.0 * c.segmented_inset;
        let mut segments = Vec::new();
        let dark = env.scheme == Scheme::Dark;
        for (i, o) in options.iter().enumerate() {
            let is_sel = Some(i) == selected;
            let mut e = env.clone();
            e.font = FontDesc {
                base: Some(FontBase::Size(13.0)),
                weight: Some(if is_sel { 600.0 } else { 500.0 }),
                ..FontDesc::default()
            };
            e.foreground = Some(Fill::Color(env.color("label")));
            e.quiet_foreground = true;
            e.line_limit = Some(1);
            let kids = self.build(&o.label, &e, &o.path);
            let label = match self
                .vstack_or_single(&format!("{}/label", o.path), kids)
                .first()
            {
                Some(&l) => l,
                None => self.text_node("", &e, &o.path),
            };
            let label = self.padded(label, swiftpeek_layout::Insets::new(0.0, 6.0, 0.0, 6.0));
            let mut seg = self.wrap(
                label,
                "Segment",
                Kind::FlexFrame(FlexFrame {
                    max_width: Some(f32::INFINITY),
                    min_height: Some(inner),
                    max_height: Some(inner),
                    alignment: Alignment::CENTER,
                    ..FlexFrame::default()
                }),
                Draw::None,
            );
            if is_sel {
                let fill = if dark {
                    Color::rgb8(0x63, 0x63, 0x66, 1.0)
                } else {
                    Color::WHITE
                };
                let shape = rounded(
                    c.segmented_radius - c.segmented_inset,
                    c.segmented_height - 2.0 * c.segmented_inset,
                );
                let bg = self.shape_node(
                    shape,
                    Some(Fill::Color(fill)),
                    &format!("{}/selected", o.path),
                    "SelectedSegment",
                );
                let shadowed = self.wrap(
                    bg,
                    ".shadow",
                    Kind::Passthrough,
                    Draw::Shadow {
                        color: Color::rgba(0.0, 0.0, 0.0, 0.12),
                        radius: 8.0,
                        x: 0.0,
                        y: 3.0,
                    },
                );
                let w = self.wrap(
                    seg,
                    ".background",
                    Kind::Background {
                        alignment: Alignment::CENTER,
                    },
                    Draw::None,
                );
                self.add_child(w, shadowed);
                seg = w;
            }
            if let (Some(b), Some(tag)) = (binding, &o.tag) {
                let tappable = self.wrap(seg, "SegmentButton", Kind::Passthrough, Draw::None);
                self.make_tappable(
                    tappable,
                    Action::Set {
                        binding: b.clone(),
                        value: tag.clone(),
                        close: None,
                    },
                );
                seg = tappable;
            }
            segments.push(seg);
        }
        let row = self.hstack(
            &format!("{p}/segments"),
            segments,
            Some(0.0),
            VAlign::Center,
        );
        let padded = self.padded(
            row,
            swiftpeek_layout::Insets::new(
                c.segmented_inset,
                c.segmented_inset,
                c.segmented_inset,
                c.segmented_inset,
            ),
        );
        let track = self.behind(
            padded,
            rounded(c.segmented_radius, c.segmented_height),
            Fill::Color(env.color("tertiarySystemFill")),
            "SegmentedBackground",
        );
        let mut node = ViewNode::new(p.to_owned(), "Picker", Kind::Passthrough, Draw::None);
        node.children.push(track);
        node.props
            .push(("style".to_owned(), "segmented".to_owned()));
        self.push(node)
    }

    /// A wheel picker: the selected option on a highlighted band between its neighbours.
    fn wheel(
        &mut self,
        options: &[PickerOption],
        selected: Option<usize>,
        binding: Option<&Value>,
        env: &Env,
        p: &str,
    ) -> NodeId {
        let sel = selected.unwrap_or(0);
        let mut rows = Vec::new();
        for offset in [-2i64, -1, 0, 1, 2] {
            let i = i64::try_from(sel).unwrap_or(0) + offset;
            let Some(o) = usize::try_from(i).ok().and_then(|i| options.get(i)) else {
                let empty = self.push(ViewNode::new(
                    format!("{p}/empty{offset}"),
                    "Spacer",
                    Kind::Frame {
                        width: None,
                        height: Some(32.0),
                        alignment: Alignment::CENTER,
                    },
                    Draw::None,
                ));
                rows.push(empty);
                continue;
            };
            let mut e = env.clone();
            e.font = FontDesc {
                base: Some(FontBase::Size(if offset == 0 { 21.0 } else { 19.0 })),
                ..FontDesc::default()
            };
            let text = self.option_text(&o.label.clone());
            let t = self.text_node(&text, &e, &o.path);
            let t = self.sized(t, None, Some(32.0));
            let t = if offset == 0 {
                t
            } else {
                let o = if offset.abs() == 1 { 0.45 } else { 0.2 };
                self.wrap(t, ".opacity", Kind::Passthrough, Draw::Opacity(o))
            };
            if let (Some(b), Some(tag)) = (binding, &o.tag) {
                self.make_tappable(
                    t,
                    Action::Set {
                        binding: b.clone(),
                        value: tag.clone(),
                        close: None,
                    },
                );
            }
            rows.push(t);
        }
        let column = self.vstack(&format!("{p}/wheel"), rows, Some(2.0), HAlign::Center);
        let column = self.full_width(column, HAlign::Center);
        let band = self.shape_node(
            ShapeKind::RoundedRect {
                radius: 8.0,
                continuous: true,
            },
            Some(Fill::Color(env.color("quaternarySystemFill"))),
            &format!("{p}/band"),
            "WheelSelection",
        );
        let band = self.sized(band, None, Some(34.0));
        let w = self.wrap(
            column,
            ".background",
            Kind::Background {
                alignment: Alignment::CENTER,
            },
            Draw::None,
        );
        self.add_child(w, band);
        let mut node = ViewNode::new(p.to_owned(), "Picker", Kind::Passthrough, Draw::None);
        node.children.push(w);
        node.props.push(("style".to_owned(), "wheel".to_owned()));
        self.push(node)
    }

    /// `Slider`: track, filled part and knob, with optional minimum / maximum value labels.
    pub(crate) fn slider(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let value = n
            .arg("value")
            .map(|b| self.interp.read_binding(b))
            .and_then(|v| f64_of(&v))
            .unwrap_or(0.0);
        let (lo, hi) = bounds(n.arg("bounds"));
        let f = fraction(value, lo, hi);
        let c = self.theme.control;
        // iOS 26: 22 pt high in a list row (the knob overflows it).
        let height = if env.in_list && c.list_row_compact {
            c.list_slider_height
        } else {
            c.slider_height
        };
        let bar = self.bar_leaf(
            &format!("{p}/track"),
            "SliderTrack",
            height,
            Draw::Slider {
                fraction: f,
                tint: env.accent(),
                track: env.color("systemFill"),
                knob: (c.slider_knob.width, c.slider_knob.height),
                thickness: c.slider_track,
            },
        );
        let mut kids = Vec::new();
        if let Some(m) = n.arg("minimumValueLabel").cloned() {
            kids.extend(self.build_arg(&m, env, &format!("{p}/min")));
        }
        kids.push(bar);
        if let Some(m) = n.arg("maximumValueLabel").cloned() {
            kids.extend(self.build_arg(&m, env, &format!("{p}/max")));
        }
        let content = self.hstack(&format!("{p}/row"), kids, Some(8.0), VAlign::Center);
        let content = if env.disabled {
            self.wrap(content, ".opacity", Kind::Passthrough, Draw::Opacity(0.4))
        } else {
            content
        };
        let mut node = ViewNode::new(p.to_owned(), "Slider", Kind::Passthrough, Draw::None);
        node.children.push(content);
        node.props.push(("value".to_owned(), num(value as f32)));
        let id = self.push(node);
        if let Some(b) = n.arg("value").filter(|b| matches!(b, Value::Binding(_)))
            && !env.disabled
        {
            let b = b.clone();
            let integer = matches!(self.interp.read_binding(&b), Value::Int(_));
            let step = n.arg("step").and_then(f64_of).filter(|s| *s > 0.0);
            self.make_tappable(
                id,
                Action::Slide {
                    binding: b,
                    lo,
                    hi,
                    step,
                    integer,
                    track: self.node_id(bar),
                },
            );
        }
        id
    }

    /// `Stepper`: the label and the −/+ control.
    pub(crate) fn stepper(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let value = n
            .arg("value")
            .map(|b| self.interp.read_binding(b))
            .and_then(|v| f64_of(&v));
        let (lo, hi) = match n.arg("bounds") {
            Some(Value::Range(r)) => (
                r.lower.as_ref().and_then(f64_of),
                r.upper.as_ref().and_then(f64_of),
            ),
            _ => (None, None),
        };
        let at_min = matches!((value, lo), (Some(v), Some(l)) if v <= l);
        let at_max = matches!((value, hi), (Some(v), Some(h)) if v >= h);
        let c = self.theme.control;
        let half = c.stepper_size.width / 2.0;
        let mut parts = Vec::new();
        for (sym, dim, key) in [
            ("minus", at_min, "decrement"),
            ("plus", at_max, "increment"),
        ] {
            let color = if dim || env.disabled {
                env.color("tertiaryLabel")
            } else {
                env.color("label")
            };
            let e = Self::symbol_env(env, 17.0, Some(c.stepper_symbol_weight));
            let s = self.symbol_node(sym, &e, &format!("{p}/{key}"), Some(Fill::Color(color)));
            let s = self.sized(s, Some(half), Some(c.stepper_size.height));
            if !env.disabled && !dim {
                let up = key == "increment";
                let step = n.arg("step").and_then(f64_of).unwrap_or(1.0);
                let binding = n
                    .arg("value")
                    .filter(|b| matches!(b, Value::Binding(_)))
                    .cloned();
                let closure = n
                    .arg(if up { "onIncrement" } else { "onDecrement" })
                    .filter(|a| is_function(a))
                    .cloned();
                if binding.is_some() || closure.is_some() {
                    self.make_tappable(
                        s,
                        Action::Step {
                            binding,
                            delta: if up { step } else { -step },
                            lo,
                            hi,
                            closure,
                        },
                    );
                }
            }
            parts.push(s);
            if key == "decrement" {
                // A vertical hairline between the two halves.
                let d = self.fixed_leaf(
                    &format!("{p}/divider"),
                    "Divider",
                    Size::new(1.0 / self.scale, c.stepper_divider),
                    Draw::Divider(env.color("opaqueSeparator")),
                );
                parts.push(d);
            }
        }
        let control = self.hstack(&format!("{p}/control"), parts, Some(0.0), VAlign::Center);
        let control = self.behind(
            control,
            rounded(c.stepper_radius, c.stepper_size.height),
            Fill::Color(env.color("tertiarySystemFill")),
            "StepperBackground",
        );
        let mut row = self.field_label(n, env, p);
        let labeled = row.iter().any(|&k| {
            self.tree
                .get(k)
                .is_some_and(|node| node.name == "LabeledContent")
        });
        if labeled {
            // `Stepper { LabeledContent(…) }`: the label takes the width the control leaves
            // (its value sits next to the control); a spacer beside it would split that width
            // with the label's own spacer and wrap the title.
            let label = self.hstack(&format!("{p}/label"), row, None, VAlign::Center);
            let label = self.wrap(
                label,
                "Label",
                Kind::FlexFrame(FlexFrame {
                    max_width: Some(f32::INFINITY),
                    alignment: Alignment {
                        h: HAlign::Leading,
                        v: VAlign::Center,
                    },
                    ..FlexFrame::default()
                }),
                Draw::None,
            );
            row = vec![label];
        } else {
            row.push(self.spacer(p));
        }
        row.push(control);
        // 8 pt at least between the label and the control: the length of the spacer.
        let spacing = if labeled { None } else { Some(0.0) };
        let content = self.hstack(&format!("{p}/row"), row, spacing, VAlign::Center);
        let mut node = ViewNode::new(p.to_owned(), "Stepper", Kind::Passthrough, Draw::None);
        node.children.push(content);
        if let Some(v) = value {
            node.props.push(("value".to_owned(), num(v as f32)));
        }
        self.push(node)
    }

    /// `ProgressView`: a linear bar with label and current value label when it has a value,
    /// a spinner otherwise.
    pub(crate) fn progress(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let value = n.arg("value").and_then(f64_of);
        let total = n.arg("total").and_then(f64_of).unwrap_or(1.0);
        let c = self.theme.control;
        let circular = env.progress_style == ProgressStyle::Circular
            || (value.is_none() && env.progress_style != ProgressStyle::Linear);
        let mut label_env = env.clone();
        if circular {
            label_env.foreground = Some(Fill::Color(env.color("secondaryLabel")));
            label_env.quiet_foreground = true;
        }
        let label: Vec<NodeId> = match (n.arg("title"), n.arg("label")) {
            (Some(Value::Str(s)), _) => {
                vec![self.text_node(&s.clone(), &label_env, &format!("{p}/label"))]
            }
            (_, Some(l)) => {
                let l = l.clone();
                self.build_arg(&l, &label_env, &format!("{p}/label"))
            }
            _ => Vec::new(),
        };
        let (content, name) = if circular {
            let side = if env.control_size >= 3 {
                c.spinner_large
            } else {
                c.spinner_size
            };
            let spinner = self.fixed_leaf(
                &format!("{p}/spinner"),
                "Spinner",
                Size::new(side, side),
                Draw::Spinner {
                    color: env.color("secondaryLabel"),
                },
            );
            let mut kids = vec![spinner];
            kids.extend(label);
            (
                self.vstack(&format!("{p}/stack"), kids, Some(8.0), HAlign::Center),
                "ProgressView",
            )
        } else {
            let f = fraction(value.unwrap_or(0.0), 0.0, total);
            let bar = self.bar_leaf(
                &format!("{p}/bar"),
                "ProgressBar",
                c.progress_track,
                Draw::Progress {
                    fraction: f,
                    tint: env.accent(),
                    track: env.color("systemFill"),
                },
            );
            let mut kids = label;
            kids.push(bar);
            if let Some(cv) = n.arg("currentValueLabel").cloned() {
                let mut e = env.clone();
                e.foreground = Some(Fill::Color(env.color("secondaryLabel")));
                e.quiet_foreground = true;
                e.font = FontDesc {
                    base: Some(FontBase::Style(TextStyle::Footnote)),
                    ..FontDesc::default()
                };
                kids.extend(self.build_arg(&cv, &e, &format!("{p}/current")));
            }
            let stack = self.vstack(&format!("{p}/stack"), kids, Some(6.0), HAlign::Leading);
            (self.full_width(stack, HAlign::Leading), "ProgressView")
        };
        let mut node = ViewNode::new(p.to_owned(), name, Kind::Passthrough, Draw::None);
        node.children.push(content);
        if let Some(v) = value {
            node.props
                .push(("value".to_owned(), num((v / total.max(1e-9)) as f32)));
        }
        self.push(node)
    }

    /// `Gauge`: a linear capacity bar, or a ring with `.gaugeStyle(.accessoryCircular…)`.
    pub(crate) fn gauge(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let value = n.arg("value").and_then(f64_of).unwrap_or(0.0);
        let (lo, hi) = bounds(n.arg("bounds"));
        let f = fraction(value, lo, hi);
        let c = self.theme.control;
        let tint = env.accent();
        let content = if env.gauge_circular {
            let ring = self.fixed_leaf(
                &format!("{p}/ring"),
                "GaugeRing",
                Size::new(c.gauge_size, c.gauge_size),
                Draw::Ring {
                    fraction: f,
                    tint,
                    track: tint.with_opacity(0.3),
                    width: c.gauge_line,
                    open: env.gauge_open,
                },
            );
            let mut kids = vec![ring];
            if let Some(cv) = n.arg("currentValueLabel").cloned() {
                let mut e = env.clone();
                e.font = FontDesc {
                    base: Some(FontBase::Size(15.0)),
                    weight: Some(600.0),
                    ..FontDesc::default()
                };
                kids.extend(self.build_arg(&cv, &e, &format!("{p}/current")));
            }
            let ring = self.container(
                &format!("{p}/stack"),
                "ZStack",
                Kind::ZStack {
                    alignment: Alignment::CENTER,
                },
                kids,
            );
            if env.gauge_open {
                self.gauge_labels(ring, n, env, p)
            } else {
                ring
            }
        } else {
            let bar = self.bar_leaf(
                &format!("{p}/bar"),
                "GaugeBar",
                6.0,
                Draw::Progress {
                    fraction: f,
                    tint,
                    track: env.color("systemFill"),
                },
            );
            let mut row = Vec::new();
            if let Some(m) = n.arg("minimumValueLabel").cloned() {
                row.extend(self.build_arg(&m, env, &format!("{p}/min")));
            }
            row.push(bar);
            if let Some(m) = n.arg("maximumValueLabel").cloned() {
                row.extend(self.build_arg(&m, env, &format!("{p}/max")));
            }
            let row = self.hstack(&format!("{p}/row"), row, Some(8.0), VAlign::Center);
            let mut kids = Vec::new();
            if let Some(l) = n.arg("label").cloned() {
                kids.extend(self.build_arg(&l, env, &format!("{p}/label")));
            }
            kids.push(row);
            if let Some(cv) = n.arg("currentValueLabel").cloned() {
                let mut e = env.clone();
                e.foreground = Some(Fill::Color(env.color("secondaryLabel")));
                e.quiet_foreground = true;
                kids.extend(self.build_arg(&cv, &e, &format!("{p}/current")));
            }
            let stack = self.vstack(&format!("{p}/stack"), kids, Some(4.0), HAlign::Leading);
            self.full_width(stack, HAlign::Leading)
        };
        let mut node = ViewNode::new(p.to_owned(), "Gauge", Kind::Passthrough, Draw::None);
        node.children.push(content);
        node.props.push(("value".to_owned(), num(f)));
        self.push(node)
    }

    /// The color of a prompt that has its own: `Text("Name").foregroundStyle(.white)`.
    fn prompt_fill(&mut self, prompt: Value, env: &Env) -> Option<Fill> {
        let mut cur = prompt;
        for _ in 0..32 {
            let Value::Native(n) = &cur else { return None };
            if matches!(&*n.member, "foregroundStyle" | "foregroundColor") {
                let (_, style) = n.args.first()?;
                return self.fill_of(&style.clone(), env);
            }
            let next = n.recv.clone()?;
            cur = next;
        }
        None
    }

    /// What an open ring has in its opening: its bounds, or its label.
    fn gauge_labels(&mut self, ring: NodeId, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let mut e = env.clone();
        e.font = FontDesc {
            base: Some(FontBase::Size(11.0)),
            weight: Some(500.0),
            ..FontDesc::default()
        };
        e.line_limit = Some(1);
        let mut row = Vec::new();
        for (key, name) in [("minimumValueLabel", "min"), ("maximumValueLabel", "max")] {
            if let Some(v) = n.arg(key).cloned() {
                row.extend(self.build_arg(&v, &e, &format!("{p}/{name}")));
            }
        }
        if row.is_empty()
            && let Some(l) = n.arg("label").cloned()
        {
            row.extend(self.build_arg(&l, &e, &format!("{p}/label")));
        }
        if row.is_empty() {
            return ring;
        }
        let row = self.hstack(&format!("{p}/bounds"), row, Some(6.0), VAlign::Center);
        self.overlaid(ring, row, Alignment::new(HAlign::Center, VAlign::Bottom))
    }

    /// The side of the square around a label that is only a symbol.
    fn symbol_side(&self, mut id: NodeId) -> Option<f32> {
        for _ in 0..32 {
            let n = self.tree.nodes.get(id)?;
            if matches!(n.draw, Draw::Symbol { .. }) {
                return n.intrinsic.map(|s| s.width.max(s.height));
            }
            let [only] = n.children.as_slice() else {
                return None;
            };
            id = *only;
        }
        None
    }

    /// `DatePicker` (compact): the label and gray pills with the date and the time.
    pub(crate) fn date_picker(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let date = n.arg("selection").map(|b| self.interp.read_binding(b));
        let components: Vec<String> = match n.arg("displayedComponents") {
            Some(Value::Array(a)) => a.iter().filter_map(|v| member_name(Some(v))).collect(),
            Some(v) => member_name(Some(v)).into_iter().collect(),
            None => vec!["date".to_owned(), "hourAndMinute".to_owned()],
        };
        let c = self.theme.control;
        let mut pills = Vec::new();
        for (comp, d, t) in [
            ("date", Some("abbreviated"), None),
            ("hourAndMinute", None, Some("shortened")),
        ] {
            if !components.iter().any(|x| x == comp) {
                continue;
            }
            let text = date
                .as_ref()
                .and_then(|v| self.interp.format_date(v, d, t))
                .unwrap_or_default();
            let t = self.styled_text(
                &text,
                env,
                &format!("{p}/{comp}"),
                Some(TextStyle::Body),
                None,
                Some(Fill::Color(env.color("label"))),
            );
            let t = self.padded(t, c.pill_insets);
            pills.push(self.behind(
                t,
                ShapeKind::RoundedRect {
                    radius: c.pill_radius,
                    continuous: true,
                },
                Fill::Color(env.color("tertiarySystemFill")),
                "DatePill",
            ));
        }
        let pills = self.hstack(&format!("{p}/pills"), pills, Some(6.0), VAlign::Center);
        let mut row = self.field_label(n, env, p);
        row.push(self.spacer(p));
        row.push(pills);
        let content = self.hstack(&format!("{p}/row"), row, None, VAlign::Center);
        let mut node = ViewNode::new(p.to_owned(), "DatePicker", Kind::Passthrough, Draw::None);
        node.children.push(content);
        self.push(node)
    }

    /// `ColorPicker`: the label and a swatch of the selected color in a spectrum ring.
    pub(crate) fn color_picker(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let selected = n
            .arg("selection")
            .map(|b| self.interp.read_binding(b))
            .and_then(|c| self.color_of(&c, env))
            .unwrap_or_else(|| env.accent());
        let ring = self.shape_node(ShapeKind::Circle, None, &format!("{p}/ring"), "ColorRing");
        if let Some(node) = self.tree.nodes.get_mut(ring) {
            let stops = [
                "red", "orange", "yellow", "green", "teal", "blue", "purple", "pink",
            ]
            .iter()
            .enumerate()
            .map(|(i, c)| (i as f32 / 7.0, env.color(c)))
            .collect();
            node.draw = Draw::Shape {
                shape: ShapeKind::Circle,
                fill: None,
                stroke: Some((
                    Fill::Linear {
                        stops,
                        start: crate::tree::UnitPoint::new(0.0, 0.0),
                        end: crate::tree::UnitPoint::new(1.0, 1.0),
                    },
                    3.0,
                    true,
                )),
                style: None,
            };
        }
        let swatch = self.shape_node(
            ShapeKind::Circle,
            Some(Fill::Color(selected)),
            &format!("{p}/swatch"),
            "ColorSwatch",
        );
        let swatch = self.sized(swatch, Some(20.0), Some(20.0));
        let well = self.container(
            &format!("{p}/well"),
            "ZStack",
            Kind::ZStack {
                alignment: Alignment::CENTER,
            },
            vec![ring, swatch],
        );
        let well = self.sized(well, Some(28.0), Some(28.0));
        let mut row = self.field_label(n, env, p);
        row.push(self.spacer(p));
        row.push(well);
        let content = self.hstack(&format!("{p}/row"), row, None, VAlign::Center);
        let mut node = ViewNode::new(p.to_owned(), "ColorPicker", Kind::Passthrough, Draw::None);
        node.children.push(content);
        self.push(node)
    }

    /// `ContentUnavailableView`: a large secondary symbol, a bold title and a description,
    /// centred in the available space.
    pub(crate) fn content_unavailable(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let (title, icon, description) = match &*n.member {
            "search" => {
                let text = match n.arg("text") {
                    Some(Value::Str(s)) if !s.is_empty() => format!("No Results for “{s}”"),
                    _ => "No Results".to_owned(),
                };
                (
                    Some(text),
                    Some("magnifyingglass".to_owned()),
                    Some(Value::str("Check the spelling or try a new search.")),
                )
            }
            _ => (
                match n.arg("title") {
                    Some(Value::Str(s)) => Some(s.to_string()),
                    _ => None,
                },
                match n.arg("systemImage") {
                    Some(Value::Str(s)) => Some(s.to_string()),
                    _ => None,
                },
                n.arg("description").cloned(),
            ),
        };
        let secondary = Fill::Color(env.color("secondaryLabel"));
        let mut kids = Vec::new();
        if let Some(i) = icon {
            let e = Self::symbol_env(env, 48.0, None);
            kids.push(self.symbol_node(&i, &e, &format!("{p}/icon"), Some(secondary.clone())));
        }
        if let Some(t) = title {
            kids.push(self.styled_text(
                &t,
                env,
                &format!("{p}/title"),
                Some(TextStyle::Title2),
                Some(700.0),
                None,
            ));
        } else if let Some(l) = n.arg("label").cloned() {
            let mut e = env.clone();
            e.font = FontDesc {
                base: Some(FontBase::Style(TextStyle::Title2)),
                weight: Some(700.0),
                ..FontDesc::default()
            };
            kids.extend(self.build_arg(&l, &e, &format!("{p}/label")));
        }
        if let Some(d) = description {
            let mut e = env.clone();
            e.foreground = Some(secondary);
            e.font = FontDesc {
                base: Some(FontBase::Style(TextStyle::Subheadline)),
                ..FontDesc::default()
            };
            e.text_align = swiftpeek_text::TextAlign::Center;
            match d {
                Value::Str(s) => kids.push(self.text_node(&s, &e, &format!("{p}/description"))),
                other => kids.extend(self.build_arg(&other, &e, &format!("{p}/description"))),
            }
        }
        if let Some(a) = n.arg("actions").cloned() {
            let actions = self.build_arg(&a, env, &format!("{p}/actions"));
            kids.extend(actions);
        }
        let stack = self.vstack(&format!("{p}/stack"), kids, Some(10.0), HAlign::Center);
        let stack = self.padded(stack, swiftpeek_layout::Insets::new(0.0, 32.0, 0.0, 32.0));
        self.wrap(
            stack,
            "ContentUnavailableView",
            Kind::FlexFrame(FlexFrame {
                max_width: Some(f32::INFINITY),
                max_height: Some(f32::INFINITY),
                alignment: Alignment::CENTER,
                ..FlexFrame::default()
            }),
            Draw::None,
        )
    }

    /// `TextEditor`: its text at the top leading corner of a flexible area.
    pub(crate) fn text_editor(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let binding = n
            .arg("text")
            .filter(|b| matches!(b, Value::Binding(_)))
            .cloned();
        let text = n
            .arg("text")
            .map(|b| self.interp.read_binding(b))
            .map(|v| text_of_value(self.interp, &v))
            .unwrap_or_default();
        let focused = binding.is_some() && self.field_focused(p, env);
        let placeholder = Fill::Color(env.color("placeholderText"));
        let t = self.field_text(p, &text, "", false, focused, env, placeholder, p);
        if let Some(b) = binding
            && !env.disabled
        {
            self.register_field(p, (b, None), env, true);
            self.make_tappable(t, Action::Focus(p.to_owned()));
        }
        self.wrap(
            t,
            "TextEditor",
            Kind::FlexFrame(FlexFrame {
                max_width: Some(f32::INFINITY),
                max_height: Some(f32::INFINITY),
                min_height: Some(if env.in_list { 88.0 } else { 0.0 }),
                alignment: Alignment::new(HAlign::Leading, VAlign::Top),
                ..FlexFrame::default()
            }),
            Draw::None,
        )
    }

    /// `DisclosureGroup`: the label with a tinted chevron, and the content when expanded.
    pub(crate) fn disclosure(&mut self, n: &NativeValue, env: &Env, p: &str) -> Vec<NodeId> {
        let binding = n
            .arg("isExpanded")
            .filter(|b| matches!(b, Value::Binding(_)))
            .cloned();
        let expanded = match &binding {
            Some(b) => matches!(self.interp.read_binding(b), Value::Bool(true)),
            None => self.ui.expanded.get(p).copied().unwrap_or(false),
        };
        let mut row = self.control_label(n, env, p);
        row.push(self.spacer(p));
        let e = Self::symbol_env(env, 14.0, Some(600.0));
        let icon = if expanded {
            "chevron.down"
        } else {
            env.chevron(true)
        };
        row.push(self.symbol_node(
            icon,
            &e,
            &format!("{p}/chevron"),
            Some(Fill::Color(env.accent())),
        ));
        let header = self.hstack(&format!("{p}/header"), row, None, VAlign::Center);
        if !env.disabled {
            self.make_tappable(
                header,
                Action::Expand {
                    key: p.to_owned(),
                    binding,
                },
            );
        }
        let mut out = vec![header];
        if expanded && let Some(c) = n.arg("content").cloned() {
            let kids = self.build_arg(&c, env, &format!("{p}/content"));
            if env.in_list {
                out.extend(kids);
            } else {
                out.push(self.vstack(&format!("{p}/content"), kids, None, HAlign::Leading));
            }
        }
        if env.in_list {
            out
        } else {
            vec![self.vstack(p, out, None, HAlign::Leading)]
        }
    }

    /// `GroupBox`: an optional bold label and the content on a rounded secondary background.
    pub(crate) fn group_box(&mut self, n: &NativeValue, env: &Env, p: &str) -> NodeId {
        let mut kids = Vec::new();
        let mut le = env.clone();
        le.font = FontDesc {
            base: Some(FontBase::Style(TextStyle::Headline)),
            ..FontDesc::default()
        };
        match (n.arg("title"), n.arg("label")) {
            (Some(Value::Str(s)), _) => {
                kids.push(self.text_node(&s.clone(), &le, &format!("{p}/label")))
            }
            (_, Some(l)) => {
                let l = l.clone();
                kids.extend(self.build_arg(&l, &le, &format!("{p}/label")));
            }
            _ => {}
        }
        if let Some(c) = n.arg("content").cloned() {
            kids.extend(self.build_arg(&c, env, &format!("{p}/content")));
        }
        let stack = self.vstack(&format!("{p}/stack"), kids, Some(10.0), HAlign::Leading);
        let stack = self.full_width(stack, HAlign::Leading);
        let padded = self.padded(stack, swiftpeek_layout::Insets::new(16.0, 16.0, 16.0, 16.0));
        let fill = if env.in_list {
            env.color("tertiarySystemBackground")
        } else {
            env.color("secondarySystemBackground")
        };
        let w = self.behind(
            padded,
            ShapeKind::RoundedRect {
                radius: 8.0,
                continuous: true,
            },
            Fill::Color(fill),
            "GroupBoxBackground",
        );
        let mut node = ViewNode::new(p.to_owned(), "GroupBox", Kind::Passthrough, Draw::None);
        node.children.push(w);
        self.push(node)
    }

    /// `LazyVGrid` / `LazyHGrid` (basic): tracks from the `GridItem`s, cells row by row.
    pub(crate) fn grid(&mut self, n: &NativeValue, env: &Env, p: &str, vertical: bool) -> NodeId {
        let items = match n.arg(if vertical { "columns" } else { "rows" }) {
            Some(Value::Array(a)) => a.iter().cloned().collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        let mut tracks = Vec::new();
        let mut alignment = Alignment::CENTER;
        for it in &items {
            let Some(g) = native(it) else { continue };
            let size = g.arg("size").and_then(native);
            let arg = |s: &NativeValue, k: &str| {
                s.arg(k)
                    .or_else(|| s.args.first().map(|a| &a.1))
                    .and_then(number)
            };
            let track = match size {
                Some(s) if &*s.member == "fixed" => {
                    TrackSize::Fixed(arg(s, "length").unwrap_or(10.0))
                }
                Some(s) if &*s.member == "adaptive" => TrackSize::Adaptive {
                    min: s.arg("minimum").and_then(number).unwrap_or(10.0),
                    max: s.arg("maximum").and_then(number).unwrap_or(f32::INFINITY),
                },
                Some(s) => TrackSize::Flexible {
                    min: s.arg("minimum").and_then(number).unwrap_or(10.0),
                    max: s.arg("maximum").and_then(number).unwrap_or(f32::INFINITY),
                },
                None => TrackSize::Flexible {
                    min: 10.0,
                    max: f32::INFINITY,
                },
            };
            if let Some(a) = g.arg("alignment").and_then(style::alignment) {
                alignment = a;
            }
            tracks.push(Track {
                size: track,
                spacing: g.arg("spacing").and_then(number),
            });
        }
        if let Some(a) = n.arg("alignment").and_then(style::alignment) {
            if vertical {
                alignment.h = a.h;
            } else {
                alignment.v = a.v;
            }
        }
        let spec = self.tree.grids.len();
        self.tree.grids.push(GridSpec {
            tracks,
            vertical,
            spacing: n.arg("spacing").and_then(number),
            alignment,
        });
        let kids = match n.arg("content").cloned() {
            Some(c) => self.build_arg(&c, env, p),
            None => Vec::new(),
        };
        let name = if vertical { "LazyVGrid" } else { "LazyHGrid" };
        let id = self.container(p, name, Kind::Grid { spec }, kids);
        self.prop(id, "tracks", items.len().to_string());
        if let Some(node) = self.tree.nodes.get_mut(id) {
            node.fill = Some(swiftpeek_layout::CrossFill {
                horizontal: vertical,
                vertical: !vertical,
                alignment,
            });
        }
        id
    }

    /// The translucent fill of the navigation bar, tab bar and bottom toolbar.
    pub(crate) fn bar_fill(env: &Env) -> Fill {
        Fill::Color(if env.scheme == Scheme::Dark {
            Color::rgb8(0x16, 0x16, 0x17, 0.94)
        } else {
            Color::rgb8(0xF9, 0xF9, 0xF9, 0.94)
        })
    }
}

/// A continuous rounded rectangle, or a capsule when the radius reaches half the height
/// (continuous corners that large would not round the ends fully).
fn rounded(radius: f32, height: f32) -> ShapeKind {
    if radius * 2.0 >= height {
        ShapeKind::Capsule
    } else {
        ShapeKind::RoundedRect {
            radius,
            continuous: true,
        }
    }
}
