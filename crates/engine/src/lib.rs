//! Engine actor: sessions, virtual clock, settle semantics and generations (ARCHITECTURE §3,
//! ADR-0011).
//!
//! [`Engine`] owns the open preview — its project index, its interactive
//! [`swiftpeek_runtime::Session`], its last render and the semantic elements agents see — and
//! executes [`swiftpeek_protocol::Request`]s to a *settled* state: after an action, pending
//! work (tasks, timers, scroll momentum, transitions) runs on the virtual clock before the
//! answer is built. Every settled state that differs from the previous one gets a new
//! `generation`.
//!
//! The interpreter is single-threaded and deeply recursive, so the engine lives on its own
//! thread with a large stack; [`EngineHandle`] is the `Send` handle clients (the MCP server,
//! later the window and the IPC bridge) use. A panic inside the engine is caught at that
//! boundary: the client gets an `engine.internal-error` outcome and the preview is reopened
//! from scratch.

#![forbid(unsafe_code)]

mod engine;
mod ui;

#[cfg(test)]
mod tests;

use std::panic::AssertUnwindSafe;
use std::sync::mpsc;
use std::thread::JoinHandle;

use swiftpeek_protocol::{Outcome, Request, json};

pub use crate::engine::Engine;

/// Name of this crate, used by `swiftpeek --version --verbose` and diagnostics.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Something that executes requests on the engine thread.
pub trait Execute {
    /// Executes one request.
    fn execute(&mut self, req: Request) -> Outcome;
    /// Restores a usable state after `execute` panicked.
    fn recover(&mut self);
}

impl Execute for Engine {
    fn execute(&mut self, req: Request) -> Outcome {
        Self::execute(self, req)
    }

    fn recover(&mut self) {
        Self::recover(self);
    }
}

type Job = (Request, mpsc::Sender<Outcome>);

/// A `Send` handle to an engine running on its own large-stack thread. Requests are executed
/// one at a time, in order (a single command queue).
#[derive(Debug)]
pub struct EngineHandle {
    tx: Option<mpsc::Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}

impl EngineHandle {
    /// Starts an [`Engine`] resolving relative paths against the current directory.
    ///
    /// # Errors
    /// When the thread cannot be created.
    pub fn spawn() -> std::io::Result<Self> {
        let cwd = std::env::current_dir().unwrap_or_default();
        Self::spawn_with(move || Engine::new(cwd))
    }

    /// Starts the executor `make` builds, on its own thread.
    ///
    /// # Errors
    /// When the thread cannot be created.
    pub fn spawn_with<E, F>(make: F) -> std::io::Result<Self>
    where
        E: Execute + 'static,
        F: FnOnce() -> E + Send + 'static,
    {
        let (tx, rx) = mpsc::channel::<Job>();
        let thread = std::thread::Builder::new()
            .name("swiftpeek-engine".to_owned())
            .stack_size(swiftpeek_syntax::FRONTEND_STACK_SIZE)
            .spawn(move || {
                let mut exec = make();
                while let Ok((req, reply)) = rx.recv() {
                    let out = match std::panic::catch_unwind(AssertUnwindSafe(|| exec.execute(req)))
                    {
                        Ok(out) => out,
                        Err(_) => {
                            let recovered = std::panic::catch_unwind(AssertUnwindSafe(|| {
                                exec.recover();
                            }))
                            .is_ok();
                            internal_error(recovered)
                        }
                    };
                    let _ = reply.send(out);
                }
            })?;
        Ok(Self {
            tx: Some(tx),
            thread: Some(thread),
        })
    }

    /// Executes `req` and waits for its outcome.
    #[must_use]
    pub fn call(&self, req: Request) -> Outcome {
        let (reply_tx, reply_rx) = mpsc::channel();
        let sent = self
            .tx
            .as_ref()
            .is_some_and(|tx| tx.send((req, reply_tx)).is_ok());
        if !sent {
            return internal_error(false);
        }
        reply_rx.recv().unwrap_or_else(|_| internal_error(false))
    }
}

impl Drop for EngineHandle {
    fn drop(&mut self) {
        self.tx = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The outcome of a request during which the engine failed.
fn internal_error(recovered: bool) -> Outcome {
    Outcome::error(
        "engine.internal-error",
        if recovered {
            "SwiftPeek failed internally while executing this request (this is a bug, please report it). The preview was reopened; its view state was reset."
        } else {
            "SwiftPeek failed internally while executing this request (this is a bug, please report it)."
        },
        json!({ "recovered": recovered }),
    )
}
