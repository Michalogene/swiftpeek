//! What `@Published`, `ObservableObject` and repeating timers need from the interpreter
//! (ADR-0031); the publishers themselves are written in Swift in the prelude.

use std::rc::Rc;

use swiftpeek_syntax::Span;

use crate::interp::{Ctx, Interp, R};
use crate::program::Wrapper;
use crate::stdlib::Args;
use crate::value::{KeyPathValue, Object, PathComp, Str, Value};

/// The internal functions of this module the prelude calls.
pub(crate) const BUILTINS: &[&str] = &[
    "_startTicks",
    "_stopTicks",
    "_runLoop",
    "_received",
    "_keyName",
];

/// Most repeating timers at once.
const MAX_TIMERS: usize = 100;

/// Most published values waiting for their `onReceive`.
const MAX_RECEIVED: usize = 1_000;

/// Shortest time between two ticks, in seconds (one frame).
const MIN_INTERVAL: f64 = 1.0 / 60.0;

/// Most jobs one `RunLoop.run(until:)` runs.
const MAX_LOOP_JOBS: usize = 1_000;

/// A repeating timer (`Timer.publish`, `Timer.scheduledTimer(repeats: true)`).
#[derive(Debug, Clone)]
pub(crate) struct Ticks {
    id: i64,
    interval: f64,
    /// Time left before the next tick.
    left: f64,
    work: Value,
}

impl Interp {
    /// Calls one of [`BUILTINS`].
    pub(crate) fn observe_builtin(
        &mut self,
        name: &str,
        args: &Args,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let first = args.first().map(|(_, v)| v);
        let seconds = first.and_then(crate::ops::as_f64).unwrap_or(0.0);
        match name {
            "_startTicks" => {
                let Some((_, work)) = args.get(1) else {
                    return Ok(Value::Int(0));
                };
                if self.ticks.len() >= MAX_TIMERS {
                    return Ok(Value::Int(0));
                }
                self.next_ticks += 1;
                let interval = if seconds.is_finite() {
                    seconds.max(MIN_INTERVAL)
                } else {
                    f64::INFINITY
                };
                self.ticks.push(Ticks {
                    id: self.next_ticks,
                    interval,
                    left: interval,
                    work: work.clone(),
                });
                Ok(Value::Int(self.next_ticks))
            }
            "_stopTicks" => {
                if let Some(Value::Int(id)) = first {
                    self.ticks.retain(|t| t.id != *id);
                }
                Ok(Value::Void)
            }
            "_received" => {
                if let (Some(Value::Str(key)), Some((_, v))) = (first, args.get(1))
                    && self.received.len() < MAX_RECEIVED
                {
                    self.received.push((key.to_string(), v.clone()));
                }
                Ok(Value::Void)
            }
            // The name of an `EnvironmentKey`, its enclosing types included.
            "_keyName" => Ok(match first {
                Some(v @ Value::Type(t)) => {
                    let name = self.type_name_of(v);
                    Value::str(name.as_deref().unwrap_or_else(|| t.name()))
                }
                _ => Value::Nil,
            }),
            "_runLoop" => {
                self.run_loop(seconds, span, ctx)?;
                Ok(Value::Void)
            }
            _ => Ok(Value::Void),
        }
    }

    /// Subscribes to `publisher` for the `onReceive` called `key`: its values come back in
    /// [`Self::take_received`] until the result is cancelled.
    pub fn subscribe(&mut self, key: &str, publisher: &Value) -> Value {
        let ctx = self.file_ctx(0);
        let args = vec![("", Value::str(key)), ("", publisher.clone())];
        let r = self.prelude_value("_Receiver", args, Span::default(), &ctx);
        self.settle(r, 0, Span::default())
    }

    /// What was published since the last call, with the key given to [`Self::subscribe`].
    pub fn take_received(&mut self) -> Vec<(String, Value)> {
        std::mem::take(&mut self.received)
    }

    /// `RunLoop.main.run(until:)`: deferred work and timers for `seconds` of virtual time.
    fn run_loop(&mut self, seconds: f64, span: Span, ctx: &Ctx) -> R<()> {
        if !seconds.is_finite() {
            return Ok(());
        }
        let end = self.clock + seconds.max(0.0);
        for _ in 0..MAX_LOOP_JOBS {
            self.tick(ctx.file, span)?;
            let job = self.next_due().filter(|d| *d <= end);
            let tick = self.next_tick().map(|d| self.clock + d);
            match (job, tick.filter(|d| *d <= end)) {
                (None, None) => break,
                (Some(due), tick) if tick.is_none_or(|t| due <= t) => {
                    self.step_ticks((due - self.clock).max(0.0));
                    self.advance_clock_to(due);
                    for job in self.take_due_jobs(due) {
                        self.call_func(&job.work, Vec::new(), span, ctx)?;
                    }
                }
                (_, Some(t)) => {
                    let works = self.step_ticks(t - self.clock);
                    self.advance_clock_to(t);
                    for work in works {
                        self.call_func(&work, Vec::new(), span, ctx)?;
                    }
                }
                (Some(_), None) => {}
            }
        }
        self.step_ticks((end - self.clock).max(0.0));
        self.advance_clock_to(end);
        Ok(())
    }

    /// Time left before the next tick of a repeating timer.
    fn next_tick(&self) -> Option<f64> {
        self.ticks.iter().map(|t| t.left).min_by(f64::total_cmp)
    }

    /// Lets `seconds` pass for the repeating timers: the closures to call, oldest timer first
    /// (a timer ticks once, however long the step is).
    pub fn step_ticks(&mut self, seconds: f64) -> Vec<Value> {
        let mut due = Vec::new();
        for t in &mut self.ticks {
            t.left -= seconds;
            if t.left <= 1e-9 {
                t.left = (t.left + t.interval).max(MIN_INTERVAL);
                due.push(t.work.clone());
            }
        }
        due
    }

    /// The publisher of `object.name` (`$name` of a `@Published` property, or
    /// `objectWillChange`), made on first use.
    pub(crate) fn publisher_of(
        &mut self,
        object: &Rc<Object>,
        name: &str,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let key = (object.id, Str::from(name));
        if let Some(p) = self.published.get(&key) {
            return Ok(p.clone());
        }
        let publisher = if name == WILL_CHANGE {
            self.prelude_value("PassthroughSubject", Vec::new(), span, ctx)?
        } else {
            let path = Value::KeyPath(Rc::new(KeyPathValue {
                root: None,
                comps: vec![PathComp::Member(Rc::from(name))],
            }));
            let args = vec![("", Value::Object(Rc::clone(object))), ("", path)];
            self.prelude_value("_Published", args, span, ctx)?
        };
        self.published.insert(key, publisher.clone());
        Ok(publisher)
    }

    /// `true` if somebody may listen to the changes of `object.name`.
    pub(crate) fn is_observed(&self, object: &Object, name: &Str) -> bool {
        !self.published.is_empty()
            && (self.published.contains_key(&(object.id, Rc::clone(name)))
                || self
                    .published
                    .contains_key(&(object.id, Str::from(WILL_CHANGE))))
    }

    /// Tells the subscribers of a `@Published` property its new value, before it is stored.
    pub(crate) fn publish(
        &mut self,
        object: &Rc<Object>,
        name: &Str,
        new: &Value,
        span: Span,
        ctx: &Ctx,
    ) -> R<()> {
        let will = self.published.get(&(object.id, Str::from(WILL_CHANGE)));
        let value = self.published.get(&(object.id, Rc::clone(name)));
        let calls = [
            will.cloned().map(|p| (p, Value::Void)),
            value.cloned().map(|p| (p, new.clone())),
        ];
        for (publisher, value) in calls.into_iter().flatten() {
            let args = vec![crate::call::CallArg::value(value, span)];
            self.call_on(None, publisher, "send", args, span, ctx, None)?;
        }
        Ok(())
    }

    /// `true` for `objectWillChange` of an `ObservableObject` that does not declare it.
    pub(crate) fn synthesizes_will_change(&self, v: &Value, name: &str) -> bool {
        name == WILL_CHANGE
            && matches!(v, Value::Object(o)
                if o.ty.conforms_to("ObservableObject")
                    || o.ty.stored.iter().any(|p| p.wrapper == Some(Wrapper::Published)))
    }
}

/// The publisher of `ObservableObject`.
const WILL_CHANGE: &str = "objectWillChange";
