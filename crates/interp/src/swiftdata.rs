//! SwiftData in memory (ADR-0031): the containers, contexts and queries are written in Swift in
//! the prelude; finding the models an object graph holds, keeping both sides of a relationship
//! in step and sorting are done here.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::rc::Rc;

use swiftpeek_api::Ty;
use swiftpeek_syntax::Span;
use swiftpeek_syntax::ast::{ExprKind, KeyPathComponent};

use crate::interp::{Ctx, Interp, R};
use crate::program::{StoredProp, TypeDef};
use crate::stdlib::Args;
use crate::value::{Object, Str, TypeRef, Value};

/// The internal functions of this module the prelude calls.
pub(crate) const BUILTINS: &[&str] = &["_modelsOf", "_modelsWithout", "_sortedBy", "_rootType"];

/// What happens to related models when a model is deleted.
#[derive(Clone, Copy, PartialEq)]
enum DeleteRule {
    Nullify,
    Cascade,
}

impl Interp {
    /// Calls one of [`BUILTINS`].
    pub(crate) fn data_builtin(
        &mut self,
        name: &str,
        args: Args,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let mut it = args.into_iter().map(|(_, v)| v);
        let mut next = || it.next().unwrap_or(Value::Nil);
        let first = next();
        match name {
            "_modelsOf" => {
                let (ty, context) = (next(), next());
                let all = self.graph(&list(&first), span, ctx)?;
                let mut out = Vec::new();
                for o in all {
                    self.model_contexts.insert(o.id, context.clone());
                    let wanted = match &ty {
                        Value::Type(t) => match t.base() {
                            TypeRef::User(def) => self.inherits_from(&o.ty, def),
                            _ => false,
                        },
                        _ => true,
                    };
                    if wanted {
                        out.push(Value::Object(o));
                    }
                }
                Ok(Value::array(out))
            }
            "_modelsWithout" => {
                let gone = next();
                let Value::Object(gone) = gone else {
                    return Ok(first);
                };
                self.without(&list(&first), gone, span, ctx)
            }
            "_sortedBy" => {
                let by = list(&next());
                let values = list(&first);
                Ok(Value::array(self.sorted_using(values, &by, span, ctx)?))
            }
            "_rootType" => Ok(match &first {
                Value::KeyPath(kp) => match &kp.root {
                    Some(root) => Value::Type(self.type_ref(root, ctx)),
                    None => Value::Nil,
                },
                _ => Value::Nil,
            }),
            _ => Ok(Value::Void),
        }
    }

    /// A descriptor or predicate of the prelude that knows its model type.
    pub(crate) fn with_type(&self, v: Value, ty: TypeRef) -> Value {
        let i = match &v {
            Value::Struct(s) => s.ty.field_index("_type"),
            Value::Object(o) => {
                // `NSFetchRequest<Item>()` fetches items.
                if let Some(i) = o.ty.field_index("_type")
                    && let Ok(mut fields) = o.fields.try_borrow_mut()
                    && let Some(f) = fields.get_mut(i)
                {
                    *f = Value::Type(ty.clone());
                }
                None
            }
            _ => None,
        };
        match i {
            Some(i) => self.with_fields(&v, vec![(i, Value::Type(ty))]),
            None => v,
        }
    }

    fn inherits_from(&self, def: &Rc<TypeDef>, ancestor: &TypeDef) -> bool {
        let mut cur = Some(Rc::clone(def));
        while let Some(t) = cur {
            if t.name == ancestor.name {
                return true;
            }
            cur = t
                .superclass
                .as_ref()
                .and_then(|s| self.prog.types.get(s).cloned());
        }
        false
    }

    /// The models of `roots`, then those they refer to, in the order they are found.
    fn graph(&mut self, roots: &[Value], span: Span, ctx: &Ctx) -> R<Vec<Rc<Object>>> {
        let mut seen = BTreeSet::new();
        let mut all: Vec<Rc<Object>> = Vec::new();
        for r in roots {
            related(r, &mut |o| {
                if seen.insert(o.id) {
                    all.push(Rc::clone(o));
                }
            });
        }
        let mut i = 0;
        while let Some(o) = all.get(i).cloned() {
            self.tick(ctx.file, span)?;
            i += 1;
            if let Ok(fields) = o.fields.try_borrow() {
                for f in fields.iter() {
                    related(f, &mut |o| {
                        if seen.insert(o.id) {
                            all.push(Rc::clone(o));
                        }
                    });
                }
            }
        }
        Ok(all)
    }

    /// The models of `roots` after `gone` is deleted: the ones it owns go with it, and nothing
    /// refers to a deleted model anymore.
    fn without(&mut self, roots: &[Value], gone: Rc<Object>, span: Span, ctx: &Ctx) -> R<Value> {
        let all = self.graph(roots, span, ctx)?;
        let mut deleted = BTreeSet::new();
        let mut queue = vec![gone];
        while let Some(o) = queue.pop() {
            self.tick(ctx.file, span)?;
            if !deleted.insert(o.id) {
                continue;
            }
            self.model_contexts.remove(&o.id);
            for (i, p) in o.ty.stored.iter().enumerate() {
                if delete_rule(p) == DeleteRule::Cascade
                    && let Ok(fields) = o.fields.try_borrow()
                    && let Some(f) = fields.get(i)
                {
                    related(f, &mut |child| queue.push(Rc::clone(child)));
                }
            }
        }
        let mut out = Vec::new();
        for o in all {
            if deleted.contains(&o.id) {
                continue;
            }
            if let Ok(mut fields) = o.fields.try_borrow_mut() {
                for f in fields.iter_mut() {
                    forget(f, &deleted);
                }
            }
            out.push(Value::Object(o));
        }
        Ok(Value::array(out))
    }

    /// `values.sorted(using:)`: by each of `by` (`SortDescriptor`, `KeyPathComparator`) in turn.
    pub(crate) fn sorted_using(
        &mut self,
        values: Vec<Value>,
        by: &[Value],
        span: Span,
        ctx: &Ctx,
    ) -> R<Vec<Value>> {
        let mut keys = Vec::new();
        for d in by {
            let Value::Struct(s) = d else { continue };
            let field = |n: &str| s.ty.field_index(n).and_then(|i| s.fields.get(i));
            let reverse = matches!(field("order"), Some(Value::Enum(e)) if &*e.case == "reverse");
            let lexical = match field("_comparator") {
                Some(Value::Enum(e)) => &*e.case == "lexical",
                _ => true,
            };
            if let Some(Value::KeyPath(kp)) = field("keyPath") {
                keys.push((Rc::clone(kp), reverse, lexical));
            }
        }
        if keys.is_empty() {
            return Ok(values);
        }
        let mut rows = Vec::with_capacity(values.len());
        for v in values {
            let mut row = Vec::with_capacity(keys.len() + 1);
            for (kp, _, _) in &keys {
                row.push((None, self.apply_keypath(&v, kp, span, ctx)?));
            }
            row.push((None, v));
            rows.push(Value::tuple(row));
        }
        let rows = crate::stdlib::sort_values(self, rows, span, ctx, &mut |interp, a, b| {
            let (Value::Tuple(a), Value::Tuple(b)) = (a, b) else {
                return Ok(false);
            };
            for (((_, x), (_, y)), (_, reverse, lexical)) in a.0.iter().zip(&b.0).zip(&keys) {
                let order = match (x, y) {
                    (Value::Nil, Value::Nil) => Ordering::Equal,
                    (Value::Nil, _) => Ordering::Less,
                    (_, Value::Nil) => Ordering::Greater,
                    (Value::Str(x), Value::Str(y)) if !lexical => {
                        crate::stdlib::compare_numeric(&x.to_lowercase(), &y.to_lowercase())
                    }
                    (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
                    _ => interp.order(x, y, span, ctx)?.unwrap_or(Ordering::Equal),
                };
                match if *reverse { order.reverse() } else { order } {
                    Ordering::Less => return Ok(true),
                    Ordering::Greater => return Ok(false),
                    Ordering::Equal => {}
                }
            }
            Ok(false)
        })?;
        Ok(rows
            .into_iter()
            .filter_map(|r| match r {
                Value::Tuple(t) => t.0.last().map(|(_, v)| v.clone()),
                _ => None,
            })
            .collect())
    }

    /// A model's property changed from `old`: the other side of the relationship follows.
    pub(crate) fn relate(&mut self, owner: &Rc<Object>, index: usize, old: &Value) {
        let Some(prop) = owner.ty.stored.get(index).cloned() else {
            return;
        };
        let new = match owner.fields.try_borrow() {
            Ok(f) => f.get(index).cloned().unwrap_or(Value::Nil),
            Err(_) => return,
        };
        let models = |v: &Value| {
            let mut out = Vec::new();
            related(v, &mut |o| out.push(Rc::clone(o)));
            out
        };
        let (before, after) = (models(old), models(&new));
        if before.is_empty() && after.is_empty() {
            return;
        }
        let this = BTreeSet::from([owner.id]);
        for o in before {
            if after.iter().any(|x| x.id == o.id) {
                continue;
            }
            if let Some(i) = self.inverse(&owner.ty, &prop, &o.ty)
                && let Ok(mut fields) = o.fields.try_borrow_mut()
                && let Some(slot) = fields.get_mut(i)
            {
                forget(slot, &this);
            }
        }
        for o in after {
            let Some(i) = self.inverse(&owner.ty, &prop, &o.ty) else {
                continue;
            };
            let many = o.ty.stored.get(i).is_some_and(|p| is_collection(p));
            let mut left = None;
            if let Ok(mut fields) = o.fields.try_borrow_mut()
                && let Some(slot) = fields.get_mut(i)
            {
                let mut has = false;
                related(slot, &mut |x| has |= x.id == owner.id);
                if has {
                    continue;
                }
                let this = Value::Object(Rc::clone(owner));
                if many {
                    let mut items = list(slot);
                    items.push(this);
                    *slot = Value::array(items);
                } else {
                    left = Some(std::mem::replace(slot, this));
                }
            }
            // `o` moved here: its previous owner no longer refers to it.
            if let Some(Value::Object(previous)) = left
                && let Ok(mut fields) = previous.fields.try_borrow_mut()
                && let Some(slot) = fields.get_mut(index)
                && previous.ty.name == owner.ty.name
            {
                forget(slot, &BTreeSet::from([o.id]));
            }
        }
    }

    /// The property of `other` that is the inverse of `prop` of `def`: the one `inverse:`
    /// names on either side, else the only one that refers to `def`.
    fn inverse(&self, def: &TypeDef, prop: &StoredProp, other: &TypeDef) -> Option<usize> {
        if let Some(name) = declared_inverse(prop) {
            return other.field_index(&name);
        }
        if let Some(i) = other
            .stored
            .iter()
            .position(|p| declared_inverse(p).is_some_and(|n| *n == *prop.name) && refers(p, def))
        {
            return Some(i);
        }
        let only = |from: &TypeDef, to: &TypeDef| {
            let mut found = from
                .stored
                .iter()
                .enumerate()
                .filter(|(_, p)| refers(p, to) && declared_inverse(p).is_none());
            let first = found.next();
            first.filter(|_| found.next().is_none()).map(|(i, _)| i)
        };
        only(def, other)?;
        only(other, def)
    }

    /// The container `.modelContainer(for: types)` makes.
    pub fn new_model_container(&mut self, types: &Value) -> Value {
        let ctx = self.file_ctx(0);
        let args = vec![("for", types.clone())];
        let r = self.prelude_value("ModelContainer", args, Span::default(), &ctx);
        self.settle(r, 0, Span::default())
    }

    /// `value[i]` of a view, an `@Query`, with its results for the model context in use.
    pub(crate) fn run_query(
        &mut self,
        def: &Rc<TypeDef>,
        prop: &StoredProp,
        fields: &[Value],
        i: usize,
    ) -> Option<Value> {
        let query = fields.get(i)?.clone();
        if !matches!(&query, Value::Struct(s) if s.ty.field_index("_descriptor").is_some()) {
            return None;
        }
        let ctx = self.type_ctx(prop.file, Some(Rc::clone(def)));
        let written = prop.written.as_ref().or(prop.ty.as_ref());
        let element = match written {
            Some(Ty::Array(t)) => match self.resolve_type(t, &ctx) {
                TypeRef::User(d) if d.is_model => Value::Type(TypeRef::User(d)),
                _ => self.model_in_closures(fields).unwrap_or(Value::Nil),
            },
            // `var items: FetchedResults<Item>` of Core Data.
            Some(Ty::Named { name, args }) if name == "FetchedResults" => match args.first() {
                Some(t) => Value::Type(self.resolve_type(t, &ctx)),
                None => Value::Nil,
            },
            _ => Value::Nil,
        };
        let key = match &query {
            Value::Struct(s) if &*s.ty.short == "FetchRequest" => "managedObjectContext",
            _ => "modelContext",
        };
        let context = self.environment_named(key, prop.file, prop.span, &ctx);
        let args = [context, element]
            .into_iter()
            .map(|v| crate::call::CallArg::value(v, prop.span))
            .collect();
        let r = self.call_on(None, query, "_run", args, prop.span, &ctx, None);
        Some(self.settle(r, prop.file, prop.span))
    }

    /// The model type a closure among `fields` takes (`var content: (Model) -> Content` of a
    /// generic view, where `Model` is only known from the closure's body).
    fn model_in_closures(&self, _fields: &[Value]) -> Option<Value> {
        None
    }

    /// What a `@Model` class gets from SwiftData: its identity and its context.
    pub(crate) fn model_member(
        &mut self,
        object: &Rc<Object>,
        name: &str,
        span: Span,
        ctx: &Ctx,
    ) -> R<Option<Value>> {
        if !object.ty.is_model {
            return Ok(None);
        }
        Ok(Some(match name {
            "persistentModelID" | "id" => {
                let args = vec![
                    ("entityName", Value::Str(Rc::clone(&object.ty.short))),
                    (
                        "_id",
                        Value::Int(i64::try_from(object.id).unwrap_or(i64::MAX)),
                    ),
                ];
                self.prelude_value("PersistentIdentifier", args, span, ctx)?
            }
            "modelContext" => self
                .model_contexts
                .get(&object.id)
                .cloned()
                .unwrap_or(Value::Nil),
            "isDeleted" | "hasChanges" => Value::Bool(false),
            _ => return Ok(None),
        }))
    }
}

/// `true` for the members [`Interp::model_member`] answers.
pub(crate) fn is_model_member(object: &Object, name: &str) -> bool {
    object.ty.is_model
        && matches!(
            name,
            "persistentModelID" | "id" | "modelContext" | "isDeleted" | "hasChanges"
        )
}

fn list(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(l) | Value::Set(l) => l.0.clone(),
        Value::Nil | Value::Void => Vec::new(),
        v => vec![v.clone()],
    }
}

/// Calls `f` on the models `v` refers to directly.
fn related(v: &Value, f: &mut dyn FnMut(&Rc<Object>)) {
    match v {
        Value::Object(o) if o.ty.is_model => f(o),
        Value::Array(l) | Value::Set(l) => {
            for x in &l.0 {
                if let Value::Object(o) = x
                    && o.ty.is_model
                {
                    f(o);
                }
            }
        }
        _ => {}
    }
}

/// Removes the references of `slot` to the models `gone`.
fn forget(slot: &mut Value, gone: &BTreeSet<u64>) {
    let is_gone = |v: &Value| matches!(v, Value::Object(o) if gone.contains(&o.id));
    match slot {
        v @ Value::Object(_) if is_gone(v) => *v = Value::Nil,
        Value::Array(l) | Value::Set(l) if l.0.iter().any(is_gone) => {
            Rc::make_mut(l).0.retain(|x| !is_gone(x));
        }
        _ => {}
    }
}

/// The last name of a type: `Item` for `[Item]`, `Item?` and `[Schema.Item]?`.
fn element_name(ty: &Ty) -> Option<&str> {
    match ty {
        Ty::Array(t) | Ty::Optional(t) => element_name(t),
        Ty::Named { name, args } if matches!(name.as_str(), "Array" | "Set" | "Optional") => {
            args.first().and_then(element_name)
        }
        Ty::Named { name, .. } => Some(name.rsplit('.').next().unwrap_or(name)),
        _ => None,
    }
}

fn refers(p: &StoredProp, to: &TypeDef) -> bool {
    p.ty.as_ref().and_then(element_name) == Some(&*to.short)
}

fn is_collection(p: &StoredProp) -> bool {
    fn many(t: &Ty) -> bool {
        match t {
            Ty::Array(_) => true,
            Ty::Optional(t) => many(t),
            Ty::Named { name, .. } => matches!(name.as_str(), "Array" | "Set"),
            _ => false,
        }
    }
    p.ty.as_ref().is_some_and(many)
}

fn relationship_arg<'a>(p: &'a StoredProp, label: &str) -> Option<&'a ExprKind> {
    p.other_attrs
        .iter()
        .find(|a| a.name.name == "Relationship")?
        .args
        .as_ref()?
        .iter()
        .find(|a| a.label.as_ref().is_some_and(|l| l.name == label))
        .map(|a| &a.value.kind)
}

/// `@Relationship(inverse: \Item.owner)` → `owner`.
fn declared_inverse(p: &StoredProp) -> Option<Str> {
    let ExprKind::KeyPath(kp) = relationship_arg(p, "inverse")? else {
        return None;
    };
    kp.components.iter().find_map(|c| match c {
        KeyPathComponent::Property(p) => Some(Str::from(p.name.as_str())),
        _ => None,
    })
}

fn delete_rule(p: &StoredProp) -> DeleteRule {
    let cascade = match relationship_arg(p, "deleteRule") {
        Some(ExprKind::ImplicitMember(m)) => m.as_str() == "cascade",
        Some(ExprKind::Member { name, .. }) => name.as_str() == "cascade",
        _ => false,
    };
    if cascade {
        DeleteRule::Cascade
    } else {
        DeleteRule::Nullify
    }
}
