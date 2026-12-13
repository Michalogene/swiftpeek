//! The app's named pipe: a server accepting one connection per client, restricted to the
//! current user (protected DACL: the user and SYSTEM) and to local clients
//! (`PIPE_REJECT_REMOTE_CLIENTS`). Each connection is a [`File`] carrying newline-delimited
//! JSON (`swiftpeek_protocol::wire`).

use std::fs::File;
use std::io;
use std::os::windows::io::{FromRawHandle, IntoRawHandle, OwnedHandle};

use windows_sys::Win32::Foundation::{
    ERROR_PIPE_CONNECTED, GetLastError, HLOCAL, INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};

use crate::sys::wide;

/// Buffer sizes of a pipe instance (bytes).
const BUFFER: u32 = 64 * 1024;

/// A security descriptor allocated by the system.
struct Descriptor(PSECURITY_DESCRIPTOR);

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: the descriptor was allocated with LocalAlloc by
        // `ConvertStringSecurityDescriptorToSecurityDescriptorW` and is freed once.
        unsafe { LocalFree(self.0 as HLOCAL) };
    }
}

// SAFETY: the descriptor is immutable after creation and only read by `CreateNamedPipeW`.
unsafe impl Send for Descriptor {}

/// A listening pipe.
pub struct PipeServer {
    name: Vec<u16>,
    descriptor: Descriptor,
    /// The instance waiting for the next client.
    next: OwnedHandle,
}

impl std::fmt::Debug for PipeServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PipeServer").finish_non_exhaustive()
    }
}

impl PipeServer {
    /// Creates the pipe `name` (`\\.\pipe\…`) for the user `sid`. Fails if the pipe already
    /// exists (another process owns it).
    ///
    /// # Errors
    /// When the pipe exists or cannot be created.
    pub fn bind(name: &str, sid: &str) -> io::Result<Self> {
        // Protected DACL: full access for the user and SYSTEM only.
        let sddl = wide(&format!("D:P(A;;GA;;;{sid})(A;;GA;;;SY)"));
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: `sddl` is NUL-terminated; `sd` receives a LocalAlloc'ed descriptor.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &raw mut sd,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let descriptor = Descriptor(sd);
        let name = wide(name);
        let next = create(&name, &descriptor, true)?;
        Ok(Self {
            name,
            descriptor,
            next,
        })
    }

    /// Waits for the next client and returns its connection.
    ///
    /// # Errors
    /// When the connection or the next pipe instance fails.
    pub fn accept(&mut self) -> io::Result<File> {
        let h = std::os::windows::io::AsRawHandle::as_raw_handle(&self.next);
        // SAFETY: `h` is a valid pipe instance created in blocking mode; no OVERLAPPED.
        let ok = unsafe { ConnectNamedPipe(h, std::ptr::null_mut()) };
        // SAFETY: reads the last error right after the call.
        if ok == 0 && unsafe { GetLastError() } != ERROR_PIPE_CONNECTED {
            let e = io::Error::last_os_error();
            // The instance is unusable: replace it.
            self.next = create(&self.name, &self.descriptor, false)?;
            return Err(e);
        }
        let fresh = create(&self.name, &self.descriptor, false)?;
        let connected = std::mem::replace(&mut self.next, fresh);
        // SAFETY: the handle is owned (taken out of `OwnedHandle`) and becomes the file's.
        Ok(unsafe { File::from_raw_handle(connected.into_raw_handle()) })
    }
}

fn create(name: &[u16], d: &Descriptor, first: bool) -> io::Result<OwnedHandle> {
    let sa = SECURITY_ATTRIBUTES {
        nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
        lpSecurityDescriptor: d.0,
        bInheritHandle: 0,
    };
    let open_mode = PIPE_ACCESS_DUPLEX
        | if first {
            FILE_FLAG_FIRST_PIPE_INSTANCE
        } else {
            0
        };
    // SAFETY: `name` is NUL-terminated and `sa` points to a valid descriptor for the call.
    let h = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            open_mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            BUFFER,
            BUFFER,
            0,
            &raw const sa,
        )
    };
    if h == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `h` is a new handle owned by this process.
    Ok(unsafe { OwnedHandle::from_raw_handle(h) })
}
