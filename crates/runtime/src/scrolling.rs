//! Where scroll views stop (ADR-0033): `scrollTargetBehavior(.viewAligned)` and `.paging`,
//! `scrollTargetLayout`, `scrollPosition`, `ScrollViewProxy.scrollTo`, `defaultScrollAnchor`,
//! and the sizes relative to a container (`containerRelativeFrame`, `safeAreaPadding`).
//!
//! The builder records what each scroll view asks for ([`ScrollInfo`]) and the identity of the
//! views ([`Scrolling::identify`]); once the tree is laid out, the views a scroll view can stop
//! at are measured in the coordinates of its content, which do not depend on its offset. The
//! session then moves offsets: at once, never in the middle of a touch.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use swiftpeek_index::{Category, Severity};
use swiftpeek_interp::Value;
use swiftpeek_interp::geometry::{num as float, unit_point_of};
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Alignment, Insets, Kind, Rect, Size};

use crate::Session;
use crate::build::{Builder, Env, member_name};
use crate::interact::Scope;
use crate::preferences::parents;
use crate::style::{self, native, number};
use crate::tree::{Draw, NodeId, ViewTree};

/// Time a release velocity is projected over (the normal deceleration rate of UIKit).
const PROJECTION_S: f32 = 0.499;
/// Offsets closer than this are the same.
const SAME: f32 = 0.5;
/// `safeAreaPadding()` without a length.
const DEFAULT_PADDING: f32 = 16.0;

/// How far one gesture can take a scroll view that stops at views.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Limit {
    /// `.never`: as far as the gesture goes.
    None,
    /// `.automatic`, `.always`: the views of one container.
    Container,
    /// `.alwaysByOne`.
    One,
}

/// `scrollTargetBehavior`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Behavior {
    /// `.viewAligned`.
    Views(Limit),
    /// `.paging`.
    Pages,
}

/// The options of the scroll view below (they apply to one scroll view, not to those inside).
#[derive(Debug, Clone, Default)]
pub(crate) struct ScrollEnv {
    pub(crate) behavior: Option<Behavior>,
    /// The binding of `scrollPosition(id:)` / `scrollPosition(_:)` and its anchor.
    pub(crate) position: Option<(Value, Option<(f32, f32)>)>,
    /// `defaultScrollAnchor`: the initial offset, kept as the content changes.
    pub(crate) anchor: Option<(f32, f32)>,
    /// `defaultScrollAnchor`: where content shorter than the view sits.
    pub(crate) align: Option<(f32, f32)>,
    /// `scrollClipDisabled`.
    pub(crate) unclipped: bool,
    /// `scrollDisabled`: touches do not move it.
    pub(crate) disabled: bool,
}

/// An identity of a view.
#[derive(Debug, Clone)]
pub(crate) struct Identity {
    pub(crate) value: Value,
    /// The identity of a row of `ForEach(0..<n)`: a program cannot scroll to it, unless the
    /// view also has an `.id(…)` (iOS 18 Simulator, L48).
    pub(crate) positional: bool,
    /// What a picker or a `TabView` takes for the tag of a row that has none.
    pub(crate) tag: Value,
}

/// A view a scroll view can stop at, in the coordinates of its content.
#[derive(Debug, Clone)]
struct Stop {
    /// Its identities, with their keys.
    ids: Vec<(String, Identity)>,
    frame: Rect,
}

/// A scroll view of the last build.
#[derive(Debug, Clone, Default)]
pub(crate) struct ScrollInfo {
    options: ScrollEnv,
    /// `contentMargins`: what is aligned stops inside them.
    margins: Insets,
    size: Size,
    content: Size,
    /// The views of its `scrollTargetLayout`.
    stops: Vec<Stop>,
    /// Every view with an identity (measured when a request needs it).
    all: Vec<Stop>,
    rtl: bool,
}

/// `containerRelativeFrame`.
struct Relative {
    node: NodeId,
    axes: (bool, bool),
    /// `count`, `span` and `spacing`.
    share: Option<(f32, f32, f32)>,
    /// `{ length, axis in … }`.
    length: Option<Value>,
}

/// What a build records about scroll views and identities.
#[derive(Default)]
pub(crate) struct Scrolling {
    /// Identity of the rows of `ForEach`, by path.
    pub(crate) rows: BTreeMap<String, Identity>,
    /// Identities of the nodes, innermost first.
    ids: BTreeMap<NodeId, Vec<Identity>>,
    /// The stacks of `scrollTargetLayout()`.
    layouts: BTreeSet<NodeId>,
    /// The views of `scrollTarget()`.
    targets: BTreeSet<NodeId>,
    views: Vec<(NodeId, ScrollInfo)>,
    relative: Vec<Relative>,
}

impl Scrolling {
    /// Gives `node` the identity `id`.
    pub(crate) fn identify(&mut self, node: Option<&NodeId>, id: Identity) {
        if let Some(&n) = node {
            self.ids.entry(n).or_default().push(id);
        }
    }
}

/// The scroll views of the last build, by identity.
pub(crate) type Scrolls = BTreeMap<String, ScrollInfo>;

/// A call of `ScrollViewProxy.scrollTo(id, anchor:)`.
#[derive(Debug, Clone)]
pub(crate) struct ScrollRequest {
    /// Key of the identity.
    pub(crate) id: String,
    pub(crate) anchor: Option<(f32, f32)>,
    /// Path of the `ScrollViewReader` of the proxy.
    pub(crate) reader: Option<String>,
}

/// What the session keeps about scroll views between builds.
#[derive(Debug, Default, Clone)]
pub(crate) struct ScrollState {
    /// `scrollTo` calls waiting for the next layout.
    pub(crate) requests: Vec<ScrollRequest>,
    /// Description of the last position read from (or written to) a `scrollPosition`.
    positions: BTreeMap<String, String>,
    /// Offset put by a `defaultScrollAnchor`: kept there as the content changes, until the
    /// view is scrolled.
    anchored: BTreeMap<String, (f32, f32)>,
    /// Scroll views that moved since they last stopped, with the offset they left.
    pub(crate) moving: BTreeMap<String, (f32, f32)>,
    /// Scroll views moved by the user since the last build.
    pub(crate) moved: BTreeSet<String>,
}

/// `true` if the view at `path` is the one at `parent` or inside it.
fn inside(path: &str, parent: &str) -> bool {
    path.strip_prefix(parent)
        .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphanumeric()))
}

#[allow(clippy::cast_possible_truncation)]
fn unit(v: &Value) -> Option<(f32, f32)> {
    unit_point_of(v).map(|(x, y)| (x as f32, y as f32))
}

impl Builder<'_> {
    /// The modifiers of scroll views and container-relative sizes; `None` for others.
    pub(crate) fn scroll_modifier(
        &mut self,
        n: &NativeValue,
        member: &str,
        base: &Value,
        env: &Env,
        path: &str,
    ) -> Option<Vec<NodeId>> {
        let first = n.args.first().map(|(_, a)| a);
        let on = |k: &str| !matches!(n.arg(k), Some(Value::Bool(false)));
        let mut options = env.scroll.as_deref().cloned().unwrap_or_default();
        match member {
            "scrollTargetBehavior" => options.behavior = self.behavior(first?),
            "scrollPosition" => {
                let binding = first.filter(|b| matches!(b, Value::Binding(_)))?.clone();
                options.position = Some((binding, n.arg("anchor").and_then(unit)));
            }
            "defaultScrollAnchor" => {
                let at = first.and_then(unit);
                match member_name(n.arg("role")).as_deref() {
                    Some("alignment") => options.align = at,
                    Some(_) => options.anchor = at,
                    None => (options.anchor, options.align) = (at, at),
                }
            }
            "scrollClipDisabled" => options.unclipped = !matches!(first, Some(Value::Bool(false))),
            "scrollDisabled" => options.disabled = !matches!(first, Some(Value::Bool(false))),
            "scrollTargetLayout" | "scrollTarget" => {
                let kids = self.build(base, env, path);
                if on("isEnabled") {
                    let set = if member == "scrollTarget" {
                        &mut self.scrolling.targets
                    } else {
                        &mut self.scrolling.layouts
                    };
                    set.extend(&kids);
                }
                return Some(kids);
            }
            "containerRelativeFrame" => return Some(self.relative_frame(n, base, env, path)),
            "safeAreaPadding" => return Some(self.safe_area_padding(n, base, env, path)),
            _ => return None,
        }
        let e = Env {
            scroll: Some(Rc::new(options)),
            ..env.clone()
        };
        Some(self.build(base, &e, path))
    }

    fn behavior(&mut self, v: &Value) -> Option<Behavior> {
        let Some(b) = native(v) else {
            self.diag(
                "view.unsupported-modifier",
                Severity::Info,
                Category::Runtime,
                "A custom `ScrollTargetBehavior` is not run: the scroll view stops where the finger leaves it.".to_owned(),
            );
            return None;
        };
        if &*b.ty == "PagingScrollTargetBehavior" {
            return Some(Behavior::Pages);
        }
        let limit = match member_name(b.arg("limitBehavior")).as_deref() {
            Some("never") => Limit::None,
            Some("alwaysByOne") => Limit::One,
            _ => Limit::Container,
        };
        Some(Behavior::Views(limit))
    }

    /// `containerRelativeFrame`: a frame whose lengths come from the scroll view (or the
    /// screen) around it, once laid out.
    fn relative_frame(
        &mut self,
        n: &NativeValue,
        base: &Value,
        env: &Env,
        path: &str,
    ) -> Vec<NodeId> {
        let kids = self.build(base, env, path);
        let axes = match n.arg("axes") {
            Some(Value::Array(a) | Value::Set(a)) => {
                a.iter().filter_map(|v| member_name(Some(v))).collect()
            }
            other => Vec::from_iter(member_name(other)),
        };
        let has = |a: &str| axes.iter().any(|x| x == a || x == "all");
        let get = |k: &str| n.arg(k).and_then(number).filter(|v| v.is_finite());
        let share = get("count").map(|c| {
            (
                c.max(1.0),
                get("span").unwrap_or(1.0).max(1.0),
                get("spacing").unwrap_or(0.0),
            )
        });
        let alignment = n
            .arg("alignment")
            .and_then(style::alignment)
            .unwrap_or(Alignment::CENTER);
        let length = n.arg("length").cloned();
        kids.into_iter()
            .map(|k| {
                let kind = Kind::Frame {
                    width: None,
                    height: None,
                    alignment,
                };
                let node = self.wrap(k, ".containerRelativeFrame", kind, Draw::None);
                self.scrolling.relative.push(Relative {
                    node,
                    axes: (has("horizontal"), has("vertical")),
                    share,
                    length: length.clone(),
                });
                node
            })
            .collect()
    }

    /// `safeAreaPadding`: the content margins of a scroll view, the padding of another view.
    fn safe_area_padding(
        &mut self,
        n: &NativeValue,
        base: &Value,
        env: &Env,
        path: &str,
    ) -> Vec<NodeId> {
        let insets = crate::build::padding_insets_or(n, DEFAULT_PADDING);
        let mut root = base.clone();
        for _ in 0..256 {
            let Some(next) = native(&root).and_then(|v| v.recv.clone()) else {
                break;
            };
            root = next;
        }
        if native(&root).is_some_and(|v| &*v.ty == "ScrollView") {
            let mut e = env.clone();
            let m = &mut e.content_margins;
            m.top += insets.top;
            m.leading += insets.leading;
            m.bottom += insets.bottom;
            m.trailing += insets.trailing;
            return self.build(base, &e, path);
        }
        let kids = self.build(base, env, path);
        kids.into_iter()
            .map(|k| self.wrap(k, ".safeAreaPadding", Kind::Padding(insets), Draw::None))
            .collect()
    }

    /// Records the scroll view `node`.
    pub(crate) fn register_scroll(&mut self, node: NodeId, options: ScrollEnv, margins: Insets) {
        if self.hidden_tab > 0 {
            return;
        }
        if let Some((binding, _)) = &options.position
            && let Some(id) = self.tree.get(node).map(|n| n.id.clone())
            && !self.ui.scroll.positions.contains_key(&id)
        {
            // The view a position names when the scroll view is made does not move it; one it
            // names later does, from `onAppear` on. An edge or a point does at once (iOS 18
            // Simulator, L48).
            let first = self.interp.read_binding(binding);
            let elsewhere = ["_edge", "_x", "_y"].iter().any(|name| {
                position_member(&first, name).is_some_and(|v| !matches!(v, Value::Nil))
            });
            if !elsewhere {
                let key = self.interp.identity_key(&first);
                self.ui.scroll.positions.insert(id, key);
            }
        }
        let info = ScrollInfo {
            options,
            margins,
            ..ScrollInfo::default()
        };
        self.scrolling.views.push((node, info));
    }

    /// Sets the frames relative to their container; `true` if one changed (lay out again).
    pub(crate) fn resolve_relative(&mut self, frames: &[Rect]) -> bool {
        if self.scrolling.relative.is_empty() {
            return false;
        }
        let parents = parents(&self.tree);
        let safe = self.screen.safe_area;
        let mut changed = false;
        for r in std::mem::take(&mut self.scrolling.relative) {
            // The nearest scroll view, else the screen inside its safe area.
            let mut size = safe.size();
            let mut cur = parents.get(r.node).copied().flatten();
            let mut steps = 0;
            while let Some(i) = cur {
                if let Some((_, info)) = self.scrolling.views.iter().find(|(n, _)| *n == i) {
                    let f = frames.get(i).copied().unwrap_or_default();
                    let m = info.margins;
                    size = Size::new(
                        (f.width - m.leading - m.trailing).max(0.0),
                        (f.height - m.top - m.bottom).max(0.0),
                    );
                    break;
                }
                cur = parents.get(i).copied().flatten();
                steps += 1;
                if steps > parents.len() {
                    break;
                }
            }
            let mut length = |total: f32, axis: &str| -> f32 {
                let v = match (&r.share, &r.length) {
                    (Some((count, span, spacing)), _) => {
                        let one = (total - spacing * (count - 1.0)) / count;
                        one * span + spacing * (span - 1.0)
                    }
                    (_, Some(f)) => {
                        let axis = Value::native("Axis", axis, None, Vec::new());
                        let args = vec![Value::Double(f64::from(total)), axis];
                        #[allow(clippy::cast_possible_truncation)]
                        let v =
                            float(&self.interp.call_closure(f, args)).map_or(total, |v| v as f32);
                        v
                    }
                    _ => total,
                };
                if v.is_finite() { v.max(0.0) } else { total }
            };
            let w = r.axes.0.then(|| length(size.width, "horizontal"));
            let h = r.axes.1.then(|| length(size.height, "vertical"));
            if let Some(Kind::Frame { width, height, .. }) =
                self.tree.nodes.get_mut(r.node).map(|n| &mut n.layout)
            {
                let near = |a: Option<f32>, b: Option<f32>| match (a, b) {
                    (Some(a), Some(b)) => (a - b).abs() < 0.01,
                    (a, b) => a == b,
                };
                if !near(*width, w) || !near(*height, h) {
                    (*width, *height) = (w, h);
                    changed = true;
                }
            }
            self.scrolling.relative.push(r);
        }
        changed
    }

    /// Measures where the scroll views can stop. `every`: a `scrollTo` waits, so every view
    /// with an identity counts.
    pub(crate) fn measure_scrolls(&mut self, frames: &[Rect], every: bool) -> Scrolls {
        let rtl = crate::direction::right_to_left_nodes(&self.tree);
        let views = std::mem::take(&mut self.scrolling.views);
        let mut out = Scrolls::new();
        for (node, mut info) in views {
            let Some(n) = self.tree.get(node) else {
                continue;
            };
            let content = n.children.first().copied();
            let of = |i: NodeId| frames.get(i).copied().unwrap_or_default();
            info.size = of(node).size();
            info.rtl = rtl.contains(&node);
            let id = n.id.clone();
            let o = &info.options;
            if let Some(content) = content {
                info.content = of(content).size();
                if every || o.behavior.is_some() || o.position.is_some() {
                    let mut walk = Walk {
                        scrolling: &self.scrolling,
                        tree: &self.tree,
                        frames,
                        origin: of(content),
                        rtl: info.rtl,
                        every: every || o.position.is_some(),
                        stops: Vec::new(),
                        all: Vec::new(),
                    };
                    walk.visit(content, 0);
                    let (stops, all) = (walk.stops, walk.all);
                    info.stops = self.with_keys(stops);
                    info.all = self.with_keys(all);
                }
            }
            out.insert(id, info);
        }
        out
    }

    fn with_keys(&mut self, found: Vec<(Vec<Identity>, Rect)>) -> Vec<Stop> {
        found
            .into_iter()
            .map(|(ids, frame)| Stop {
                ids: ids
                    .into_iter()
                    .map(|v| (self.interp.identity_key(&v.value), v))
                    .collect(),
                frame,
            })
            .collect()
    }
}

/// A walk of the content of a scroll view.
struct Walk<'a> {
    scrolling: &'a Scrolling,
    tree: &'a ViewTree,
    frames: &'a [Rect],
    origin: Rect,
    rtl: bool,
    every: bool,
    stops: Vec<(Vec<Identity>, Rect)>,
    all: Vec<(Vec<Identity>, Rect)>,
}

impl Walk<'_> {
    fn frame(&self, id: NodeId) -> Rect {
        let f = self.frames.get(id).copied().unwrap_or_default();
        let x = if self.rtl {
            self.origin.max_x() - f.max_x()
        } else {
            f.x - self.origin.x
        };
        Rect::new(x, f.y - self.origin.y, f.width, f.height)
    }

    fn visit(&mut self, id: NodeId, depth: usize) {
        let Some(n) = self.tree.get(id) else { return };
        if depth > 400 || (depth > 0 && matches!(n.layout, Kind::Scroll { .. })) {
            return;
        }
        if self.every
            && let Some(ids) = self.scrolling.ids.get(&id)
        {
            self.all.push((ids.clone(), self.frame(id)));
        }
        if self.scrolling.targets.contains(&id) {
            self.stops.push((self.ids_of(id), self.frame(id)));
        }
        if self.scrolling.layouts.contains(&id) {
            // The stack itself, below its modifiers: every subview is a target.
            let mut stack = n;
            for _ in 0..64 {
                match (&stack.layout, stack.children.as_slice()) {
                    (Kind::Stack { .. } | Kind::Grid { .. } | Kind::EagerGrid { .. }, _) => break,
                    (_, &[only]) => match self.tree.get(only) {
                        Some(next) => stack = next,
                        None => break,
                    },
                    (Kind::Background { .. } | Kind::Overlay { .. }, [base, ..]) => {
                        match self.tree.get(*base) {
                            Some(next) => stack = next,
                            None => break,
                        }
                    }
                    _ => break,
                }
            }
            for &c in &stack.children {
                let spacer = self
                    .tree
                    .get(c)
                    .is_some_and(|n| matches!(n.layout, Kind::Spacer { .. }));
                if !spacer {
                    self.stops.push((self.ids_of(c), self.frame(c)));
                }
            }
        }
        for &c in &n.children {
            self.visit(c, depth + 1);
        }
    }

    /// The identities of `id`, on it or on the only view it wraps.
    fn ids_of(&self, id: NodeId) -> Vec<Identity> {
        let mut out = Vec::new();
        let mut cur = id;
        for _ in 0..64 {
            if let Some(ids) = self.scrolling.ids.get(&cur) {
                out.extend(ids.iter().rev().cloned());
            }
            match self.tree.get(cur).map(|n| n.children.as_slice()) {
                Some(&[only]) => cur = only,
                _ => break,
            }
        }
        out
    }
}

/// One axis of a scroll view: what it shows of its content.
#[derive(Clone, Copy)]
struct Span {
    /// Length of the view, and the margins at both ends.
    view: f32,
    start: f32,
    end: f32,
    /// Largest offset.
    max: f32,
}

impl Span {
    fn inner(self) -> f32 {
        (self.view - self.start - self.end).max(0.0)
    }

    /// The offset that puts the point `a` (0…1) of a view at `pos` on the same point of the
    /// view port; without an anchor, the smallest move from `now` that shows it.
    fn show(self, pos: f32, len: f32, a: Option<f32>, now: f32) -> f32 {
        let at = |a: f32| pos + a * len - self.start - a * self.inner();
        let to = match a {
            Some(a) => at(a),
            None if pos < now + self.start || len > self.inner() => at(0.0),
            None if pos + len > now + self.start + self.inner() => at(1.0),
            None => now,
        };
        to.clamp(0.0, self.max)
    }
}

impl ScrollInfo {
    fn spans(&self) -> (Span, Span) {
        let m = self.margins;
        (
            Span {
                view: self.size.width,
                start: m.leading,
                end: m.trailing,
                max: (self.content.width - self.size.width).max(0.0),
            },
            Span {
                view: self.size.height,
                start: m.top,
                end: m.bottom,
                max: (self.content.height - self.size.height).max(0.0),
            },
        )
    }

    /// The frame of the view a program can scroll to by `key`.
    fn find(&self, key: &str) -> Option<Rect> {
        // An optional id is compared by what it wraps.
        self.stops
            .iter()
            .chain(&self.all)
            .find(|s| s.ids.iter().any(|(k, id)| k == key && !id.positional))
            .map(|s| s.frame)
    }

    fn show(&self, f: Rect, anchor: Option<(f32, f32)>, now: (f32, f32)) -> (f32, f32) {
        let (h, v) = self.spans();
        (
            h.show(f.x, f.width, anchor.map(|a| a.0), now.0),
            v.show(f.y, f.height, anchor.map(|a| a.1), now.1),
        )
    }

    /// Where a scroll view left at `now` stops, coming from `from`. `velocity` is how fast its
    /// content moved when the finger left it (`None`: a wheel or a tool moved it, and a move
    /// too short to reach the next view still goes to it).
    fn stop(&self, from: (f32, f32), now: (f32, f32), velocity: Option<(f32, f32)>) -> (f32, f32) {
        let (h, v) = self.spans();
        let axis = |s: Span, from: f32, now: f32, speed: Option<f32>, at: &dyn Fn(&Rect) -> f32| {
            if s.max <= 0.0 {
                return now;
            }
            let mut stops: Vec<f32> = match self.options.behavior {
                Some(Behavior::Views(_)) => {
                    self.stops.iter().map(|t| at(&t.frame) - s.start).collect()
                }
                Some(Behavior::Pages) if s.view > 0.0 => {
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let pages = (s.max / s.view).ceil().min(10_000.0) as u32;
                    (0..=pages).map(|i| i as f32 * s.view).collect()
                }
                _ => return now,
            };
            if stops.is_empty() {
                return now;
            }
            for t in &mut stops {
                *t = t.clamp(0.0, s.max);
            }
            stops.push(s.max);
            stops.sort_by(f32::total_cmp);
            stops.dedup_by(|a, b| (*a - *b).abs() < SAME);
            let nearest = |x: f32| {
                let mut best = 0;
                for (i, t) in stops.iter().enumerate() {
                    if (t - x).abs() < (stops.get(best).copied().unwrap_or(0.0) - x).abs() {
                        best = i;
                    }
                }
                best
            };
            let origin = nearest(from);
            let goal = now + speed.unwrap_or(0.0) * PROJECTION_S;
            let far = match self.options.behavior {
                Some(Behavior::Views(Limit::None)) => f32::INFINITY,
                _ => s.inner().max(1.0),
            };
            let mut to = nearest(goal.clamp(from - far, from + far));
            if to == origin && speed.is_none() && (now - from).abs() > SAME {
                to = if now > from {
                    (origin + 1).min(stops.len() - 1)
                } else {
                    origin.saturating_sub(1)
                };
            }
            if matches!(
                self.options.behavior,
                Some(Behavior::Pages | Behavior::Views(Limit::One))
            ) {
                to = to.clamp(origin.saturating_sub(1), origin + 1);
            }
            stops.get(to).copied().unwrap_or(now)
        };
        (
            axis(h, from.0, now.0, velocity.map(|v| v.0), &|f| f.x),
            axis(v, from.1, now.1, velocity.map(|v| v.1), &|f| f.y),
        )
    }

    /// The view a `scrollPosition` reports: the one at its anchor, else the first one shown by
    /// more than half.
    fn reported(&self, at: (f32, f32), anchor: Option<(f32, f32)>) -> Option<&Stop> {
        let (h, v) = self.spans();
        let stops = if self.stops.is_empty() {
            &self.all
        } else {
            &self.stops
        };
        let Some((ax, ay)) = anchor else {
            return stops.iter().find(|s| {
                let f = s.frame;
                f.x + f.width / 2.0 >= at.0 + h.start - SAME
                    && f.y + f.height / 2.0 >= at.1 + v.start - SAME
            });
        };
        let off = |s: &Stop| {
            let f = s.frame;
            let x = f.x + ax * f.width - (at.0 + h.start + ax * h.inner());
            let y = f.y + ay * f.height - (at.1 + v.start + ay * v.inner());
            x.hypot(y)
        };
        stops.iter().min_by(|a, b| off(a).total_cmp(&off(b)))
    }
}

/// Members of the prelude's `ScrollPosition`.
fn position_member<'a>(v: &'a Value, name: &str) -> Option<&'a Value> {
    crate::build::struct_field(v, name).filter(|v| !matches!(v, Value::Nil))
}

impl Session {
    /// The scroll view `id` was moved by `scroll` from `from`.
    pub(crate) fn note_scroll(&mut self, id: &str, from: (f32, f32)) {
        self.ui.scroll.anchored.remove(id);
        self.ui.scroll.moved.insert(id.to_owned());
        if self
            .scrolls
            .get(id)
            .is_some_and(|s| s.options.behavior.is_some())
        {
            self.ui.scroll.moving.entry(id.to_owned()).or_insert(from);
        }
    }

    /// `true` if touches cannot move the scroll view `id` (`scrollDisabled`).
    pub(crate) fn scroll_disabled(&self, id: &str) -> bool {
        self.scrolls.get(id).is_some_and(|s| s.options.disabled)
    }

    /// Stops the scroll views that moved at one of their targets. `released`: the finger left
    /// `id` with this velocity of its content.
    pub(crate) fn stop_scrolls(&mut self, released: Option<(&str, (f32, f32))>) {
        for (id, from) in std::mem::take(&mut self.ui.scroll.moving) {
            if self.ui.momentum.contains_key(&id) {
                self.ui.scroll.moving.insert(id, from);
                continue;
            }
            let now = self.scroll_offset(&id);
            let velocity = released.filter(|(r, _)| *r == id).map(|(_, v)| v);
            let Some(info) = self.scrolls.get(&id) else {
                continue;
            };
            let to = info.stop(from, now, velocity);
            if to != now {
                self.ui.scroll.moved.insert(id.clone());
                self.ui.scroll_offsets.insert(id, to);
            }
        }
    }

    /// After a layout: moves scroll views where `scrollTo`, `scrollPosition` and
    /// `defaultScrollAnchor` put them, and reports the ones the user moved. `true` if the tree
    /// must be built again.
    pub(crate) fn sync_scrolls(&mut self) -> bool {
        let requests = std::mem::take(&mut self.ui.scroll.requests);
        let moved = std::mem::take(&mut self.ui.scroll.moved);
        let mut changed = false;
        for (id, info) in std::mem::take(&mut self.scrolls) {
            let now = self.scroll_offset(&id);
            let mut to = now;
            if let Some(a) = info.options.anchor {
                let (h, v) = info.spans();
                let kept = self.ui.scroll.anchored.get(&id);
                let fresh = kept.is_none() && !self.ui.scroll_offsets.contains_key(&id);
                if fresh || kept.is_some_and(|k| *k == now) {
                    to = (h.max * a.0, v.max * a.1);
                    self.ui.scroll.anchored.insert(id.clone(), to);
                }
            }
            for r in &requests {
                if r.reader.as_ref().is_none_or(|p| inside(&id, p))
                    && let Some(f) = info.find(&r.id)
                {
                    to = info.show(f, r.anchor, to);
                    self.ui.scroll.anchored.remove(&id);
                }
            }
            if let Some((binding, anchor)) = info.options.position.clone() {
                if moved.contains(&id) {
                    changed |= self.report_position(&id, &info, &binding, anchor, now);
                } else {
                    to = self.read_position(&id, &info, &binding, anchor, to);
                }
            }
            if to != now {
                self.ui.scroll_offsets.insert(id.clone(), to);
                changed = true;
            }
            self.scrolls.insert(id, info);
        }
        changed
    }

    /// Writes where the user scrolled to in a `scrollPosition`; `true` if it changed.
    fn report_position(
        &mut self,
        id: &str,
        info: &ScrollInfo,
        binding: &Value,
        anchor: Option<(f32, f32)>,
        at: (f32, f32),
    ) -> bool {
        let old = self.interp.read_binding(binding);
        let seen = info.reported(at, anchor).map(|s| s.ids.clone());
        let next = if let Value::Struct(_) = &old {
            let view = seen.and_then(|ids| ids.into_iter().next());
            let args = vec![
                ("user", Value::Bool(true)),
                ("view", view.map_or(Value::Nil, |(_, id)| id.value)),
            ];
            self.interp.prelude_struct("ScrollPosition", args)
        } else {
            // Among the identities of the view, the one of the type of the binding.
            let Some(ids) = seen else { return false };
            let ty = |k: &str| k.split(':').next().map(str::to_owned);
            let was = self.interp.identity_key(&old);
            let same = ids.iter().find(|(k, _)| ty(k) == ty(&was));
            match same.or(ids.first()) {
                Some((_, id)) => id.value.clone(),
                None => return false,
            }
        };
        let key = self.interp.identity_key(&next);
        self.ui.scroll.positions.insert(id.to_owned(), key.clone());
        if self.interp.identity_key(&old) == key {
            return false;
        }
        self.interp.write_binding(binding, next);
        self.handle_requests(&Scope::Root);
        true
    }

    /// The offset a `scrollPosition` asks for when the program changed it.
    fn read_position(
        &mut self,
        id: &str,
        info: &ScrollInfo,
        binding: &Value,
        anchor: Option<(f32, f32)>,
        now: (f32, f32),
    ) -> (f32, f32) {
        let value = self.interp.read_binding(binding);
        let key = self.interp.identity_key(&value);
        let old = self.ui.scroll.positions.insert(id.to_owned(), key.clone());
        if old.as_deref() == Some(&key) || matches!(value, Value::Nil) {
            return now;
        }
        if !matches!(value, Value::Struct(_)) || info.find(&key).is_some() {
            return info.find(&key).map_or(now, |f| info.show(f, anchor, now));
        }
        let (h, v) = info.spans();
        let anchor = position_member(&value, "_anchor").and_then(unit).or(anchor);
        if let Some(target) = position_member(&value, "_id").cloned() {
            let key = self.interp.identity_key(&target);
            return info.find(&key).map_or(now, |f| info.show(f, anchor, now));
        }
        if let Some(edge) = position_member(&value, "_edge") {
            return match member_name(Some(edge)).as_deref() {
                Some("top") => (now.0, 0.0),
                Some("bottom") => (now.0, v.max),
                Some("leading") => (0.0, now.1),
                Some("trailing") => (h.max, now.1),
                _ => now,
            };
        }
        let get = |name: &str, now: f32, max: f32| {
            position_member(&value, name)
                .and_then(number)
                .filter(|v| v.is_finite())
                .map_or(now, |v| v.clamp(0.0, max))
        };
        (get("_x", now.0, h.max), get("_y", now.1, v.max))
    }
}
