//! System chrome and control metrics as a theme (ARCHITECTURE §4.4): navigation bar, large
//! titles, tab bar, lists and the static look of controls. `ios18` is the only theme for now;
//! an `ios26` (Liquid Glass) theme can change these values without touching layout or
//! semantics. Colors are system color names resolved against the color scheme.

use swiftpeek_layout::{Insets, Size};
use swiftpeek_text::TextStyle;

/// Metrics of lists and forms.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ListMetrics {
    /// Vertical space between inset-grouped sections.
    pub(crate) section_spacing: f32,
    /// Space above the first and below the last section.
    pub(crate) content_inset: f32,
    /// Horizontal margin of the inset-grouped cards.
    pub(crate) card_margin: f32,
    /// Corner radius of the cards.
    pub(crate) card_radius: f32,
    /// Minimum row height.
    pub(crate) row_min_height: f32,
    /// Padding inside a row.
    pub(crate) row_insets: Insets,
    /// Header padding (inset-grouped).
    pub(crate) header_insets: Insets,
    /// Footer padding (inset-grouped).
    pub(crate) footer_insets: Insets,
    /// Header padding (plain).
    pub(crate) plain_header_insets: Insets,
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
    /// Gap between the top of the safe area and a page sheet.
    pub(crate) sheet_top: f32,
    /// Corner radius of a page sheet.
    pub(crate) sheet_radius: f32,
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
    list: ListMetrics {
        section_spacing: 35.0,
        content_inset: 20.0,
        card_margin: 20.0,
        card_radius: 10.0,
        row_min_height: 44.0,
        row_insets: Insets::new(11.0, 16.0, 11.0, 16.0),
        header_insets: Insets::new(0.0, 16.0, 7.0, 16.0),
        footer_insets: Insets::new(7.0, 16.0, 0.0, 16.0),
        plain_header_insets: Insets::new(6.0, 16.0, 6.0, 16.0),
        icon_spacing: 12.0,
        icon_width: 28.0,
        header_style: TextStyle::Footnote,
        plain_header_style: TextStyle::Headline,
        footer_style: TextStyle::Footnote,
    },
    button: ButtonMetrics {
        insets: [
            Insets::new(2.0, 8.0, 2.0, 8.0),
            Insets::new(4.0, 10.0, 4.0, 10.0),
            Insets::new(7.0, 12.0, 7.0, 12.0),
            Insets::new(14.0, 20.0, 14.0, 20.0),
            Insets::new(16.0, 24.0, 16.0, 24.0),
        ],
        radius: [6.0, 7.0, 8.0, 12.0, 14.0],
        bordered_tint_opacity: 0.15,
    },
    control: ControlMetrics {
        switch_size: Size::new(51.0, 31.0),
        slider_height: 28.0,
        progress_track: 4.0,
        spinner_size: 20.0,
        spinner_large: 37.0,
        stepper_size: Size::new(94.0, 32.0),
        stepper_radius: 8.0,
        segmented_height: 32.0,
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
        sheet_top: 10.0,
        sheet_radius: 10.0,
    },
};
