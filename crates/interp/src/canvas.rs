//! Runs the renderer of a `Canvas` and the closures of `TimelineView` (ADR-0032).
//!
//! The renderer fills the log of a prelude `GraphicsContext`. Like a custom layout
//! ([`crate::geometry`]), a question about sizes it cannot answer yet (`resolved.measure(in:)`)
//! is recorded and answered with a zero size; the host measures and runs the renderer again.

use std::collections::BTreeMap;

use crate::geometry::{point_value, size_of, size_value};
use crate::interp::Interp;
use crate::stdlib::Args;
use crate::value::{Func, Value};
use swiftpeek_syntax::Span;

/// Width and height.
pub type ViewSize = (f64, f64);

/// Most unknown sizes one run records.
const MAX_NEEDS: usize = 2000;

/// The internal functions of this module the prelude calls.
pub(crate) const BUILTINS: &[&str] = &["_canvasMeasure"];

/// A size the renderer asked for.
#[derive(Debug, Clone)]
pub struct Need {
    /// Rank of the question in the run.
    pub index: usize,
    /// The view to measure.
    pub view: Value,
    /// The size proposed (`None`: its ideal size).
    pub proposal: Option<ViewSize>,
}

/// Sizes known before a run, by rank of the question, with the proposal each was for.
pub type Known = BTreeMap<usize, (Option<ViewSize>, ViewSize)>;

/// The state of a run.
#[derive(Debug, Default)]
pub(crate) struct CanvasRun {
    known: Known,
    asked: usize,
    needs: Vec<Need>,
}

/// What a renderer drew.
#[derive(Debug)]
pub struct Drawing {
    /// The log of operations (see `prelude/graphics.swift`).
    pub ops: Value,
    /// Sizes asked for that were not known.
    pub needs: Vec<Need>,
}

impl Interp {
    /// Runs `renderer(&context, size)` with the symbols of the canvas (pairs of a tag and a
    /// view).
    pub fn run_canvas(
        &mut self,
        renderer: &Value,
        size: ViewSize,
        symbols: Vec<(Value, Value)>,
        known: Known,
    ) -> Drawing {
        let symbols = symbols
            .into_iter()
            .map(|(tag, view)| Value::array(vec![tag, view]))
            .collect();
        let env = self.environment_values();
        let bounds = Value::native(
            "CGRect",
            "init",
            None,
            vec![
                ("origin".into(), point_value(0.0, 0.0)),
                ("size".into(), size_value(size.0, size.1)),
            ],
        );
        let context = self.prelude_struct(
            "GraphicsContext",
            vec![
                ("environment", env),
                ("clipBoundingRect", bounds),
                ("_symbols", Value::array(symbols)),
            ],
        );
        let saved = self.canvas_run.replace(CanvasRun {
            known,
            ..CanvasRun::default()
        });
        let args = vec![context.clone(), size_value(size.0, size.1)];
        if self.call_closure_inout(renderer, args.clone(), 0).is_none()
            && matches!(renderer, Value::Func(f) if !matches!(**f, Func::Closure(_)))
        {
            // A function (`Canvas(renderer: draw)`): the log is shared, so the copy it gets
            // draws to the same place.
            self.call_closure(renderer, args);
        }
        let run = std::mem::replace(&mut self.canvas_run, saved).unwrap_or_default();
        let log = self.read_member(&context, "_log");
        Drawing {
            ops: self.read_member(&log, "ops"),
            needs: run.needs,
        }
    }

    /// A value of the prelude's struct `name`.
    pub fn prelude_struct(&mut self, name: &str, args: Vec<(&str, Value)>) -> Value {
        let ctx = self.file_ctx(0);
        let r = self.prelude_value(name, args, Span::default(), &ctx);
        self.settle(r, 0, Span::default())
    }

    /// Calls one of [`BUILTINS`].
    pub(crate) fn canvas_builtin(&mut self, args: &Args) -> Value {
        let view = args.first().map_or(Value::Nil, |(_, v)| v.clone());
        let proposal = args.get(1).and_then(|(_, v)| size_of(v));
        let Some(run) = &mut self.canvas_run else {
            return size_value(0.0, 0.0);
        };
        let index = run.asked;
        run.asked += 1;
        if let Some((p, (w, h))) = run.known.get(&index)
            && *p == proposal
        {
            return size_value(*w, *h);
        }
        if run.needs.len() < MAX_NEEDS {
            run.needs.push(Need {
                index,
                view,
                proposal,
            });
        }
        size_value(0.0, 0.0)
    }

    /// The date of a `TimelineView` context, from its schedule and the virtual clock: the
    /// last date of the schedule that is not in the future.
    pub fn timeline_date(&mut self, schedule: &Value) -> Value {
        let now = self.now();
        let last = |dates: &[Value]| {
            let dates = dates.iter().filter_map(|d| match d {
                Value::Date(d) => Some(*d),
                _ => None,
            });
            let mut first = None;
            let mut last = None;
            for d in dates {
                first = first.or(Some(d));
                if d <= now {
                    last = Some(d);
                }
            }
            last.or(first)
        };
        let date = match schedule {
            Value::Native(n) => match &*n.ty {
                "EveryMinuteTimelineSchedule" => Some((now / 60.0).floor() * 60.0),
                _ => match (n.arg("from"), n.arg("by"), n.arg("dates")) {
                    (Some(Value::Date(from)), by, _) => {
                        let by = by.and_then(crate::geometry::num).unwrap_or(0.0);
                        let since = now - from;
                        Some(if by > 0.0 && since > 0.0 && by.is_finite() {
                            from + (since / by).floor() * by
                        } else {
                            *from
                        })
                    }
                    (_, _, Some(Value::Array(dates))) => last(&dates.0),
                    _ => None,
                },
            },
            Value::Struct(_) | Value::Object(_) | Value::Enum(_)
                if self.has_member(schedule, "entries") =>
            {
                let mode = Value::native("TimelineScheduleMode", "normal", None, Vec::new());
                let entries = self.call_method(
                    schedule,
                    "entries",
                    vec![("from", Value::Date(now)), ("mode", mode)],
                );
                match &entries {
                    Value::Array(dates) => last(&dates.0),
                    _ => None,
                }
            }
            _ => None,
        };
        Value::Date(date.filter(|d| d.is_finite()).unwrap_or(now))
    }

    /// The value of the preference `key` for what the views of a subtree set, in order
    /// (`K.reduce(value:nextValue:)`, `K.defaultValue` when nothing is set).
    pub fn reduce_preference(&mut self, key: &Value, mut values: Vec<Value>) -> Value {
        if values.len() == 1 {
            return values.pop().unwrap_or(Value::Nil);
        }
        let ctx = self.file_ctx(0);
        let args = vec![key.clone(), Value::array(values)];
        let r = self.prelude_call("_reducePreference", args, Span::default(), &ctx);
        self.settle(r, 0, Span::default())
    }
}
