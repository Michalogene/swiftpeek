//! System chrome and control metrics as a theme (ARCHITECTURE §4.4): navigation bar, large
//! titles, tab bar, lists and the static look of controls: `IOS18` (iOS 17 / 18) and `IOS26`
//! (Liquid Glass, ADR-0022), chosen by the iOS major. Colors are system color names resolved
//! against the color scheme.

use swiftpeek_layout::{Insets, Size};
use swiftpeek_render::Color;
use swiftpeek_text::{DynamicTypeSize, TextStyle, style_spec_at};

/// Metrics of lists and forms.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ListMetrics {
    /// Space below the last section.
    pub(crate) content_inset: f32,
    /// Space above the first section when it has no header, and the same under a large title.
    pub(crate) first_section: (f32, f32),
    /// Space of a missing header or footer between two sections, rounded up to the pixel
    /// (35 pt between two cards at @2x, 35.33 at @3x).
    pub(crate) empty_header_footer: f32,
    /// UIKit's layout margin: the inset-grouped card margin and the row, header and footer
    /// insets (`margin_wide` on screens wider than `wide_screen`, else `margin_compact`).
    pub(crate) margin_wide: f32,
    /// See `margin_wide`.
    pub(crate) margin_compact: f32,
    /// Width above which the wide margin applies.
    pub(crate) wide_screen: f32,
    /// In landscape the margin is `margin_compact` whatever the screen (iOS 26: 16 pt on
    /// the Pro Max and Air); iOS 18 keeps the portrait margin.
    pub(crate) landscape_compact: bool,
    /// Corner radius of the cards.
    pub(crate) card_radius: f32,
    /// Minimum row height.
    pub(crate) row_min_height: f32,
    /// Vertical padding of a row's content.
    pub(crate) row_vertical: f32,
    /// Vertical padding of a flexible row content (`Color`, shapes), which fills the row.
    pub(crate) flexible_row_vertical: f32,
    /// Space above and below a section header's text (inset grouped and grouped).
    pub(crate) header_padding: (f32, f32),
    /// The same with `.headerProminence(.increased)`.
    pub(crate) prominent_header_padding: (f32, f32),
    /// Space above and below a section footer's text.
    pub(crate) footer_padding: (f32, f32),
    /// Height of a plain list's section header, and its text's horizontal padding.
    pub(crate) plain_header_height: f32,
    /// Spacing between a row's icon and its title.
    pub(crate) icon_spacing: f32,
    /// Width reserved for the icon of a `Label` row (the separator starts after it).
    pub(crate) icon_width: f32,
    /// Section header text style (inset-grouped).
    pub(crate) header_style: TextStyle,
    /// Inset-grouped section headers are uppercased (iOS 17 / 18).
    pub(crate) header_uppercase: bool,
    /// Section header text style (plain).
    pub(crate) plain_header_style: TextStyle,
    /// Footer text style.
    pub(crate) footer_style: TextStyle,
    /// Separators stop at the trailing margin (iOS 26) instead of the card's edge.
    pub(crate) separator_trailing_inset: bool,
    /// A `Label` row is as high as its title: the icon is centred on it and may overflow
    /// (iOS 26; iOS 18 rows grow to the 27 pt icon).
    pub(crate) label_icon_overflows: bool,
}

impl ListMetrics {
    /// The layout margin on a screen whose short side is `width` points (iOS 18 keeps the
    /// portrait margin in landscape: recorded on the 16 Pro, 16e and SE).
    pub(crate) fn margin(&self, width: f32, landscape: bool) -> f32 {
        if landscape && self.landscape_compact {
            self.margin_compact
        } else if width > self.wide_screen {
            self.margin_wide
        } else {
            self.margin_compact
        }
    }

    /// Space a row keeps above and below its text at a Dynamic Type size: what keeps a
    /// one-line body row at the minimum row height, `(44 − body leading) / 2` — 11 pt at
    /// the default size, 9 pt at xxLarge (recorded in the iOS 18.6 Simulator, Stage 13c:
    /// plain and `Label` rows stay 44 pt high at xxLarge). Clamped between the flexible
    /// row padding and `row_vertical`; the accessibility sizes are not recorded yet.
    pub(crate) fn row_text_padding(&self, size: DynamicTypeSize) -> f32 {
        let leading = style_spec_at(TextStyle::Body, size)
            .line_height
            .unwrap_or(self.row_min_height - 2.0 * self.row_vertical);
        ((self.row_min_height - leading) / 2.0).clamp(self.flexible_row_vertical, self.row_vertical)
    }
}

/// Metrics of buttons.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ButtonMetrics {
    /// Padding of bordered buttons, by control size (mini, small, regular, large, extra large).
    pub(crate) insets: [Insets; 5],
    /// Corner radius of bordered buttons, by control size.
    pub(crate) radius: [f32; 5],
    /// Opacity of the tint behind a `.bordered` button that has one.
    pub(crate) bordered_tint_opacity: f32,
    /// Padding of the glass buttons (`.glass`, `.glassProminent`), by control size.
    pub(crate) glass_insets: [Insets; 5],
    /// Bordered and prominent buttons are capsules (iOS 26).
    pub(crate) capsule: bool,
    /// System color behind a `.bordered` button without a `.tint` of its own, and behind a
    /// disabled button (iOS 18.6 Simulator, `conformance/probes/ProbeButtons.swift`).
    pub(crate) bordered_fill: &'static str,
}

/// Metrics of the other controls.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ControlMetrics {
    /// `Toggle` switch.
    pub(crate) switch_size: Size,
    /// Width of the switch knob (its height is the track's less 4 pt; iOS 26 draws a pill).
    pub(crate) switch_knob_width: f32,
    /// Height of a `Slider`.
    pub(crate) slider_height: f32,
    /// Slider knob (iOS 18: a 27 pt circle; iOS 26: a pill).
    pub(crate) slider_knob: Size,
    /// Thickness of the slider track.
    pub(crate) slider_track: f32,
    /// Thickness of a linear `ProgressView`.
    pub(crate) progress_track: f32,
    /// Side of the regular circular `ProgressView`.
    pub(crate) spinner_size: f32,
    /// Side of the large circular `ProgressView`.
    pub(crate) spinner_large: f32,
    /// Size of the `Stepper` control.
    pub(crate) stepper_size: Size,
    /// Corner radius of the stepper.
    pub(crate) stepper_radius: f32,
    /// Weight of the stepper's − and + symbols.
    pub(crate) stepper_symbol_weight: f32,
    /// Height of the hairline between the stepper's halves.
    pub(crate) stepper_divider: f32,
    /// Height of a segmented `Picker`.
    pub(crate) segmented_height: f32,
    /// Corner radius of a segmented picker.
    pub(crate) segmented_radius: f32,
    /// Inset of the selected segment.
    pub(crate) segmented_inset: f32,
    /// Padding of a `.roundedBorder` text field.
    pub(crate) rounded_field_insets: Insets,
    /// Corner radius of a `.roundedBorder` text field.
    pub(crate) rounded_field_radius: f32,
    /// Padding of the compact `DatePicker` pills.
    pub(crate) pill_insets: Insets,
    /// Corner radius of the compact `DatePicker` pills.
    pub(crate) pill_radius: f32,
    /// Diameter of the circular `Gauge`.
    pub(crate) gauge_size: f32,
    /// Controls in a list row lay out at their label's height (iOS 26): a switch is as
    /// high as its label and a slider `list_slider_height`, the control overflowing it.
    pub(crate) list_row_compact: bool,
    /// Height of a `Slider` in a list row when `list_row_compact`.
    pub(crate) list_slider_height: f32,
    /// Line width of the circular `Gauge`.
    pub(crate) gauge_line: f32,
}

/// Metrics of the navigation bar and tab bar.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BarMetrics {
    /// Height of the navigation bar below the status bar.
    pub(crate) nav_bar_height: f32,
    /// Horizontal padding of the large title (leading, trailing).
    pub(crate) large_title_margin: f32,
    /// Height of the large title's view around its label at the default text size.
    pub(crate) large_title_height: f32,
    /// How far above the centre of that view the label sits.
    pub(crate) large_title_lift: f32,
    /// Horizontal padding of the toolbar items in the bar.
    pub(crate) bar_item_margin: f32,
    /// Spacing between toolbar items of one placement.
    pub(crate) bar_item_spacing: f32,
    /// Height of the tab bar above the home indicator.
    pub(crate) tab_bar_height: f32,
    /// Size of a tab bar icon (font size).
    pub(crate) tab_icon_size: f32,
    /// Size of a tab bar title (font size).
    pub(crate) tab_title_size: f32,
    /// Height of a bottom toolbar.
    pub(crate) bottom_bar_height: f32,
    /// Size and spacing of the page indicator dots.
    pub(crate) page_dot: f32,
    /// Gap between the top of the safe area and a page sheet (phones with a home indicator).
    pub(crate) sheet_top: f32,
    /// The same gap on phones with a home button (20 pt status bar).
    pub(crate) sheet_top_home_button: f32,
    /// Corner radius of a page sheet.
    pub(crate) sheet_radius: f32,
    /// The bars of a compact vertical size class (iPhones in landscape).
    pub(crate) compact: CompactBars,
    /// Liquid Glass bars (iOS 26): no bar backgrounds, the navigation bar starts at the
    /// top safe-area inset, bar items sit on glass, the tab bar floats.
    pub(crate) glass: Option<GlassBars>,
    /// The search field of `.searchable`.
    pub(crate) search: SearchMetrics,
    /// System color of the unselected tab items.
    pub(crate) tab_unselected: &'static str,
}

/// The iOS 26 bars (recorded in the iOS 26.2 Simulator, Stage 13d: `chrome.views` and the
/// navigation gallery of `fixtures/conformance/iphone-17-*.json` and `iphone-air.json`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct GlassBars {
    /// Height of a navigation bar item's glass (a circle around a symbol, else a capsule),
    /// and of the bar's item row (the title is centred on it).
    pub(crate) item_height: f32,
    /// Space between a bar button's frame and its glass, on every side.
    pub(crate) item_inset: f32,
    /// Horizontal padding of a text bar button's label inside its frame (the frame is
    /// `item_height − 2 × item_inset` high).
    pub(crate) button_padding: f32,
    /// Space below the item row: the navigation bar is `item_height + bar_bottom` high.
    pub(crate) bar_bottom: f32,
    /// Height of a bottom toolbar item's glass.
    pub(crate) bottom_item_height: f32,
    /// Space between the top of the bottom toolbar and its items' glass (the glass hangs
    /// into the bottom inset, like the tab bar).
    pub(crate) bottom_item_top: f32,
    /// Height of the floating tab bar capsule.
    pub(crate) tab_bar_height: f32,
    /// Width of one tab button (and of the selected tab's pill).
    pub(crate) tab_width: f32,
    /// How much neighbouring tab buttons overlap (they are `tab_width − tab_overlap` apart).
    pub(crate) tab_overlap: f32,
    /// Inset of the tab bar's buttons inside the capsule.
    pub(crate) tab_inset: f32,
    /// System color of the selected tab's pill.
    pub(crate) tab_pill: &'static str,
    /// The bars of a compact vertical size class (landscape).
    pub(crate) compact: CompactGlassBars,
}

/// The iOS 26 bars in landscape (recorded on the 17 Pro, 17 Pro Max and Air, Stage 13d): the
/// navigation bar starts 24 pt below the screen top with its items 38 pt from the side
/// edges; the tab bar is a 44 pt capsule centred at the top of a 44 pt bar above the bottom
/// inset, its buttons fitted to an icon beside a 12 pt title.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CompactGlassBars {
    /// Space between the screen top and the navigation bar.
    pub(crate) nav_top: f32,
    /// Distance of the bar items' glass from the screen's side edges.
    pub(crate) item_edge: f32,
    /// Height of the tab bar above the bottom inset (and of its capsule).
    pub(crate) tab_bar_height: f32,
    /// Space between two tab buttons.
    pub(crate) tab_spacing: f32,
    /// Padding of a tab button around its icon and title.
    pub(crate) tab_padding: Insets,
    /// Space between a tab's icon and its title.
    pub(crate) tab_item_spacing: f32,
    /// Point size of a tab title.
    pub(crate) tab_title_size: f32,
}

/// The search field of `.searchable`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SearchMetrics {
    /// Height of the field.
    pub(crate) height: f32,
    /// Corner radius (`height / 2`: a capsule).
    pub(crate) radius: f32,
    /// System color of the field.
    pub(crate) fill: &'static str,
    /// Padding around the field (the search bar under the navigation bar).
    pub(crate) insets: Insets,
    /// Padding of the icon and text inside the field.
    pub(crate) padding: f32,
    /// Point size of the magnifying glass.
    pub(crate) icon_size: f32,
    /// System color of the magnifying glass.
    pub(crate) icon_color: &'static str,
}

/// Bar metrics of a compact vertical size class (iPhones in landscape): shorter bars, no
/// large titles, tab items with the title beside the icon, full-height sheets.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CompactBars {
    /// Height of the navigation bar.
    pub(crate) nav_bar_height: f32,
    /// Height of the tab bar above the bottom inset.
    pub(crate) tab_bar_height: f32,
    /// Height of a bottom toolbar.
    pub(crate) bottom_bar_height: f32,
    /// Size of a tab bar icon (font size).
    pub(crate) tab_icon_size: f32,
    /// Size of a tab bar title (font size).
    pub(crate) tab_title_size: f32,
    /// Space between a tab icon and its title.
    pub(crate) tab_item_spacing: f32,
}

impl BarMetrics {
    /// The metrics of a compact vertical size class.
    pub(crate) fn compacted(mut self) -> Self {
        let c = self.compact;
        self.nav_bar_height = c.nav_bar_height;
        self.tab_bar_height = c.tab_bar_height;
        self.bottom_bar_height = c.bottom_bar_height;
        self.tab_icon_size = c.tab_icon_size;
        self.tab_title_size = c.tab_title_size;
        if let Some(g) = &mut self.glass {
            self.tab_bar_height = g.compact.tab_bar_height;
            self.tab_title_size = g.compact.tab_title_size;
            g.tab_bar_height = g.compact.tab_bar_height;
        }
        self.sheet_top = 0.0;
        self.sheet_top_home_button = 0.0;
        self
    }
}

/// Liquid Glass paint (ADR-0022): flat translucent fills with a hairline rim and a soft
/// shadow, no blur.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GlassMetrics {
    /// `Glass.regular` over a light background.
    pub(crate) fill_light: Color,
    /// `Glass.regular` over a dark background.
    pub(crate) fill_dark: Color,
    /// `Glass.clear`, light.
    pub(crate) clear_light: Color,
    /// `Glass.clear`, dark.
    pub(crate) clear_dark: Color,
    /// Opacity of a tint (`.glassProminent`, `Glass.tint(_:)`).
    pub(crate) tint_opacity: f32,
    /// Rim, light.
    pub(crate) rim_light: Color,
    /// Rim, dark.
    pub(crate) rim_dark: Color,
    /// Rim width (0: none).
    pub(crate) rim_width: f32,
    /// Shadow color (transparent: none).
    pub(crate) shadow: Color,
    /// Shadow blur radius.
    pub(crate) shadow_radius: f32,
    /// Shadow offset down.
    pub(crate) shadow_y: f32,
}

/// A chrome theme.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Theme {
    /// Lists and forms.
    pub(crate) list: ListMetrics,
    /// Buttons.
    pub(crate) button: ButtonMetrics,
    /// Other controls.
    pub(crate) control: ControlMetrics,
    /// Bars.
    pub(crate) bar: BarMetrics,
    /// Liquid Glass paint (the iOS 26 bars and controls, and the glass styles anywhere).
    pub(crate) glass: GlassMetrics,
}

/// Padding of the glass buttons by control size (mini … extra large): the bordered
/// buttons' (iOS 26.2 Simulator: a `.glass` button is 34.33 pt high, `.glassProminent`
/// as wide as `.borderedProminent`).
const GLASS_BUTTON_INSETS: [Insets; 5] = [
    Insets::new(2.0, 8.0, 2.0, 8.0),
    Insets::new(5.0, 10.0, 5.0, 10.0),
    Insets::new(7.0, 12.0, 7.0, 12.0),
    Insets::new(15.0, 20.0, 15.0, 20.0),
    Insets::new(16.0, 24.0, 16.0, 24.0),
];

/// Glass paint, the same in both themes (the glass styles exist on iOS 26 only, but a
/// preview drawn with the iOS 18 theme still shows them). Read off the iOS 26.2 Simulator
/// screenshots (Stage 13c): light glass is a nearly opaque white with a diffuse shadow,
/// dark glass a near-black gray with a brighter 1 pt rim.
const GLASS: GlassMetrics = GlassMetrics {
    fill_light: Color::rgba(1.0, 1.0, 1.0, 0.8),
    fill_dark: Color::rgba(0.11, 0.11, 0.12, 0.9),
    clear_light: Color::rgba(1.0, 1.0, 1.0, 0.3),
    clear_dark: Color::rgba(0.11, 0.11, 0.12, 0.3),
    tint_opacity: 1.0,
    rim_light: Color::rgba(0.0, 0.0, 0.0, 0.04),
    rim_dark: Color::rgba(1.0, 1.0, 1.0, 0.1),
    rim_width: 1.0,
    shadow: Color::rgba(0.0, 0.0, 0.0, 0.08),
    shadow_radius: 12.0,
    shadow_y: 2.0,
};

/// iOS 17 / 18 metrics (measured on iPhone 16 Pro screenshots at the "Large" Dynamic Type
/// size).
pub(crate) const IOS18: Theme = Theme {
    // Inset-grouped and plain list geometry measured in the iOS 18.6 Simulator (Stage 11b
    // conformance references, iPhone 16 Pro and SE 3): rows of 44 pt whose separators add no
    // height, headers 17 pt below the section top and 6 pt above the card, footers 6 pt below
    // it with 12 pt under the text, 29 pt from a footer to the next header, plain headers 48 pt.
    list: ListMetrics {
        content_inset: 20.0,
        // iOS 18.5 screenshots: as between two cards, but right under a large title.
        first_section: (106.0 / 3.0, 0.0),
        empty_header_footer: 17.5,
        margin_wide: 20.0,
        margin_compact: 16.0,
        // Recorded (Stage 13b): 16 pt on the 390 pt wide iPhone 16e, 20 pt on the 402 pt
        // iPhone 16 Pro.
        wide_screen: 395.0,
        landscape_compact: false,
        card_radius: 10.0,
        row_min_height: 44.0,
        row_vertical: 11.0,
        flexible_row_vertical: 4.0,
        header_padding: (17.0, 6.0),
        prominent_header_padding: (23.0 / 3.0, 32.0 / 3.0),
        footer_padding: (6.0, 12.0),
        plain_header_height: 48.0,
        icon_spacing: 12.0,
        // Measured: a `Label` row's title starts ≈ 44 pt after the icon's leading edge.
        icon_width: 32.0,
        header_style: TextStyle::Footnote,
        header_uppercase: true,
        plain_header_style: TextStyle::Headline,
        footer_style: TextStyle::Footnote,
        separator_trailing_inset: false,
        label_icon_overflows: false,
    },
    button: ButtonMetrics {
        insets: [
            Insets::new(2.0, 8.0, 2.0, 8.0),
            // Small: 28 pt high around a subheadline label (iOS 18.6 Simulator).
            Insets::new(5.0, 10.0, 5.0, 10.0),
            Insets::new(7.0, 12.0, 7.0, 12.0),
            // Large: 50.33 pt high around a body label (iOS 18.6 control gallery, Stage 13c).
            Insets::new(15.0, 20.0, 15.0, 20.0),
            Insets::new(16.0, 24.0, 16.0, 24.0),
        ],
        radius: [6.0, 7.0, 8.0, 12.0, 14.0],
        bordered_tint_opacity: 0.15,
        glass_insets: GLASS_BUTTON_INSETS,
        capsule: false,
        bordered_fill: "secondarySystemFill",
    },
    control: ControlMetrics {
        switch_size: Size::new(51.0, 31.0),
        switch_knob_width: 27.0,
        // Frames measured in the iOS 18.6 Simulator (the knob stays 27 pt).
        slider_height: 31.0,
        slider_knob: Size::new(27.0, 27.0),
        slider_track: 4.0,
        progress_track: 4.0,
        spinner_size: 20.0,
        spinner_large: 37.0,
        stepper_size: Size::new(94.0, 32.0),
        stepper_radius: 8.0,
        stepper_symbol_weight: 500.0,
        stepper_divider: 18.0,
        segmented_height: 31.0,
        segmented_radius: 9.0,
        segmented_inset: 2.0,
        // 34 pt high around a 20.33 pt body line (iOS 18.6 control gallery, Stage 13c).
        rounded_field_insets: Insets::new(41.0 / 6.0, 8.0, 41.0 / 6.0, 8.0),
        rounded_field_radius: 5.0,
        pill_insets: Insets::new(6.0, 11.0, 6.0, 11.0),
        pill_radius: 6.0,
        gauge_size: 58.0,
        gauge_line: 6.0,
        list_row_compact: false,
        list_slider_height: 31.0,
    },
    bar: BarMetrics {
        nav_bar_height: 44.0,
        large_title_margin: 16.0,
        // Recorded (`navigationBarLarge`, iOS 18.6 and 26.2): a 52 pt view whose 40.67 pt label
        // starts at 3.67 (3×), or whose 41 pt label starts at 3.5 (2×).
        large_title_height: 52.0,
        large_title_lift: 2.0,
        bar_item_margin: 16.0,
        bar_item_spacing: 16.0,
        tab_bar_height: 49.0,
        tab_icon_size: 23.0,
        tab_title_size: 10.0,
        bottom_bar_height: 49.0,
        page_dot: 8.0,
        // Measured (iOS 18.6 Simulator): the sheet's content area starts at 72 on the
        // iPhone 16 Pro (safe top 62) and at 40 on the SE (safe top 20).
        sheet_top: 10.0,
        sheet_top_home_button: 20.0,
        sheet_radius: 10.0,
        // UIKit's compact bars (iOS 18): recorded in the iOS 18.6 Simulator (Stage 13b,
        // iPhone 16 Pro, 16e and SE in landscape): the navigation bar keeps 44 pt (inline
        // title), the tab bar and the toolbar are 32 pt above the bottom inset. Tab items put
        // a smaller icon beside the title (icon and title sizes still estimated).
        compact: CompactBars {
            nav_bar_height: 44.0,
            tab_bar_height: 32.0,
            bottom_bar_height: 32.0,
            tab_icon_size: 18.0,
            tab_title_size: 13.0,
            tab_item_spacing: 6.0,
        },
        glass: None,
        search: SearchMetrics {
            height: 36.0,
            radius: 10.0,
            fill: "tertiarySystemFill",
            // The search bar under a navigation bar is 52 pt high (iOS 18 Simulator).
            // Its field 1.33 pt under the title (iOS 18.5 screenshots).
            insets: Insets::new(4.0 / 3.0, 16.0, 44.0 / 3.0, 16.0),
            padding: 8.0,
            icon_size: 15.0,
            icon_color: "secondaryLabel",
        },
        tab_unselected: "systemGray",
    },
    glass: GLASS,
};

/// iOS 26 (Liquid Glass) metrics, recorded in the iOS 26.2 Simulator on the iPhone 17 Pro,
/// 17 Pro Max and Air (Stage 13d: `fixtures/conformance/iphone-17-pro.json`,
/// `iphone-17-pro-max.json`, `iphone-air.json`). Values marked "screenshot" are still pixel
/// measurements of Stage 13c (±0.33 pt): paint that no frame records. What is not listed is
/// unchanged.
pub(crate) const IOS26: Theme = Theme {
    // Rows of 52 pt (text 15.83 pt from the edges, a `Color` 22 pt high, a `Label` as high as
    // its title) in cards of radius 26 (screenshot); the layout margin is 16 pt up to the
    // 402 pt 17 Pro and 20 pt from the 420 pt Air; headers in the headline style, not
    // uppercased, 10 pt from the content top and the card; footers 8 pt under the card,
    // 16 pt from the next header; plain headers 62.33 pt; a `Label` row's title 40 pt after
    // the icon's leading edge.
    list: ListMetrics {
        wide_screen: 410.0,
        landscape_compact: true,
        card_radius: 26.0,
        row_min_height: 52.0,
        row_vertical: 15.0,
        flexible_row_vertical: 15.0,
        first_section: (20.0, 20.0),
        header_padding: (10.0, 10.0),
        prominent_header_padding: (10.0, 10.0),
        footer_padding: (8.0, 6.0),
        plain_header_height: 187.0 / 3.0,
        icon_width: 28.0,
        header_style: TextStyle::Headline,
        header_uppercase: false,
        separator_trailing_inset: true,
        label_icon_overflows: true,
        ..IOS18.list
    },
    // Bordered and prominent buttons keep their sizes but become capsules; `.bordered`
    // sits on a gray fill instead of the tint (gallery: 34.33 / 28 / 50.33 pt high).
    button: ButtonMetrics {
        capsule: true,
        ..IOS18.button
    },
    // Switch 63 × 28, slider 31 pt, stepper 32 pt, segmented control 31 pt (gallery and L23);
    // the knob and track shapes are screenshot measurements. In a list row a switch is as
    // high as its label and a slider 22 pt (L30, L38, hig/Clean).
    control: ControlMetrics {
        switch_size: Size::new(63.0, 28.0),
        switch_knob_width: 37.0,
        slider_knob: Size::new(38.0, 24.0),
        slider_track: 6.0,
        stepper_size: Size::new(93.0, 32.0),
        stepper_radius: 16.0,
        stepper_symbol_weight: 600.0,
        stepper_divider: 22.0,
        segmented_height: 31.0,
        segmented_radius: 15.5,
        segmented_inset: 2.5,
        list_row_compact: true,
        list_slider_height: 22.0,
        ..IOS18.control
    },
    // The navigation bar starts at the top safe-area inset: a 44 pt item row (glass circles
    // and capsules at the layout margin, the title centred on it) and 10 pt below; the large
    // title 3.67 pt under it at the layout margin (106 pt in all); the search field adds
    // 60 pt (a 44 pt capsule, its top 1 pt under the bar: screenshot); the tab bar floats
    // (a 62 pt capsule from the top of the 49 pt bar, 94 pt buttons 86 pt apart); a page
    // sheet's content starts at the top safe-area inset (hig/TopLayer).
    bar: BarMetrics {
        sheet_top: 0.0,
        bar_item_margin: 16.0,
        bar_item_spacing: 12.0,
        glass: Some(GlassBars {
            item_height: 44.0,
            item_inset: 4.0,
            button_padding: 12.0,
            bar_bottom: 10.0,
            // Screenshot (Stage 13c): the 36 pt high button on 48 pt of glass.
            bottom_item_height: 48.0,
            // The 36 pt button frame recorded 13 pt below the 49 pt bar's top (gallery).
            bottom_item_top: 7.0,
            tab_bar_height: 62.0,
            tab_width: 94.0,
            tab_overlap: 8.0,
            tab_inset: 4.0,
            tab_pill: "secondarySystemFill",
            compact: CompactGlassBars {
                nav_top: 24.0,
                item_edge: 38.0,
                tab_bar_height: 44.0,
                tab_spacing: 4.0,
                tab_padding: Insets::new(0.0, 6.0, 0.0, 32.0 / 3.0),
                tab_item_spacing: 8.0,
                tab_title_size: 12.0,
            },
        }),
        search: SearchMetrics {
            height: 44.0,
            radius: 22.0,
            fill: "secondarySystemFill",
            insets: Insets::new(1.0, 16.0, 15.0, 16.0),
            padding: 14.0,
            icon_size: 17.0,
            icon_color: "label",
        },
        tab_unselected: "label",
        ..IOS18.bar
    },
    glass: GLASS,
};

/// The theme of an iOS major: Liquid Glass from iOS 26, the iOS 17 / 18 look before.
pub(crate) fn for_ios(major: u8) -> &'static Theme {
    if major >= 26 { &IOS26 } else { &IOS18 }
}
