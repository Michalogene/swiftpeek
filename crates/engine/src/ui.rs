//! The semantic UI tree agents see: the runtime's layout tree condensed into *elements*
//! (buttons, links, texts, fields, toggles, lists, navigation stacks, presentations…) with
//! stable refs, plus the compact diff between two of them.

use std::collections::BTreeMap;

use serde_json::{Map, Value as Json, json};
use swiftpeek_layout::{Kind, Rect};
use swiftpeek_protocol::Include;
use swiftpeek_runtime::{Draw, NodeId, Rendered, Session, ViewNode, num};

/// Most entries of each list of a diff.
const MAX_DIFF_ENTRIES: usize = 25;
/// Roles of presentation layers.
const PRESENTATION_ROLES: &[&str] = &["sheet", "alert", "dialog", "menu"];
/// Container roles left out when they hold no element (an empty navigation bar).
const EMPTY_HIDDEN: &[&str] = &["navigationBar", "tabBar", "group", "section"];

/// Element refs (`e12`) by view identity: a ref stays the same while the identity of its view
/// does.
#[derive(Debug, Default)]
pub(crate) struct Refs {
    by_identity: BTreeMap<String, u32>,
    next: u32,
}

impl Refs {
    /// The ref of `identity`, assigned on first sight.
    pub(crate) fn of(&mut self, identity: &str) -> String {
        if let Some(n) = self.by_identity.get(identity) {
            return format!("e{n}");
        }
        self.next += 1;
        self.by_identity.insert(identity.to_owned(), self.next);
        format!("e{}", self.next)
    }

    /// Forgets every ref (another preview was opened).
    pub(crate) fn clear(&mut self) {
        self.by_identity.clear();
        self.next = 0;
    }
}

/// One element of the semantic tree.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Element {
    pub(crate) node: NodeId,
    pub(crate) r#ref: String,
    pub(crate) role: &'static str,
    pub(crate) label: String,
    pub(crate) value: Option<String>,
    pub(crate) id: Option<String>,
    pub(crate) frame: Rect,
    /// The part of the frame that is drawn (clips of ancestors and the screen); `None` when
    /// nothing of it is (scrolled out, clipped away, off screen) or the element is hidden.
    pub(crate) visible: Option<Rect>,
    pub(crate) enabled: bool,
    pub(crate) focused: bool,
    pub(crate) selected: bool,
    pub(crate) hidden: bool,
    /// What VoiceOver adds after the label and value (`.accessibilityHint`).
    pub(crate) hint: Option<String>,
    /// Accessibility traits added by the program (`header`, `button`, `selected`…), minus
    /// those it removed.
    pub(crate) traits: Vec<String>,
    /// Left out of the accessibility tree (`.accessibilityHidden(true)`, or inside such a
    /// view); still drawn and tappable.
    pub(crate) accessibility_hidden: bool,
    /// The label is only the name of the SF Symbol the element shows (no text, no
    /// `.accessibilityLabel`).
    pub(crate) symbol_label: bool,
    pub(crate) source: Option<String>,
    pub(crate) props: Vec<(String, String)>,
    pub(crate) children: Vec<usize>,
}

/// The elements of one render.
#[derive(Debug, Clone, Default)]
pub(crate) struct Snapshot {
    pub(crate) elements: Vec<Element>,
    pub(crate) roots: Vec<usize>,
    /// Element of each node that is one.
    by_node: BTreeMap<NodeId, usize>,
    /// Parent of each node of the tree.
    pub(crate) parents: Vec<Option<NodeId>>,
}

/// How a node shows up among the elements.
enum Class {
    /// An element whose descendants are folded into its label.
    Leaf(&'static str),
    /// An element with child elements.
    Container(&'static str),
    /// Not an element: its children are promoted.
    Transparent,
}

impl Snapshot {
    /// The element of node `node`, or of its nearest ancestor that is one.
    pub(crate) fn element_of(&self, node: NodeId) -> Option<usize> {
        let mut cur = Some(node);
        let mut guard = 0;
        while let Some(n) = cur {
            if let Some(&e) = self.by_node.get(&n) {
                return Some(e);
            }
            cur = self.parents.get(n).copied().flatten();
            guard += 1;
            if guard > 10_000 {
                break;
            }
        }
        None
    }

    /// The element `r`.
    pub(crate) fn by_ref(&self, r: &str) -> Option<&Element> {
        self.elements.iter().find(|e| e.r#ref == r)
    }

    /// Title of the innermost visible navigation stack.
    pub(crate) fn title(&self) -> Option<String> {
        self.elements
            .iter()
            .rev()
            .find(|e| e.role == "navigation" && !e.hidden && !e.label.is_empty())
            .map(|e| e.label.clone())
    }

    /// Navigation stacks on screen.
    pub(crate) fn navigation_json(&self) -> Json {
        let stacks: Vec<Json> = self
            .elements
            .iter()
            .filter(|e| e.role == "navigation" && !e.hidden)
            .map(|e| {
                let depth = e
                    .props
                    .iter()
                    .find(|(k, _)| k == "depth")
                    .and_then(|(_, v)| v.parse::<u64>().ok())
                    .unwrap_or(0);
                let back = self
                    .descendants(e)
                    .find(|c| c.role == "button" && c.value.as_deref() == Some("back"));
                let mut m = Map::new();
                m.insert("ref".into(), Json::from(e.r#ref.as_str()));
                m.insert("title".into(), Json::from(e.label.as_str()));
                m.insert("depth".into(), Json::from(depth));
                if let Some(b) = back {
                    m.insert("back".into(), Json::from(b.label.as_str()));
                }
                Json::Object(m)
            })
            .collect();
        Json::Array(stacks)
    }

    /// Presentations on screen (sheets, alerts, dialogs, menus).
    pub(crate) fn presentations(&self) -> Vec<&Element> {
        self.elements
            .iter()
            .filter(|e| PRESENTATION_ROLES.contains(&e.role) && !e.hidden)
            .collect()
    }

    fn descendants<'a>(&'a self, e: &'a Element) -> impl Iterator<Item = &'a Element> + 'a {
        let mut stack: Vec<usize> = e.children.iter().rev().copied().collect();
        std::iter::from_fn(move || {
            let i = stack.pop()?;
            let el = self.elements.get(i)?;
            stack.extend(el.children.iter().rev().copied());
            Some(el)
        })
    }

    /// The elements as JSON, from `roots` (all roots when `None`), `depth` levels deep.
    pub(crate) fn to_json(
        &self,
        root: Option<usize>,
        depth: Option<usize>,
        include: Include,
    ) -> Json {
        let roots: Vec<usize> = match root {
            Some(r) => vec![r],
            None => self.roots.clone(),
        };
        let items: Vec<Json> = roots
            .iter()
            .filter_map(|&r| self.element_json(r, depth, include, 0))
            .collect();
        Json::Array(items)
    }

    fn element_json(
        &self,
        i: usize,
        depth: Option<usize>,
        include: Include,
        level: usize,
    ) -> Option<Json> {
        let e = self.elements.get(i)?;
        if e.hidden && !include.hidden {
            return None;
        }
        let mut m = Map::new();
        m.insert("ref".into(), Json::from(e.r#ref.as_str()));
        m.insert("role".into(), Json::from(e.role));
        if !e.label.is_empty() {
            m.insert("label".into(), Json::from(e.label.as_str()));
        }
        if let Some(v) = &e.value {
            m.insert("value".into(), Json::from(v.as_str()));
        }
        if let Some(id) = &e.id {
            m.insert("id".into(), Json::from(id.as_str()));
        }
        if let Some(h) = &e.hint {
            m.insert("hint".into(), Json::from(h.as_str()));
        }
        if !e.traits.is_empty() {
            m.insert("traits".into(), json!(e.traits));
        }
        if e.accessibility_hidden {
            m.insert("accessibilityHidden".into(), Json::Bool(true));
        }
        if include.frames {
            m.insert("frame".into(), frame_json(e.frame));
            if !e.hidden {
                match e.visible {
                    Some(v) if !same_rect(v, e.frame) => {
                        m.insert("visibleFrame".into(), frame_json(v));
                    }
                    Some(_) => {}
                    None => {
                        m.insert("offscreen".into(), Json::Bool(true));
                    }
                }
            }
        }
        if let Some((_, g)) = e.props.iter().find(|(k, _)| k == "gestures") {
            m.insert("gestures".into(), Json::from(g.as_str()));
        }
        if !e.enabled {
            m.insert("enabled".into(), Json::Bool(false));
        }
        if e.focused {
            m.insert("focused".into(), Json::Bool(true));
        }
        if e.selected {
            m.insert("selected".into(), Json::Bool(true));
        }
        if e.hidden {
            m.insert("hidden".into(), Json::Bool(true));
        }
        if include.source
            && let Some(s) = &e.source
        {
            m.insert("source".into(), Json::from(s.as_str()));
        }
        if include.state && !e.props.is_empty() {
            let props: Map<String, Json> = e
                .props
                .iter()
                .map(|(k, v)| {
                    let k = if k.is_empty() { "value" } else { k.as_str() };
                    (k.to_owned(), Json::from(v.trim_matches('"')))
                })
                .collect();
            m.insert("props".into(), Json::Object(props));
        }
        if !e.children.is_empty() {
            if depth.is_some_and(|d| level >= d) {
                m.insert("childCount".into(), Json::from(e.children.len()));
            } else {
                let kids: Vec<Json> = e
                    .children
                    .iter()
                    .filter_map(|&c| self.element_json(c, depth, include, level + 1))
                    .collect();
                if !kids.is_empty() {
                    m.insert("children".into(), Json::Array(kids));
                }
            }
        }
        Some(Json::Object(m))
    }
}

/// `true` when `a` and `b` are the same rectangle to the hundredth of a point.
fn same_rect(a: Rect, b: Rect) -> bool {
    let close = |x: f32, y: f32| (x - y).abs() < 0.005;
    close(a.x, b.x) && close(a.y, b.y) && close(a.width, b.width) && close(a.height, b.height)
}

/// `[x, y, width, height]` with at most two decimals.
pub(crate) fn frame_json(f: Rect) -> Json {
    json!([round(f.x), round(f.y), round(f.width), round(f.height)])
}

/// A coordinate as a JSON number with at most two decimals.
pub(crate) fn round(v: f32) -> Json {
    let Ok(x) = num(v).parse::<f64>() else {
        return Json::from(0);
    };
    if x.fract() == 0.0 && x.abs() < 1e15 {
        #[allow(clippy::cast_possible_truncation)]
        return Json::from(x as i64);
    }
    serde_json::Number::from_f64(x).map_or(Json::from(0), Json::Number)
}

/// Builds the snapshot of `rendered`.
pub(crate) fn snapshot(rendered: &Rendered, session: &mut Session, refs: &mut Refs) -> Snapshot {
    let tree = &rendered.tree;
    let mut parents: Vec<Option<NodeId>> = vec![None; tree.nodes.len()];
    for (i, n) in tree.nodes.iter().enumerate() {
        for &c in &n.children {
            if let Some(p) = parents.get_mut(c) {
                *p = Some(i);
            }
        }
    }
    // Whether each node has a tappable strict descendant (children come after… not always:
    // compute by an explicit post-order).
    let mut tap_below = vec![false; tree.nodes.len()];
    if let Some(root) = tree.root {
        let mut order = Vec::new();
        let mut stack = vec![root];
        while let Some(i) = stack.pop() {
            if order.len() > tree.nodes.len() {
                break;
            }
            order.push(i);
            if let Some(n) = tree.get(i) {
                stack.extend(n.children.iter().copied());
            }
        }
        for &i in order.iter().rev() {
            let below = tree.get(i).is_some_and(|n| {
                n.children.iter().any(|&c| {
                    tree.get(c).is_some_and(|k| k.tappable)
                        || tap_below.get(c).copied().unwrap_or(false)
                })
            });
            if let Some(t) = tap_below.get_mut(i) {
                *t = below;
            }
        }
    }
    let visible = rendered.visible_frames();
    let mut b = Builder {
        rendered,
        session,
        refs,
        tap_below: &tap_below,
        visible: &visible,
        snap: Snapshot {
            parents,
            ..Snapshot::default()
        },
        a11y_hidden: false,
    };
    if let Some(root) = tree.root {
        let roots = b.walk(root, false, 0);
        b.snap.roots = roots;
    }
    b.snap
}

struct Builder<'a> {
    rendered: &'a Rendered,
    session: &'a mut Session,
    refs: &'a mut Refs,
    tap_below: &'a [bool],
    visible: &'a [Option<Rect>],
    snap: Snapshot,
    /// Inside a view marked `.accessibilityHidden(true)`.
    a11y_hidden: bool,
}

impl Builder<'_> {
    /// The elements of the subtree of `id`, as children of the caller.
    fn walk(&mut self, id: NodeId, hidden: bool, depth: usize) -> Vec<usize> {
        let Some(n) = self.rendered.tree.get(id) else {
            return Vec::new();
        };
        if depth > 300 {
            return Vec::new();
        }
        let hidden = hidden
            || matches!(n.draw, Draw::Hidden)
            || matches!(n.draw, Draw::Opacity(o) if o <= 0.001);
        let was_a11y_hidden = self.a11y_hidden;
        if prop_of(n, "accessibilityHidden").as_deref() == Some("true") {
            self.a11y_hidden = true;
        }
        let out = match self.classify(id, n) {
            Class::Transparent => n
                .children
                .iter()
                .flat_map(|&c| self.walk(c, hidden, depth + 1))
                .collect(),
            Class::Leaf(role) => {
                let r = self.refs.of(&n.id);
                vec![self.element(id, n, r, role, hidden, Vec::new())]
            }
            Class::Container(role) => {
                // Refs are handed out in tree order (a container before its children).
                let r = self.refs.of(&n.id);
                let kids: Vec<usize> = n
                    .children
                    .iter()
                    .flat_map(|&c| self.walk(c, hidden, depth + 1))
                    .collect();
                if kids.is_empty() && n.identifier.is_none() && EMPTY_HIDDEN.contains(&role) {
                    Vec::new()
                } else {
                    vec![self.element(id, n, r, role, hidden, kids)]
                }
            }
        };
        self.a11y_hidden = was_a11y_hidden;
        out
    }

    fn classify(&self, id: NodeId, n: &ViewNode) -> Class {
        let class = self.classify_view(id, n);
        // `.accessibilityElement(children: .combine / .ignore)` makes one element of the
        // view; `.contain` (or any other accessibility property on a plain stack) a group.
        match prop_of(n, "accessibilityChildren").as_deref() {
            Some("combine" | "ignore") => {
                return match class {
                    Class::Leaf(role) | Class::Container(role) => Class::Leaf(role),
                    Class::Transparent => Class::Leaf("group"),
                };
            }
            Some(_) if matches!(class, Class::Transparent) => return Class::Container("group"),
            _ => {}
        }
        if matches!(class, Class::Transparent)
            && [
                "accessibilityLabel",
                "accessibilityValue",
                "accessibilityHint",
            ]
            .iter()
            .any(|k| prop_of(n, k).is_some())
        {
            return Class::Container("group");
        }
        class
    }

    fn classify_view(&self, id: NodeId, n: &ViewNode) -> Class {
        let tap_below = self.tap_below.get(id).copied().unwrap_or(false);
        let leaf_or = |role: &'static str| {
            if tap_below {
                Class::Container(role)
            } else {
                Class::Leaf(role)
            }
        };
        if matches!(
            n.name.as_str(),
            "TextField" | "SecureField" | "TextEditor" | "SearchField"
        ) || self.session.is_field(&n.id)
        {
            return Class::Leaf("textField");
        }
        match n.name.as_str() {
            "Toggle" => return Class::Leaf("toggle"),
            "Slider" => return Class::Leaf("slider"),
            "Stepper" => return leaf_or("stepper"),
            "Picker" => return leaf_or("picker"),
            "DatePicker" => return Class::Leaf("datePicker"),
            "ColorPicker" => return Class::Leaf("colorPicker"),
            "Gauge" | "ProgressView" => return Class::Leaf("progress"),
            "NavigationLink" | "Link" => return leaf_or("link"),
            "Button" | "BackButton" | "EditButton" | "RenameButton" | "PasteButton"
            | "ShareLink" | "MenuItem" | "Menu" => return leaf_or("button"),
            "TabItem" => return Class::Leaf("tab"),
            "SegmentButton" => return Class::Leaf("segment"),
            "DisclosureGroup" => return Class::Container("disclosure"),
            "NavigationStack" | "NavigationView" | "NavigationSplitView" => {
                return Class::Container("navigation");
            }
            "NavigationBar" => return Class::Container("navigationBar"),
            "TabBar" => return Class::Container("tabBar"),
            "TabView" => return Class::Container("tabView"),
            "List" | "Form" => return Class::Container("list"),
            "ScrollView" => return Class::Container("scrollView"),
            "Section" => return Class::Container("section"),
            "Sheet" => return Class::Container("sheet"),
            "Alert" => return Class::Container("alert"),
            "ConfirmationDialog" => return Class::Container("dialog"),
            "MenuBackground" => return Class::Container("menu"),
            "GroupBox" => return Class::Container("group"),
            "Row" => return Class::Transparent,
            _ => {}
        }
        match &n.draw {
            Draw::Text(_) => return Class::Leaf("text"),
            Draw::Symbol { .. } | Draw::Image { .. } | Draw::Chart(_) => {
                return Class::Leaf("image");
            }
            Draw::Placeholder { .. } => return Class::Leaf("placeholder"),
            Draw::Spinner { .. } | Draw::Progress { .. } | Draw::Ring { .. } => {
                return Class::Leaf("progress");
            }
            _ => {}
        }
        if matches!(n.layout, Kind::Scroll { .. }) {
            return Class::Container("scrollView");
        }
        if n.tappable {
            return leaf_or("button");
        }
        // A view with drag gestures only (`gestures: drag`).
        if n.props.iter().any(|(k, _)| k == "gestures") {
            return Class::Container("group");
        }
        if n.identifier.is_some() {
            return Class::Container("group");
        }
        Class::Transparent
    }

    fn element(
        &mut self,
        id: NodeId,
        n: &ViewNode,
        r#ref: String,
        role: &'static str,
        hidden: bool,
        children: Vec<usize>,
    ) -> usize {
        let r = &self.rendered;
        let prop = |k: &str| {
            n.props
                .iter()
                .find(|(key, _)| key == k)
                .map(|(_, v)| v.trim_matches('"').to_owned())
        };
        let mut value = None;
        let mut symbol_label = false;
        let label = match role {
            "navigation" => prop("title").unwrap_or_default(),
            "textField" => {
                value = self.session.field_value(&n.id);
                if value.as_deref().is_some_and(|v| !v.is_empty()) {
                    String::new()
                } else {
                    r.text_of(id)
                }
            }
            "image" => match &n.draw {
                Draw::Symbol { name, .. } => match swiftpeek_runtime::hidden_title(n) {
                    Some(t) => t.to_owned(),
                    None => {
                        symbol_label = true;
                        name.clone()
                    }
                },
                _ => prop("name").or_else(|| prop("")).unwrap_or_default(),
            },
            "placeholder" => match &n.draw {
                Draw::Placeholder { label, .. } => label.clone(),
                _ => String::new(),
            },
            // A combined element (`.accessibilityElement(children: .combine)`) reads its texts.
            "group"
                if prop("accessibilityChildren")
                    .is_some_and(|c| c == "combine" || c == "ignore") =>
            {
                r.text_of(id)
            }
            "list" | "scrollView" | "tabView" | "tabBar" | "navigationBar" | "group"
            | "section" | "menu" => String::new(),
            _ => {
                let t = r.text_of(id);
                if t.is_empty() {
                    let s = first_icon(r, id);
                    symbol_label = s.as_ref().is_some_and(|(_, symbol)| *symbol);
                    s.map(|(l, _)| l).unwrap_or_default()
                } else {
                    t
                }
            }
        };
        if value.is_none() {
            value = match role {
                "toggle" => prop("isOn").map(|v| if v == "true" { "on" } else { "off" }.to_owned()),
                "slider" | "stepper" | "progress" => prop("value"),
                _ => None,
            };
        }
        if n.name == "BackButton" {
            value = Some("back".to_owned());
        }
        // What the program tells VoiceOver wins over what the view shows.
        let label = match prop("accessibilityLabel") {
            Some(l) => {
                symbol_label = false;
                l
            }
            None => label,
        };
        if let Some(v) = prop("accessibilityValue") {
            value = Some(v);
        }
        let traits = prop("accessibilityTraits")
            .map(|t| accessibility_traits(&t))
            .unwrap_or_default();
        let focused = prop("focused").as_deref() == Some("true")
            || self
                .session
                .focused()
                .is_some_and(|f| f == n.id && role == "textField");
        let el = Element {
            node: id,
            r#ref,
            role,
            label: one_line(&label),
            value,
            id: n.identifier.clone(),
            frame: r.frames.get(id).copied().unwrap_or_default(),
            visible: self.visible.get(id).copied().flatten(),
            enabled: prop("disabled").as_deref() != Some("true"),
            focused,
            selected: prop("selected").as_deref() == Some("true"),
            hidden,
            hint: prop("accessibilityHint").filter(|h| !h.is_empty()),
            traits,
            accessibility_hidden: self.a11y_hidden,
            symbol_label,
            source: n.source.as_ref().map(swiftpeek_runtime::SourceLoc::short),
            props: n.props.clone(),
            children,
        };
        self.snap.elements.push(el);
        let i = self.snap.elements.len() - 1;
        self.snap.by_node.insert(id, i);
        i
    }
}

/// The property `key` of `n`, without quotes.
fn prop_of(n: &ViewNode, key: &str) -> Option<String> {
    n.props
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.trim_matches('"').to_owned())
}

/// The traits of an `accessibilityTraits` property (`+header -button +selected`): those
/// added and not removed afterwards, in order, without duplicates.
fn accessibility_traits(spec: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in spec.split_whitespace() {
        if let Some(name) = t.strip_prefix('-') {
            out.retain(|x| x != name);
        } else {
            let name = t.strip_prefix('+').unwrap_or(t);
            if !name.is_empty() && !out.iter().any(|x| x == name) {
                out.push(name.to_owned());
            }
        }
    }
    out
}

/// What the first icon drawn in the subtree of `id` is called: the title its label does not
/// draw, else the name of its SF Symbol (`true`).
fn first_icon(r: &Rendered, id: NodeId) -> Option<(String, bool)> {
    let mut stack = vec![id];
    let mut steps = 0;
    while let Some(i) = stack.pop() {
        steps += 1;
        if steps > 10_000 {
            break;
        }
        let n = r.tree.get(i)?;
        if let Some(t) = swiftpeek_runtime::hidden_title(n) {
            return Some((t.to_owned(), false));
        }
        if let Draw::Symbol { name, .. } = &n.draw {
            return Some((name.clone(), true));
        }
        stack.extend(n.children.iter().rev().copied());
    }
    None
}

/// `s` on one line, at most 200 characters.
fn one_line(s: &str) -> String {
    let flat: String = s
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    if flat.chars().count() > 200 {
        let mut t: String = flat.chars().take(199).collect();
        t.push('…');
        t
    } else {
        flat
    }
}

/// A short JSON description of an element (`{ref, role, label}`).
pub(crate) fn brief(e: &Element) -> Json {
    let mut m = Map::new();
    m.insert("ref".into(), Json::from(e.r#ref.as_str()));
    m.insert("role".into(), Json::from(e.role));
    if !e.label.is_empty() {
        m.insert("label".into(), Json::from(e.label.as_str()));
    }
    if let Some(id) = &e.id {
        m.insert("id".into(), Json::from(id.as_str()));
    }
    Json::Object(m)
}

/// The compact difference between two snapshots: title change, presentations shown or
/// closed, elements added / removed, labels / values / states changed.
pub(crate) fn diff(old: &Snapshot, new: &Snapshot) -> Json {
    let visible = |s: &Snapshot| -> BTreeMap<String, usize> {
        s.elements
            .iter()
            .enumerate()
            .filter(|(_, e)| !e.hidden)
            .map(|(i, e)| (e.r#ref.clone(), i))
            .collect()
    };
    let (a, b) = (visible(old), visible(new));
    let mut out = Map::new();
    let (t0, t1) = (old.title(), new.title());
    if t0 != t1 {
        out.insert("title".into(), json!({ "from": t0, "to": t1 }));
    }
    let is_pres = |e: &Element| PRESENTATION_ROLES.contains(&e.role);
    let mut presented = Vec::new();
    let mut dismissed = Vec::new();
    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut changed = Vec::new();
    for e in new.elements.iter().filter(|e| !e.hidden) {
        match a.get(&e.r#ref).and_then(|&i| old.elements.get(i)) {
            None if is_pres(e) => presented.push(brief(e)),
            None => added.push(brief(e)),
            Some(o) => {
                if let Some(c) = changes(o, e) {
                    changed.push(c);
                }
            }
        }
    }
    for e in old.elements.iter().filter(|e| !e.hidden) {
        if !b.contains_key(&e.r#ref) {
            if is_pres(e) {
                dismissed.push(brief(e));
            } else {
                removed.push(brief(e));
            }
        }
    }
    for (key, list) in [
        ("presented", presented),
        ("dismissed", dismissed),
        ("added", added),
        ("removed", removed),
        ("changed", changed),
    ] {
        if list.is_empty() {
            continue;
        }
        let total = list.len();
        let shown: Vec<Json> = list.into_iter().take(MAX_DIFF_ENTRIES).collect();
        out.insert(key.into(), Json::Array(shown));
        if total > MAX_DIFF_ENTRIES {
            out.insert(
                format!("{key}Omitted"),
                Json::from(total - MAX_DIFF_ENTRIES),
            );
        }
    }
    Json::Object(out)
}

/// What changed in element `new` since `old` (same ref).
fn changes(old: &Element, new: &Element) -> Option<Json> {
    let mut m = Map::new();
    let mut any = false;
    let mut field = |k: &str, a: Json, b: Json| {
        if a != b {
            m.insert(k.to_owned(), json!({ "from": a, "to": b }));
            any = true;
        }
    };
    if new.role != "textField" {
        field(
            "label",
            Json::from(old.label.as_str()),
            Json::from(new.label.as_str()),
        );
    }
    field("value", json!(old.value), json!(new.value));
    field("enabled", Json::Bool(old.enabled), Json::Bool(new.enabled));
    field("focused", Json::Bool(old.focused), Json::Bool(new.focused));
    field(
        "selected",
        Json::Bool(old.selected),
        Json::Bool(new.selected),
    );
    if !any {
        return None;
    }
    m.insert("ref".into(), Json::from(new.r#ref.as_str()));
    m.insert("role".into(), Json::from(new.role));
    if (new.role == "textField" || old.label == new.label) && !new.label.is_empty() {
        m.insert("label".into(), Json::from(new.label.as_str()));
    }
    if let Some(id) = &new.id {
        m.insert("id".into(), Json::from(id.as_str()));
    }
    Some(Json::Object(m))
}
