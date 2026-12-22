//! Gestures (ROADMAP Stage 12b, ADR-0018): `DragGesture`, `LongPressGesture`, `TapGesture`
//! (with a count or a location), `onLongPressGesture`, `@GestureState`, and `refreshable`.
//!
//! The builder turns `.gesture(_:)`, `.simultaneousGesture(_:)`, `.highPriorityGesture(_:)`,
//! `.onLongPressGesture` and the counted / located `.onTapGesture` into a wrapper node and a
//! [`GestureReg`] under its identity. The session runs the recognizers on its touches:
//! - a touch ([`crate::Session::touch_begin`] / `touch_move` / `touch_end`, or a whole
//!   [`crate::Session::swipe`]) drives the drag gestures it lands on (or scrolls);
//! - [`crate::Session::long_press`] presses for a virtual duration (no timer: the clock
//!   jumps), [`crate::Session::tap_count`] taps `n` times.
//!
//! Everything is deterministic: positions come from the last render's frames, time from the
//! virtual clock, velocities from the steps of the touch. `@GestureState` values go back to
//! what they were before the gesture when it ends. Magnification and rotation gestures are
//! recognized (no diagnostic) but never fire: a mouse has no second finger.

use std::collections::BTreeMap;
use std::rc::Rc;

use swiftpeek_interp::Value;
use swiftpeek_interp::geometry::{num, point_value, size_value};
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Kind, Point, Rect};

use crate::Session;
use crate::build::{Builder, Env};
use crate::interact::{self, Action, Scope};
use crate::tree::{Draw, NodeId, ViewNode};

/// A pull of at least this many points on a scroll view at its top refreshes it.
pub(crate) const REFRESH_PULL: f32 = 60.0;

/// Time UIKit's normal deceleration rate projects a release velocity over (0.998 per ms:
/// `0.998 / (1 − 0.998) / 1000` s), for `predictedEndTranslation`.
const PROJECTION_S: f32 = 0.499;

/// What a recognizer recognizes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RecKind {
    /// `TapGesture(count:)`, `onTapGesture(count:)`; `located`: the action takes the location
    /// (`onTapGesture { location in … }`); `spatial`: a `SpatialTapGesture` value.
    Tap {
        count: u32,
        located: bool,
        spatial: bool,
    },
    /// `LongPressGesture(minimumDuration:)`, `onLongPressGesture`.
    LongPress { min_duration: f64 },
    /// `DragGesture(minimumDistance:coordinateSpace:)`; `global`: locations in screen
    /// coordinates.
    Drag { min_distance: f32, global: bool },
    /// Magnification and rotation: recognized, never fired.
    Pinch,
}

/// The closures attached to a recognizer.
#[derive(Debug, Clone, Default)]
pub(crate) struct Handlers {
    /// `onChanged`.
    pub(crate) changed: Vec<Value>,
    /// `onEnded`, the action of `onTapGesture` / `onLongPressGesture`.
    pub(crate) ended: Vec<Value>,
    /// `updating($state) { value, state, transaction in … }`: the binding and the body.
    pub(crate) updating: Vec<(Value, Value)>,
    /// `onLongPressGesture(onPressingChanged:)` / `pressing:`.
    pub(crate) pressing: Vec<Value>,
}

/// One gesture of a view.
#[derive(Debug, Clone)]
pub(crate) struct Recognizer {
    pub(crate) kind: RecKind,
    pub(crate) on: Handlers,
}

/// How a gesture competes with the gestures of the views inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Priority {
    /// `gesture(_:)`: the innermost view's gesture (or scroll view) wins.
    Normal,
    /// `simultaneousGesture(_:)`: runs together with the winner.
    Simultaneous,
    /// `highPriorityGesture(_:)`: wins over the views inside.
    High,
}

/// The gestures registered on a node.
#[derive(Debug, Clone)]
pub(crate) struct GestureReg {
    pub(crate) recognizers: Vec<Recognizer>,
    pub(crate) priority: Priority,
    /// Where `dismiss()` applies for its closures.
    pub(crate) scope: Scope,
}

impl GestureReg {
    fn has(&self, f: impl Fn(&RecKind) -> bool) -> bool {
        self.recognizers.iter().any(|r| f(&r.kind))
    }

    pub(crate) fn has_drag(&self) -> bool {
        self.has(|k| matches!(k, RecKind::Drag { .. }))
    }

    pub(crate) fn has_long_press(&self) -> bool {
        self.has(|k| matches!(k, RecKind::LongPress { .. }))
    }

    pub(crate) fn has_tap(&self, n: u32) -> bool {
        self.has(|k| matches!(k, RecKind::Tap { count, .. } if *count == n))
    }

    /// `drag, longPress, tap×2` (shown in the UI tree).
    pub(crate) fn describe(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        for r in &self.recognizers {
            let s = match &r.kind {
                RecKind::Tap { count: 1, .. } => "tap".to_owned(),
                RecKind::Tap { count, .. } => format!("tap×{count}"),
                RecKind::LongPress { .. } => "longPress".to_owned(),
                RecKind::Drag { .. } => "drag".to_owned(),
                RecKind::Pinch => "pinch".to_owned(),
            };
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out.join(", ")
    }
}

/// The recognizers of a gesture value (`DragGesture().onChanged { … }.onEnded { … }`,
/// `a.simultaneously(with: b)`), or why it is not understood.
pub(crate) fn parse(v: &Value) -> Result<Vec<Recognizer>, String> {
    parse_at(v, 0)
}

fn parse_at(v: &Value, depth: usize) -> Result<Vec<Recognizer>, String> {
    if depth > 64 {
        return Err("the gesture is nested too deeply".to_owned());
    }
    let Value::Native(n) = v else {
        return Err("the gesture is not a SwiftUI gesture value".to_owned());
    };
    let inner = || n.recv.as_ref().map(|r| parse_at(r, depth + 1));
    match &*n.member {
        "init" => base(n).map(|r| vec![r]),
        "onChanged" | "onEnded" | "updating" => {
            let mut recs = inner().unwrap_or_else(|| Err("missing gesture".to_owned()))?;
            let closure = n
                .args
                .iter()
                .rev()
                .find(|(_, a)| matches!(a, Value::Func(_)));
            // Handlers of a composed gesture receive a composed value: not modelled.
            if recs.len() != 1 {
                return Err(format!(
                    "`{}` on a composed gesture is not supported",
                    n.member
                ));
            }
            if let (Some(r), Some((_, f))) = (recs.first_mut(), closure) {
                match &*n.member {
                    "onChanged" => r.on.changed.push(f.clone()),
                    "onEnded" => r.on.ended.push(f.clone()),
                    _ => {
                        if let Some(b) = n.arg("state").filter(|b| matches!(b, Value::Binding(_))) {
                            r.on.updating.push((b.clone(), f.clone()));
                        }
                    }
                }
            }
            Ok(recs)
        }
        "simultaneously" | "sequenced" | "exclusively" => {
            let mut recs = inner().unwrap_or_else(|| Err("missing gesture".to_owned()))?;
            if let Some(other) = n.arg("other") {
                recs.extend(parse_at(other, depth + 1)?);
            }
            Ok(recs)
        }
        // `map` changes the value the next handlers see: the recognizer itself is kept.
        "map" => inner().unwrap_or_else(|| Err("missing gesture".to_owned())),
        other => Err(format!("`{other}` is not a gesture")),
    }
}

/// The recognizer of a gesture initializer.
fn base(n: &NativeValue) -> Result<Recognizer, String> {
    let count = || {
        n.arg("count")
            .and_then(num)
            .map_or(1, |c| c.clamp(1.0, 10.0) as u32)
    };
    let kind = match &*n.ty {
        "TapGesture" => RecKind::Tap {
            count: count(),
            located: false,
            spatial: false,
        },
        "SpatialTapGesture" => RecKind::Tap {
            count: count(),
            located: true,
            spatial: true,
        },
        "LongPressGesture" => RecKind::LongPress {
            min_duration: n
                .arg("minimumDuration")
                .and_then(num)
                .filter(|d| d.is_finite())
                .map_or(0.5, |d| d.clamp(0.0, 60.0)),
        },
        "DragGesture" => RecKind::Drag {
            min_distance: n
                .arg("minimumDistance")
                .and_then(num)
                .filter(|d| d.is_finite())
                .map_or(10.0, |d| d.clamp(0.0, 10_000.0) as f32),
            global: n
                .arg("coordinateSpace")
                .is_some_and(|c| !matches!(c, Value::Native(c) if &*c.member == "local")),
        },
        "MagnificationGesture" | "MagnifyGesture" | "RotationGesture" | "RotateGesture" => {
            RecKind::Pinch
        }
        other => return Err(format!("`{other}` is not a supported gesture")),
    };
    Ok(Recognizer {
        kind,
        on: Handlers::default(),
    })
}

impl Builder<'_> {
    /// Gesture modifiers and `refreshable`; `None` for other modifiers (and for the plain
    /// `onTapGesture { }`, which stays a tap action).
    pub(crate) fn gesture_modifier(
        &mut self,
        n: &NativeValue,
        member: &str,
        base: &Value,
        env: &Env,
        path: &str,
    ) -> Option<Vec<NodeId>> {
        let closure = |key: &str| n.arg(key).filter(|a| matches!(a, Value::Func(_))).cloned();
        let (recognizers, priority) = match member {
            "gesture" | "simultaneousGesture" | "highPriorityGesture" => {
                let priority = match member {
                    "simultaneousGesture" => Priority::Simultaneous,
                    "highPriorityGesture" => Priority::High,
                    _ => Priority::Normal,
                };
                // `including: .none` / `.subviews`: this view's gesture is off.
                let off = n.arg("mask").is_some_and(
                    |m| matches!(m, Value::Native(m) if matches!(&*m.member, "none" | "subviews")),
                );
                match n.arg("gesture").map(parse) {
                    Some(Ok(recs)) if !off => (recs, priority),
                    Some(Err(why)) => {
                        self.diag(
                            "view.unsupported-gesture",
                            swiftpeek_index::Severity::Info,
                            swiftpeek_index::Category::Runtime,
                            format!("This gesture does not react in SwiftPeek: {why}."),
                        );
                        return Some(self.build(base, env, path));
                    }
                    _ => return Some(self.build(base, env, path)),
                }
            }
            "onLongPressGesture" => {
                let min_duration = n
                    .arg("minimumDuration")
                    .and_then(num)
                    .filter(|d| d.is_finite())
                    .map_or(0.5, |d| d.clamp(0.0, 60.0));
                let mut on = Handlers::default();
                on.ended.extend(closure("action"));
                on.pressing.extend(closure("onPressingChanged"));
                on.pressing.extend(closure("pressing"));
                (
                    vec![Recognizer {
                        kind: RecKind::LongPress { min_duration },
                        on,
                    }],
                    Priority::Normal,
                )
            }
            "onTapGesture" => {
                let count = n
                    .arg("count")
                    .and_then(num)
                    .map_or(1, |c| c.clamp(1.0, 10.0) as u32);
                let action = closure("action");
                let located = action
                    .as_ref()
                    .is_some_and(|a| self.interp.closure_arity(a).unwrap_or(0) >= 1);
                if count == 1 && !located {
                    return None;
                }
                let mut on = Handlers::default();
                on.ended.extend(action);
                (
                    vec![Recognizer {
                        kind: RecKind::Tap {
                            count,
                            located,
                            spatial: false,
                        },
                        on,
                    }],
                    Priority::Normal,
                )
            }
            "refreshable" => {
                let kids = self.build(base, env, path);
                let Some(action) = closure("action") else {
                    return Some(kids);
                };
                let mut out = Vec::with_capacity(kids.len());
                for k in kids {
                    let w = self.wrap(k, ".refreshable", Kind::Passthrough, Draw::None);
                    if self.hidden_tab == 0 {
                        let id = self.node_id(w);
                        self.refreshables
                            .insert(id, (action.clone(), self.scope.clone()));
                    }
                    out.push(w);
                }
                return Some(out);
            }
            _ => return None,
        };
        let kids = self.build(base, env, path);
        let name = format!(".{member}");
        let mut out = Vec::with_capacity(kids.len());
        for k in kids {
            let w = self.wrap(k, &name, Kind::Passthrough, Draw::None);
            let reg = GestureReg {
                recognizers: recognizers.clone(),
                priority,
                scope: self.scope.clone(),
            };
            self.register_gesture(w, reg);
            out.push(w);
        }
        Some(out)
    }

    fn register_gesture(&mut self, node: NodeId, reg: GestureReg) {
        if self.hidden_tab > 0 {
            return;
        }
        let id = self.node_id(node);
        let pressable = reg.has(|k| matches!(k, RecKind::Tap { .. } | RecKind::LongPress { .. }));
        let described = reg.describe();
        if let Some(n) = self.tree.nodes.get_mut(node) {
            n.props.push(("gestures".to_owned(), described));
        }
        if pressable {
            self.make_tappable(node, Action::Gesture);
        }
        self.gestures.insert(id, reg);
    }
}

/// A finger on the screen.
#[derive(Debug, Clone)]
pub(crate) struct Touch {
    start: Point,
    last: Point,
    /// Previous position and its clock (seconds), for the velocity.
    prev: (Point, f64),
    velocity: (f32, f32),
    /// The drag gestures it drives, with the frame of their view at the start, and whether
    /// each has started (moved past its minimum distance).
    targets: Vec<(String, Rect, bool)>,
    /// The scroll view it scrolls (when no drag gesture wins).
    scroll: Option<String>,
    /// The scroll view was at its top when the touch began (a pull refreshes it).
    at_top: bool,
    /// `@GestureState` bindings and their values before the gesture.
    saved: Vec<(Value, Value)>,
}

/// `DragGesture.Value`.
fn drag_value(t: &Touch, p: Point, frame: Rect, global: bool) -> Value {
    let (ox, oy) = if global {
        (0.0, 0.0)
    } else {
        (frame.x, frame.y)
    };
    let d = f64::from;
    let (tx, ty) = (p.x - t.start.x, p.y - t.start.y);
    let (vx, vy) = t.velocity;
    let (px, py) = (tx + vx * PROJECTION_S, ty + vy * PROJECTION_S);
    Value::native(
        "DragGesture.Value",
        "init",
        None,
        vec![
            (Rc::from("location"), point_value(d(p.x - ox), d(p.y - oy))),
            (
                Rc::from("startLocation"),
                point_value(d(t.start.x - ox), d(t.start.y - oy)),
            ),
            (Rc::from("translation"), size_value(d(tx), d(ty))),
            (Rc::from("velocity"), size_value(d(vx), d(vy))),
            (
                Rc::from("predictedEndLocation"),
                point_value(d(t.start.x + px - ox), d(t.start.y + py - oy)),
            ),
            (
                Rc::from("predictedEndTranslation"),
                size_value(d(px), d(py)),
            ),
        ],
    )
}

/// The value a tap recognizer hands its action.
fn tap_value(kind: &RecKind, local: Point) -> Option<Value> {
    let d = f64::from;
    match kind {
        RecKind::Tap { spatial: true, .. } => Some(Value::native(
            "SpatialTapGesture.Value",
            "init",
            None,
            vec![(Rc::from("location"), point_value(d(local.x), d(local.y)))],
        )),
        RecKind::Tap { located: true, .. } => Some(point_value(d(local.x), d(local.y))),
        _ => None,
    }
}

impl Session {
    /// `true` while a finger is down ([`Self::touch_begin`] without its
    /// [`Self::touch_end`]).
    #[must_use]
    pub fn is_touching(&self) -> bool {
        self.touch.is_some()
    }

    /// Puts a finger down at `p` (points) on the last render: it will drive the drag gesture
    /// of the innermost view under it that has one (a `highPriorityGesture` of an enclosing
    /// view first, `simultaneousGesture`s of enclosing views too), or scroll the scroll view
    /// under it. `false` if nothing there reacts to a drag.
    pub fn touch_begin(&mut self, p: Point) -> bool {
        self.touch_begin_held(p, 0.0)
    }

    /// [`Self::touch_begin`] where the finger rested `held` seconds before it moves: half a
    /// second lifts the `draggable` view under it, which then follows the finger to a drop
    /// target.
    pub fn touch_begin_held(&mut self, p: Point, held: f64) -> bool {
        self.touch = None;
        if held >= crate::drag::LIFT_S && self.lift(p) {
            self.touch = Some(Touch {
                start: p,
                last: p,
                prev: (p, self.interp.clock()),
                velocity: (0.0, 0.0),
                targets: Vec::new(),
                scroll: None,
                at_top: false,
                saved: Vec::new(),
            });
            self.drag_to(p);
            return true;
        }
        self.dragging = None;
        let Some((tree, frames)) = self.last.as_ref() else {
            return false;
        };
        let gestures = &self.gestures;
        let wants = |n: &ViewNode| {
            gestures.get(&n.id).is_some_and(GestureReg::has_drag)
                || matches!(n.layout, Kind::Scroll { .. })
        };
        let parents = interact::parents(tree);
        let mut chain: Vec<NodeId> = Vec::new();
        let mut cur = interact::hit_by(tree, frames, p, &wants);
        while let Some(i) = cur {
            if tree.get(i).is_some_and(&wants) {
                chain.push(i);
            }
            cur = parents.get(i).copied().flatten();
            if chain.len() > 256 {
                break;
            }
        }
        let reg_of = |i: NodeId| tree.get(i).and_then(|n| gestures.get(&n.id));
        let primary = chain
            .iter()
            .copied()
            .find(|&i| reg_of(i).is_some_and(|g| g.priority == Priority::High))
            .or_else(|| chain.first().copied());
        let mut targets = Vec::new();
        let mut scroll = None;
        for &i in &chain {
            let Some(n) = tree.get(i) else { continue };
            let frame = frames.get(i).copied().unwrap_or_default();
            let simultaneous = reg_of(i).is_some_and(|g| g.priority == Priority::Simultaneous);
            if Some(i) == primary {
                if reg_of(i).is_some_and(GestureReg::has_drag) {
                    targets.push((n.id.clone(), frame, false));
                } else {
                    scroll = Some(n.id.clone());
                }
            } else if simultaneous {
                targets.push((n.id.clone(), frame, false));
            }
        }
        let at_top = scroll
            .as_ref()
            .is_some_and(|s| self.scroll_offset(s).1 <= 0.0);
        let now = self.interp.clock();
        let found = !targets.is_empty() || scroll.is_some();
        self.touch = Some(Touch {
            start: p,
            last: p,
            prev: (p, now),
            velocity: (0.0, 0.0),
            targets,
            scroll,
            at_top,
            saved: Vec::new(),
        });
        found
    }

    /// Moves the finger to `p`: the drag gestures it drives change (once past their minimum
    /// distance), or the scroll view scrolls. Without a finger down this is a plain
    /// [`Self::drag`] from the last position. `false` if nothing moved or ran.
    pub fn touch_move(&mut self, p: Point) -> bool {
        self.interp.refuel();
        let Some(mut t) = self.touch.take() else {
            return false;
        };
        if !p.x.is_finite() || !p.y.is_finite() {
            self.touch = Some(t);
            return false;
        }
        let now = self.interp.clock();
        #[allow(clippy::cast_possible_truncation)]
        let dt = (now - t.prev.1) as f32;
        if dt > 0.0 {
            t.velocity = ((p.x - t.prev.0.x) / dt, (p.y - t.prev.0.y) / dt);
            t.prev = (p, now);
        }
        if self.dragging.is_some() {
            self.drag_to(p);
            t.last = p;
            self.touch = Some(t);
            return true;
        }
        let mut ran = false;
        // The scroll view the touch landed on scrolls (with any simultaneous gesture); with
        // no target at all, a plain drag (the back swipe from the leading edge).
        if t.scroll.is_some() || t.targets.is_empty() {
            ran |= self.drag(t.last, p);
        }
        let targets = t.targets.clone();
        for (k, (id, frame, started)) in targets.iter().enumerate() {
            let Some(reg) = self.gestures.get(id).cloned() else {
                continue;
            };
            let dist = (p.x - t.start.x).hypot(p.y - t.start.y);
            for r in &reg.recognizers {
                let RecKind::Drag {
                    min_distance,
                    global,
                } = r.kind
                else {
                    continue;
                };
                if !*started && dist < min_distance {
                    continue;
                }
                if !*started {
                    self.save_states(&mut t, &reg);
                }
                if let Some(e) = t.targets.get_mut(k) {
                    e.2 = true;
                }
                let value = drag_value(&t, p, *frame, global);
                self.run_handlers(&reg.scope, &r.on.updating, &r.on.changed, &value);
                ran = true;
            }
        }
        t.last = p;
        self.touch = Some(t);
        ran
    }

    /// Lifts the finger at `p`: drag gestures that started end (`onEnded`), `@GestureState`
    /// values reset, and a scroll view at its top pulled down by at least 60 pt runs its
    /// `refreshable` action. `false` if nothing ran.
    pub fn touch_end(&mut self, p: Point) -> bool {
        let mut ran = false;
        if self.touch.as_ref().is_some_and(|t| t.last != p) {
            ran |= self.touch_move(p);
        }
        let Some(t) = self.touch.take() else {
            return ran;
        };
        if self.dragging.is_some() {
            // Dropped on nothing, the preview flies back: the drag happened all the same.
            self.drop_here();
            return true;
        }
        for (id, frame, started) in &t.targets {
            if !started {
                continue;
            }
            let Some(reg) = self.gestures.get(id).cloned() else {
                continue;
            };
            for r in &reg.recognizers {
                if let RecKind::Drag { global, .. } = r.kind {
                    let value = drag_value(&t, t.last, *frame, global);
                    self.run_handlers(&reg.scope, &[], &r.on.ended, &value);
                    ran = true;
                }
            }
        }
        ran |= self.restore_states(&t.saved);
        // A scroll view with a target behavior stops at a view, as far as the finger's speed
        // takes it.
        let sign = |id: &String| {
            if self.ui.rtl_scrolls.contains(id) {
                1.0
            } else {
                -1.0
            }
        };
        let released = t
            .scroll
            .as_ref()
            .map(|id| (id.as_str(), (sign(id) * t.velocity.0, -t.velocity.1)));
        self.stop_scrolls(released);
        if let Some(scroll) = &t.scroll
            && t.at_top
            && t.last.y - t.start.y >= REFRESH_PULL
        {
            ran |= self.refresh(scroll);
        }
        ran
    }

    /// A whole drag from `from` to `to` in `steps` moves, one frame of virtual time apart
    /// (the MCP `drag` tool): drag gestures see their changes and end, or the scroll view
    /// moves. `false` if nothing reacted.
    pub fn swipe(&mut self, from: Point, to: Point, steps: u32) -> bool {
        self.swipe_held(from, to, steps, 0.0)
    }

    /// [`Self::swipe`] after the finger rested `hold` seconds of virtual time (0 to 60) at
    /// `from`: half a second lifts a `draggable` view, dropped at `to`.
    pub fn swipe_held(&mut self, from: Point, to: Point, steps: u32, hold: f64) -> bool {
        let steps = steps.clamp(1, 120);
        let hold = if hold.is_finite() {
            hold.clamp(0.0, 60.0)
        } else {
            0.0
        };
        self.advance(hold * 1000.0);
        let mut ran = self.touch_begin_held(from, hold);
        for i in 1..=steps {
            self.advance(interact::FRAME_MS);
            let f = i as f32 / steps as f32;
            let p = Point::new(from.x + (to.x - from.x) * f, from.y + (to.y - from.y) * f);
            ran |= self.touch_move(p);
        }
        ran |= self.touch_end(to);
        ran
    }

    /// Runs the `refreshable` action above the scroll view `scroll` as a task.
    fn refresh(&mut self, scroll: &str) -> bool {
        let Some((tree, _)) = self.last.as_ref() else {
            return false;
        };
        let parents = interact::parents(tree);
        let mut cur = tree.nodes.iter().position(|n| n.id == scroll);
        let mut found = None;
        while let Some(i) = cur {
            if let Some(r) = tree.get(i).and_then(|n| self.refreshables.get(&n.id)) {
                found = Some(r.clone());
                break;
            }
            cur = parents.get(i).copied().flatten();
        }
        let Some((action, scope)) = found else {
            return false;
        };
        self.interp.run_task(&action, crate::TASK_HORIZON);
        self.handle_requests(&scope);
        true
    }

    /// Presses the view found by `locator` (see [`crate::Rendered::find`]) for `ms`
    /// milliseconds of virtual time: the innermost long-press gesture there (or above) sees
    /// the press, and its action runs when the press lasts its minimum duration. `false` if
    /// nothing there reacts to a long press.
    pub fn long_press(&mut self, locator: &str, ms: f64) -> bool {
        let Some(id) = self.gesture_ancestor(locator, None, &GestureReg::has_long_press) else {
            return false;
        };
        self.press(&id, ms)
    }

    /// [`Self::long_press`] at a point (points) of the last render.
    pub fn long_press_at(&mut self, p: Point, ms: f64) -> bool {
        let Some(id) = self.gesture_ancestor("", Some(p), &GestureReg::has_long_press) else {
            return false;
        };
        self.press(&id, ms)
    }

    /// Taps the view found by `locator` `count` times in a row: the innermost tap gesture
    /// with that count runs (a single tap is [`Self::tap`]). `false` if nothing there reacts.
    pub fn tap_count(&mut self, locator: &str, count: u32) -> bool {
        if count <= 1 {
            return self.tap(locator);
        }
        let Some(id) = self.gesture_ancestor(locator, None, &|g| g.has_tap(count)) else {
            return false;
        };
        let center = self.anchor_center(&id);
        self.run_taps(&id, count, center)
    }

    /// [`Self::tap_count`] at a point of the last render.
    pub fn tap_count_at(&mut self, p: Point, count: u32) -> bool {
        if count <= 1 {
            return self.tap_at(p);
        }
        let Some(id) = self.gesture_ancestor("", Some(p), &|g| g.has_tap(count)) else {
            return false;
        };
        self.run_taps(&id, count, Some(p))
    }

    /// The single-tap recognizers of node `id` (`Action::Gesture`); `false` if it has none
    /// (the tap goes to the next tappable view above it).
    pub(crate) fn gesture_tap(&mut self, id: &str, at: Option<Point>) -> bool {
        if self.gestures.get(id).is_some_and(|g| g.has_tap(1)) {
            return self.run_taps(id, 1, at);
        }
        let Some((tree, _)) = self.last.as_ref() else {
            return false;
        };
        let parents = interact::parents(tree);
        let mut cur = tree
            .nodes
            .iter()
            .position(|n| n.id == id)
            .and_then(|i| parents.get(i).copied().flatten());
        while let Some(i) = cur {
            if let Some(n) = tree.get(i)
                && n.tappable
                && self.actions.contains_key(&n.id)
            {
                let next = n.id.clone();
                return self.perform(&next, at);
            }
            cur = parents.get(i).copied().flatten();
        }
        false
    }

    fn anchor_center(&self, id: &str) -> Option<Point> {
        let f = self.ui.anchors.get(id)?;
        Some(Point::new(f.x + f.width / 2.0, f.y + f.height / 2.0))
    }

    fn run_taps(&mut self, id: &str, count: u32, at: Option<Point>) -> bool {
        self.interp.refuel();
        let Some(reg) = self.gestures.get(id).cloned() else {
            return false;
        };
        let origin = self
            .ui
            .anchors
            .get(id)
            .map_or(Point::new(0.0, 0.0), |f| Point::new(f.x, f.y));
        let at = at
            .or_else(|| self.anchor_center(id))
            .unwrap_or(Point::new(0.0, 0.0));
        let local = Point::new(at.x - origin.x, at.y - origin.y);
        let mut ran = false;
        for r in &reg.recognizers {
            if !matches!(r.kind, RecKind::Tap { count: c, .. } if c == count) {
                continue;
            }
            let value = tap_value(&r.kind, local).unwrap_or(Value::Void);
            self.run_handlers(&reg.scope, &[], &r.on.ended, &value);
            ran = true;
        }
        ran
    }

    fn press(&mut self, id: &str, ms: f64) -> bool {
        self.interp.refuel();
        let Some(reg) = self.gestures.get(id).cloned() else {
            return false;
        };
        let ms = if ms.is_finite() {
            ms.clamp(0.0, 60_000.0)
        } else {
            0.0
        };
        let mut saved = Vec::new();
        for r in &reg.recognizers {
            if !matches!(r.kind, RecKind::LongPress { .. }) {
                continue;
            }
            for (b, _) in &r.on.updating {
                saved.push((b.clone(), self.interp.read_binding(b)));
            }
            self.run_handlers(&reg.scope, &[], &r.on.pressing, &Value::Bool(true));
            self.run_handlers(
                &reg.scope,
                &r.on.updating,
                &r.on.changed,
                &Value::Bool(true),
            );
        }
        self.advance(ms);
        for r in &reg.recognizers {
            let RecKind::LongPress { min_duration } = r.kind else {
                continue;
            };
            if ms + 1e-6 >= min_duration * 1000.0 {
                self.run_handlers(&reg.scope, &[], &r.on.ended, &Value::Bool(true));
            }
            self.run_handlers(&reg.scope, &[], &r.on.pressing, &Value::Bool(false));
        }
        self.restore_states(&saved);
        true
    }

    /// The innermost node at or above `locator` (or the touched node at `at`) whose gestures
    /// satisfy `f`.
    fn gesture_ancestor(
        &self,
        locator: &str,
        at: Option<Point>,
        f: &dyn Fn(&GestureReg) -> bool,
    ) -> Option<String> {
        let (tree, frames) = self.last.as_ref()?;
        let wants = |n: &ViewNode| self.gestures.get(&n.id).is_some_and(f);
        let start = match at {
            Some(p) => interact::hit_by(tree, frames, p, &wants)?,
            None => crate::find_node(tree, locator)?,
        };
        let parents = interact::parents(tree);
        let mut cur = Some(start);
        while let Some(i) = cur {
            if let Some(n) = tree.get(i)
                && wants(n)
            {
                return Some(n.id.clone());
            }
            cur = parents.get(i).copied().flatten();
        }
        // A located view's identifier sits outside its gesture modifiers
        // (`.onTapGesture(count: 2) { … }.onLongPressGesture { … }.accessibilityIdentifier(…)`):
        // the nearest recognizer inside it, breadth first.
        if at.is_some() {
            return None;
        }
        let mut queue = std::collections::VecDeque::from([start]);
        while let Some(i) = queue.pop_front() {
            let n = tree.get(i)?;
            if wants(n) {
                return Some(n.id.clone());
            }
            queue.extend(n.children.iter().copied());
        }
        None
    }

    /// Runs `updating` bodies (writing the new state through their binding) then
    /// `handlers` with `value`, in `scope`.
    fn run_handlers(
        &mut self,
        scope: &Scope,
        updating: &[(Value, Value)],
        handlers: &[Value],
        value: &Value,
    ) {
        for (binding, body) in updating {
            let current = self.interp.read_binding(binding);
            let transaction = Value::native("Transaction", "init", None, Vec::new());
            if let Some(next) =
                self.interp
                    .call_closure_inout(body, vec![value.clone(), current, transaction], 1)
            {
                self.interp.write_binding(binding, next);
            }
            self.handle_requests(scope);
        }
        for f in handlers {
            let args = match self.interp.closure_arity(f) {
                Some(0) => Vec::new(),
                _ => vec![value.clone()],
            };
            self.call_in(scope, f, args);
        }
    }

    fn save_states(&mut self, t: &mut Touch, reg: &GestureReg) {
        for r in &reg.recognizers {
            for (b, _) in &r.on.updating {
                let v = self.interp.read_binding(b);
                t.saved.push((b.clone(), v));
            }
        }
    }

    /// Puts `@GestureState` values back (the gesture ended); `true` if any was saved.
    fn restore_states(&mut self, saved: &[(Value, Value)]) -> bool {
        // The first saved value of a binding is the one before the gesture.
        for (b, v) in saved.iter().rev() {
            self.interp.write_binding(b, v.clone());
        }
        !saved.is_empty()
    }

    /// The gestures of node `id` of the last render (`drag, longPress`), for the UI tree.
    #[must_use]
    pub fn gestures_of(&self, id: &str) -> Option<String> {
        self.gestures.get(id).map(GestureReg::describe)
    }
}

/// Registered gestures and `refreshable` actions of one build, by node identity.
pub(crate) type Gestures = BTreeMap<String, GestureReg>;
