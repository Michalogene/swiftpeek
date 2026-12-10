//! Tree-walking interpreter for the Swift subset UI code uses: values, environments, stdlib and Foundation shims.
//!
//! Stage 1 skeleton: the crate compiles and has its place in the workspace; the implementation
//! lands in the stage listed in `docs/ROADMAP.md`. See `docs/ARCHITECTURE.md` for the design.

#![forbid(unsafe_code)]

/// Name of this crate, used by `swiftpeek --version --verbose` and diagnostics.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests {
    #[test]
    fn crate_name_is_prefixed() {
        assert!(super::CRATE_NAME.starts_with("swiftpeek-"));
    }
}
