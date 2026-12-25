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

mod animate;
mod assets;
mod bars;
pub mod bezel;
mod boolean;
mod build;
mod canvas;
mod chart;
mod chart_plan;
mod chassis;
pub mod check;
mod chrome;
mod compose;
mod controls;
mod direction;
mod drag;
mod effects;
mod gesture;
mod glass;
mod interact;
mod json;
mod list;
mod mesh;
mod paint;
mod preferences;
mod present;
mod rich;
mod screens;
mod scrolling;
mod shadows;
mod shapes;
mod style;
mod styles;
mod theme;
mod tree;
mod views;
pub mod visible;
mod widget;

#[cfg(test)]
mod direction_tests;
#[cfg(test)]
mod environment_tests;
#[cfg(test)]
mod languages_tests;
#[cfg(test)]
mod project_tests;
#[cfg(test)]
mod target_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod theme_tests;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

use swiftpeek_devices::DeviceProfile;
use swiftpeek_index::{Diagnostic, PreviewSource, ProjectIndex};
pub use swiftpeek_interp::locale::{self, Locale};
use swiftpeek_interp::value::List;
use swiftpeek_interp::{Config, HostRequest, Interp, Program, Value};
use swiftpeek_layout::{Kind, Point, Rect, Screen, Size};
use swiftpeek_render::{Color, DisplayList, Frame};
pub use swiftpeek_text::DynamicTypeSize;
use swiftpeek_text::{FallbackFonts, Language, TextSystem};

use crate::interact::{
    Action, Dest, Field, Momentum, NavEntry, Registered, Scope, ScreenSource, Transition,
    TransitionKind, UiState,
};

pub use crate::assets::{AssetColor, Assets, ImageAsset, Picture, ScanStats, symbol_name};
pub use crate::build::StateStore;
pub use crate::interact::Key;
pub use crate::json::ui_tree;
pub use crate::screens::{Screen as PreviewScreen, screens};
pub use crate::style::{Scheme, system_color, system_color_for};
pub use crate::tree::{
    ChartDraw, ChartMark, ChartValue, Draw, Fill, ImageDraw, MarkKind, MarkSize, NodeId, PathShape,
    ShapeKind, SourceLoc, TextDraw, TextRun, UnitPoint, ViewNode, ViewTree, num,
};

/// Name of this crate, used by `swiftpeek --version --verbose` and diagnostics.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// How to render.
#[derive(Debug, Clone, Copy)]
pub struct RenderOptions {
    /// Device profile.
    pub device: &'static DeviceProfile,
    /// Color scheme.
    pub scheme: Scheme,
    /// Draw the status bar, Dynamic Island and home indicator.
    pub chrome: bool,
    /// The Dynamic Type size (`@Environment(\.dynamicTypeSize)`, text styles, symbols).
    pub dynamic_type: DynamicTypeSize,
    /// The locale numbers and dates are formatted in (`@Environment(\.locale)`).
    pub locale: &'static Locale,
    /// The layout direction is right to left (`@Environment(\.layoutDirection)`): the
    /// screen, its bars and controls are mirrored (ADR-0021). [`Locale::rtl`] by default.
    pub right_to_left: bool,
    /// The iOS major whose chrome theme is drawn (18 or 26, ADR-0022); `None` takes the
    /// device's [`DeviceProfile::ios`].
    pub ios: Option<u8>,
}

impl RenderOptions {
    /// The iOS major whose look is drawn: [`Self::ios`] or the device's.
    #[must_use]
    pub fn ios_major(&self) -> u8 {
        self.ios.unwrap_or(self.device.ios)
    }
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            device: swiftpeek_devices::default_device(),
            scheme: Scheme::Light,
            chrome: true,
            dynamic_type: DynamicTypeSize::Large,
            locale: &locale::EN_US,
            right_to_left: false,
            ios: None,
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
    /// The rasterized frame at the device scale (empty when the session's rasterization is
    /// off, see [`Session::set_rasterize`]).
    pub frame: Frame,
    /// Interpreter and runtime diagnostics.
    pub diagnostics: Vec<Diagnostic>,
    /// The safe area of the screen, in points.
    pub safe_area: Rect,
    /// Text nodes drawn truncated with "…" (a `lineLimit`, or a frame too short for the
    /// paragraph), in painting order.
    pub truncated: Vec<NodeId>,
    /// Number of items of [`Self::list`] drawn by the app; the rest is the system chrome
    /// (status bar, Dynamic Island, home indicator).
    pub content_len: usize,
}

impl Rendered {
    /// The frame of the text caret of the focused field (points), when one is shown.
    #[must_use]
    pub fn caret(&self) -> Option<Rect> {
        self.tree
            .nodes
            .iter()
            .zip(&self.frames)
            .find(|(n, _)| n.name == "Caret")
            .map(|(_, f)| *f)
    }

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

    /// The tappable node that receives a tap at `p` (points), if any: hidden views, clipped
    /// content outside its clip and controls covered by opaque content never receive it.
    #[must_use]
    pub fn hit_test(&self, p: Point) -> Option<&ViewNode> {
        interact::hit_test(&self.tree, &self.frames, p).and_then(|id| self.tree.get(id))
    }

    /// The part of each node's frame that can be seen: its frame cut by the clips of its
    /// ancestors (`.clipped()`, `clipShape`, scroll views and lists) and by the screen; `None`
    /// for hidden nodes, nodes clipped away entirely and nodes not reachable from the root.
    #[must_use]
    pub fn visible_frames(&self) -> Vec<Option<Rect>> {
        self.visible_frames_by(visible::Clips::ALL)
    }

    /// [`Self::visible_frames`] with only some kinds of clips applied.
    #[must_use]
    pub fn visible_frames_by(&self, clips: visible::Clips) -> Vec<Option<Rect>> {
        visible::frames(
            &self.tree,
            &self.frames,
            self.list.size,
            self.safe_area.max_y(),
            clips,
        )
    }

    /// The nodes on screen (reachable from the root, not hidden), in tree order.
    #[must_use]
    pub fn visible(&self) -> Vec<NodeId> {
        interact::visible(&self.tree)
    }

    /// Finds a node on screen: `#ident` (or a bare identifier) matches an
    /// `accessibilityIdentifier`, then a node identity, then the text a node draws (exact,
    /// then the first visible text containing it), then an SF Symbol name, then a node name
    /// (`BackButton`).
    #[must_use]
    pub fn find(&self, locator: &str) -> Option<NodeId> {
        find_node(&self.tree, locator)
    }

    /// The text drawn by node `id` and its visible descendants, joined by spaces.
    #[must_use]
    pub fn text_of(&self, id: NodeId) -> String {
        let mut out: Vec<&str> = Vec::new();
        let mut stack = vec![(id, 0usize)];
        while let Some((i, depth)) = stack.pop() {
            let Some(n) = self.tree.get(i) else { continue };
            if depth > 400 || matches!(n.draw, Draw::Hidden) {
                continue;
            }
            if let Draw::Text(t) = &n.draw {
                out.push(&t.text);
            }
            for &c in n.children.iter().rev() {
                stack.push((c, depth + 1));
            }
        }
        out.join(" ")
    }

    /// The text of the node found by `locator` ([`Self::find`]).
    #[must_use]
    pub fn text(&self, locator: &str) -> Option<String> {
        self.find(locator).map(|i| self.text_of(i))
    }

    /// Property `key` of the node found by `locator` (as shown in snapshots).
    #[must_use]
    pub fn prop(&self, locator: &str, key: &str) -> Option<String> {
        let n = self.tree.get(self.find(locator)?)?;
        n.props
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    }

    /// The absolute frame of the node found by `locator`.
    #[must_use]
    pub fn frame_of(&self, locator: &str) -> Option<Rect> {
        self.find(locator).and_then(|i| self.frames.get(i).copied())
    }

    /// `true` if some visible node draws exactly `text`.
    #[must_use]
    pub fn shows_text(&self, text: &str) -> bool {
        self.visible().into_iter().any(|i| {
            self.tree
                .get(i)
                .is_some_and(|n| matches!(&n.draw, Draw::Text(t) if t.text == text))
        })
    }
}

/// Property of an icon whose label has a title that is not drawn (`.labelStyle(.iconOnly)`, a
/// bar button).
pub const HIDDEN_TITLE: &str = "title";

/// The title recorded on an icon under [`HIDDEN_TITLE`].
#[must_use]
pub fn hidden_title(n: &ViewNode) -> Option<&str> {
    if !matches!(n.draw, Draw::Symbol { .. } | Draw::Image { .. }) {
        return None;
    }
    let (_, v) = n.props.iter().find(|(k, _)| k == HIDDEN_TITLE)?;
    Some(v.trim_matches('"'))
}

/// Finds a node of `tree` on screen (see [`Rendered::find`]).
fn find_node(tree: &ViewTree, locator: &str) -> Option<NodeId> {
    let visible = interact::visible(tree);
    let key = locator.strip_prefix('#').unwrap_or(locator);
    let by = |f: &dyn Fn(&ViewNode) -> bool| {
        visible
            .iter()
            .copied()
            .find(|&i| tree.get(i).is_some_and(f))
    };
    if let Some(i) = by(&|n| n.identifier.as_deref() == Some(key)) {
        return Some(i);
    }
    if locator.starts_with('#') {
        return None;
    }
    by(&|n| n.id == locator)
        .or_else(|| by(&|n| matches!(&n.draw, Draw::Text(t) if t.text == locator)))
        .or_else(|| by(&|n| hidden_title(n) == Some(locator)))
        .or_else(|| by(&|n| matches!(&n.draw, Draw::Text(t) if t.text.contains(locator))))
        .or_else(|| by(&|n| matches!(&n.draw, Draw::Symbol { name, .. } if name == locator)))
        .or_else(|| by(&|n| n.name == locator))
}

/// Most build rounds of one render: `onAppear`, `task` and `onChange` can change state,
/// which is shown by building again.
const MAX_SETTLE_ROUNDS: usize = 6;
/// Virtual time a `task` or deferred job may sleep before it is cancelled (seconds).
pub(crate) const TASK_HORIZON: f64 = 10.0;
/// Most deferred jobs run by one step of the clock.
const MAX_JOBS_PER_STEP: usize = 1000;
/// Most momentum frames simulated by [`Session::settle`] (10 s).
const MAX_SETTLE_FRAMES: usize = 600;

/// A presentation of the last render (closing it writes its binding).
#[derive(Debug, Clone)]
struct PresentedInfo {
    key: String,
    kind: present::PresentKind,
    binding: Option<Value>,
    on_dismiss: Option<Value>,
    scope: Scope,
}

/// What one build produced besides the tree.
struct Effects {
    appear: Vec<build::AppearEvent>,
    disappear: Vec<(String, Value, Scope)>,
    changes: Vec<build::ChangeEvent>,
    receivers: Vec<build::ReceiveEvent>,
}

/// One build: the tree, its frames, the builder's diagnostics and effects.
type Build = (ViewTree, Vec<Rect>, Vec<Diagnostic>, Effects);

/// An interactive preview: the interpreter, the preview value and the view state. Taps,
/// drags, typing and keys change the state; [`Self::render`] shows it. Time is virtual:
/// [`Self::advance`] moves it (tasks, `asyncAfter`, scroll momentum, transitions).
#[allow(missing_debug_implementations)] // `Interp` holds closures and environments.
pub struct Session {
    interp: Interp,
    root: Value,
    /// The preview and its file (re-evaluated by [`Self::reset_state`]).
    preview: swiftpeek_index::Preview,
    /// The screen shown, when the preview gives several.
    view: usize,
    file: swiftpeek_interp::FileId,
    store: StateStore,
    assets: Assets,
    options: RenderOptions,
    text: TextSystem,
    ui: UiState,
    actions: BTreeMap<String, Registered>,
    /// Gestures of the last render by node identity.
    gestures: gesture::Gestures,
    /// `refreshable` actions of the last render by the identity of the node they wrap.
    refreshables: BTreeMap<String, (Value, Scope)>,
    /// `preferredColorScheme` of the last render.
    preferred: Option<Scheme>,
    /// The system chrome the program hides.
    hidden_chrome: chrome::Hidden,
    /// The finger on the screen, between `touch_begin` and `touch_end`.
    touch: Option<gesture::Touch>,
    /// Drag sources and drop targets of the last render.
    drags: drag::Drags,
    /// The view a finger lifted.
    dragging: Option<drag::Dragging>,
    /// Scroll views of the last render, with where they can stop.
    scrolls: scrolling::Scrolls,
    fields: BTreeMap<String, Field>,
    presented: Vec<PresentedInfo>,
    /// Tree and frames of the last render (taps by point and by locator).
    last: Option<(ViewTree, Vec<Rect>)>,
    animations: bool,
    opened_urls: Vec<String>,
    /// Rasterize in [`Self::render`] (off for clients that rasterize the display list
    /// themselves, at their own scale).
    rasterize: bool,
}

/// What the program reads from `@Environment` about the device and the text size: the
/// Dynamic Type size and the size classes (iPhones are compact wide, except the large phones
/// in landscape, and compact tall in landscape).
fn sync_environment(interp: &mut Interp, options: &RenderOptions) {
    let dt = options.dynamic_type;
    interp.set_dynamic_type(dt.as_str(), dt.uikit_name());
    interp.set_locale(options.locale, options.right_to_left);
    let d = options.device;
    let horizontal = if d.is_landscape() && d.screen.width >= LARGE_PHONE_LANDSCAPE_WIDTH {
        "regular"
    } else {
        "compact"
    };
    let vertical = if d.is_landscape() {
        "compact"
    } else {
        "regular"
    };
    interp.set_size_classes(horizontal, vertical);
    interp.set_screen(
        f64::from(d.screen.width),
        f64::from(d.screen.height),
        f64::from(d.scale),
    );
}

/// Landscape width from which an iPhone has a regular horizontal size class (the Plus / Max
/// phones, 896 pt and wider; the 874 pt Pro phones stay compact).
const LARGE_PHONE_LANDSCAPE_WIDTH: f32 = 896.0;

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

    /// The value of preview `n` of the index, before anything is laid out.
    fn evaluate(
        index: &ProjectIndex,
        key: &str,
        n: usize,
        assets: &Assets,
    ) -> Option<(Interp, Value)> {
        let preview = index.previews_in(key).nth(n)?.preview;
        let program = Rc::new(Program::from_index(index));
        let file = program.file_id(key)?;
        let mut interp = Interp::new(program, Config::default());
        interp.set_asset_symbols(assets.symbols());
        interp.set_resource_reader(assets.resource_reader());
        let root = interp.eval_preview(file, preview);
        Some((interp, root))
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
        let previews = || index.previews_in(key).map(|p| p.preview);
        // A `PreviewProvider` may give several screens.
        let several = previews().any(|p| matches!(p.source, PreviewSource::Provider { .. }));
        let (n, view) = if several {
            let screen = screens(index, key, &assets).into_iter().nth(n)?;
            (screen.preview, screen.view)
        } else {
            (n, 0)
        };
        let preview = previews().nth(n)?.clone();
        let program = Rc::new(Program::from_index(index));
        let file = program.file_id(key)?;
        let config = Config {
            color_scheme: options.scheme.as_str().to_owned(),
            ..config
        };
        let mut interp = Interp::new(program, config);
        sync_environment(&mut interp, &options);
        interp.set_asset_symbols(assets.symbols());
        interp.set_resource_reader(assets.resource_reader());
        interp.set_style_reader(style::style_reader(assets.clone(), options.ios_major()));
        let mut text = TextSystem::new();
        text.set_project_fonts(assets.fonts());
        text.set_language(Language::of_locale(options.locale.id));
        let root = interp.eval_preview(file, &preview);
        let root = screens::pick(&mut interp, &preview, root, view);
        Some(Self {
            interp,
            root,
            preview,
            view,
            file,
            store: StateStore::new(),
            assets,
            options,
            text,
            ui: UiState::default(),
            actions: BTreeMap::new(),
            gestures: BTreeMap::new(),
            refreshables: BTreeMap::new(),
            preferred: None,
            hidden_chrome: chrome::Hidden::default(),
            touch: None,
            drags: drag::Drags::default(),
            dragging: None,
            scrolls: BTreeMap::new(),
            fields: BTreeMap::new(),
            presented: Vec::new(),
            last: None,
            animations: false,
            opened_urls: Vec::new(),
            rasterize: true,
        })
    }

    /// Whether [`Self::render`] rasterizes the display list into [`Rendered::frame`] (on by
    /// default). The engine turns it off: it rasterizes only for screenshots and the window,
    /// at their scale, instead of a full device-scale frame after every action.
    pub fn set_rasterize(&mut self, on: bool) {
        self.rasterize = on;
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

    /// Switches the color scheme (also what `@Environment(\.colorScheme)` reads); state is
    /// kept.
    pub fn set_scheme(&mut self, scheme: Scheme) {
        self.options.scheme = scheme;
        self.preferred = None;
        self.interp.set_color_scheme(scheme.as_str());
    }

    /// Switches the device profile (or its orientation: landscape profiles are
    /// `swiftpeek_devices::ALL_LANDSCAPE`); state is kept (scroll offsets are clamped to the
    /// new layout at the next render).
    pub fn set_device(&mut self, device: &'static DeviceProfile) {
        self.options.device = device;
        sync_environment(&mut self.interp, &self.options);
    }

    /// Switches the Dynamic Type size (also what `@Environment(\.dynamicTypeSize)` reads);
    /// state is kept.
    pub fn set_dynamic_type(&mut self, size: DynamicTypeSize) {
        self.options.dynamic_type = size;
        sync_environment(&mut self.interp, &self.options);
    }

    /// Changes the locale and the layout direction (ADR-0021); view state is kept.
    pub fn set_locale(&mut self, locale: &'static Locale, right_to_left: bool) {
        self.options.locale = locale;
        self.options.right_to_left = right_to_left;
        self.text.set_language(Language::of_locale(locale.id));
        sync_environment(&mut self.interp, &self.options);
    }

    /// Takes the characters the bundled fonts do not have from `fonts`, instead of the fonts the
    /// program installed for the whole process (tests: fonts made for them).
    pub fn set_fallback_fonts(&mut self, fonts: Arc<dyn FallbackFonts>) {
        let mut text = TextSystem::with_fallback(fonts);
        text.set_project_fonts(self.assets.fonts());
        text.set_language(Language::of_locale(self.options.locale.id));
        self.text = text;
    }

    /// Switches the iOS look (`None`: the device's, ADR-0022); state is kept.
    pub fn set_ios(&mut self, ios: Option<u8>) {
        self.options.ios = ios;
    }

    /// `true` when nothing is pending: no deferred work queued, no flung scroll view moving,
    /// no transition running. [`Self::settle`] makes a session idle unless the program keeps
    /// scheduling work (a repeating timer).
    #[must_use]
    pub fn is_idle(&self) -> bool {
        !self.interp.has_jobs()
            && self.ui.momentum.is_empty()
            && self.ui.transition.is_none()
            && (self.touch.is_some() || self.ui.scroll.moving.is_empty())
    }

    /// Turns screen transitions on or off (off by default: every change shows at once).
    pub fn set_animations(&mut self, on: bool) {
        self.animations = on;
        if !on {
            self.ui.transition = None;
        }
    }

    /// Forgets all view state (`@State`, navigation, focus, scroll offsets…), as a fresh
    /// launch of the preview would.
    pub fn reset_state(&mut self) {
        // The root view's state cells live in the evaluated preview value: evaluate it again.
        self.interp.refuel();
        let root = self.interp.eval_preview(self.file, &self.preview);
        self.root = screens::pick(&mut self.interp, &self.preview, root, self.view);
        self.store.clear();
        self.ui = UiState::default();
        self.actions.clear();
        self.gestures.clear();
        self.refreshables.clear();
        self.touch = None;
        self.drags = drag::Drags::default();
        self.dragging = None;
        self.scrolls.clear();
        self.fields.clear();
        self.presented.clear();
        self.last = None;
    }

    /// Takes over the view state of `old`, the session of the previous version of the same
    /// preview (hot reload, ADR-0012). `@State` / `@StateObject` values are rebuilt against
    /// this session's program and restored by view identity when the property's initial value
    /// and the kind of value are unchanged; `@AppStorage`, tab selections, disclosure groups,
    /// scroll offsets, focus and carets are kept too. Navigation pushed by links and running
    /// tasks start fresh (they hold code of the old program); a `NavigationStack(path:)` or a
    /// sheet driven by `@State` comes back with that state. Call it before the first render;
    /// [`Self::adopted_state`] reports what was restored.
    pub fn adopt_state(&mut self, old: &Session) {
        let mut seed: BTreeMap<String, Vec<(Rc<str>, String, Value)>> = BTreeMap::new();
        for (path, cells) in &old.store {
            let Some(initials) = old.ui.initials.get(path) else {
                continue;
            };
            let mut entries = Vec::new();
            for (name, cell) in cells {
                let Some((_, initial)) = initials.iter().find(|(n, _)| n == name) else {
                    continue;
                };
                let value = cell.borrow().clone();
                match self.interp.port_value(&value) {
                    Some(v) => entries.push((Rc::clone(name), initial.clone(), v)),
                    None => self.ui.adopted.1 += 1,
                }
            }
            if !entries.is_empty() {
                seed.insert(path.clone(), entries);
            }
        }
        self.ui.seed = seed;
        for (key, cell) in &old.ui.app_storage {
            let value = cell.borrow().clone();
            if let Some(v) = self.interp.port_value(&value) {
                self.ui
                    .app_storage
                    .insert(key.clone(), Rc::new(RefCell::new(v)));
            }
        }
        self.ui.tabs = old.ui.tabs.clone();
        self.ui.expanded = old.ui.expanded.clone();
        self.ui.scroll_offsets = old.ui.scroll_offsets.clone();
        self.ui.focus = old.ui.focus.clone();
        self.ui.carets = old.ui.carets.clone();
        self.ui.appeared = old.ui.appeared.clone();
        self.ui.serial = old.ui.serial;
    }

    /// State cells restored by [`Self::adopt_state`] so far, and those that started fresh
    /// (changed initial value, changed type, or a value that cannot be moved).
    #[must_use]
    pub fn adopted_state(&self) -> (usize, usize) {
        self.ui.adopted
    }

    /// Identity of the focused text field, if any.
    #[must_use]
    pub fn focused(&self) -> Option<&str> {
        self.ui.focus.as_deref()
    }

    /// The editable field that node `id` of the last render edits (the node itself or the
    /// field its tap focuses).
    fn field_of(&self, id: &str) -> Option<&Field> {
        if let Some(f) = self.fields.get(id) {
            return Some(f);
        }
        match self.actions.get(id).map(|r| &r.action) {
            Some(Action::Focus(f)) => self.fields.get(f),
            _ => None,
        }
    }

    /// `true` if node `id` of the last render is (or focuses) an editable text field.
    #[must_use]
    pub fn is_field(&self, id: &str) -> bool {
        self.field_of(id).is_some()
    }

    /// The text of the field node `id` edits (`None` if it is not a text field).
    pub fn field_value(&mut self, id: &str) -> Option<String> {
        let field = self.field_of(id)?.clone();
        let edited = match self.actions.get(id).map(|r| &r.action) {
            Some(Action::Focus(f)) => f.clone(),
            _ => id.to_owned(),
        };
        Some(self.edited_text(&edited, &field))
    }

    /// URLs opened with `openURL` so far.
    #[must_use]
    pub fn opened_urls(&self) -> &[String] {
        &self.opened_urls
    }

    /// Virtual time since the session started, in milliseconds.
    #[must_use]
    pub fn clock_ms(&self) -> f64 {
        self.interp.clock() * 1000.0
    }

    fn screen(&self) -> Screen {
        let d = self.options.device;
        let safe = d.safe_rect();
        Screen {
            size: Size::new(d.screen.width, d.screen.height),
            safe_area: Rect::new(safe.x, safe.y, safe.width, safe.height),
            scale: f32::from(d.scale),
        }
    }

    /// Builds and lays out the current state; records actions, fields and presentations.
    fn build_once(&mut self, screen: &Screen) -> Build {
        self.build_in_scheme(screen, true)
    }

    /// The color scheme of the window: the one the program prefers, else the device's.
    fn window_scheme(&self) -> Scheme {
        self.preferred.unwrap_or(self.options.scheme)
    }

    /// [`Self::build_once`]; `first`: a `preferredColorScheme` that is not the window's yet
    /// changes it, and the screen is built again.
    fn build_in_scheme(&mut self, screen: &Screen, first: bool) -> Build {
        self.text.take_missing();
        let scheme = self.window_scheme();
        // A running transition: its eased progress, or its end.
        let now = self.clock_ms();
        let transition = self.ui.transition.as_ref().and_then(|t| {
            let e = interact::ease((now - t.start) / t.duration.max(1.0));
            (e < 1.0).then(|| (t.key.clone(), t.kind, e))
        });
        if transition.is_none() {
            self.ui.transition = None;
        }
        if let Some(root) = self.interp.refresh_preview() {
            self.root = root;
        }
        let mut builder = build::Builder::new(
            &mut self.interp,
            &mut self.store,
            &self.assets,
            &mut self.ui,
            *screen,
        );
        builder.transition = transition;
        builder.nav_bar_top = self.options.device.navigation_bar_top;
        builder.compact_height = self.options.device.is_landscape();
        builder.theme = theme::for_ios(self.options.ios_major());
        let mut env = build::Env::new(scheme);
        env.dynamic_type = self.options.dynamic_type;
        env.rtl = self.options.right_to_left;
        env.locale = self.options.locale;
        env.ios = self.options.ios_major();
        let nodes = builder.build(&self.root, &env, "0");
        let preferred = builder.preferred;
        if first && preferred != self.preferred {
            drop(builder);
            self.preferred = preferred;
            let scheme = self.window_scheme();
            self.interp.set_color_scheme(scheme.as_str());
            return self.build_in_scheme(screen, false);
        }
        self.hidden_chrome = builder.chrome;
        let root = match builder.vstack_or_single("root", nodes).first() {
            Some(&r) => r,
            None => builder.container("root", "EmptyView", Kind::Leaf, Vec::new()),
        };
        let root = builder.present_layers(root);
        if self.options.right_to_left
            && let Some(n) = builder.tree.nodes.get_mut(root)
            && n.rtl.is_none()
        {
            n.rtl = Some(true);
        }
        builder.tree.root = Some(root);
        let mut laid = laid_out(
            &builder.tree,
            root,
            screen,
            &mut self.text,
            (&mut *builder.interp, &builder.layouts),
        );
        let mut frames = std::mem::take(&mut laid.frames);
        for _ in 0..preferences::MAX_ROUNDS {
            if !builder.resolve_relative(&frames)
                && !builder.resolve_deferred(&frames, screen.safe_area)
                && !builder.place_annotations(&frames, &mut self.text, screen.scale)
            {
                break;
            }
            laid = laid_out(
                &builder.tree,
                root,
                screen,
                &mut self.text,
                (&mut *builder.interp, &builder.layouts),
            );
            frames = std::mem::take(&mut laid.frames);
        }
        // `matchedGeometryEffect(isSource: false)`: the size of the source, then its position.
        if !builder.matched.is_empty() {
            for round in 0..2 {
                if animate::match_geometry(&mut builder.tree, &frames, &builder.matched, round) {
                    laid = laid_out(
                        &builder.tree,
                        root,
                        screen,
                        &mut self.text,
                        (&mut *builder.interp, &builder.layouts),
                    );
                    frames = std::mem::take(&mut laid.frames);
                }
            }
            // The moved view's wrapper reports where it is drawn (identifiers sit on it).
            animate::report_moved(&builder.tree, &mut frames, &builder.matched);
        }
        // `ViewThatFits`: only the child that fits stays in the tree (the others are neither
        // drawn nor reported).
        for &(node, chosen) in &laid.choices {
            if let Some(n) = builder.tree.nodes.get_mut(node) {
                n.children.retain(|&c| c == chosen);
            }
        }
        builder.resolve_shapes(&frames);
        builder.draw_canvases(&frames, &mut self.text);
        builder.watch_preferences(&frames, screen.safe_area);
        self.scrolls = {
            let waits = !builder.ui.scroll.requests.is_empty();
            builder.measure_scrolls(&frames, waits)
        };
        if let Some(d) = &mut self.dragging {
            builder.drag_preview(d, &mut self.text);
        }
        builder.prune_state();
        let tree = std::mem::take(&mut builder.tree);
        let diagnostics = std::mem::take(&mut builder.diags);
        self.actions = std::mem::take(&mut builder.actions);
        self.gestures = std::mem::take(&mut builder.gestures);
        self.refreshables = std::mem::take(&mut builder.refreshables);
        self.drags = std::mem::take(&mut builder.drags);
        self.fields = std::mem::take(&mut builder.fields);
        self.presented = builder
            .presentations
            .iter()
            .map(|p| PresentedInfo {
                key: p.key.clone(),
                kind: p.kind,
                binding: p.binding.clone(),
                on_dismiss: p.on_dismiss.clone(),
                scope: p.scope.clone(),
            })
            .collect();
        let effects = Effects {
            appear: std::mem::take(&mut builder.appear),
            disappear: std::mem::take(&mut builder.disappear),
            changes: std::mem::take(&mut builder.changes),
            receivers: std::mem::take(&mut builder.receivers),
        };
        drop(builder);
        // The focused field went away: nothing is focused.
        if let Some(f) = &self.ui.focus
            && !self.fields.contains_key(f)
        {
            self.ui.focus = None;
        }
        let presented = &self.presented;
        self.ui
            .menus
            .retain(|m| presented.iter().any(|p| &p.key == m));
        (tree, frames, diagnostics, effects)
    }

    /// Runs what the last build asks for: `onAppear` / `task` of views that appeared,
    /// `onDisappear` of views that went away, `onChange` of values that changed, deferred
    /// work that is due. `true` if any user code ran (the state may have changed).
    #[allow(clippy::too_many_lines)]
    fn run_effects(&mut self, effects: Effects, new_sheets: bool) -> bool {
        let mut ran = new_sheets;
        // onAppear / task, once per appearance.
        let keys: BTreeSet<String> = effects.appear.iter().map(|e| e.key.clone()).collect();
        self.ui.appeared.retain(|k| keys.contains(k));
        for e in effects.appear {
            if self.ui.appeared.insert(e.key.clone()) {
                if e.task {
                    self.interp.run_task(&e.action, TASK_HORIZON);
                    self.handle_requests(&e.scope);
                } else {
                    self.call_in(&e.scope, &e.action, Vec::new());
                }
                ran = true;
            }
        }
        // onDisappear.
        let mut next = BTreeMap::new();
        for (k, a, s) in effects.disappear {
            next.insert(k, (a, s));
        }
        let old = std::mem::replace(&mut self.ui.disappear, next);
        for (k, (a, s)) in old {
            if !self.ui.disappear.contains_key(&k) {
                self.call_in(&s, &a, Vec::new());
                ran = true;
            }
        }
        // onChange.
        let keys: BTreeSet<String> = effects.changes.iter().map(|c| c.key.clone()).collect();
        self.ui.changes.retain(|k, _| keys.contains(k));
        for c in effects.changes {
            let desc = self.interp.describe_value(&c.value);
            let old = self
                .ui
                .changes
                .insert(c.key.clone(), (desc.clone(), c.value.clone()));
            let old_value = match old {
                Some((d, _)) if d == desc => continue,
                Some((_, v)) => v,
                None if c.initial => c.value.clone(),
                None => continue,
            };
            let args = match self.interp.closure_arity(&c.action) {
                _ if c.new_only => vec![c.value.clone()],
                Some(0) => Vec::new(),
                Some(1) => vec![c.value.clone()],
                _ => vec![old_value, c.value.clone()],
            };
            self.call_in(&c.scope, &c.action, args);
            ran = true;
        }
        ran |= self.run_receivers(&effects.receivers);
        // Work due now (`DispatchQueue.main.async`, a `Task {}` started by an action).
        ran |= self.run_due_jobs(self.interp.clock());
        ran
    }

    /// Subscribes the `onReceive(_:)` that appeared, cancels those that went away, and calls the
    /// actions with what was published since the last build.
    fn run_receivers(&mut self, receivers: &[build::ReceiveEvent]) -> bool {
        let keys: BTreeSet<&str> = receivers.iter().map(|r| r.key.as_str()).collect();
        let mut gone = Vec::new();
        self.ui.receivers.retain(|k, v| {
            let here = keys.contains(k.as_str());
            if !here {
                gone.push(v.clone());
            }
            here
        });
        for r in gone {
            self.interp.call_method(&r, "cancel", Vec::new());
        }
        for r in receivers {
            if !self.ui.receivers.contains_key(&r.key) {
                let v = self.interp.subscribe(&r.key, &r.publisher);
                self.ui.receivers.insert(r.key.clone(), v);
            }
        }
        let mut ran = false;
        for (key, value) in self.interp.take_received() {
            if let Some(r) = receivers.iter().find(|r| r.key == key) {
                self.call_in(&r.scope, &r.action, vec![value]);
                ran = true;
            }
        }
        ran
    }

    /// Runs the deferred jobs due at `t` (seconds) or earlier; `true` if any ran.
    fn run_due_jobs(&mut self, t: f64) -> bool {
        let mut ran = false;
        for _ in 0..MAX_JOBS_PER_STEP {
            let jobs = self.interp.take_due_jobs(t);
            if jobs.is_empty() {
                break;
            }
            for job in jobs {
                self.interp.advance_clock_to(job.due);
                self.interp.run_task(&job.work, TASK_HORIZON);
                self.handle_requests(&Scope::Root);
                ran = true;
            }
        }
        self.interp.advance_clock_to(t);
        ran
    }

    /// Builds, lays out, paints and rasterizes the current state (after running the
    /// `onAppear` / `task` / `onChange` effects it triggers).
    pub fn render(&mut self) -> Rendered {
        self.interp.refuel();
        let screen = self.screen();
        let sheets_before = self.sheet_keys();
        let modals_before = self.modal_keys();
        let focus_before = self.ui.focus.clone();
        let (mut tree, mut frames, mut diagnostics, mut effects) = self.build_once(&screen);
        for _ in 0..MAX_SETTLE_ROUNDS {
            let new_sheets = self.start_sheet_transitions(&sheets_before);
            let resigned = self.resign_under_new_modal(&modals_before, focus_before.as_deref());
            if !self.run_effects(effects, new_sheets || resigned) {
                self.update_scroll_limits(&tree, &frames);
                if !self.sync_scrolls() {
                    break;
                }
            }
            self.interp.refuel();
            (tree, frames, diagnostics, effects) = self.build_once(&screen);
        }
        self.update_scroll_limits(&tree, &frames);
        self.ui.anchors.clear();
        for i in interact::visible(&tree) {
            if let (Some(n), Some(f)) = (tree.get(i), frames.get(i)) {
                self.ui.anchors.insert(n.id.clone(), *f);
            }
        }
        let scheme = self.window_scheme();
        let mut items = Vec::new();
        let mut unmapped = Vec::new();
        let mut approximated = Vec::new();
        let mut truncated = Vec::new();
        if let Some(root) = tree.root {
            let mut painter = paint::Painter::new(&tree, &frames, &mut self.text, &screen);
            painter.paint(root, 0);
            truncated = painter.truncated;
            items = painter.items;
            unmapped = painter.unmapped_symbols;
            approximated = painter.approximated_symbols;
        }
        if let Some(d) = &self.dragging {
            items.extend(d.items());
        }
        let content_len = items.len();
        if self.options.chrome {
            chrome::draw(
                self.options.device,
                self.hidden_chrome,
                &mut self.text,
                &mut items,
            );
        }
        let list = DisplayList {
            size: screen.size,
            background: system_color("systemBackground", scheme).unwrap_or(Color::WHITE),
            items,
        };
        let frame = if self.rasterize {
            swiftpeek_render::rasterize(&list, screen.scale)
        } else {
            Frame {
                width: 0,
                height: 0,
                rgba: Vec::new(),
            }
        };

        let mut all = self.interp.diagnostics();
        all.append(&mut diagnostics);
        // Where a symbol is drawn: the program call of its first node.
        let symbol_site = |name: &str| {
            tree.nodes
                .iter()
                .find(|n| matches!(&n.draw, Draw::Symbol { name: s, .. } if s == name))
                .and_then(|n| n.source.as_ref())
                .map_or((String::new(), None), |s| (s.file.clone(), Some(s.range)))
        };
        for name in unmapped {
            let (file, range) = symbol_site(&name);
            all.push(Diagnostic {
                code: "symbol.unmapped",
                severity: swiftpeek_index::Severity::Info,
                category: swiftpeek_index::Category::Asset,
                message: format!(
                    "SF Symbol `{name}` has no open-source equivalent in SwiftPeek's mapping; a neutral glyph is drawn."
                ),
                file,
                range,
                hint: Some("See docs/symbols.md for the mapped names.".to_owned()),
            });
        }
        all.extend(missing_glyphs(&tree, &self.text.take_missing()));
        for (name, used) in approximated {
            let (file, range) = symbol_site(&name);
            all.push(Diagnostic {
                code: "symbol.approximated",
                severity: swiftpeek_index::Severity::Info,
                category: swiftpeek_index::Category::Asset,
                message: format!("SF Symbol `{name}` is not mapped; it is drawn as `{used}`."),
                file,
                range,
                hint: None,
            });
        }
        self.last = Some((tree.clone(), frames.clone()));
        Rendered {
            tree,
            frames,
            list,
            frame,
            diagnostics: all,
            safe_area: screen.safe_area,
            truncated,
            content_len,
        }
    }

    /// Keys of the sheets and covers of the last build.
    fn sheet_keys(&self) -> BTreeSet<String> {
        self.presented
            .iter()
            .filter(|p| {
                matches!(
                    p.kind,
                    present::PresentKind::Sheet | present::PresentKind::Cover
                )
            })
            .map(|p| p.key.clone())
            .collect()
    }

    /// Keys of the modal presentations (sheets, covers, alerts, dialogs) of the last build.
    fn modal_keys(&self) -> BTreeSet<String> {
        self.presented
            .iter()
            .filter(|p| !matches!(p.kind, present::PresentKind::Menu))
            .map(|p| p.key.clone())
            .collect()
    }

    /// A modal presentation that just appeared covers the focused field: like UIKit, the field
    /// resigns (keys and Escape then go to the sheet, alert or dialog, not to a hidden field).
    /// Only the field focused before this render resigns: it was focused before the modal
    /// existed, so it is never inside it (a field the modal's own effects focus keeps the
    /// focus). `true` if the focus moved (the tree is built again).
    fn resign_under_new_modal(&mut self, before: &BTreeSet<String>, focused: Option<&str>) -> bool {
        if focused.is_none()
            || self.ui.focus.as_deref() != focused
            || self.modal_keys().iter().all(|k| before.contains(k))
        {
            return false;
        }
        self.focus(None);
        true
    }

    /// Starts the slide-up transition of a sheet that just appeared (animations on); `true`
    /// if one started (the tree is built again to show its first frame).
    fn start_sheet_transitions(&mut self, before: &BTreeSet<String>) -> bool {
        if !self.animations || self.ui.transition.is_some() {
            return false;
        }
        let Some(key) = self.sheet_keys().into_iter().find(|k| !before.contains(k)) else {
            return false;
        };
        self.ui.transition = Some(Transition {
            kind: TransitionKind::Present,
            key,
            start: self.clock_ms(),
            duration: interact::SHEET_MS,
        });
        true
    }

    /// Records how far each scroll view of `tree` can scroll and clamps the stored offsets.
    fn update_scroll_limits(&mut self, tree: &ViewTree, frames: &[Rect]) {
        self.ui.scroll_limits.clear();
        self.ui.rtl_scrolls = direction::right_to_left_nodes(tree)
            .into_iter()
            .filter_map(|i| {
                tree.get(i)
                    .filter(|n| matches!(n.layout, Kind::Scroll { .. }))
                    .map(|n| n.id.clone())
            })
            .collect();
        for (i, node) in tree.nodes.iter().enumerate() {
            let Kind::Scroll {
                horizontal,
                vertical,
                ..
            } = node.layout
            else {
                continue;
            };
            let view = frames.get(i).map_or(Size::ZERO, Rect::size);
            let content = node
                .children
                .first()
                .and_then(|&c| frames.get(c))
                .map_or(Size::ZERO, Rect::size);
            let max_x = if horizontal {
                (content.width - view.width).max(0.0)
            } else {
                0.0
            };
            let max_y = if vertical {
                (content.height - view.height).max(0.0)
            } else {
                0.0
            };
            self.ui
                .scroll_limits
                .insert(node.id.clone(), (max_x, max_y));
        }
        let ui = &mut self.ui;
        let limits = &ui.scroll_limits;
        ui.scroll_offsets.retain(|id, _| limits.contains_key(id));
        ui.momentum.retain(|id, _| limits.contains_key(id));
        for (id, off) in &mut ui.scroll_offsets {
            if let Some(&(mx, my)) = limits.get(id) {
                off.0 = off.0.clamp(0.0, mx);
                off.1 = off.1.clamp(0.0, my);
            }
        }
    }

    /// Scrolls the scroll view (or list) with identity `id` (from the last render) by
    /// `(dx, dy)` points, clamped to its content. `false` if there is no such scroll view or
    /// it cannot move in that direction; the next [`Self::render`] shows the new offset.
    pub fn scroll(&mut self, id: &str, dx: f32, dy: f32) -> bool {
        let Some(&(mx, my)) = self.ui.scroll_limits.get(id) else {
            return false;
        };
        let dx = if dx.is_finite() { dx } else { 0.0 };
        // Right to left, the content is mirrored: its offset grows as it moves right.
        let dx = if self.ui.rtl_scrolls.contains(id) {
            -dx
        } else {
            dx
        };
        let dy = if dy.is_finite() { dy } else { 0.0 };
        let cur = self
            .ui
            .scroll_offsets
            .get(id)
            .copied()
            .unwrap_or((0.0, 0.0));
        let next = ((cur.0 + dx).clamp(0.0, mx), (cur.1 + dy).clamp(0.0, my));
        if next == cur || self.scroll_disabled(id) {
            return false;
        }
        self.ui.scroll_offsets.insert(id.to_owned(), next);
        self.note_scroll(id, cur);
        true
    }

    /// The current offset of the scroll view with identity `id`.
    #[must_use]
    pub fn scroll_offset(&self, id: &str) -> (f32, f32) {
        self.ui
            .scroll_offsets
            .get(id)
            .copied()
            .unwrap_or((0.0, 0.0))
    }

    /// The innermost scroll view of the last render under `p`.
    fn scroll_view_at(&self, p: Point) -> Option<String> {
        let (tree, frames) = self.last.as_ref()?;
        interact::visible(tree)
            .into_iter()
            .rev()
            .find(|&i| {
                tree.get(i)
                    .is_some_and(|n| matches!(n.layout, Kind::Scroll { .. }))
                    && frames.get(i).is_some_and(|f| {
                        p.x >= f.x && p.y >= f.y && p.x < f.max_x() && p.y < f.max_y()
                    })
            })
            .and_then(|i| tree.get(i).map(|n| n.id.clone()))
    }

    /// Drags a finger from `from` to `to` (points): scrolls the scroll view under `from`
    /// (stopping its momentum); a swipe from the leading edge of the screen goes back.
    /// `false` if nothing moved.
    pub fn drag(&mut self, from: Point, to: Point) -> bool {
        if let Some(id) = self.scroll_view_at(from) {
            self.ui.momentum.remove(&id);
            return self.scroll(&id, from.x - to.x, from.y - to.y);
        }
        // The back swipe starts at the leading edge: the right one right to left.
        let (edge, dx) = if self.options.right_to_left {
            (self.options.device.screen.width - from.x, from.x - to.x)
        } else {
            (from.x, to.x - from.x)
        };
        if edge < 20.0 && dx > 80.0 && (to.y - from.y).abs() < dx {
            return self.navigate_back();
        }
        false
    }

    /// Flings the scroll view under `at` with a velocity in points per second (positive `vy`
    /// moves the content up, as a finger moving up does); it decelerates as
    /// [`Self::advance`] moves the virtual clock. `false` if there is no scroll view there.
    pub fn fling(&mut self, at: Point, vx: f32, vy: f32) -> bool {
        let Some(id) = self.scroll_view_at(at) else {
            return false;
        };
        let vx = if vx.is_finite() { vx } else { 0.0 };
        let vy = if vy.is_finite() { vy } else { 0.0 };
        self.ui.momentum.insert(id, Momentum { vx, vy });
        true
    }

    /// Moves every flung scroll view by one frame of `dt` seconds.
    fn step_momentum(&mut self, dt: f32) {
        let ids: Vec<String> = self.ui.momentum.keys().cloned().collect();
        for id in ids {
            let Some(m) = self.ui.momentum.get(&id).copied() else {
                continue;
            };
            // A step too small to move (a partial frame) does not end the fling; reaching an
            // edge does.
            let tiny = (m.vx * dt).abs() < 0.01 && (m.vy * dt).abs() < 0.01;
            let moved = self.scroll(&id, m.vx * dt, m.vy * dt) || tiny;
            let next = Momentum {
                vx: m.vx * interact::MOMENTUM_DECAY,
                vy: m.vy * interact::MOMENTUM_DECAY,
            };
            if !moved || next.vx.hypot(next.vy) < interact::MOMENTUM_STOP {
                self.ui.momentum.remove(&id);
            } else {
                self.ui.momentum.insert(id, next);
            }
        }
    }

    /// Moves the virtual clock forward by `ms` milliseconds: deferred work that falls due
    /// runs, flung scroll views decelerate, transitions progress.
    pub fn advance(&mut self, ms: f64) {
        if !ms.is_finite() || ms <= 0.0 {
            return;
        }
        self.interp.refuel();
        let end = self.interp.clock() + ms / 1000.0;
        let frame = interact::FRAME_MS / 1000.0;
        let mut t = self.interp.clock();
        while end - t > 1e-9 {
            let next = (t + frame).min(end);
            self.run_due_jobs(next);
            for work in self.interp.step_ticks(next - t) {
                self.call_in(&Scope::Root, &work, Vec::new());
            }
            #[allow(clippy::cast_possible_truncation)]
            let dt = (next - t) as f32;
            self.step_momentum(dt);
            t = next;
        }
        self.interp.advance_clock_to(end);
    }

    /// Runs everything pending to completion: deferred work (the clock jumps to each due
    /// time), scroll momentum, transitions.
    pub fn settle(&mut self) {
        self.interp.refuel();
        #[allow(clippy::cast_possible_truncation)]
        let dt = (interact::FRAME_MS / 1000.0) as f32;
        for _ in 0..MAX_SETTLE_FRAMES {
            if self.ui.momentum.is_empty() {
                break;
            }
            self.step_momentum(dt);
        }
        self.ui.momentum.clear();
        if self.touch.is_none() {
            self.stop_scrolls(None);
        }
        for _ in 0..MAX_JOBS_PER_STEP {
            let Some(due) = self.interp.next_due() else {
                break;
            };
            self.run_due_jobs(due);
        }
        self.ui.transition = None;
    }

    /// Calls `f` with `args` for code registered in `scope`, then handles the requests it
    /// made (`dismiss()`, `openURL`).
    fn call_in(&mut self, scope: &Scope, f: &Value, args: Vec<Value>) {
        let _ = self.interp.call_closure(f, args);
        self.handle_requests(scope);
    }

    fn handle_requests(&mut self, scope: &Scope) {
        for r in self.interp.take_requests() {
            match r {
                HostRequest::Dismiss => {
                    self.dismiss(scope);
                }
                HostRequest::ScrollTo { id, anchor, reader } => {
                    #[allow(clippy::cast_possible_truncation)]
                    let anchor = anchor.map(|(x, y)| (x as f32, y as f32));
                    if self.ui.scroll.requests.len() < 100 {
                        self.ui.scroll.requests.push(scrolling::ScrollRequest {
                            id,
                            anchor,
                            reader,
                        });
                    }
                }
                HostRequest::OpenUrl(u) => {
                    if self.opened_urls.len() < 100 {
                        self.opened_urls.push(u);
                    }
                }
            }
        }
    }

    /// `dismiss()` for code registered in `scope`: closes its presentation or pops its
    /// screen.
    fn dismiss(&mut self, scope: &Scope) -> bool {
        match scope {
            Scope::Root => false,
            Scope::Screen { stack, depth } => {
                let stack = stack.clone();
                self.pop_to(&stack, depth.saturating_sub(1))
            }
            Scope::Presentation(key) => {
                let key = key.clone();
                self.close_presentation(&key)
            }
        }
    }

    /// Closes presentation `key`: a menu closes; a sheet, alert or dialog writes `false` /
    /// `nil` to its binding and runs its `onDismiss`.
    fn close_presentation(&mut self, key: &str) -> bool {
        if self.ui.menus.remove(key) {
            return true;
        }
        let Some(info) = self.presented.iter().find(|p| p.key == key).cloned() else {
            return false;
        };
        self.presented.retain(|p| p.key != key);
        if let Some(b) = &info.binding {
            let closed = match self.interp.read_binding(b) {
                Value::Bool(_) => Value::Bool(false),
                _ => Value::Nil,
            };
            self.interp.write_binding(b, closed);
        }
        if let Some(f) = &info.on_dismiss {
            self.call_in(&info.scope, f, Vec::new());
        }
        if self.ui.transition.as_ref().is_some_and(|t| t.key == key) {
            self.ui.transition = None;
        }
        true
    }

    /// Pops the navigation stack `stack` back to `keep` pushed screens.
    fn pop_to(&mut self, stack: &str, keep: usize) -> bool {
        let Some(st) = self.ui.nav.get(stack).cloned() else {
            return false;
        };
        if st.screens.len() <= keep {
            return false;
        }
        let mut bound: Option<usize> = None;
        let mut entry: Option<usize> = None;
        for src in st.screens.iter().skip(keep).rev() {
            match src {
                ScreenSource::Bound(i) => bound = Some(bound.map_or(*i, |b| b.min(*i))),
                ScreenSource::Entry(i) => entry = Some(entry.map_or(*i, |e| e.min(*i))),
                ScreenSource::Presented { binding, item } => {
                    let v = if *item {
                        Value::Nil
                    } else {
                        Value::Bool(false)
                    };
                    self.interp.write_binding(binding, v);
                }
            }
        }
        if let (Some(i), Some(b)) = (bound, &st.path) {
            self.edit_path(b, |items| items.truncate(i));
        }
        if let (Some(i), Some(s)) = (entry, self.ui.nav.get_mut(stack)) {
            s.entries.truncate(i);
        }
        if self.ui.transition.as_ref().is_some_and(|t| t.key == stack) {
            self.ui.transition = None;
        }
        true
    }

    /// Changes the elements of a `path` binding (an array or a `NavigationPath`).
    fn edit_path(&mut self, b: &Value, f: impl FnOnce(&mut Vec<Value>)) -> bool {
        let cur = self.interp.read_binding(b);
        let next = match &cur {
            Value::Array(items) => {
                let mut v = items.0.clone();
                f(&mut v);
                Value::Array(Rc::new(List(v)))
            }
            Value::Struct(_) => {
                let Value::Array(items) = self.interp.read_member(&cur, "elements") else {
                    return false;
                };
                let mut v = items.0.clone();
                f(&mut v);
                self.interp
                    .with_fields(&cur, vec![(0, Value::Array(Rc::new(List(v))))])
            }
            _ => return false,
        };
        self.interp.write_binding(b, next)
    }

    /// Goes back: closes the open menu or the top presentation, else pops the innermost
    /// navigation stack on screen. `false` if there is nothing to go back from.
    pub fn navigate_back(&mut self) -> bool {
        self.interp.refuel();
        if let Some(m) = self.ui.menus.iter().next_back().cloned() {
            return self.close_presentation(&m);
        }
        if let Some(p) = self.presented.last().map(|p| p.key.clone()) {
            return self.close_presentation(&p);
        }
        let Some((tree, _)) = &self.last else {
            return false;
        };
        let stack = interact::visible(tree)
            .into_iter()
            .rev()
            .filter_map(|i| tree.get(i))
            .find(|n| {
                self.ui
                    .nav
                    .get(&n.id)
                    .is_some_and(|s| !s.screens.is_empty())
            })
            .map(|n| n.id.clone());
        match stack {
            Some(s) => {
                let len = self.ui.nav.get(&s).map_or(0, |st| st.screens.len());
                self.pop_to(&s, len.saturating_sub(1))
            }
            None => false,
        }
    }

    /// The node identity a locator designates in the last render (an action identity, or
    /// the nearest tappable node at or above the node [`Rendered::find`] finds) and the
    /// center of that node.
    fn resolve(&self, locator: &str) -> Option<(String, Option<Point>)> {
        let (tree, frames) = self.last.as_ref()?;
        let center = |i: NodeId| {
            frames
                .get(i)
                .map(|f| Point::new(f.x + f.width / 2.0, f.y + f.height / 2.0))
        };
        let found = find_node(tree, locator)?;
        let parents = interact::parents(tree);
        let mut cur = Some(found);
        while let Some(i) = cur {
            let n = tree.get(i)?;
            if n.tappable && self.actions.contains_key(&n.id) {
                return Some((n.id.clone(), center(i)));
            }
            cur = parents.get(i).copied().flatten();
        }
        None
    }

    /// Taps the node found by `locator` (an `accessibilityIdentifier` as `#id`, a node
    /// identity, or a text on screen; see [`Rendered::find`]) in the last render: runs the
    /// action of the nearest tappable node. `false` if nothing there reacts to a tap.
    pub fn tap(&mut self, locator: &str) -> bool {
        let Some((id, at)) = self.resolve(locator) else {
            return false;
        };
        self.perform(&id, at)
    }

    /// Taps the screen at `p` (points) in the last render.
    pub fn tap_at(&mut self, p: Point) -> bool {
        let Some((tree, frames)) = &self.last else {
            return false;
        };
        let Some(id) = interact::hit_test(tree, frames, p)
            .and_then(|i| tree.get(i))
            .map(|n| n.id.clone())
        else {
            return false;
        };
        self.perform(&id, Some(p))
    }

    /// Runs the action registered for node `id`.
    fn perform(&mut self, id: &str, at: Option<Point>) -> bool {
        self.interp.refuel();
        let Some(reg) = self.actions.get(id).cloned() else {
            return false;
        };
        let scope = reg.scope;
        match reg.action {
            Action::Run { closure, close } => {
                if let Some(c) = &close {
                    self.close_presentation(c);
                }
                if let Some(f) = &closure {
                    self.call_in(&scope, f, Vec::new());
                }
                true
            }
            Action::Toggle(b) => {
                let on = matches!(self.interp.read_binding(&b), Value::Bool(true));
                self.interp.write_binding(&b, Value::Bool(!on))
            }
            Action::Set {
                binding,
                value,
                close,
            } => {
                let ok = self.interp.write_binding(&binding, value);
                if let Some(c) = &close {
                    self.close_presentation(c);
                }
                ok
            }
            Action::Step {
                binding,
                delta,
                lo,
                hi,
                closure,
            } => {
                if let Some(f) = &closure {
                    self.call_in(&scope, f, Vec::new());
                    return true;
                }
                let Some(b) = binding else { return false };
                let clamp = |x: f64| {
                    let x = lo.map_or(x, |l| x.max(l));
                    hi.map_or(x, |h| x.min(h))
                };
                let next = match self.interp.read_binding(&b) {
                    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
                    Value::Int(i) => Value::Int(clamp(i as f64 + delta).round() as i64),
                    Value::Double(d) => Value::Double(clamp(d + delta)),
                    _ => return false,
                };
                self.interp.write_binding(&b, next)
            }
            Action::Slide {
                binding,
                lo,
                hi,
                step,
                integer,
                track,
            } => {
                let frac = match (at, self.ui.anchors.get(&track)) {
                    (Some(p), Some(f)) if f.width > 0.0 => {
                        f64::from(((p.x - f.x) / f.width).clamp(0.0, 1.0))
                    }
                    _ => 0.5,
                };
                let mut v = lo + frac * (hi - lo);
                if let Some(s) = step {
                    v = lo + ((v - lo) / s).round() * s;
                }
                let v = v.clamp(lo.min(hi), hi.max(lo));
                #[allow(clippy::cast_possible_truncation)]
                let value = if integer {
                    Value::Int(v.round() as i64)
                } else {
                    Value::Double(v)
                };
                self.interp.write_binding(&binding, value)
            }
            Action::Push {
                stack,
                dest,
                origin,
            } => self.push(&stack, dest, &origin),
            Action::Pop { stack } => {
                let len = self.ui.nav.get(&stack).map_or(0, |s| s.screens.len());
                self.pop_to(&stack, len.saturating_sub(1))
            }
            Action::SelectTab {
                key,
                binding,
                tag,
                index,
            } => match (binding, tag) {
                (Some(b), Some(t)) => self.interp.write_binding(&b, t),
                _ => {
                    self.ui.tabs.insert(key, index);
                    true
                }
            },
            Action::Focus(field) => {
                self.focus(Some(&field));
                true
            }
            Action::Expand { key, binding } => match binding {
                Some(b) => {
                    let on = matches!(self.interp.read_binding(&b), Value::Bool(true));
                    self.interp.write_binding(&b, Value::Bool(!on))
                }
                None => {
                    let e = self.ui.expanded.entry(key).or_insert(false);
                    *e = !*e;
                    true
                }
            },
            Action::OpenMenu(key) => self.ui.menus.insert(key),
            Action::Close(key) => self.close_presentation(&key),
            Action::Gesture => self.gesture_tap(id, at),
        }
    }

    /// Pushes `dest` on navigation stack `stack` (a value is appended to the stack's `path`
    /// binding when it has one).
    fn push(&mut self, stack: &str, dest: Dest, origin: &str) -> bool {
        let path = self.ui.nav.get(stack).and_then(|s| s.path.clone());
        let ok = match (&dest, path) {
            (Dest::Value(v), Some(b)) => {
                let v = v.clone();
                self.edit_path(&b, |items| items.push(v))
            }
            _ => {
                let serial = self.ui.next_serial();
                let st = self.ui.nav.entry(stack.to_owned()).or_default();
                st.entries.push(NavEntry {
                    serial,
                    dest,
                    origin: origin.to_owned(),
                });
                true
            }
        };
        // The pushed screen covers the focused field: like UIKit, the field resigns (keys and
        // Escape then go to the new screen, not to a field that is no longer visible).
        if ok {
            self.focus(None);
        }
        if ok && self.animations {
            self.ui.transition = Some(Transition {
                kind: TransitionKind::Push,
                key: stack.to_owned(),
                start: self.clock_ms(),
                duration: interact::PUSH_MS,
            });
        }
        ok
    }

    fn edited_text(&mut self, id: &str, field: &Field) -> String {
        let format = field.format.as_ref();
        interact::field_text(&mut self.interp, &self.ui, id, &field.binding, format)
    }

    /// What field `id` holds after an edit: its text right away, its value when editing ends.
    fn set_field(&mut self, id: &str, field: &Field, text: String) {
        if field.format.is_some() {
            self.ui.draft = Some((id.to_owned(), text));
        } else {
            self.interp.write_binding(&field.binding, Value::str(&text));
        }
    }

    /// Writes the value typed in a field that has a format; a text without a value is dropped.
    fn end_editing(&mut self) {
        let Some((id, text)) = self.ui.draft.take() else {
            return;
        };
        let Some(field) = self.fields.get(&id).cloned() else {
            return;
        };
        let old = self.interp.read_binding(&field.binding);
        let format = field.format.as_ref();
        if let Some(v) = self.interp.parse_field(&text, &old, format) {
            self.interp.write_binding(&field.binding, v);
        }
    }

    /// Moves the focus to field `to` (or nowhere), writing `@FocusState` bindings.
    fn focus(&mut self, to: Option<&str>) {
        if self.ui.focus.as_deref() == to {
            return;
        }
        self.end_editing();
        if let Some(old) = self.ui.focus.take()
            && let Some((b, eq)) = self.fields.get(&old).and_then(|f| f.focus.clone())
        {
            let v = if eq.is_some() {
                Value::Nil
            } else {
                Value::Bool(false)
            };
            self.interp.write_binding(&b, v);
        }
        if let Some(id) = to {
            self.ui.focus = Some(id.to_owned());
            self.ui.carets.remove(id);
            if let Some((b, eq)) = self.fields.get(id).and_then(|f| f.focus.clone()) {
                self.interp
                    .write_binding(&b, eq.unwrap_or(Value::Bool(true)));
            }
        }
    }

    /// The field `target` designates (or the focused one when `None`), focusing it.
    fn target_field(&mut self, target: Option<&str>) -> Option<String> {
        match target {
            Some(t) => {
                let (id, _) = self.resolve(t)?;
                let id = match self.actions.get(&id).map(|r| &r.action) {
                    Some(Action::Focus(f)) => f.clone(),
                    _ => id,
                };
                if !self.fields.contains_key(&id) {
                    return None;
                }
                self.focus(Some(&id));
                Some(id)
            }
            None => self.ui.focus.clone(),
        }
    }

    /// Types `text` into the field `target` designates (see [`Self::tap`]; the focused field
    /// when `None`) at its caret; `replace` clears it first, `submit` presses return after.
    /// `false` if there is no such editable field.
    pub fn type_text(
        &mut self,
        target: Option<&str>,
        text: &str,
        replace: bool,
        submit: bool,
    ) -> bool {
        self.interp.refuel();
        let Some(id) = self.target_field(target) else {
            return false;
        };
        let Some(field) = self.fields.get(&id).cloned() else {
            return false;
        };
        let cur = self.edited_text(&id, &field);
        let (cur, caret) = if replace {
            (String::new(), 0)
        } else {
            let len = cur.chars().count();
            let c = self.ui.carets.get(&id).copied().unwrap_or(len);
            (cur, c)
        };
        let typed: String = if field.multiline {
            text.to_owned()
        } else {
            text.chars().filter(|c| *c != '\n' && *c != '\r').collect()
        };
        let (next, caret) = interact::insert(&cur, caret, &typed);
        self.set_field(&id, &field, next);
        self.ui.carets.insert(id.clone(), caret);
        if submit {
            self.submit(&id);
        }
        true
    }

    /// Presses `key` in the focused field (`Escape` without a focused field goes back).
    /// `false` if nothing reacted.
    pub fn key(&mut self, key: Key) -> bool {
        self.interp.refuel();
        let Some(id) = self.ui.focus.clone() else {
            return key == Key::Escape && self.navigate_back();
        };
        let Some(field) = self.fields.get(&id).cloned() else {
            return false;
        };
        match key {
            Key::Escape => {
                self.focus(None);
                true
            }
            Key::Return if field.multiline => self.type_text(None, "\n", false, false),
            Key::Return => {
                self.submit(&id);
                true
            }
            _ => {
                let cur = self.edited_text(&id, &field);
                let len = cur.chars().count();
                let caret = self.ui.carets.get(&id).copied().unwrap_or(len);
                let (next, caret) = interact::edit(&cur, caret, key);
                if next != cur {
                    self.set_field(&id, &field, next);
                }
                self.ui.carets.insert(id, caret);
                true
            }
        }
    }

    /// Return in single-line field `id`: editing ends, then its `onSubmit` runs.
    fn submit(&mut self, id: &str) {
        let Some(field) = self.fields.get(id).cloned() else {
            return;
        };
        self.focus(None);
        if let Some(f) = &field.on_submit {
            self.call_in(&field.scope, f, Vec::new());
        }
    }
}

/// The characters no font has, one diagnostic per place of the program that shows some.
fn missing_glyphs(tree: &ViewTree, missing: &BTreeSet<char>) -> Vec<Diagnostic> {
    let mut places: Vec<(Option<&SourceLoc>, Vec<char>)> = Vec::new();
    for &c in missing {
        let shows = |n: &&ViewNode| matches!(&n.draw, Draw::Text(t) if t.text.contains(c));
        let place = tree
            .nodes
            .iter()
            .find(shows)
            .and_then(|n| n.source.as_ref());
        match places.iter_mut().find(|(p, _)| *p == place) {
            Some((_, chars)) => chars.push(c),
            None => places.push((place, vec![c])),
        }
    }
    places
        .into_iter()
        .map(|(place, chars)| {
            let mut names: Vec<String> = chars
                .iter()
                .take(MISSING_LISTED)
                .map(|c| format!("`{c}` (U+{:04X})", u32::from(*c)))
                .collect();
            if chars.len() > MISSING_LISTED {
                names.push(format!("{} more", chars.len() - MISSING_LISTED));
            }
            Diagnostic {
                code: "font.missing-glyph",
                severity: swiftpeek_index::Severity::Warning,
                category: swiftpeek_index::Category::Asset,
                message: format!(
                    "No available font has {}; a \"no glyph\" box is drawn.",
                    names.join(", ")
                ),
                file: place.map_or_else(String::new, |s| s.file.clone()),
                range: place.map(|s| s.range),
                hint: Some(
                    "Emoji, Chinese, Japanese and Korean come from the fonts installed with Windows; iOS may have this character."
                        .to_owned(),
                ),
            }
        })
        .collect()
}

/// Characters a `font.missing-glyph` diagnostic names.
const MISSING_LISTED: usize = 8;

fn laid_out(
    tree: &ViewTree,
    root: NodeId,
    screen: &Screen,
    text: &mut TextSystem,
    layouts: (&mut Interp, &BTreeMap<NodeId, paint::CustomLayout>),
) -> swiftpeek_layout::Laid {
    let ltree = paint::layout_tree(tree);
    let mut m = paint::Measurer {
        tree,
        text,
        scale: screen.scale,
        layouts: Some(layouts),
    };
    let mut laid = swiftpeek_layout::layout_detailed(&ltree, root, screen, &mut m);
    direction::mirror(tree, root, &mut laid.frames);
    laid
}

/// The parent of each node of a tree.
pub(crate) type NodeParents = Vec<Option<NodeId>>;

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
