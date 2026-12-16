//! The accessibility inspector (Stage 13b): the elements VoiceOver would visit, in its order,
//! with what it would say and what an accessibility review would point at.
//!
//! Built from the semantic snapshot ([`crate::ui`]): `.accessibilityLabel`, `Value`, `Hint`,
//! `Hidden`, `AddTraits` / `RemoveTraits` and `.accessibilityElement(children:)` are already
//! folded into its elements. The order is the tree order (SwiftUI's default: declaration
//! order inside each container), which is what VoiceOver follows unless
//! `.accessibilitySortPriority` says otherwise (not modelled).

use serde_json::{Map, Value as Json, json};
use swiftpeek_layout::Rect;

use crate::ui::{Element, Snapshot, frame_json};

/// An element without a label VoiceOver could read.
pub const NO_LABEL: &str = "no-label";
/// An interactive element whose only label is the name of the SF Symbol it shows.
pub const SYMBOL_LABEL: &str = "symbol-label";
/// An interactive element smaller than 44 × 44 pt (the HIG touch-target finding).
pub const SMALL_TARGET: &str = "small-target";

/// Roles of elements that act when activated.
const INTERACTIVE: &[&str] = &[
    "button",
    "link",
    "toggle",
    "slider",
    "stepper",
    "picker",
    "segment",
    "tab",
    "textField",
    "datePicker",
    "colorPicker",
];
/// Roles that only hold other elements: never a VoiceOver stop.
const CONTAINERS: &[&str] = &[
    "list",
    "scrollView",
    "navigation",
    "navigationBar",
    "tabBar",
    "tabView",
    "section",
    "sheet",
    "alert",
    "dialog",
    "menu",
    "disclosure",
];

/// One VoiceOver stop.
#[derive(Debug, Clone, PartialEq)]
pub struct AccessibilityItem {
    /// Position in VoiceOver order, from 1.
    pub index: usize,
    /// Element ref (`e12`).
    pub r#ref: String,
    /// Element role.
    pub role: &'static str,
    /// What VoiceOver says (`Favorites, Button, Double-tap to open`).
    pub speech: String,
    /// The visible part of the element, in screen points.
    pub rect: Rect,
    /// Problems found ([`NO_LABEL`], [`SYMBOL_LABEL`], [`SMALL_TARGET`]).
    pub issues: Vec<&'static str>,
}

/// The VoiceOver stops of `snap`; `small`: elements (indices into `snap.elements`) that
/// have a HIG touch-target finding.
pub(crate) fn items(snap: &Snapshot, small: &[usize]) -> Vec<AccessibilityItem> {
    let mut out = Vec::new();
    let mut stack: Vec<usize> = snap.roots.iter().rev().copied().collect();
    let mut guard = 0;
    while let Some(i) = stack.pop() {
        guard += 1;
        if guard > 100_000 {
            break;
        }
        let Some(e) = snap.elements.get(i) else {
            continue;
        };
        if e.hidden || e.accessibility_hidden {
            continue;
        }
        if is_stop(e)
            && let Some(rect) = e.visible
        {
            out.push(AccessibilityItem {
                index: out.len() + 1,
                r#ref: e.r#ref.clone(),
                role: e.role,
                speech: speech(e),
                rect,
                issues: issues(e, small.contains(&i)),
            });
        }
        stack.extend(e.children.iter().rev().copied());
    }
    out
}

/// `true` when VoiceOver stops on `e`.
fn is_stop(e: &Element) -> bool {
    if CONTAINERS.contains(&e.role) {
        return false;
    }
    if e.children.is_empty() {
        // A plain group (an identified stack, a drag area) is read through its children;
        // a combined one (`.accessibilityElement(children: .combine)`) has none.
        return e.role != "group" || !e.label.is_empty();
    }
    INTERACTIVE.contains(&e.role)
}

fn issues(e: &Element, small: bool) -> Vec<&'static str> {
    let mut out = Vec::new();
    let interactive = INTERACTIVE.contains(&e.role);
    if e.label.is_empty() && e.value.is_none() && !matches!(e.role, "progress" | "textField") {
        out.push(NO_LABEL);
    } else if interactive && e.symbol_label {
        out.push(SYMBOL_LABEL);
    }
    if small && interactive {
        out.push(SMALL_TARGET);
    }
    out
}

/// What VoiceOver says when it lands on `e`: label, value, traits, hint.
fn speech(e: &Element) -> String {
    let mut parts: Vec<String> = Vec::new();
    let has = |t: &str| e.traits.iter().any(|x| x == t);
    if e.selected || has("selected") {
        parts.push("Selected".to_owned());
    }
    if !e.label.is_empty() {
        parts.push(e.label.clone());
    }
    if let Some(v) = &e.value {
        let v = match (e.role, v.as_str()) {
            ("toggle", "on") => "On",
            ("toggle", "off") => "Off",
            ("button", "back") => "",
            _ => v.as_str(),
        };
        if !v.is_empty() {
            parts.push(v.to_owned());
        }
    }
    let role = match e.role {
        "button" | "segment" | "colorPicker" => "Button",
        "link" => "Link",
        "toggle" => "Switch button",
        "slider" | "stepper" => "Adjustable",
        "picker" => "Pop up button",
        "tab" => "Tab",
        "textField" => "Text field",
        "datePicker" => "Date picker",
        "image" => "Image",
        "progress" => "Progress indicator",
        _ => "",
    };
    if has("header") {
        parts.push("Heading".to_owned());
    }
    for (t, word) in [("button", "Button"), ("link", "Link"), ("image", "Image")] {
        if has(t) && role != word {
            parts.push(word.to_owned());
        }
    }
    if !role.is_empty() {
        parts.push(role.to_owned());
    }
    if !e.enabled {
        parts.push("Dimmed".to_owned());
    }
    if let Some(h) = &e.hint {
        parts.push(h.clone());
    }
    parts.join(", ")
}

/// The stops as JSON (`get_ui_tree` with `include: ["accessibility"]`).
pub(crate) fn to_json(items: &[AccessibilityItem], snap: &Snapshot) -> Json {
    Json::Array(
        items
            .iter()
            .map(|it| {
                let mut m = Map::new();
                m.insert("index".into(), json!(it.index));
                m.insert("ref".into(), Json::from(it.r#ref.as_str()));
                m.insert("role".into(), Json::from(it.role));
                m.insert("speech".into(), Json::from(it.speech.as_str()));
                if let Some(id) = snap.by_ref(&it.r#ref).and_then(|e| e.id.as_deref()) {
                    m.insert("id".into(), Json::from(id));
                }
                m.insert("frame".into(), frame_json(it.rect));
                if !it.issues.is_empty() {
                    m.insert("issues".into(), json!(it.issues));
                }
                Json::Object(m)
            })
            .collect(),
    )
}
