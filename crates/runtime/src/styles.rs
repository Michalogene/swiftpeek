//! Controls drawn by a style of the project: `ToggleStyle`, `ProgressViewStyle`, `LabelStyle`…
//! (`makeBody(configuration:)`). `ButtonStyle` is in `controls.rs`.

use std::rc::Rc;

use swiftpeek_interp::Value;
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::Kind;

use crate::build::{Builder, Env, struct_field};
use crate::controls::f64_of;
use crate::tree::{Draw, NodeId, ViewNode};

/// The controls a style can draw: type, modifier that sets the style, its method, its
/// configuration (prelude).
const STYLED: [(&str, &str, &str, &str); 8] = [
    (
        "Toggle",
        "toggleStyle",
        "makeBody",
        "ToggleStyleConfiguration",
    ),
    ("Label", "labelStyle", "makeBody", "LabelStyleConfiguration"),
    (
        "ProgressView",
        "progressViewStyle",
        "makeBody",
        "ProgressViewStyleConfiguration",
    ),
    ("Gauge", "gaugeStyle", "makeBody", "GaugeStyleConfiguration"),
    (
        "GroupBox",
        "groupBoxStyle",
        "makeBody",
        "GroupBoxStyleConfiguration",
    ),
    (
        "LabeledContent",
        "labeledContentStyle",
        "makeBody",
        "LabeledContentStyleConfiguration",
    ),
    (
        "DisclosureGroup",
        "disclosureGroupStyle",
        "makeBody",
        "DisclosureGroupStyleConfiguration",
    ),
    ("TextField", "textFieldStyle", "_body", ""),
];

impl Builder<'_> {
    /// `.toggleStyle(CheckboxStyle())`: keeps a style of the project in `e`; a style of the
    /// system forgets it. `true` when `member` set one.
    pub(crate) fn set_custom_style(
        &mut self,
        member: &str,
        style: Option<&Value>,
        e: &mut Env,
    ) -> bool {
        let Some((ty, _, method, _)) = STYLED.iter().find(|s| s.1 == member) else {
            return false;
        };
        e.custom_styles.retain(|(t, _)| t != ty);
        match style {
            Some(v) if self.interp.has_member(v, method) => {
                e.custom_styles.push((ty, v.clone()));
                true
            }
            _ => false,
        }
    }

    /// The control `n` drawn by the style of the project around it, if there is one.
    pub(crate) fn custom_control(&mut self, n: &NativeValue, env: &Env, p: &str) -> Option<NodeId> {
        if env.custom_styles.is_empty() {
            return None;
        }
        let kind = if &*n.ty == "SecureField" {
            "TextField"
        } else {
            &*n.ty
        };
        let (ty, style) = (env.custom_styles.iter())
            .find(|(t, _)| *t == kind)
            .cloned()?;
        let (.., method, config) = *STYLED.iter().find(|s| s.0 == ty)?;
        let configuration = if config.is_empty() {
            // `_body(configuration: TextField<_Label>)`: the field itself.
            Value::Native(Rc::new(n.clone()))
        } else {
            let fields = self.configuration(ty, n, p);
            self.interp.construct_named(config, fields)?
        };
        let outer_values = self.interp.set_environment(env.values.clone());
        let style = self.inject(&style, env);
        let style = self.bind_state(style, &format!("{p}.style"));
        let body = self
            .interp
            .call_method(&style, method, vec![("configuration", configuration)]);
        self.interp.set_environment(outer_values);
        // `ProgressView(configuration)` in the body is the control in the system's style.
        let mut e = env.clone();
        e.custom_styles.retain(|(t, _)| *t != ty);
        let kids = self.build(&body, &e, &format!("{p}/body"));
        let kids = self.vstack_or_single(&format!("{p}/styled"), kids);
        let mut node = ViewNode::new(p.to_owned(), ty, Kind::Passthrough, Draw::None);
        node.children = kids;
        Some(self.push(node))
    }

    /// The fields of the configuration of the control `n`.
    fn configuration(&mut self, ty: &str, n: &NativeValue, p: &str) -> Vec<(&'static str, Value)> {
        let view = |b: &mut Self, key: &str, title: &str| {
            let text = |s: &Value| {
                let args = vec![(Rc::from("content"), s.clone())];
                Value::native("Text", "init", None, args)
            };
            match (n.arg(title), n.arg(key)) {
                (Some(s @ Value::Str(_)), _) => text(s),
                (_, Some(s @ Value::Str(_))) => text(s),
                (Some(v), _) | (_, Some(v)) => b.content_value(&v.clone()),
                _ => Value::Nil,
            }
        };
        let value = n.arg("value").and_then(f64_of);
        match ty {
            "Label" => {
                let icon = match (n.arg("systemImage"), n.arg("image")) {
                    (Some(s), _) => Value::native(
                        "Image",
                        "init",
                        None,
                        vec![(Rc::from("systemName"), s.clone())],
                    ),
                    (_, Some(s)) => {
                        Value::native("Image", "init", None, vec![(Rc::from("name"), s.clone())])
                    }
                    _ => view(self, "icon", ""),
                };
                vec![("title", view(self, "title", "title")), ("icon", icon)]
            }
            "Toggle" => vec![
                ("label", view(self, "label", "title")),
                ("isOn", n.arg("isOn").cloned().unwrap_or(Value::Bool(false))),
            ],
            "ProgressView" => {
                let total = n.arg("total").and_then(f64_of).unwrap_or(1.0);
                let done = value.map_or(Value::Nil, |v| {
                    Value::Double((v / total.max(1e-9)).clamp(0.0, 1.0))
                });
                vec![
                    ("fractionCompleted", done),
                    ("label", view(self, "label", "title")),
                    ("currentValueLabel", view(self, "currentValueLabel", "")),
                ]
            }
            "Gauge" => {
                let (lo, hi) = crate::controls::bounds(n.arg("bounds"));
                let f = ((value.unwrap_or(0.0) - lo) / (hi - lo).max(1e-9)).clamp(0.0, 1.0);
                vec![
                    ("value", Value::Double(f)),
                    ("label", view(self, "label", "")),
                    ("currentValueLabel", view(self, "currentValueLabel", "")),
                    ("minimumValueLabel", view(self, "minimumValueLabel", "")),
                    ("maximumValueLabel", view(self, "maximumValueLabel", "")),
                ]
            }
            "DisclosureGroup" => {
                let expanded = n.arg("isExpanded").cloned().unwrap_or_else(|| {
                    Value::Bool(self.ui.expanded.get(p).copied().unwrap_or(false))
                });
                vec![
                    ("label", view(self, "label", "title")),
                    ("content", view(self, "content", "")),
                    ("isExpanded", expanded),
                ]
            }
            // `LabeledContent("Name", value: "Ada")`.
            "LabeledContent" => {
                let content = match (n.arg("value"), n.arg("format")) {
                    (Some(v), Some(f)) => {
                        let s = Value::str(&self.interp.format_value(v, f));
                        Value::native("Text", "init", None, vec![(Rc::from("verbatim"), s)])
                    }
                    _ => view(self, "content", "value"),
                };
                vec![
                    ("label", view(self, "label", "title")),
                    ("content", content),
                ]
            }
            _ => vec![
                ("label", view(self, "label", "title")),
                ("content", view(self, "content", "")),
            ],
        }
    }
}

/// `Toggle(configuration)` in a style: the control with the fields of its configuration.
pub(crate) fn from_configuration(n: &NativeValue) -> Option<NativeValue> {
    let c @ Value::Struct(s) = n.arg("configuration")? else {
        return None;
    };
    let args = [
        ("fractionCompleted", "value"),
        ("value", "value"),
        ("isOn", "isOn"),
        ("title", "title"),
        ("icon", "icon"),
        ("label", "label"),
        ("content", "content"),
        ("isExpanded", "isExpanded"),
        ("currentValueLabel", "currentValueLabel"),
        ("minimumValueLabel", "minimumValueLabel"),
        ("maximumValueLabel", "maximumValueLabel"),
    ]
    .into_iter()
    .filter_map(|(field, arg)| {
        s.ty.field_index(field)?;
        struct_field(c, field)
            .filter(|v| !matches!(v, Value::Nil))
            .map(|v| (Rc::from(arg), v.clone()))
    })
    .collect();
    let mut plain = n.clone();
    plain.args = args;
    Some(plain)
}
