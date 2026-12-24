//! Windows shell: the floating iPhone window, input mapping, the named-pipe IPC server and
//! client, the single-instance guard and the file watcher (ARCHITECTURE §3, §4.9, ADR-0012).
//!
//! This is the only crate of the workspace allowed to use `unsafe` (Win32 FFI through
//! `windows-sys`). Every `unsafe` block carries a `SAFETY:` comment. On other platforms the
//! crate compiles to the platform-independent parts (the pipe [`client`] reports
//! "unsupported") so that `cargo test --workspace` runs everywhere.

pub mod client;

#[cfg(windows)]
mod app;
#[cfg(windows)]
pub mod bridge;
#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod fonts;
#[cfg(windows)]
mod hud;
#[cfg(windows)]
pub mod instance;
#[cfg(windows)]
pub mod pipe;
#[cfg(windows)]
mod sys;
#[cfg(windows)]
pub mod watch;
#[cfg(windows)]
mod window;

#[cfg(windows)]
pub use crate::app::{AppOptions, run_app, timing};

/// Startup milestones (`SWIFTPEEK_TIMING=1`) are a Windows app feature; a no-op elsewhere.
#[cfg(not(windows))]
pub fn timing(_event: &'static str) {}

/// Lets the texts of this process use the fonts installed with Windows for emoji, Chinese, Japanese,
/// Korean and symbols (ADR-0036). `SWIFTPEEK_SYSTEM_FONTS=0` leaves them out: the output is then the
/// same on every machine. Opens no file: a font is mapped when a text needs it. Elsewhere than on
/// Windows, does nothing.
pub fn use_system_fonts() {
    #[cfg(windows)]
    if std::env::var_os("SWIFTPEEK_SYSTEM_FONTS").is_none_or(|v| v != "0")
        && let Some(fonts) = fonts::SystemFonts::new()
    {
        swiftpeek_text::install_fallback_fonts(std::sync::Arc::new(fonts));
    }
}

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// System DPI (96 = 100 %), or `None` when not running on Windows.
#[must_use]
pub fn system_dpi() -> Option<u32> {
    imp::system_dpi()
}

/// `true` for a path whose change can alter a preview (Swift sources and assets outside
/// hidden and build directories); the watcher reloads the preview for those.
#[cfg(windows)]
#[must_use]
pub fn is_relevant_change(p: &std::path::Path) -> bool {
    app::relevant(p)
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;

    pub(super) fn system_dpi() -> Option<u32> {
        // SAFETY: `GetDpiForSystem` takes no arguments, has no preconditions and only reads
        // process-wide DPI state (Windows 10 1607+, below our minimum supported version).
        let dpi = unsafe { GetDpiForSystem() };
        (dpi != 0).then_some(dpi)
    }
}

#[cfg(not(windows))]
mod imp {
    pub(super) fn system_dpi() -> Option<u32> {
        None
    }
}

#[cfg(test)]
mod tests;
