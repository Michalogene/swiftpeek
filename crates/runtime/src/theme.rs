//! System chrome and control metrics as a theme (ARCHITECTURE §4.4): navigation bar, large
//! titles, tab bar, lists and the static look of controls. `ios18` is the only theme for now;
//! an `ios26` (Liquid Glass) theme can change these values without touching layout or
//! semantics. Colors are system color names resolved against the color scheme.

use swiftpeek_layout::{Insets, Size};
use swiftpeek_text::TextStyle;

/// Metrics of lists and forms.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ListMetrics {
    /// Space above the first section when it has no header, and below the last.
    pub(crate) content_inset: f32,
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
    /// Space above and below a section footer's text.
    pub(crate) footer_padding: (f32, f32),
    /// Height of a plain list's section header, and its text's horizontal padding.
    pub(crate) plain_header_height: f32,
    /// Spacing between a row's icon and its title.
    pub(crate) icon_spacing: f32,
    /// Width reserved for the icon of a `Label` row (the separator starts after it).
    pub(crate) icon_width: f32,
    /// Section header text style (inset-grouped: uppercase).
    pub(crate) header_style: TextStyle,
    /// Section header text style (plain).
    pub(crate) plain_header_style: TextStyle,
    /// Footer text style.
    pub(crate) footer_style: TextStyle,
}

impl ListMetrics {
    /// The layout margin on a screen whose short side is `width` points (UIKit keeps the
    /// portrait margin in landscape: recorded on the 16e and the SE).
    pub(crate) fn margin(&self, width: f32) -> f32 {
        if width > self.wide_screen {
            self.margin_wide
        } else {
            self.margin_compact
        }
    }
}

/// Metrics of buttons.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ButtonMetrics {
    /// Padding of bordered buttons, by control size (mini, small, regular, large, extra large).
    pub(crate) insets: [Insets; 5],
    /// Corner radius of bordered buttons, by control size.
    pub(crate) radius: [f32; 5],
    /// Opacity of the tint behind a `.bordered` button.
    pub(crate) bordered_tint_opacity: f32,
}

/// Metrics of the other controls.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ControlMetrics {
    /// `Toggle` switch.
    pub(crate) switch_size: Size,
    /// Height of a `Slider` and diameter of its knob.
    pub(crate) slider_height: f32,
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
    /// Line width of the circular `Gauge`.
    pub(crate) gauge_line: f32,
}

/// Metrics of the navigation bar and tab bar.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BarMetrics {
    /// Height of the navigation bar below the status bar.
    pub(crate) nav_bar_height: f32,
    /// Padding of the large title.
    pub(crate) large_title_insets: Insets,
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
        self.sheet_top = 0.0;
        self.sheet_top_home_button = 0.0;
        self
    }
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
}

/// iOS 17 / 18 metrics (measured on iPhone 16 Pro screenshots at the "Large" Dynamic Type
/// size).
pub(crate) const IOS18: Theme = Theme {
    // Inset-grouped and plain list geometry measured in the iOS 18.6 Simulator (Stage 11b
    // conformance references, iPhone 16 Pro and SE 3): rows of 44 pt whose separators add no
    // height, headers 17 pt below the section top and 6 pt above the card, footers 6 pt below
    // it with 12 pt under the text, 29 pt from a footer to the next header, plain headers 48 pt.
    list: ListMetrics {
        content_inset: 20.0,
        empty_header_footer: 17.5,
        margin_wide: 20.0,
        margin_compact: 16.0,
        // Recorded (Stage 13b): 16 pt on the 390 pt wide iPhone 16e, 20 pt on the 402 pt
        // iPhone 16 Pro.
        wide_screen: 395.0,
        card_radius: 10.0,
        row_min_height: 44.0,
        row_vertical: 11.0,
        flexible_row_vertical: 4.0,
        header_padding: (17.0, 6.0),
        footer_padding: (6.0, 12.0),
        plain_header_height: 48.0,
        icon_spacing: 12.0,
        // Measured: a `Label` row's title starts ≈ 44 pt after the icon's leading edge.
        icon_width: 32.0,
        header_style: TextStyle::Footnote,
        plain_header_style: TextStyle::Headline,
        footer_style: TextStyle::Footnote,
    },
    button: ButtonMetrics {
        insets: [
            Insets::new(2.0, 8.0, 2.0, 8.0),
            // Small: 28 pt high around a subheadline label (iOS 18.6 Simulator).
            Insets::new(5.0, 10.0, 5.0, 10.0),
            Insets::new(7.0, 12.0, 7.0, 12.0),
            Insets::new(14.0, 20.0, 14.0, 20.0),
            Insets::new(16.0, 24.0, 16.0, 24.0),
        ],
        radius: [6.0, 7.0, 8.0, 12.0, 14.0],
        bordered_tint_opacity: 0.15,
    },
    control: ControlMetrics {
        switch_size: Size::new(51.0, 31.0),
        // Frames measured in the iOS 18.6 Simulator (the knob stays 27 pt).
        slider_height: 31.0,
        progress_track: 4.0,
        spinner_size: 20.0,
        spinner_large: 37.0,
        stepper_size: Size::new(94.0, 32.0),
        stepper_radius: 8.0,
        segmented_height: 31.0,
        segmented_radius: 9.0,
        segmented_inset: 2.0,
        rounded_field_insets: Insets::new(7.0, 8.0, 7.0, 8.0),
        rounded_field_radius: 5.0,
        pill_insets: Insets::new(6.0, 11.0, 6.0, 11.0),
        pill_radius: 6.0,
        gauge_size: 58.0,
        gauge_line: 6.0,
    },
    bar: BarMetrics {
        nav_bar_height: 44.0,
        large_title_insets: Insets::new(3.0, 16.0, 8.0, 16.0),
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
    },
};
