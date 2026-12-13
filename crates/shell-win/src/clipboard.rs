//! Clipboard: copy a screenshot (as a DIB and as PNG) and paste text into the focused field.

use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows_sys::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFOHEADER};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows_sys::Win32::System::Ole::{CF_DIB, CF_UNICODETEXT};

use crate::sys::wide;

/// A movable global memory block holding `bytes`.
fn global(bytes: &[u8]) -> Option<HGLOBAL> {
    // SAFETY: allocation of `len` bytes; a null result is handled.
    let h = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) };
    if h.is_null() {
        return None;
    }
    // SAFETY: `h` is a valid movable block of at least `len` bytes.
    let p = unsafe { GlobalLock(h) };
    if p.is_null() {
        // SAFETY: `h` is ours and not yet given to the clipboard.
        unsafe { GlobalFree(h) };
        return None;
    }
    // SAFETY: `p` points to `len` writable bytes that do not overlap `bytes`.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p.cast::<u8>(), bytes.len());
        GlobalUnlock(h);
    }
    Some(h)
}

/// Puts an image on the clipboard: `rgba` (straight alpha, `width × height`) as a 32-bit
/// DIB, and the `png` bytes under the registered "PNG" format. `false` on failure.
pub(crate) fn set_image(hwnd: HWND, rgba: &[u8], width: u32, height: u32, png: &[u8]) -> bool {
    let header = BITMAPINFOHEADER {
        biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).unwrap_or(40),
        biWidth: i32::try_from(width).unwrap_or(0),
        // Positive height: bottom-up rows (the most widely understood DIB layout).
        biHeight: i32::try_from(height).unwrap_or(0),
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        biSizeImage: width.saturating_mul(height).saturating_mul(4),
        biXPelsPerMeter: 0,
        biYPelsPerMeter: 0,
        biClrUsed: 0,
        biClrImportant: 0,
    };
    let mut dib = Vec::with_capacity(40 + rgba.len());
    // SAFETY: `BITMAPINFOHEADER` is a plain C struct; its bytes are copied as they are.
    dib.extend_from_slice(unsafe {
        std::slice::from_raw_parts(
            (&raw const header).cast::<u8>(),
            size_of::<BITMAPINFOHEADER>(),
        )
    });
    let row = width as usize * 4;
    for y in (0..height as usize).rev() {
        for px in rgba
            .get(y * row..(y + 1) * row)
            .unwrap_or_default()
            .as_chunks::<4>()
            .0
        {
            let [r, g, b, a] = *px;
            // Over white: apps that ignore alpha still show a sensible picture.
            let blend = |c: u8| {
                let v = (u32::from(c) * u32::from(a) + 255 * (255 - u32::from(a))) / 255;
                u8::try_from(v).unwrap_or(u8::MAX)
            };
            dib.extend_from_slice(&[blend(b), blend(g), blend(r), 255]);
        }
    }
    // SAFETY: the clipboard is opened for this window and closed below on every path.
    if unsafe { OpenClipboard(hwnd) } == 0 {
        return false;
    }
    let mut ok = false;
    // SAFETY: the clipboard is open.
    unsafe { EmptyClipboard() };
    if let Some(h) = global(&dib) {
        // SAFETY: on success the system owns `h`; on failure we free it.
        if unsafe { SetClipboardData(u32::from(CF_DIB), h as HANDLE) }.is_null() {
            // SAFETY: `h` was not taken by the clipboard, so it is still ours.
            unsafe { GlobalFree(h) };
        } else {
            ok = true;
        }
    }
    let name = wide("PNG");
    // SAFETY: `name` is NUL-terminated.
    let fmt = unsafe { RegisterClipboardFormatW(name.as_ptr()) };
    if fmt != 0
        && let Some(h) = global(png)
    {
        // SAFETY: as above.
        if unsafe { SetClipboardData(fmt, h as HANDLE) }.is_null() {
            // SAFETY: `h` was not taken by the clipboard, so it is still ours.
            unsafe { GlobalFree(h) };
        }
    }
    // SAFETY: closes the clipboard opened above.
    unsafe { CloseClipboard() };
    ok
}

/// The text on the clipboard, if any.
pub(crate) fn get_text(hwnd: HWND) -> Option<String> {
    // SAFETY: the clipboard is opened for this window and closed below.
    if unsafe { OpenClipboard(hwnd) } == 0 {
        return None;
    }
    let mut out = None;
    // SAFETY: the clipboard is open; the handle stays owned by the clipboard.
    let h = unsafe { GetClipboardData(u32::from(CF_UNICODETEXT)) };
    if !h.is_null() {
        // SAFETY: `h` is a global memory handle of CF_UNICODETEXT data.
        let size = unsafe { GlobalSize(h as HGLOBAL) } / 2;
        // SAFETY: as above; locked while read.
        let p = unsafe { GlobalLock(h as HGLOBAL) }.cast::<u16>();
        if !p.is_null() {
            // SAFETY: the block holds `size` UTF-16 units.
            let units = unsafe { std::slice::from_raw_parts(p, size) };
            let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
            out = Some(String::from_utf16_lossy(
                units.get(..end).unwrap_or_default(),
            ));
            // SAFETY: unlocks the block locked above.
            unsafe { GlobalUnlock(h as HGLOBAL) };
        }
    }
    // SAFETY: closes the clipboard opened above.
    unsafe { CloseClipboard() };
    out
}
