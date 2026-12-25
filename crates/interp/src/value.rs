//! Runtime values (ARCHITECTURE §4.3): dynamic, reference-counted, copy-on-write.
//!
//! Optionals are flattened: `nil` is [`Value::Nil`] and a present value is the value itself.
//! Value types (`Array`, `Dictionary`, structs, enums, tuples) are shared `Rc`s mutated through
//! `Rc::make_mut` (copy-on-write); classes are [`Object`]s with interior mutability. Containers
//! release their elements through [`crate::gc`] so that dropping a deeply nested value never
//! recurses on the stack.

use std::cell::RefCell;
use std::fmt;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use swiftpeek_syntax::{Span, ast};

use crate::decimal::Dec;
use crate::gc;
use crate::program::{FileId, FuncDef, TypeDef};

/// A shared immutable string.
pub type Str = Rc<str>;

/// A runtime value.
#[derive(Clone)]
pub enum Value {
    /// `()`, the result of statements and `Void` functions.
    Void,
    /// `nil`.
    Nil,
    /// `Bool`.
    Bool(bool),
    /// `Int` (and the other integer types).
    Int(i64),
    /// A `UInt` / `UInt64` above `Int64.max` (smaller ones are [`Value::Int`]): hashes and
    /// random number generators use all 64 bits.
    UInt(u64),
    /// `Double` (also `CGFloat`, `Float`, `TimeInterval`).
    Double(f64),
    /// `String`, `Substring` and `Character`.
    Str(Str),
    /// `Array`.
    Array(Rc<List>),
    /// `Set` (insertion order, unique elements).
    Set(Rc<List>),
    /// `Dictionary` (insertion order).
    Dict(Rc<Dict>),
    /// A tuple with optional labels.
    Tuple(Rc<Tuple>),
    /// `a..<b`, `a...b`, one-sided ranges.
    Range(Rc<RangeValue>),
    /// A user struct.
    Struct(Rc<StructValue>),
    /// A user class instance (reference semantics).
    Object(Rc<Object>),
    /// A user enum value.
    Enum(Rc<EnumValue>),
    /// A function, closure, bound method, enum case constructor or operator.
    Func(Rc<Func>),
    /// A type used as a value (`Order`, `Color`, `Int.self`).
    Type(TypeRef),
    /// `\Root.path`.
    KeyPath(Rc<KeyPathValue>),
    /// A SwiftUI `Binding` (also the storage of `@State` and other property wrappers).
    Binding(Rc<BindingValue>),
    /// A value of the API registry (views, modifiers, colors, fonts, styles…), described
    /// symbolically for the runtime.
    Native(Rc<NativeValue>),
    /// `Date` (seconds since 1970-01-01 UTC).
    Date(f64),
    /// `UUID` (deterministic sequence number).
    Uuid(Rc<u128>),
    /// `Decimal`.
    Decimal(Rc<Dec>),
    /// `Data`.
    Data(Rc<[u8]>),
    /// Something SwiftPeek cannot evaluate; renders as a placeholder.
    Opaque(Rc<OpaqueValue>),
}

/// Array / set storage.
#[derive(Clone, Default)]
pub struct List(pub Vec<Value>);

impl Deref for List {
    type Target = Vec<Value>;
    fn deref(&self) -> &Vec<Value> {
        &self.0
    }
}

impl DerefMut for List {
    fn deref_mut(&mut self) -> &mut Vec<Value> {
        &mut self.0
    }
}

impl Drop for List {
    fn drop(&mut self) {
        gc::release(std::mem::take(&mut self.0));
    }
}

/// Dictionary storage: entries in insertion order (deterministic iteration).
#[derive(Clone, Default)]
pub struct Dict {
    /// Key / value pairs.
    pub entries: Vec<(Value, Value)>,
}

impl Dict {
    /// Index of `key`.
    #[must_use]
    pub fn find(&self, key: &Value) -> Option<usize> {
        self.entries.iter().position(|(k, _)| values_equal(k, key))
    }

    /// The value for `key`.
    #[must_use]
    pub fn get(&self, key: &Value) -> Option<&Value> {
        self.find(key)
            .and_then(|i| self.entries.get(i))
            .map(|(_, v)| v)
    }

    /// Inserts or replaces.
    pub fn insert(&mut self, key: Value, value: Value) {
        match self.find(&key).and_then(|i| self.entries.get_mut(i)) {
            Some(slot) => slot.1 = value,
            None => self.entries.push((key, value)),
        }
    }

    /// Removes `key`, returning its value.
    pub fn remove(&mut self, key: &Value) -> Option<Value> {
        let i = self.find(key)?;
        (i < self.entries.len()).then(|| self.entries.remove(i).1)
    }
}

impl Drop for Dict {
    fn drop(&mut self) {
        let entries = std::mem::take(&mut self.entries);
        let mut values = Vec::with_capacity(entries.len() * 2);
        for (k, v) in entries {
            values.push(k);
            values.push(v);
        }
        gc::release(values);
    }
}

/// A tuple: labels and values.
#[derive(Clone, Default)]
pub struct Tuple(pub Vec<(Option<Str>, Value)>);

impl Tuple {
    /// The element labelled `name`, or at position `name` (`t.0`).
    #[must_use]
    pub fn element(&self, name: &str) -> Option<&Value> {
        if let Ok(i) = name.parse::<usize>() {
            return self.0.get(i).map(|(_, v)| v);
        }
        self.0
            .iter()
            .find(|(l, _)| l.as_deref() == Some(name))
            .map(|(_, v)| v)
    }

    /// `true` when this is a `DateComponents` (labelled fields, or none yet) without the field
    /// `name`, which then reads as `nil` and can be set.
    #[must_use]
    pub fn lacks_date_field(&self, name: &str) -> bool {
        let field = |n: &str| {
            matches!(
                n,
                "calendar"
                    | "timeZone"
                    | "era"
                    | "year"
                    | "quarter"
                    | "month"
                    | "day"
                    | "hour"
                    | "minute"
                    | "second"
                    | "nanosecond"
                    | "weekday"
                    | "weekdayOrdinal"
                    | "weekOfMonth"
                    | "weekOfYear"
                    | "yearForWeekOfYear"
            )
        };
        field(name)
            && self.element(name).is_none()
            && self.0.iter().all(|(l, _)| l.as_deref().is_some_and(field))
    }

    /// Mutable access to an element by label or position.
    pub fn element_mut(&mut self, name: &str) -> Option<&mut Value> {
        if let Ok(i) = name.parse::<usize>() {
            return self.0.get_mut(i).map(|(_, v)| v);
        }
        self.0
            .iter_mut()
            .find(|(l, _)| l.as_deref() == Some(name))
            .map(|(_, v)| v)
    }
}

impl Drop for Tuple {
    fn drop(&mut self) {
        gc::release(
            std::mem::take(&mut self.0)
                .into_iter()
                .map(|(_, v)| v)
                .collect(),
        );
    }
}

/// A range.
#[derive(Clone)]
pub struct RangeValue {
    /// Lower bound (`None` for `..<b` / `...b`).
    pub lower: Option<Value>,
    /// Upper bound (`None` for `a...`).
    pub upper: Option<Value>,
    /// `...` rather than `..<`.
    pub closed: bool,
}

impl RangeValue {
    /// Integer bounds as a half-open `[lo, hi)` interval, when both bounds are integers.
    #[must_use]
    pub fn int_bounds(&self) -> Option<(i64, i64)> {
        let lo = match &self.lower {
            Some(Value::Int(i)) => *i,
            None => 0,
            _ => return None,
        };
        let hi = match &self.upper {
            Some(Value::Int(i)) if self.closed => i.checked_add(1)?,
            Some(Value::Int(i)) => *i,
            _ => return None,
        };
        Some((lo, hi))
    }
}

/// A user struct instance.
#[derive(Clone)]
pub struct StructValue {
    /// Its type.
    pub ty: Rc<TypeDef>,
    /// Stored properties, in the order of [`TypeDef::stored`].
    pub fields: Vec<Value>,
}

impl Drop for StructValue {
    fn drop(&mut self) {
        gc::release(std::mem::take(&mut self.fields));
    }
}

/// A user class instance.
pub struct Object {
    /// Its dynamic type.
    pub ty: Rc<TypeDef>,
    /// Deterministic identity (allocation order within an interpreter).
    pub id: u64,
    /// Stored properties, in the order of [`TypeDef::stored`].
    pub fields: RefCell<Vec<Value>>,
}

impl Drop for Object {
    fn drop(&mut self) {
        gc::release(std::mem::take(self.fields.get_mut()));
    }
}

/// A user enum value.
#[derive(Clone)]
pub struct EnumValue {
    /// Its type.
    pub ty: Rc<TypeDef>,
    /// Case name.
    pub case: Str,
    /// Associated values with their labels.
    pub payload: Vec<(Option<Str>, Value)>,
}

impl Drop for EnumValue {
    fn drop(&mut self) {
        gc::release(
            std::mem::take(&mut self.payload)
                .into_iter()
                .map(|(_, v)| v)
                .collect(),
        );
    }
}

/// A registry value: `ty.member(args)` applied to `recv`.
///
/// Views are `Text.init(content: "Hi")`, modifiers wrap their receiver
/// (`View.font(recv: Text…, font: Font.headline)`), colors and fonts are static members.
#[derive(Clone)]
pub struct NativeValue {
    /// Registry type of the value (`Text`, `View` for a modified view, `Color`, `Font.Weight`).
    pub ty: Str,
    /// `init`, a static member (`red`, `system`) or a method / modifier name (`font`).
    pub member: Str,
    /// The receiver of a method or modifier.
    pub recv: Option<Value>,
    /// Arguments by parameter name (only those written at the call site).
    pub args: Vec<(Str, Value)>,
    /// The call that produced the value (views and modifiers written in the program), so
    /// rendering diagnostics and UI elements can point back to the source.
    pub site: Option<(FileId, Span)>,
}

impl Value {
    /// `true` for a project value with wrapped properties (`@State`, `@Environment`, `@Query`…)
    /// that the runtime binds where the value is used.
    #[must_use]
    pub fn keeps_state(&self) -> bool {
        matches!(self, Self::Struct(s) if s.ty.stored.iter().any(|p| p.wrapper.is_some()))
    }
}

impl NativeValue {
    /// The argument named `name`.
    #[must_use]
    pub fn arg(&self, name: &str) -> Option<&Value> {
        self.args.iter().find(|(n, _)| &**n == name).map(|(_, v)| v)
    }
}

impl Drop for NativeValue {
    fn drop(&mut self) {
        let mut values: Vec<Value> = std::mem::take(&mut self.args)
            .into_iter()
            .map(|(_, v)| v)
            .collect();
        if let Some(r) = self.recv.take() {
            values.push(r);
        }
        gc::release(values);
    }
}

/// A value SwiftPeek could not compute.
#[derive(Debug, Clone)]
pub struct OpaqueValue {
    /// Why (shown in placeholders).
    pub reason: String,
    /// Where it was produced.
    pub file: FileId,
    /// Source span.
    pub span: Span,
}

/// One component of a key path or binding projection.
#[derive(Clone)]
pub enum PathComp {
    /// `.name`.
    Member(Str),
    /// `[index]` / `[key]`.
    Index(Value),
    /// `?` (optional chaining) or `!` (forced).
    Unwrap {
        /// `!`.
        forced: bool,
    },
}

/// `\Root.a.b`.
#[derive(Clone)]
pub struct KeyPathValue {
    /// Explicit root type name.
    pub root: Option<Str>,
    /// Components.
    pub comps: Vec<PathComp>,
}

/// The storage behind a `Binding` / `@State` / `@Binding`.
pub enum BindingValue {
    /// A storage cell (`@State`, `@AppStorage`, `@FocusState`, `State(initialValue:)`).
    Cell(Rc<RefCell<Value>>),
    /// `Binding.constant(v)` (writes are ignored); also wraps class instances for `$model.x`.
    Constant(Value),
    /// `Binding(get:set:)`.
    Custom {
        /// Getter closure.
        get: Value,
        /// Setter closure.
        set: Value,
    },
    /// `$base.a.b` / `$items[3]`.
    Project {
        /// Base binding.
        base: Rc<BindingValue>,
        /// Path from the base value.
        path: Vec<PathComp>,
    },
}

/// A callable value.
pub enum Func {
    /// A closure literal with its captured scope.
    Closure(ClosureFn),
    /// User functions or methods (an overload set), bound to `recv` for methods.
    User {
        /// Overloads in declaration order.
        defs: Rc<[Rc<FuncDef>]>,
        /// The bound receiver (`self`), for instance methods.
        recv: Option<Value>,
        /// Defining scope of a local function.
        env: Option<Rc<Scope>>,
    },
    /// An enum case with associated values used as a constructor (`.shipped(…)`).
    Case {
        /// The enum.
        ty: Rc<TypeDef>,
        /// The case.
        case: Str,
    },
    /// A standard-library method or global function implemented in Rust.
    Builtin {
        /// Name.
        name: Str,
        /// Bound receiver.
        recv: Option<Value>,
    },
    /// An operator used as a function (`reduce(0, +)`, `sorted(by: <)`).
    Operator(Str),
    /// A key path used as a function (`map(\.name)`).
    KeyPath(Rc<KeyPathValue>),
    /// A registry function, method, static method or enum case.
    Native {
        /// Owner type (empty for global functions).
        ty: Str,
        /// Member name.
        member: Str,
        /// Bound receiver for instance methods.
        recv: Option<Value>,
    },
}

/// A closure literal and its captured scope.
pub struct ClosureFn {
    /// The closure syntax (shared, cloned once per program from the AST).
    pub code: Rc<ast::Closure>,
    /// The scope it captures (Swift closures capture variables by reference).
    pub env: Rc<Scope>,
    /// File of the closure.
    pub file: FileId,
    /// Evaluated with result-builder semantics (`@ViewBuilder` parameter).
    pub builder: bool,
    /// Enclosing type (for static members and nested types).
    pub self_ty: Option<Rc<TypeDef>>,
    /// The type of its result, when the call it is given to tells it (`map` where a `[Item]` is
    /// expected): `{ .init(name: $0) }`.
    pub result: Option<Rc<swiftpeek_api::Ty>>,
}

/// A type used as a value.
#[derive(Clone)]
pub enum TypeRef {
    /// A type declared in the project.
    User(Rc<TypeDef>),
    /// A standard-library, Foundation or registry type (`Int`, `Date`, `Color`).
    Named(Str),
    /// A type with its arguments (`[Product]`, `[String: Int]`, `Page<Item>`), which decoding
    /// needs (ADR-0030).
    Applied(Rc<AppliedType>),
}

/// A type and its arguments.
pub struct AppliedType {
    /// `Array`, `Dictionary`, `Optional`, `Set`, or a generic type of the project.
    pub base: TypeRef,
    /// The arguments, resolved where the type was written.
    pub args: Vec<TypeRef>,
}

impl TypeRef {
    /// The (qualified) name.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::User(def) => &def.name,
            Self::Named(n) => n,
            Self::Applied(a) => a.base.name(),
        }
    }

    /// The type without its arguments.
    #[must_use]
    pub fn base(&self) -> &Self {
        match self {
            Self::Applied(a) => a.base.base(),
            t => t,
        }
    }

    /// The arguments (none for a plain type).
    #[must_use]
    pub fn args(&self) -> &[Self] {
        match self {
            Self::Applied(a) => &a.args,
            _ => &[],
        }
    }
}

/// A lexical scope: variables by name (latest definition wins) and the parent scope.
#[derive(Default)]
pub struct Scope {
    vars: RefCell<Vec<Var>>,
    parent: Option<Rc<Scope>>,
}

struct Var {
    name: Str,
    value: Value,
    /// A property-wrapper variable (`@State` local): `value` is a binding, reads go through it.
    wrapped: bool,
    /// The declared type (contextual type of later assignments).
    ty: Option<Rc<swiftpeek_api::Ty>>,
}

impl Scope {
    /// A child scope.
    #[must_use]
    pub fn child(parent: &Rc<Scope>) -> Rc<Scope> {
        Rc::new(Self {
            vars: RefCell::new(Vec::new()),
            parent: Some(Rc::clone(parent)),
        })
    }

    /// A root scope.
    #[must_use]
    pub fn root() -> Rc<Scope> {
        Rc::new(Self::default())
    }

    /// Defines (or shadows) `name`.
    pub fn define(&self, name: &str, value: Value) {
        self.define_var(name, value, false, None);
    }

    /// Defines `name` with its declared type.
    pub fn define_typed(&self, name: &str, value: Value, ty: Option<Rc<swiftpeek_api::Ty>>) {
        self.define_var(name, value, false, ty);
    }

    /// The declared type of variable `name` of this scope (not the chain).
    #[must_use]
    pub fn declared_type(&self, name: &str) -> Option<Rc<swiftpeek_api::Ty>> {
        let vars = self.vars.try_borrow().ok()?;
        vars.iter().rev().find(|v| &*v.name == name)?.ty.clone()
    }

    /// Defines `name` as a wrapped variable whose storage is the binding `value`.
    pub fn define_wrapped(&self, name: &str, value: Value) {
        self.define_var(name, value, true, None);
    }

    fn define_var(
        &self,
        name: &str,
        value: Value,
        wrapped: bool,
        ty: Option<Rc<swiftpeek_api::Ty>>,
    ) {
        if let Ok(mut vars) = self.vars.try_borrow_mut() {
            vars.push(Var {
                name: Rc::from(name),
                value,
                wrapped,
                ty,
            });
        }
    }

    /// The property-wrapper variables of this scope (not the chain).
    #[must_use]
    pub fn wrapped(&self) -> Vec<Value> {
        self.vars.try_borrow().map_or_else(
            |_| Vec::new(),
            |vars| {
                let all = vars.iter().filter(|v| v.wrapped);
                all.map(|v| v.value.clone()).collect()
            },
        )
    }

    /// Looks `name` up through the scope chain: `(value, wrapped)`.
    #[must_use]
    pub fn lookup(&self, name: &str) -> Option<(Value, bool)> {
        let mut scope = Some(self);
        while let Some(s) = scope {
            if let Ok(vars) = s.vars.try_borrow()
                && let Some(v) = vars.iter().rev().find(|v| &*v.name == name)
            {
                return Some((v.value.clone(), v.wrapped));
            }
            scope = s.parent.as_deref();
        }
        None
    }

    /// The scope of the chain that defines `name`.
    #[must_use]
    pub fn holder(self: &Rc<Self>, name: &str) -> Option<Rc<Scope>> {
        let mut scope = Some(Rc::clone(self));
        while let Some(s) = scope {
            if s.vars
                .try_borrow()
                .is_ok_and(|vars| vars.iter().any(|v| &*v.name == name))
            {
                return Some(s);
            }
            scope = s.parent.clone();
        }
        None
    }

    /// Replaces the value of `name` in this scope (not the chain); `false` if absent.
    pub fn assign_here(&self, name: &str, value: Value) -> bool {
        let Ok(mut vars) = self.vars.try_borrow_mut() else {
            return false;
        };
        match vars.iter_mut().rev().find(|v| &*v.name == name) {
            Some(v) => {
                v.value = value;
                true
            }
            None => false,
        }
    }

    /// Takes the value of `name` out of this scope (leaving `Void`): `(value, wrapped)`.
    pub fn take_here(&self, name: &str) -> Option<(Value, bool)> {
        let mut vars = self.vars.try_borrow_mut().ok()?;
        let v = vars.iter_mut().rev().find(|v| &*v.name == name)?;
        // `init() { Task { self.load() } }`: closures keep the object they captured.
        if matches!(v.value, Value::Object(_)) {
            return Some((v.value.clone(), v.wrapped));
        }
        Some((std::mem::replace(&mut v.value, Value::Void), v.wrapped))
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        let vars = std::mem::take(self.vars.get_mut());
        gc::release(vars.into_iter().map(|v| v.value).collect());
    }
}

impl Value {
    /// A shared string value.
    #[must_use]
    pub fn str(s: &str) -> Self {
        Self::Str(Rc::from(s))
    }

    /// A `Decimal` value.
    #[must_use]
    pub fn decimal(d: Dec) -> Self {
        Self::Decimal(Rc::new(d))
    }

    /// A `Data` value.
    #[must_use]
    pub fn data(bytes: &[u8]) -> Self {
        Self::Data(Rc::from(bytes))
    }

    /// An array value.
    #[must_use]
    pub fn array(values: Vec<Value>) -> Self {
        Self::Array(Rc::new(List(values)))
    }

    /// A tuple value.
    #[must_use]
    pub fn tuple(elems: Vec<(Option<Str>, Value)>) -> Self {
        Self::Tuple(Rc::new(Tuple(elems)))
    }

    /// A registry value.
    #[must_use]
    pub fn native(ty: &str, member: &str, recv: Option<Value>, args: Vec<(Str, Value)>) -> Self {
        Self::Native(Rc::new(NativeValue {
            ty: Rc::from(ty),
            member: Rc::from(member),
            recv,
            args,
            site: None,
        }))
    }

    /// A registry value produced by the call at `site`.
    #[must_use]
    pub fn native_at(
        ty: &str,
        member: &str,
        recv: Option<Value>,
        args: Vec<(Str, Value)>,
        site: (FileId, Span),
    ) -> Self {
        Self::Native(Rc::new(NativeValue {
            ty: Rc::from(ty),
            member: Rc::from(member),
            recv,
            args,
            site: Some(site),
        }))
    }

    /// `true` for `nil`.
    #[must_use]
    pub fn is_nil(&self) -> bool {
        matches!(self, Self::Nil)
    }

    /// `true` for an opaque value.
    #[must_use]
    pub fn is_opaque(&self) -> bool {
        matches!(self, Self::Opaque(_))
    }

    /// A short name of the value's type for messages (`Int`, `[Order]`, `Shipment`).
    #[must_use]
    pub fn type_name(&self) -> String {
        match self {
            Self::Void => "Void".into(),
            Self::Nil => "Optional".into(),
            Self::Bool(_) => "Bool".into(),
            Self::Int(_) => "Int".into(),
            Self::UInt(_) => "UInt64".into(),
            Self::Double(_) => "Double".into(),
            Self::Str(_) => "String".into(),
            Self::Array(a) => match a.first() {
                Some(v) => format!("[{}]", v.type_name()),
                None => "Array".into(),
            },
            Self::Set(_) => "Set".into(),
            Self::Dict(_) => "Dictionary".into(),
            Self::Tuple(_) => "Tuple".into(),
            Self::Range(_) => "Range".into(),
            Self::Struct(s) => s.ty.name.to_string(),
            Self::Object(o) => o.ty.name.to_string(),
            Self::Enum(e) => e.ty.name.to_string(),
            Self::Func(_) => "Function".into(),
            Self::Type(t) => format!("{}.Type", t.name()),
            Self::KeyPath(_) => "KeyPath".into(),
            Self::Binding(_) => "Binding".into(),
            Self::Native(n) => n.ty.to_string(),
            Self::Date(_) => "Date".into(),
            Self::Uuid(_) => "UUID".into(),
            Self::Decimal(_) => "Decimal".into(),
            Self::Data(_) => "Data".into(),
            Self::Opaque(_) => "<opaque>".into(),
        }
    }

    /// `true` if dropping this value may release other values (used by [`crate::gc`]).
    pub(crate) fn is_container(&self) -> bool {
        matches!(
            self,
            Self::Array(_)
                | Self::Set(_)
                | Self::Dict(_)
                | Self::Tuple(_)
                | Self::Range(_)
                | Self::Struct(_)
                | Self::Object(_)
                | Self::Enum(_)
                | Self::Func(_)
                | Self::KeyPath(_)
                | Self::Binding(_)
                | Self::Native(_)
        )
    }
}

/// Structural equality (Swift's synthesized `Equatable`; classes compare by identity;
/// `Int` and `Double` compare numerically). User-defined `==` is handled by the interpreter.
#[must_use]
pub fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Void, Value::Void) | (Value::Nil, Value::Nil) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::UInt(x), Value::UInt(y)) => x == y,
        (Value::Double(x), Value::Double(y)) => x == y,
        #[allow(clippy::cast_precision_loss)]
        (Value::Int(x), Value::Double(y)) | (Value::Double(y), Value::Int(x)) => (*x as f64) == *y,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Array(x), Value::Array(y)) => lists_equal(x, y),
        (Value::Set(x), Value::Set(y)) => {
            x.len() == y.len() && x.iter().all(|v| y.iter().any(|w| values_equal(v, w)))
        }
        (Value::Dict(x), Value::Dict(y)) => {
            x.entries.len() == y.entries.len()
                && x.entries
                    .iter()
                    .all(|(k, v)| y.get(k).is_some_and(|w| values_equal(v, w)))
        }
        (Value::Tuple(x), Value::Tuple(y)) => {
            x.0.len() == y.0.len()
                && x.0
                    .iter()
                    .zip(&y.0)
                    .all(|((_, v), (_, w))| values_equal(v, w))
        }
        (Value::Range(x), Value::Range(y)) => {
            x.closed == y.closed
                && options_equal(x.lower.as_ref(), y.lower.as_ref())
                && options_equal(x.upper.as_ref(), y.upper.as_ref())
        }
        (Value::Struct(x), Value::Struct(y)) => {
            Rc::ptr_eq(x, y)
                || (x.ty.name == y.ty.name
                    && x.fields.len() == y.fields.len()
                    && x.fields
                        .iter()
                        .zip(&y.fields)
                        .all(|(v, w)| values_equal(v, w)))
        }
        (Value::Object(x), Value::Object(y)) => Rc::ptr_eq(x, y),
        (Value::Enum(x), Value::Enum(y)) => {
            x.ty.name == y.ty.name
                && x.case == y.case
                && x.payload.len() == y.payload.len()
                && x.payload
                    .iter()
                    .zip(&y.payload)
                    .all(|((_, v), (_, w))| values_equal(v, w))
        }
        (Value::Type(x), Value::Type(y)) => x.name() == y.name(),
        (Value::Native(x), Value::Native(y)) => {
            Rc::ptr_eq(x, y)
                || (x.ty == y.ty
                    && x.member == y.member
                    && options_equal(x.recv.as_ref(), y.recv.as_ref())
                    && x.args.len() == y.args.len()
                    && x.args
                        .iter()
                        .zip(&y.args)
                        .all(|((n, v), (m, w))| n == m && values_equal(v, w)))
        }
        (Value::Date(x), Value::Date(y)) => x == y,
        (Value::Uuid(x), Value::Uuid(y)) => x == y,
        (Value::Decimal(x), Value::Decimal(y)) => x == y,
        (Value::Decimal(x), Value::Int(y)) | (Value::Int(y), Value::Decimal(x)) => {
            **x == Dec::from_int(*y)
        }
        (Value::Decimal(x), Value::Double(y)) | (Value::Double(y), Value::Decimal(x)) => {
            Dec::from_f64(*y) == Some(**x)
        }
        (Value::Data(x), Value::Data(y)) => x == y,
        (Value::Func(x), Value::Func(y)) => Rc::ptr_eq(x, y),
        (Value::Binding(x), Value::Binding(y)) => Rc::ptr_eq(x, y),
        (Value::KeyPath(x), Value::KeyPath(y)) => Rc::ptr_eq(x, y),
        _ => false,
    }
}

fn lists_equal(x: &List, y: &List) -> bool {
    x.len() == y.len() && x.iter().zip(y.iter()).all(|(v, w)| values_equal(v, w))
}

fn options_equal(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => values_equal(x, y),
        _ => false,
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", crate::describe::debug_text(self))
    }
}

impl fmt::Debug for List {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.0.iter()).finish()
    }
}

impl fmt::Debug for Dict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map()
            .entries(self.entries.iter().map(|(k, v)| (k, v)))
            .finish()
    }
}

impl fmt::Debug for Tuple {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|(_, v)| v))
            .finish()
    }
}

impl fmt::Debug for RangeValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RangeValue")
            .field("lower", &self.lower)
            .field("upper", &self.upper)
            .field("closed", &self.closed)
            .finish()
    }
}

impl fmt::Debug for StructValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{:?}", self.ty.name, self.fields)
    }
}

impl fmt::Debug for Object {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.ty.name, self.id)
    }
}

impl fmt::Debug for EnumValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.ty.name, self.case)
    }
}

impl fmt::Debug for NativeValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.ty, self.member)
    }
}

impl fmt::Debug for KeyPathValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "KeyPath({} components)", self.comps.len())
    }
}

impl fmt::Debug for PathComp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Member(m) => write!(f, ".{m}"),
            Self::Index(v) => write!(f, "[{v:?}]"),
            Self::Unwrap { forced } => write!(f, "{}", if *forced { "!" } else { "?" }),
        }
    }
}

impl fmt::Debug for BindingValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cell(c) => match c.try_borrow() {
                Ok(v) => write!(f, "Binding(cell: {v:?})"),
                Err(_) => write!(f, "Binding(cell: <borrowed>)"),
            },
            Self::Constant(v) => write!(f, "Binding(constant: {v:?})"),
            Self::Custom { .. } => write!(f, "Binding(get:set:)"),
            Self::Project { base, path } => write!(f, "{base:?}{path:?}"),
        }
    }
}

impl fmt::Debug for Func {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closure(c) => write!(f, "closure@{}", c.code.span.start),
            Self::User { defs, .. } => match defs.first() {
                Some(d) => write!(f, "func {}", d.name),
                None => write!(f, "func"),
            },
            Self::Case { ty, case } => write!(f, "{}.{case}", ty.name),
            Self::Builtin { name, .. } => write!(f, "builtin {name}"),
            Self::Operator(op) => write!(f, "operator {op}"),
            Self::KeyPath(_) => write!(f, "keypath function"),
            Self::Native { ty, member, .. } => write!(f, "{ty}.{member}"),
        }
    }
}

impl fmt::Debug for ClosureFn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "closure@{}", self.code.span.start)
    }
}

impl fmt::Debug for TypeRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name())?;
        if let Self::Applied(a) = self {
            write!(f, "{:?}", a.args)?;
        }
        Ok(())
    }
}

impl fmt::Debug for AppliedType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}{:?}", self.base, self.args)
    }
}

impl fmt::Debug for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<String> = self
            .vars
            .try_borrow()
            .map(|v| v.iter().map(|v| v.name.to_string()).collect())
            .unwrap_or_default();
        write!(f, "Scope{names:?}")
    }
}
