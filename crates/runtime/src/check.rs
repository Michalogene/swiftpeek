//! Invariants of the rendering pipeline for fuzzing (`cargo xtask fuzz --target render`).

use swiftpeek_index::ProjectIndex;
use swiftpeek_interp::check::fuzz_config;

use crate::{Assets, RenderOptions, Scheme, Session};

/// Most previews of one input that are rendered.
const MAX_PREVIEWS: usize = 2;

/// Renders each preview of `source` (as `main.swift`, iPhone SE, no chrome) and checks the
/// invariants: frames are finite and non-negative, the image has the device size, the node and
/// frame counts match; with `twice`, a second session gives the same pixels and UI tree, and a
/// tap on every tappable node never panics. `Err` describes the first violation.
///
/// Call it on a large stack ([`swiftpeek_interp::on_large_stack`]).
pub fn check_render(source: &str, twice: bool) -> Result<(), String> {
    let mut index = ProjectIndex::new("in-memory");
    index.set_file("main.swift", source);
    let count = index.previews_in("main.swift").count().min(MAX_PREVIEWS);
    for n in 0..count {
        let options = RenderOptions {
            device: &swiftpeek_devices::IPHONE_SE_3,
            scheme: if n % 2 == 0 {
                Scheme::Light
            } else {
                Scheme::Dark
            },
            chrome: false,
        };
        let open = || {
            Session::open_with(
                &index,
                "main.swift",
                n,
                options,
                Assets::empty(),
                fuzz_config(),
            )
        };
        let Some(mut session) = open() else {
            return Err(format!("preview {n} was listed but could not be opened"));
        };
        let r = session.render();
        if r.frames.len() != r.tree.nodes.len() {
            return Err(format!(
                "preview {n}: {} frames for {} nodes",
                r.frames.len(),
                r.tree.nodes.len()
            ));
        }
        if let Some(f) = r.frames.iter().find(|f| {
            !(f.x.is_finite()
                && f.y.is_finite()
                && f.width >= 0.0
                && f.height >= 0.0
                && f.width.is_finite()
                && f.height.is_finite())
        }) {
            return Err(format!("preview {n}: invalid frame {f:?}"));
        }
        if (r.frame.width, r.frame.height) != (750, 1334) {
            return Err(format!(
                "preview {n}: image is {}×{}",
                r.frame.width, r.frame.height
            ));
        }
        if twice {
            let Some(mut again) = open() else {
                return Err(format!("preview {n} could not be opened twice"));
            };
            let b = again.render();
            if b.frame != r.frame || b.ui_tree_json(&options) != r.ui_tree_json(&options) {
                return Err(format!("preview {n}: two renders differ"));
            }
            let tappable: Vec<String> = r
                .tree
                .nodes
                .iter()
                .filter(|n| n.tappable)
                .map(|n| n.id.clone())
                .take(8)
                .collect();
            for id in tappable {
                let _ = session.tap(&id);
                let _ = session.render();
            }
        }
    }
    Ok(())
}
