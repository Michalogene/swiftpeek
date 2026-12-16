//! SwiftPeek's side: the frames of the identified views of a fixture preview.

use std::path::Path;

use swiftpeek_devices::DeviceProfile;
use swiftpeek_index::ProjectIndex;
use swiftpeek_layout::Rect;
use swiftpeek_runtime::{Assets, Draw, NodeId, RenderOptions, Scheme, ViewTree, render_preview};

/// The frame SwiftPeek gives one identified view.
#[derive(Debug, Clone, PartialEq)]
pub struct OurFrame {
    /// Accessibility identifier.
    pub id: String,
    /// Layout frame, in points.
    pub frame: Rect,
    /// Some part of it is on screen (not clipped away, not hidden).
    pub visible: bool,
    /// The view draws text or symbols, whose metrics differ from SF Pro and SF Symbols: its
    /// horizontal position and width are compared with the text tolerance.
    pub text: bool,
}

/// Renders preview `preview` of `fixtures/<rel>` on `device` (indexed with its directory,
/// like `swiftpeek render`) and returns the frames of the views that have an
/// `accessibilityIdentifier`, in tree order.
///
/// # Errors
/// The file or preview does not exist, or the interpreter thread failed.
pub fn measure(
    fixtures: &Path,
    rel: &str,
    preview: usize,
    device: &'static DeviceProfile,
) -> Result<Vec<OurFrame>, String> {
    let file = fixtures.join(rel);
    let device = if crate::is_landscape(rel) {
        device.oriented(swiftpeek_devices::Orientation::Landscape)
    } else {
        device
    };
    let scheme = if crate::is_dark(rel) {
        Scheme::Dark
    } else {
        Scheme::Light
    };
    swiftpeek_interp::on_large_stack(move || {
        let dir = file.parent().ok_or("no parent directory")?;
        let key = file
            .file_name()
            .ok_or("no file name")?
            .to_string_lossy()
            .into_owned();
        let mut index = ProjectIndex::new(dir);
        index.refresh();
        if index.file(&key).is_none() {
            return Err(format!("{rel}: not found"));
        }
        let assets = Assets::scan(index.root());
        let options = RenderOptions {
            device,
            scheme,
            chrome: true,
            dynamic_type: swiftpeek_runtime::DynamicTypeSize::Large,
            ..RenderOptions::default()
        };
        let r = render_preview(&index, &key, preview, options, assets)
            .ok_or_else(|| format!("{rel}: no preview #{preview}"))?;
        let visible = r.visible_frames();
        let mut out = Vec::new();
        for id in reachable(&r.tree) {
            let Some(node) = r.tree.get(id) else { continue };
            let Some(ident) = &node.identifier else {
                continue;
            };
            out.push(OurFrame {
                id: ident.clone(),
                frame: r.frames.get(id).copied().unwrap_or_default(),
                visible: visible.get(id).is_some_and(Option::is_some),
                text: draws_text(&r.tree, id),
            });
        }
        Ok(out)
    })
    .ok_or_else(|| format!("{rel}: the interpreter thread failed"))?
}

/// Nodes reachable from the root, in tree (pre-)order.
fn reachable(tree: &ViewTree) -> Vec<NodeId> {
    let mut out = Vec::new();
    let mut stack: Vec<NodeId> = tree.root.into_iter().collect();
    let mut seen = vec![false; tree.nodes.len()];
    while let Some(id) = stack.pop() {
        match seen.get_mut(id) {
            Some(s) if !*s => *s = true,
            _ => continue,
        }
        out.push(id);
        if let Some(n) = tree.get(id) {
            stack.extend(n.children.iter().rev());
        }
    }
    out
}

/// `true` if the subtree of `id` draws text or a symbol.
fn draws_text(tree: &ViewTree, id: NodeId) -> bool {
    let mut stack = vec![id];
    let mut steps = 0usize;
    while let Some(n) = stack.pop() {
        steps += 1;
        if steps > tree.nodes.len() {
            break;
        }
        let Some(node) = tree.get(n) else { continue };
        if matches!(node.draw, Draw::Text(_) | Draw::Symbol { .. }) {
            return true;
        }
        stack.extend(&node.children);
    }
    false
}
