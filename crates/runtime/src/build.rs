//! Building the [`ViewTree`] from interpreter values: user views are expanded through their
//! `body` (with `@State` storage kept by structural identity), result-builder content is
//! flattened, modifiers become environment changes or wrapper nodes, and anything that
//! cannot be rendered becomes a placeholder that keeps its modifiers.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use swiftpeek_index::{Category, Diagnostic, Severity};
use swiftpeek_interp::locale::Locale;
use swiftpeek_interp::value::{BindingValue, NativeValue, values_equal};
use swiftpeek_interp::{Interp, StateCells, Value};
use swiftpeek_layout::{Alignment, Axis, Edges, FlexFrame, HAlign, Insets, Kind, Size, VAlign};
use swiftpeek_render::Color;
use swiftpeek_text::{Design, DynamicTypeSize, TextAlign};

use crate::assets::Assets;
use crate::interact::{Action, Field, Registered, Scope, UiState};
use crate::present::Presentation;
use crate::scrolling::Identity;
use crate::style::{
    self, FontDesc, Scheme, StyleCtx, StyleIssue, native, number, system_color_for,
};
use crate::theme::{IOS18, Theme};
use crate::tree::{Draw, Fill, NodeId, ShapeKind, SourceLoc, TextDraw, ViewNode, ViewTree, num};

/// The environment value of `imageScale(.large)`: measured symbols use the recorded large
/// factor (`crates/symbols`, ADR-0019); unmeasured ones multiply their square by it (fitted
/// in Stage 11c: a large `star.fill` at body size is 26.67–27 pt high).
pub(crate) const IMAGE_SCALE_LARGE: f32 = 1.44;

/// The environment value of `imageScale(.small)` (the multiplier of unmeasured symbols).
pub(crate) const IMAGE_SCALE_SMALL: f32 = 0.8;

/// Baseline of an unmeasured symbol, as a fraction of its height from the bottom.
const UNMEASURED_SYMBOL_BASELINE: f32 = 0.18;

/// The size and baseline (offset from the bottom) of `Image(systemName:)`, in points.
pub(crate) struct SymbolBox {
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) baseline: f32,
}

/// The size of `Image(systemName:)`: the iOS Simulator metrics of the name (`crates/symbols`,
/// ADR-0019) at the font's size and weight and the image scale, or a square of 1.1 × the point
/// size for names that were not measured (names iOS does not know draw nothing in SwiftUI;
/// SwiftPeek still draws the glyph they map to). `scale` is the environment's image scale: the
/// small, medium and large scales use the measured factors; another value (a bar's icons)
/// multiplies the medium size. A weight or scale grows a symbol about its centre, so the
/// baseline moves by half of the height change.
pub(crate) fn symbol_size(name: &str, point: f32, weight: f32, scale: f32) -> SymbolBox {
    use swiftpeek_symbols::Scale;
    let near = |v: f32| (scale - v).abs() < 1e-3;
    let (s, extra) = if near(IMAGE_SCALE_LARGE) {
        (Scale::Large, 1.0)
    } else if near(IMAGE_SCALE_SMALL) {
        (Scale::Small, 1.0)
    } else {
        (Scale::Medium, scale)
    };
    match swiftpeek_symbols::metrics(name) {
        Some(m) => {
            let (fw, fh) = swiftpeek_symbols::factor(weight, s);
            let h0 = m.height * point;
            let height = h0 * fh * extra;
            SymbolBox {
                width: m.width * point * fw * extra,
                height,
                baseline: (m.baseline * point + (height - h0) / 2.0).max(0.0),
            }
        }
        None => {
            let side = point * 1.1 * scale;
            SymbolBox {
                width: side,
                height: side,
                baseline: side * UNMEASURED_SYMBOL_BASELINE,
            }
        }
    }
}

/// Deepest nesting of user views / builder values followed.
const MAX_BUILD_DEPTH: usize = 96;
/// Views still built once [`MAX_BUILD_DEPTH`] was reached: a view that contains itself twice doubles at
/// each level, and would otherwise fill the tree.
const AFTER_MAX_DEPTH: usize = 2_000;
/// Most nodes of one tree.
pub(crate) const MAX_NODES: usize = 50_000;
/// Most rows built for one `ForEach` / `List`.
const MAX_ROWS: usize = 500;

/// Button styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ButtonStyle {
    #[default]
    Automatic,
    /// `.plain`: the label in its own colors, no tint.
    Plain,
    /// `.borderless`: a tinted label without a background.
    Borderless,
    Bordered,
    Prominent,
    /// `.glass` (iOS 26): the label on a capsule of glass.
    Glass,
    /// `.glassProminent` (iOS 26): the label on a capsule of tinted glass.
    GlassProminent,
}

/// `listStyle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ListStyle {
    /// Inset grouped (iOS default for `List` and `Form`).
    #[default]
    InsetGrouped,
    /// `.grouped`: full-width cards.
    Grouped,
    /// `.plain`.
    Plain,
}

/// `pickerStyle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum PickerStyle {
    /// Menu (the iOS default).
    #[default]
    Menu,
    /// `.segmented`.
    Segmented,
    /// `.inline`: one row per option with a checkmark.
    Inline,
    /// `.wheel`.
    Wheel,
    /// `.navigationLink`.
    Navigation,
}

/// The end of a bar a button is at: its label is aligned with that edge of the bar's margins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BarSide {
    Leading,
    Middle,
    Trailing,
}

impl BarSide {
    /// The leading and trailing insets of a button's label in its frame.
    pub(crate) fn insets(self) -> (f32, f32) {
        match self {
            Self::Leading => (0.0, 8.0),
            Self::Middle => (4.0, 4.0),
            Self::Trailing => (8.0, 0.0),
        }
    }
}

/// `toggleStyle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ToggleStyle {
    /// A switch.
    #[default]
    Switch,
    /// `.button`: a bordered button, tinted when on.
    Button,
}

/// `progressViewStyle` / `gaugeStyle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ProgressStyle {
    /// Linear bar when there is a value, spinner otherwise.
    #[default]
    Automatic,
    /// `.linear`.
    Linear,
    /// `.circular`.
    Circular,
}

/// `labelStyle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum LabelStyle {
    /// Icon and title.
    #[default]
    Automatic,
    /// `.titleAndIcon`: both, also in a bar.
    TitleAndIcon,
    /// `.titleOnly`.
    TitleOnly,
    /// `.iconOnly`.
    IconOnly,
}

/// Options a list row sets with `listRow…` / `badge` modifiers.
#[derive(Debug, Clone, Default)]
pub(crate) struct RowOpts {
    pub(crate) background: Option<Fill>,
    pub(crate) insets: Option<Insets>,
    pub(crate) separator_hidden: bool,
    pub(crate) badge: Option<String>,
}

/// A `ToolbarItem` / `ToolbarItemGroup` collected by `.toolbar`.
#[derive(Debug, Clone)]
pub(crate) struct ToolbarEntry {
    pub(crate) placement: String,
    pub(crate) content: Value,
    pub(crate) path: String,
}

/// The environment flowing down the tree.
#[derive(Debug, Clone)]
pub(crate) struct Env {
    pub(crate) scheme: Scheme,
    /// The Dynamic Type size text styles are resolved at.
    pub(crate) dynamic_type: DynamicTypeSize,
    pub(crate) font: FontDesc,
    pub(crate) foreground: Option<Fill>,
    /// The foreground comes from the container (the header of a section is grey), not from
    /// `foregroundStyle`: buttons keep their tint.
    pub(crate) quiet_foreground: bool,
    pub(crate) tint: Option<Color>,
    pub(crate) disabled: bool,
    pub(crate) line_limit: Option<usize>,
    /// `minimumScaleFactor`.
    pub(crate) min_scale: f32,
    /// Lines whose room is kept even when unused (`lineLimit(3...6)`, `reservesSpace: true`).
    pub(crate) line_min: usize,
    pub(crate) text_align: TextAlign,
    pub(crate) uppercase: Option<bool>,
    pub(crate) tracking: f32,
    /// `.lineSpacing(_:)`.
    pub(crate) line_spacing: f32,
    pub(crate) underline: bool,
    pub(crate) strikethrough: bool,
    /// `headerProminence(.increased)`.
    pub(crate) prominent_headers: bool,
    /// Which end of a bar the buttons are at.
    pub(crate) bar_side: BarSide,
    /// Inside the content of a `.background(.bar)` or another material: disabled controls are
    /// fainter there.
    pub(crate) on_material: bool,
    /// The colors of the two lines above, when not the text's.
    pub(crate) line_fills: [Option<Fill>; 2],
    pub(crate) button_style: ButtonStyle,
    pub(crate) capsule_buttons: bool,
    pub(crate) image_scale: f32,
    pub(crate) in_list: bool,
    /// The place of the section a list is building through other views.
    pub(crate) section: Option<crate::list::SectionPlace>,
    pub(crate) list_style: ListStyle,
    pub(crate) picker_style: PickerStyle,
    pub(crate) toggle_style: ToggleStyle,
    pub(crate) rounded_fields: bool,
    pub(crate) progress_style: ProgressStyle,
    pub(crate) gauge_circular: bool,
    pub(crate) label_style: LabelStyle,
    /// `controlSize`: 0 mini, 1 small, 2 regular, 3 large, 4 extra large.
    pub(crate) control_size: usize,
    pub(crate) page_tabs: bool,
    /// Inside the selected tab of a `TabView` with a tab bar (a bottom toolbar then sits
    /// above the tab bar instead of hanging into the bottom inset).
    pub(crate) above_tab_bar: bool,
    pub(crate) page_dots_background: bool,
    /// `.tabViewStyle(.page(indexDisplayMode: .never))`.
    pub(crate) page_dots_hidden: bool,
    pub(crate) hide_list_background: bool,
    /// A custom `ButtonStyle` value (`makeBody(configuration:)`).
    pub(crate) custom_button: Option<Value>,
    /// Inside a navigation bar or toolbar (buttons are tinted text or icons).
    pub(crate) in_bar: bool,
    /// `.labelsHidden()`: controls show no label.
    pub(crate) labels_hidden: bool,
    /// The second style of `foregroundStyle(_:_:)`.
    pub(crate) secondary_style: Option<Fill>,
    /// `onSubmit` action for the text fields below.
    pub(crate) on_submit: Option<Value>,
    /// `focused($binding)` / `focused($binding, equals: value)`.
    pub(crate) focus: Option<(Value, Option<Value>)>,
    /// Buttons below close this presentation after their action (alerts, dialogs, menus).
    pub(crate) close: Option<String>,
    /// Objects from `.environmentObject(_:)` / `.environment(_:)`, by type name.
    pub(crate) objects: Vec<(Rc<str>, Value)>,
    /// The program's `EnvironmentValues`, when `.environment(\.key, _)` changed one.
    pub(crate) values: Option<Value>,
    /// Options of the `chart…` modifiers.
    pub(crate) chart: Option<Rc<crate::chart::ChartOpts>>,
    /// `\.layoutDirection` is right to left.
    pub(crate) rtl: bool,
    /// The iOS major whose palette and look are drawn (18 or 26).
    pub(crate) ios: u8,
    /// `.backgroundStyle(_:)`.
    pub(crate) background: Option<Fill>,
    /// `.contentMargins(…)`: insets of the content of the scroll views below.
    pub(crate) content_margins: Insets,
    /// `scrollTargetBehavior`, `scrollPosition`, `defaultScrollAnchor`… for the scroll view
    /// below.
    pub(crate) scroll: Option<Rc<crate::scrolling::ScrollEnv>>,
    /// The shape set by `.containerShape(_:)` around here.
    pub(crate) container: Option<Rc<crate::shapes::Container>>,
    /// `\.locale`: the locale the program formats numbers and dates in below.
    pub(crate) locale: &'static Locale,
}

impl Env {
    /// Labels show their icon alone: `.iconOnly`, or a bar without a chosen style.
    pub(crate) fn icon_only(&self) -> bool {
        match self.label_style {
            LabelStyle::IconOnly => true,
            LabelStyle::Automatic => self.in_bar,
            LabelStyle::TitleAndIcon | LabelStyle::TitleOnly => false,
        }
    }

    pub(crate) fn new(scheme: Scheme) -> Self {
        Self {
            scheme,
            dynamic_type: DynamicTypeSize::Large,
            font: FontDesc::default(),
            foreground: None,
            quiet_foreground: false,
            tint: None,
            disabled: false,
            line_limit: None,
            min_scale: 1.0,
            line_min: 1,
            text_align: TextAlign::Leading,
            uppercase: None,
            tracking: 0.0,
            line_spacing: 0.0,
            underline: false,
            strikethrough: false,
            line_fills: [None, None],
            prominent_headers: false,
            bar_side: BarSide::Middle,
            on_material: false,
            button_style: ButtonStyle::Automatic,
            capsule_buttons: false,
            image_scale: 1.0,
            in_list: false,
            section: None,
            list_style: ListStyle::InsetGrouped,
            picker_style: PickerStyle::Menu,
            toggle_style: ToggleStyle::Switch,
            rounded_fields: false,
            progress_style: ProgressStyle::Automatic,
            gauge_circular: false,
            label_style: LabelStyle::Automatic,
            control_size: 2,
            page_tabs: false,
            above_tab_bar: false,
            page_dots_background: false,
            page_dots_hidden: false,
            hide_list_background: false,
            custom_button: None,
            in_bar: false,
            labels_hidden: false,
            secondary_style: None,
            on_submit: None,
            focus: None,
            close: None,
            objects: Vec::new(),
            values: None,
            chart: None,
            rtl: false,
            ios: 18,
            container: None,
            background: None,
            content_margins: Insets::default(),
            scroll: None,
            locale: &swiftpeek_interp::locale::EN_US,
        }
    }

    /// The alignment of a paragraph's lines: `leading` is the right edge right to left.
    pub(crate) fn resolved_text_align(&self) -> TextAlign {
        match (self.rtl, self.text_align) {
            (true, TextAlign::Leading) => TextAlign::Trailing,
            (true, TextAlign::Trailing) => TextAlign::Leading,
            (_, a) => a,
        }
    }

    /// A system chevron pointing forward (`chevron.right`, `chevron.left` right to left) or
    /// backward.
    pub(crate) fn chevron(&self, forward: bool) -> &'static str {
        if forward != self.rtl {
            "chevron.right"
        } else {
            "chevron.left"
        }
    }

    pub(crate) fn color(&self, name: &str) -> Color {
        system_color_for(name, self.scheme, self.ios).unwrap_or(Color::BLACK)
    }

    pub(crate) fn accent(&self) -> Color {
        self.tint.unwrap_or_else(|| self.color("blue"))
    }

    pub(crate) fn foreground_fill(&self) -> Fill {
        self.foreground
            .clone()
            .unwrap_or_else(|| Fill::Color(self.color("primary")))
    }

    pub(crate) fn style_ctx(&self) -> StyleCtx<'static> {
        StyleCtx {
            assets: None,
            scheme: self.scheme,
            ios: self.ios,
            foreground: self.foreground.clone(),
            background: self.background.clone(),
            tint: self.accent(),
        }
    }

    pub(crate) fn font_spec(&self) -> swiftpeek_text::FontSpec {
        let mut spec = self.font.spec(self.dynamic_type);
        spec.tracking += self.tracking;
        spec.line_spacing = self.line_spacing;
        spec.language = swiftpeek_text::Language::of_locale(self.locale.id);
        spec
    }
}

/// State storage of user views by identity.
pub type StateStore = BTreeMap<String, StateCells>;

/// A `navigationDestination(isPresented:)` / `(item:)` that is presenting.
#[derive(Debug, Clone)]
pub(crate) struct PresentedDestination {
    /// Identity of the modifier.
    pub(crate) origin: String,
    /// The destination builder (called with the item for `item:`).
    pub(crate) content: Value,
    /// `isPresented` or `item` binding (popping writes `false` / `nil`).
    pub(crate) binding: Value,
    /// The item, for `item:`.
    pub(crate) item: Option<Value>,
}

/// What a screen asks of the bars around it (`toolbar(_:for:)`, `toolbarBackground`…). The
/// outermost modifier wins.
#[derive(Debug, Clone, Default)]
pub(crate) struct BarOpts {
    pub(crate) nav: BarLook,
    pub(crate) tab: BarLook,
    pub(crate) bottom: BarLook,
}

/// The look of one bar.
#[derive(Debug, Clone, Default)]
pub(crate) struct BarLook {
    /// `true`: hidden.
    pub(crate) hidden: Option<bool>,
    pub(crate) fill: Option<Fill>,
    /// `toolbarBackground(.visible, …)`.
    pub(crate) fill_visible: Option<bool>,
    pub(crate) scheme: Option<Scheme>,
}

impl BarLook {
    /// The background to draw behind the bar: a fill made visible.
    pub(crate) fn background(&self) -> Option<Fill> {
        self.fill
            .clone()
            .filter(|_| self.fill_visible == Some(true))
    }
}

/// The navigation stack being built: destinations registered by `navigationDestination`.
#[derive(Debug, Clone, Default)]
pub(crate) struct NavCtx {
    /// Identity of the `NavigationStack`.
    pub(crate) path: String,
    /// `navigationDestination(for:)`: type name and builder.
    pub(crate) destinations: Vec<(String, Value)>,
    /// `navigationDestination(isPresented:)` / `(item:)` currently presenting.
    pub(crate) presented: Vec<PresentedDestination>,
}

/// An `onAppear` / `task` of a view built on screen.
#[derive(Debug, Clone)]
pub(crate) struct AppearEvent {
    /// Identity (view path and modifier).
    pub(crate) key: String,
    /// The action.
    pub(crate) action: Value,
    /// Scope of the action.
    pub(crate) scope: Scope,
    /// `task` (runs as a task on the virtual clock) rather than `onAppear`.
    pub(crate) task: bool,
}

/// An `onChange(of:)` seen while building.
#[derive(Debug, Clone)]
pub(crate) struct ChangeEvent {
    pub(crate) key: String,
    pub(crate) value: Value,
    pub(crate) action: Value,
    pub(crate) initial: bool,
    /// The action takes the new value only (`onPreferenceChange`).
    pub(crate) new_only: bool,
    pub(crate) scope: Scope,
}

/// An `onReceive(_:perform:)` seen while building.
#[derive(Debug, Clone)]
pub(crate) struct ReceiveEvent {
    pub(crate) key: String,
    pub(crate) publisher: Value,
    pub(crate) action: Value,
    pub(crate) scope: Scope,
}

/// The `searchable` modifier of a screen.
#[derive(Debug, Clone)]
pub(crate) struct Search {
    pub(crate) prompt: String,
    pub(crate) binding: Option<Value>,
}

/// Builds a [`ViewTree`].
pub(crate) struct Builder<'a> {
    pub(crate) interp: &'a mut Interp,
    pub(crate) tree: ViewTree,
    pub(crate) store: &'a mut StateStore,
    pub(crate) assets: &'a Assets,
    pub(crate) diags: Vec<Diagnostic>,
    /// Actions of the interactive nodes, by node identity.
    pub(crate) actions: BTreeMap<String, Registered>,
    /// Gestures of the nodes that have some, by node identity.
    pub(crate) gestures: crate::gesture::Gestures,
    /// `refreshable` actions by the identity of the node they wrap.
    pub(crate) refreshables: BTreeMap<String, (Value, Scope)>,
    /// Drag sources and drop targets, by node identity.
    pub(crate) drags: crate::drag::Drags,
    /// Scroll views, the views that have an identity, and container-relative frames.
    pub(crate) scrolling: crate::scrolling::Scrolling,
    /// Views with `matchedGeometryEffect`, in build order.
    pub(crate) matched: Vec<crate::animate::Matched>,
    /// Editable text fields, by node identity.
    pub(crate) fields: BTreeMap<String, Field>,
    pub(crate) deferred: Vec<crate::preferences::Deferred>,
    /// `presentationDetents` of the sheet being built: the one it opens at.
    pub(crate) detent: Option<crate::present::Detent>,
    /// `presentationDragIndicator(.visible)` of the sheet being built.
    pub(crate) drag_indicator: bool,
    /// The dates of the chart being built, by the category that shows them.
    /// The space above the first section of each list, in case a large title is over it.
    pub(crate) list_tops: Vec<NodeId>,
    pub(crate) chart_dates: Vec<(String, Value)>,
    /// The unit of the dates of the chart being built (`.value(_, date, unit: .day)`).
    pub(crate) chart_unit: Option<String>,
    /// `Canvas`es, drawn once laid out.
    pub(crate) canvases: Vec<crate::canvas::PendingCanvas>,
    pub(crate) preferences: crate::preferences::Preferences,
    /// `.layoutValue(key:value:)` by node: names of the keys and values.
    pub(crate) layout_values: BTreeMap<NodeId, Vec<(String, Value)>>,
    /// The user `Layout` value of each custom layout node.
    pub(crate) layouts: BTreeMap<NodeId, crate::paint::CustomLayout>,
    /// Shapes whose outline waits for the layout, by [`ShapeKind::Path`] index.
    pub(crate) shapes: Vec<crate::shapes::PendingShape>,
    pub(crate) nav_title: Option<String>,
    pub(crate) nav_inline: Option<bool>,
    pub(crate) toolbar: Vec<ToolbarEntry>,
    pub(crate) search: Option<Search>,
    /// `navigationBarBackButtonHidden` on the screen being built.
    pub(crate) back_hidden: bool,
    /// The charts with annotations, placed after the layout.
    pub(crate) charts: Vec<crate::chart_plan::Annotated>,
    /// Inside a widget: the background its view asked for (`containerBackground`).
    pub(crate) widget_background: Option<Option<NodeId>>,
    /// What the screen being built asks of its bars.
    pub(crate) bars: BarOpts,
    /// `preferredColorScheme` of the window.
    pub(crate) preferred: Option<Scheme>,
    /// `statusBarHidden`, `persistentSystemOverlays(.hidden)`.
    pub(crate) chrome: crate::chrome::Hidden,
    pub(crate) row: RowOpts,
    pub(crate) theme: &'static Theme,
    /// View state kept by the session (navigation, tabs, focus, scroll offsets…).
    pub(crate) ui: &'a mut UiState,
    pub(crate) scale: f32,
    /// Top of a navigation bar on the device (above the safe-area top on Dynamic Island
    /// phones).
    pub(crate) nav_bar_top: f32,
    /// A compact vertical size class (landscape iPhone): compact bars, no large titles.
    pub(crate) compact_height: bool,
    /// The screen (presentations are placed in screen coordinates).
    pub(crate) screen: swiftpeek_layout::Screen,
    /// Where `dismiss()` applies for the actions registered now.
    pub(crate) scope: Scope,
    /// Enclosing navigation stacks, innermost last.
    pub(crate) nav_ctx: Vec<NavCtx>,
    /// Presentations shown (sheets, alerts, dialogs, menus), in build order.
    pub(crate) presentations: Vec<Presentation>,
    /// `onAppear` / `task` of the views on screen.
    pub(crate) appear: Vec<AppearEvent>,
    /// `onDisappear` of the views on screen.
    pub(crate) disappear: Vec<(String, Value, Scope)>,
    /// A transition in progress: the stack or presentation it moves, and its eased progress.
    pub(crate) transition: Option<(String, crate::interact::TransitionKind, f32)>,
    /// `onChange(of:)` of the views built.
    pub(crate) changes: Vec<ChangeEvent>,
    /// `onReceive(_:)` of the views built.
    pub(crate) receivers: Vec<ReceiveEvent>,
    /// Building tabs that are not selected (kept alive, nothing presented).
    pub(crate) hidden_tab: usize,
    /// Presentation modifiers per view path (distinct keys).
    pub(crate) pres_seq: crate::present::PresentationSeq,
    seen: BTreeSet<(&'static str, String)>,
    depth: usize,
    /// Views left to build, once the tree was found too deep.
    left: Option<usize>,
    /// The user views being built, outermost first (as created, before state binding).
    view_stack: Vec<Value>,
    live_states: BTreeSet<String>,
    /// The program call being built (nodes and diagnostics point to it).
    site: Option<SourceLoc>,
}

impl<'a> Builder<'a> {
    /// The layout margin of lists (and of the iOS 26 bars) on this screen.
    pub(crate) fn list_margin(&self) -> f32 {
        let size = self.screen.size;
        self.theme
            .list
            .margin(size.width.min(size.height), self.compact_height)
    }

    /// The bar metrics of the theme in the current size class.
    pub(crate) fn bar(&self) -> crate::theme::BarMetrics {
        let mut b = if self.compact_height {
            self.theme.bar.compacted()
        } else {
            self.theme.bar
        };
        if let Some(g) = b.glass {
            // iOS 26 aligns the bar items, the large title and the search field on the list's
            // layout margin (16 pt on the 17 Pro, 20 pt on the Air and Pro Max); in landscape
            // the items sit a fixed distance from the screen edges, in the side insets.
            let margin = self.list_margin();
            b.bar_item_margin = if self.compact_height {
                g.compact.item_edge - self.screen.safe_area.x
            } else {
                margin
            };
            b.large_title_margin = margin;
            b.search.insets.leading = margin;
            b.search.insets.trailing = margin;
        }
        b
    }

    pub(crate) fn new(
        interp: &'a mut Interp,
        store: &'a mut StateStore,
        assets: &'a Assets,
        ui: &'a mut UiState,
        screen: swiftpeek_layout::Screen,
    ) -> Self {
        Self {
            interp,
            tree: ViewTree::default(),
            store,
            assets,
            diags: Vec::new(),
            actions: BTreeMap::new(),
            gestures: BTreeMap::new(),
            refreshables: BTreeMap::new(),
            drags: crate::drag::Drags::default(),
            scrolling: crate::scrolling::Scrolling::default(),
            matched: Vec::new(),
            fields: BTreeMap::new(),
            deferred: Vec::new(),
            detent: None,
            drag_indicator: false,
            list_tops: Vec::new(),
            chart_dates: Vec::new(),
            chart_unit: None,
            canvases: Vec::new(),
            preferences: crate::preferences::Preferences::default(),
            layouts: BTreeMap::new(),
            layout_values: BTreeMap::new(),
            shapes: Vec::new(),
            nav_title: None,
            nav_inline: None,
            toolbar: Vec::new(),
            search: None,
            back_hidden: false,
            charts: Vec::new(),
            widget_background: None,
            bars: BarOpts::default(),
            preferred: None,
            chrome: crate::chrome::Hidden::default(),
            row: RowOpts::default(),
            theme: &IOS18,
            ui,
            scale: screen.scale,
            nav_bar_top: screen.safe_area.y,
            compact_height: false,
            screen,
            scope: Scope::Root,
            nav_ctx: Vec::new(),
            presentations: Vec::new(),
            appear: Vec::new(),
            disappear: Vec::new(),
            transition: None,
            changes: Vec::new(),
            receivers: Vec::new(),
            hidden_tab: 0,
            pres_seq: BTreeMap::new(),
            seen: BTreeSet::new(),
            depth: 0,
            left: None,
            view_stack: Vec::new(),
            live_states: BTreeSet::new(),
            site: None,
        }
    }

    /// Registers what tapping node `id` does, in the current scope.
    pub(crate) fn register(&mut self, id: &str, action: Action) {
        if self.hidden_tab > 0 {
            return;
        }
        self.actions.insert(
            id.to_owned(),
            Registered {
                action,
                scope: self.scope.clone(),
            },
        );
    }

    /// Marks node `node` tappable with `action`.
    pub(crate) fn make_tappable(&mut self, node: NodeId, action: Action) {
        let id = self.node_id(node);
        if let Some(n) = self.tree.nodes.get_mut(node) {
            n.tappable = true;
        }
        self.register(&id, action);
    }

    /// Drops the state of user views that are no longer in the tree.
    pub(crate) fn prune_state(&mut self) {
        let live = std::mem::take(&mut self.live_states);
        self.store.retain(|k, _| live.contains(k));
        self.ui.initials.retain(|k, _| live.contains(k));
    }

    /// Records a diagnostic once per (code, message).
    pub(crate) fn diag(
        &mut self,
        code: &'static str,
        severity: Severity,
        category: Category,
        message: String,
    ) {
        if !self.seen.insert((code, message.clone())) {
            return;
        }
        let (file, range) = match &self.site {
            Some(s) => (s.file.clone(), Some(s.range)),
            None => (String::new(), None),
        };
        self.diags.push(Diagnostic {
            code,
            severity,
            category,
            message,
            file,
            range,
            hint: None,
        });
    }

    fn style_issues(&mut self, issues: Vec<StyleIssue>) {
        for i in issues {
            match i {
                StyleIssue::MissingColorAsset(name) => self.diag(
                    "asset.missing",
                    Severity::Warning,
                    Category::Asset,
                    format!(
                        "Color asset `{name}` was not found in the project's asset catalogs; it renders gray."
                    ),
                ),
                StyleIssue::Approximated(what) => self.diag(
                    "view.approximated",
                    Severity::Info,
                    Category::Layout,
                    format!("{what} is approximated."),
                ),
                StyleIssue::MissingFont(name) => self.diag(
                    "font.missing",
                    Severity::Warning,
                    Category::Asset,
                    format!(
                        "Font `{name}` is not in the project's font files (.ttf, .otf); the text renders in the system font."
                    ),
                ),
                StyleIssue::SystemFont(name) => self.diag(
                    "font.substituted",
                    Severity::Info,
                    Category::Asset,
                    format!(
                        "`{name}` is an iOS system font SwiftPeek cannot bundle; the system font (Inter) stands in."
                    ),
                ),
            }
        }
    }

    pub(crate) fn fill_of(&mut self, v: &Value, env: &Env) -> Option<Fill> {
        let mut issues = Vec::new();
        let cx = StyleCtx {
            assets: Some(self.assets),
            ..env.style_ctx()
        };
        let f = style::fill(v, &cx, &mut issues);
        self.style_issues(issues);
        f
    }

    pub(crate) fn color_of(&mut self, v: &Value, env: &Env) -> Option<Color> {
        let mut issues = Vec::new();
        let cx = StyleCtx {
            assets: Some(self.assets),
            ..env.style_ctx()
        };
        let c = style::color(v, &cx, &mut issues);
        self.style_issues(issues);
        c
    }

    pub(crate) fn push(&mut self, mut node: ViewNode) -> NodeId {
        if node.source.is_none() {
            node.source.clone_from(&self.site);
        }
        self.tree.push(node)
    }

    /// Runs `f` with the program call `site` as the current source location (`None` keeps
    /// the current one).
    fn at_site<T>(
        &mut self,
        site: Option<(swiftpeek_interp::FileId, swiftpeek_syntax::Span)>,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let loc = site.and_then(|(file, span)| {
            self.interp
                .location(file, span)
                .map(|(file, range)| SourceLoc { file, range })
        });
        let Some(loc) = loc else {
            return f(self);
        };
        let saved = self.site.replace(loc);
        let out = f(self);
        self.site = saved;
        out
    }

    /// A wrapper node around `child`.
    pub(crate) fn wrap(&mut self, child: NodeId, name: &str, layout: Kind, draw: Draw) -> NodeId {
        let id = format!("{}|{name}", self.node_id(child));
        let mut n = ViewNode::new(id, name, layout, draw);
        n.children.push(child);
        self.push(n)
    }

    pub(crate) fn node_id(&self, id: NodeId) -> String {
        self.tree.get(id).map(|n| n.id.clone()).unwrap_or_default()
    }

    /// A container node with `children`.
    pub(crate) fn container(
        &mut self,
        path: &str,
        name: &str,
        layout: Kind,
        children: Vec<NodeId>,
    ) -> NodeId {
        let mut n = ViewNode::new(path.to_owned(), name, layout, Draw::None);
        n.children = children;
        self.push(n)
    }

    /// A vertical stack of `children` (or the only child).
    pub(crate) fn vstack_or_single(&mut self, path: &str, children: Vec<NodeId>) -> Vec<NodeId> {
        if children.len() <= 1 {
            return children;
        }
        vec![self.container(
            path,
            "VStack",
            Kind::Stack {
                axis: Axis::Vertical,
                alignment: Alignment::CENTER,
                spacing: None,
            },
            children,
        )]
    }

    fn over_budget(&self) -> bool {
        self.tree.nodes.len() >= MAX_NODES || self.depth > MAX_BUILD_DEPTH || self.left == Some(0)
    }

    /// Builds `v` in view position: zero or more nodes.
    pub(crate) fn build(&mut self, v: &Value, env: &Env, path: &str) -> Vec<NodeId> {
        if self.over_budget() {
            self.left.get_or_insert(AFTER_MAX_DEPTH);
            self.diag(
                "view.too-large",
                Severity::Warning,
                Category::Layout,
                format!(
                    "The view tree is too deep or too large (more than {MAX_BUILD_DEPTH} levels or {MAX_NODES} nodes); the rest is not rendered."
                ),
            );
            return Vec::new();
        }
        if let Some(left) = &mut self.left {
            *left -= 1;
        }
        self.depth += 1;
        let out = self.build_inner(v, env, path);
        self.depth -= 1;
        if let Some(id) = self.scrolling.rows.get(path) {
            self.scrolling.identify(out.first(), id.clone());
        }
        out
    }

    fn build_inner(&mut self, v: &Value, env: &Env, path: &str) -> Vec<NodeId> {
        match v {
            Value::Native(n) => self.at_site(n.site, |b| {
                if let Some(base) = n
                    .recv
                    .as_ref()
                    .filter(|r| r.is_opaque() || b.interp.is_view_value(r))
                    && !(&*n.ty == "Text" && &*n.member == "+")
                {
                    let base = base.clone();
                    return b.modifier(n, &base, env, path);
                }
                b.native_view(n, v, env, path)
            }),
            Value::Struct(_) | Value::Object(_) | Value::Enum(_)
                if crate::shapes::is_user_shape(self.interp, v)
                    && !self.interp.has_member(v, "body") =>
            {
                let name = self
                    .interp
                    .type_name_of(v)
                    .map_or_else(|| "Shape".to_owned(), |n| n.to_string());
                let shape = self.register_shape(v.clone(), env);
                vec![self.shape_node(shape, Some(env.foreground_fill()), path, &name)]
            }
            Value::Struct(_)
                if self.interp.conforms_to(v, "UIViewRepresentable")
                    || self.interp.conforms_to(v, "UIViewControllerRepresentable") =>
            {
                let name = (self.interp.type_name_of(v))
                    .map_or_else(|| "UIKit view".to_owned(), |n| n.to_string());
                self.diag(
                    "view.unsupported",
                    Severity::Warning,
                    Category::Layout,
                    format!("`{name}` wraps a UIKit view, which is not rendered; it shows a placeholder."),
                );
                vec![self.placeholder(&name, env, path)]
            }
            Value::Struct(_) | Value::Object(_) | Value::Enum(_)
                if self.interp.is_view_value(v) =>
            {
                self.user_view(v, env, path)
            }
            Value::Func(_) if self.interp.is_lazy_builder(v) => {
                let content = self.interp.call_closure(v, Vec::new());
                self.build(&content, env, path)
            }
            Value::Array(items) => {
                let items: Vec<Value> = items.iter().cloned().collect();
                self.children(&items, env, path)
            }
            Value::Opaque(o) => self.at_site(Some((o.file, o.span)), |b| {
                vec![b.placeholder(&short_reason(&o.reason), env, path)]
            }),
            Value::Void | Value::Nil => Vec::new(),
            Value::Binding(_) => {
                let inner = self.interp.read_binding(v);
                self.build(&inner, env, path)
            }
            other => {
                let text = self.interp.describe_value(other);
                self.diag(
                    "view.not-a-view",
                    Severity::Warning,
                    Category::Layout,
                    format!("`{text}` is used as a view; it renders as a placeholder."),
                );
                vec![self.placeholder("Not a view", env, path)]
            }
        }
    }

    /// Builds a list of builder values, giving each a positional identity.
    pub(crate) fn children(&mut self, items: &[Value], env: &Env, path: &str) -> Vec<NodeId> {
        let mut out = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let p = format!("{path}/{i}");
            out.extend(self.build(item, env, &p));
        }
        out
    }

    /// The content of a builder argument (closure called, value as is).
    pub(crate) fn content_value(&mut self, v: &Value) -> Value {
        if self.interp.is_lazy_builder(v) {
            self.interp.call_closure(v, Vec::new())
        } else {
            v.clone()
        }
    }

    /// `SwitchToggleStyle(tint: .red)`, `LinearProgressViewStyle(tint: .orange)`.
    fn style_tint(&mut self, style: Option<&Value>, e: &mut Env) {
        if let Some(Value::Native(n)) = style
            && let Some(tint) = n.arg("tint").cloned()
            && let Some(c) = self.color_of(&tint, e)
        {
            e.tint = Some(c);
        }
    }

    /// Builds a builder argument (`content:`, `label:`).
    pub(crate) fn build_arg(&mut self, v: &Value, env: &Env, path: &str) -> Vec<NodeId> {
        let content = self.content_value(v);
        self.build(&content, env, path)
    }

    /// Flattens builder content into its elements (tuple views, conditionals, groups,
    /// `ForEach` rows), each with its identity path.
    pub(crate) fn flatten(&mut self, v: &Value, path: &str, out: &mut Vec<(Value, String)>) {
        if out.len() > MAX_ROWS * 4 || self.depth > MAX_BUILD_DEPTH {
            return;
        }
        match v {
            Value::Native(n) if n.recv.is_none() => match (&*n.ty, &*n.member) {
                ("TupleView" | "_ConditionalContent", _) | ("ForEach", "array") => {
                    for (i, c) in children_of(n).iter().enumerate() {
                        self.flatten(c, &format!("{path}/{i}"), out);
                    }
                }
                ("Group", "init") => {
                    if let Some(c) = n.arg("content") {
                        let content = self.content_value(c);
                        self.flatten(&content, &format!("{path}/Group"), out);
                    }
                }
                ("ForEach", "init") => {
                    for (row, p) in self.rows(n, path) {
                        let first = out.len();
                        self.flatten(&row, &p, out);
                        // The views of the row share its identity.
                        if let Some(id) = self.scrolling.rows.get(&p).cloned() {
                            for (_, q) in out.iter().skip(first).filter(|(_, q)| *q != p) {
                                self.scrolling.rows.insert(q.clone(), id.clone());
                            }
                        }
                    }
                }
                _ => out.push((v.clone(), path.to_owned())),
            },
            Value::Func(_) if self.interp.is_lazy_builder(v) => {
                let content = self.interp.call_closure(v, Vec::new());
                self.flatten(&content, path, out);
            }
            Value::Array(items) => {
                for (i, c) in items.iter().enumerate() {
                    self.flatten(c, &format!("{path}/{i}"), out);
                }
            }
            Value::Void | Value::Nil => {}
            other => out.push((other.clone(), path.to_owned())),
        }
    }

    /// Rows of a `ForEach` / data-driven `List`: `(row view, identity)`.
    pub(crate) fn rows(&mut self, n: &NativeValue, path: &str) -> Vec<(Value, String)> {
        let Some(data) = n.arg("data").cloned() else {
            return Vec::new();
        };
        let id_arg = n.arg("id").cloned();
        let f = n
            .args
            .iter()
            .find(|(k, a)| matches!(&**k, "content" | "rowContent") && matches!(a, Value::Func(_)))
            .map(|(_, a)| a.clone());
        let Some(f) = f else {
            return Vec::new();
        };
        let positional = id_arg.is_none() && matches!(data, Value::Range(_));
        let items = self.interp.for_each_items(&data);
        if items.len() > MAX_ROWS {
            self.diag(
                "view.too-many-rows",
                Severity::Info,
                Category::Layout,
                format!(
                    "A `ForEach` has {} rows; only the first {MAX_ROWS} are rendered.",
                    items.len()
                ),
            );
        }
        let mut out = Vec::new();
        let mut used = BTreeSet::new();
        for (i, item) in items.into_iter().take(MAX_ROWS).enumerate() {
            let id = self.interp.row_identity(&item, id_arg.as_ref());
            let key = id
                .as_ref()
                .map(|id| self.interp.describe_value(id))
                .filter(|k| used.insert(k.clone()))
                .unwrap_or_else(|| format!("#{i}"));
            let row = self.interp.call_closure(&f, vec![item]);
            let path = format!("{path}/[{key}]");
            if let Some(value) = id {
                // iOS counts the rows of `ForEach(2..<9)`: the tag of the first one is 0.
                let tag = if positional {
                    Value::Int(i64::try_from(i).unwrap_or(i64::MAX))
                } else {
                    value.clone()
                };
                let id = Identity {
                    value,
                    positional,
                    tag,
                };
                self.scrolling.rows.insert(path.clone(), id);
            }
            out.push((row, path));
        }
        out
    }

    /// The tag SwiftUI gives to the views of a `ForEach` that have none: the identity of their
    /// element, or the position in a range. `path` is one that [`Self::flatten`] gave.
    pub(crate) fn implicit_tag(&self, path: &str) -> Option<Value> {
        self.scrolling.rows.get(path).map(|id| id.tag.clone())
    }

    /// A user view: `@State` re-bound by identity, then its `body`.
    fn user_view(&mut self, v: &Value, env: &Env, path: &str) -> Vec<NodeId> {
        let name = self
            .interp
            .user_view_name(v)
            .map_or_else(|| "View".to_owned(), |n| n.to_string());
        let path = format!("{path}:{name}");
        let outer_values = self.interp.set_environment(env.values.clone());
        let kids = self.user_view_in_environment(v, env, &path, &name);
        self.interp.set_environment(outer_values);
        kids
    }

    /// `v` (a view, a view modifier, a style) with what it reads from the environment, and
    /// its queries run.
    pub(crate) fn inject(&mut self, v: &Value, env: &Env) -> Value {
        let v = self.inject_objects(v, env);
        self.interp.refresh_environment(&v)
    }

    /// `v` with its `@State` storage, kept by identity: what it was given, then bound.
    pub(crate) fn bind_state(&mut self, v: Value, path: &str) -> Value {
        if let Some(cells) = self.store.get(path) {
            let v = self.interp.with_state_cells(&v, cells);
            self.live_states.insert(path.to_owned());
            return v;
        }
        let mut cells = self.interp.state_cells(&v);
        // `@AppStorage("key")`: one cell per key, shared by every view.
        for (name, key) in self.interp.app_storage_keys(&v) {
            if let Some(slot) = cells.iter_mut().find(|(n, _)| *n == name) {
                match self.ui.app_storage.get(&key) {
                    Some(shared) => slot.1 = Rc::clone(shared),
                    None => {
                        self.ui.app_storage.insert(key, Rc::clone(&slot.1));
                    }
                }
            }
        }
        self.live_states.insert(path.to_owned());
        if cells.is_empty() {
            return v;
        }
        self.restore_state(path, &cells);
        let bound = self.interp.with_state_cells(&v, &cells);
        self.store.insert(path.to_owned(), cells);
        bound
    }

    /// `.modifier(M())` where `M` keeps state or reads the environment: its
    /// `body(content:)`, evaluated here like the body of a view.
    fn view_modifier(&mut self, m: &Value, base: &Value, env: &Env, path: &str) -> Vec<NodeId> {
        let name = self
            .interp
            .type_name_of(m)
            .map_or_else(|| "ViewModifier".to_owned(), |n| n.to_string());
        let path = format!("{path}.{name}");
        let outer_values = self.interp.set_environment(env.values.clone());
        let m = self.inject(m, env);
        let m = self.bind_state(m, &path);
        let body = self
            .interp
            .call_method(&m, "body", vec![("content", base.clone())]);
        let kids = self.build(&body, env, &path);
        self.interp.set_environment(outer_values);
        kids
    }

    fn user_view_in_environment(
        &mut self,
        v: &Value,
        env: &Env,
        path: &str,
        name: &str,
    ) -> Vec<NodeId> {
        let v = self.inject(v, env);
        if self.view_stack.iter().any(|a| same_view_inputs(a, &v)) {
            // Its body would contain itself again, forever (SwiftUI never finishes either):
            // stop here instead of expanding up to the node budget.
            self.diag(
                "runtime.recursion",
                Severity::Error,
                Category::Runtime,
                format!(
                    "`{name}` contains itself with the same inputs, so its body never ends; the inner one renders as a placeholder."
                ),
            );
            return vec![self.placeholder(&format!("Recursive {name}"), env, path)];
        }
        let created = v.clone();
        let v = self.bind_state(v, path);
        let body = self.interp.view_body(&v);
        self.view_stack.push(created);
        let kids = self.build(&body, env, path);
        self.view_stack.pop();
        if kids.len() == 1
            && let Some(&k) = kids.first()
        {
            let mut n = ViewNode::new(path.to_owned(), name, Kind::Passthrough, Draw::None);
            n.children.push(k);
            return vec![self.push(n)];
        }
        kids
    }

    /// Records the initial values of a view's fresh state cells and, after a hot reload,
    /// puts back the values the previous version of the program held for this identity
    /// (only when the property's initial value and the kind of value are unchanged).
    fn restore_state(&mut self, path: &str, cells: &StateCells) {
        let initials: Vec<(Rc<str>, String)> = cells
            .iter()
            .map(|(n, c)| {
                let v = c.borrow().clone();
                (Rc::clone(n), self.interp.describe_value(&v))
            })
            .collect();
        if let Some(seed) = self.ui.seed.remove(path) {
            for (name, initial, value) in seed {
                let Some((_, cell)) = cells.iter().find(|(n, _)| *n == name) else {
                    self.ui.adopted.1 += 1;
                    continue;
                };
                let unchanged = initials.iter().any(|(n, d)| *n == name && *d == initial);
                if unchanged && swiftpeek_interp::same_shape(&value, &cell.borrow()) {
                    *cell.borrow_mut() = value;
                    self.ui.adopted.0 += 1;
                } else {
                    self.ui.adopted.1 += 1;
                }
            }
        }
        self.ui.initials.insert(path.to_owned(), initials);
    }

    /// User view `v` with its environment objects injected (`@EnvironmentObject`,
    /// `@Environment(Model.self)`); a missing object stays a placeholder, with a warning.
    fn inject_objects(&mut self, v: &Value, env: &Env) -> Value {
        let pending = self.interp.pending_injections(v);
        if pending.is_empty() {
            return v.clone();
        }
        let mut values = Vec::new();
        for (i, ty) in pending {
            match env.objects.iter().rev().find(|(t, _)| *t == ty) {
                Some((_, obj)) => values.push((i, obj.clone())),
                None if self.interp.takes_no_object(v, i) => values.push((i, Value::Nil)),
                None => {
                    let view = self
                        .interp
                        .user_view_name(v)
                        .map_or_else(String::new, |n| n.to_string());
                    self.diag(
                        "runtime.missing-environment-object",
                        Severity::Warning,
                        Category::Runtime,
                        format!(
                            "`{view}` reads an environment object of type `{ty}` that no ancestor provides with `.environmentObject(_:)` / `.environment(_:)`; it renders as a placeholder."
                        ),
                    );
                    values.push((
                        i,
                        self.interp
                            .opaque_value(format!("Missing environment object `{ty}`")),
                    ));
                }
            }
        }
        self.interp.with_fields(v, values)
    }

    /// A placeholder node (flexible, light gray, with a label).
    pub(crate) fn placeholder(&mut self, label: &str, env: &Env, path: &str) -> NodeId {
        let mut n = ViewNode::new(
            format!("{path}:Placeholder"),
            "Placeholder",
            Kind::Flexible,
            Draw::Placeholder {
                label: label.to_owned(),
                dark: env.scheme == Scheme::Dark,
            },
        );
        n.props.push(("label".to_owned(), quote(label)));
        // A map goes on under the bars and to the screen edges by itself.
        if label == "Map" {
            n.ignores_safe_area = Edges::ALL;
        }
        self.push(n)
    }

    /// A text with images in it: its parts in a row, on one baseline (the images do not flow
    /// from line to line with the words).
    fn text_with_images(&mut self, text: &str, env: &Env, path: &str) -> NodeId {
        let mut kids = Vec::new();
        let mut run = String::new();
        let mut plain = String::new();
        for (i, c) in text.char_indices() {
            let Some(image) = self.interp.image_in_text(c).cloned() else {
                run.push(c);
                plain.push(c);
                continue;
            };
            if !run.is_empty() {
                let part = std::mem::take(&mut run);
                kids.push(self.text_node(&part, env, &format!("{path}/{i}")));
            }
            kids.extend(self.build(&image, env, &format!("{path}/{i}/image")));
        }
        if !run.is_empty() {
            kids.push(self.text_node(&run, env, &format!("{path}/end")));
        }
        let id = self.hstack(
            &format!("{path}:Text"),
            kids,
            Some(0.0),
            VAlign::FirstBaseline,
        );
        if let Some(n) = self.tree.nodes.get_mut(id) {
            n.name = "Text".to_owned();
            n.props = vec![(String::new(), quote(plain.trim()))];
        }
        id
    }

    /// A text leaf.
    pub(crate) fn text_node(&mut self, text: &str, env: &Env, path: &str) -> NodeId {
        let text = match env.uppercase {
            Some(true) => text.to_uppercase(),
            Some(false) => text.to_lowercase(),
            None => text.to_owned(),
        };
        if text.chars().any(|c| self.interp.image_in_text(c).is_some()) {
            return self.text_with_images(&text, env, path);
        }
        let mut n = ViewNode::new(
            format!("{path}:Text"),
            "Text",
            Kind::Leaf,
            Draw::Text(TextDraw {
                text: text.clone(),
                font: env.font_spec(),
                fill: env.foreground_fill(),
                align: env.resolved_text_align(),
                line_limit: env.line_limit,
                min_scale: env.min_scale,
                underline: env.underline,
                strikethrough: env.strikethrough,
                line_fills: env.line_fills.clone(),
            }),
        );
        n.props.push((String::new(), quote(&text)));
        self.push(n)
    }

    /// Builds `base` in environment `e` changed from `outer`. When a value the program reads
    /// changes (layout direction, locale, Dynamic Type size), the interpreter reads the new
    /// one while the subtree is built; a direction change marks the subtree's first nodes.
    fn build_in_environment(
        &mut self,
        base: &Value,
        outer: &Env,
        e: &Env,
        path: &str,
    ) -> Vec<NodeId> {
        let reads_change = e.rtl != outer.rtl
            || !std::ptr::eq(e.locale, outer.locale)
            || e.dynamic_type != outer.dynamic_type;
        let saved = reads_change.then(|| {
            let saved = self.interp.env_reads();
            self.interp.set_locale(e.locale, e.rtl);
            self.interp
                .set_dynamic_type(e.dynamic_type.as_str(), e.dynamic_type.uikit_name());
            saved
        });
        let nodes = self.build(base, e, path);
        if let Some(saved) = saved {
            self.interp.set_env_reads(saved);
        }
        if e.rtl != outer.rtl {
            for &k in &nodes {
                if let Some(n) = self.tree.nodes.get_mut(k) {
                    n.rtl = Some(e.rtl);
                }
            }
        }
        nodes
    }

    /// An SF Symbol leaf sized from the font with the measured metrics of its name
    /// ([`symbol_size`]), rounded up to the pixel like the iOS Simulator.
    pub(crate) fn symbol_node(
        &mut self,
        name: &str,
        env: &Env,
        path: &str,
        fill: Option<Fill>,
    ) -> NodeId {
        let spec = env.font_spec();
        let m = symbol_size(name, spec.size, spec.weight, env.image_scale);
        let px =
            |v: f32| ((v.max(1.0) * self.scale - 0.05).ceil() / self.scale).max(1.0 / self.scale);
        let (width, height) = (px(m.width), px(m.height));
        let baseline = if m.height > 0.0 {
            (m.baseline / m.height).clamp(0.0, 1.0)
        } else {
            UNMEASURED_SYMBOL_BASELINE
        };
        let mut n = ViewNode::new(
            format!("{path}:Image"),
            "Image",
            Kind::Leaf,
            Draw::Symbol {
                name: if env.rtl {
                    mirrored_symbol(name)
                } else {
                    name.to_owned()
                },
                fill: fill.unwrap_or_else(|| match &env.secondary_style {
                    Some(s) if name.ends_with(".fill") => s.clone(),
                    _ => env.foreground_fill(),
                }),
                weight: spec.weight,
                baseline,
            },
        );
        n.props.push(("systemName".to_owned(), quote(name)));
        n.intrinsic = Some(Size::new(width, height));
        self.push(n)
    }

    /// A shape view filled with the current foreground.
    pub(crate) fn shape_node(
        &mut self,
        shape: ShapeKind,
        fill: Option<Fill>,
        path: &str,
        name: &str,
    ) -> NodeId {
        // SwiftUI's `Circle` answers the largest square that fits the proposal, so in a stack
        // it leaves the rest of the width to its siblings.
        let layout = match shape {
            ShapeKind::Circle | ShapeKind::Arc { circle: true, .. } => Kind::Square,
            _ => Kind::Flexible,
        };
        let mut n = ViewNode::new(
            format!("{path}:{name}"),
            name,
            layout,
            Draw::Shape {
                shape,
                fill,
                stroke: None,
                style: None,
            },
        );
        if let ShapeKind::RoundedRect { radius, .. } = shape {
            n.props.push(("cornerRadius".to_owned(), num(radius)));
        }
        self.push(n)
    }

    /// Applies a modifier to `base`.
    /// The `.layoutValue` pairs of subview `id` of a custom layout: on it or on the nearest
    /// view it wraps alone (`.layoutValue(…).padding()`).
    pub(crate) fn layout_values_of(&self, mut id: NodeId) -> Vec<(String, Value)> {
        loop {
            if let Some(v) = self.layout_values.get(&id) {
                return v.clone();
            }
            match self.tree.nodes.get(id).map(|n| n.children.as_slice()) {
                Some(&[only]) => id = only,
                _ => return Vec::new(),
            }
        }
    }

    fn modifier(&mut self, n: &NativeValue, base: &Value, env: &Env, path: &str) -> Vec<NodeId> {
        let member: &str = &n.member;
        let first = n.args.first().map(|(_, a)| a.clone());
        if let Some(kids) = self.gesture_modifier(n, member, base, env, path) {
            return kids;
        }
        if let Some(kids) = self.drag_modifier(n, member, base, env, path) {
            return kids;
        }
        if let Some(kids) = self.scroll_modifier(n, member, base, env, path) {
            return kids;
        }
        if let Some(kids) = self.animation_modifier(n, member, base, env, path) {
            return kids;
        }
        if let Some(kids) = self.preference_modifier(n, member, base, env, path) {
            return kids;
        }
        if let Some(kids) = self.chart_modifier(n, member, base, env, path) {
            return kids;
        }
        if let Some(kids) = self.interactive_modifier(n, member, base, env, path) {
            return kids;
        }
        // Environment modifiers.
        let mut e = env.clone();
        let env_change = match member {
            "font" => {
                let mut issues = Vec::new();
                let fonts = self.assets.fonts();
                let resolved = first
                    .as_ref()
                    .and_then(|v| style::font(v, &fonts, &mut issues));
                self.style_issues(issues);
                match resolved {
                    Some(f) => {
                        e.font.base = f.base;
                        e.font.face = f.face;
                        if f.weight.is_some() {
                            e.font.weight = f.weight;
                        }
                        if f.design.is_some() {
                            e.font.design = f.design;
                        }
                        e.font.italic |= f.italic;
                        e.font.monospaced_digits |= f.monospaced_digits;
                    }
                    None if matches!(first, Some(Value::Nil)) => e.font = FontDesc::default(),
                    None => {}
                }
                true
            }
            "fontWeight" => {
                e.font.weight = first.as_ref().and_then(style::weight);
                true
            }
            "dynamicTypeSize" => {
                if let Some(v) = first.as_ref() {
                    e.dynamic_type = style::clamp_dynamic_type(v, e.dynamic_type);
                }
                true
            }
            "fontDesign" => {
                e.font.design = first.as_ref().and_then(style::design);
                true
            }
            "bold" => {
                if !matches!(first, Some(Value::Bool(false))) {
                    e.font.weight = Some(e.font.weight.unwrap_or(400.0).max(700.0));
                }
                true
            }
            "italic" => {
                e.font.italic = !matches!(first, Some(Value::Bool(false)));
                true
            }
            "monospacedDigit" => {
                e.font.monospaced_digits = true;
                true
            }
            "monospaced" => {
                e.font.design = Some(Design::Monospaced);
                true
            }
            "kerning" | "tracking" => {
                e.tracking += first.as_ref().and_then(number).unwrap_or(0.0);
                true
            }
            "lineSpacing" => {
                e.line_spacing = first.as_ref().and_then(number).unwrap_or(0.0).max(0.0);
                true
            }
            "headerProminence" => {
                e.prominent_headers = first
                    .as_ref()
                    .is_some_and(|v| member_name(Some(v)).as_deref() == Some("increased"));
                true
            }
            "underline" => {
                e.underline = !matches!(first, Some(Value::Bool(false)));
                e.line_fills[0] = n.arg("color").and_then(|c| self.fill_of(c, env));
                true
            }
            "strikethrough" => {
                e.strikethrough = !matches!(first, Some(Value::Bool(false)));
                e.line_fills[1] = n.arg("color").and_then(|c| self.fill_of(c, env));
                true
            }
            "foregroundStyle" | "foregroundColor" => {
                e.quiet_foreground = false;
                match first.as_ref() {
                    Some(Value::Nil) | None => e.foreground = None,
                    Some(s) => {
                        if let Some(f) = self.fill_of(s, env) {
                            e.foreground = Some(f);
                        }
                    }
                }
                // `foregroundStyle(primary, secondary)`: filled symbols (a shape with the mark
                // knocked out) take the secondary style, like palette rendering.
                e.secondary_style = match n.args.get(1).map(|a| a.1.clone()) {
                    Some(s) => self.fill_of(&s, env),
                    None => None,
                };
                true
            }
            "tint" | "accentColor" => {
                e.tint = first
                    .as_ref()
                    .and_then(|c| self.color_of(c, env))
                    .or(env.tint);
                true
            }
            "backgroundStyle" => {
                e.background = first.as_ref().and_then(|s| self.fill_of(s, env));
                true
            }
            "contentMargins" => {
                if member_name(n.arg("placement")).as_deref() != Some("scrollIndicators") {
                    let i = padding_insets(n);
                    let m = &mut e.content_margins;
                    m.top += i.top;
                    m.leading += i.leading;
                    m.bottom += i.bottom;
                    m.trailing += i.trailing;
                }
                true
            }
            "disabled" => {
                if !matches!(first, Some(Value::Bool(false))) && !e.disabled {
                    e.disabled = true;
                    self.set_value(&mut e, "isEnabled", Value::Bool(false));
                }
                true
            }
            "lineLimit" => {
                e.line_limit = match first.as_ref() {
                    Some(Value::Int(i)) => usize::try_from(*i).ok().filter(|l| *l > 0),
                    Some(Value::Range(r)) => r
                        .int_bounds()
                        .and_then(|(_, hi)| usize::try_from(hi.saturating_sub(1)).ok()),
                    _ => None,
                };
                e.line_min = match (first.as_ref(), n.arg("reservesSpace")) {
                    (Some(Value::Range(r)), _) => r
                        .int_bounds()
                        .and_then(|(lo, _)| usize::try_from(lo).ok())
                        .unwrap_or(1),
                    (_, Some(Value::Bool(true))) => e.line_limit.unwrap_or(1),
                    _ => 1,
                }
                .clamp(1, 1000);
                true
            }
            "minimumScaleFactor" => {
                let factor = first.as_ref().and_then(number);
                e.min_scale = factor.unwrap_or(1.0).clamp(0.01, 1.0);
                true
            }
            "multilineTextAlignment" => {
                e.text_align = match first
                    .as_ref()
                    .and_then(native)
                    .map(|n| n.member.to_string())
                    .as_deref()
                {
                    Some("center") => TextAlign::Center,
                    Some("trailing") => TextAlign::Trailing,
                    _ => TextAlign::Leading,
                };
                true
            }
            "textCase" => {
                e.uppercase = match first
                    .as_ref()
                    .and_then(native)
                    .map(|n| n.member.to_string())
                    .as_deref()
                {
                    Some("uppercase") => Some(true),
                    Some("lowercase") => Some(false),
                    _ => None,
                };
                true
            }
            "buttonStyle" => {
                let style = first
                    .as_ref()
                    .and_then(native)
                    .map(|n| n.member.to_string());
                e.custom_button = None;
                e.button_style = match style.as_deref() {
                    Some("bordered") => ButtonStyle::Bordered,
                    Some("borderedProminent") => ButtonStyle::Prominent,
                    Some("glass") => ButtonStyle::Glass,
                    Some("glassProminent") => ButtonStyle::GlassProminent,
                    Some("plain") => ButtonStyle::Plain,
                    Some("borderless") => ButtonStyle::Borderless,
                    Some(_) => ButtonStyle::Automatic,
                    None => {
                        match first.as_ref() {
                            Some(v) if self.interp.has_member(v, "makeBody") => {
                                e.custom_button = Some(v.clone());
                            }
                            _ => self.diag(
                                "view.unsupported-style",
                                Severity::Info,
                                Category::Layout,
                                "This button style has no `makeBody(configuration:)`; buttons use the default style.".to_owned(),
                            ),
                        }
                        ButtonStyle::Automatic
                    }
                };
                true
            }
            "listStyle" => {
                e.list_style = match member_name(first.as_ref()).as_deref() {
                    Some("plain") => ListStyle::Plain,
                    Some("grouped") => ListStyle::Grouped,
                    _ => ListStyle::InsetGrouped,
                };
                true
            }
            "pickerStyle" => {
                e.picker_style = match member_name(first.as_ref()).as_deref() {
                    Some("segmented" | "palette") => PickerStyle::Segmented,
                    Some("inline" | "radioGroup") => PickerStyle::Inline,
                    Some("wheel") => PickerStyle::Wheel,
                    Some("navigationLink") => PickerStyle::Navigation,
                    _ => PickerStyle::Menu,
                };
                true
            }
            "toggleStyle" => {
                e.toggle_style = match member_name(first.as_ref()).as_deref() {
                    Some("button") => ToggleStyle::Button,
                    _ => ToggleStyle::Switch,
                };
                self.style_tint(first.as_ref(), &mut e);
                true
            }
            "textFieldStyle" => {
                e.rounded_fields = member_name(first.as_ref()).as_deref() == Some("roundedBorder");
                true
            }
            "progressViewStyle" => {
                e.progress_style = match member_name(first.as_ref()).as_deref() {
                    Some("linear") => ProgressStyle::Linear,
                    Some("circular") => ProgressStyle::Circular,
                    _ => ProgressStyle::Automatic,
                };
                self.style_tint(first.as_ref(), &mut e);
                true
            }
            "gaugeStyle" => {
                e.gauge_circular =
                    member_name(first.as_ref()).is_some_and(|m| m.starts_with("accessoryCircular"));
                true
            }
            "labelStyle" => {
                e.label_style = match member_name(first.as_ref()).as_deref() {
                    Some("titleAndIcon") => LabelStyle::TitleAndIcon,
                    Some("titleOnly") => LabelStyle::TitleOnly,
                    Some("iconOnly") => LabelStyle::IconOnly,
                    _ => LabelStyle::Automatic,
                };
                true
            }
            "controlSize" => {
                e.control_size = match member_name(first.as_ref()).as_deref() {
                    Some("mini") => 0,
                    Some("small") => 1,
                    Some("large") => 3,
                    Some("extraLarge") => 4,
                    _ => 2,
                };
                true
            }
            "tabViewStyle" => {
                e.page_tabs = member_name(first.as_ref()).as_deref() == Some("page");
                e.page_dots_hidden = first
                    .as_ref()
                    .and_then(native)
                    .and_then(|n| member_name(n.arg("indexDisplayMode")))
                    .as_deref()
                    == Some("never");
                true
            }
            "indexViewStyle" => {
                e.page_dots_background = first
                    .as_ref()
                    .and_then(native)
                    .and_then(|n| n.args.first().map(|a| a.1.clone()))
                    .and_then(|m| member_name(Some(&m)))
                    .as_deref()
                    == Some("always");
                true
            }
            "scrollContentBackground" => {
                e.hide_list_background = member_name(first.as_ref()).as_deref() == Some("hidden");
                true
            }
            "listRowBackground" => {
                if let Some(f) = first.as_ref().and_then(|v| self.fill_of(v, env)) {
                    self.row.background = Some(f);
                }
                true
            }
            "listRowInsets" => {
                self.row.insets = first.as_ref().and_then(style::insets);
                true
            }
            "listRowSeparator" => {
                self.row.separator_hidden |=
                    member_name(first.as_ref()).as_deref() == Some("hidden");
                true
            }
            "badge" => {
                self.row.badge = match first.as_ref() {
                    Some(Value::Int(0)) | Some(Value::Nil) | None => None,
                    Some(Value::Str(s)) => Some(s.to_string()),
                    Some(v) => {
                        let s = text_of_value(self.interp, v);
                        (!s.is_empty()).then_some(s)
                    }
                };
                true
            }
            "presentationDetents" => {
                self.detent = match n.arg("selection") {
                    Some(b @ Value::Binding(_)) => {
                        let v = self.interp.read_binding(&b.clone());
                        crate::present::detent(&v)
                    }
                    _ => match first.as_ref() {
                        Some(Value::Set(all) | Value::Array(all)) => all
                            .iter()
                            .filter_map(crate::present::detent)
                            .min_by(|a, b| a.height(800.0).total_cmp(&b.height(800.0))),
                        _ => None,
                    },
                };
                true
            }
            "presentationDragIndicator" => {
                self.drag_indicator = member_name(first.as_ref()).as_deref() == Some("visible");
                true
            }
            "navigationBarTitleDisplayMode" => {
                if let Some(m) = member_name(first.as_ref()) {
                    self.nav_inline.get_or_insert(m == "inline");
                }
                true
            }
            "toolbar"
            | "toolbarVisibility"
            | "navigationBarHidden"
            | "toolbarBackground"
            | "toolbarBackgroundVisibility"
            | "toolbarColorScheme"
                if n.arg("content").is_none() =>
            {
                self.bar_options(n, member, env);
                true
            }
            "statusBarHidden" | "statusBar" => {
                self.chrome.status |= !matches!(first, Some(Value::Bool(false)));
                true
            }
            "persistentSystemOverlays" => {
                self.chrome.home |= member_name(first.as_ref()).as_deref() == Some("hidden");
                true
            }
            "toolbar" => {
                if let Some(content) = first.as_ref().filter(|f| self.interp.is_lazy_builder(f)) {
                    let content = content.clone();
                    self.collect_toolbar(&content, path);
                }
                true
            }
            "labelsHidden" => {
                e.labels_hidden = true;
                true
            }
            "searchable" => {
                let prompt = match n.arg("prompt") {
                    Some(Value::Str(s)) => s.to_string(),
                    Some(Value::Native(t)) if &*t.ty == "Text" => text_content(self.interp, t),
                    _ => "Search".to_owned(),
                };
                let binding = n
                    .arg("text")
                    .filter(|b| matches!(b, Value::Binding(_)))
                    .cloned();
                self.search.get_or_insert(Search { prompt, binding });
                true
            }
            "buttonBorderShape" => {
                e.capsule_buttons = first
                    .as_ref()
                    .and_then(native)
                    .is_some_and(|n| &*n.member == "capsule");
                true
            }
            "imageScale" => {
                e.image_scale = match first
                    .as_ref()
                    .and_then(native)
                    .map(|n| n.member.to_string())
                    .as_deref()
                {
                    Some("small") => IMAGE_SCALE_SMALL,
                    Some("large") => IMAGE_SCALE_LARGE,
                    _ => 1.0,
                };
                true
            }
            "navigationBarItems" => {
                for (side, placement) in [
                    ("leading", "navigationBarLeading"),
                    ("trailing", "navigationBarTrailing"),
                ] {
                    if let Some(content) = n.arg(side) {
                        self.toolbar.push(ToolbarEntry {
                            placement: placement.to_owned(),
                            content: content.clone(),
                            path: format!("{path}|{side}"),
                        });
                    }
                }
                true
            }
            "preferredColorScheme" | "colorScheme" => {
                if let Some(s) = first.as_ref().and_then(native) {
                    e.scheme = if &*s.member == "dark" {
                        Scheme::Dark
                    } else {
                        Scheme::Light
                    };
                    if member == "preferredColorScheme" && self.hidden_tab == 0 {
                        self.preferred.get_or_insert(e.scheme);
                    }
                }
                true
            }
            "modelContext" | "modelContainer" => {
                if let Some(context) = self.model_context(n, member, path) {
                    self.set_value(&mut e, "modelContext", context);
                }
                true
            }
            "transformEnvironment" => {
                if let (Some(key), Some(f)) = (first.as_ref(), n.args.get(1).map(|a| &a.1)) {
                    let changed = self
                        .interp
                        .environment_transformed(e.values.as_ref(), key, f);
                    e.values = Some(changed);
                }
                true
            }
            "environment" => {
                let key = n.args.first().map(|a| &a.1);
                if let (Some(key @ Value::KeyPath(_)), Some(v)) = (key, n.args.get(1)) {
                    let values = self
                        .interp
                        .environment_with(e.values.as_ref(), key, v.1.clone());
                    e.values = Some(values);
                }
                // The keys that are also modifiers: `\.font`, `\.lineLimit`…
                if let (Some(Value::KeyPath(kp)), Some((_, v))) = (key, n.args.get(1))
                    && let [swiftpeek_interp::value::PathComp::Member(key)] = kp.comps.as_slice()
                    && let Some((alias, value)) = key_as_modifier(key, v)
                {
                    let args = vec![(Rc::from("value"), value)];
                    let alias = NativeValue {
                        ty: Rc::from("View"),
                        member: Rc::from(alias),
                        recv: None,
                        args,
                        site: None,
                    };
                    return self.modifier(&alias, base, &e, path);
                }
                if let (Some(Value::KeyPath(_)), Some(v)) = (key, n.args.get(1).map(|a| &a.1))
                    && let Some(s) = native(v)
                {
                    match &*s.ty {
                        "ColorScheme" => {
                            e.scheme = if &*s.member == "dark" {
                                Scheme::Dark
                            } else {
                                Scheme::Light
                            };
                        }
                        "LayoutDirection" => e.rtl = &*s.member == "rightToLeft",
                        "Locale" => {
                            if let Some((_, Value::Str(id))) =
                                s.args.iter().find(|(k, _)| &**k == "identifier")
                            {
                                match swiftpeek_interp::locale::by_id(id) {
                                    Some(l) => e.locale = l,
                                    None => self.diag(
                                        "environment.unknown-locale",
                                        Severity::Info,
                                        Category::Runtime,
                                        format!(
                                            "Locale `{id}` has no formatting data in SwiftPeek; \
                                             the surrounding locale is used."
                                        ),
                                    ),
                                }
                            }
                        }
                        _ => {}
                    }
                }
                true
            }
            "navigationTitle" | "navigationBarTitle" => {
                if member == "navigationBarTitle"
                    && member_name(n.arg("displayMode")).as_deref() == Some("inline")
                {
                    self.nav_inline.get_or_insert(true);
                }
                if let Some(t) = first.as_ref() {
                    let t = self.interp.read_binding(t);
                    let title = match &t {
                        Value::Str(s) => s.to_string(),
                        other => text_of_value(self.interp, other),
                    };
                    self.nav_title.get_or_insert(title);
                }
                true
            }
            _ => false,
        };
        if env_change {
            return self.build_in_environment(base, env, &e, path);
        }
        if is_semantic_modifier(member) {
            return self.build(base, env, path);
        }
        if member == "modifier"
            && let Some(m @ Value::Struct(_)) = first.as_ref()
        {
            return self.view_modifier(m, base, env, path);
        }
        if member == "id" {
            let key = first
                .as_ref()
                .map(|v| self.interp.describe_value(v))
                .unwrap_or_default();
            let kids = self.build(base, env, &format!("{path}#id={key}"));
            if let Some(id) = first {
                let id = Identity {
                    tag: id.clone(),
                    value: id,
                    positional: false,
                };
                self.scrolling.identify(kids.first(), id);
            }
            return kids;
        }
        if member == "containerShape"
            && let Some(shape) = first.as_ref()
        {
            // The node first: the shapes inside need its frame.
            let w = self.container(
                &format!("{path}|.containerShape"),
                ".containerShape",
                Kind::Passthrough,
                Vec::new(),
            );
            let mut e = env.clone();
            e.container = Some(Rc::new(crate::shapes::Container {
                shape: shape.clone(),
                node: w,
            }));
            let kids = self.build(base, &e, path);
            if let (&[kid], Some(node)) = (&kids[..], self.tree.nodes.get_mut(w)) {
                node.children.push(kid);
                return vec![w];
            }
            return kids;
        }
        // Modifiers that change the node they apply to.
        let kids = if member == "background" {
            let style = first.as_ref().and_then(|s| self.fill_of(s, env));
            e.on_material = matches!(style, Some(Fill::Material { .. }));
            self.build(base, &e, path)
        } else {
            self.build(base, env, path)
        };
        match member {
            "resizable" => {
                for &k in &kids {
                    if let Some(node) = self.tree.nodes.get_mut(k)
                        && matches!(node.draw, Draw::Image { .. } | Draw::Symbol { .. })
                    {
                        node.layout = Kind::Flexible;
                        node.props.push(("resizable".to_owned(), "true".to_owned()));
                    }
                }
                return kids;
            }
            // `.interpolation(.none)`: sharp pixels, however large the frame.
            "interpolation" if member_name(first.as_ref()).as_deref() == Some("none") => {
                for &k in &kids {
                    if let Some(Draw::Image { image }) = self.tree.nodes.get(k).map(|n| &n.draw)
                        && let Some(crate::tree::ImageDraw::Raster { image, .. }) =
                            self.tree.images.get_mut(*image)
                    {
                        *image = crate::views::enlarged(image);
                    }
                }
                return kids;
            }
            "renderingMode" => {
                // `.template` draws the image in the foreground style, `.original` in its
                // own colors (SF Symbols keep their single color either way).
                let template = match first.as_ref().and_then(native) {
                    Some(m) if &*m.member == "template" => Some(true),
                    Some(m) if &*m.member == "original" => Some(false),
                    _ => None,
                };
                if let Some(template) = template {
                    let fill = env.foreground_fill();
                    for &k in &kids {
                        let image = match self.tree.nodes.get(k).map(|n| &n.draw) {
                            Some(Draw::Image { image }) => *image,
                            _ => continue,
                        };
                        match self.tree.images.get_mut(image) {
                            Some(crate::tree::ImageDraw::Raster { image, original }) => {
                                *image = if template {
                                    crate::views::tinted(original, fill.main_color())
                                } else {
                                    std::sync::Arc::clone(original)
                                };
                            }
                            Some(crate::tree::ImageDraw::Vector { tint, .. }) => {
                                *tint = template.then(|| fill.clone());
                            }
                            None => {}
                        }
                    }
                }
                return kids;
            }
            "interpolation" | "antialiased" | "symbolRenderingMode" | "symbolVariant" => {
                return kids;
            }
            "trim" => {
                // Arguments are keyed by parameter name (`trim(from startFraction:…)`).
                let arg = |names: [&str; 2]| names.iter().find_map(|k| n.arg(k)).and_then(number);
                let from = arg(["startFraction", "from"]).unwrap_or(0.0);
                let to = arg(["endFraction", "to"]).unwrap_or(1.0);
                for &k in &kids {
                    let Some(Draw::Shape { shape, .. }) = self.tree.nodes.get(k).map(|n| &n.draw)
                    else {
                        continue;
                    };
                    let t = match shape.trimmed(from, to) {
                        Some(t) => t,
                        None => self.register_shape(Value::Native(Rc::new(n.clone())), env),
                    };
                    self.set_shape(k, t);
                }
                return kids;
            }
            "rotation"
            | "inset"
            | "scale"
            | "size"
            | "transform"
            | "union"
            | "intersection"
            | "subtracting"
            | "symmetricDifference"
                if kids.iter().any(|&k| self.is_shape(k)) =>
            {
                let shape = self.register_shape(Value::Native(Rc::new(n.clone())), env);
                for &k in &kids {
                    self.set_shape(k, shape);
                }
                return kids;
            }
            "rotationEffect"
                if kids.iter().all(|&k| self.is_arc(k))
                    && !kids.is_empty()
                    && first.as_ref().and_then(style::quarter_turns).is_some() =>
            {
                // A trimmed circle turned by quarter turns (the usual progress ring:
                // `.rotationEffect(.degrees(-90))`) only moves its start point.
                if let Some(q) = first.as_ref().and_then(style::quarter_turns) {
                    for &k in &kids {
                        if let Some(node) = self.tree.nodes.get_mut(k)
                            && let Draw::Shape {
                                shape: ShapeKind::Arc { turns, .. },
                                ..
                            } = &mut node.draw
                        {
                            *turns = (*turns + q) % 4;
                        }
                    }
                }
                return kids;
            }
            // A whole number of turns (`.degrees(360)`, the end of a spinning animation): the
            // identity.
            "rotationEffect" if first.as_ref().and_then(style::quarter_turns) == Some(0) => {
                return kids;
            }
            "fill" | "stroke" | "strokeBorder" => {
                let style = n
                    .arg("content")
                    .cloned()
                    .and_then(|s| self.fill_of(&s, env))
                    .unwrap_or_else(|| env.foreground_fill());
                let width = n
                    .arg("lineWidth")
                    .and_then(number)
                    .or_else(|| {
                        n.arg("style")
                            .and_then(native)
                            .and_then(|s| s.arg("lineWidth"))
                            .and_then(number)
                    })
                    .unwrap_or(1.0);
                let line = n
                    .arg("style")
                    .and_then(crate::shapes::stroke_style)
                    .filter(|l| !l.is_plain());
                let even_odd = n.arg("style").and_then(native).is_some_and(|f| {
                    &*f.ty == "FillStyle" && matches!(f.arg("eoFill"), Some(Value::Bool(true)))
                });
                // iOS 17: a filled or stroked shape can be styled again; each style is drawn
                // over the previous ones.
                let over = matches!(base, Value::Native(b)
                    if b.recv.is_some() && matches!(&*b.member, "fill" | "stroke" | "strokeBorder"));
                let mut out = Vec::with_capacity(kids.len());
                for k in kids {
                    out.push(self.styled_shape(
                        k,
                        member,
                        (&style, width),
                        line.as_ref(),
                        (even_odd, over),
                        env,
                    ));
                }
                return out;
            }
            "gridCellColumns" | "gridColumnAlignment" | "gridCellUnsizedAxes" => {
                for &k in &kids {
                    if let Some(node) = self.tree.nodes.get_mut(k) {
                        let mut cell = node.cell.unwrap_or_default();
                        match member {
                            "gridCellColumns" => {
                                let c = first.as_ref().and_then(number).unwrap_or(1.0);
                                cell.columns = c.clamp(1.0, 64.0) as u16;
                                node.props.push(("gridCellColumns".to_owned(), num(c)));
                            }
                            "gridColumnAlignment" => {
                                cell.column_alignment =
                                    first.as_ref().and_then(style::alignment).map(|a| a.h);
                            }
                            _ => {
                                let names: Vec<String> = match &first {
                                    Some(Value::Array(a)) => {
                                        a.iter().filter_map(|v| member_name(Some(v))).collect()
                                    }
                                    other => member_name(other.as_ref()).into_iter().collect(),
                                };
                                let has = |x: &str| names.iter().any(|a| a == x || a == "all");
                                cell.unsized_horizontal |= has("horizontal");
                                cell.unsized_vertical |= has("vertical");
                            }
                        }
                        node.cell = Some(cell);
                    }
                }
                return kids;
            }
            "layoutValue" => {
                if let (Some(key), Some(value)) = (n.arg("key"), n.arg("value")) {
                    let key = type_key(self.interp, key);
                    for &k in &kids {
                        self.layout_values
                            .entry(k)
                            .or_default()
                            .push((key.clone(), value.clone()));
                    }
                }
                return kids;
            }
            "layoutPriority" => {
                let p = first.as_ref().and_then(number).unwrap_or(0.0);
                for &k in &kids {
                    if let Some(node) = self.tree.nodes.get_mut(k) {
                        node.priority = p;
                    }
                }
                return kids;
            }
            "ignoresSafeArea" | "edgesIgnoringSafeArea" => {
                let edges = n.arg("edges").map_or(Edges::ALL, style::edges);
                let edges = if member == "edgesIgnoringSafeArea" {
                    first.as_ref().map_or(Edges::ALL, style::edges)
                } else {
                    edges
                };
                for &k in &kids {
                    if let Some(node) = self.tree.nodes.get_mut(k) {
                        node.ignores_safe_area = node.ignores_safe_area.union(edges);
                        node.extends_content = true;
                    }
                }
                return kids;
            }
            _ => {}
        }
        let mut out = Vec::with_capacity(kids.len());
        for k in kids {
            out.push(self.wrapper(n, member, k, env, path));
        }
        out
    }

    /// Modifiers with behaviour (Stage 6): identifiers, focus and submit, taps, appearance,
    /// changes, presentations, navigation destinations and environment objects. `None` for
    /// the other modifiers.
    #[allow(clippy::too_many_lines)]
    fn interactive_modifier(
        &mut self,
        n: &NativeValue,
        member: &str,
        base: &Value,
        env: &Env,
        path: &str,
    ) -> Option<Vec<NodeId>> {
        let first = n.args.first().map(|(_, a)| a.clone());
        let closure = |key: &str| n.arg(key).filter(|a| matches!(a, Value::Func(_))).cloned();
        let out = match member {
            // `.accessibility(label:)`, the earlier spelling of `.accessibilityLabel(_:)`.
            "accessibility" => {
                let (label, value) = n.args.first()?;
                let mut chars = label.chars();
                let head = chars.next()?.to_ascii_uppercase();
                let member = format!("accessibility{head}{}", chars.as_str());
                let mut alias = n.clone();
                alias.args = vec![(Rc::from("value"), value.clone())];
                return Some(
                    self.interactive_modifier(&alias, &member, base, env, path)
                        .unwrap_or_else(|| self.build(base, env, path)),
                );
            }
            "accessibilityIdentifier" => {
                let kids = self.build(base, env, path);
                if let Some(Value::Str(ident)) = first.as_ref()
                    && let Some(node) = kids.first().and_then(|&k| self.tree.nodes.get_mut(k))
                {
                    node.identifier = Some(ident.to_string());
                }
                kids
            }
            // What VoiceOver reads (Stage 13b): recorded on the view for the accessibility
            // inspector and the UI tree.
            "accessibilityLabel"
            | "accessibilityValue"
            | "accessibilityHint"
            | "accessibilityHidden"
            | "accessibilityAddTraits"
            | "accessibilityRemoveTraits"
            | "accessibilityElement" => {
                let kids = self.build(base, env, path);
                let prop = match member {
                    "accessibilityHidden" => Some((
                        member,
                        (!matches!(first, Some(Value::Bool(false)))).to_string(),
                    )),
                    "accessibilityAddTraits" | "accessibilityRemoveTraits" => {
                        let sign = if member == "accessibilityAddTraits" {
                            "+"
                        } else {
                            "-"
                        };
                        let traits = first.as_ref().map(accessibility_traits).unwrap_or_default();
                        (!traits.is_empty()).then(|| {
                            (
                                "accessibilityTraits",
                                traits
                                    .iter()
                                    .map(|t| format!("{sign}{t}"))
                                    .collect::<Vec<_>>()
                                    .join(" "),
                            )
                        })
                    }
                    "accessibilityElement" => Some((
                        "accessibilityChildren",
                        member_name(n.arg("children")).unwrap_or_else(|| "ignore".to_owned()),
                    )),
                    _ => first.as_ref().map(|v| {
                        let v = self.interp.read_binding(v);
                        (member, text_of_value(self.interp, &v))
                    }),
                };
                if let Some((key, value)) = prop
                    && let Some(node) = kids.first().and_then(|&k| self.tree.nodes.get_mut(k))
                {
                    match node.props.iter_mut().find(|(k, _)| k == key) {
                        // Traits accumulate; the innermost label, value and hint win.
                        Some((_, v)) if key == "accessibilityTraits" => {
                            v.push(' ');
                            v.push_str(&value);
                        }
                        Some(_) => {}
                        None => node.props.push((key.to_owned(), value)),
                    }
                }
                kids
            }
            "onSubmit" => {
                let mut e = env.clone();
                e.on_submit = closure("action").or_else(|| {
                    n.args
                        .iter()
                        .rev()
                        .find(|(_, a)| matches!(a, Value::Func(_)))
                        .map(|(_, a)| a.clone())
                });
                self.build(base, &e, path)
            }
            "focused" => {
                let mut e = env.clone();
                let binding = n
                    .arg("condition")
                    .or_else(|| n.arg("binding"))
                    .or(first.as_ref())
                    .filter(|b| matches!(b, Value::Binding(_)))
                    .cloned();
                if let Some(b) = binding {
                    e.focus = Some((b, n.arg("value").cloned()));
                }
                self.build(base, &e, path)
            }
            "onTapGesture" => {
                let kids = self.build(base, env, path);
                let action = closure("action");
                let mut out = Vec::with_capacity(kids.len());
                for k in kids {
                    let w = self.wrap(k, ".onTapGesture", Kind::Passthrough, Draw::None);
                    self.make_tappable(
                        w,
                        Action::Run {
                            closure: action.clone(),
                            close: None,
                        },
                    );
                    out.push(w);
                }
                out
            }
            "onAppear" | "task" => {
                let kids = self.build(base, env, path);
                if let Some(action) = closure("action")
                    && self.hidden_tab == 0
                {
                    // `task(id:)` restarts when its id changes: the id is part of the key.
                    let id = match n.arg("value") {
                        Some(v) if member == "task" => {
                            let v = v.clone();
                            format!("={}", self.interp.describe_value(&v))
                        }
                        _ => String::new(),
                    };
                    // Two `.task { }` on one view both run.
                    let mut key = format!("{path}|{member}{id}");
                    while self.appear.iter().any(|e| e.key == key) {
                        key.push('+');
                    }
                    self.appear.push(AppearEvent {
                        key,
                        action,
                        scope: self.scope.clone(),
                        task: member == "task",
                    });
                }
                kids
            }
            "onDisappear" => {
                let kids = self.build(base, env, path);
                if let Some(action) = closure("action")
                    && self.hidden_tab == 0
                {
                    let mut key = format!("{path}|onDisappear");
                    while self.disappear.iter().any(|(k, _, _)| *k == key) {
                        key.push('+');
                    }
                    self.disappear.push((key, action, self.scope.clone()));
                }
                kids
            }
            "onReceive" => {
                let kids = self.build(base, env, path);
                if let (Some(publisher), Some(action)) = (n.arg("publisher"), closure("action")) {
                    let mut key = format!("{path}|onReceive");
                    while self.receivers.iter().any(|r| r.key == key) {
                        key.push('+');
                    }
                    self.receivers.push(ReceiveEvent {
                        key,
                        publisher: publisher.clone(),
                        action,
                        scope: self.scope.clone(),
                    });
                }
                kids
            }
            "onChange" => {
                let kids = self.build(base, env, path);
                if let (Some(value), Some(action)) = (n.arg("value").cloned(), closure("action")) {
                    let value = self.interp.read_binding(&value);
                    self.changes.push(ChangeEvent {
                        key: format!("{path}|onChange{}", self.changes.len()),
                        value,
                        action,
                        initial: matches!(n.arg("initial"), Some(Value::Bool(true))),
                        new_only: false,
                        scope: self.scope.clone(),
                    });
                }
                kids
            }
            "sheet" | "fullScreenCover" | "popover" | "alert" | "confirmationDialog"
            | "actionSheet" => {
                let kids = self.build(base, env, path);
                if self.hidden_tab == 0 {
                    self.collect_presentation(n, member, env, path);
                }
                kids
            }
            "containerBackground" => self.container_background(n, base, env, path),
            "previewContext" => {
                let family = first
                    .as_ref()
                    .and_then(native)
                    .and_then(|c| c.arg("family").cloned())?;
                let mut container = n.clone();
                container.args = vec![(Rc::from("family"), family)];
                let content = base.clone();
                vec![self.widget_container(&container, &content, env, path)]
            }
            "navigationDestination" => {
                let content = closure("destination");
                if let Some(content) = content
                    && let Some(ctx) = self.nav_ctx.len().checked_sub(1)
                {
                    if let Some(data) = n.arg("data") {
                        let data = data.clone();
                        let key = type_key(self.interp, &data);
                        if let Some(c) = self.nav_ctx.get_mut(ctx) {
                            c.destinations.push((key, content));
                        }
                    } else if let Some(b) = n.arg("isPresented").cloned() {
                        if matches!(self.interp.read_binding(&b), Value::Bool(true))
                            && let Some(c) = self.nav_ctx.get_mut(ctx)
                        {
                            c.presented.push(PresentedDestination {
                                origin: format!("{path}|navigationDestination"),
                                content,
                                binding: b,
                                item: None,
                            });
                        }
                    } else if let Some(b) = n.arg("item").cloned() {
                        let item = self.interp.read_binding(&b);
                        if !matches!(item, Value::Nil | Value::Void | Value::Opaque(_))
                            && let Some(c) = self.nav_ctx.get_mut(ctx)
                        {
                            c.presented.push(PresentedDestination {
                                origin: format!("{path}|navigationDestination"),
                                content,
                                binding: b,
                                item: Some(item),
                            });
                        }
                    }
                }
                self.build(base, env, path)
            }
            "navigationBarBackButtonHidden" => {
                if !matches!(first, Some(Value::Bool(false))) {
                    self.back_hidden = true;
                }
                self.build(base, env, path)
            }
            "environmentObject" => {
                let mut e = env.clone();
                if let Some(obj) = first.as_ref()
                    && let Some(ty) = self.interp.type_name_of(obj)
                {
                    e.objects.push((ty, obj.clone()));
                }
                self.build(base, &e, path)
            }
            "environment" if n.arg("object").is_some() => {
                let mut e = env.clone();
                if let Some(obj) = n.arg("object")
                    && let Some(ty) = self.interp.type_name_of(obj)
                {
                    e.objects.push((ty, obj.clone()));
                }
                self.build(base, &e, path)
            }
            _ => return None,
        };
        Some(out)
    }

    /// Sets an `EnvironmentValues` key of `e`.
    pub(crate) fn set_value(&mut self, e: &mut Env, key: &str, value: Value) {
        e.values = Some(self.interp.environment_set(e.values.as_ref(), key, value));
    }

    /// The model context `.modelContext(_:)` or `.modelContainer(…)` provides. The container
    /// that `.modelContainer(for:)` makes lives as long as the view.
    fn model_context(&mut self, n: &NativeValue, member: &str, path: &str) -> Option<Value> {
        let first = n.args.first().map(|(_, a)| a.clone())?;
        if member == "modelContext" {
            return Some(first);
        }
        let container = if let Some(types) = n.arg("modelType").or_else(|| n.arg("modelTypes")) {
            let key = format!("{path}|modelContainer");
            match self.ui.containers.get(&key) {
                Some(c) => c.clone(),
                None => {
                    let c = self.interp.new_model_container(types);
                    self.ui.containers.insert(key, c.clone());
                    if let Some(setup @ Value::Func(_)) = n.arg("onSetup") {
                        self.interp
                            .call_method(&c, "_ready", vec![("", setup.clone())]);
                    }
                    c
                }
            }
        } else {
            first
        };
        self.interp
            .is_object(&container)
            .then(|| self.interp.read_member(&container, "mainContext"))
    }

    /// Wraps node `k` in the node of a layout or drawing modifier.
    fn wrapper(
        &mut self,
        n: &NativeValue,
        member: &str,
        k: NodeId,
        env: &Env,
        path: &str,
    ) -> NodeId {
        let first = n.args.first().map(|(_, a)| a.clone());
        let name = format!(".{member}");
        match member {
            "padding" => {
                let insets = padding_insets(n);
                let w = self.wrap(k, &name, Kind::Margin(insets), Draw::None);
                self.prop(w, "", insets_text(insets));
                w
            }
            "frame" => {
                let f = |k: &str| n.arg(k).and_then(number);
                let alignment = n
                    .arg("alignment")
                    .and_then(style::alignment)
                    .unwrap_or_default();
                let flexible = [
                    "minWidth",
                    "idealWidth",
                    "maxWidth",
                    "minHeight",
                    "idealHeight",
                    "maxHeight",
                ]
                .iter()
                .any(|a| n.arg(a).is_some());
                let w = if flexible {
                    self.wrap(
                        k,
                        &name,
                        Kind::FlexFrame(FlexFrame {
                            min_width: f("minWidth"),
                            ideal_width: f("idealWidth"),
                            max_width: f("maxWidth"),
                            min_height: f("minHeight"),
                            ideal_height: f("idealHeight"),
                            max_height: f("maxHeight"),
                            alignment,
                        }),
                        Draw::None,
                    )
                } else {
                    self.wrap(
                        k,
                        &name,
                        Kind::Frame {
                            width: f("width"),
                            height: f("height"),
                            alignment,
                        },
                        Draw::None,
                    )
                };
                for (key, v) in &n.args {
                    if let Some(x) = number(v) {
                        let text = if x.is_infinite() {
                            "infinity".to_owned()
                        } else {
                            num(x)
                        };
                        self.prop(w, key, text);
                    }
                }
                w
            }
            "fixedSize" => {
                let h = !matches!(n.arg("horizontal"), Some(Value::Bool(false)));
                let v = !matches!(n.arg("vertical"), Some(Value::Bool(false)));
                self.wrap(
                    k,
                    &name,
                    Kind::FixedSize {
                        horizontal: h,
                        vertical: v,
                    },
                    Draw::None,
                )
            }
            "offset" => {
                let (x, y) = match n.arg("offset").and_then(native) {
                    Some(s) => (
                        s.arg("width").and_then(number).unwrap_or(0.0),
                        s.arg("height").and_then(number).unwrap_or(0.0),
                    ),
                    None => (
                        n.arg("x").and_then(number).unwrap_or(0.0),
                        n.arg("y").and_then(number).unwrap_or(0.0),
                    ),
                };
                let w = self.wrap(k, &name, Kind::Offset { x, y }, Draw::None);
                self.prop(w, "", format!("{}, {}", num(x), num(y)));
                w
            }
            "position" => {
                let (x, y) = match n.arg("position").and_then(native) {
                    Some(pt) => (
                        pt.arg("x").and_then(number).unwrap_or(0.0),
                        pt.arg("y").and_then(number).unwrap_or(0.0),
                    ),
                    None => (
                        n.arg("x").and_then(number).unwrap_or(0.0),
                        n.arg("y").and_then(number).unwrap_or(0.0),
                    ),
                };
                let w = self.wrap(k, &name, Kind::Position { x, y }, Draw::None);
                self.prop(w, "", format!("{}, {}", num(x), num(y)));
                w
            }
            "aspectRatio" | "scaledToFit" | "scaledToFill" => {
                let ratio = match n.arg("aspectRatio") {
                    Some(Value::Native(s)) => {
                        let w = s.arg("width").and_then(number).unwrap_or(1.0);
                        let h = s.arg("height").and_then(number).unwrap_or(1.0);
                        (h > 0.0).then(|| w / h)
                    }
                    Some(v) => number(v),
                    None => None,
                };
                let fill = member == "scaledToFill"
                    || n.arg("contentMode")
                        .and_then(native)
                        .is_some_and(|m| &*m.member == "fill");
                self.wrap(k, &name, Kind::AspectRatio { ratio, fill }, Draw::None)
            }
            "background" | "overlay" => self.decoration(n, member, k, env, path),
            "rotationEffect"
            | "rotation3DEffect"
            | "transformEffect"
            | "projectionEffect"
            | "flipsForRightToLeftLayoutDirection"
            | "blur"
            | "blendMode"
            | "compositingGroup"
            | "drawingGroup"
            | "brightness"
            | "contrast"
            | "saturation"
            | "grayscale"
            | "hueRotation"
            | "colorMultiply"
            | "colorInvert"
            | "luminanceToAlpha"
            | "mask" => match self.effect_modifier(n, member, k, env, path) {
                Some(w) => w,
                None => {
                    self.unsupported_modifier(member);
                    k
                }
            },
            "border" => {
                let style = first
                    .as_ref()
                    .and_then(|s| self.fill_of(s, env))
                    .unwrap_or_else(|| env.foreground_fill());
                let width = n.arg("width").and_then(number).unwrap_or(1.0);
                let border = self.push(ViewNode::new(
                    format!("{}|border", self.node_id(k)),
                    "Rectangle",
                    Kind::Flexible,
                    Draw::Shape {
                        shape: ShapeKind::Rect,
                        fill: None,
                        stroke: Some((style, width, true)),
                        style: None,
                    },
                ));
                let w = self.wrap(
                    k,
                    ".border",
                    Kind::Overlay {
                        alignment: Alignment::CENTER,
                    },
                    Draw::None,
                );
                self.add_child(w, border);
                w
            }
            "opacity" => {
                let o = first.as_ref().and_then(number).unwrap_or(1.0);
                let w = self.wrap(k, &name, Kind::Passthrough, Draw::Opacity(o));
                self.prop(w, "", num(o));
                w
            }
            "clipShape" | "clipped" | "cornerRadius" => {
                let shape = match member {
                    "clipShape" => first
                        .as_ref()
                        .and_then(|s| self.shape_of(s, env))
                        .unwrap_or(ShapeKind::Rect),
                    "cornerRadius" => ShapeKind::RoundedRect {
                        radius: first.as_ref().and_then(number).unwrap_or(0.0),
                        continuous: false,
                    },
                    _ => ShapeKind::Rect,
                };
                let w = self.wrap(k, &name, Kind::Passthrough, Draw::Clip(shape));
                self.prop(w, "", shape.describe());
                w
            }
            "shadow" => {
                let color = n
                    .arg("color")
                    .and_then(|c| self.color_of(&c.clone(), env))
                    .unwrap_or(Color::rgba(0.0, 0.0, 0.0, 0.33));
                let radius = n.arg("radius").and_then(number).unwrap_or(0.0);
                let x = n.arg("x").and_then(number).unwrap_or(0.0);
                let y = n.arg("y").and_then(number).unwrap_or(0.0);
                let w = self.wrap(
                    k,
                    &name,
                    Kind::Passthrough,
                    Draw::Shadows {
                        color,
                        radius,
                        x,
                        y,
                    },
                );
                self.prop(w, "radius", num(radius));
                w
            }
            "hidden" => self.wrap(k, &name, Kind::Passthrough, Draw::Hidden),
            "glassEffect" => {
                let (kind, tint) = self.glass_of(n.arg("glass"), env);
                let shape = n
                    .arg("shape")
                    .and_then(|s| self.shape_of(s, env))
                    .unwrap_or(ShapeKind::Capsule);
                self.on_glass(k, shape, kind, tint, env)
            }
            // Morphing between glass shapes is an animation; the static frame is unchanged.
            "glassEffectID" => k,
            "scaleEffect" => {
                let finite = |v: f32| {
                    if v.is_finite() {
                        v.clamp(-1e4, 1e4)
                    } else {
                        1.0
                    }
                };
                // A number may come under either label (`scaleEffect(on ? 1 : 0.85)`).
                let (x, y) = if let Some(s) = n.arg("s").or_else(|| n.arg("scale")).and_then(number)
                {
                    (s, s)
                } else if let Some(size) = n.arg("scale").or_else(|| n.arg("s")).and_then(native) {
                    (
                        style::arg_f(size, "width").unwrap_or(1.0),
                        style::arg_f(size, "height").unwrap_or(1.0),
                    )
                } else {
                    (
                        n.arg("x").and_then(number).unwrap_or(1.0),
                        n.arg("y").and_then(number).unwrap_or(1.0),
                    )
                };
                let anchor = n
                    .arg("anchor")
                    .and_then(style::unit_point)
                    .map_or((0.5, 0.5), |u| (u.x, u.y));
                let (x, y) = (finite(x), finite(y));
                if x == 1.0 && y == 1.0 {
                    return k;
                }
                let w = self.wrap(k, &name, Kind::Passthrough, Draw::Scale { x, y, anchor });
                self.prop(
                    w,
                    "",
                    if x == y {
                        num(x)
                    } else {
                        format!("{}, {}", num(x), num(y))
                    },
                );
                w
            }
            "safeAreaInset" => {
                // The inset view stacked at its edge; the content fills the rest.
                let edge = member_name(n.arg("edge")).unwrap_or_else(|| "bottom".to_owned());
                let spacing = n.arg("spacing").and_then(number).unwrap_or(0.0);
                let inset = match n.arg("content").cloned() {
                    Some(c) => self.build_arg(&c, env, &format!("{path}|inset")),
                    None => Vec::new(),
                };
                let Some(&inset) = self
                    .vstack_or_single(&format!("{path}|inset"), inset)
                    .first()
                else {
                    return k;
                };
                let filled = self.wrap(
                    k,
                    ".frame",
                    Kind::FlexFrame(FlexFrame {
                        max_width: Some(f32::INFINITY),
                        max_height: Some(f32::INFINITY),
                        ..FlexFrame::default()
                    }),
                    Draw::None,
                );
                // What ignores the safe area goes on under the inset, which is drawn over it.
                if let Some(node) = self.tree.nodes.get_mut(filled) {
                    node.safe_region = true;
                }
                if let Some(node) = self.tree.nodes.get_mut(inset) {
                    node.in_front = true;
                }
                let (axis, kids) = match edge.as_str() {
                    "top" => (Axis::Vertical, vec![inset, filled]),
                    "leading" => (Axis::Horizontal, vec![inset, filled]),
                    "trailing" => (Axis::Horizontal, vec![filled, inset]),
                    _ => (Axis::Vertical, vec![filled, inset]),
                };
                let w = self.container(
                    &format!("{path}|safeAreaInset"),
                    &name,
                    Kind::Stack {
                        axis,
                        alignment: Alignment::CENTER,
                        spacing: Some(spacing),
                    },
                    kids,
                );
                self.prop(w, "edge", edge);
                w
            }
            other => {
                self.unsupported_modifier(other);
                k
            }
        }
    }

    /// Collects the items of a `.toolbar { … }` builder.
    fn collect_toolbar(&mut self, content: &Value, path: &str) {
        let content = self.content_value(content);
        let mut items = Vec::new();
        self.flatten(&content, &format!("{path}|toolbar"), &mut items);
        for (item, ip) in items {
            let (placement, inner) = match &item {
                Value::Native(t)
                    if matches!(&*t.ty, "ToolbarItem" | "ToolbarItemGroup") && t.recv.is_none() =>
                {
                    let placement =
                        member_name(t.arg("placement")).unwrap_or_else(|| "automatic".to_owned());
                    match t.arg("content") {
                        Some(c) => (placement, c.clone()),
                        None => continue,
                    }
                }
                Value::Native(t) if &*t.ty == "ToolbarSpacer" => continue,
                // A bare view in a toolbar builder is a trailing item.
                other => ("automatic".to_owned(), other.clone()),
            };
            self.toolbar.push(ToolbarEntry {
                placement,
                content: inner,
                path: ip,
            });
        }
    }

    pub(crate) fn add_child(&mut self, parent: NodeId, child: NodeId) {
        if let Some(p) = self.tree.nodes.get_mut(parent) {
            p.children.push(child);
        }
    }

    /// `true` when node `k` draws a shape.
    fn is_shape(&self, k: NodeId) -> bool {
        matches!(
            self.tree.nodes.get(k).map(|n| &n.draw),
            Some(Draw::Shape { .. })
        )
    }

    fn set_shape(&mut self, k: NodeId, new: ShapeKind) {
        if let Some(node) = self.tree.nodes.get_mut(k)
            && let Draw::Shape { shape, .. } = &mut node.draw
        {
            *shape = new;
            if matches!(new, ShapeKind::Path(_)) && node.layout == Kind::Square {
                node.layout = Kind::Flexible;
            }
        }
    }

    /// `fill`, `stroke` or `strokeBorder` of the shape node `k`: the node styled, or a node
    /// with the new style over it when it already has one (`over`).
    fn styled_shape(
        &mut self,
        k: NodeId,
        member: &str,
        (paint, width): (&Fill, f32),
        line: Option<&swiftpeek_render::StrokeStyle>,
        (even_odd, over): (bool, bool),
        env: &Env,
    ) -> NodeId {
        let Some(Draw::Shape {
            shape,
            fill,
            stroke,
            ..
        }) = self.tree.nodes.get(k).map(|n| n.draw.clone())
        else {
            return k;
        };
        if over && (stroke.is_some() || member == "fill") {
            let id = format!("{}|{member}", self.node_id(k));
            let top = self.shape_node(shape, None, &id, "Shape");
            let top = self.styled_shape(top, member, (paint, width), line, (even_odd, false), env);
            let kind = Kind::Overlay {
                alignment: Alignment::CENTER,
            };
            let w = self.wrap(k, &format!(".{member}"), kind, Draw::None);
            self.add_child(w, top);
            return w;
        }
        let mut shape = shape;
        let mut inset = member == "strokeBorder";
        // The outline of any other shape is inset itself.
        if inset && matches!(shape, ShapeKind::Path(_)) {
            shape = self.inset_shape(shape, width / 2.0, env);
            inset = false;
        }
        if even_odd
            && let ShapeKind::Path(i) = shape
            && let Some(p) = self.tree.paths.get_mut(i)
        {
            p.even_odd = true;
        }
        let Some(node) = self.tree.nodes.get_mut(k) else {
            return k;
        };
        let (fill, stroke, style) = if member == "fill" {
            (Some(paint.clone()), None, None)
        } else {
            let mut style = line.cloned().map(Box::new);
            if let ShapeKind::Arc { round_caps, .. } = &mut shape
                && let Some(l) = line
                && l.cap == swiftpeek_render::Cap::Round
                && l.dash.is_empty()
            {
                *round_caps = true;
                style = None;
            }
            if let ShapeKind::Arc { .. } = shape {
                inset = false;
            }
            let fill = if over { fill } else { None };
            (fill, Some((paint.clone(), width, inset)), style)
        };
        node.draw = Draw::Shape {
            shape,
            fill,
            stroke,
            style,
        };
        node.props.push((member.to_owned(), paint.describe()));
        k
    }

    /// `true` when node `k` draws a trimmed circle or ellipse.
    fn is_arc(&self, k: NodeId) -> bool {
        matches!(
            self.tree.nodes.get(k).map(|n| &n.draw),
            Some(Draw::Shape {
                shape: ShapeKind::Arc { .. },
                ..
            })
        )
    }

    pub(crate) fn prop(&mut self, node: NodeId, key: &str, value: String) {
        if let Some(n) = self.tree.nodes.get_mut(node) {
            n.props.push((key.to_owned(), value));
        }
    }

    /// `toolbar(_:for:)`, `toolbarBackground(_:for:)`, `toolbarColorScheme(_:for:)` and their
    /// other spellings, for each bar they name (every bar by default).
    fn bar_options(&mut self, n: &NativeValue, member: &str, env: &Env) {
        let Some((_, value)) = n.args.first() else {
            return;
        };
        let named = member_name(Some(value));
        let named = named.as_deref();
        let hidden = match value {
            Value::Bool(b) => Some(*b),
            _ => match named {
                Some("hidden") => Some(true),
                Some("visible") => Some(false),
                _ => None,
            },
        };
        let is_visibility = matches!(native(value), Some(v) if &*v.ty == "Visibility");
        let fill = (member == "toolbarBackground" && !is_visibility)
            .then(|| self.fill_of(value, env))
            .flatten();
        let scheme = match (member, named) {
            ("toolbarColorScheme", Some("dark")) => Some(Scheme::Dark),
            ("toolbarColorScheme", Some("light")) => Some(Scheme::Light),
            _ => None,
        };
        let mut bars = Vec::new();
        for (key, v) in &n.args {
            if &**key == "bars" {
                match v {
                    Value::Array(list) => bars.extend(list.iter().cloned()),
                    v => bars.push(v.clone()),
                }
            }
        }
        let mut names: Vec<String> = bars.iter().filter_map(|b| member_name(Some(b))).collect();
        if names.is_empty() {
            names.push("automatic".to_owned());
        }
        for name in names {
            let look = match name.as_str() {
                "navigationBar" | "automatic" => &mut self.bars.nav,
                "tabBar" => &mut self.bars.tab,
                "bottomBar" => &mut self.bars.bottom,
                _ => continue,
            };
            match member {
                "toolbarBackground" if !is_visibility => {
                    if look.fill.is_none() {
                        look.fill.clone_from(&fill);
                    }
                }
                "toolbarBackground" | "toolbarBackgroundVisibility" => {
                    look.fill_visible = look.fill_visible.or(hidden.map(|h| !h));
                }
                "toolbarColorScheme" => look.scheme = look.scheme.or(scheme),
                _ => look.hidden = look.hidden.or(hidden),
            }
        }
    }

    fn unsupported_modifier(&mut self, member: &str) {
        self.diag(
            "view.unsupported-modifier",
            Severity::Info,
            Category::Layout,
            format!("Modifier `.{member}` does not affect rendering yet; it is ignored."),
        );
    }

    /// `.background` / `.overlay` in all their forms.
    fn decoration(
        &mut self,
        n: &NativeValue,
        member: &str,
        k: NodeId,
        env: &Env,
        path: &str,
    ) -> NodeId {
        let alignment = n
            .arg("alignment")
            .and_then(style::alignment)
            .unwrap_or_default();
        let base_id = self.node_id(k);
        let deco_path = format!("{base_id}|{member}");
        let mut decorations: Vec<NodeId> = Vec::new();
        let shape = n.arg("shape").and_then(|s| self.shape_of(s, env));
        if let Some(content) = n.arg("content").or_else(|| n.arg("view")).cloned() {
            decorations = self.build_arg(&content, env, &deco_path);
        } else if let Some(s) = n.arg("style").cloned() {
            let fill = self.fill_of(&s, env);
            match fill {
                Some(fill) => {
                    let d = self.shape_node(
                        shape.unwrap_or(ShapeKind::Rect),
                        Some(fill),
                        &deco_path,
                        "Fill",
                    );
                    if shape.is_none() {
                        let edges = n.arg("edges").map_or(Edges::ALL, style::edges);
                        if let Some(node) = self.tree.nodes.get_mut(d) {
                            node.ignores_safe_area = edges;
                        }
                    }
                    decorations.push(d);
                }
                None => decorations = self.build(&s, env, &deco_path),
            }
        } else if shape.is_some() || member == "background" {
            let fill = env
                .background
                .clone()
                .unwrap_or_else(|| Fill::Color(env.color("systemBackground")));
            let d = self.shape_node(
                shape.unwrap_or(ShapeKind::Rect),
                Some(fill),
                &deco_path,
                "Fill",
            );
            decorations.push(d);
        }
        let _ = path;
        let kind = if member == "background" {
            Kind::Background { alignment }
        } else {
            Kind::Overlay { alignment }
        };
        let w = self.wrap(k, &format!(".{member}"), kind, Draw::None);
        for d in decorations {
            self.add_child(w, d);
        }
        w
    }
}

/// The type name `navigationDestination(for:)` matches pushed values against: user types by
/// name (`Route`), standard types by their Swift name (`Int`, `String`).
pub(crate) fn type_key(interp: &mut Interp, v: &Value) -> String {
    match v {
        Value::Type(_) => interp
            .type_name_of(v)
            .map_or_else(|| interp.describe_value(v), |n| n.to_string()),
        other => interp
            .type_name_of(other)
            .map_or_else(|| other.type_name(), |n| n.to_string()),
    }
}

/// The member name of an implicit-member value (`.plain` → `plain`).
pub(crate) fn member_name(v: Option<&Value>) -> Option<String> {
    v.and_then(native).map(|n| n.member.to_string())
}

/// Insets of a `padding` modifier (16 pt by default on iOS).
fn padding_insets(n: &NativeValue) -> Insets {
    padding_insets_or(n, 16.0)
}

/// Insets of a `padding`-like modifier, `default` pt without a length.
pub(crate) fn padding_insets_or(n: &NativeValue, default: f32) -> Insets {
    // `padding(_ insets: EdgeInsets)`: whichever overload resolved the unlabeled argument,
    // an `EdgeInsets` value means per-edge insets.
    if let Some(i) = n.args.iter().find_map(|(_, v)| style::insets(v)) {
        return i;
    }
    let length = n.arg("length").and_then(number).unwrap_or(default);
    let edges = n.arg("edges").map_or(Edges::ALL, style::edges);
    let e = |x: Edges| if edges.contains(x) { length } else { 0.0 };
    Insets::new(
        e(Edges::TOP),
        e(Edges::LEADING),
        e(Edges::BOTTOM),
        e(Edges::TRAILING),
    )
}

fn insets_text(i: Insets) -> String {
    if i.top == i.leading && i.top == i.bottom && i.top == i.trailing {
        num(i.top)
    } else {
        format!(
            "{}, {}, {}, {}",
            num(i.top),
            num(i.leading),
            num(i.bottom),
            num(i.trailing)
        )
    }
}

/// Modifiers with no effect on a static frame (interaction, semantics, presentation).
fn is_semantic_modifier(m: &str) -> bool {
    m.starts_with("accessibility")
        || m.starts_with("on")
        || m.starts_with("navigation")
        || m.starts_with("toolbar")
        || m.starts_with("list")
        || m.starts_with("scroll")
        || m.starts_with("textInput")
        || m.starts_with("keyboard")
        || m.starts_with("submit")
        || m.starts_with("presentation")
        || matches!(
            m,
            "tag"
                | "tabItem"
                | "badge"
                | "help"
                | "contentShape"
                | "task"
                | "sheet"
                | "fullScreenCover"
                | "popover"
                | "alert"
                | "confirmationDialog"
                | "searchable"
                | "refreshable"
                | "animation"
                | "transition"
                | "swipeActions"
                | "contextMenu"
                | "focused"
                | "autocorrectionDisabled"
                | "allowsHitTesting"
                | "gesture"
                | "simultaneousGesture"
                | "highPriorityGesture"
                | "matchedGeometryEffect"
                | "gridCellAnchor"
                | "environmentObject"
                | "zIndex"
                | "labelStyle"
                | "toggleStyle"
                | "pickerStyle"
                | "textFieldStyle"
                | "datePickerStyle"
                | "progressViewStyle"
                | "controlSize"
                | "tabViewStyle"
                | "indexViewStyle"
                | "symbolEffect"
                | "contentTransition"
                | "sensoryFeedback"
                | "privacySensitive"
                | "redacted"
                | "truncationMode"
                | "allowsTightening"
                | "interactiveDismissDisabled"
                | "statusBarHidden"
                | "persistentSystemOverlays"
                | "previewDisplayName"
                | "deleteDisabled"
                | "moveDisabled"
                | "fileImporter"
                | "symbolEffectsRemoved"
                | "textContentType"
        )
        || m.starts_with("photosPicker")
        || m.starts_with("focus")
        || m.starts_with("search")
        || m.starts_with("speech")
        || m.starts_with("file")
        || m.starts_with("hoverEffect")
        || matches!(
            m,
            "disableAutocorrection"
                | "autocapitalization"
                | "defersSystemGestures"
                | "defaultHoverEffect"
                | "userActivity"
                | "handlesExternalEvents"
                | "prefersDefaultFocus"
                | "defaultFocus"
                | "selectionDisabled"
                | "findNavigator"
                | "findDisabled"
                | "replaceDisabled"
                | "writingToolsBehavior"
                | "springLoadingBehavior"
                | "buttonRepeatBehavior"
                | "menuOrder"
                | "menuActionDismissBehavior"
                | "typesettingLanguage"
                | "invalidatableContent"
                | "widgetURL"
                | "widgetAccentable"
                | "widgetAccentedRenderingMode"
                | "widgetLabel"
                | "widgetCurvesContent"
                | "activityBackgroundTint"
                | "activitySystemActionForegroundColor"
                | "geometryGroup"
                | "transaction"
                | "defaultAppStorage"
                | "allowedDynamicRange"
                | "matchedTransitionSource"
                | "dialogIcon"
                | "manageSubscriptionsSheet"
                | "refundRequestSheet"
                | "offerCodeRedemption"
                | "appStoreOverlay"
                | "imagePlaygroundSheet"
                | "translationPresentation"
        )
}

/// The children of a `TupleView` / `_ConditionalContent` / `ForEach` array native.
pub(crate) fn children_of(n: &NativeValue) -> Vec<Value> {
    match (n.arg("children"), n.arg("content")) {
        (Some(Value::Array(l)), _) => l.iter().cloned().collect(),
        (_, Some(c)) => vec![c.clone()],
        _ => Vec::new(),
    }
}

/// A short label for a placeholder from an opaque value's reason: the first name in
/// backticks, else "Unsupported".
pub(crate) fn short_reason(reason: &str) -> String {
    let mut parts = reason.split('`');
    let _ = parts.next();
    match parts.next() {
        Some(name) if !name.is_empty() && name.len() <= 40 => name.to_owned(),
        _ => "Unsupported".to_owned(),
    }
}

/// The names of an `AccessibilityTraits` value (`.isHeader`, `[.isButton, .isSelected]`),
/// without their `is` prefix (`header`, `button`, `selected`).
fn accessibility_traits(v: &Value) -> Vec<String> {
    let one = |v: &Value| {
        native(v).map(|n| {
            let m = n.member.strip_prefix("is").unwrap_or(&n.member);
            let mut c = m.chars();
            c.next()
                .map(|f| f.to_lowercase().chain(c).collect::<String>())
                .unwrap_or_default()
        })
    };
    match v {
        Value::Array(items) => items.iter().filter_map(one).collect(),
        other => one(other).into_iter().collect(),
    }
}

/// The glyph a directional symbol is drawn with right to left: `*.forward` and
/// `*.backward` names swap when both are mapped (`chevron.forward` points left).
fn mirrored_symbol(name: &str) -> String {
    let swapped = if name.contains("forward") {
        name.replace("forward", "backward")
    } else if name.contains("backward") {
        name.replace("backward", "forward")
    } else {
        return name.to_owned();
    };
    if swiftpeek_symbols::contains(&swapped) {
        swapped
    } else {
        name.to_owned()
    }
}

/// `"text"` with quotes and escapes, for props.
pub(crate) fn quote(s: &str) -> String {
    format!("{s:?}")
}

/// The string a `Text` shows for a value.
pub(crate) fn text_of_value(interp: &mut Interp, v: &Value) -> String {
    match v {
        Value::Str(s) => s.to_string(),
        Value::Native(n) if &*n.ty == "Text" => text_content(interp, n),
        other => interp.display_string(other),
    }
}

/// The string of a `Text` native (all initializers, concatenations, modified texts).
pub(crate) fn text_content(interp: &mut Interp, n: &NativeValue) -> String {
    if let Some(recv) = n.recv.as_ref() {
        if &*n.member == "+" {
            let lhs = text_of_value(interp, recv);
            let rhs = n
                .arg("rhs")
                .map(|r| text_of_value(interp, r))
                .unwrap_or_default();
            return lhs + &rhs;
        }
        return text_of_value(interp, recv);
    }
    for key in ["content", "key", "verbatim", "attributed"] {
        if let Some(v) = n.arg(key) {
            return match v {
                Value::Str(s) => s.to_string(),
                Value::Struct(_) if let Some(Value::Str(s)) = struct_field(v, "_string") => {
                    s.to_string()
                }
                other => match interp.inline_image(other) {
                    Some(c) => c.to_string(),
                    None => interp.display_string(other),
                },
            };
        }
    }
    if let (Some(input), Some(format)) = (n.arg("input"), n.arg("format")) {
        return interp.format_value(input, format);
    }
    if let (Some(date), Some(style)) = (n.arg("date"), n.arg("style")) {
        // `Text(date, style:)`: `.time` "9:41 AM", `.date` "June 9, 2025".
        let formatted = match member_name(Some(style)).as_deref() {
            Some("time") => interp.format_date(date, None, Some("shortened")),
            Some("date") => interp.format_date(date, Some("long"), None),
            _ => None,
        };
        return formatted.unwrap_or_else(|| interp.format_value(date, style));
    }
    if let Some(interval) = n.arg("timerInterval") {
        let down = !matches!(n.arg("countsDown"), Some(Value::Bool(false)));
        if let Some(text) = interp.timer_text(interval, down) {
            return text;
        }
    }
    if let Some(v) = n.args.first().map(|a| &a.1) {
        return match interp.inline_image(v) {
            Some(c) => c.to_string(),
            None => interp.display_string(v),
        };
    }
    String::new()
}

/// `true` for `Value::Func` closures (used to recognise builder arguments).
pub(crate) fn is_function(v: &Value) -> bool {
    matches!(v, Value::Func(_))
}

/// Shared helpers for the alignments of stacks.
pub(crate) fn stack_alignment(n: &NativeValue, axis: Axis) -> Alignment {
    let a = n.arg("alignment").and_then(style::alignment);
    match (axis, a) {
        (Axis::Vertical, Some(a)) => Alignment::new(a.h, VAlign::Center),
        (Axis::Horizontal, Some(a)) => Alignment::new(HAlign::Center, a.v),
        (_, None) => Alignment::CENTER,
    }
}

/// `true` when user views `a` and `b` (as created) have the same inputs: the same type and
/// equal stored properties ([`values_equal`]: classes, closures and bindings by identity),
/// a property wrapper's own cell (`@State`, one per instance) compared by its value. A view
/// whose body contains such a copy of itself never ends.
/// The modifier that sets the same thing as the environment key `key`, with its argument.
fn key_as_modifier(key: &str, value: &Value) -> Option<(&'static str, Value)> {
    let alias = match key {
        "font" => "font",
        "lineLimit" => "lineLimit",
        "multilineTextAlignment" => "multilineTextAlignment",
        "dynamicTypeSize" => "dynamicTypeSize",
        "imageScale" => "imageScale",
        "controlSize" => "controlSize",
        "lineSpacing" => "lineSpacing",
        "textCase" => "textCase",
        "isEnabled" => {
            return match value {
                Value::Bool(b) => Some(("disabled", Value::Bool(!b))),
                _ => None,
            };
        }
        _ => return None,
    };
    Some((alias, value.clone()))
}

fn same_view_inputs(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Struct(x), Value::Struct(y)) => {
            x.ty.name == y.ty.name
                && x.fields.len() == y.fields.len()
                && x.fields.iter().zip(&y.fields).all(|(v, w)| match (v, w) {
                    (Value::Binding(p), Value::Binding(q)) => {
                        Rc::ptr_eq(p, q)
                            || matches!(
                                (&**p, &**q),
                                (BindingValue::Cell(c), BindingValue::Cell(d))
                                    if same_input(&c.borrow(), &d.borrow())
                            )
                    }
                    _ => same_input(v, w),
                })
        }
        _ => values_equal(a, b),
    }
}

/// [`values_equal`], where a value that could not be computed is the same as another one from the same
/// place (alone or in an array): for the program they are never equal.
fn same_input(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Opaque(x), Value::Opaque(y)) => {
            Rc::ptr_eq(x, y) || (x.file == y.file && x.span == y.span && x.reason == y.reason)
        }
        (Value::Array(x), Value::Array(y)) if x.iter().any(Value::is_opaque) => {
            x.len() == y.len()
                && x.iter().zip(y.iter()).all(|(v, w)| match (v, w) {
                    (Value::Opaque(_), Value::Opaque(_)) => same_input(v, w),
                    _ => values_equal(v, w),
                })
        }
        _ => values_equal(a, b),
    }
}

/// Stored property `name` of a project or prelude struct value.
pub(crate) fn struct_field<'a>(v: &'a Value, name: &str) -> Option<&'a Value> {
    match v {
        Value::Struct(s) => s.fields.get(s.ty.field_index(name)?),
        _ => None,
    }
}

/// `Text(attributed)` whose whole string has a color or a font (prelude `AttributedString`):
/// the plain text with those modifiers.
pub(crate) fn attributed_text(n: &NativeValue) -> Option<Value> {
    let a = n.arg("attributed")?;
    let Some(Value::Str(text)) = struct_field(a, "_string") else {
        return None;
    };
    if matches!(struct_field(a, "_partial"), Some(Value::Bool(true))) {
        return None;
    }
    let attributes = struct_field(a, "_attributes")?;
    let mut out = Value::native(
        "Text",
        "init",
        None,
        vec![(Rc::from("verbatim"), Value::Str(Rc::clone(text)))],
    );
    let mut changed = false;
    for (field, modifier) in [("foregroundColor", "foregroundColor"), ("font", "font")] {
        match struct_field(attributes, field) {
            None | Some(Value::Nil) => {}
            Some(v) => {
                out = Value::native(
                    "View",
                    modifier,
                    Some(out),
                    vec![(Rc::from("_"), v.clone())],
                );
                changed = true;
            }
        }
    }
    changed.then_some(out)
}
