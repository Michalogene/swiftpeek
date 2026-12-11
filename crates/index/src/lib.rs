//! Project index (ARCHITECTURE §4.2): project root detection, every `.swift` file of the project
//! parsed and lowered (cached by modification time and content hash, parsed in parallel),
//! declarations across files, previews (`#Preview`, `PreviewProvider`), `@main` entry points,
//! imports with their support level, and the module stub registry skeleton.

#![forbid(unsafe_code)]

mod diagnostic;
mod file;
pub mod modules;
mod project;
mod root;

pub use diagnostic::{Category, Diagnostic, Severity};
pub use file::{
    AppEntry, Extension, FileFacts, Import, Preview, PreviewSource, PreviewableVar, StubUse,
    Symbol, SymbolKind, extract,
};
pub use project::{
    IndexedFile, MAX_FILE_BYTES, PreviewRef, ProjectIndex, RefreshReport, SymbolRef, content_hash,
};
pub use root::{MAX_FILES, find_project_root, local_modules, relative_key, swift_files};

/// Name of this crate, used by `swiftpeek --version --verbose` and diagnostics.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests;
