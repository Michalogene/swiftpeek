//! A deterministic text dump of an evaluated view: user views are expanded through their
//! `body`, registry views show their arguments, children and modifier chains, `ForEach` and
//! `List` rows are evaluated. It is the interpreter's test oracle until the view tree of
//! Stage 4 exists.

use std::fmt::Write as _;
use std::rc::Rc;

use swiftpeek_syntax::Span;

use crate::interp::{Ctx, Interp};
use crate::native::is_view;
use crate::program::Wrapper;
use crate::value::{BindingValue, Func, NativeValue, PathComp, Value};

/// Maximum nesting of the dump.
const MAX_TREE_DEPTH: usize = 96;
/// Maximum number of lines of the dump.
const MAX_LINES: usize = 20_000;
/// Maximum rows rendered for one `ForEach` / `List`.
const MAX_ROWS: usize = 200;

struct Dump {
    out: String,
    lines: usize,
    truncated: bool,
}

impl Dump {
    fn line(&mut self, indent: usize, text: &str) -> bool {
        if self.lines >= MAX_LINES {
            if !self.truncated {
                self.out.push_str("… (truncated)\n");
                self.truncated = true;
            }
            return false;
        }
        for _ in 0..indent {
            self.out.push_str("  ");
        }
        self.out.push_str(text);
        self.out.push('\n');
        self.lines += 1;
        true
    }
}

impl Interp {
    /// Renders `v` (a view) as an indented text tree.
    pub fn render_tree(&mut self, v: &Value) -> String {
        let mut d = Dump {
            out: String::new(),
            lines: 0,
            truncated: false,
        };
        self.node(v, 0, &mut d);
        d.out
    }

    fn tree_ctx(&self) -> Ctx {
        self.file_ctx(0)
    }

    fn node(&mut self, v: &Value, indent: usize, d: &mut Dump) {
        if indent > MAX_TREE_DEPTH {
            d.line(indent, "… (too deep)");
            return;
        }
        if d.truncated {
            return;
        }
        if let Some(v) = self.applied_modifiers(v) {
            return self.node(&v, indent, d);
        }
        match v {
            Value::Native(n) => self.native_node(v, n, indent, d),
            Value::Struct(_) | Value::Object(_) | Value::Enum(_) if is_view(self, v) => {
                self.user_view(v, indent, d)
            }
            Value::Func(f) => {
                if let Func::Closure(c) = &**f
                    && c.code.params.as_ref().is_none_or(Vec::is_empty)
                {
                    let r = self.run_lazy(v);
                    self.node(&r, indent, d);
                } else {
                    d.line(indent, "{ … }");
                }
            }
            Value::Opaque(o) => {
                d.line(indent, &format!("Placeholder({:?})", o.reason));
            }
            Value::Void => {
                d.line(indent, "EmptyView");
            }
            other => {
                let t = self.value_text(other, 0);
                d.line(indent, &t);
            }
        }
    }

    /// `v` with the innermost `.modifier(M())` of its chain replaced by the modifier's
    /// `body(content:)`, if there is one.
    fn applied_modifiers(&mut self, v: &Value) -> Option<Value> {
        let Value::Native(n) = v else { return None };
        let recv = n.recv.as_ref()?;
        if let Some(recv) = self.applied_modifiers(recv) {
            let mut outer = (**n).clone();
            outer.recv = Some(recv);
            return Some(Value::Native(Rc::new(outer)));
        }
        match (&*n.member, n.args.first()) {
            ("modifier", Some((_, m @ Value::Struct(_)))) => {
                Some(self.call_method(m, "body", vec![("content", recv.clone())]))
            }
            _ => None,
        }
    }

    /// Calls a lazily stored builder closure (modifier content, row content).
    fn run_lazy(&mut self, f: &Value) -> Value {
        let ctx = self.tree_ctx();
        let span = Span::default();
        let r = self.call_func(f, Vec::new(), span, &ctx);
        self.settle(r, 0, span)
    }

    fn user_view(&mut self, v: &Value, indent: usize, d: &mut Dump) {
        let (def, fields) = match v {
            Value::Struct(s) => (Rc::clone(&s.ty), s.fields.clone()),
            Value::Object(o) => (
                Rc::clone(&o.ty),
                o.fields.try_borrow().map(|f| f.clone()).unwrap_or_default(),
            ),
            Value::Enum(e) => (Rc::clone(&e.ty), Vec::new()),
            _ => return,
        };
        let mut header = crate::program::display_name(&def.name).into_owned();
        let mut shown = Vec::new();
        for (p, f) in def.stored.iter().zip(&fields) {
            if matches!(
                p.wrapper,
                Some(Wrapper::Environment | Wrapper::EnvironmentObject)
            ) || matches!(f, Value::Func(_))
                // `@ViewBuilder var content: Content`: the view is in the body.
                || p.builder
            {
                continue;
            }
            let value = match (p.wrapper, f) {
                (Some(w), Value::Binding(_)) if w.is_cell() => {
                    let ctx = self.tree_ctx();
                    let r = self.binding_get(f, ctx.file, Span::default());
                    self.settle(r, 0, Span::default())
                }
                _ => f.clone(),
            };
            let prefix = match p.wrapper {
                Some(Wrapper::State) => "@State ",
                Some(Wrapper::Binding) => "@Binding ",
                _ => "",
            };
            shown.push(format!(
                "{prefix}{}: {}",
                p.name,
                self.value_text(&value, 0)
            ));
        }
        if !shown.is_empty() {
            let _ = write!(header, "({})", shown.join(", "));
        }
        if !d.line(indent, &header) {
            return;
        }
        let ctx = self.tree_ctx();
        let span = def.span;
        let r = self.get_member(v, "body", span, &ctx, None);
        let body = self.settle(r, def.file, span);
        self.node(&body, indent + 1, d);
    }

    fn native_node(&mut self, v: &Value, n: &NativeValue, indent: usize, d: &mut Dump) {
        // `Text + Text`: a concatenation node with both operands.
        if &*n.ty == "Text"
            && &*n.member == "+"
            && let (Some(lhs), Some(rhs)) = (n.recv.as_ref(), n.arg("rhs"))
        {
            let (lhs, rhs) = (lhs.clone(), rhs.clone());
            if d.line(indent, "Text +") {
                self.node(&lhs, indent + 1, d);
                self.node(&rhs, indent + 1, d);
            }
            return;
        }
        // A modifier chain: render the base view, then the modifiers in source order.
        // A placeholder (`Opaque`) can be the base of a chain (`Map { … }.frame(height: 220)`).
        let view_base = |r: &&Value| r.is_opaque() || is_view(self, r);
        if let Some(base) = n.recv.as_ref().filter(view_base) {
            let mut chain: Vec<&NativeValue> = vec![n];
            let mut cur = base;
            while let Value::Native(m) = cur
                && let Some(r) = m.recv.as_ref().filter(view_base)
            {
                chain.push(m);
                cur = r;
            }
            let base = cur.clone();
            self.node(&base, indent, d);
            for m in chain.iter().rev() {
                self.modifier(m, indent + 1, d);
            }
            return;
        }
        match (&*n.ty, &*n.member) {
            ("TupleView", _) | ("_ConditionalContent", _) => {
                for child in children_of(n) {
                    self.node(&child, indent, d);
                }
            }
            ("ForEach", "array") => {
                let kids = children_of(n);
                if d.line(indent, &format!("ForEach({} items)", kids.len())) {
                    for child in kids {
                        self.node(&child, indent + 1, d);
                    }
                }
            }
            _ if is_view(self, v) && n.member.as_ref() == "init" => self.view_init(n, indent, d),
            _ => {
                let t = self.value_text(v, 0);
                d.line(indent, &t);
            }
        }
    }

    fn view_init(&mut self, n: &NativeValue, indent: usize, d: &mut Dump) {
        let mut plain = Vec::new();
        let mut views: Vec<(String, Value)> = Vec::new();
        let mut rows: Option<Value> = None;
        let data = n.arg("data").cloned();
        for (name, a) in &n.args {
            let is_row_closure = matches!(a, Value::Func(f) if matches!(&**f, Func::Closure(c) if c.code.params.as_ref().is_some_and(|p| !p.is_empty()) || c.builder && data.is_some()));
            if data.is_some()
                && (is_row_closure
                    || matches!(&**name, "content" | "rowContent") && matches!(a, Value::Func(_)))
            {
                rows = Some(a.clone());
            } else if is_view(self, a)
                || matches!(a, Value::Opaque(_)) && matches!(&**name, "content" | "label")
            {
                views.push((name.to_string(), a.clone()));
            } else if let Value::Func(f) = a
                && let Func::Closure(c) = &**f
                && c.builder
            {
                views.push((name.to_string(), a.clone()));
            } else {
                let label = self.display_label(&n.ty, "init", name);
                let text = self.value_text(a, 0);
                plain.push(match label {
                    Some(l) => format!("{l}: {text}"),
                    None => text,
                });
            }
        }
        // `ScrollViewReader { proxy in … }`: the content takes a proxy (whose `scrollTo` does
        // nothing at evaluation time). `GeometryReader` needs layout sizes (Stage 4).
        if &*n.ty == "ScrollViewReader" {
            for (_, v) in &mut views {
                if let Value::Func(f) = v
                    && let Func::Closure(c) = &**f
                    && c.code.params.as_ref().is_some_and(|p| p.len() == 1)
                {
                    let proxy = Value::native("ScrollViewProxy", "init", None, Vec::new());
                    let ctx = self.tree_ctx();
                    let f = v.clone();
                    let r = self.call_func(&f, vec![proxy], Span::default(), &ctx);
                    *v = self.settle(r, 0, Span::default());
                }
            }
        }
        let header = if plain.is_empty() {
            n.ty.to_string()
        } else {
            format!("{}({})", n.ty, plain.join(", "))
        };
        if !d.line(indent, &header) {
            return;
        }
        for (name, child) in views {
            if matches!(name.as_str(), "content") {
                self.node(&child, indent + 1, d);
            } else if d.line(indent + 1, &format!("{name}:")) {
                self.node(&child, indent + 2, d);
            }
        }
        if let (Some(f), Some(data)) = (rows, data) {
            self.rows(&data, &f, indent + 1, d);
        }
    }

    /// Evaluates the rows of a `ForEach` / `List`.
    fn rows(&mut self, data: &Value, f: &Value, indent: usize, d: &mut Dump) {
        let ctx = self.tree_ctx();
        let span = Span::default();
        let items: Vec<Value> = match data {
            Value::Binding(b) => {
                let r = self.binding_get(data, 0, span);
                let current = self.settle(r, 0, span);
                let count = match &current {
                    Value::Array(l) => l.len(),
                    _ => 0,
                };
                (0..count)
                    .map(|i| {
                        Value::Binding(Rc::new(BindingValue::Project {
                            base: Rc::clone(b),
                            path: vec![PathComp::Index(Value::Int(i64::try_from(i).unwrap_or(0)))],
                        }))
                    })
                    .collect()
            }
            other => {
                let r = crate::stdlib::elements(self, other, span, &ctx);
                match r {
                    Ok(v) => v,
                    Err(e) => {
                        let p = self.settle(Err(e), 0, span);
                        self.node(&p, indent, d);
                        return;
                    }
                }
            }
        };
        let total = items.len();
        for item in items.into_iter().take(MAX_ROWS) {
            let r = self.call_func(f, vec![item], span, &ctx);
            let row = self.settle(r, 0, span);
            self.node(&row, indent, d);
            if d.truncated {
                return;
            }
        }
        if total > MAX_ROWS {
            d.line(indent, &format!("… {} more rows", total - MAX_ROWS));
        }
    }

    fn modifier(&mut self, m: &NativeValue, indent: usize, d: &mut Dump) {
        let mut plain = Vec::new();
        let mut views = Vec::new();
        for (name, a) in &m.args {
            let lazy_builder = matches!(a, Value::Func(f) if matches!(&**f, Func::Closure(c) if c.builder && c.code.params.as_ref().is_none_or(Vec::is_empty)));
            if is_view(self, a)
                && !matches!(a, Value::Native(n) if n.recv.is_none() && n.member.as_ref() != "init")
                || lazy_builder
            {
                views.push((name.to_string(), a.clone()));
            } else {
                let label = self.display_label(&m.ty, &m.member, name);
                let text = self.value_text(a, 0);
                plain.push(match label {
                    Some(l) => format!("{l}: {text}"),
                    None => text,
                });
            }
        }
        if !d.line(indent, &format!(".{}({})", m.member, plain.join(", "))) {
            return;
        }
        for (name, child) in views {
            if d.line(indent + 1, &format!("{name}:")) {
                self.node(&child, indent + 2, d);
            }
        }
    }

    /// The call-site label of parameter `name` of `ty.member` (`None` for `_`).
    fn display_label(&self, ty: &str, member: &str, name: &str) -> Option<String> {
        let specs: Vec<&swiftpeek_api::FuncSpec> = if member == "init" {
            self.api.inits(ty).iter().collect()
        } else {
            let mut v: Vec<&swiftpeek_api::FuncSpec> = self.api.methods(ty, member);
            if v.is_empty() {
                v = self.api.methods("View", member);
            }
            v
        };
        for s in specs {
            if let Some(p) = s.params.iter().find(|p| p.name == name) {
                return p.label.clone();
            }
        }
        Some(name.to_owned())
    }

    /// A one-line rendering of a value used as an argument.
    pub(crate) fn value_text(&mut self, v: &Value, depth: usize) -> String {
        if depth > 8 {
            return "…".to_owned();
        }
        match v {
            Value::Str(s) => format!("{:?}", &**s),
            Value::Nil => "nil".to_owned(),
            Value::Void => "()".to_owned(),
            Value::Func(f) => match &**f {
                Func::Case { case, .. } => format!(".{case}"),
                _ => "{ … }".to_owned(),
            },
            Value::Opaque(o) => format!("<placeholder: {}>", o.reason),
            Value::Native(n) => {
                let args: Vec<String> = n
                    .args
                    .iter()
                    .map(|(name, a)| {
                        let text = self.value_text(a, depth + 1);
                        match self.display_label(&n.ty, &n.member, name) {
                            Some(l) => format!("{l}: {text}"),
                            None => text,
                        }
                    })
                    .collect();
                let call = if args.is_empty() && n.member.as_ref() != "init" {
                    String::new()
                } else {
                    format!("({})", args.join(", "))
                };
                match &n.recv {
                    Some(r) => format!("{}.{}{call}", self.value_text(r, depth + 1), n.member),
                    None if n.member.as_ref() == "init" => format!("{}{call}", n.ty),
                    None => format!("{}.{}{call}", n.ty, n.member),
                }
            }
            Value::Binding(b) => {
                let inner = match &**b {
                    BindingValue::Constant(c) => {
                        format!("constant {}", self.value_text(c, depth + 1))
                    }
                    _ => {
                        let r = self.binding_get(v, 0, Span::default());
                        let cur = self.settle(r, 0, Span::default());
                        self.value_text(&cur, depth + 1)
                    }
                };
                format!("Binding({inner})")
            }
            Value::Array(l) | Value::Set(l) => {
                let items: Vec<String> = l
                    .iter()
                    .take(20)
                    .map(|x| self.value_text(x, depth + 1))
                    .collect();
                let more = if l.len() > 20 { ", …" } else { "" };
                format!("[{}{more}]", items.join(", "))
            }
            Value::Tuple(t) => {
                let items: Vec<String> =
                    t.0.iter()
                        .map(|(l, x)| {
                            let text = self.value_text(x, depth + 1);
                            match l {
                                Some(l) => format!("{l}: {text}"),
                                None => text,
                            }
                        })
                        .collect();
                format!("({})", items.join(", "))
            }
            Value::Enum(e) if e.payload.is_empty() => format!(".{}", e.case),
            Value::Object(o) => format!("{}#{}", o.ty.name, o.id),
            Value::Struct(s) if s.ty.is_view => s.ty.name.to_string(),
            other => crate::describe::description(other),
        }
    }
}

fn children_of(n: &NativeValue) -> Vec<Value> {
    match (n.arg("children"), n.arg("content")) {
        (Some(Value::Array(l)), _) => l.0.clone(),
        (_, Some(c)) => vec![c.clone()],
        _ => Vec::new(),
    }
}
