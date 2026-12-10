//! Windows shell: Win32 floating iPhone window, input mapping, IPC server and file watcher.
//!
//! This is the only crate of the workspace allowed to use `unsafe` (Win32 FFI through
//! `windows-sys`). Every `unsafe` block carries a `SAFETY:` comment. On other platforms the
//! crate compiles to stubs so that `cargo test --workspace` runs everywhere.
//!
//! Stage 1 skeleton; the window lands in Stage 8.

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// System DPI (96 = 100 %), or `None` when not running on Windows.
#[must_use]
pub fn system_dpi() -> Option<u32> {
    imp::system_dpi()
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
mod tests {
    #[test]
    fn system_dpi_is_plausible() {
        let dpi = super::system_dpi();
        if cfg!(windows) {
            let dpi = dpi.expect("GetDpiForSystem returned 0");
            assert!((72..=960).contains(&dpi), "dpi = {dpi}");
        } else {
            assert_eq!(dpi, None);
        }
    }
}
