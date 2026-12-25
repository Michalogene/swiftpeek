//! The interpreter services the SwiftUI runtime uses (Stage 4): expanding a user view's
//! `body`, calling closures (button actions, row builders, `GeometryReader` content), reading
//! and writing bindings, re-binding `@State` storage by view identity, enumerating `ForEach`
//! data and describing values. Every entry point is total: faults become placeholders plus
//! diagnostics, like the rest of the interpreter. Call [`Interp::refuel`] once per runtime
//! event so one event cannot starve the next.

use std::cell::RefCell;
use std::rc::Rc;

use swiftpeek_syntax::Span;
use swiftpeek_syntax::ast::{AccessorKind, Block, ElseBranch, ExprKind, Stmt, StmtKind};

use crate::Interp;
use crate::program::{Member, TypeDef};
use crate::value::{BindingValue, Func, NativeValue, PathComp, StructValue, Value};

/// `@State`-like storage of a user view: one shared cell per wrapped property, by name.
/// `@StateObject` properties are kept too: their cell holds the object.
pub type StateCells = Vec<(Rc<str>, Rc<RefCell<Value>>)>;

/// Work deferred to the runtime: the closure of a `Task { }`, `DispatchQueue.main.async`
/// or `asyncAfter`, due at a virtual time (seconds since the session started).
#[derive(Debug, Clone)]
pub struct Job {
    /// Virtual time at which the work runs.
    pub due: f64,
    /// Order of scheduling (ties of `due` run in this order).
    pub seq: u64,
    /// The closure.
    pub work: Value,
}

/// What evaluated code asks of the runtime.
#[derive(Debug, Clone, PartialEq)]
pub enum HostRequest {
    /// `dismiss()` of `@Environment(\.dismiss)`: close the presentation or pop the screen of
    /// the view that registered the running action.
    Dismiss,
    /// `openURL(url)`.
    OpenUrl(String),
    /// `ScrollViewProxy.scrollTo(id, anchor:)`: the [`Interp::identity_key`] of the view and
    /// the unit point put there.
    ScrollTo {
        /// Key of the identity.
        id: String,
        /// `anchor:` (`None`: the smallest move that shows the view).
        anchor: Option<(f64, f64)>,
        /// Path of the `ScrollViewReader` of the proxy: only the scroll views inside move.
        reader: Option<String>,
    },
}

/// Most jobs waiting at once (a runaway loop of `Task { }` stops there).
const MAX_JOBS: usize = 1_000;

/// The environment values the program reads about the session (`dynamicTypeSize`,
/// `sizeCategory`, `locale`, `layoutDirection`), saved and restored by the runtime around a
/// subtree whose environment changes them.
#[derive(Debug, Clone)]
pub struct EnvReads {
    dynamic_type: String,
    size_category: String,
    locale: &'static crate::locale::Locale,
    right_to_left: bool,
}

/// The first character that stands for an image in a string (plane 16, private use).
const INLINE_IMAGES: u32 = 0x10_0000;
/// Most different images in the strings of a session.
const MAX_INLINE_IMAGES: usize = 1000;
/// The first character that stands for a `Text` in a string.
const INLINE_TEXTS: u32 = 0x10_1000;
/// Most different texts in the strings of a session.
const MAX_INLINE_TEXTS: u32 = 0xC000;

/// `Text("a").font(.title)`: modifiers of `View` over a `Text`.
fn is_modified_text(v: &Value) -> bool {
    let mut base = v;
    for _ in 0..64 {
        match base {
            Value::Native(n) => match &n.recv {
                Some(r) => base = r,
                None => return &*n.ty == "Text",
            },
            _ => return false,
        }
    }
    false
}

impl Interp {
    /// Queues `work` at virtual time `due`.
    pub(crate) fn schedule(&mut self, due: f64, work: Value) {
        if self.jobs.len() >= MAX_JOBS {
            return;
        }
        let seq = self.next_object;
        self.next_object += 1;
        self.jobs.push(Job { due, seq, work });
    }

    /// `Task.sleep`: advances the virtual clock inside a task; a sleep past the task's
    /// deadline cancels it (throws `CancellationError`). Outside a task it does nothing.
    pub(crate) fn sleep(&mut self, secs: f64) -> crate::interp::R<Value> {
        let Some(deadline) = self.task_deadline else {
            return Ok(Value::Void);
        };
        if self.cancelled {
            return Err(crate::interp::Flow::Throw(
                crate::foundation::cancellation_error(),
            ));
        }
        let target = self.clock + secs.max(0.0);
        if target > deadline {
            self.cancelled = true;
            self.clock = self.clock.max(deadline);
            return Err(crate::interp::Flow::Throw(
                crate::foundation::cancellation_error(),
            ));
        }
        self.clock = target;
        Ok(Value::Void)
    }

    /// Virtual time elapsed since the session started, in seconds.
    #[must_use]
    pub fn clock(&self) -> f64 {
        self.clock
    }

    /// Moves the virtual clock forward to `t` (never backwards).
    pub fn advance_clock_to(&mut self, t: f64) {
        if t.is_finite() && t > self.clock {
            self.clock = t;
        }
    }

    /// The deferred work due at virtual time `t` (seconds) or earlier, by due time then
    /// scheduling order; later work stays queued.
    pub fn take_due_jobs(&mut self, t: f64) -> Vec<Job> {
        let (mut due, later): (Vec<Job>, Vec<Job>) = std::mem::take(&mut self.jobs)
            .into_iter()
            .partition(|j| j.due <= t);
        self.jobs = later;
        due.sort_by(|a, b| a.due.total_cmp(&b.due).then(a.seq.cmp(&b.seq)));
        due
    }

    /// When the next deferred work is due, if any.
    #[must_use]
    pub fn next_due(&self) -> Option<f64> {
        self.jobs.iter().map(|j| j.due).min_by(f64::total_cmp)
    }

    /// `true` if deferred work is waiting.
    #[must_use]
    pub fn has_jobs(&self) -> bool {
        !self.jobs.is_empty()
    }

    /// The requests (`dismiss()`, `openURL`) made since the last call.
    pub fn take_requests(&mut self) -> Vec<HostRequest> {
        std::mem::take(&mut self.requests)
    }

    /// Runs `work` as a task: `Task.sleep` advances the virtual clock, and a task that would
    /// sleep past `horizon` seconds from now is cancelled. Errors thrown out of the task end
    /// it silently (like an unobserved `Task`); faults become diagnostics.
    pub fn run_task(&mut self, work: &Value, horizon: f64) {
        let file = closure_file(work);
        let ctx = self.file_ctx(file);
        let span = Span::default();
        self.task_deadline = Some(self.clock + horizon.max(0.0));
        self.cancelled = false;
        let r = self.call_func(work, Vec::new(), span, &ctx);
        self.task_deadline = None;
        self.cancelled = false;
        match r {
            Err(crate::interp::Flow::Throw(_)) => {}
            r => {
                let _ = self.settle(r, file, span);
            }
        }
    }

    /// The color scheme `@Environment(\.colorScheme)` reads (`light` or `dark`).
    pub fn set_color_scheme(&mut self, scheme: &str) {
        scheme.clone_into(&mut self.config.color_scheme);
    }

    /// The Dynamic Type size `@Environment(\.dynamicTypeSize)` and `\.sizeCategory` read:
    /// the `DynamicTypeSize` and `ContentSizeCategory` member names.
    pub fn set_dynamic_type(&mut self, size: &str, category: &str) {
        size.clone_into(&mut self.config.dynamic_type);
        category.clone_into(&mut self.config.size_category);
    }

    /// The size classes `@Environment(\.horizontalSizeClass)` / `\.verticalSizeClass` read
    /// (`compact` or `regular`).
    pub fn set_size_classes(&mut self, horizontal: &str, vertical: &str) {
        horizontal.clone_into(&mut self.config.horizontal_size_class);
        vertical.clone_into(&mut self.config.vertical_size_class);
    }

    /// The screen `UIScreen.main` describes: its size in points and its scale.
    pub fn set_screen(&mut self, width: f64, height: f64, scale: f64) {
        self.config.screen = (width, height);
        self.config.screen_scale = scale;
    }

    /// The locale numbers and dates are formatted in, and the layout direction
    /// `@Environment(\.layoutDirection)` reads.
    pub fn set_locale(&mut self, locale: &'static crate::locale::Locale, right_to_left: bool) {
        self.config.locale = locale;
        self.config.right_to_left = right_to_left;
    }

    /// The environment values the program reads (saved around a subtree that changes them).
    #[must_use]
    pub fn env_reads(&self) -> EnvReads {
        EnvReads {
            dynamic_type: self.config.dynamic_type.clone(),
            size_category: self.config.size_category.clone(),
            locale: self.config.locale,
            right_to_left: self.config.right_to_left,
        }
    }

    /// Restores values saved by [`Self::env_reads`].
    pub fn set_env_reads(&mut self, r: EnvReads) {
        self.config.dynamic_type = r.dynamic_type;
        self.config.size_category = r.size_category;
        self.config.locale = r.locale;
        self.config.right_to_left = r.right_to_left;
    }

    /// The locale numbers and dates are formatted in.
    #[must_use]
    pub fn locale(&self) -> &'static crate::locale::Locale {
        self.config.locale
    }

    /// Properties of user view `v` waiting for an object from the environment
    /// (`@EnvironmentObject var session: SessionStore`, `@Environment(Model.self) var model`):
    /// `(field index, type name)`.
    #[must_use]
    pub fn pending_injections(&self, v: &Value) -> Vec<(usize, Rc<str>)> {
        let Value::Struct(s) = v else {
            return Vec::new();
        };
        s.fields
            .iter()
            .enumerate()
            .filter_map(|(i, f)| match f {
                Value::Opaque(o) => o
                    .reason
                    .strip_suffix(ENV_OBJECT_SUFFIX)
                    .and_then(|r| r.strip_prefix('`'))
                    .and_then(|r| r.strip_suffix('`'))
                    .map(|t| (i, Rc::from(t))),
                _ => None,
            })
            .collect()
    }

    /// `true` if stored property `i` of `v` is optional: it may have no object to receive.
    #[must_use]
    pub fn takes_no_object(&self, v: &Value, i: usize) -> bool {
        matches!(v, Value::Struct(s)
            if s.ty.stored.get(i).is_some_and(|p| matches!(p.ty, Some(swiftpeek_api::Ty::Optional(_)))))
    }

    /// A copy of user view `v` with the given stored fields replaced.
    #[must_use]
    pub fn with_fields(&self, v: &Value, values: Vec<(usize, Value)>) -> Value {
        let Value::Struct(s) = v else {
            return v.clone();
        };
        let mut fields = s.fields.clone();
        for (i, value) in values {
            if let Some(f) = fields.get_mut(i) {
                *f = value;
            }
        }
        Value::Struct(Rc::new(StructValue {
            ty: Rc::clone(&s.ty),
            fields,
        }))
    }

    /// The type name of a user value (`Model` for an instance of `class Model`).
    #[must_use]
    pub fn type_name_of(&self, v: &Value) -> Option<Rc<str>> {
        match v {
            Value::Struct(s) => Some(Rc::clone(&s.ty.name)),
            Value::Object(o) => Some(Rc::clone(&o.ty.name)),
            Value::Enum(e) => Some(Rc::clone(&e.ty.name)),
            Value::Type(t) => match t.base() {
                crate::value::TypeRef::User(t) => Some(Rc::clone(&t.name)),
                _ => None,
            },
            _ => None,
        }
    }

    /// The keys of the `@AppStorage("key")` properties of user view `v`: `(name, key)`.
    pub fn app_storage_keys(&mut self, v: &Value) -> Vec<(Rc<str>, String)> {
        let Value::Struct(s) = v else {
            return Vec::new();
        };
        let ty = Rc::clone(&s.ty);
        let mut out = Vec::new();
        for p in &ty.stored {
            if p.wrapper != Some(crate::program::Wrapper::AppStorage) {
                continue;
            }
            let Some(expr) = p
                .wrapper_attr
                .as_ref()
                .and_then(|a| a.args.as_ref())
                .and_then(|args| args.first())
                .map(|a| a.value.clone())
            else {
                continue;
            };
            let ctx = self.file_ctx(p.file);
            if let Ok(Value::Str(key)) = self.eval(&expr, &ctx, None) {
                out.push((Rc::clone(&p.name), key.to_string()));
            }
        }
        out
    }

    /// An opaque value (a placeholder) without a diagnostic: the runtime reports the cause.
    #[must_use]
    pub fn opaque_value(&self, reason: String) -> Value {
        Value::Opaque(Rc::new(crate::value::OpaqueValue {
            reason,
            file: 0,
            span: Span::default(),
        }))
    }

    /// `true` if `v` is a value of a user class (an observable object).
    #[must_use]
    pub fn is_object(&self, v: &Value) -> bool {
        matches!(v, Value::Object(_))
    }

    /// `true` if `v` is a view (registry view, or a user type conforming to `View`).
    #[must_use]
    pub fn is_view_value(&self, v: &Value) -> bool {
        crate::native::is_view(self, v)
    }

    /// The type name of a user view (`None` for registry values).
    #[must_use]
    pub fn user_view_name(&self, v: &Value) -> Option<Rc<str>> {
        match v {
            Value::Struct(s) if s.ty.is_view => Some(shown(&s.ty.name)),
            Value::Object(o) if o.ty.is_view => Some(shown(&o.ty.name)),
            Value::Enum(e) if e.ty.is_view => Some(shown(&e.ty.name)),
            _ => None,
        }
    }

    /// The `body` of a user view (a placeholder when it faults).
    pub fn view_body(&mut self, v: &Value) -> Value {
        let (file, span) = match v {
            Value::Struct(s) => (s.ty.file, s.ty.span),
            Value::Object(o) => (o.ty.file, o.ty.span),
            Value::Enum(e) => (e.ty.file, e.ty.span),
            _ => return Value::Void,
        };
        let ctx = self.file_ctx(file);
        let r = self.get_member(v, "body", span, &ctx, None);
        self.settle(r, file, span)
    }

    /// `true` if `v` is a view `ty`, under modifiers or as the body of a view of the project
    /// (read from its source: nothing is evaluated).
    #[must_use]
    pub fn leads_to(&self, v: &Value, ty: &str) -> bool {
        let mut cur = v;
        for _ in 0..64 {
            match cur {
                Value::Native(n) if &*n.member != "init" => match &n.recv {
                    Some(r) => cur = r,
                    None => return false,
                },
                Value::Native(n) => return &*n.ty == ty,
                Value::Struct(s) => return self.body_leads_to(&s.ty, ty, 0),
                _ => return false,
            }
        }
        false
    }

    fn body_leads_to(&self, def: &TypeDef, ty: &str, depth: usize) -> bool {
        let Some(Member::Computed(body)) = def.members.get("body").and_then(|m| m.first()) else {
            return false;
        };
        let accessors = &body.binding.accessors;
        let Some(get) =
            (accessors.iter().find(|a| a.kind == AccessorKind::Get)).and_then(|a| a.body.as_ref())
        else {
            return false;
        };
        depth < 8 && get.stmts.iter().any(|s| self.stmt_leads_to(s, ty, depth))
    }

    fn stmt_leads_to(&self, s: &Stmt, ty: &str, depth: usize) -> bool {
        let block = |b: &Block| (b.stmts.iter()).any(|s| self.stmt_leads_to(s, ty, depth));
        match &s.kind {
            StmtKind::Expr(e) | StmtKind::Return(Some(e)) => {
                let mut cur = e;
                loop {
                    cur = match &cur.kind {
                        ExprKind::Member { base, .. } => base,
                        ExprKind::Call(call) => &call.callee,
                        _ => break,
                    };
                }
                match cur.as_ident() {
                    Some(name) if name == ty => true,
                    Some("Group") => false,
                    Some(name) => (self.prog.types.get(name))
                        .is_some_and(|d| d.is_view && self.body_leads_to(d, ty, depth + 1)),
                    None => false,
                }
            }
            StmtKind::If(i) => {
                let mut i = i;
                loop {
                    if block(&i.then) {
                        return true;
                    }
                    match &i.else_branch {
                        Some(ElseBranch::If(next)) => i = next,
                        Some(ElseBranch::Block(b)) => return block(b),
                        None => return false,
                    }
                }
            }
            _ => false,
        }
    }

    /// Calls a function value with positional arguments (a placeholder when it faults).
    pub fn call_closure(&mut self, f: &Value, args: Vec<Value>) -> Value {
        let file = closure_file(f);
        let ctx = self.file_ctx(file);
        let span = Span::default();
        let r = if matches!(f, Value::Type(_)) {
            // `ForEach(names, id: \.self, content: Text.init)`.
            let args = args.into_iter();
            let args = args.map(|v| crate::call::CallArg::value(v, span)).collect();
            self.call_value(f, args, span, &ctx, None)
        } else {
            self.call_func(f, args, span, &ctx)
        };
        self.settle(r, file, span)
    }

    /// Calls closure `f` with `args` where parameter `inout` is `inout` (SwiftUI's
    /// `updating($state) { value, state, transaction in … }`): returns the parameter's final
    /// value, or `None` when `f` is not a closure literal or it faulted (a placeholder
    /// diagnostic is recorded).
    pub fn call_closure_inout(
        &mut self,
        f: &Value,
        mut args: Vec<Value>,
        inout: usize,
    ) -> Option<Value> {
        let Value::Func(func) = f else {
            return None;
        };
        let Func::Closure(c) = &**func else {
            return None;
        };
        let cell = Rc::new(RefCell::new(
            args.get(inout).cloned().unwrap_or(Value::Void),
        ));
        if let Some(slot) = args.get_mut(inout) {
            *slot = Value::Binding(Rc::new(BindingValue::Cell(Rc::clone(&cell))));
        }
        let span = Span::default();
        let r = self.invoke_closure_with(c, args, &[inout], span, None);
        let ok = r.is_ok();
        let _ = self.settle(r, c.file, span);
        let out = cell.borrow().clone();
        ok.then_some(out)
    }

    /// `true` if `f` is a closure or function taking no parameter (a lazily evaluated
    /// builder: modifier content, `label:`).
    #[must_use]
    pub fn is_lazy_builder(&self, f: &Value) -> bool {
        match f {
            Value::Func(func) => match &**func {
                Func::Closure(_) => self.closure_arity(f) == Some(0),
                _ => false,
            },
            _ => false,
        }
    }

    /// The number of parameters of a closure, declared or named `$0`… (`None` for other
    /// values).
    #[must_use]
    pub fn closure_arity(&self, f: &Value) -> Option<usize> {
        match f {
            Value::Func(func) => match &**func {
                Func::Closure(c) => Some(match &c.code.params {
                    Some(p) => p.len(),
                    None => usize::from(c.code.shorthand),
                }),
                _ => None,
            },
            _ => None,
        }
    }

    /// The value behind a binding (`$x.wrappedValue`); other values are returned as is.
    pub fn read_binding(&mut self, b: &Value) -> Value {
        let r = self.binding_get(b, 0, Span::default());
        self.settle(r, 0, Span::default())
    }

    /// The value `text` stands for in a field that edits a value like `old`
    /// (`TextField("Rate", value: $rate, format: .currency(code: "USD"))`): `nil` for an empty
    /// optional, `None` when the text does not say one.
    #[must_use]
    pub fn parse_field(&self, text: &str, old: &Value, style: Option<&Value>) -> Option<Value> {
        let text = text.trim();
        if matches!(old, Value::Str(_)) {
            return Some(Value::str(text));
        }
        if text.is_empty() {
            return matches!(old, Value::Nil).then_some(Value::Nil);
        }
        let digits: String = (text.chars())
            .filter(|c| c.is_ascii_digit() || matches!(c, '.' | '-'))
            .collect();
        let n: f64 = digits.parse().ok().filter(|n: &f64| n.is_finite())?;
        let percent = matches!(style, Some(Value::Native(s)) if &*s.member == "percent");
        let whole = n.fract() == 0.0 && n.abs() < 9e15;
        #[allow(clippy::cast_possible_truncation)]
        Some(match old {
            Value::Int(_) => Value::Int(n as i64),
            Value::Nil if whole && !text.contains('.') => Value::Int(n as i64),
            Value::Double(_) if percent => Value::Double(n / 100.0),
            Value::Double(_) | Value::Nil => Value::Double(n),
            Value::Decimal(_) => Value::decimal(digits.parse().ok()?),
            _ => return None,
        })
    }

    /// Writes through a binding; `false` if `b` is not a binding or the write faulted.
    pub fn write_binding(&mut self, b: &Value, value: Value) -> bool {
        let Value::Binding(binding) = b else {
            return false;
        };
        let ctx = self.file_ctx(0);
        let mut value = Some(value);
        let r = self.binding_modify(binding, &[], Span::default(), &ctx, &mut |_, slot| {
            if let Some(v) = value.take() {
                *slot = v;
            }
            Ok(Value::Void)
        });
        match r {
            Ok(_) => true,
            Err(e) => {
                let _ = self.settle(Err(e), 0, Span::default());
                false
            }
        }
    }

    /// The `@State`-like storage cells of a user view struct, by property name.
    #[must_use]
    pub fn state_cells(&self, v: &Value) -> StateCells {
        let Value::Struct(s) = v else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (p, f) in s.ty.stored.iter().zip(&s.fields) {
            if matches!(p.wrapper, Some(w) if w.is_cell() && !matches!(w, crate::program::Wrapper::Binding))
                && let Value::Binding(b) = f
                && let BindingValue::Cell(cell) = &**b
            {
                out.push((Rc::clone(&p.name), Rc::clone(cell)));
            } else if p.wrapper == Some(crate::program::Wrapper::StateObject)
                && matches!(f, Value::Object(_))
            {
                out.push((Rc::clone(&p.name), Rc::new(RefCell::new(f.clone()))));
            } else if p.wrapper == Some(crate::program::Wrapper::Custom) {
                // `@State` inside a project property wrapper (`DynamicProperty`).
                for (inner, cell) in self.state_cells(f) {
                    out.push((Rc::from(format!("{}.{inner}", p.name)), cell));
                }
            }
        }
        out
    }

    /// A copy of user view `v` whose `@State`-like properties use the given cells (state kept
    /// by the runtime across re-evaluations of the parent's `body`).
    #[must_use]
    pub fn with_state_cells(&self, v: &Value, cells: &StateCells) -> Value {
        let Value::Struct(s) = v else {
            return v.clone();
        };
        let mut fields = s.fields.clone();
        for (p, f) in s.ty.stored.iter().zip(fields.iter_mut()) {
            if p.wrapper == Some(crate::program::Wrapper::Custom) {
                let prefix = format!("{}.", p.name);
                let inner: StateCells = cells
                    .iter()
                    .filter_map(|(n, c)| Some((Rc::from(n.strip_prefix(&prefix)?), Rc::clone(c))))
                    .collect();
                if !inner.is_empty() {
                    *f = self.with_state_cells(f, &inner);
                }
                continue;
            }
            let Some((_, cell)) = cells.iter().find(|(n, _)| *n == p.name) else {
                continue;
            };
            if p.wrapper == Some(crate::program::Wrapper::StateObject) {
                if matches!(&*cell.borrow(), Value::Object(_)) {
                    *f = cell.borrow().clone();
                }
            } else if matches!(f, Value::Binding(b) if matches!(**b, BindingValue::Cell(_))) {
                *f = Value::Binding(Rc::new(BindingValue::Cell(Rc::clone(cell))));
            }
        }
        Value::Struct(Rc::new(StructValue {
            ty: Rc::clone(&s.ty),
            fields,
        }))
    }

    /// The elements of a collection, range or sequence; for a binding to an array, bindings
    /// to each element (`ForEach($items) { $item in … }`).
    pub fn for_each_items(&mut self, data: &Value) -> Vec<Value> {
        let span = Span::default();
        if let Value::Binding(b) = data {
            let current = self.read_binding(data);
            let count = match &current {
                Value::Array(l) => l.len(),
                _ => 0,
            };
            return (0..count)
                .map(|i| {
                    Value::Binding(Rc::new(BindingValue::Project {
                        base: Rc::clone(b),
                        path: vec![PathComp::Index(Value::Int(
                            i64::try_from(i).unwrap_or(i64::MAX),
                        ))],
                    }))
                })
                .collect();
        }
        let ctx = self.file_ctx(0);
        match crate::stdlib::elements(self, data, span, &ctx) {
            Ok(v) => v,
            Err(e) => {
                let _ = self.settle(Err(e), 0, span);
                Vec::new()
            }
        }
    }

    /// A stable identity for a `ForEach` row: the `id:` key path applied to the item, its
    /// `id` property when it has one, else `None` (the caller uses the offset).
    pub fn row_identity(&mut self, item: &Value, id: Option<&Value>) -> Option<Value> {
        let item = self.read_binding(item);
        let key = match id {
            Some(Value::KeyPath(kp)) => {
                let f = Value::Func(Rc::new(Func::KeyPath(Rc::clone(kp))));
                self.call_closure(&f, vec![item])
            }
            Some(_) => return None,
            None => match &item {
                Value::Struct(_) | Value::Object(_) | Value::Enum(_) => {
                    let ctx = self.file_ctx(0);
                    let r = self.get_member(&item, "id", Span::default(), &ctx, None);
                    match r {
                        Ok(v) if !matches!(v, Value::Opaque(_)) => v,
                        _ => return None,
                    }
                }
                Value::Str(_)
                | Value::Int(_)
                | Value::Uuid(_)
                | Value::Decimal(_)
                | Value::Data(_) => item,
                _ => return None,
            },
        };
        match key {
            Value::Opaque(_) | Value::Void => None,
            k => Some(k),
        }
    }

    /// What tells the identities of views apart (`.id(_:)`, the rows of a `ForEach`,
    /// `scrollTo(_:)`): the type and the description of `v`, seen through optionals.
    pub fn identity_key(&mut self, v: &Value) -> String {
        let ty = self
            .type_name_of(v)
            .map_or_else(|| v.type_name(), |n| n.to_string());
        format!("{ty}:{}", self.value_text(v, 0))
    }

    /// A one-line description of a value (arguments in trees and diagnostics).
    pub fn describe_value(&mut self, v: &Value) -> String {
        self.value_text(v, 0)
    }

    /// The character that stands for an `Image` inside a string (`Text("\(Image(…)) 4.8")`):
    /// one of a private-use plane, that [`Self::image_in_text`] gives back. `None` for other
    /// values.
    pub fn inline_image(&mut self, v: &Value) -> Option<char> {
        let mut base = v;
        for _ in 0..64 {
            match base {
                Value::Native(n) if &*n.ty == "Image" && n.recv.is_none() => {
                    let text = self.value_text(v, 0);
                    let known = self.inline_images.iter().position(|(t, _)| *t == text);
                    let i = known.unwrap_or_else(|| {
                        if self.inline_images.len() < MAX_INLINE_IMAGES {
                            self.inline_images.push((text, v.clone()));
                        }
                        self.inline_images.len() - 1
                    });
                    return char::from_u32(INLINE_IMAGES + u32::try_from(i).ok()?);
                }
                Value::Native(n) => base = n.recv.as_ref()?,
                _ => return None,
            }
        }
        None
    }

    /// The character that stands for a `Text` or an `AttributedString` inside a localized text
    /// (`Text("\(Text("4").bold()) km")`), that [`Self::text_in_text`] gives back.
    pub(crate) fn inline_text(&mut self, v: &Value) -> Option<char> {
        let v = match v {
            Value::Native(n) if &*n.ty == "Text" || is_modified_text(v) => v.clone(),
            Value::Struct(s) if &*s.ty.name == "AttributedString" => {
                let args = vec![(Rc::from("attributed"), v.clone())];
                Value::native("Text", "init", None, args)
            }
            _ => return None,
        };
        let text = self.value_text(&v, 0);
        // A shortened description may be the one of another text.
        let whole = !text.contains('…');
        let i = match self.inline_text_index.get(&text) {
            Some(i) if whole => *i,
            _ => {
                let i = u32::try_from(self.inline_texts.len()).ok()?;
                if i >= MAX_INLINE_TEXTS {
                    return None;
                }
                self.inline_texts.push(v);
                if whole {
                    self.inline_text_index.insert(text, i);
                }
                i
            }
        };
        char::from_u32(INLINE_TEXTS + i)
    }

    /// The `Text` `c` stands for in a string.
    #[must_use]
    pub fn text_in_text(&self, c: char) -> Option<&Value> {
        let i = u32::from(c).checked_sub(INLINE_TEXTS)?;
        self.inline_texts.get(usize::try_from(i).ok()?)
    }

    /// The image `c` stands for in a string.
    #[must_use]
    pub fn image_in_text(&self, c: char) -> Option<&Value> {
        let i = u32::from(c).checked_sub(INLINE_IMAGES)?;
        let i = usize::try_from(i).ok()?;
        self.inline_images.get(i).map(|(_, v)| v)
    }

    /// `String(describing:)` of a value (the text a `Text` shows for it).
    #[must_use]
    pub fn display_string(&self, v: &Value) -> String {
        crate::describe::description(v)
    }

    /// Formats `v` with a `FormatStyle` value (`Text(price, format: .currency(code: "EUR"))`).
    #[must_use]
    pub fn format_value(&self, v: &Value, style: &Value) -> String {
        self.format_with_style(v, style)
    }

    /// Calls method `name` of a user value with labelled arguments (a placeholder when it
    /// faults): `style.makeBody(configuration:)` of a custom `ButtonStyle`.
    pub fn call_method(&mut self, recv: &Value, name: &str, args: Vec<(&str, Value)>) -> Value {
        let file = match recv {
            Value::Struct(s) => s.ty.file,
            Value::Object(o) => o.ty.file,
            Value::Enum(e) => e.ty.file,
            _ => 0,
        };
        let ctx = self.file_ctx(file);
        let span = Span::default();
        let args = args
            .into_iter()
            .map(|(label, v)| match label {
                "" => crate::call::CallArg::value(v, span),
                label => crate::call::CallArg::labeled(label, v, span),
            })
            .collect();
        let r = self.call_on(None, recv.clone(), name, args, span, &ctx, None);
        self.settle(r, file, span)
    }

    /// A value of the prelude type `ty` with these properties.
    pub fn construct_named(&mut self, ty: &str, fields: Vec<(&str, Value)>) -> Option<Value> {
        let def = Rc::clone(self.prog.type_named(ty)?);
        let span = Span::default();
        let args = fields
            .into_iter()
            .map(|(label, v)| crate::call::CallArg::labeled(label, v, span))
            .collect();
        let ctx = self.file_ctx(def.file);
        let r = self.construct_user(&def, args, span, &ctx);
        Some(self.settle(r, def.file, span))
    }

    /// `true` if user value `v` has a method or property `name` (`makeBody` of a custom
    /// style).
    #[must_use]
    pub fn has_member(&self, v: &Value, name: &str) -> bool {
        let ty = match v {
            Value::Struct(s) => &s.ty,
            Value::Object(o) => &o.ty,
            Value::Enum(e) => &e.ty,
            _ => return false,
        };
        ty.members.contains_key(name)
    }

    /// `true` if user value `v` conforms to protocol `proto` (`ButtonStyle`, `LabelStyle`).
    #[must_use]
    pub fn conforms_to(&self, v: &Value, proto: &str) -> bool {
        let ty = match v {
            Value::Struct(s) => &s.ty,
            Value::Object(o) => &o.ty,
            Value::Enum(e) => &e.ty,
            _ => return false,
        };
        ty.conformances.iter().any(|c| &**c == proto)
    }

    /// A `Date` formatted with date and time styles (`"abbreviated"`, `"numeric"`,
    /// `"shortened"`…); `None` for other values.
    #[must_use]
    pub fn format_date(&self, v: &Value, date: Option<&str>, time: Option<&str>) -> Option<String> {
        match v {
            Value::Date(t) => Some(crate::foundation::format_date_in(
                self.config.locale,
                *t,
                date,
                time,
            )),
            _ => None,
        }
    }

    /// `Text(timerInterval:countsDown:)`: the time left in the interval, or gone since its
    /// start; `None` when `interval` is not a range of dates.
    #[must_use]
    pub fn timer_text(&self, interval: &Value, down: bool) -> Option<String> {
        let Value::Range(r) = interval else {
            return None;
        };
        let (Some(Value::Date(from)), Some(Value::Date(to))) = (&r.lower, &r.upper) else {
            return None;
        };
        let now = self.now().min(*to).max(*from);
        Some(crate::formatters::clock(if down {
            to - now
        } else {
            now - from
        }))
    }

    /// Reads property `name` of a value (a placeholder when it has none).
    pub fn read_member(&mut self, v: &Value, name: &str) -> Value {
        let ctx = self.file_ctx(0);
        let r = self.get_member(v, name, Span::default(), &ctx, None);
        self.settle(r, 0, Span::default())
    }
}

/// End of the reason of the placeholder an environment-injected property holds until the
/// runtime injects the object (`` `SessionStore` `` + this).
const ENV_OBJECT_SUFFIX: &str = " is injected from the environment by the runtime.";

/// The placeholder of a property waiting for an environment object of type `ty`
/// (`@EnvironmentObject`, `@Environment(Model.self)`): it absorbs member accesses silently
/// when the interpreter evaluates a body on its own; the runtime replaces it.
pub(crate) fn env_object_marker(ty: &str) -> Value {
    Value::Opaque(Rc::new(crate::value::OpaqueValue {
        reason: format!("`{ty}`{ENV_OBJECT_SUFFIX}"),
        file: 0,
        span: Span::default(),
    }))
}

/// A type name as the user wrote it.
fn shown(name: &Rc<str>) -> Rc<str> {
    match crate::program::display_name(name) {
        std::borrow::Cow::Borrowed(_) => Rc::clone(name),
        std::borrow::Cow::Owned(s) => Rc::from(s),
    }
}

/// The file a closure was written in (0 for other values).
fn closure_file(f: &Value) -> crate::program::FileId {
    match f {
        Value::Func(func) => match &**func {
            Func::Closure(c) => c.file,
            _ => 0,
        },
        _ => 0,
    }
}

impl NativeValue {
    /// `true` if this native is a modifier applied to a view (`recv` is the modified view).
    #[must_use]
    pub fn is_modifier_of(&self, interp: &Interp) -> bool {
        self.recv.as_ref().is_some_and(|r| interp.is_view_value(r))
    }
}
