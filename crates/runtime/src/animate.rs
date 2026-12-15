//! Animations in their final state (ROADMAP Stage 12b, ADR-0018).
//!
//! SwiftPeek renders the state a screen settles in, never an intermediate frame: changes made
//! in `withAnimation` show at once, `.animation(_:value:)`, `.transition(_:)`,
//! `.contentTransition(_:)` and `.symbolEffect(_:)` change nothing on a static frame.
//! - `phaseAnimator(_:content:)` shows its first phase (the rest state of a triggered
//!   animator; a repeating one is drawn at its start, deterministically);
//! - `keyframeAnimator(initialValue:…)` shows its initial value;
//! - `matchedGeometryEffect(id:in:isSource: false)` takes the frame of the source view with
//!   the same id (size, then position, in two more layout passes); with no other view of
//!   that id on screen (the usual hero transition, at rest) it does nothing.

use swiftpeek_interp::Value;
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Alignment, Kind, Rect};

use crate::build::{Builder, Env};
use crate::tree::{Draw, NodeId, ViewTree};

/// A view with `matchedGeometryEffect`.
#[derive(Debug, Clone)]
pub(crate) struct Matched {
    /// Namespace and id.
    pub(crate) key: String,
    /// `isSource`.
    pub(crate) source: bool,
    /// The wrapper that moves (an `Offset` once matched).
    pub(crate) outer: NodeId,
    /// The wrapper that is sized (a `Frame` once matched); its frame is the view's frame.
    pub(crate) inner: NodeId,
}

impl Builder<'_> {
    /// `phaseAnimator`, `keyframeAnimator` and `matchedGeometryEffect`; `None` for other
    /// modifiers.
    pub(crate) fn animation_modifier(
        &mut self,
        n: &NativeValue,
        member: &str,
        base: &Value,
        env: &Env,
        path: &str,
    ) -> Option<Vec<NodeId>> {
        match member {
            "phaseAnimator" | "keyframeAnimator" => {
                let content = n
                    .arg("content")
                    .filter(|c| matches!(c, Value::Func(_)))
                    .cloned();
                let rest = if member == "phaseAnimator" {
                    match n.arg("phases") {
                        Some(Value::Array(a)) => a.first().cloned(),
                        _ => None,
                    }
                } else {
                    n.arg("initialValue").cloned()
                };
                let (Some(content), Some(rest)) = (content, rest) else {
                    return Some(self.build(base, env, path));
                };
                let view = self.interp.call_closure(&content, vec![base.clone(), rest]);
                Some(self.build(&view, env, path))
            }
            "matchedGeometryEffect" => {
                let kids = self.build(base, env, path);
                let id = n.arg("id").cloned().unwrap_or(Value::Void);
                let ns = n.arg("namespace").cloned().unwrap_or(Value::Void);
                let key = format!(
                    "{}|{}",
                    self.interp.describe_value(&ns),
                    self.interp.describe_value(&id)
                );
                let source = !matches!(n.arg("isSource"), Some(Value::Bool(false)));
                let mut out = Vec::with_capacity(kids.len());
                for k in kids {
                    let inner =
                        self.wrap(k, ".matchedGeometryEffect", Kind::Passthrough, Draw::None);
                    let outer = self.wrap(
                        inner,
                        ".matchedGeometryOffset",
                        Kind::Passthrough,
                        Draw::None,
                    );
                    if let Some(node) = self.tree.nodes.get_mut(inner) {
                        node.props
                            .push(("id".to_owned(), self.interp.describe_value(&id)));
                        if !source {
                            node.props.push(("isSource".to_owned(), "false".to_owned()));
                        }
                    }
                    if self.hidden_tab == 0 {
                        self.matched.push(Matched {
                            key: key.clone(),
                            source,
                            outer,
                            inner,
                        });
                    }
                    out.push(outer);
                }
                Some(out)
            }
            _ => None,
        }
    }
}

/// Step `round` (0: size, 1: position) of matching the non-source views of `matched` to the
/// frames of their sources: changes the layout of their wrappers; `true` if any changed (lay
/// out again).
pub(crate) fn match_geometry(
    tree: &mut ViewTree,
    frames: &[Rect],
    matched: &[Matched],
    round: usize,
) -> bool {
    let mut changed = false;
    for m in matched.iter().filter(|m| !m.source) {
        let Some(src) = matched
            .iter()
            .find(|s| s.source && s.key == m.key && s.inner != m.inner)
        else {
            continue;
        };
        let (Some(&target), Some(&now)) = (frames.get(src.inner), frames.get(m.inner)) else {
            continue;
        };
        let (node, kind) = if round == 0 {
            (
                m.inner,
                Kind::Frame {
                    width: Some(target.width),
                    height: Some(target.height),
                    alignment: Alignment::CENTER,
                },
            )
        } else {
            let (x, y) = match tree.get(m.outer).map(|n| n.layout) {
                Some(Kind::Offset { x, y }) => (x, y),
                _ => (0.0, 0.0),
            };
            (
                m.outer,
                Kind::Offset {
                    x: x + target.x - now.x,
                    y: y + target.y - now.y,
                },
            )
        };
        if let Some(n) = tree.nodes.get_mut(node)
            && n.layout != kind
        {
            n.layout = kind;
            changed = true;
        }
    }
    changed
}

/// Gives the outer wrapper of each matched non-source view the frame it is drawn at (an
/// `Offset` keeps its own layout slot; the identifier and the UI tree should see the move).
pub(crate) fn report_moved(tree: &ViewTree, frames: &mut [Rect], matched: &[Matched]) {
    for m in matched.iter().filter(|m| !m.source) {
        if !matches!(
            tree.get(m.outer).map(|n| n.layout),
            Some(Kind::Offset { .. })
        ) {
            continue;
        }
        if let Some(&f) = frames.get(m.inner)
            && let Some(slot) = frames.get_mut(m.outer)
        {
            *slot = f;
        }
    }
}
