//! SwiftUI runtime semantics: view graph and identity, state, environment, events — and the
//! headless pipeline that turns an evaluated preview into a laid-out view tree, a display list
//! and a frame (ARCHITECTURE §4.5–4.8, ADR-0008).
//!
//! A [`Session`] owns the interpreter of one preview. [`Session::render`] rebuilds the view tree
//! from the preview value (user views through their `body`, `@State` kept by structural
//! identity), lays it out on the device screen, paints it and rasterizes it; [`Session::tap`]
//! runs a button action or flips a toggle, after which the next render shows the new state.
//!
//! The interpreter is `!Send` and deeply recursive: create and use a session on a thread with
//! [`swiftpeek_interp::on_large_stack`].

#![forbid(unsafe_code)]

mod assets;
mod build;
pub mod check;
mod chrome;
mod json;
mod paint;
mod style;
mod tree;
mod views;

#[cfg(test)]
mod tests;

use std::rc::Rc;

use swiftpeek_devices::DeviceProfile;
use swiftpeek_index::{Diagnostic, ProjectIndex};
use swiftpeek_interp::{Config, Interp, Program, Value};
use swiftpeek_layout::{Kind, Point, Rect, Screen, Size};
use swiftpeek_render::{Color, DisplayList, Frame};
use swiftpeek_text::TextSystem;

pub use crate::assets::Assets;
pub use crate::build::StateStore;
pub use crate::json::ui_tree;
pub use crate::style::{Scheme, system_color};
pub use crate::tree::{
    Draw, Fill, NodeId, ShapeKind, TextDraw, UnitPoint, ViewNode, ViewTree, num,
};

/// Name of this crate, used by `swiftpeek --version --verbose` and diagnostics.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Most `GeometryReader` resolution rounds (each needs a layout pass).
const MAX_GEOMETRY_ROUNDS: usize = 4;

/// How to render.
#[derive(Debug, Clone, Copy)]
pub struct RenderOptions {
    /// Device profile.
    pub device: &'static DeviceProfile,
    /// Color scheme.
    pub scheme: Scheme,
    /// Draw the status bar, Dynamic Island and home indicator.
    pub chrome: bool,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            device: swiftpeek_devices::default_device(),
            scheme: Scheme::Light,
            chrome: true,
        }
    }
}

/// The result of a render.
#[derive(Debug, Clone)]
pub struct Rendered {
    /// The view tree.
    pub tree: ViewTree,
    /// Absolute frame of every node of [`Self::tree`], in points.
    pub frames: Vec<Rect>,
    /// The display list.
    pub list: DisplayList,
    /// The rasterized frame at the device scale.
    pub frame: Frame,
    /// Interpreter and runtime diagnostics.
    pub diagnostics: Vec<Diagnostic>,
}

impl Rendered {
    /// Indented text dump of the tree with frames (layout snapshots).
    #[must_use]
    pub fn layout_dump(&self) -> String {
        self.tree.dump(Some(&self.frames))
    }

    /// The UI tree as JSON.
    #[must_use]
    pub fn ui_tree_json(&self, options: &RenderOptions) -> String {
        ui_tree(
            &self.tree,
            &self.frames,
            options.device.id,
            options.scheme.as_str(),
        )
    }

    /// The deepest tappable node containing `p` (points), if any.
    #[must_use]
    pub fn hit_test(&self, p: Point) -> Option<&ViewNode> {
        let mut best: Option<&ViewNode> = None;
        for (i, n) in self.tree.nodes.iter().enumerate() {
            let Some(f) = self.frames.get(i) else {
                continue;
            };
            if n.tappable && p.x >= f.x && p.y >= f.y && p.x < f.max_x() && p.y < f.max_y() {
                // Nodes are pushed children first, so a later hit is an ancestor; keep the
                // first (innermost) one.
                if best.is_none() {
                    best = Some(n);
                }
            }
        }
        best
    }
}

/// An interactive preview: the interpreter, the preview value and the view state.
#[allow(missing_debug_implementations)] // `Interp` holds closures and environments.
pub struct Session {
    interp: Interp,
    root: Value,
    store: StateStore,
    assets: Assets,
    options: RenderOptions,
    text: TextSystem,
    actions: std::collections::BTreeMap<String, Value>,
    toggles: std::collections::BTreeMap<String, Value>,
}

impl Session {
    /// Evaluates preview `n` of file `key` of `index`; `None` if there is no such preview.
    #[must_use]
    pub fn open(
        index: &ProjectIndex,
        key: &str,
        n: usize,
        options: RenderOptions,
        assets: Assets,
    ) -> Option<Self> {
        Self::open_with(index, key, n, options, assets, Config::default())
    }

    /// [`Self::open`] with an interpreter configuration (limits, date, locale); its color
    /// scheme is replaced by the one of `options`.
    #[must_use]
    pub fn open_with(
        index: &ProjectIndex,
        key: &str,
        n: usize,
        options: RenderOptions,
        assets: Assets,
        config: Config,
    ) -> Option<Self> {
        let preview = index.previews_in(key).nth(n)?.preview.clone();
        let program = Rc::new(Program::from_index(index));
        let file = program.file_id(key)?;
        let config = Config {
            color_scheme: options.scheme.as_str().to_owned(),
            ..config
        };
        let mut interp = Interp::new(program, config);
        let root = interp.eval_preview(file, &preview);
        Some(Self {
            interp,
            root,
            store: StateStore::new(),
            assets,
            options,
            text: TextSystem::new(),
            actions: std::collections::BTreeMap::new(),
            toggles: std::collections::BTreeMap::new(),
        })
    }

    /// The render options.
    #[must_use]
    pub fn options(&self) -> &RenderOptions {
        &self.options
    }

    /// Text printed by the program so far.
    #[must_use]
    pub fn output(&self) -> &str {
        self.interp.output()
    }

    fn screen(&self) -> Screen {
        let d = self.options.device;
        let safe = d.safe_rect_portrait();
        Screen {
            size: Size::new(d.screen.width, d.screen.height),
            safe_area: Rect::new(safe.x, safe.y, safe.width, safe.height),
            scale: f32::from(d.scale),
        }
    }

    /// Builds, lays out, paints and rasterizes the current state.
    pub fn render(&mut self) -> Rendered {
        self.interp.refuel();
        let screen = self.screen();
        let scheme = self.options.scheme;
        let mut builder = build::Builder::new(
            &mut self.interp,
            &mut self.store,
            &self.assets,
            screen.scale,
        );
        let env = build::Env::new(scheme);
        let nodes = builder.build(&self.root, &env, "0");
        let root = match builder.vstack_or_single("root", nodes).first() {
            Some(&r) => r,
            None => builder.container("root", "EmptyView", Kind::Leaf, Vec::new()),
        };
        builder.tree.root = Some(root);
        let mut frames = laid_out(&builder.tree, root, &screen, &mut self.text);
        for _ in 0..MAX_GEOMETRY_ROUNDS {
            let pending = std::mem::take(&mut builder.deferred);
            if pending.is_empty() {
                break;
            }
            for d in pending {
                let size = frames.get(d.node).map_or(Size::ZERO, Rect::size);
                let proxy = geometry_proxy(size);
                let content = builder.interp.call_closure(&d.content, vec![proxy]);
                let kids = builder.build(&content, &d.env, &d.path);
                if let Some(n) = builder.tree.nodes.get_mut(d.node) {
                    n.children = kids;
                }
            }
            frames = laid_out(&builder.tree, root, &screen, &mut self.text);
        }
        builder.prune_state();
        let tree = std::mem::take(&mut builder.tree);
        let mut diagnostics = std::mem::take(&mut builder.diags);
        self.actions = std::mem::take(&mut builder.actions);
        self.toggles = std::mem::take(&mut builder.toggles);
        drop(builder);

        let mut painter = paint::Painter {
            tree: &tree,
            frames: &frames,
            text: &mut self.text,
            scale: screen.scale,
            items: Vec::new(),
            unmapped_symbols: Vec::new(),
        };
        painter.paint(root, 0);
        let mut items = painter.items;
        let unmapped = painter.unmapped_symbols;
        if self.options.chrome {
            chrome::draw(self.options.device, scheme, &mut self.text, &mut items);
        }
        let list = DisplayList {
            size: screen.size,
            background: system_color("systemBackground", scheme).unwrap_or(Color::WHITE),
            items,
        };
        let frame = swiftpeek_render::rasterize(&list, screen.scale);

        let mut all = self.interp.diagnostics();
        all.append(&mut diagnostics);
        for name in unmapped {
            all.push(Diagnostic {
                code: "symbol.unmapped",
                severity: swiftpeek_index::Severity::Info,
                category: swiftpeek_index::Category::Asset,
                message: format!(
                    "SF Symbol `{name}` has no open-source equivalent yet (Stage 5); a neutral glyph is drawn."
                ),
                file: String::new(),
                range: None,
                hint: None,
            });
        }
        Rendered {
            tree,
            frames,
            list,
            frame,
            diagnostics: all,
        }
    }

    /// Taps the node with identity `id` (from the last render): runs its button action or
    /// flips its toggle. `false` if nothing there reacts to a tap.
    pub fn tap(&mut self, id: &str) -> bool {
        self.interp.refuel();
        if let Some(action) = self.actions.get(id).cloned() {
            let _ = self.interp.call_closure(&action, Vec::new());
            return true;
        }
        if let Some(binding) = self.toggles.get(id).cloned() {
            let on = matches!(self.interp.read_binding(&binding), Value::Bool(true));
            return self.interp.write_binding(&binding, Value::Bool(!on));
        }
        false
    }
}

fn laid_out(tree: &ViewTree, root: NodeId, screen: &Screen, text: &mut TextSystem) -> Vec<Rect> {
    let ltree = paint::layout_tree(tree);
    let mut m = paint::Measurer {
        tree,
        text,
        scale: screen.scale,
    };
    swiftpeek_layout::layout(&ltree, root, screen, &mut m)
}

/// A `GeometryProxy` whose `size` is `size`.
fn geometry_proxy(size: Size) -> Value {
    let cg = Value::native(
        "CGSize",
        "init",
        None,
        vec![
            (Rc::from("width"), Value::Double(f64::from(size.width))),
            (Rc::from("height"), Value::Double(f64::from(size.height))),
        ],
    );
    Value::native("GeometryProxy", "init", None, vec![(Rc::from("size"), cg)])
}

/// Evaluates and renders preview `n` of `key` once (on the current thread; use a large stack).
#[must_use]
pub fn render_preview(
    index: &ProjectIndex,
    key: &str,
    n: usize,
    options: RenderOptions,
    assets: Assets,
) -> Option<Rendered> {
    Session::open(index, key, n, options, assets).map(|mut s| s.render())
}
