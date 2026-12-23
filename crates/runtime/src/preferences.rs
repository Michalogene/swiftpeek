//! What waits for the layout: `GeometryReader`, `visualEffect`, preferences and anchors
//! (ADR-0032).
//!
//! Views write preferences ([`Write`]); a reader reduces those of its subtree, in tree order.
//! Frames are needed for both (anchors are rectangles, and a `GeometryReader` writes the size
//! it measures), so readers run once the tree is laid out: the decorations they make are then
//! laid out in their turn, and their actions run like those of `onChange`.

use std::collections::BTreeMap;
use std::rc::Rc;

use swiftpeek_interp::Value;
use swiftpeek_interp::geometry::{
    insets_value, point_of, point_value, rect_of, rect_value, size_value, unit_point_of,
};
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Alignment, Kind, Rect};

use crate::NodeParents;
use crate::build::{Builder, ChangeEvent, Env, type_key};
use crate::interact::Scope;
use crate::style;
use crate::tree::{Draw, NodeId, ViewTree};

/// Most rounds of geometry, effects and preferences (each needs a layout pass).
pub(crate) const MAX_ROUNDS: usize = 8;

/// Content that waits for the frame of its node.
pub(crate) struct Deferred {
    pub(crate) node: NodeId,
    pub(crate) wait: Wait,
    pub(crate) content: Value,
    pub(crate) env: Env,
    pub(crate) path: String,
}

/// What content waits for.
#[derive(Clone, Copy)]
pub(crate) enum Wait {
    /// `GeometryReader { proxy in … }`.
    Reader,
    /// `.visualEffect { content, proxy in … }` around a node.
    Effect(NodeId),
}

/// How a view changes a preference.
#[derive(Clone)]
enum Write {
    /// `.preference(key:value:)`.
    Set(Value),
    /// `.anchorPreference(key:value:transform:)`: source, transform.
    Anchor(Value, Value),
    /// `.transformPreference(_:_:)`.
    Transform(Value),
    /// `.transformAnchorPreference(key:value:transform:)`.
    TransformAnchor(Value, Value),
}

/// `.onPreferenceChange(_:perform:)`.
struct Watcher {
    node: NodeId,
    watched: Watched,
    action: Value,
    path: String,
    scope: Scope,
}

/// The value a [`Watcher`] follows.
enum Watched {
    /// A preference, by key.
    Preference(Value),
    /// `.onGeometryChange(for:of:action:)`: what the closure makes of a `GeometryProxy`.
    Geometry(Value),
    /// `.onScrollGeometryChange(for:of:action:)`: what the closure makes of the geometry of
    /// the scroll view.
    Scroll(Value),
    /// `.onScrollVisibilityChange(threshold:_:)`: whether that part of the view shows.
    Visibility(f32),
}

/// `.overlayPreferenceValue(_:_:)`, `.backgroundPreferenceValue(_:_:)`.
struct Decorator {
    node: NodeId,
    /// The node whose subtree is read.
    base: NodeId,
    key: Value,
    content: Value,
    env: Env,
    path: String,
}

/// The preferences of a tree being built.
#[derive(Default)]
pub(crate) struct Preferences {
    /// What each node writes: the name of the key, the change.
    writes: BTreeMap<NodeId, (String, Write)>,
    watchers: Vec<Watcher>,
    decorators: Vec<Decorator>,
    /// The nodes of `.coordinateSpace(_:)`, with the name of the space.
    spaces: BTreeMap<NodeId, String>,
}

fn rect_at(r: Rect) -> Value {
    let d = f64::from;
    rect_value(d(r.x), d(r.y), d(r.width), d(r.height))
}

/// The `GeometryProxy` of a view laid out at `frame` (screen coordinates): its size, its
/// global frame, the part of the safe-area insets it extends into, and the coordinate spaces
/// around it.
fn geometry_proxy(frame: Rect, safe: Rect, spaces: &[(String, Rect)]) -> Value {
    let d = f64::from;
    let insets = insets_value(
        d((safe.y - frame.y).max(0.0)),
        d((safe.x - frame.x).max(0.0)),
        d((frame.max_y() - safe.max_y()).max(0.0)),
        d((frame.max_x() - safe.max_x()).max(0.0)),
    );
    let size = size_value(d(frame.width), d(frame.height));
    let mut args = vec![
        (Rc::from("size"), size),
        (Rc::from("frame"), rect_at(frame)),
        (Rc::from("safeAreaInsets"), insets),
    ];
    args.extend(
        spaces
            .iter()
            .map(|(name, r)| (Rc::from(format!("space:{name}")), rect_at(*r))),
    );
    Value::native("GeometryProxy", "init", None, args)
}

/// The anchor `source` of a view at `r`: a rectangle or a point of the screen.
fn anchor_value(source: &Value, r: Rect) -> Value {
    let d = f64::from;
    let n = style::native(source);
    let first = n.and_then(|n| n.args.first()).map(|(_, v)| v);
    let (kind, value) = match n.map(|n| &*n.member) {
        Some("rect") => {
            let (x, y, w, h) = first.and_then(rect_of).unwrap_or_default();
            ("rect", rect_value(d(r.x) + x, d(r.y) + y, w, h))
        }
        Some("point") => {
            let (x, y) = first.and_then(point_of).unwrap_or_default();
            ("point", point_value(d(r.x) + x, d(r.y) + y))
        }
        Some("bounds") | None => ("rect", rect_at(r)),
        Some(_) => {
            let (x, y) = unit_point_of(first.unwrap_or(source)).unwrap_or((0.5, 0.5));
            let at = point_value(d(r.x) + x * d(r.width), d(r.y) + y * d(r.height));
            ("point", at)
        }
    };
    Value::native("Anchor", "init", None, vec![(Rc::from(kind), value)])
}

/// The part of the area of `r` inside `view`, 0 to 1.
fn visible_part(r: Rect, view: Rect) -> f32 {
    let w = r.max_x().min(view.max_x()) - r.x.max(view.x);
    let h = r.max_y().min(view.max_y()) - r.y.max(view.y);
    let area = r.width * r.height;
    if area > 0.0 {
        w.max(0.0) * h.max(0.0) / area
    } else {
        0.0
    }
}

/// The parent of each node.
pub(crate) fn parents(tree: &ViewTree) -> NodeParents {
    let mut out = vec![None; tree.nodes.len()];
    for (id, n) in tree.nodes.iter().enumerate() {
        for &c in &n.children {
            if let Some(slot) = out.get_mut(c) {
                *slot = Some(id);
            }
        }
    }
    out
}

impl Builder<'_> {
    /// `visualEffect`, `coordinateSpace` and the preference modifiers; `None` for others.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn preference_modifier(
        &mut self,
        n: &NativeValue,
        member: &str,
        base: &Value,
        env: &Env,
        path: &str,
    ) -> Option<Vec<NodeId>> {
        let arg = |k: &str| n.arg(k).cloned();
        let write = match member {
            "visualEffect" => {
                let kids = self.build(base, env, path);
                let Some(effect) = arg("effect") else {
                    return Some(kids);
                };
                let mut out = Vec::with_capacity(kids.len());
                for (i, k) in kids.into_iter().enumerate() {
                    let w = self.wrap(k, ".visualEffect", Kind::Passthrough, Draw::None);
                    self.deferred.push(Deferred {
                        node: w,
                        wait: Wait::Effect(k),
                        content: effect.clone(),
                        env: env.clone(),
                        path: format!("{path}|visualEffect{i}"),
                    });
                    out.push(w);
                }
                return Some(out);
            }
            "coordinateSpace" => {
                let space = n.args.first().map(|(_, a)| a.clone())?;
                let name = match style::native(&space) {
                    Some(s) if &*s.member == "named" => s.args.first().map(|(_, a)| a.clone()),
                    _ => Some(space),
                }?;
                let name = self.interp.describe_value(&name);
                let kids = self.build(base, env, path);
                let mut out = Vec::with_capacity(kids.len());
                for k in kids {
                    let w = self.wrap(k, ".coordinateSpace", Kind::Passthrough, Draw::None);
                    self.preferences.spaces.insert(w, name.clone());
                    out.push(w);
                }
                return Some(out);
            }
            "onPreferenceChange" => {
                let kids = self.build(base, env, path);
                if let (Some(key), Some(action), Some(&node), 0) =
                    (arg("key"), arg("action"), kids.first(), self.hidden_tab)
                {
                    self.preferences.watchers.push(Watcher {
                        node,
                        watched: Watched::Preference(key),
                        action,
                        path: path.to_owned(),
                        scope: self.scope.clone(),
                    });
                }
                return Some(kids);
            }
            "onGeometryChange" | "onScrollGeometryChange" | "onScrollVisibilityChange" => {
                let kids = self.build(base, env, path);
                let watched = match member {
                    "onScrollVisibilityChange" => Some(Watched::Visibility(
                        arg("threshold")
                            .as_ref()
                            .and_then(style::number)
                            .unwrap_or(0.5),
                    )),
                    "onGeometryChange" => arg("transform").map(Watched::Geometry),
                    _ => arg("transform").map(Watched::Scroll),
                };
                if let (Some(watched), Some(action), Some(&node), 0) =
                    (watched, arg("action"), kids.first(), self.hidden_tab)
                {
                    self.preferences.watchers.push(Watcher {
                        node,
                        watched,
                        action,
                        path: path.to_owned(),
                        scope: self.scope.clone(),
                    });
                }
                return Some(kids);
            }
            "overlayPreferenceValue" | "backgroundPreferenceValue" => {
                let kids = self.build(base, env, path);
                let (Some(key), Some(content), &[k]) = (arg("key"), arg("transform"), &kids[..])
                else {
                    return Some(kids);
                };
                let alignment = n
                    .arg("alignment")
                    .and_then(style::alignment)
                    .unwrap_or(Alignment::CENTER);
                let kind = if member == "overlayPreferenceValue" {
                    Kind::Overlay { alignment }
                } else {
                    Kind::Background { alignment }
                };
                let w = self.wrap(k, &format!(".{member}"), kind, Draw::None);
                self.preferences.decorators.push(Decorator {
                    node: w,
                    base: k,
                    key,
                    content,
                    env: env.clone(),
                    path: format!("{path}|{member}"),
                });
                return Some(vec![w]);
            }
            "preference" => Write::Set(arg("value")?),
            "anchorPreference" => Write::Anchor(arg("value")?, arg("transform")?),
            "transformPreference" => Write::Transform(arg("callback")?),
            "transformAnchorPreference" => Write::TransformAnchor(arg("value")?, arg("transform")?),
            _ => return None,
        };
        let key = type_key(self.interp, n.arg("key")?);
        let mut kids = self.build(base, env, path);
        if let Some(first) = kids.first_mut() {
            *first = self.wrap(*first, &format!(".{member}"), Kind::Passthrough, Draw::None);
            self.preferences.writes.insert(*first, (key, write));
        }
        Some(kids)
    }

    /// Builds what waited for the frames of this round; `true` if the tree changed (lay out
    /// again). Preferences are read once no geometry is left to resolve.
    pub(crate) fn resolve_deferred(&mut self, frames: &[Rect], safe: Rect) -> bool {
        let pending = std::mem::take(&mut self.deferred);
        if pending.is_empty() {
            return self.decorate(frames);
        }
        let parents = parents(&self.tree);
        for d in pending {
            let frame = frames.get(d.node).copied().unwrap_or_default();
            let spaces = self.spaces_around(d.node, &parents, frames);
            let proxy = geometry_proxy(frame, safe, &spaces);
            let args = match d.wait {
                Wait::Reader => vec![proxy],
                Wait::Effect(child) => {
                    let id = i64::try_from(child).unwrap_or(0);
                    let placed = vec![(Rc::from("node"), Value::Int(id))];
                    vec![Value::native("_PlacedView", "init", None, placed), proxy]
                }
            };
            let kids = self.build_late(&d.content, args, &d.env, &d.path);
            if let Some(n) = self.tree.nodes.get_mut(d.node) {
                n.children = kids;
            }
        }
        true
    }

    /// The views `content(args…)` makes, in the environment they were written in.
    fn build_late(
        &mut self,
        content: &Value,
        args: Vec<Value>,
        env: &Env,
        path: &str,
    ) -> Vec<NodeId> {
        let outer = self.interp.set_environment(env.values.clone());
        let view = self.interp.call_closure(content, args);
        let kids = self.build(&view, env, path);
        self.interp.set_environment(outer);
        kids
    }

    /// The named coordinate spaces and the scroll views around `node`, innermost first.
    fn spaces_around(
        &self,
        node: NodeId,
        parents: &NodeParents,
        frames: &[Rect],
    ) -> Vec<(String, Rect)> {
        let mut out: Vec<(String, Rect)> = Vec::new();
        let mut cur = parents.get(node).copied().flatten();
        let mut steps = 0;
        while let Some(id) = cur {
            steps += 1;
            if steps > parents.len() {
                break;
            }
            let frame = frames.get(id).copied().unwrap_or_default();
            if let Some(name) = self.preferences.spaces.get(&id) {
                out.push((name.clone(), frame));
            }
            if matches!(
                self.tree.get(id).map(|n| n.layout),
                Some(Kind::Scroll { .. })
            ) {
                out.push(("scrollView".to_owned(), frame));
            }
            cur = parents.get(id).copied().flatten();
        }
        out
    }

    /// The decorations that read a preference.
    fn decorate(&mut self, frames: &[Rect]) -> bool {
        let pending = std::mem::take(&mut self.preferences.decorators);
        let mut changed = false;
        for d in pending {
            let (value, _) = self.read_preference(d.base, &d.key, frames);
            let kids = self.build_late(&d.content, vec![value], &d.env, &d.path);
            changed |= !kids.is_empty();
            for k in kids {
                self.add_child(d.node, k);
            }
        }
        changed
    }

    /// The actions of `onPreferenceChange`, as changes of the values read.
    /// The actions of `onGeometryChange` and of its scroll view variants run with them.
    pub(crate) fn watch_preferences(&mut self, frames: &[Rect], safe: Rect) {
        let watchers = std::mem::take(&mut self.preferences.watchers);
        if watchers.is_empty() {
            return;
        }
        let parents = parents(&self.tree);
        for (i, w) in watchers.into_iter().enumerate() {
            let frame = frames.get(w.node).copied().unwrap_or_default();
            let (value, initial, new_only) = match &w.watched {
                Watched::Preference(key) => {
                    let (value, written) = self.read_preference(w.node, key, frames);
                    (value, written, true)
                }
                Watched::Geometry(transform) => {
                    let spaces = self.spaces_around(w.node, &parents, frames);
                    let proxy = geometry_proxy(frame, safe, &spaces);
                    (
                        self.interp.call_closure(transform, vec![proxy]),
                        true,
                        false,
                    )
                }
                Watched::Scroll(transform) => {
                    let Some(geometry) = self.scroll_geometry(w.node, frames, safe) else {
                        continue;
                    };
                    let value = self.interp.call_closure(transform, vec![geometry]);
                    (value, true, false)
                }
                Watched::Visibility(threshold) => {
                    let view = self
                        .spaces_around(w.node, &parents, frames)
                        .into_iter()
                        .find(|(name, _)| name == "scrollView")
                        .map_or(safe, |(_, r)| r);
                    let shown = visible_part(frame, view) >= threshold.clamp(0.0, 1.0)
                        && visible_part(frame, view) > 0.0;
                    (Value::Bool(shown), shown, true)
                }
            };
            self.changes.push(ChangeEvent {
                key: format!("{}|onPreferenceChange{i}", w.path),
                value,
                action: w.action,
                initial,
                new_only,
                scope: w.scope,
            });
        }
    }

    /// The `ScrollGeometry` of the first scroll view in the subtree of `node`.
    fn scroll_geometry(&self, node: NodeId, frames: &[Rect], safe: Rect) -> Option<Value> {
        let mut stack = vec![node];
        let mut steps = 0;
        while let Some(id) = stack.pop() {
            steps += 1;
            if steps > self.tree.nodes.len() {
                return None;
            }
            let n = self.tree.get(id)?;
            if !matches!(n.layout, Kind::Scroll { .. }) {
                stack.extend(n.children.iter().rev());
                continue;
            }
            let d = f64::from;
            let view = frames.get(id).copied()?;
            let content = frames.get(*n.children.first()?).copied()?;
            let top = d((safe.y - view.y).max(0.0));
            let bottom = d((view.max_y() - safe.max_y()).max(0.0));
            let (x, y) = (d(view.x - content.x), d(view.y - content.y));
            let (w, h) = (d(view.width), d(view.height));
            let args = vec![
                (Rc::from("contentOffset"), point_value(x, y)),
                (
                    Rc::from("contentSize"),
                    size_value(d(content.width), d(content.height)),
                ),
                (
                    Rc::from("contentInsets"),
                    insets_value(top, 0.0, bottom, 0.0),
                ),
                (Rc::from("containerSize"), size_value(w, h)),
                (Rc::from("visibleRect"), rect_value(x, y, w, h)),
                (Rc::from("bounds"), rect_value(x, y, w, h)),
            ];
            return Some(Value::native("ScrollGeometry", "init", None, args));
        }
        None
    }

    /// The value of preference `key` for the subtree of `node`, and whether a view wrote it.
    fn read_preference(&mut self, node: NodeId, key: &Value, frames: &[Rect]) -> (Value, bool) {
        let name = type_key(self.interp, key);
        let mut values = Vec::new();
        self.collect_preference(node, (key, &name), frames, 0, &mut values);
        let written = !values.is_empty();
        (self.interp.reduce_preference(key, values), written)
    }

    fn collect_preference(
        &mut self,
        node: NodeId,
        key: (&Value, &str),
        frames: &[Rect],
        depth: usize,
        out: &mut Vec<Value>,
    ) {
        if depth > 400 || self.preferences.writes.is_empty() {
            return;
        }
        let write = self
            .preferences
            .writes
            .get(&node)
            .filter(|(k, _)| k == key.1)
            .map(|(_, w)| w.clone());
        let frame = frames.get(node).copied().unwrap_or_default();
        match &write {
            Some(Write::Set(v)) => return out.push(v.clone()),
            Some(Write::Anchor(source, transform)) => {
                let anchor = anchor_value(source, frame);
                let v = self.interp.call_closure(transform, vec![anchor]);
                return out.push(v);
            }
            _ => {}
        }
        let children = self
            .tree
            .get(node)
            .map(|n| n.children.clone())
            .unwrap_or_default();
        let mut inner = Vec::new();
        for c in children {
            self.collect_preference(c, key, frames, depth + 1, &mut inner);
        }
        let (anchor, transform) = match &write {
            Some(Write::Transform(f)) => (None, f),
            Some(Write::TransformAnchor(source, f)) => (Some(anchor_value(source, frame)), f),
            _ => return out.append(&mut inner),
        };
        let value = self.interp.reduce_preference(key.0, inner);
        let mut args = vec![value.clone()];
        args.extend(anchor);
        out.push(
            self.interp
                .call_closure_inout(transform, args, 0)
                .unwrap_or(value),
        );
    }
}
