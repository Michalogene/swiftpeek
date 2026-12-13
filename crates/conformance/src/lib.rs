//! Differential conformance against real SwiftUI (ROADMAP Stage 11, ADR-0016).
//!
//! The same fixtures are laid out twice: by SwiftPeek, and by SwiftUI in the iOS Simulator
//! through the harness app in `conformance/harness`. Views are matched by their
//! `accessibilityIdentifier`; each one's global frame is compared with a tolerance and the
//! drifts are written to a report.
//!
//! - [`generate`]: the harness sources for a set of fixtures (`cargo xtask conformance
//!   prepare`). Each fixture is copied with its `#Preview` bodies moved into a registry and
//!   `.accessibilityIdentifier(…)` replaced by the harness probe, which also records the frame.
//! - [`reference`]: the JSON the harness writes (`swiftpeek-conformance/1`).
//! - [`ours`]: SwiftPeek's frames of the identified views of a fixture.
//! - [`compare`]: frame matching, tolerances and verdicts.
//! - [`report`]: the Markdown and JSON drift reports (`cargo xtask conformance compare`).

#![forbid(unsafe_code)]

pub mod compare;
pub mod generate;
pub mod ours;
pub mod reference;
pub mod report;

#[cfg(test)]
mod tests;

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// The fixture sets compared against the simulator, as directories of `fixtures/`.
pub const FIXTURE_SETS: &[&str] = &["layout", "hig"];

/// The devices the harness runs on: SwiftPeek profile id and Simulator device type name.
pub const DEVICES: &[(&str, &str)] = &[
    ("iphone-16-pro", "iPhone 16 Pro"),
    ("iphone-se-3", "iPhone SE (3rd generation)"),
];

/// Whether a fixture is rendered in dark mode, by its file name (the layout goldens and the
/// harness follow the same rule).
#[must_use]
pub fn is_dark(file: &str) -> bool {
    file.rsplit('/').next().is_some_and(|f| f.contains("Dark"))
}
