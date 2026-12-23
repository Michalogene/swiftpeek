//! The previews of a file as Xcode shows them: a `#Preview` is one screen, but `previews` of a
//! `PreviewProvider` is one screen per view it returns, and only running it tells how many
//! there are (`ForEach(devices) { … }`, a helper that returns a `Group`).

use swiftpeek_index::{Preview, PreviewSource, ProjectIndex};
use swiftpeek_interp::value::NativeValue;
use swiftpeek_interp::{Interp, Value};

use crate::Session;
use crate::assets::Assets;
use crate::build::children_of;

/// Most screens of one provider.
const MAX_SCREENS: usize = 64;

/// One screen of a file, as the preview picker lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// The preview of the index it belongs to.
    pub(crate) preview: usize,
    /// Its place among the views of that preview.
    pub(crate) view: usize,
    /// The name shown.
    pub label: String,
}

/// The screens of file `key`, in order: their numbers are the preview numbers everywhere.
#[must_use]
pub fn screens(index: &ProjectIndex, key: &str, assets: &Assets) -> Vec<Screen> {
    let previews: Vec<&Preview> = index.previews_in(key).map(|p| p.preview).collect();
    let provided = |p: &Preview| matches!(p.source, PreviewSource::Provider { .. });
    let mut out = Vec::new();
    for (n, preview) in previews.iter().enumerate() {
        let views = if provided(preview) {
            let session = Session::evaluate(index, key, n, assets);
            session.map_or_else(Vec::new, |(mut interp, root)| views(&mut interp, &root))
        } else {
            Vec::new()
        };
        if views.len() < 2 {
            out.push(Screen {
                preview: n,
                view: 0,
                label: preview.label.clone(),
            });
            continue;
        }
        for (view, v) in views.iter().enumerate() {
            let label =
                display_name(v).unwrap_or_else(|| format!("{} {}", preview.label, view + 1));
            out.push(Screen {
                preview: n,
                view,
                label,
            });
        }
    }
    out
}

/// The `n`th view of the value of a preview; the value itself when it is a single view.
pub(crate) fn pick(interp: &mut Interp, preview: &Preview, root: Value, n: usize) -> Value {
    if !matches!(preview.source, PreviewSource::Provider { .. }) {
        return root;
    }
    let mut views = views(interp, &root);
    if views.len() < 2 || n >= views.len() {
        return root;
    }
    views.swap_remove(n)
}

/// The views a `previews` value is made of. Modifiers on a group apply to each of them.
fn views(interp: &mut Interp, root: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    collect(interp, root, 0, &mut out);
    out
}

fn collect(interp: &mut Interp, v: &Value, depth: usize, out: &mut Vec<Value>) {
    if out.len() >= MAX_SCREENS || depth > 32 {
        return;
    }
    let n: &NativeValue = match v {
        Value::Native(n) => n,
        Value::Func(_) if interp.is_lazy_builder(v) => {
            let content = interp.call_closure(v, Vec::new());
            return collect(interp, &content, depth + 1, out);
        }
        Value::Array(items) => {
            for i in items.iter() {
                collect(interp, i, depth + 1, out);
            }
            return;
        }
        Value::Void | Value::Nil => return,
        _ => return out.push(v.clone()),
    };
    if let Some(recv) = &n.recv {
        let mut inner = Vec::new();
        collect(interp, recv, depth + 1, &mut inner);
        if inner.len() < 2 {
            return out.push(v.clone());
        }
        for i in inner {
            let mut n = n.clone();
            n.recv = Some(i);
            out.push(Value::Native(std::rc::Rc::new(n)));
        }
        out.truncate(MAX_SCREENS);
        return;
    }
    match (&*n.ty, &*n.member) {
        ("TupleView" | "_ConditionalContent", _) | ("ForEach", "array") => {
            for c in &children_of(n) {
                collect(interp, c, depth + 1, out);
            }
        }
        ("Group", "init") => {
            if let Some(c) = n.arg("content").cloned() {
                collect(interp, &c, depth + 1, out);
            }
        }
        ("ForEach", "init") => {
            let content = (n.args.iter())
                .find(|(k, a)| &**k == "content" && matches!(a, Value::Func(_)))
                .map(|(_, a)| a.clone());
            let (Some(data), Some(content)) = (n.arg("data").cloned(), content) else {
                return;
            };
            for item in interp.for_each_items(&data).into_iter().take(MAX_SCREENS) {
                let row = interp.call_closure(&content, vec![item]);
                collect(interp, &row, depth + 1, out);
            }
        }
        _ => out.push(v.clone()),
    }
}

/// The name `previewDisplayName` gives, anywhere in a modifier chain.
fn display_name(v: &Value) -> Option<String> {
    let mut cur = v;
    while let Value::Native(n) = cur {
        if &*n.member == "previewDisplayName"
            && let Some((_, Value::Str(s))) = n.args.first()
        {
            return Some(s.to_string());
        }
        cur = n.recv.as_ref()?;
    }
    None
}
