//! Directory watching with `ReadDirectoryChangesW` (overlapped, recursive) on a thread that
//! sleeps in `WaitForMultipleObjects` between changes: no polling, 0 % CPU while idle.
//! Changes are debounced (an editor's atomic save is several events: temp file, rename,
//! delete) and delivered as one batch of absolute paths.

use std::collections::BTreeSet;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY,
    FILE_NOTIFY_CHANGE_CREATION, FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME,
    FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FILE_NOTIFY_INFORMATION,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadDirectoryChangesW,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::{
    CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects,
};

use crate::sys::wide_os;

/// Quiet time after the last change before a batch is delivered.
pub const DEBOUNCE: Duration = Duration::from_millis(25);
/// Longest a batch waits while changes keep coming.
const MAX_DELAY: Duration = Duration::from_millis(250);
/// Size of the change buffer (bytes, `u32`-aligned).
const BUFFER_WORDS: usize = 16 * 1024;

/// A running watcher; dropping it stops the thread.
pub struct Watcher {
    stop: OwnedHandle,
    thread: Option<JoinHandle<()>>,
    root: PathBuf,
}

impl std::fmt::Debug for Watcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watcher").field("root", &self.root).finish()
    }
}

impl Watcher {
    /// The watched directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // SAFETY: `stop` is a valid event handle owned by this watcher.
        unsafe { SetEvent(self.stop.as_raw_handle()) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn event() -> io::Result<OwnedHandle> {
    // SAFETY: an unnamed manual-reset event, not signalled, default security.
    let h = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    if h.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `h` is a new handle owned here.
    Ok(unsafe { OwnedHandle::from_raw_handle(h) })
}

/// Watches `dir` and its subdirectories; `on_change` receives each debounced batch of
/// changed paths (an empty batch means "too many changes to list: rescan everything").
///
/// # Errors
/// When the directory cannot be opened.
pub fn watch(
    dir: &Path,
    mut on_change: impl FnMut(Vec<PathBuf>) + Send + 'static,
) -> io::Result<Watcher> {
    let name = wide_os(dir.as_os_str());
    // SAFETY: `name` is NUL-terminated; a directory handle for change notifications.
    let h = unsafe {
        CreateFileW(
            name.as_ptr(),
            FILE_LIST_DIRECTORY,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
            std::ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `h` is a new handle owned here.
    let dir_handle = unsafe { OwnedHandle::from_raw_handle(h) };
    let stop = event()?;
    let stop_thread = stop.try_clone()?;
    let ready = event()?;
    let root = dir.to_path_buf();
    let base = root.clone();
    // The system records changes only once the first request is issued: `watch` returns
    // after that, so a change made right after it is not lost.
    let (armed_tx, armed_rx) = std::sync::mpsc::channel::<()>();
    let thread = std::thread::Builder::new()
        .name("swiftpeek-watcher".to_owned())
        .spawn(move || {
            let mut buf = vec![0u32; BUFFER_WORDS];
            let mut pending: BTreeSet<PathBuf> = BTreeSet::new();
            let mut overflow = false;
            let mut first: Option<Instant> = None;
            let mut last = Instant::now();
            let dh = dir_handle.as_raw_handle();
            loop {
                // SAFETY: a zeroed OVERLAPPED with our event is the documented setup.
                let mut ov: OVERLAPPED = unsafe { std::mem::zeroed() };
                ov.hEvent = ready.as_raw_handle();
                let bytes = u32::try_from(buf.len() * 4).unwrap_or(u32::MAX);
                // SAFETY: `buf` and `ov` stay alive and unmoved until the request completes
                // or is cancelled and waited for below.
                let ok = unsafe {
                    ReadDirectoryChangesW(
                        dh,
                        buf.as_mut_ptr().cast(),
                        bytes,
                        1,
                        FILE_NOTIFY_CHANGE_FILE_NAME
                            | FILE_NOTIFY_CHANGE_DIR_NAME
                            | FILE_NOTIFY_CHANGE_LAST_WRITE
                            | FILE_NOTIFY_CHANGE_SIZE
                            | FILE_NOTIFY_CHANGE_CREATION,
                        std::ptr::null_mut(),
                        &raw mut ov,
                        None,
                    )
                };
                if ok == 0 {
                    return;
                }
                let _ = armed_tx.send(());
                loop {
                    let timeout = match first {
                        None => INFINITE,
                        Some(f) => {
                            let due = (last + DEBOUNCE).min(f + MAX_DELAY);
                            u32::try_from(due.saturating_duration_since(Instant::now()).as_millis())
                                .unwrap_or(0)
                        }
                    };
                    let handles: [HANDLE; 2] = [ready.as_raw_handle(), stop_thread.as_raw_handle()];
                    // SAFETY: both handles are valid events owned by this thread.
                    let w = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, timeout) };
                    if w == WAIT_OBJECT_0 {
                        let mut n = 0u32;
                        // SAFETY: the request signalled completion; `ov` is the same struct.
                        let done = unsafe { GetOverlappedResult(dh, &raw const ov, &raw mut n, 0) };
                        // SAFETY: manual-reset event re-armed for the next request.
                        unsafe {
                            windows_sys::Win32::System::Threading::ResetEvent(
                                ready.as_raw_handle(),
                            );
                        }
                        if done == 0 {
                            return;
                        }
                        if n == 0 {
                            overflow = true;
                        } else {
                            parse(&buf, n as usize, &base, &mut pending);
                        }
                        last = Instant::now();
                        first.get_or_insert(last);
                        break; // issue the next request
                    } else if w == WAIT_TIMEOUT {
                        let batch = if overflow {
                            Vec::new()
                        } else {
                            std::mem::take(&mut pending).into_iter().collect()
                        };
                        pending.clear();
                        overflow = false;
                        first = None;
                        on_change(batch);
                    } else {
                        // Stop (or a wait failure): cancel the request and wait for it.
                        // SAFETY: cancels this thread's request on a valid handle, then
                        // waits so `buf` / `ov` are no longer used by the system.
                        unsafe {
                            CancelIoEx(dh, &raw const ov);
                            let mut n = 0u32;
                            GetOverlappedResult(dh, &raw const ov, &raw mut n, 1);
                        }
                        return;
                    }
                }
            }
        })?;
    // Disconnected (the first request failed) or slow: watch anyway, as before.
    let _ = armed_rx.recv_timeout(std::time::Duration::from_secs(2));
    Ok(Watcher {
        stop,
        thread: Some(thread),
        root,
    })
}

/// Appends the paths of the `FILE_NOTIFY_INFORMATION` records in the first `n` bytes of
/// `buf`.
fn parse(buf: &[u32], n: usize, base: &Path, out: &mut BTreeSet<PathBuf>) {
    let bytes = n.min(buf.len() * 4);
    let header = std::mem::offset_of!(FILE_NOTIFY_INFORMATION, FileName);
    let mut at = 0usize;
    while at + header <= bytes && at.is_multiple_of(4) {
        let word = |i: usize| buf.get((at + i) / 4).copied().unwrap_or(0);
        let next = word(0) as usize;
        let name_len = word(8) as usize; // bytes
        let start = at + header;
        if start + name_len > bytes {
            break;
        }
        let units: Vec<u16> = (0..name_len / 2)
            .map(|k| {
                let off = start + 2 * k;
                let w = buf.get(off / 4).copied().unwrap_or(0);
                if off.is_multiple_of(4) {
                    w as u16
                } else {
                    (w >> 16) as u16
                }
            })
            .collect();
        out.insert(base.join(String::from_utf16_lossy(&units)));
        if next == 0 {
            break;
        }
        at += next;
    }
}
