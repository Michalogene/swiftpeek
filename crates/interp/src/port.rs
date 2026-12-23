//! Moving view state from one interpreter to another (hot reload, ADR-0012).
//!
//! After an edit, the runtime evaluates the new version of the file in a fresh [`Interp`]
//! (a new [`crate::Program`]). The values held by `@State` cells of the previous session
//! belong to the old program: their struct, class and enum types point to the old
//! declarations. [`Interp::port_value`] rebuilds such a value against the current program,
//! type by name and property by name, so a counter, a list of items or a selected enum case
//! survive the reload. A value that cannot be rebuilt faithfully (a closure, a type whose
//! stored properties changed, a key path…) is not ported: the caller then keeps the fresh
//! initial value.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::Interp;
use crate::program::TypeDef;
use crate::value::{
    BindingValue, Dict, EnumValue, List, NativeValue, Object, RangeValue, StructValue, Tuple, Value,
};

/// Deepest value nesting ported (deeper values are not ported).
const MAX_PORT_DEPTH: usize = 64;
/// Most values visited by one port.
const MAX_PORT_NODES: usize = 100_000;

/// The state of one port: shared objects and cells stay shared.
#[derive(Default)]
struct Porter {
    objects: BTreeMap<usize, Value>,
    cells: BTreeMap<usize, Rc<RefCell<Value>>>,
    nodes: usize,
}

impl Interp {
    /// `v`, a value of another interpreter, rebuilt against this interpreter's program;
    /// `None` when it cannot be (see the module documentation).
    pub fn port_value(&mut self, v: &Value) -> Option<Value> {
        let mut porter = Porter::default();
        self.port(v, &mut porter, 0)
    }

    fn port(&mut self, v: &Value, p: &mut Porter, depth: usize) -> Option<Value> {
        p.nodes += 1;
        if depth > MAX_PORT_DEPTH || p.nodes > MAX_PORT_NODES {
            return None;
        }
        let d = depth + 1;
        Some(match v {
            Value::Void
            | Value::Nil
            | Value::Bool(_)
            | Value::Int(_)
            | Value::UInt(_)
            | Value::Double(_)
            | Value::Str(_)
            | Value::Date(_)
            | Value::Uuid(_)
            | Value::Decimal(_)
            | Value::Data(_) => v.clone(),
            Value::Array(l) => Value::Array(Rc::new(self.port_list(l, p, d)?)),
            Value::Set(l) => Value::Set(Rc::new(self.port_list(l, p, d)?)),
            Value::Dict(dict) => {
                let mut entries = Vec::with_capacity(dict.entries.len());
                for (k, x) in &dict.entries {
                    entries.push((self.port(k, p, d)?, self.port(x, p, d)?));
                }
                Value::Dict(Rc::new(Dict { entries }))
            }
            Value::Tuple(t) => {
                let mut items = Vec::with_capacity(t.0.len());
                for (label, x) in &t.0 {
                    items.push((label.clone(), self.port(x, p, d)?));
                }
                Value::Tuple(Rc::new(Tuple(items)))
            }
            Value::Range(r) => {
                let lower = match &r.lower {
                    Some(x) => Some(self.port(x, p, d)?),
                    None => None,
                };
                let upper = match &r.upper {
                    Some(x) => Some(self.port(x, p, d)?),
                    None => None,
                };
                Value::Range(Rc::new(RangeValue {
                    lower,
                    upper,
                    closed: r.closed,
                }))
            }
            Value::Struct(s) => {
                let ty = self.ported_type(&s.ty)?;
                let fields = self.port_fields(&s.ty, &ty, &s.fields, p, d)?;
                Value::Struct(Rc::new(StructValue { ty, fields }))
            }
            Value::Enum(e) => {
                let ty = self.ported_type(&e.ty)?;
                let case = ty.cases.iter().find(|c| c.name == e.case)?;
                let arity = case.params.as_ref().map_or(0, Vec::len);
                if arity != e.payload.len() {
                    return None;
                }
                let mut payload = Vec::with_capacity(e.payload.len());
                for (label, x) in &e.payload {
                    payload.push((label.clone(), self.port(x, p, d)?));
                }
                Value::Enum(Rc::new(EnumValue {
                    ty,
                    case: e.case.clone(),
                    payload,
                }))
            }
            Value::Object(o) => {
                let key = Rc::as_ptr(o) as usize;
                if let Some(done) = p.objects.get(&key) {
                    return Some(done.clone());
                }
                let ty = self.ported_type(&o.ty)?;
                let id = self.next_object;
                self.next_object += 1;
                let new = Rc::new(Object {
                    ty: Rc::clone(&ty),
                    id,
                    fields: RefCell::new(Vec::new()),
                });
                // Registered before its fields: cycles end on the new object.
                p.objects.insert(key, Value::Object(Rc::clone(&new)));
                let old_fields = o.fields.borrow().clone();
                let fields = self.port_fields(&o.ty, &ty, &old_fields, p, d)?;
                *new.fields.borrow_mut() = fields;
                Value::Object(new)
            }
            Value::Binding(b) => match &**b {
                BindingValue::Cell(cell) => {
                    let key = Rc::as_ptr(cell) as usize;
                    if let Some(done) = p.cells.get(&key) {
                        return Some(Value::Binding(Rc::new(BindingValue::Cell(Rc::clone(done)))));
                    }
                    let new = Rc::new(RefCell::new(Value::Nil));
                    p.cells.insert(key, Rc::clone(&new));
                    let inner = cell.borrow().clone();
                    *new.borrow_mut() = self.port(&inner, p, d)?;
                    Value::Binding(Rc::new(BindingValue::Cell(new)))
                }
                BindingValue::Constant(x) => {
                    Value::Binding(Rc::new(BindingValue::Constant(self.port(x, p, d)?)))
                }
                BindingValue::Custom { .. } | BindingValue::Project { .. } => return None,
            },
            Value::Native(n) => {
                let recv = match &n.recv {
                    Some(x) => Some(self.port(x, p, d)?),
                    None => None,
                };
                let mut args = Vec::with_capacity(n.args.len());
                for (name, x) in &n.args {
                    args.push((name.clone(), self.port(x, p, d)?));
                }
                Value::Native(Rc::new(NativeValue {
                    ty: n.ty.clone(),
                    member: n.member.clone(),
                    recv,
                    args,
                    // File ids belong to the old program.
                    site: None,
                }))
            }
            Value::Func(_) | Value::Type(_) | Value::KeyPath(_) | Value::Opaque(_) => return None,
        })
    }

    fn port_list(&mut self, l: &List, p: &mut Porter, depth: usize) -> Option<List> {
        let mut out = Vec::with_capacity(l.len());
        for x in l.iter() {
            out.push(self.port(x, p, depth)?);
        }
        Some(List(out))
    }

    /// The type of this program named like `old`, of the same kind.
    fn ported_type(&self, old: &Rc<TypeDef>) -> Option<Rc<TypeDef>> {
        let ty = self.prog.type_named(&old.name)?;
        (ty.kind == old.kind).then(|| Rc::clone(ty))
    }

    /// The stored properties of `new`, taken by name from `old` (every property of `new`
    /// must exist in `old`, with the same wrapper).
    fn port_fields(
        &mut self,
        old: &TypeDef,
        new: &TypeDef,
        fields: &[Value],
        p: &mut Porter,
        depth: usize,
    ) -> Option<Vec<Value>> {
        let mut out = Vec::with_capacity(new.stored.len());
        for prop in &new.stored {
            let i = old.stored.iter().position(|o| o.name == prop.name)?;
            let was = old.stored.get(i)?;
            if was.wrapper != prop.wrapper {
                return None;
            }
            out.push(self.port(fields.get(i)?, p, depth)?);
        }
        Some(out)
    }
}

/// `true` when `old` (a ported value) may replace `fresh` in a state cell: same kind of
/// value and, for user types, the same type; `nil` is compatible with anything (optionals).
#[must_use]
pub fn same_shape(old: &Value, fresh: &Value) -> bool {
    match (old, fresh) {
        (Value::Nil, _) | (_, Value::Nil) => true,
        (Value::Struct(a), Value::Struct(b)) => a.ty.name == b.ty.name,
        (Value::Object(a), Value::Object(b)) => a.ty.name == b.ty.name,
        (Value::Enum(a), Value::Enum(b)) => a.ty.name == b.ty.name,
        (Value::Native(a), Value::Native(b)) => a.ty == b.ty,
        _ => std::mem::discriminant(old) == std::mem::discriminant(fresh),
    }
}
