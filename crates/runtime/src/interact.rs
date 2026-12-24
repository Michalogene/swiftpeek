//! Interaction (ROADMAP Stage 6, ADR-0010): what a tap, a drag or a key press does, the view
//! state the session keeps between renders (navigation stacks, tab selections, focus and
//! carets, disclosure groups, open menus, scroll offsets and momentum, appearance of views,
//! `@AppStorage`), hit testing that respects clips and opaque views, and the locators of the
//! UI tree (accessibility identifier, text, point).
//!
//! Every interactive node registers an [`Action`] under its identity while the tree is built;
//! [`crate::Session`] runs it when the node is tapped. Actions that run user code remember the
//! [`Scope`] they were registered in, so `dismiss()` closes the right presentation or pops the
//! right screen.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use swiftpeek_interp::Value;
use swiftpeek_layout::{Kind, Point, Rect};

use swiftpeek_render::PathEl;

use crate::tree::{Draw, NodeId, ShapeKind, ViewNode, ViewTree};

/// Where `dismiss()` applies for code registered in a part of the tree.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum Scope {
    /// The root screen: `dismiss()` does nothing.
    #[default]
    Root,
    /// Screen `depth` (≥ 1) of the navigation stack `stack`: `dismiss()` pops it.
    Screen {
        /// Identity of the `NavigationStack`.
        stack: String,
        /// Index of the screen (0 is the root).
        depth: usize,
    },
    /// A presentation (sheet, alert…): `dismiss()` closes it.
    Presentation(String),
}

/// A destination pushed on a navigation stack.
#[derive(Debug, Clone)]
pub(crate) enum Dest {
    /// A view or a closure building it (`NavigationLink { DetailView() }`).
    View(Value),
    /// A value presented by a `navigationDestination(for:)` (`NavigationLink(value:)`).
    Value(Value),
}

/// What tapping a node does.
#[derive(Debug, Clone)]
pub(crate) enum Action {
    /// Run a closure (button, `onTapGesture`); then close the presentation `close` (alert
    /// and dialog buttons, menu items).
    Run {
        closure: Option<Value>,
        close: Option<String>,
    },
    /// Flip a `Bool` binding (toggle).
    Toggle(Value),
    /// Write a value through a binding (picker option, tab with a selection binding); then
    /// close the presentation `close`.
    Set {
        binding: Value,
        value: Value,
        close: Option<String>,
    },
    /// `Stepper`: add `delta` within bounds, or call `onIncrement` / `onDecrement`.
    Step {
        binding: Option<Value>,
        delta: f64,
        lo: Option<f64>,
        hi: Option<f64>,
        closure: Option<Value>,
    },
    /// `Slider`: the value at the tapped position of the track.
    Slide {
        binding: Value,
        lo: f64,
        hi: f64,
        step: Option<f64>,
        integer: bool,
        /// Identity of the track node (the tapped position is read against its frame).
        track: String,
    },
    /// Push a destination on a navigation stack.
    Push {
        stack: String,
        dest: Dest,
        origin: String,
    },
    /// Pop the top screen of a navigation stack (back button).
    Pop { stack: String },
    /// Select tab `index` of the `TabView` `key` (through its binding when it has one).
    SelectTab {
        key: String,
        binding: Option<Value>,
        tag: Option<Value>,
        index: usize,
    },
    /// Focus a text field.
    Focus(String),
    /// Expand or collapse a `DisclosureGroup`.
    Expand { key: String, binding: Option<Value> },
    /// Open the menu `key` (`Menu`, menu-style `Picker`).
    OpenMenu(String),
    /// Close the presentation `key` without running anything (tap outside a menu).
    Close(String),
    /// The single-tap gestures of the node (`TapGesture`, located `onTapGesture`); a node
    /// with only long-press or multi-tap gestures passes the tap to the view above it.
    Gesture,
}

/// An action with the scope it was registered in.
#[derive(Debug, Clone)]
pub(crate) struct Registered {
    pub(crate) action: Action,
    pub(crate) scope: Scope,
}

/// An editable text field of the last render.
#[derive(Debug, Clone)]
pub(crate) struct Field {
    /// The binding of the text, or of the value when there is a `format`.
    pub(crate) binding: Value,
    /// `TextField(_:value:format:)`: how the value is written.
    pub(crate) format: Option<Value>,
    /// `onSubmit` action.
    pub(crate) on_submit: Option<Value>,
    /// `@FocusState` binding and the value meaning "this field" (`focused($f, equals: .x)`).
    pub(crate) focus: Option<(Value, Option<Value>)>,
    /// Multi-line (`TextEditor`, `axis: .vertical`): return inserts a newline.
    pub(crate) multiline: bool,
    /// Scope of the field's actions.
    pub(crate) scope: Scope,
}

/// The text shown in field `id`: what is being typed, the text of its binding, or its value
/// written with `format`.
pub(crate) fn field_text(
    interp: &mut swiftpeek_interp::Interp,
    ui: &UiState,
    id: &str,
    binding: &Value,
    format: Option<&Value>,
) -> String {
    let value = interp.read_binding(binding);
    match (value, format) {
        (Value::Str(s), None) => s.to_string(),
        (_, Some(_)) if ui.focus.as_deref() == Some(id) && ui.draft.is_some() => {
            let draft = ui.draft.as_ref().filter(|(field, _)| field == id);
            draft.map(|(_, text)| text.clone()).unwrap_or_default()
        }
        (Value::Nil, _) => String::new(),
        (v, Some(f)) => interp.format_value(&v, f),
        _ => String::new(),
    }
}

/// A navigation stack: the screens pushed above its root.
#[derive(Debug, Clone, Default)]
pub(crate) struct NavStack {
    /// Pushed destinations not represented in a `path` binding.
    pub(crate) entries: Vec<NavEntry>,
    /// Identities of the screens of the `path` binding, by position (value description,
    /// serial): a screen keeps its state while its value stays at its position.
    pub(crate) bound: Vec<(String, u64)>,
    /// The `path:` binding of the last render.
    pub(crate) path: Option<Value>,
    /// Where each screen above the root came from in the last render, bottom to top.
    pub(crate) screens: Vec<ScreenSource>,
}

/// Where a pushed screen comes from (popping it undoes that).
#[derive(Debug, Clone)]
pub(crate) enum ScreenSource {
    /// Element `index` of the `path` binding.
    Bound(usize),
    /// Entry `index` of [`NavStack::entries`].
    Entry(usize),
    /// A `navigationDestination(isPresented:)` / `(item:)` binding (`false` / `nil` pops).
    Presented { binding: Value, item: bool },
}

/// A pushed screen.
#[derive(Debug, Clone)]
pub(crate) struct NavEntry {
    /// Unique number: the screen's identity (a fresh push gets fresh state).
    pub(crate) serial: u64,
    /// What it shows.
    pub(crate) dest: Dest,
    /// The link that pushed it (its destination is refreshed when the link is rebuilt).
    pub(crate) origin: String,
}

/// A screen transition running on the virtual clock (animations on).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Transition {
    /// What moves.
    pub(crate) kind: TransitionKind,
    /// The navigation stack or presentation that moves.
    pub(crate) key: String,
    /// Start, in virtual milliseconds.
    pub(crate) start: f64,
    /// Duration in milliseconds.
    pub(crate) duration: f64,
}

/// Kinds of transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TransitionKind {
    /// A screen slides in from the trailing edge.
    Push,
    /// A sheet slides up.
    Present,
}

/// Momentum of a scroll view after a fling, in points per second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Momentum {
    pub(crate) vx: f32,
    pub(crate) vy: f32,
}

/// View state kept by the session between renders.
#[derive(Debug, Default)]
pub(crate) struct UiState {
    /// Navigation stacks by identity.
    pub(crate) nav: BTreeMap<String, NavStack>,
    /// Selected tab of `TabView`s without a selection binding.
    pub(crate) tabs: BTreeMap<String, usize>,
    /// Expansion of `DisclosureGroup`s without a binding.
    pub(crate) expanded: BTreeMap<String, bool>,
    /// The focused text field.
    pub(crate) focus: Option<String>,
    /// Caret position (in characters) of fields edited since they were focused.
    pub(crate) carets: BTreeMap<String, usize>,
    /// What is typed in the focused field when it edits a value: the value is written when
    /// editing ends, as in iOS.
    pub(crate) draft: Option<(String, String)>,
    /// Open menus.
    pub(crate) menus: BTreeSet<String>,
    /// Views whose `onAppear` / `task` already ran.
    pub(crate) appeared: BTreeSet<String>,
    /// `onDisappear` actions of the views on screen.
    pub(crate) disappear: BTreeMap<String, (Value, Scope)>,
    /// Last value seen by each `onChange(of:)`: its description and the value.
    pub(crate) changes: BTreeMap<String, (String, Value)>,
    /// The subscriptions of the `onReceive(_:)` of the views on screen, by identity.
    pub(crate) receivers: BTreeMap<String, Value>,
    /// The containers `.modelContainer(for:)` made, by view identity.
    pub(crate) containers: BTreeMap<String, Value>,
    /// Scroll offsets by scroll view identity, clamped at each render.
    pub(crate) scroll_offsets: BTreeMap<String, (f32, f32)>,
    /// Largest offset of each scroll view of the last render.
    pub(crate) scroll_limits: BTreeMap<String, (f32, f32)>,
    /// Scroll views laid out right to left: a finger moving right scrolls them forward.
    pub(crate) rtl_scrolls: BTreeSet<String>,
    /// Scroll views moving after a fling.
    pub(crate) momentum: BTreeMap<String, Momentum>,
    /// Positions of the scroll views that stop at views (ADR-0033).
    pub(crate) scroll: crate::scrolling::ScrollState,
    /// Frames of the last render by identity (menus open next to their button).
    pub(crate) anchors: BTreeMap<String, Rect>,
    /// `@AppStorage` cells by key (shared by every view using the key).
    pub(crate) app_storage: BTreeMap<String, Rc<RefCell<Value>>>,
    /// Running transition.
    pub(crate) transition: Option<Transition>,
    /// Next serial for pushed screens.
    pub(crate) serial: u64,
    /// Description of the initial value of each `@State`-like cell, by view identity and
    /// property (hot reload keeps a value only while its initial value is unchanged).
    pub(crate) initials: BTreeMap<String, Vec<(Rc<str>, String)>>,
    /// State of the previous version of the program waiting for its views (hot reload):
    /// by view identity, property, initial value description and the ported value.
    pub(crate) seed: BTreeMap<String, Vec<(Rc<str>, String, Value)>>,
    /// Cells restored from [`Self::seed`] and cells that had to start fresh.
    pub(crate) adopted: (usize, usize),
}

impl UiState {
    /// A new serial number.
    pub(crate) fn next_serial(&mut self) -> u64 {
        self.serial += 1;
        self.serial
    }
}

/// Keys the session understands (window keyboard input, MCP `type_text`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Deletes the character before the caret.
    Backspace,
    /// Deletes the character after the caret.
    Delete,
    /// Moves the caret one character left.
    Left,
    /// Moves the caret one character right.
    Right,
    /// Moves the caret to the start of the text.
    Home,
    /// Moves the caret to the end of the text.
    End,
    /// Submits a single-line field (runs `onSubmit`), inserts a newline in a multi-line one.
    Return,
    /// Ends editing; without a focused field, goes back (pops a screen or closes the top
    /// presentation).
    Escape,
}

/// Result of hit testing a subtree.
enum Hit {
    /// The point is outside or the subtree draws nothing there.
    Miss,
    /// Something drawn at the point takes the touch; the tappable node that receives it, if
    /// any.
    Absorbed(Option<NodeId>),
}

/// `true` if `f` contains `p`.
fn contains(f: Rect, p: Point) -> bool {
    p.x >= f.x && p.y >= f.y && p.x < f.max_x() && p.y < f.max_y()
}

/// `true` if the node draws something that takes touches (opaque content).
fn draws_content(draw: &Draw) -> bool {
    match draw {
        Draw::Text(_)
        | Draw::Image { .. }
        | Draw::Symbol { .. }
        | Draw::Switch { .. }
        | Draw::Slider { .. }
        | Draw::Progress { .. }
        | Draw::Spinner { .. }
        | Draw::Ring { .. }
        | Draw::Chart(_)
        | Draw::Placeholder { .. } => true,
        Draw::Shape { fill, .. } => fill.as_ref().is_some_and(|f| f.main_color().a > 0.0),
        _ => false,
    }
}

/// `true` if `p` is on the line of a stroked shape: a card outlined by an overlay lets touches
/// through to what it frames.
fn on_stroke(tree: &ViewTree, draw: &Draw, f: Rect, p: Point) -> bool {
    let Draw::Shape {
        shape,
        stroke: Some((_, width, inside)),
        ..
    } = draw
    else {
        return false;
    };
    let (w, h) = (f.width / 2.0, f.height / 2.0);
    let (dx, dy) = ((p.x - f.x - w).abs(), (p.y - f.y - h).abs());
    // The distance to the outline, negative inside of it.
    let rounded = |radius: f32| {
        let r = radius.min(w).min(h).max(0.0);
        let (x, y) = (dx - w + r, dy - h + r);
        x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - r
    };
    let ellipse = |rx: f32, ry: f32| {
        let ratio = (dx / rx.max(0.01)).hypot(dy / ry.max(0.01));
        (ratio - 1.0) * rx.min(ry)
    };
    let distance = match shape {
        ShapeKind::Rect => rounded(0.0),
        ShapeKind::RoundedRect { radius, .. } => rounded(*radius),
        ShapeKind::Capsule => rounded(f32::MAX),
        ShapeKind::Circle | ShapeKind::Arc { circle: true, .. } => ellipse(w.min(h), w.min(h)),
        ShapeKind::Ellipse | ShapeKind::Arc { .. } => ellipse(w, h),
        ShapeKind::Path(i) => match tree.paths.get(*i) {
            Some(path) => distance_to(&path.elements, Point::new(p.x - f.x, p.y - f.y)),
            None => return false,
        },
    };
    if *inside {
        distance <= 0.0 && distance > -width
    } else {
        distance.abs() < width / 2.0
    }
}

/// The distance from `p` to the lines of a path, curves cut in eight.
fn distance_to(path: &[PathEl], p: Point) -> f32 {
    const CUTS: u8 = 8;
    let segment = |a: Point, b: Point| {
        let (x, y) = (b.x - a.x, b.y - a.y);
        let len = x * x + y * y;
        let t = if len > 0.0 {
            (((p.x - a.x) * x + (p.y - a.y) * y) / len).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p.x - a.x - x * t).hypot(p.y - a.y - y * t)
    };
    let (mut best, mut start, mut at) = (f32::MAX, Point::default(), Point::default());
    let mut line_to = |at: &mut Point, to: Point| {
        best = best.min(segment(*at, to));
        *at = to;
    };
    for el in path {
        let (c1, c2, end) = match *el {
            PathEl::MoveTo(to) => {
                (start, at) = (to, to);
                continue;
            }
            PathEl::LineTo(to) => {
                line_to(&mut at, to);
                continue;
            }
            PathEl::Close => {
                line_to(&mut at, start);
                continue;
            }
            PathEl::QuadTo(c, to) => {
                let third = |a: f32, b: f32| a + (b - a) * 2.0 / 3.0;
                (
                    Point::new(third(at.x, c.x), third(at.y, c.y)),
                    Point::new(third(to.x, c.x), third(to.y, c.y)),
                    to,
                )
            }
            PathEl::CurveTo(c1, c2, to) => (c1, c2, to),
        };
        let from = at;
        for i in 1..=CUTS {
            let t = f32::from(i) / f32::from(CUTS);
            let u = 1.0 - t;
            let mix = |a: f32, b: f32, c: f32, d: f32| {
                u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
            };
            let to = Point::new(
                mix(from.x, c1.x, c2.x, end.x),
                mix(from.y, c1.y, c2.y, end.y),
            );
            line_to(&mut at, to);
        }
    }
    best
}

/// The deepest tappable node at `p`, if any: children are tested from the top of the
/// drawing order down, clipped subtrees only inside their clip, hidden and transparent
/// subtrees never; opaque content on top of a control blocks it.
pub(crate) fn hit_test(tree: &ViewTree, frames: &[Rect], p: Point) -> Option<NodeId> {
    hit_by(tree, frames, p, &|n: &ViewNode| n.tappable)
}

/// [`hit_test`] for the nodes `wants` accepts (drag gestures, scroll views): the innermost
/// wanted node at or above the view that absorbs the touch. Wanted nodes absorb touches
/// anywhere in their frame, like tappable ones.
pub(crate) fn hit_by(
    tree: &ViewTree,
    frames: &[Rect],
    p: Point,
    wants: &dyn Fn(&ViewNode) -> bool,
) -> Option<NodeId> {
    let root = tree.root?;
    match hit(tree, frames, root, p, 0, wants) {
        Hit::Absorbed(t) => t,
        Hit::Miss => None,
    }
}

fn hit(
    tree: &ViewTree,
    frames: &[Rect],
    id: NodeId,
    p: Point,
    depth: usize,
    wants: &dyn Fn(&ViewNode) -> bool,
) -> Hit {
    let Some(n) = tree.get(id) else {
        return Hit::Miss;
    };
    if depth > 400 {
        return Hit::Miss;
    }
    let f = frames.get(id).copied().unwrap_or_default();
    match &n.draw {
        Draw::Hidden => return Hit::Miss,
        Draw::Opacity(o) if o.is_nan() || *o <= 0.0 => return Hit::Miss,
        Draw::Clip(_) if !contains(f, p) => return Hit::Miss,
        _ => {}
    }
    // Topmost first: the reverse of the painting order (a background's base is painted
    // last, so it is tested first).
    let order: Vec<NodeId> = match n.layout {
        Kind::Background { .. } => {
            let mut v: Vec<NodeId> = n.children.iter().skip(1).copied().collect();
            v.reverse();
            if let Some(&b) = n.children.first() {
                v.insert(0, b);
            }
            v
        }
        _ => {
            let mut v = tree.painted(&n.children);
            v.reverse();
            v
        }
    };
    for c in order {
        match hit(tree, frames, c, p, depth + 1, wants) {
            Hit::Miss => {}
            Hit::Absorbed(Some(t)) => return Hit::Absorbed(Some(t)),
            Hit::Absorbed(None) => {
                return Hit::Absorbed(wants(n).then_some(id));
            }
        }
    }
    let wanted = wants(n);
    if (contains(f, p) && (wanted || draws_content(&n.draw))) || on_stroke(tree, &n.draw, f, p) {
        return Hit::Absorbed(wanted.then_some(id));
    }
    Hit::Miss
}

/// Parent of every node reachable from the root (`None` for the root and unreachable nodes).
pub(crate) fn parents(tree: &ViewTree) -> Vec<Option<NodeId>> {
    let mut out = vec![None; tree.nodes.len()];
    let Some(root) = tree.root else {
        return out;
    };
    let mut stack = vec![root];
    let mut seen = vec![false; tree.nodes.len()];
    while let Some(id) = stack.pop() {
        if seen.get(id).copied().unwrap_or(true) {
            continue;
        }
        if let Some(s) = seen.get_mut(id) {
            *s = true;
        }
        if let Some(n) = tree.get(id) {
            for &c in &n.children {
                if let Some(slot) = out.get_mut(c)
                    && slot.is_none()
                    && c != root
                {
                    *slot = Some(id);
                }
                stack.push(c);
            }
        }
    }
    out
}

/// The nodes on screen (reachable from the root, not hidden), in tree order.
pub(crate) fn visible(tree: &ViewTree) -> Vec<NodeId> {
    let mut out = Vec::new();
    let Some(root) = tree.root else {
        return out;
    };
    let mut stack = vec![(root, 0usize)];
    while let Some((id, depth)) = stack.pop() {
        let Some(n) = tree.get(id) else { continue };
        if depth > 400 || matches!(n.draw, Draw::Hidden) {
            continue;
        }
        if matches!(n.draw, Draw::Opacity(o) if o.is_nan() || o <= 0.0) {
            continue;
        }
        out.push(id);
        for &c in n.children.iter().rev() {
            stack.push((c, depth + 1));
        }
    }
    out
}

/// Deceleration of a flung scroll view per 1/60 s frame (`UIScrollView`'s normal rate,
/// 0.998 per millisecond, raised to 1000 / 60).
pub(crate) const MOMENTUM_DECAY: f32 = 0.967_19;
/// A fling stops below this speed (points per second).
pub(crate) const MOMENTUM_STOP: f32 = 12.0;
/// Frame of the momentum simulation, in milliseconds.
pub(crate) const FRAME_MS: f64 = 1000.0 / 60.0;
/// Duration of push / pop transitions (ms).
pub(crate) const PUSH_MS: f64 = 350.0;
/// Duration of the sheet transition (ms).
pub(crate) const SHEET_MS: f64 = 300.0;

/// Ease-in-out progress of a transition, 0…1 (cubic, no transcendental function).
pub(crate) fn ease(t: f64) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let e = if t < 0.5 {
        4.0 * t * t * t
    } else {
        let u = -2.0 * t + 2.0;
        1.0 - u * u * u / 2.0
    };
    #[allow(clippy::cast_possible_truncation)]
    let e = e as f32;
    e
}

/// Edits `text` for `key` at `caret` (Unicode scalars, like every caret here); returns the new text
/// and caret. The keys step over whole Swift `Character`s: an emoji made of several scalars is one.
pub(crate) fn edit(text: &str, caret: usize, key: Key) -> (String, usize) {
    let chars: Vec<char> = text.chars().collect();
    let caret = caret.min(chars.len());
    let mut stops = vec![0];
    for character in swiftpeek_interp::chars::graphemes(text) {
        stops.push(stops.last().copied().unwrap_or(0) + character.chars().count());
    }
    let before = stops.iter().rev().find(|s| **s < caret).copied();
    let after = stops.iter().find(|s| **s > caret).copied();
    let (before, after) = (before.unwrap_or(0), after.unwrap_or(chars.len()));
    match key {
        Key::Backspace if caret > 0 => {
            let mut c = chars;
            c.drain(before..caret);
            (c.into_iter().collect(), before)
        }
        Key::Delete if caret < chars.len() => {
            let mut c = chars;
            c.drain(caret..after);
            (c.into_iter().collect(), caret)
        }
        Key::Left => (text.to_owned(), before),
        Key::Right => (text.to_owned(), after),
        Key::Home => (text.to_owned(), 0),
        Key::End => (text.to_owned(), chars.len()),
        _ => (text.to_owned(), caret),
    }
}

/// Inserts `s` into `text` at `caret` (characters); returns the new text and caret.
pub(crate) fn insert(text: &str, caret: usize, s: &str) -> (String, usize) {
    let mut chars: Vec<char> = text.chars().collect();
    let caret = caret.min(chars.len());
    let ins: Vec<char> = s.chars().collect();
    let n = ins.len();
    chars.splice(caret..caret, ins);
    (chars.into_iter().collect(), caret + n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_moves_the_caret() {
        assert_eq!(insert("ac", 1, "b"), ("abc".to_owned(), 2));
        assert_eq!(insert("é", 9, "!"), ("é!".to_owned(), 2));
        assert_eq!(edit("abc", 2, Key::Backspace), ("ac".to_owned(), 1));
        assert_eq!(edit("abc", 0, Key::Backspace), ("abc".to_owned(), 0));
        assert_eq!(edit("abc", 1, Key::Delete), ("ac".to_owned(), 1));
        assert_eq!(edit("abc", 3, Key::Delete), ("abc".to_owned(), 3));
        assert_eq!(edit("abc", 3, Key::Left).1, 2);
        assert_eq!(edit("abc", 3, Key::Right).1, 3);
        assert_eq!(edit("abc", 2, Key::Home).1, 0);
        assert_eq!(edit("abc", 0, Key::End).1, 3);
    }

    #[test]
    fn keys_step_over_whole_emoji() {
        // A thumb with a skin tone (2 scalars), a family (7), a flag (2), a keycap (3).
        let text = "a👍🏽👨‍👩‍👧‍👦🇫🇷1️⃣";
        assert_eq!(text.chars().count(), 15);
        let mut left = vec![15];
        while let Some(&at) = left.last().filter(|at| **at > 0) {
            left.push(edit(text, at, Key::Left).1);
        }
        assert_eq!(left, [15, 12, 10, 3, 1, 0]);
        assert_eq!(edit(text, 3, Key::Right).1, 10);
        assert_eq!(edit(text, 10, Key::Backspace), ("a👍🏽🇫🇷1️⃣".to_owned(), 3));
        assert_eq!(edit(text, 1, Key::Delete), ("a👨‍👩‍👧‍👦🇫🇷1️⃣".to_owned(), 1));
        // A caret left inside a character by a change of the text.
        assert_eq!(edit("👍🏽!", 1, Key::Right).1, 2);
    }

    #[test]
    fn easing_is_monotonic_and_bounded() {
        assert_eq!(ease(-1.0), 0.0);
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        assert_eq!(ease(2.0), 1.0);
        assert!((ease(0.5) - 0.5).abs() < 1e-6);
        let mut last = 0.0;
        for i in 0..=100 {
            let e = ease(f64::from(i) / 100.0);
            assert!(e >= last);
            last = e;
        }
    }
}
