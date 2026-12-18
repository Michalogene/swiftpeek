//! Engine actor: sessions, virtual clock, settle semantics and generations (ARCHITECTURE §3,
//! ADR-0011).
//!
//! [`Engine`] owns the preview sessions (`s1`, `s2`…, Stage 14c) — each with its open preview,
//! project index, interactive [`swiftpeek_runtime::Session`], last render, the semantic
//! elements agents see and its own environment — and the caches they share by scope, and
//! executes [`swiftpeek_protocol::Request`]s to a *settled* state: after an action, pending
//! work (tasks, timers, scroll momentum, transitions) runs on the virtual clock before the
//! answer is built. Every settled state of a session that differs from its previous one gets
//! a new `generation`. A request without `session` addresses the default session, the one
//! opened last.
//!
//! The interpreter is single-threaded and deeply recursive, so the engine lives on its own
//! thread with a large stack; [`EngineHandle`] is the `Send` handle clients (the MCP server,
//! later the window and the IPC bridge) use. A panic inside the engine is caught at that
//! boundary: the client gets an `engine.internal-error` outcome and the preview is reopened
//! from scratch.

#![forbid(unsafe_code)]

mod a11y;
mod engine;
mod ui;

#[cfg(test)]
mod tests;

use std::panic::AssertUnwindSafe;
use std::sync::mpsc;
use std::thread::JoinHandle;

use swiftpeek_protocol::{Outcome, Request, json};

pub use crate::a11y::{AccessibilityItem, NO_LABEL, SMALL_TARGET, SYMBOL_LABEL};
pub use crate::engine::{Engine, Input, OpenStats, View};
pub use swiftpeek_protocol::SessionId;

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

/// Work for the engine thread.
type Job<E> = Box<dyn FnOnce(&mut E) + Send>;

/// A `Send` handle to an engine running on its own large-stack thread. Work is executed one
/// job at a time, in order (a single command queue shared by every client: the MCP server,
/// the window, the file watcher, the IPC connections).
pub struct EngineHandle<E: 'static = Engine> {
    tx: Option<mpsc::Sender<Job<E>>>,
    thread: Option<JoinHandle<()>>,
}

impl<E> std::fmt::Debug for EngineHandle<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineHandle")
            .field("running", &self.tx.is_some())
            .finish()
    }
}

impl EngineHandle<Engine> {
    /// Starts an [`Engine`] resolving relative paths against the current directory.
    ///
    /// # Errors
    /// When the thread cannot be created.
    pub fn spawn() -> std::io::Result<Self> {
        let cwd = std::env::current_dir().unwrap_or_default();
        Self::spawn_with(move || Engine::new(cwd))
    }
}

impl<E: Execute + 'static> EngineHandle<E> {
    /// Starts the executor `make` builds, on its own thread.
    ///
    /// # Errors
    /// When the thread cannot be created.
    pub fn spawn_with<F>(make: F) -> std::io::Result<Self>
    where
        F: FnOnce() -> E + Send + 'static,
    {
        Self::spawn_with_hook(make, |_: &mut E| {})
    }

    /// [`Self::spawn_with`], calling `hook` on the engine thread after every job (the window
    /// uses it to publish a new frame when the generation changed, whoever changed it).
    ///
    /// # Errors
    /// When the thread cannot be created.
    pub fn spawn_with_hook<F, H>(make: F, mut hook: H) -> std::io::Result<Self>
    where
        F: FnOnce() -> E + Send + 'static,
        H: FnMut(&mut E) + Send + 'static,
    {
        let (tx, rx) = mpsc::channel::<Job<E>>();
        let thread = std::thread::Builder::new()
            .name("swiftpeek-engine".to_owned())
            .stack_size(swiftpeek_syntax::FRONTEND_STACK_SIZE)
            .spawn(move || {
                let mut exec = make();
                while let Ok(job) = rx.recv() {
                    job(&mut exec);
                    let _ = guarded(&mut exec, &mut hook);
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
        let sent = self.post(move |e: &mut E| {
            let out = guarded(e, |e| e.execute(req)).unwrap_or_else(internal_error);
            let _ = reply_tx.send(out);
        });
        if !sent {
            return internal_error(false);
        }
        reply_rx.recv().unwrap_or_else(|_| internal_error(false))
    }

    /// Runs `f` on the engine and waits for its result (`None` if the engine is gone or `f`
    /// failed internally; the engine then recovers).
    pub fn run<R, F>(&self, f: F) -> Option<R>
    where
        R: Send + 'static,
        F: FnOnce(&mut E) -> R + Send + 'static,
    {
        let (reply_tx, reply_rx) = mpsc::channel();
        let sent = self.post(move |e: &mut E| {
            if let Ok(r) = guarded(e, f) {
                let _ = reply_tx.send(r);
            }
        });
        if !sent {
            return None;
        }
        reply_rx.recv().ok()
    }

    /// Queues `f` without waiting; `false` if the engine is gone. A panic in `f` is caught
    /// and the engine recovers.
    pub fn post<F>(&self, f: F) -> bool
    where
        F: FnOnce(&mut E) + Send + 'static,
    {
        let job: Job<E> = Box::new(move |e: &mut E| {
            let _ = guarded(e, f);
        });
        self.tx.as_ref().is_some_and(|tx| tx.send(job).is_ok())
    }
}

impl<E: 'static> Drop for EngineHandle<E> {
    fn drop(&mut self) {
        self.tx = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Runs `f` on `exec`, catching a panic: then the executor recovers and the error says
/// whether that worked.
fn guarded<E: Execute, R>(exec: &mut E, f: impl FnOnce(&mut E) -> R) -> Result<R, bool> {
    match std::panic::catch_unwind(AssertUnwindSafe(|| f(exec))) {
        Ok(r) => Ok(r),
        Err(_) => Err(std::panic::catch_unwind(AssertUnwindSafe(|| exec.recover())).is_ok()),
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
