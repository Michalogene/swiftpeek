//! Declarative SwiftUI/Foundation API registry (initializers, modifiers, parameter kinds,
//! defaults) — ARCHITECTURE §4.3.
//!
//! The registry is written as a Swift interface (`src/swiftui.swiftinterface`) and parsed by
//! SwiftPeek's own front-end at first use ([`api`]). It gives the interpreter what a type
//! checker would otherwise provide for the SwiftUI surface:
//! - **contextual implicit members**: the expected type of every parameter, so `.headline`,
//!   `.bordered` or `.red` resolve against `Font`, `PrimitiveButtonStyle` or `ShapeStyle`
//!   ([`Api::static_member`], conformers searched for protocols);
//! - **overload selection by labels**: [`match_call`] binds arguments to parameters with Swift's
//!   rules (labels, defaults, variadics, forward-scan trailing closures);
//! - **result-builder parameters**: closure parameters returning a view are marked
//!   [`ParamSpec::builder`].
//!
//! Semantics (what a modifier does) belong to the runtime; the registry only describes the
//! surface. It will also generate `docs/compatibility.md` and the MCP `capabilities` answer.

#![forbid(unsafe_code)]

mod registry;
mod sig;
mod ty;

use std::sync::OnceLock;

pub use registry::{Api, CaseSpec, StaticMember, TypeKind, TypeSpec};
pub use sig::{ArgShape, FuncSpec, ParamSpec, match_call};
pub use ty::{Ty, is_float_name, is_int_name};

/// Name of this crate, used by `swiftpeek --version --verbose` and diagnostics.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// The bundled SwiftUI interface.
pub const SWIFTUI_INTERFACE: &str = include_str!("swiftui.swiftinterface");

/// The registry built from the bundled interfaces (parsed once, on first use).
#[must_use]
pub fn api() -> &'static Api {
    static API: OnceLock<Api> = OnceLock::new();
    API.get_or_init(|| Api::from_sources(&[("swiftui.swiftinterface", SWIFTUI_INTERFACE)]))
}

#[cfg(test)]
mod tests;
