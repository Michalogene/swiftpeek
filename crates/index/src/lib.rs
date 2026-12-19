//! Project index (ARCHITECTURE §4.2): project root detection, every `.swift` file of the project
//! parsed and lowered (cached by modification time and content hash, parsed in parallel),
//! declarations across files, previews (`#Preview`, `PreviewProvider`), `@main` entry points,
//! imports with their support level, the module stub registry skeleton, and the scope of a
//! preview: the SwiftPM / Xcode target of its file and the local targets it depends on
//! (Stage 14b).

#![forbid(unsafe_code)]

pub mod check;
mod diagnostic;
mod file;
mod manifest;
pub mod plist;
mod project;
mod root;
mod scope;
mod xcode;

pub use swiftpeek_syntax::modules;

pub use diagnostic::{Category, Diagnostic, Severity};
pub use file::{
    AppEntry, Extension, FileFacts, Import, Preview, PreviewSource, PreviewableVar, StubUse,
    Symbol, SymbolKind, extract,
};
pub use manifest::TargetKind;
pub use project::{
    IndexedFile, MAX_FILE_BYTES, PreviewRef, ProjectIndex, RefreshReport, SymbolRef, content_hash,
};
pub use root::{MAX_FILES, find_project_root, local_modules, relative_key, swift_files};
pub use scope::{Scope, ScopeKind};

/// Name of this crate, used by `swiftpeek --version --verbose` and diagnostics.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod scope_tests;
#[cfg(test)]
mod tests;
