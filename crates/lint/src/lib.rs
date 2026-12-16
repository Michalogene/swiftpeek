//! Human Interface Guidelines checks on the rendered screen (ARCHITECTURE §4.12, ADR-0015).
//!
//! [`check`] looks at a settled render — the laid-out view tree, its visible frames and its
//! pixels — and reports what an iOS reviewer would point at:
//!
//! | Code | What |
//! |---|---|
//! | `hig.touch-target` | a tappable view whose hit area is smaller than 44 × 44 pt |
//! | `hig.safe-area` | text or controls under the Dynamic Island, the status bar or the home indicator |
//! | `hig.offscreen` | content cut by the screen edge that no scroll view can bring into view |
//! | `hig.contrast` | text whose WCAG contrast ratio, measured on the rendered pixels behind it, is too low |
//! | `hig.text-truncated` | text cut with "…" or cut by a clip |
//! | `hig.overlap` | texts drawn over each other, tappable views whose hit areas overlap |
//!
//! Only the top layer is checked (the open sheet, alert or menu, else the screen), and the
//! system chrome (bars, tab bar, alerts, menus, the parts of system controls) is left out:
//! its metrics are Apple's, not the app's. Everything is deterministic: same render, same
//! findings, same order. [`overlay`] draws findings over a display list for the window.

#![forbid(unsafe_code)]

mod checks;
mod context;
mod contrast;
mod overlay;
#[cfg(test)]
mod tests;

use swiftpeek_devices::DeviceProfile;
use swiftpeek_index::Severity;
use swiftpeek_layout::Rect;
use swiftpeek_runtime::{NodeId, Rendered, SourceLoc};

pub use crate::contrast::{contrast_ratio, relative_luminance};
pub use crate::overlay::{callout, overlay, overlay_color};

/// Name of this crate, used by `swiftpeek --version --verbose` and diagnostics.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// The codes [`check`] reports, in report order.
pub const CODES: &[&str] = &[
    TOUCH_TARGET,
    SAFE_AREA,
    OFFSCREEN,
    CONTRAST,
    TEXT_TRUNCATED,
    OVERLAP,
];

/// A tappable view smaller than 44 × 44 pt.
pub const TOUCH_TARGET: &str = "hig.touch-target";
/// Content under the Dynamic Island, the status bar or the home indicator.
pub const SAFE_AREA: &str = "hig.safe-area";
/// Content cut by the screen that cannot be scrolled into view.
pub const OFFSCREEN: &str = "hig.offscreen";
/// Text with a low contrast ratio against the pixels behind it.
pub const CONTRAST: &str = "hig.contrast";
/// Text truncated with "…" or cut by a clip.
pub const TEXT_TRUNCATED: &str = "hig.text-truncated";
/// Overlapping texts or hit areas.
pub const OVERLAP: &str = "hig.overlap";

/// Smallest comfortable touch target side, in points (HIG "Accessibility").
pub const MIN_TOUCH: f32 = 44.0;
/// Most findings of one code per render (the rest are counted in the last one's message).
pub const MAX_PER_CODE: usize = 25;

/// One HIG finding.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    /// One of [`CODES`].
    pub code: &'static str,
    /// Severity.
    pub severity: Severity,
    /// What is wrong, naming the view.
    pub message: String,
    /// A suggested fix.
    pub hint: Option<String>,
    /// The node the finding is about.
    pub node: NodeId,
    /// The area to highlight, in screen points (the visible part concerned).
    pub rect: Rect,
    /// A short tag for overlays (`30×22`, `2.3:1`, `island`…).
    pub tag: String,
    /// The program call that built the node (or its nearest ancestor that has one).
    pub source: Option<SourceLoc>,
}

/// Runs every check on `rendered`, a render of `device`'s screen.
#[must_use]
pub fn check(rendered: &Rendered, device: &DeviceProfile) -> Vec<Finding> {
    let cx = context::Context::new(rendered, device);
    let mut out = Vec::new();
    for (code, findings) in [
        (TOUCH_TARGET, checks::touch_targets(&cx)),
        (SAFE_AREA, checks::safe_area(&cx)),
        (OFFSCREEN, checks::offscreen(&cx)),
        (CONTRAST, contrast::check(&cx)),
        (TEXT_TRUNCATED, checks::truncated(&cx)),
        (OVERLAP, checks::overlaps(&cx)),
    ] {
        out.extend(cap(code, findings));
    }
    out
}

/// Keeps the first [`MAX_PER_CODE`] findings; the last kept one says how many were left out.
fn cap(code: &str, mut findings: Vec<Finding>) -> Vec<Finding> {
    if findings.len() > MAX_PER_CODE {
        let more = findings.len() - MAX_PER_CODE;
        findings.truncate(MAX_PER_CODE);
        if let Some(last) = findings.last_mut() {
            last.message
                .push_str(&format!(" ({more} more `{code}` finding(s) not listed.)"));
        }
    }
    findings
}
