//! Geometry values (`CGRect`, `CGPoint`, `CGSize`, `ProposedViewSize`, `UnitPoint`), the
//! `GeometryProxy` and the subview proxies of a custom `Layout`.
//!
//! A custom layout's `sizeThatFits` / `placeSubviews` run inside a [`LayoutRun`]: each
//! `subview.sizeThatFits(proposal)` is answered from sizes the layout engine already computed;
//! a question it cannot answer yet is recorded in [`LayoutRun::needs`] (and answered with a zero
//! size), so the host computes the missing sizes and runs the method again. Every run is pure,
//! so the last one, with every answer known, is the result.

use std::rc::Rc;

use crate::interp::Interp;
use crate::value::{NativeValue, Str, Value};

/// Most unknown subview sizes one run records (the host answers them before the next run).
pub const MAX_NEEDS: usize = 32;

/// A proposal: `nil` (unspecified) or a length, per axis.
pub type Proposal = (Option<f64>, Option<f64>);

/// A subview size known to a [`LayoutRun`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Answer {
    /// Subview index.
    pub index: usize,
    /// The proposal it was sized for.
    pub proposal: Proposal,
    /// Its size.
    pub size: (f64, f64),
}

/// A `subview.place(at:anchor:proposal:)` call.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    /// Subview index.
    pub index: usize,
    /// Position, in the layout's bounds (whose origin is `(0, 0)`).
    pub at: (f64, f64),
    /// Anchor of the subview at that position, as a unit point.
    pub anchor: (f64, f64),
    /// Proposal the subview is placed with.
    pub proposal: Proposal,
}

/// The state of one run of a custom layout's method.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LayoutRun {
    /// Sizes known before the run.
    pub answers: Vec<Answer>,
    /// Sizes the run asked for that were not known.
    pub needs: Vec<(usize, Proposal)>,
    /// Placements made by `placeSubviews`.
    pub places: Vec<Placed>,
}

/// The outcome of [`Interp::run_layout`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LayoutOutcome {
    /// The size `sizeThatFits` returned (`None` for `placeSubviews`, or when it faulted).
    pub size: Option<(f64, f64)>,
    /// Sizes asked for that were not known.
    pub needs: Vec<(usize, Proposal)>,
    /// Placements.
    pub places: Vec<Placed>,
}

fn key(k: &str) -> Str {
    Rc::from(k)
}

/// A number (`Int` or `Double`).
#[must_use]
pub fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Double(d) => Some(*d),
        Value::Int(i) => Some(*i as f64),
        _ => None,
    }
}

/// `CGSize(width:height:)`.
#[must_use]
pub fn size_value(w: f64, h: f64) -> Value {
    Value::native(
        "CGSize",
        "init",
        None,
        vec![
            (key("width"), Value::Double(w)),
            (key("height"), Value::Double(h)),
        ],
    )
}

/// `CGPoint(x:y:)`.
#[must_use]
pub fn point_value(x: f64, y: f64) -> Value {
    Value::native(
        "CGPoint",
        "init",
        None,
        vec![(key("x"), Value::Double(x)), (key("y"), Value::Double(y))],
    )
}

/// `CGRect(x:y:width:height:)`.
#[must_use]
pub fn rect_value(x: f64, y: f64, w: f64, h: f64) -> Value {
    Value::native(
        "CGRect",
        "init",
        None,
        vec![
            (key("x"), Value::Double(x)),
            (key("y"), Value::Double(y)),
            (key("width"), Value::Double(w)),
            (key("height"), Value::Double(h)),
        ],
    )
}

/// `EdgeInsets(top:leading:bottom:trailing:)`.
#[must_use]
pub fn insets_value(top: f64, leading: f64, bottom: f64, trailing: f64) -> Value {
    Value::native(
        "EdgeInsets",
        "init",
        None,
        vec![
            (key("top"), Value::Double(top)),
            (key("leading"), Value::Double(leading)),
            (key("bottom"), Value::Double(bottom)),
            (key("trailing"), Value::Double(trailing)),
        ],
    )
}

/// `ProposedViewSize(width:height:)`.
#[must_use]
pub fn proposal_value(p: Proposal) -> Value {
    let v = |x: Option<f64>| x.map_or(Value::Nil, Value::Double);
    Value::native(
        "ProposedViewSize",
        "init",
        None,
        vec![(key("width"), v(p.0)), (key("height"), v(p.1))],
    )
}

fn native(v: &Value) -> Option<&NativeValue> {
    match v {
        Value::Native(n) => Some(n),
        _ => None,
    }
}

/// A `CGSize` (or `ViewDimensions`) value.
#[must_use]
pub fn size_of(v: &Value) -> Option<(f64, f64)> {
    let n = native(v)?;
    match &*n.member {
        "zero" => Some((0.0, 0.0)),
        _ => Some((num(n.arg("width")?)?, num(n.arg("height")?)?)),
    }
}

/// A `CGPoint` value.
#[must_use]
pub fn point_of(v: &Value) -> Option<(f64, f64)> {
    let n = native(v)?;
    match &*n.member {
        "zero" => Some((0.0, 0.0)),
        _ => Some((num(n.arg("x")?)?, num(n.arg("y")?)?)),
    }
}

/// A `CGRect` value: `(x, y, width, height)`.
#[must_use]
pub fn rect_of(v: &Value) -> Option<(f64, f64, f64, f64)> {
    let n = native(v)?;
    match &*n.member {
        "zero" => Some((0.0, 0.0, 0.0, 0.0)),
        _ => {
            if let (Some(o), Some(s)) = (n.arg("origin"), n.arg("size")) {
                let (x, y) = point_of(o)?;
                let (w, h) = size_of(s)?;
                return Some((x, y, w, h));
            }
            Some((
                num(n.arg("x")?)?,
                num(n.arg("y")?)?,
                num(n.arg("width")?)?,
                num(n.arg("height")?)?,
            ))
        }
    }
}

/// A `UnitPoint` value.
#[must_use]
pub fn unit_point_of(v: &Value) -> Option<(f64, f64)> {
    let n = native(v)?;
    Some(match &*n.member {
        "zero" | "topLeading" => (0.0, 0.0),
        "center" => (0.5, 0.5),
        "leading" => (0.0, 0.5),
        "trailing" => (1.0, 0.5),
        "top" => (0.5, 0.0),
        "bottom" => (0.5, 1.0),
        "topTrailing" => (1.0, 0.0),
        "bottomLeading" => (0.0, 1.0),
        "bottomTrailing" => (1.0, 1.0),
        _ => (num(n.arg("x")?)?, num(n.arg("y")?)?),
    })
}

/// A `ProposedViewSize` value.
#[must_use]
pub fn proposal_of(v: &Value) -> Option<Proposal> {
    let n = native(v)?;
    let opt = |v: Option<&Value>| v.and_then(num);
    Some(match &*n.member {
        "zero" => (Some(0.0), Some(0.0)),
        "unspecified" => (None, None),
        "infinity" => (Some(f64::INFINITY), Some(f64::INFINITY)),
        _ => match n.arg("size").and_then(size_of) {
            Some((w, h)) => (Some(w), Some(h)),
            None => (opt(n.arg("width")), opt(n.arg("height"))),
        },
    })
}

/// The parts of a geometry value that can be assigned, with their numbers.
fn parts(v: &Value) -> Option<Vec<(&'static str, f64)>> {
    let n = native(v)?;
    let number = |name: &str| {
        n.arg(name)
            .and_then(num)
            .or_else(|| member(n, name).as_ref().and_then(num))
    };
    let names: &[&'static str] = match &*n.ty {
        "CGPoint" => &["x", "y"],
        "CGSize" => &["width", "height"],
        "EdgeInsets" => &["top", "leading", "bottom", "trailing"],
        "CGRect" => {
            let (x, y, w, h) = rect_of(v)?;
            return Some(vec![("x", x), ("y", y), ("width", w), ("height", h)]);
        }
        "UnitPoint" => {
            let (x, y) = unit_point_of(v)?;
            return Some(vec![("x", x), ("y", y)]);
        }
        _ => return None,
    };
    names.iter().map(|k| Some((*k, number(k)?))).collect()
}

/// The part `name` of a geometry value, if it can be assigned.
pub(crate) fn part(v: &Value, name: &str) -> Option<Value> {
    let parts = parts(v)?;
    if matches!(v, Value::Native(n) if &*n.ty == "CGRect") {
        let (x, y, w, h) = rect_of(v)?;
        return match name {
            "origin" => Some(point_value(x, y)),
            "size" => Some(size_value(w, h)),
            _ => None,
        };
    }
    parts
        .iter()
        .find(|(k, _)| *k == name)
        .map(|(_, d)| Value::Double(*d))
}

/// `v` with another part `name`.
pub(crate) fn with_part(v: &Value, name: &str, part: &Value) -> Option<Value> {
    let mut parts = parts(v)?;
    let n = native(v)?;
    if &*n.ty == "CGRect" {
        let (x, y, w, h) = rect_of(v)?;
        return match name {
            "origin" => point_of(part).map(|(x, y)| rect_value(x, y, w, h)),
            "size" => size_of(part).map(|(w, h)| rect_value(x, y, w, h)),
            _ => None,
        };
    }
    parts.iter_mut().find(|(k, _)| *k == name)?.1 = num(part)?;
    let args = parts
        .into_iter()
        .map(|(k, d)| (key(k), Value::Double(d)))
        .collect();
    Some(Value::native(&n.ty, "init", None, args))
}

/// Computed properties of geometry values (`rect.midX`, `proposal.width`), `None` for other
/// members.
#[must_use]
pub fn member(n: &NativeValue, name: &str) -> Option<Value> {
    let v = Value::Native(Rc::new(n.clone()));
    match &*n.ty {
        "CGRect" => {
            let (x, y, w, h) = rect_of(&v)?;
            Some(match name {
                "minX" | "x" => Value::Double(x.min(x + w)),
                "minY" | "y" => Value::Double(y.min(y + h)),
                "midX" => Value::Double(x + w / 2.0),
                "midY" => Value::Double(y + h / 2.0),
                "maxX" => Value::Double(x.max(x + w)),
                "maxY" => Value::Double(y.max(y + h)),
                "width" => Value::Double(w.abs()),
                "height" => Value::Double(h.abs()),
                "origin" => point_value(x, y),
                "size" => size_value(w, h),
                "isEmpty" => Value::Bool(w == 0.0 || h == 0.0),
                _ => return None,
            })
        }
        "Angle" => {
            let radians = match &*n.member {
                "zero" => 0.0,
                _ => match (n.arg("radians"), n.arg("degrees")) {
                    (Some(r), _) => num(r)?,
                    (_, Some(d)) => num(d)?.to_radians(),
                    _ => return None,
                },
            };
            match name {
                "radians" => Some(Value::Double(radians)),
                // The value as written: `Angle(degrees: 30).degrees` is 30.
                "degrees" => Some(Value::Double(match n.arg("degrees") {
                    Some(d) => num(d)?,
                    None => radians.to_degrees(),
                })),
                _ => None,
            }
        }
        "CGPoint" if n.member.as_ref() == "zero" => match name {
            "x" | "y" => Some(Value::Double(0.0)),
            _ => None,
        },
        "CGSize" if n.member.as_ref() == "zero" => match name {
            "width" | "height" => Some(Value::Double(0.0)),
            _ => None,
        },
        "EdgeInsets" if n.args.is_empty() => match name {
            "top" | "leading" | "bottom" | "trailing" => Some(Value::Double(0.0)),
            _ => None,
        },
        "ProposedViewSize" => {
            let (w, h) = proposal_of(&v)?;
            let opt = |x: Option<f64>| x.map_or(Value::Nil, Value::Double);
            match name {
                "width" => Some(opt(w)),
                "height" => Some(opt(h)),
                _ => None,
            }
        }
        // `AsyncImage` never loads (offline): its phase is always `.empty`.
        "AsyncImagePhase" => match name {
            "image" | "error" => Some(Value::Nil),
            _ => None,
        },
        "LayoutSubview" => match name {
            "priority" => Some(n.arg("priority").cloned().unwrap_or(Value::Double(0.0))),
            "spacing" => Some(Value::native("ViewSpacing", "init", None, Vec::new())),
            _ => None,
        },
        _ => None,
    }
}

impl Interp {
    /// Methods of geometry and layout values that compute a result (`subview.sizeThatFits`,
    /// `proxy.frame(in:)`…), with their arguments bound by name; `None` for other calls.
    pub(crate) fn geometry_call(
        &mut self,
        ty: &str,
        member: &str,
        recv: Option<&Value>,
        args: &[(Str, Value)],
    ) -> Option<Value> {
        let arg = |k: &str| args.iter().find(|(n, _)| &**n == k).map(|(_, v)| v);
        let first = args.first().map(|(_, v)| v);
        match (ty, member) {
            ("LayoutSubview", "sizeThatFits" | "dimensions") => {
                let index = recv.and_then(native)?.arg("index").and_then(num)? as usize;
                let p = first.and_then(proposal_of).unwrap_or((None, None));
                let (w, h) = self.subview_size(index, p);
                Some(if member == "dimensions" {
                    Value::native(
                        "ViewDimensions",
                        "init",
                        None,
                        vec![
                            (key("width"), Value::Double(w)),
                            (key("height"), Value::Double(h)),
                        ],
                    )
                } else {
                    size_value(w, h)
                })
            }
            ("LayoutSubview", "place") => {
                let index = recv.and_then(native)?.arg("index").and_then(num)? as usize;
                let at = arg("position").and_then(point_of).unwrap_or((0.0, 0.0));
                let anchor = arg("anchor").and_then(unit_point_of).unwrap_or((0.0, 0.0));
                let proposal = arg("proposal")
                    .and_then(proposal_of)
                    .unwrap_or((None, None));
                if let Some(run) = &mut self.layout_run {
                    run.places.push(Placed {
                        index,
                        at,
                        anchor,
                        proposal,
                    });
                }
                Some(Value::Void)
            }
            ("ViewSpacing", "distance") => Some(Value::Double(8.0)),
            ("ProposedViewSize", "replacingUnspecifiedDimensions") => {
                let (w, h) = recv.and_then(proposal_of).unwrap_or((None, None));
                let (dw, dh) = first.and_then(size_of).unwrap_or((10.0, 10.0));
                Some(size_value(w.unwrap_or(dw), h.unwrap_or(dh)))
            }
            ("GeometryProxy", "bounds") => {
                let space = self.space_rect(recv.and_then(native)?, first)?;
                let (fx, fy, _, _) = recv.and_then(native)?.arg("frame").and_then(rect_of)?;
                let (x, y, w, h) = space;
                Some(rect_value(x - fx, y - fy, w, h))
            }
            ("GeometryProxy", "frame") => {
                let n = recv.and_then(native)?;
                let local = first
                    .and_then(native)
                    .is_some_and(|c| c.member.as_ref() == "local");
                let origin = self.space_rect(n, first);
                let (x, y, w, h) = n.arg("frame").and_then(rect_of).unwrap_or_else(|| {
                    let (w, h) = n.arg("size").and_then(size_of).unwrap_or((0.0, 0.0));
                    (0.0, 0.0, w, h)
                });
                Some(match origin {
                    _ if local => rect_value(0.0, 0.0, w, h),
                    Some((ox, oy, _, _)) => rect_value(x - ox, y - oy, w, h),
                    None => rect_value(x, y, w, h),
                })
            }
            _ => None,
        }
    }

    /// The frame on screen of the coordinate space `space` around the view of `proxy`.
    fn space_rect(
        &mut self,
        proxy: &NativeValue,
        space: Option<&Value>,
    ) -> Option<(f64, f64, f64, f64)> {
        let space = native(space?)?;
        let name = match &*space.member {
            "named" => {
                let name = space.args.first().map(|(_, v)| v.clone())?;
                self.describe_value(&name)
            }
            "scrollView" => "scrollView".to_owned(),
            _ => return None,
        };
        proxy.arg(&format!("space:{name}")).and_then(rect_of)
    }

    /// `proxy[anchor]`: an anchor in the coordinates of the view.
    pub(crate) fn anchor_in_proxy(proxy: &NativeValue, anchor: &NativeValue) -> Option<Value> {
        let (x, y, _, _) = proxy.arg("frame").and_then(rect_of)?;
        if let Some((ax, ay, w, h)) = anchor.arg("rect").and_then(rect_of) {
            return Some(rect_value(ax - x, ay - y, w, h));
        }
        let (ax, ay) = anchor.arg("point").and_then(point_of)?;
        Some(point_value(ax - x, ay - y))
    }

    /// The size of subview `index` for `p` in the current layout run (zero, recorded as a
    /// need, when it is not known yet).
    fn subview_size(&mut self, index: usize, p: Proposal) -> (f64, f64) {
        let Some(run) = &mut self.layout_run else {
            return (0.0, 0.0);
        };
        let same = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (None, None) => true,
            (Some(x), Some(y)) => x == y || (x - y).abs() < 1e-6,
            _ => false,
        };
        if let Some(a) = run
            .answers
            .iter()
            .find(|a| a.index == index && same(a.proposal.0, p.0) && same(a.proposal.1, p.1))
        {
            return a.size;
        }
        if run.needs.len() < MAX_NEEDS
            && !run
                .needs
                .iter()
                .any(|(i, q)| *i == index && same(q.0, p.0) && same(q.1, p.1))
        {
            run.needs.push((index, p));
        }
        (0.0, 0.0)
    }

    /// Runs `sizeThatFits(proposal:subviews:cache:)` (when `bounds` is `None`) or
    /// `placeSubviews(in:proposal:subviews:cache:)` of the user layout `layout` over `count`
    /// subviews, with the subview sizes already known.
    pub fn run_layout(
        &mut self,
        layout: &Value,
        count: usize,
        proposal: Proposal,
        bounds: Option<(f64, f64)>,
        answers: Vec<Answer>,
        values: &[Vec<(String, Value)>],
    ) -> LayoutOutcome {
        let subviews: Vec<Value> = (0..count)
            .map(|i| {
                let mut args = vec![(key("index"), Value::Int(i as i64))];
                if let Some(pairs) = values.get(i).filter(|p| !p.is_empty()) {
                    let pairs = pairs
                        .iter()
                        .map(|(k, v)| Value::array(vec![Value::str(k), v.clone()]))
                        .collect();
                    args.push((key("_values"), Value::array(pairs)));
                }
                Value::native("LayoutSubview", "init", None, args)
            })
            .collect();
        let subviews = Value::Array(Rc::new(crate::value::List(subviews)));
        let saved = self.layout_run.replace(LayoutRun {
            answers,
            ..LayoutRun::default()
        });
        let cache = if self.has_member(layout, "makeCache") {
            self.call_method(layout, "makeCache", vec![("subviews", subviews.clone())])
        } else {
            Value::Void
        };
        let p = proposal_value(proposal);
        let result = match bounds {
            None => self.call_method(
                layout,
                "sizeThatFits",
                vec![("proposal", p), ("subviews", subviews), ("cache", cache)],
            ),
            Some((w, h)) => self.call_method(
                layout,
                "placeSubviews",
                vec![
                    ("in", rect_value(0.0, 0.0, w, h)),
                    ("proposal", p),
                    ("subviews", subviews),
                    ("cache", cache),
                ],
            ),
        };
        let run = std::mem::replace(&mut self.layout_run, saved).unwrap_or_default();
        LayoutOutcome {
            size: if bounds.is_none() {
                size_of(&result)
            } else {
                None
            },
            needs: run.needs,
            places: run.places,
        }
    }
}
