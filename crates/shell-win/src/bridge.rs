//! The `swiftpeek mcp` bridge's link to the app: connects to the user's app instance,
//! starting it (detached, so it outlives the agent) when it is not running, and forwards
//! tool calls over the pipe (ADR-0012).

use std::io;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::time::Duration;

use swiftpeek_protocol::wire::{ClientMsg, WIRE_VERSION};
use swiftpeek_protocol::{Json, Outcome, json};

use crate::client::Client;
use crate::instance::Instance;

/// `DETACHED_PROCESS`: no console for the app.
const DETACHED_PROCESS: u32 = 0x0000_0008;
/// `CREATE_NEW_PROCESS_GROUP`: Ctrl+C in the agent's console does not reach the app.
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
/// `CREATE_BREAKAWAY_FROM_JOB`: the app survives an agent that kills its job on exit.
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
/// How long a starting app may take to open its pipe.
const LAUNCH_WAIT: Duration = Duration::from_secs(10);

/// Starts `exe args…` detached from this process: no console, its own process group, out of
/// the caller's job when allowed (the app outlives the agent or terminal that started it).
///
/// # Errors
/// When the process cannot be created.
pub fn launch_app(exe: &std::path::Path, args: &[String]) -> io::Result<()> {
    keep_std_handles_private();
    let spawn = |flags: u32| {
        std::process::Command::new(exe)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(flags)
            .spawn()
    };
    let base = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    spawn(base | CREATE_BREAKAWAY_FROM_JOB)
        .or_else(|_| spawn(base))
        .map(drop)
}

/// Marks this process's standard handles non-inheritable. `CreateProcess` passes every
/// inheritable handle to the child: without this, the long-lived app would hold the agent's
/// stdio pipes open and the agent would never see the bridge's end of stream.
fn keep_std_handles_private() {
    use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
    use windows_sys::Win32::System::Console::{
        GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: `GetStdHandle` returns this process's handle (or null / invalid, which
        // `SetHandleInformation` rejects harmlessly); only its inherit flag changes.
        unsafe {
            let h = GetStdHandle(which);
            if !h.is_null() {
                SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

/// A lazily connected link to the app.
#[derive(Debug)]
pub struct Bridge {
    inst: Instance,
    exe: PathBuf,
    version: String,
    client: Option<Client>,
}

impl Bridge {
    /// A bridge to `inst`, launching `exe app` when needed; `version` must match the app's.
    #[must_use]
    pub fn new(inst: Instance, exe: PathBuf, version: &str) -> Self {
        Self {
            inst,
            exe,
            version: version.to_owned(),
            client: None,
        }
    }

    /// Connects (and launches the app) if not connected yet. An app that is closing (its
    /// pipe still open but no longer answering) is waited for, then replaced.
    fn ensure(&mut self) -> Result<&mut Client, Outcome> {
        if self.client.is_none() {
            let pipe = self.inst.pipe_name();
            let start = std::time::Instant::now();
            let mut launched = false;
            let mut last_error = String::new();
            let client = loop {
                match Client::connect(&pipe, Duration::from_millis(100)) {
                    Ok(mut c) => match c.hello() {
                        Ok(hello) => break (c, hello),
                        Err(e) => last_error = format!("no hello: {e}"),
                    },
                    Err(e) if e.kind() == io::ErrorKind::NotFound && !launched => {
                        launched = true;
                        self.launch().map_err(|e| {
                            Outcome::error(
                                "app.launch-failed",
                                format!(
                                    "Cannot start the SwiftPeek app ({}): {e}. Run `swiftpeek mcp --headless` to use SwiftPeek without a window.",
                                    self.exe.display()
                                ),
                                json!({}),
                            )
                        })?;
                    }
                    Err(e) => last_error = e.to_string(),
                }
                if start.elapsed() > LAUNCH_WAIT {
                    return Err(Outcome::error(
                        "app.unreachable",
                        format!("The SwiftPeek app did not answer on {pipe}: {last_error}."),
                        json!({}),
                    ));
                }
                std::thread::sleep(Duration::from_millis(30));
            };
            let (client, hello) = client;
            if hello.wire != WIRE_VERSION || hello.version != self.version {
                return Err(Outcome::error(
                    "app.version-mismatch",
                    format!(
                        "A SwiftPeek app of another version ({}, pid {}) is running; this bridge is {}. Close it (`swiftpeek quit`) and call the tool again.",
                        hello.version, hello.pid, self.version
                    ),
                    json!({ "app": hello.version, "bridge": self.version, "pid": hello.pid }),
                ));
            }
            self.client = Some(client);
        }
        self.client.as_mut().ok_or_else(|| {
            Outcome::error("app.unreachable", "No connection to the app.", json!({}))
        })
    }

    fn launch(&self) -> io::Result<()> {
        launch_app(&self.exe, &["app".to_owned()])
    }

    /// Forwards a tool call; a lost connection is retried once on a fresh one (the app may
    /// have been restarted).
    pub fn call(&mut self, tool: &str, arguments: &Json) -> Outcome {
        let msg = ClientMsg::Call {
            tool: tool.to_owned(),
            arguments: arguments.clone(),
            show: false,
        };
        for attempt in 0..2 {
            let client = match self.ensure() {
                Ok(c) => c,
                Err(out) => return out,
            };
            match client.send(&msg) {
                Ok(out) => return out,
                Err(e) => {
                    self.client = None;
                    if attempt == 1 {
                        return Outcome::error(
                            "app.disconnected",
                            format!("The connection to the SwiftPeek app was lost: {e}."),
                            json!({}),
                        );
                    }
                }
            }
        }
        Outcome::error(
            "app.disconnected",
            "The connection to the SwiftPeek app was lost.",
            json!({}),
        )
    }
}
