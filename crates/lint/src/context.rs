//! What every check needs to know about the nodes of a render, computed once.

use swiftpeek_devices::{DeviceProfile, HomeAffordance, TopCutout};
use swiftpeek_layout::{Kind, Rect};
use swiftpeek_runtime::visible::{self, Clips};
use swiftpeek_runtime::{Draw, NodeId, Rendered, SourceLoc, ViewNode};

/// Presentation layers: the last one in tree order is on top.
const LAYERS: &[&str] = &["Sheet", "Alert", "ConfirmationDialog", "MenuBackground"];
/// System chrome: drawn by the runtime with Apple's metrics (bars, alerts, menus).
const CHROME: &[&str] = &[
    "NavigationBar",
    "TabBar",
    "BottomBar",
    "BackButton",
    "TabItem",
    "SearchField",
    "ToolbarItem",
    "ToolbarItemGroup",
    "Alert",
    "ConfirmationDialog",
    "MenuBackground",
    "MenuItem",
];
/// System controls: their size and colors are the system's (a switch is 51 × 31 pt).
const SYSTEM_CONTROLS: &[&str] = &[
    "Toggle",
    "Stepper",
    "Slider",
    "Picker",
    "DatePicker",
    "ColorPicker",
    "Gauge",
    "ProgressView",
    "SegmentButton",
    "EditButton",
    "PasteButton",
    "RenameButton",
];
/// Text input views (their placeholder text is meant to be faint).
const FIELDS: &[&str] = &["TextField", "SecureField", "TextEditor", "SearchField"];

/// Per-node facts, indexed by [`NodeId`].
pub(crate) struct Context<'a> {
    pub(crate) r: &'a Rendered,
    pub(crate) device: &'a DeviceProfile,
    /// Nodes reachable from the root, depth first (painting order of siblings).
    pub(crate) order: Vec<NodeId>,
    pub(crate) parents: Vec<Option<NodeId>>,
    /// Visible frames with every clip.
    pub(crate) visible: Vec<Option<Rect>>,
    /// Visible frames cut by the screen and scroll viewports only.
    pub(crate) visible_scroll: Vec<Option<Rect>>,
    /// Frames cut by the clip shapes of views only (not the screen, not scroll views).
    pub(crate) shaped: Vec<Option<Rect>>,
    /// In the top layer.
    pub(crate) top: Vec<bool>,
    /// Inside system chrome.
    pub(crate) chrome: Vec<bool>,
    /// Inside a system control.
    pub(crate) control: Vec<bool>,
    /// Inside a text input view.
    pub(crate) field: Vec<bool>,
    /// Nearest list row (or the node itself when it is one).
    pub(crate) row: Vec<Option<NodeId>>,
    /// Disabled (the view or an ancestor).
    pub(crate) disabled: Vec<bool>,
    /// Axes along which some ancestor scrolls (horizontal, vertical).
    pub(crate) scroll_axes: Vec<(bool, bool)>,
    /// Some scroll view above is scrolled away from its start.
    pub(crate) scrolled: Vec<bool>,
    /// Product of the opacities of the node and its ancestors.
    pub(crate) opacity: Vec<f32>,
}

impl<'a> Context<'a> {
    pub(crate) fn new(r: &'a Rendered, device: &'a DeviceProfile) -> Self {
        let tree = &r.tree;
        let n = tree.nodes.len();
        let parents = visible::parents(tree);
        let mut order = Vec::new();
        if let Some(root) = tree.root {
            let mut stack = vec![(root, 0usize)];
            let mut seen = vec![false; n];
            while let Some((id, depth)) = stack.pop() {
                if depth > 400 || seen.get(id).copied().unwrap_or(true) {
                    continue;
                }
                if let Some(s) = seen.get_mut(id) {
                    *s = true;
                }
                order.push(id);
                if let Some(node) = tree.get(id) {
                    stack.extend(node.children.iter().rev().map(|&c| (c, depth + 1)));
                }
            }
        }
        let top_root = order.iter().rev().copied().find(|&i| {
            tree.get(i)
                .is_some_and(|nd| LAYERS.contains(&nd.name.as_str()))
        });
        let mut cx = Self {
            r,
            device,
            visible: r.visible_frames(),
            visible_scroll: r.visible_frames_by(Clips::SCREEN_AND_SCROLL),
            shaped: r.visible_frames_by(Clips {
                screen: false,
                scroll: false,
                shapes: true,
            }),
            top: vec![top_root.is_none(); n],
            chrome: vec![false; n],
            control: vec![false; n],
            field: vec![false; n],
            disabled: vec![false; n],
            row: vec![None; n],
            scroll_axes: vec![(false, false); n],
            scrolled: vec![false; n],
            opacity: vec![1.0; n],
            parents,
            order: Vec::new(),
        };
        // Parents come before children in `order`: inherit, then add the node's own facts.
        for &id in &order {
            let Some(node) = tree.get(id) else { continue };
            let p = cx.parents.get(id).copied().flatten();
            let inherit = |v: &[bool]| p.and_then(|p| v.get(p).copied()).unwrap_or(false);
            let name = node.name.as_str();
            let top = inherit(&cx.top) || Some(id) == top_root || top_root.is_none();
            let chrome = inherit(&cx.chrome) || CHROME.contains(&name);
            let control = inherit(&cx.control) || SYSTEM_CONTROLS.contains(&name);
            let field = inherit(&cx.field) || FIELDS.contains(&name);
            let disabled = inherit(&cx.disabled) || prop(node, "disabled") == Some("true");
            let mut axes = p
                .and_then(|p| cx.scroll_axes.get(p).copied())
                .unwrap_or((false, false));
            let mut scrolled = inherit(&cx.scrolled);
            if let Kind::Scroll {
                horizontal,
                vertical,
                offset,
                ..
            } = node.layout
            {
                axes.0 |= horizontal;
                axes.1 |= vertical;
                scrolled |= offset.0.abs() > 0.5 || offset.1.abs() > 0.5;
            }
            let mut opacity = p.and_then(|p| cx.opacity.get(p).copied()).unwrap_or(1.0);
            if let Draw::Opacity(o) = node.draw {
                opacity *= swiftpeek_render::unit(o);
            }
            let row = if name == "Row" {
                Some(id)
            } else {
                p.and_then(|p| cx.row.get(p).copied().flatten())
            };
            if let Some(s) = cx.row.get_mut(id) {
                *s = row;
            }
            set(&mut cx.top, id, top);
            set(&mut cx.chrome, id, chrome);
            set(&mut cx.control, id, control);
            set(&mut cx.field, id, field);
            set(&mut cx.disabled, id, disabled);
            set(&mut cx.scrolled, id, scrolled);
            if let Some(s) = cx.scroll_axes.get_mut(id) {
                *s = axes;
            }
            if let Some(s) = cx.opacity.get_mut(id) {
                *s = opacity;
            }
        }
        cx.order = order;
        cx
    }

    pub(crate) fn node(&self, id: NodeId) -> Option<&'a ViewNode> {
        self.r.tree.get(id)
    }

    pub(crate) fn frame(&self, id: NodeId) -> Rect {
        self.r.frames.get(id).copied().unwrap_or_default()
    }

    pub(crate) fn visible(&self, id: NodeId) -> Option<Rect> {
        self.visible.get(id).copied().flatten()
    }

    pub(crate) fn is(&self, v: &[bool], id: NodeId) -> bool {
        v.get(id).copied().unwrap_or(false)
    }

    /// `true` if `a` is `b` or one of its ancestors.
    pub(crate) fn is_ancestor(&self, a: NodeId, b: NodeId) -> bool {
        let mut cur = Some(b);
        let mut steps = 0;
        while let Some(i) = cur {
            if i == a {
                return true;
            }
            steps += 1;
            if steps > 500 {
                break;
            }
            cur = self.parents.get(i).copied().flatten();
        }
        false
    }

    /// `true` if a strict ancestor of `id` is in `set`.
    pub(crate) fn ancestor_in(&self, set: &[NodeId], id: NodeId) -> bool {
        set.iter().any(|&a| a != id && self.is_ancestor(a, id))
    }

    /// The source location of `id`, or of its nearest ancestor that has one.
    pub(crate) fn source(&self, id: NodeId) -> Option<SourceLoc> {
        let mut cur = Some(id);
        let mut steps = 0;
        while let Some(i) = cur {
            if let Some(s) = self.node(i).and_then(|n| n.source.as_ref()) {
                return Some(s.clone());
            }
            steps += 1;
            if steps > 500 {
                break;
            }
            cur = self.parents.get(i).copied().flatten();
        }
        None
    }

    /// A short description of node `id` for messages: `Button “Save”`, `Text “Hello”`.
    pub(crate) fn describe(&self, id: NodeId) -> String {
        let Some(n) = self.node(id) else {
            return "A view".to_owned();
        };
        let kind = match n.name.as_str() {
            name if name.starts_with('.') => format!("View with `{name}`"),
            "Row" => "List row".to_owned(),
            name => name.to_owned(),
        };
        let label = self.label(id);
        if label.is_empty() {
            kind
        } else {
            format!("{kind} “{label}”")
        }
    }

    /// The text drawn by `id` (or its first SF Symbol), at most 40 characters.
    pub(crate) fn label(&self, id: NodeId) -> String {
        let t = self.r.text_of(id);
        let t = if t.trim().is_empty() {
            first_symbol(self, id).unwrap_or_default()
        } else {
            t
        };
        short(t.trim(), 40)
    }

    /// The Dynamic Island or the notch, if the device has one, with its name.
    pub(crate) fn island(&self) -> Option<(Rect, &'static str)> {
        let name = match self.device.top_cutout {
            TopCutout::DynamicIsland { .. } => "the Dynamic Island",
            TopCutout::Notch { .. } => "the notch",
            TopCutout::None => return None,
        };
        let f = self.device.top_cutout.frame()?;
        Some((Rect::new(f.x, f.y, f.width, f.height), name))
    }

    /// The home indicator, if the device has one.
    pub(crate) fn home_indicator(&self) -> Option<Rect> {
        match self.device.home {
            HomeAffordance::HomeIndicator { frame, .. } => {
                Some(Rect::new(frame.x, frame.y, frame.width, frame.height))
            }
            HomeAffordance::HomeButton => None,
        }
    }

    /// Height of the band the status bar draws in.
    pub(crate) fn status_bar(&self) -> f32 {
        self.device.status_bar_height
    }
}

fn set(v: &mut [bool], id: NodeId, value: bool) {
    if let Some(s) = v.get_mut(id) {
        *s = value;
    }
}

/// Property `key` of `n`, quotes removed.
pub(crate) fn prop<'n>(n: &'n ViewNode, key: &str) -> Option<&'n str> {
    n.props
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.trim_matches('"'))
}

fn first_symbol(cx: &Context<'_>, id: NodeId) -> Option<String> {
    let mut stack = vec![id];
    let mut steps = 0;
    while let Some(i) = stack.pop() {
        steps += 1;
        if steps > 5_000 {
            break;
        }
        let n = cx.node(i)?;
        if let Draw::Symbol { name, .. } = &n.draw {
            return Some(name.clone());
        }
        stack.extend(n.children.iter().rev().copied());
    }
    None
}

/// `s` on one line, at most `max` characters (an ellipsis marks the cut).
pub(crate) fn short(s: &str, max: usize) -> String {
    let flat: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if flat.chars().count() > max {
        let mut t: String = flat.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    } else {
        flat
    }
}

/// A length in points for messages (`44`, `22.5`).
pub(crate) fn pt(v: f32) -> String {
    swiftpeek_runtime::num(v)
}
