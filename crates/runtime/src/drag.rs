//! Drag and drop (ADR-0033): `draggable`, `dropDestination`, `onDrag` and `onDrop`.
//!
//! A finger held [`LIFT_S`] seconds on a draggable view before it moves lifts it
//! ([`crate::Session::touch_begin_held`]); moved sooner, it scrolls or drives the drag gestures
//! as usual. The drop target under the finger is the innermost one that takes the type of what
//! is dragged: it hears `isTargeted` as the finger enters and leaves, and its action when the
//! finger goes up. What is dragged is handed over as it is (no encoding), and its preview
//! follows the finger above everything the app draws.

use std::collections::BTreeMap;

use swiftpeek_interp::Value;
use swiftpeek_interp::geometry::point_value;
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Kind, Point, Rect};
use swiftpeek_render::{Affine, Item};

use crate::Session;
use crate::build::{Builder, Env, type_key};
use crate::interact::{self, Scope};
use crate::style::native;
use crate::tree::{Draw, NodeId, ViewNode};

/// How long a finger rests on a view before it lifts it (UIKit's drag interaction).
pub(crate) const LIFT_S: f64 = 0.5;

/// A draggable view.
#[derive(Debug, Clone)]
struct Source {
    payload: Payload,
    /// What follows the finger: `preview:`, or the view itself.
    preview: Option<Value>,
    base: Value,
    env: Env,
    path: String,
    scope: Scope,
}

#[derive(Debug, Clone)]
enum Payload {
    /// `draggable(value)`.
    Value(Value),
    /// `onDrag { provider }`.
    Provider(Value),
}

/// A view that takes drops.
#[derive(Debug, Clone)]
struct Target {
    takes: Takes,
    scope: Scope,
}

#[derive(Debug, Clone)]
enum Takes {
    /// `dropDestination(for:action:isTargeted:)`: the type, the action, the closure.
    Type {
        ty: String,
        action: Option<Value>,
        targeted: Option<Value>,
        /// A row of a `ForEach`: the action gets the offset the drop lands at.
        row: Option<i64>,
    },
    /// `onDrop(of:isTargeted:perform:)`.
    Providers {
        action: Option<Value>,
        targeted: Option<Value>,
    },
    /// `onDrop(of:delegate:)`.
    Delegate(Value),
}

/// The drag sources and drop targets of a build, by node identity.
#[derive(Debug, Clone, Default)]
pub(crate) struct Drags {
    sources: BTreeMap<String, Source>,
    targets: BTreeMap<String, Target>,
}

/// A view being dragged.
#[derive(Debug, Clone)]
pub(crate) struct Dragging {
    source: String,
    /// What is dropped, and its type.
    payload: Value,
    ty: String,
    /// The provider `onDrag` made.
    provider: Option<Value>,
    /// The view when it was lifted, and where the finger held it.
    frame: Rect,
    grab: Point,
    at: Point,
    /// The drop target under the finger.
    over: Option<String>,
    /// The preview, drawn from the origin.
    preview: Option<Vec<Item>>,
}

impl Dragging {
    /// The commands drawing the preview at the finger.
    pub(crate) fn items(&self) -> Vec<Item> {
        let Some(drawn) = &self.preview else {
            return Vec::new();
        };
        let mut out = vec![Item::PushTransform(Affine::translate(
            self.at.x - self.grab.x,
            self.at.y - self.grab.y,
        ))];
        out.extend(drawn.iter().cloned());
        out.push(Item::Pop);
        out
    }
}

impl Builder<'_> {
    /// `draggable`, `dropDestination`, `onDrag`, `onDrop`; `None` for others.
    pub(crate) fn drag_modifier(
        &mut self,
        n: &NativeValue,
        member: &str,
        base: &Value,
        env: &Env,
        path: &str,
    ) -> Option<Vec<NodeId>> {
        let arg = |k: &str| n.arg(k).cloned();
        let closure = |k: &str| arg(k).filter(|v| matches!(v, Value::Func(_)));
        let payload = match member {
            "draggable" => Some(Payload::Value(arg("payload")?)),
            "onDrag" => Some(Payload::Provider(closure("data")?)),
            "dropDestination" | "onDrop" => None,
            _ => return None,
        };
        let kids = self.build(base, env, path);
        let name = format!(".{member}");
        let rows = member == "dropDestination"
            && native(base).is_some_and(|b| &*b.ty == "ForEach" && b.recv.is_none());
        let mut out = Vec::with_capacity(kids.len());
        for (i, k) in kids.into_iter().enumerate() {
            let w = self.wrap(k, &name, Kind::Passthrough, Draw::None);
            out.push(w);
            if self.hidden_tab > 0 {
                continue;
            }
            self.prop(w, "gestures", member.to_owned());
            let id = self.node_id(w);
            let scope = self.scope.clone();
            if let Some(payload) = &payload {
                let source = Source {
                    payload: payload.clone(),
                    preview: arg("preview"),
                    base: base.clone(),
                    env: env.clone(),
                    path: path.to_owned(),
                    scope,
                };
                self.drags.sources.insert(id, source);
                continue;
            }
            let takes = if member == "dropDestination" {
                Takes::Type {
                    ty: match n.arg("payloadType") {
                        Some(t) => type_key(self.interp, t),
                        None => String::new(),
                    },
                    action: closure("action"),
                    targeted: closure("isTargeted"),
                    row: rows.then(|| i64::try_from(i).unwrap_or(0)),
                }
            } else if let Some(delegate) = arg("delegate") {
                Takes::Delegate(delegate)
            } else {
                Takes::Providers {
                    action: closure("action"),
                    targeted: arg("isTargeted").filter(|b| matches!(b, Value::Binding(_))),
                }
            };
            self.drags.targets.insert(id, Target { takes, scope });
        }
        Some(out)
    }

    /// Draws the preview of `d` from the origin: the `preview:` view at its own size, centred
    /// on the finger, or the view itself at the size it has on screen.
    pub(crate) fn drag_preview(&mut self, d: &mut Dragging, text: &mut swiftpeek_text::TextSystem) {
        if d.preview.is_some() {
            return;
        }
        let Some(s) = self.drags.sources.get(&d.source).cloned() else {
            return;
        };
        let outer = self.interp.set_environment(s.env.values.clone());
        let path = format!("{}|drag", s.path);
        let size = s.preview.is_none().then(|| d.frame.size());
        let view = s.preview.as_ref().unwrap_or(&s.base);
        let (items, size) = self.drawn_apart(view, &s.env, &path, size, text);
        self.interp.set_environment(outer);
        if s.preview.is_some() {
            d.grab = Point::new(size.width / 2.0, size.height / 2.0);
        }
        d.preview = Some(items);
    }
}

impl Session {
    /// Lifts the draggable view under `p`; `false` if there is none.
    pub(crate) fn lift(&mut self, p: Point) -> bool {
        self.dragging = None;
        let Some((tree, frames)) = self.last.as_ref() else {
            return false;
        };
        let sources = &self.drags.sources;
        let found = interact::hit_by(tree, frames, p, &|n: &ViewNode| sources.contains_key(&n.id));
        let Some((id, frame)) = found.and_then(|i| {
            let id = tree.get(i)?.id.clone();
            Some((id, frames.get(i).copied()?))
        }) else {
            return false;
        };
        let Some(source) = sources.get(&id).cloned() else {
            return false;
        };
        let (payload, provider) = match &source.payload {
            Payload::Value(v) => (v.clone(), None),
            Payload::Provider(f) => {
                let v = self.interp.call_closure(f, Vec::new());
                self.handle_requests(&source.scope);
                (self.interp.read_member(&v, "_item"), Some(v))
            }
        };
        let ty = type_key(&mut self.interp, &payload);
        self.dragging = Some(Dragging {
            source: id,
            payload,
            ty,
            provider,
            frame,
            grab: Point::new(p.x - frame.x, p.y - frame.y),
            at: p,
            over: None,
            preview: None,
        });
        true
    }

    /// Moves the lifted view to `p`: the drop targets it leaves and enters hear it.
    pub(crate) fn drag_to(&mut self, p: Point) {
        let Some(mut d) = self.dragging.take() else {
            return;
        };
        d.at = p;
        let over = self.drop_target(&d, p);
        if over != d.over {
            if let Some(old) = d.over.take() {
                self.targeted(&d, &old, false);
            }
            if let Some(new) = &over {
                self.targeted(&d, new, true);
            }
            d.over = over;
        } else if let Some((Takes::Delegate(delegate), scope)) = d.over.as_ref().and_then(|id| {
            let t = self.drags.targets.get(id)?;
            Some((t.takes.clone(), t.scope.clone()))
        }) {
            let info = self.drop_info(&d, d.over.as_deref());
            self.interp
                .call_method(&delegate, "dropUpdated", vec![("info", info)]);
            self.handle_requests(&scope);
        }
        self.dragging = Some(d);
    }

    /// Drops the lifted view where it is; `true` if a target took it.
    pub(crate) fn drop_here(&mut self) -> bool {
        let Some(mut d) = self.dragging.take() else {
            return false;
        };
        let Some(id) = d.over.take() else {
            return false;
        };
        let Some(target) = self.drags.targets.get(&id).cloned() else {
            return false;
        };
        let local = self.local(&id, d.at);
        match &target.takes {
            Takes::Type { action, row, .. } => {
                let items = Value::array(vec![d.payload.clone()]);
                let at = match row {
                    Some(i) => {
                        let below = self
                            .ui
                            .anchors
                            .get(&id)
                            .is_some_and(|f| d.at.y > f.y + f.height / 2.0);
                        Value::Int(i + i64::from(below))
                    }
                    None => local,
                };
                if let Some(f) = action {
                    self.call_in(&target.scope, f, vec![items, at]);
                }
            }
            Takes::Providers { action, .. } => {
                let providers = Value::array(vec![self.provider(&d)]);
                if let Some(f) = action {
                    let args = match self.interp.closure_arity(f) {
                        Some(1) => vec![providers],
                        _ => vec![providers, local],
                    };
                    self.call_in(&target.scope, f, args);
                }
            }
            Takes::Delegate(delegate) => {
                let info = self.drop_info(&d, Some(&id));
                self.interp
                    .call_method(delegate, "performDrop", vec![("info", info)]);
                self.handle_requests(&target.scope);
            }
        }
        if !matches!(target.takes, Takes::Delegate(_)) {
            self.targeted(&d, &id, false);
        }
        true
    }

    /// `p` in the coordinates of node `id`.
    fn local(&self, id: &str, p: Point) -> Value {
        let f = self.ui.anchors.get(id).copied().unwrap_or_default();
        point_value(f64::from(p.x - f.x), f64::from(p.y - f.y))
    }

    /// The innermost target under `p` that takes what is dragged.
    fn drop_target(&mut self, d: &Dragging, p: Point) -> Option<String> {
        let mut refused: Vec<String> = Vec::new();
        for _ in 0..32 {
            let (tree, frames) = self.last.as_ref()?;
            let targets = &self.drags.targets;
            let wants = |n: &ViewNode| {
                !refused.contains(&n.id)
                    && targets.get(&n.id).is_some_and(|t| match &t.takes {
                        Takes::Type { ty, .. } => *ty == d.ty || ty == "Any",
                        Takes::Providers { .. } | Takes::Delegate(_) => true,
                    })
            };
            // Clears the finger's own way: the node itself, or the nearest one around it.
            let start = interact::hit_by(tree, frames, p, &wants)?;
            let id = tree.get(start)?.id.clone();
            let Some(Takes::Delegate(delegate)) = targets.get(&id).map(|t| t.takes.clone()) else {
                return Some(id);
            };
            let info = self.drop_info(d, Some(&id));
            let ok = self
                .interp
                .call_method(&delegate, "validateDrop", vec![("info", info)]);
            if !matches!(ok, Value::Bool(false)) {
                return Some(id);
            }
            refused.push(id);
        }
        None
    }

    /// Tells target `id` that what is dragged entered or left it.
    fn targeted(&mut self, d: &Dragging, id: &str, on: bool) {
        let Some(t) = self.drags.targets.get(id).cloned() else {
            return;
        };
        match &t.takes {
            Takes::Type {
                targeted: Some(f), ..
            } => self.call_in(&t.scope, f, vec![Value::Bool(on)]),
            Takes::Providers {
                targeted: Some(b), ..
            } => {
                self.interp.write_binding(b, Value::Bool(on));
            }
            Takes::Delegate(delegate) => {
                let info = self.drop_info(d, Some(id));
                let method = if on { "dropEntered" } else { "dropExited" };
                self.interp
                    .call_method(delegate, method, vec![("info", info)]);
                self.handle_requests(&t.scope);
            }
            _ => {}
        }
    }

    /// What is dragged as an `NSItemProvider`.
    fn provider(&mut self, d: &Dragging) -> Value {
        if let Some(p) = &d.provider {
            return p.clone();
        }
        let args = vec![("object", d.payload.clone())];
        self.interp.prelude_struct("NSItemProvider", args)
    }

    fn drop_info(&mut self, d: &Dragging, id: Option<&str>) -> Value {
        let location = self.local(id.unwrap_or_default(), d.at);
        let providers = Value::array(vec![self.provider(d)]);
        let args = vec![("location", location), ("_providers", providers)];
        self.interp.prelude_struct("DropInfo", args)
    }
}
