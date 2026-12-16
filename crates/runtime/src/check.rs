//! Invariants of the rendering pipeline for fuzzing (`cargo xtask fuzz --target render`).

use swiftpeek_index::ProjectIndex;
use swiftpeek_interp::check::fuzz_config;

use crate::{Assets, RenderOptions, Scheme, Session};

/// Most previews of one input that are rendered.
const MAX_PREVIEWS: usize = 2;

/// Renders each preview of `source` (as `main.swift`, iPhone SE, no chrome) and checks the
/// invariants: frames are finite and non-negative, the image has the device size, the node and
/// frame counts match; with `twice`, a second session gives the same pixels and UI tree, and the
/// same interaction (taps, typing, keys, back, drag, fling, virtual time) on both sessions never
/// panics and gives the same pixels. `Err` describes the first violation.
///
/// Call it on a large stack ([`swiftpeek_interp::on_large_stack`]).
pub fn check_render(source: &str, twice: bool) -> Result<(), String> {
    let mut index = ProjectIndex::new("in-memory");
    index.set_file("main.swift", source);
    let count = index.previews_in("main.swift").count().min(MAX_PREVIEWS);
    for n in 0..count {
        // Previews alternate the scheme; every third one is laid out at an accessibility
        // size, every fourth one in landscape, every fifth one right to left in Arabic and
        // every other one with the iOS 26 (Liquid Glass) theme.
        let options = RenderOptions {
            device: if n % 4 == 3 {
                swiftpeek_devices::IPHONE_SE_3.oriented(swiftpeek_devices::Orientation::Landscape)
            } else {
                &swiftpeek_devices::IPHONE_SE_3
            },
            scheme: if n % 2 == 0 {
                Scheme::Light
            } else {
                Scheme::Dark
            },
            chrome: false,
            dynamic_type: if n % 3 == 2 {
                crate::DynamicTypeSize::Accessibility3
            } else {
                crate::DynamicTypeSize::Large
            },
            locale: if n % 5 == 4 {
                crate::locale::by_id("ar").unwrap_or(&crate::locale::EN_US)
            } else {
                &crate::locale::EN_US
            },
            right_to_left: n % 5 == 4,
            ios: Some(if n % 2 == 1 { 26 } else { 18 }),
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
            // The same interaction (taps, typing, back, drag, fling, time) on both sessions
            // never panics and gives the same pixels.
            let tappable: Vec<String> = r
                .tree
                .nodes
                .iter()
                .filter(|n| n.tappable)
                .map(|n| n.id.clone())
                .take(8)
                .collect();
            let mid = swiftpeek_layout::Point::new(187.0, 400.0);
            let mut last = Vec::new();
            for s in [&mut session, &mut again] {
                for id in &tappable {
                    let _ = s.tap(id);
                    let _ = s.type_text(None, "fuzz é\n", false, false);
                    let _ = s.key(crate::Key::Backspace);
                    let _ = s.render();
                }
                let _ = s.tap_at(mid);
                let _ = s.drag(mid, swiftpeek_layout::Point::new(187.0, 200.0));
                let _ = s.fling(mid, 0.0, 2000.0);
                s.advance(500.0);
                let _ = s.key(crate::Key::Return);
                let _ = s.navigate_back();
                s.settle();
                last.push(s.render().frame);
            }
            if last.first() != last.get(1) {
                return Err(format!(
                    "preview {n}: the same interaction gave different pixels"
                ));
            }
        }
    }
    Ok(())
}
