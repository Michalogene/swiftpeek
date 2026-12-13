//! One app instance per user: names derived from the user's SID, a named mutex held by the
//! running app, and the named pipe the bridge and later `swiftpeek` processes talk to
//! (ARCHITECTURE §4.9, ADR-0012).

use std::io;
use std::os::windows::io::{FromRawHandle, OwnedHandle};

use windows_sys::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HLOCAL, LocalFree,
};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, OpenProcessToken};

use crate::sys::{from_wide_ptr, wide};

/// The string SID of the user running this process (`S-1-5-21-…`).
///
/// # Errors
/// When the process token cannot be read.
pub fn user_sid() -> io::Result<String> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: `GetCurrentProcess` returns a pseudo-handle; `token` is a valid out pointer.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `token` was just opened by `OpenProcessToken` and is owned here.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    let raw = std::os::windows::io::AsRawHandle::as_raw_handle(&token);
    let mut len = 0u32;
    // SAFETY: querying the size with a null buffer of length 0 is the documented pattern.
    unsafe { GetTokenInformation(raw, TokenUser, std::ptr::null_mut(), 0, &raw mut len) };
    if len == 0 {
        return Err(io::Error::last_os_error());
    }
    // `u64` storage keeps the TOKEN_USER structure aligned.
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: `buf` holds at least `len` writable bytes.
    if unsafe { GetTokenInformation(raw, TokenUser, buf.as_mut_ptr().cast(), len, &raw mut len) }
        == 0
    {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: on success the buffer starts with a properly aligned `TOKEN_USER` whose SID
    // points inside the buffer, which outlives this use.
    let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: `sid` is a valid SID; `text` receives a LocalAlloc'ed string freed below.
    if unsafe { ConvertSidToStringSidW(sid, &raw mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `text` is a NUL-terminated wide string allocated by the system.
    let s = unsafe { from_wide_ptr(text) };
    // SAFETY: `text` was allocated with LocalAlloc by `ConvertSidToStringSidW`.
    unsafe { LocalFree(text as HLOCAL) };
    Ok(s)
}

/// The names of this user's app instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instance {
    /// The user's SID (also used in the pipe's access control list).
    pub sid: String,
    /// `swiftpeek-<SID>` plus the `SWIFTPEEK_INSTANCE` suffix, if any.
    pub base: String,
}

impl Instance {
    /// This user's instance; `suffix` (from `SWIFTPEEK_INSTANCE`, used by tests) selects an
    /// independent one. Characters other than ASCII letters, digits, `-` and `_` are
    /// dropped from the suffix.
    ///
    /// # Errors
    /// When the user's SID cannot be read.
    pub fn current(suffix: Option<&str>) -> io::Result<Self> {
        let sid = user_sid()?;
        let mut base = format!("swiftpeek-{sid}");
        if let Some(s) = suffix {
            let clean: String = s
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                .take(40)
                .collect();
            if !clean.is_empty() {
                base.push('-');
                base.push_str(&clean);
            }
        }
        Ok(Self { sid, base })
    }

    /// `\\.\pipe\swiftpeek-<SID>…`
    #[must_use]
    pub fn pipe_name(&self) -> String {
        format!(r"\\.\pipe\{}", self.base)
    }

    /// `Local\swiftpeek-<SID>…` (the session's namespace).
    #[must_use]
    pub fn mutex_name(&self) -> String {
        format!(r"Local\{}", self.base)
    }
}

/// The named mutex held by the running app.
#[derive(Debug)]
pub struct SingleInstance {
    _mutex: OwnedHandle,
}

impl SingleInstance {
    /// Takes the instance mutex; `Ok(None)` when another app of this instance runs.
    ///
    /// # Errors
    /// When the mutex cannot be created.
    pub fn acquire(inst: &Instance) -> io::Result<Option<Self>> {
        let name = wide(&inst.mutex_name());
        // SAFETY: `name` is NUL-terminated; default security, not initially owned (the
        // mutex is used for its existence, not for locking).
        let h = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        // SAFETY: reads the calling thread's last error right after the call.
        let err = unsafe { GetLastError() };
        if h.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `h` is a valid handle owned by this process.
        let mutex = unsafe { OwnedHandle::from_raw_handle(h) };
        if err == ERROR_ALREADY_EXISTS {
            return Ok(None);
        }
        Ok(Some(Self { _mutex: mutex }))
    }
}
