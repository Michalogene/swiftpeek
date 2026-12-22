//! `Codable` (ADR-0030): decoding a JSON tree into a value of a type, and encoding a value into
//! a tree.
//!
//! The classes and containers of the API (`JSONDecoder`, `KeyedDecodingContainer`…) are written
//! in Swift in the prelude; they call the functions below. What the Swift compiler synthesizes
//! (`init(from:)`, `encode(to:)`, `CodingKeys`) is done here from the declarations.

use std::rc::Rc;

use swiftpeek_api::{ParamSpec, Ty};
use swiftpeek_syntax::Span;
use swiftpeek_syntax::ast::{ExprKind, TypeDeclKind};

use crate::call::{ArgSrc, CallArg};
use crate::decimal::Dec;
use crate::interp::{Ctx, Flow, Interp, R};
use crate::json::Layout;
use crate::program::{StoredProp, TypeDef, Wrapper};
use crate::stdlib::Args;
use crate::value::{Dict, EnumValue, List, Str, TypeRef, Value};

/// The internal functions of this module the prelude calls.
pub(crate) const BUILTINS: &[&str] = &[
    "_jsonParse",
    "_plistParse",
    "_jsonWrite",
    "_jsonObject",
    "_decodeNode",
    "_decodeMember",
    "_decodeKeyed",
    "_encodeNode",
    "_encodeKey",
    "_codingKeyString",
    "_codingKeyInt",
    "_codingKeyNamed",
    "_typeName",
];

/// Where decoding or encoding is: the keys from the root, the coder with its strategies, and
/// the call to report faults at.
struct At<'a> {
    path: Vec<Value>,
    options: Value,
    span: Span,
    ctx: &'a Ctx,
}

/// A failure, as the case of `DecodingError` it becomes.
enum Fail {
    Mismatch(String),
    Missing(Value),
    Null,
    Corrupted(String),
}

fn keys_of(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(l) => l.0.clone(),
        _ => Vec::new(),
    }
}

impl Interp {
    /// Calls one of [`BUILTINS`].
    pub(crate) fn coding_builtin(
        &mut self,
        name: &str,
        args: Args,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let mut it = args.into_iter().map(|(_, v)| v);
        let mut next = || it.next().unwrap_or(Value::Nil);
        let at = |path: &Value, options: Value| At {
            path: keys_of(path),
            options,
            span,
            ctx,
        };
        match name {
            "_jsonParse" => {
                let data = next();
                let bytes: &[u8] = match &data {
                    Value::Data(d) => d,
                    Value::Str(s) => s.as_bytes(),
                    _ => &[],
                };
                self.burn(bytes.len() / 64, ctx.file, span)?;
                match crate::json::parse(bytes) {
                    Ok(v) => Ok(v),
                    Err(e) => {
                        let at = at(&Value::Nil, Value::Nil);
                        let text = format!("The given data was not valid JSON. {}", e.message);
                        Err(self.coding_failure(&at, "Any", Fail::Corrupted(text)))
                    }
                }
            }
            "_plistParse" => {
                let data = next();
                let Value::Data(bytes) = &data else {
                    return Ok(Value::Nil);
                };
                self.burn(bytes.len() / 64, ctx.file, span)?;
                let tree = if crate::plist::is_xml(bytes) {
                    crate::plist::parse(bytes)
                } else {
                    crate::json::parse(bytes).ok()
                };
                match tree {
                    Some(v) => Ok(v),
                    None => {
                        let at = at(&Value::Nil, Value::Nil);
                        let text = "The given data was not a valid property list.".to_owned();
                        Err(self.coding_failure(&at, "Any", Fail::Corrupted(text)))
                    }
                }
            }
            "_jsonWrite" => {
                let tree = next();
                let names = keys_of(&next());
                let has = |n: &str| {
                    names
                        .iter()
                        .any(|v| matches!(v, Value::Str(s) if **s == *n))
                };
                let layout = Layout {
                    pretty: has("prettyPrinted"),
                    sorted: has("sortedKeys"),
                    plain_slashes: has("withoutEscapingSlashes"),
                };
                let text = crate::json::write(&tree, layout);
                self.check_str(text.len(), ctx.file, span)?;
                Ok(Value::data(text.as_bytes()))
            }
            "_jsonObject" => {
                let (tree, null) = (next(), next());
                Ok(untyped(&tree, &null))
            }
            "_decodeNode" => {
                let (ty, node, path, options) = (next(), next(), next(), next());
                let mut at = at(&path, options);
                let Value::Type(t) = ty else {
                    return Ok(node);
                };
                self.decode_as(&t, &node, &mut at)
            }
            "_decodeMember" => {
                let (ty, node, key, path) = (next(), next(), next(), next());
                let (options, lenient) = (next(), next());
                let mut at = at(&path, options);
                let text = self.key_string(&key, &at)?;
                let Value::Type(t) = ty else {
                    return Ok(Value::Nil);
                };
                let lenient = matches!(lenient, Value::Bool(true));
                match entry(&node, &text) {
                    None if lenient => Ok(Value::Nil),
                    None => Err(self.coding_failure(&at, t.name(), Fail::Missing(key))),
                    Some(Value::Nil) if lenient => Ok(Value::Nil),
                    Some(v) => {
                        let v = v.clone();
                        at.path.push(key);
                        self.decode_as(&t, &v, &mut at)
                    }
                }
            }
            "_decodeKeyed" => {
                let (node, path, options) = (next(), next(), next());
                let at = at(&path, options);
                self.keyed(&node, &at).map(Value::Dict)
            }
            "_encodeNode" => {
                let (v, path, options) = (next(), next(), next());
                let mut at = at(&path, options);
                self.encode_value(&v, &mut at)
            }
            "_encodeKey" => {
                let (key, path, options) = (next(), next(), next());
                let at = at(&path, options);
                let text = self.key_string(&key, &at)?;
                self.encoded_key(&text, &at).map(|s| Value::str(&s))
            }
            "_codingKeyString" => {
                let key = next();
                Ok(match &key {
                    Value::Enum(e) => match e.ty.raw_type.as_deref() {
                        Some("String") => self.raw_value(e, span)?,
                        _ => Value::Str(Rc::clone(&e.case)),
                    },
                    other => Value::str(&crate::describe::description(other)),
                })
            }
            "_codingKeyInt" => Ok(match &next() {
                Value::Enum(e) if e.ty.raw_type.as_deref() == Some("Int") => {
                    self.raw_value(e, span)?
                }
                Value::Int(i) => Value::Int(*i),
                _ => Value::Nil,
            }),
            // The key of type `Key` named by a string: `allKeys`, `init(stringValue:)`.
            "_codingKeyNamed" => {
                let (ty, text) = (next(), next());
                match ty {
                    Value::Type(t) => self.key_named(&t, text, span, ctx),
                    _ => Ok(text),
                }
            }
            "_typeName" => Ok(match &next() {
                Value::Type(t) => Value::str(&type_text(t)),
                v => Value::str(&v.type_name()),
            }),
            _ => Ok(Value::Void),
        }
    }

    /// The coding key of type `t` whose string is `text`, or `nil`.
    fn key_named(&mut self, t: &TypeRef, text: Value, span: Span, ctx: &Ctx) -> R<Value> {
        let TypeRef::User(def) = t.base() else {
            return Ok(text);
        };
        if def.kind != TypeDeclKind::Enum {
            let args = vec![CallArg::labeled("stringValue", text, span)];
            return self.construct(t, args, span, ctx, None);
        }
        self.enum_key(def, &text, span)
    }

    /// `CodingKeys(stringValue:)` of an enum.
    fn enum_key(&mut self, def: &Rc<TypeDef>, text: &Value, span: Span) -> R<Value> {
        for case in &def.cases {
            let e = EnumValue {
                ty: Rc::clone(def),
                case: Rc::clone(&case.name),
                payload: Vec::new(),
            };
            let name = match def.raw_type.as_deref() {
                Some("String") => self.raw_value(&e, span)?,
                _ => Value::Str(Rc::clone(&case.name)),
            };
            if crate::value::values_equal(&name, text) {
                return Ok(Value::Enum(Rc::new(e)));
            }
        }
        Ok(Value::Nil)
    }

    /// `T(from: decoder)`, `Keys(stringValue:)`, `Keys(intValue:)`: the initializers the Swift
    /// compiler synthesizes and no declaration has.
    pub(crate) fn synthesized_codable(
        &mut self,
        t: &TypeRef,
        args: &mut [CallArg<'_>],
        span: Span,
        ctx: &Ctx,
    ) -> R<Option<Value>> {
        let [arg] = args else {
            return Ok(None);
        };
        let label = arg.label.as_deref();
        if !matches!(label, Some("from" | "stringValue" | "intValue")) {
            return Ok(None);
        }
        let from = label == Some("from");
        let by_string = label == Some("stringValue");
        if let TypeRef::User(def) = t.base() {
            let own = def.inits.iter().any(|i| {
                matches!(i.params.as_slice(), [p] if p.label.as_deref() == label
                    && (!from || is_decoder(p)))
            });
            if own {
                return Ok(None);
            }
            if !from {
                if def.kind != TypeDeclKind::Enum || !def.conforms_to("CodingKey") {
                    return Ok(None);
                }
                let v = self.eval_arg_value(arg, ctx)?;
                if by_string {
                    return self.enum_key(def, &v, span).map(Some);
                }
                if def.raw_type.as_deref() != Some("Int") {
                    return Ok(Some(Value::Nil));
                }
                return self.enum_from_raw(def, Some(v), span).map(Some);
            }
        } else if !from {
            return Ok(None);
        }
        let Some(v) = self.decoder_argument(args, ctx)? else {
            return Ok(None);
        };
        let mut at = decoder_at(&v, span, ctx);
        let node = field(&v, "node");
        let value = match t.base() {
            TypeRef::User(def) => self.decode_synthesized(&Rc::clone(def), t, &node, &mut at)?,
            _ => self.decode_as(t, &node, &mut at)?,
        };
        Ok(Some(value))
    }

    /// The decoder of `(from: decoder)`.
    pub(crate) fn decoder_argument(
        &mut self,
        args: &mut [CallArg<'_>],
        ctx: &Ctx,
    ) -> R<Option<Value>> {
        let [arg] = args else {
            return Ok(None);
        };
        // A decoder is a parameter or the result of a call, never a literal or `.init(…)`.
        let plausible = match &arg.src {
            ArgSrc::Value(_) => true,
            ArgSrc::Expr(e) => {
                matches!(
                    e.kind,
                    ExprKind::Ident(_) | ExprKind::Call(_) | ExprKind::Try { .. }
                ) && !crate::eval::implicit_root(e)
            }
            ArgSrc::Closure(_) => false,
        };
        if arg.label.as_deref() != Some("from") || !plausible {
            return Ok(None);
        }
        let v = self.eval_arg_value(arg, ctx)?;
        Ok(is_prelude(&v, "_TreeDecoder").then_some(v))
    }

    /// `container.decode(String.self, forKey: .name)`: `.name` is a key of the container's key
    /// type, which a dynamic container knows as a value only.
    pub(crate) fn coding_key_args(
        &mut self,
        recv: &Value,
        args: &mut [CallArg<'_>],
        ctx: &Ctx,
    ) -> R<()> {
        let Value::Struct(s) = recv else {
            return Ok(());
        };
        if !matches!(
            &*s.ty.name,
            "KeyedDecodingContainer" | "KeyedEncodingContainer"
        ) {
            return Ok(());
        }
        let Value::Type(t) = field(recv, "keyType") else {
            return Ok(());
        };
        for a in args {
            let ArgSrc::Expr(e) = a.src else {
                continue;
            };
            let ExprKind::ImplicitMember(name) = &e.kind else {
                continue;
            };
            a.src = ArgSrc::Value(match t.base() {
                TypeRef::User(def) => self.eval(e, ctx, Some(&Ty::named(&def.name)))?,
                // The synthesized `CodingKeys` of a type that does not declare them.
                _ => Value::str(name.as_str()),
            });
        }
        Ok(())
    }

    /// `value.encode(to: encoder)` and `super.encode(to: encoder)` of types whose encoding is
    /// synthesized (`sup`: the class whose properties are written).
    pub(crate) fn encode_into(
        &mut self,
        v: &Value,
        sup: Option<&str>,
        args: &Args,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let Some((_, encoder)) = args.first() else {
            return Ok(Value::Void);
        };
        let mut at = At {
            path: keys_of(&field(encoder, "codingPath")),
            options: field(encoder, "options"),
            span,
            ctx,
        };
        let tree = match sup.and_then(|s| self.prog.types.get(s).cloned()) {
            Some(def) => self.encode_fields(v, &def, &mut at)?,
            None => self.encode_value(v, &mut at)?,
        };
        if !is_prelude(encoder, "_TreeEncoder") {
            return Ok(Value::Void);
        }
        let args = vec![CallArg::value(tree, span)];
        self.call_on(None, encoder.clone(), "_fill", args, span, ctx, None)
    }

    /// `super.init(from: decoder)` of a class whose decoding is synthesized: its properties
    /// decoded into the instance.
    pub(crate) fn decode_super(
        &mut self,
        sup: &Rc<TypeDef>,
        selfv: &mut Value,
        decoder: &Value,
        span: Span,
        ctx: &Ctx,
    ) -> R<()> {
        let mut at = decoder_at(decoder, span, ctx);
        let node = field(decoder, "node");
        let t = TypeRef::User(Rc::clone(sup));
        self.decode_fields(sup, &t, selfv, &node, &mut at)
    }

    // -----------------------------------------------------------------------------------------
    // Decoding
    // -----------------------------------------------------------------------------------------

    /// `node` as a value of type `t`.
    fn decode_as(&mut self, t: &TypeRef, node: &Value, at: &mut At<'_>) -> R<Value> {
        self.enter(at.ctx.file, at.span)?;
        let r = self.decode_inner(t, node, at);
        self.leave();
        r
    }

    fn decode_inner(&mut self, t: &TypeRef, node: &Value, at: &mut At<'_>) -> R<Value> {
        let name: Str = Rc::from(t.name());
        let args = t.args();
        if &*name == "Optional" {
            return match args.first() {
                _ if node.is_nil() => Ok(Value::Nil),
                Some(inner) => self.decode_as(inner, node, at),
                None => Ok(node.clone()),
            };
        }
        // `extension Color: Codable { init(from decoder: Decoder) … }`, and the project's types.
        let def = match t.base() {
            TypeRef::User(def) => Some(Rc::clone(def)),
            _ => self.prog.types.get(&name).cloned(),
        };
        if let Some(def) = &def
            && self.has_decoder_init(def)
        {
            let decoder = self.tree_decoder(node, at)?;
            let args = vec![CallArg::labeled("from", decoder, at.span)];
            return self.construct(t, args, at.span, at.ctx, None);
        }
        if let TypeRef::User(def) = t.base() {
            return self.decode_synthesized(&Rc::clone(def), t, node, at);
        }
        if node.is_nil() && &*name != "Any" {
            return Err(self.coding_failure(at, &type_text(t), Fail::Null));
        }
        self.decode_system(&name, t, node, at)
    }

    /// A standard-library or Foundation type.
    #[allow(clippy::too_many_lines)]
    fn decode_system(
        &mut self,
        name: &str,
        t: &TypeRef,
        node: &Value,
        at: &mut At<'_>,
    ) -> R<Value> {
        let args = t.args();
        let any = || TypeRef::Named(Rc::from("Any"));
        let found = node_kind(node);
        let mismatch = |want: &str| {
            Fail::Mismatch(format!(
                "Expected to decode {want} but found {found} instead."
            ))
        };
        Ok(match (name, node) {
            ("Array" | "ContiguousArray" | "Set", Value::Array(items)) => {
                let elem = args.first().cloned().unwrap_or_else(any);
                let mut out = Vec::with_capacity(items.len());
                for (i, x) in items.iter().enumerate() {
                    at.path.push(index_key(i));
                    out.push(self.decode_as(&elem, x, at)?);
                    at.path.pop();
                }
                if name == "Set" {
                    Value::Set(Rc::new(List(crate::stdlib::dedup(out))))
                } else {
                    Value::array(out)
                }
            }
            ("Array" | "ContiguousArray" | "Set", _) => {
                return Err(self.coding_failure(at, &type_text(t), mismatch("Array<Any>")));
            }
            ("Dictionary", Value::Dict(d)) => {
                let key = args.first().cloned().unwrap_or_else(any);
                let value = args.get(1).cloned().unwrap_or_else(any);
                let mut out = Dict::default();
                for (k, v) in &d.entries {
                    at.path.push(k.clone());
                    let k = self.decode_dict_key(&key, k, at)?;
                    out.insert(k, self.decode_as(&value, v, at)?);
                    at.path.pop();
                }
                Value::Dict(Rc::new(out))
            }
            // A dictionary whose keys are neither strings nor integers is a flat array.
            ("Dictionary", Value::Array(items)) => {
                let key = args.first().cloned().unwrap_or_else(any);
                let value = args.get(1).cloned().unwrap_or_else(any);
                let mut out = Dict::default();
                for pair in items.0.chunks(2) {
                    if let [k, v] = pair {
                        let k = self.decode_as(&key, k, at)?;
                        out.insert(k, self.decode_as(&value, v, at)?);
                    }
                }
                Value::Dict(Rc::new(out))
            }
            ("Dictionary", _) => {
                let fail = mismatch("Dictionary<String, Any>");
                return Err(self.coding_failure(at, &type_text(t), fail));
            }
            ("String" | "Substring" | "Character" | "LocalizedStringResource", Value::Str(_)) => {
                node.clone()
            }
            ("Bool", Value::Bool(_)) => node.clone(),
            (n, Value::Int(i)) if swiftpeek_api::is_int_name(n) => {
                if !int_fits(n, *i) {
                    let text = format!("Number {i} is not representable in Swift.");
                    return Err(self.coding_failure(at, n, Fail::Corrupted(text)));
                }
                Value::Int(*i)
            }
            (n, Value::Decimal(d)) if swiftpeek_api::is_int_name(n) => {
                let text = format!("Number {d} is not representable in Swift.");
                return Err(self.coding_failure(at, n, Fail::Corrupted(text)));
            }
            (n, Value::Int(_) | Value::Decimal(_) | Value::Double(_))
                if swiftpeek_api::is_float_name(n) =>
            {
                Value::Double(crate::ops::as_f64(node).unwrap_or(0.0))
            }
            ("Decimal", Value::Int(i)) => Value::decimal(Dec::from_int(*i)),
            ("Decimal", Value::Decimal(_)) => node.clone(),
            ("Decimal", Value::Double(d)) => Value::decimal(Dec::from_f64(*d).unwrap_or(Dec::ZERO)),
            ("Date", Value::Date(_)) | ("Data", Value::Data(_)) => node.clone(),
            ("Date", _) => return self.decode_date(node, at),
            ("Data", Value::Str(s)) => match crate::data::from_base64(s) {
                Some(bytes) => Value::data(&bytes),
                None => {
                    let text = "Encountered Data is not valid Base64.".to_owned();
                    return Err(self.coding_failure(at, name, Fail::Corrupted(text)));
                }
            },
            ("UUID", Value::Str(s)) => match crate::foundation::parse_uuid(s) {
                Some(u) => Value::Uuid(Rc::new(u)),
                None => {
                    let text = "Attempted to decode UUID from invalid UUID string.".to_owned();
                    return Err(self.coding_failure(at, name, Fail::Corrupted(text)));
                }
            },
            ("URL", Value::Str(s)) => match crate::url::from_string(s) {
                Some(u) => u,
                None => {
                    let text = "Invalid URL string.".to_owned();
                    return Err(self.coding_failure(at, name, Fail::Corrupted(text)));
                }
            },
            ("CGPoint" | "CGSize" | "CGVector", Value::Array(l)) if l.len() == 2 => {
                let n =
                    |i: usize| Value::Double(l.get(i).and_then(crate::ops::as_f64).unwrap_or(0.0));
                let (a, b) = match name {
                    "CGPoint" => ("x", "y"),
                    "CGSize" => ("width", "height"),
                    _ => ("dx", "dy"),
                };
                let args = vec![(Rc::from(a), n(0)), (Rc::from(b), n(1))];
                Value::native(name, "init", None, args)
            }
            ("Any" | "Codable" | "Decodable", _) => untyped(node, &Value::Nil),
            _ => {
                let text = type_text(t);
                let fail = mismatch(&text);
                return Err(self.coding_failure(at, &text, fail));
            }
        })
    }

    fn decode_dict_key(&mut self, t: &TypeRef, key: &Value, at: &mut At<'_>) -> R<Value> {
        let Value::Str(s) = key else {
            return Ok(key.clone());
        };
        if swiftpeek_api::is_int_name(t.name()) {
            return match s.parse::<i64>() {
                Ok(i) => Ok(Value::Int(i)),
                Err(_) => {
                    let text = "Expected Int key but found String key instead.".to_owned();
                    Err(self.coding_failure(at, t.name(), Fail::Mismatch(text)))
                }
            };
        }
        self.decode_as(t, key, at)
    }

    /// A date, by the decoder's `dateDecodingStrategy`.
    fn decode_date(&mut self, node: &Value, at: &mut At<'_>) -> R<Value> {
        let strategy = field(&at.options, "dateDecodingStrategy");
        let (case, payload) = match &strategy {
            Value::Enum(e) => (&*e.case, e.payload.first().map(|(_, v)| v.clone())),
            _ => ("deferredToDate", None),
        };
        let wrong = |want: &str| {
            let found = node_kind(node);
            Fail::Mismatch(format!(
                "Expected to decode {want} but found {found} instead."
            ))
        };
        let corrupted = |text: &str| Fail::Corrupted(text.to_owned());
        match (case, payload) {
            ("custom", Some(f)) => {
                let decoder = self.tree_decoder(node, at)?;
                self.call_func(&f, vec![decoder], at.span, at.ctx)
            }
            ("formatted", Some(f)) => {
                let Value::Str(_) = node else {
                    return Err(self.coding_failure(at, "String", wrong("String")));
                };
                let args = vec![CallArg::labeled("from", node.clone(), at.span)];
                let d = self.call_on(None, f, "date", args, at.span, at.ctx, None)?;
                if d.is_nil() {
                    let fail =
                        corrupted("Date string does not match format expected by formatter.");
                    return Err(self.coding_failure(at, "Date", fail));
                }
                Ok(d)
            }
            ("iso8601", _) => match node {
                Value::Str(s) => match crate::dates::parse_iso8601(s, false) {
                    Some(t) => Ok(Value::Date(t)),
                    None => {
                        let fail = corrupted("Expected date string to be ISO8601-formatted.");
                        Err(self.coding_failure(at, "Date", fail))
                    }
                },
                _ => Err(self.coding_failure(at, "String", wrong("String"))),
            },
            (case, _) => match crate::ops::as_f64(node) {
                Some(n) => Ok(Value::Date(match case {
                    "secondsSince1970" => n,
                    "millisecondsSince1970" => n / 1000.0,
                    _ => n + crate::foundation::REFERENCE_DATE,
                })),
                None => Err(self.coding_failure(at, "Double", wrong("Double"))),
            },
        }
    }

    /// What the compiler synthesizes for a project type.
    fn decode_synthesized(
        &mut self,
        def: &Rc<TypeDef>,
        t: &TypeRef,
        node: &Value,
        at: &mut At<'_>,
    ) -> R<Value> {
        if node.is_nil() {
            return Err(self.coding_failure(at, &def.short, Fail::Null));
        }
        if def.kind == TypeDeclKind::Enum {
            return self.decode_enum(def, t, node, at);
        }
        if def.is_protocol() {
            return Err(self.fault(
                at.ctx.file,
                at.span,
                "runtime.type-mismatch",
                format!("Protocol `{}` cannot be decoded.", def.name),
            ));
        }
        if def.conforms_to("RawRepresentable")
            && let Some(p) = def.stored.iter().find(|p| &*p.name == "rawValue")
        {
            let ty = self.stored_type(p, def, t);
            let raw = self.decode_as(&ty, node, at)?;
            let args = vec![CallArg::labeled("rawValue", raw, at.span)];
            let v = self.construct(t, args, at.span, at.ctx, None)?;
            if v.is_nil() {
                let text = format!("Cannot initialize {} from invalid raw value.", def.short);
                return Err(self.coding_failure(at, &def.short, Fail::Corrupted(text)));
            }
            return Ok(v);
        }
        let mut v = self.instantiate(def, at.span)?;
        self.decode_fields(def, t, &mut v, node, at)?;
        Ok(v)
    }

    /// Decodes the stored properties of `def` into the instance `v`.
    fn decode_fields(
        &mut self,
        def: &Rc<TypeDef>,
        t: &TypeRef,
        v: &mut Value,
        node: &Value,
        at: &mut At<'_>,
    ) -> R<()> {
        let node = Value::Dict(self.keyed(node, at)?);
        for (i, key, text) in self.coded_properties(def, at)? {
            let Some(p) = def.stored.get(i).cloned() else {
                continue;
            };
            let ty = self.stored_type(&p, def, t);
            let value = self.decode_entry(&ty, &node, &text, key, at)?;
            set_field(v, i, crate::call::wrap_initial(p.wrapper, value));
        }
        Ok(())
    }

    /// The entry `text` of `node` as a `ty`; a missing optional is `nil`.
    fn decode_entry(
        &mut self,
        ty: &TypeRef,
        node: &Value,
        text: &str,
        key: Value,
        at: &mut At<'_>,
    ) -> R<Value> {
        match entry(node, text) {
            None | Some(Value::Nil) if ty.name() == "Optional" => Ok(Value::Nil),
            None => Err(self.coding_failure(at, ty.name(), Fail::Missing(key))),
            Some(x) => {
                let x = x.clone();
                at.path.push(key);
                let v = self.decode_as(ty, &x, at)?;
                at.path.pop();
                Ok(v)
            }
        }
    }

    /// `T.CodingKeys`.
    fn coding_keys(&self, def: &TypeDef) -> Option<Rc<TypeDef>> {
        self.prog
            .types
            .get(format!("{}.CodingKeys", def.name).as_str())
            .filter(|k| k.kind == TypeDeclKind::Enum)
            .cloned()
    }

    /// The stored properties of `def` that are coded: their index, their key and its string.
    fn coded_properties(
        &mut self,
        def: &Rc<TypeDef>,
        at: &At<'_>,
    ) -> R<Vec<(usize, Value, String)>> {
        let keys = self.coding_keys(def);
        let mut out = Vec::new();
        for (i, p) in def.stored.iter().enumerate() {
            let Some(k) = &keys else {
                // `let version = 1` keeps its value.
                if !(p.is_let && p.init.is_some()) {
                    out.push((i, Value::Str(Rc::clone(&p.name)), p.name.to_string()));
                }
                continue;
            };
            if k.case(&p.name).is_none() || (p.is_let && p.init.is_some()) {
                continue;
            }
            let key = plain_case(k, &p.name);
            let text = self.key_string(&key, at)?;
            out.push((i, key, text));
        }
        Ok(out)
    }

    /// The type of a stored property, generic parameters replaced by the arguments of `t`.
    fn stored_type(&mut self, p: &Rc<StoredProp>, def: &Rc<TypeDef>, t: &TypeRef) -> TypeRef {
        let owner = self.prog.types.get(&p.owner).cloned();
        let ctx = self.type_ctx(p.file, owner.or_else(|| Some(Rc::clone(def))));
        for (g, a) in def.generics.iter().zip(t.args()) {
            ctx.scope.define(g, Value::Type(a.clone()));
        }
        if p.wrapper == Some(Wrapper::Custom)
            && let Some(attr) = &p.wrapper_attr
            && let Some(w) = self.find_user_type(&attr.name.name, &ctx)
        {
            return TypeRef::User(w);
        }
        let ty = match (p.written.clone().or_else(|| p.ty.clone()), &p.init) {
            (Some(ty), _) => ty,
            (None, Some(init)) => self.static_type(init, &ctx).unwrap_or(Ty::Any),
            (None, None) => Ty::Any,
        };
        self.resolve_type(&ty, &ctx)
    }

    fn decode_enum(
        &mut self,
        def: &Rc<TypeDef>,
        t: &TypeRef,
        node: &Value,
        at: &mut At<'_>,
    ) -> R<Value> {
        if let Some(raw) = def.raw_type.clone() {
            let v = self.decode_as(&TypeRef::Named(Rc::clone(&raw)), node, at)?;
            let e = self.enum_from_raw(def, Some(v.clone()), at.span)?;
            if e.is_nil() {
                let text = format!(
                    "Cannot initialize {} from invalid {raw} value {}",
                    def.short,
                    crate::describe::description(&v)
                );
                return Err(self.coding_failure(at, &def.short, Fail::Corrupted(text)));
            }
            return Ok(e);
        }
        let dict = self.keyed(node, at)?;
        let [(Value::Str(name), payload)] = dict.entries.as_slice() else {
            let text = format!("Expected one key, found {} instead.", dict.entries.len());
            return Err(self.coding_failure(at, &def.short, Fail::Mismatch(text)));
        };
        let key = Value::Str(Rc::clone(name));
        let case = match self.coding_keys(def) {
            Some(k) => match self.enum_key(&k, &key, at.span)? {
                Value::Enum(e) => def.case(&e.case).cloned(),
                _ => None,
            },
            None => def.case(name).cloned(),
        };
        let Some(case) = case else {
            let text = format!("Cannot initialize {} from the key {name}.", def.short);
            return Err(self.coding_failure(at, &def.short, Fail::Corrupted(text)));
        };
        at.path.push(key);
        let content = Value::Dict(self.keyed(payload, at)?);
        let ctx = self.type_ctx(case.file, Some(Rc::clone(def)));
        for (g, a) in def.generics.iter().zip(t.args()) {
            ctx.scope.define(g, Value::Type(a.clone()));
        }
        let mut values = Vec::new();
        for (i, p) in case.params.iter().flatten().enumerate() {
            let text = p.label.clone().unwrap_or_else(|| format!("_{i}"));
            let ty = self.resolve_type(&p.ty, &ctx);
            let v = self.decode_entry(&ty, &content, &text, Value::str(&text), at)?;
            values.push((p.label.as_deref().map(Rc::from), v));
        }
        at.path.pop();
        Ok(Value::Enum(Rc::new(EnumValue {
            ty: Rc::clone(def),
            case: Rc::clone(&case.name),
            payload: values,
        })))
    }

    /// The object `node` with its keys converted by the decoder's `keyDecodingStrategy`.
    fn keyed(&mut self, node: &Value, at: &At<'_>) -> R<Rc<Dict>> {
        const OBJECT: &str = "Dictionary<String, Any>";
        let d = match node {
            Value::Dict(d) => Rc::clone(d),
            Value::Nil => return Err(self.coding_failure(at, OBJECT, Fail::Null)),
            other => {
                let text = format!(
                    "Expected to decode {OBJECT} but found {} instead.",
                    node_kind(other)
                );
                return Err(self.coding_failure(at, OBJECT, Fail::Mismatch(text)));
            }
        };
        let strategy = field(&at.options, "keyDecodingStrategy");
        let Value::Enum(e) = &strategy else {
            return Ok(d);
        };
        match (&*e.case, e.payload.first()) {
            ("convertFromSnakeCase", _) => {
                let entries = d
                    .entries
                    .iter()
                    .map(|(k, v)| match k {
                        Value::Str(s) => (Value::str(&from_snake(s)), v.clone()),
                        _ => (k.clone(), v.clone()),
                    })
                    .collect();
                Ok(Rc::new(Dict { entries }))
            }
            ("custom", Some((_, f))) => {
                let mut entries = Vec::with_capacity(d.entries.len());
                for (k, v) in &d.entries {
                    let mut path = at.path.clone();
                    path.push(k.clone());
                    let path = self.key_values(&path, at)?;
                    let key = self.call_func(f, vec![path], at.span, at.ctx)?;
                    let text = self.key_string(&key, at)?;
                    entries.push((Value::str(&text), v.clone()));
                }
                Ok(Rc::new(Dict { entries }))
            }
            _ => Ok(d),
        }
    }

    /// `true` if `init(from decoder: Decoder)` is written for `def`, or inherited by a class
    /// that declares no initializer.
    pub(crate) fn has_decoder_init(&self, def: &Rc<TypeDef>) -> bool {
        let mut cur = Some(Rc::clone(def));
        while let Some(d) = cur {
            if d.inits.iter().any(|i| {
                matches!(i.params.as_slice(), [p] if p.label.as_deref() == Some("from") && is_decoder(p))
            }) {
                return true;
            }
            cur = d
                .superclass
                .as_ref()
                .filter(|_| d.inits.is_empty())
                .and_then(|s| self.prog.types.get(s).cloned());
        }
        false
    }

    /// The `Decoder` a custom `init(from:)` receives.
    fn tree_decoder(&mut self, node: &Value, at: &At<'_>) -> R<Value> {
        let path = self.key_values(&at.path, at)?;
        let args = vec![
            ("node", node.clone()),
            ("codingPath", path),
            ("options", at.options.clone()),
        ];
        self.prelude_value("_TreeDecoder", args, at.span, at.ctx)
    }

    /// The `Encoder` a custom `encode(to:)` receives.
    fn tree_encoder(&mut self, at: &At<'_>) -> R<Value> {
        let path = self.key_values(&at.path, at)?;
        let args = vec![("codingPath", path), ("options", at.options.clone())];
        self.prelude_value("_TreeEncoder", args, at.span, at.ctx)
    }

    /// A value of the prelude type `name`.
    pub(crate) fn prelude_value(
        &mut self,
        name: &str,
        args: Vec<(&str, Value)>,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let Some(def) = self.prog.types.get(name).cloned() else {
            return Ok(Value::Nil);
        };
        let args = args
            .into_iter()
            .map(|(l, v)| match l {
                "" => CallArg::value(v, span),
                l => CallArg::labeled(l, v, span),
            })
            .collect();
        self.construct_user(&def, args, span, ctx)
    }

    /// The path as `[CodingKey]`.
    fn key_values(&mut self, path: &[Value], at: &At<'_>) -> R<Value> {
        let mut out = Vec::with_capacity(path.len());
        for k in path {
            let text = match k {
                Value::Str(_) => k.clone(),
                Value::Int(i) => Value::str(&format!("Index {i}")),
                _ => {
                    out.push(k.clone());
                    continue;
                }
            };
            let int = if matches!(k, Value::Int(_)) {
                k.clone()
            } else {
                Value::Nil
            };
            let args = vec![("stringValue", text), ("intValue", int)];
            out.push(self.prelude_value("_AnyKey", args, at.span, at.ctx)?);
        }
        Ok(Value::array(out))
    }

    /// `key.stringValue`.
    fn key_string(&mut self, key: &Value, at: &At<'_>) -> R<String> {
        let v = match key {
            Value::Str(_) | Value::Int(_) => key.clone(),
            _ => self.get_member(key, "stringValue", at.span, at.ctx, None)?,
        };
        Ok(crate::describe::description(&v))
    }

    /// A thrown `DecodingError`, or the fault met while building it.
    fn coding_failure(&mut self, at: &At<'_>, ty: &str, fail: Fail) -> Flow {
        match self.decoding_error(at, ty, fail) {
            Ok(v) => Flow::Throw(v),
            Err(e) => e,
        }
    }

    fn decoding_error(&mut self, at: &At<'_>, ty: &str, fail: Fail) -> R<Value> {
        let (kind, key, text) = match fail {
            Fail::Mismatch(t) => ("typeMismatch", Value::Nil, t),
            Fail::Corrupted(t) => ("dataCorrupted", Value::Nil, t),
            Fail::Null => {
                let text = format!("Cannot get value of type {ty} -- found null value instead");
                ("valueNotFound", Value::Nil, text)
            }
            Fail::Missing(k) => {
                let name = self.key_string(&k, at)?;
                let text = format!("No value associated with key \"{name}\".");
                let k = match self.key_values(std::slice::from_ref(&k), at)? {
                    Value::Array(l) => l.first().cloned().unwrap_or(Value::Nil),
                    _ => Value::Nil,
                };
                ("keyNotFound", k, text)
            }
        };
        let path = self.key_values(&at.path, at)?;
        let args = vec![
            Value::str(kind),
            Value::Type(TypeRef::Named(Rc::from(ty))),
            key,
            path,
            Value::str(&text),
        ];
        self.prelude_call("_decodingFailure", args, at.span, at.ctx)
    }

    /// Calls the prelude function `name`.
    pub(crate) fn prelude_call(
        &mut self,
        name: &str,
        args: Vec<Value>,
        span: Span,
        ctx: &Ctx,
    ) -> R<Value> {
        let Some(defs) = self.prog.funcs.get(name).cloned() else {
            return Ok(Value::Nil);
        };
        let f = Value::Func(Rc::new(crate::value::Func::User {
            defs: Rc::from(defs.into_boxed_slice()),
            recv: None,
            env: None,
        }));
        self.call_func(&f, args, span, ctx)
    }

    // -----------------------------------------------------------------------------------------
    // Encoding
    // -----------------------------------------------------------------------------------------

    /// The JSON tree of `v`.
    fn encode_value(&mut self, v: &Value, at: &mut At<'_>) -> R<Value> {
        self.enter(at.ctx.file, at.span)?;
        let r = self.encode_inner(v, at);
        self.leave();
        r
    }

    fn encode_inner(&mut self, v: &Value, at: &mut At<'_>) -> R<Value> {
        let custom = match v {
            Value::Struct(s) => self.find_instance(&s.ty, "encode").is_some(),
            Value::Object(o) => self.find_instance(&o.ty, "encode").is_some(),
            Value::Enum(e) => self.find_instance(&e.ty, "encode").is_some(),
            Value::Native(_) => self.extension_members(v, "encode").is_some(),
            _ => false,
        };
        if custom {
            let encoder = self.tree_encoder(at)?;
            let args = vec![CallArg::labeled("to", encoder.clone(), at.span)];
            self.call_on(None, v.clone(), "encode", args, at.span, at.ctx, None)?;
            return Ok(boxed(&field(&encoder, "box"), 0));
        }
        Ok(match v {
            Value::Object(o) if &*o.ty.name == "NSNull" => Value::Nil,
            Value::Array(l) | Value::Set(l) => {
                let mut out = Vec::with_capacity(l.len());
                for (i, x) in l.iter().enumerate() {
                    at.path.push(index_key(i));
                    out.push(self.encode_value(x, at)?);
                    at.path.pop();
                }
                Value::array(out)
            }
            Value::Dict(d) => {
                let plain = d
                    .entries
                    .iter()
                    .all(|(k, _)| matches!(k, Value::Str(_) | Value::Int(_)));
                let mut entries = Vec::with_capacity(d.entries.len());
                let mut flat = Vec::new();
                for (k, x) in &d.entries {
                    at.path.push(k.clone());
                    let x = self.encode_value(x, at)?;
                    at.path.pop();
                    if plain {
                        entries.push((Value::str(&crate::describe::description(k)), x));
                    } else {
                        flat.push(self.encode_value(k, at)?);
                        flat.push(x);
                    }
                }
                if plain {
                    Value::Dict(Rc::new(Dict { entries }))
                } else {
                    Value::array(flat)
                }
            }
            Value::Date(t) => return self.encode_date(*t, at),
            Value::Data(d) => Value::str(&crate::data::to_base64(d)),
            Value::Uuid(u) => Value::str(&crate::foundation::uuid_string(**u)),
            Value::Enum(e) => return self.encode_enum(e, at),
            Value::Struct(s) => return self.encode_fields(v, &Rc::clone(&s.ty), at),
            Value::Object(o) => return self.encode_fields(v, &Rc::clone(&o.ty), at),
            Value::Native(n) => match &*n.ty {
                "CGPoint" | "CGSize" | "CGVector" => {
                    Value::array(n.args.iter().map(|(_, v)| v.clone()).collect())
                }
                _ => Value::str(&crate::describe::description(v)),
            },
            Value::Double(d) if !d.is_finite() => {
                let args = vec![v.clone(), self.key_values(&at.path, at)?];
                let e = self.prelude_call("_encodingFailure", args, at.span, at.ctx)?;
                return Err(Flow::Throw(e));
            }
            _ => v.clone(),
        })
    }

    fn encode_date(&mut self, t: f64, at: &mut At<'_>) -> R<Value> {
        let strategy = field(&at.options, "dateEncodingStrategy");
        let (case, payload) = match &strategy {
            Value::Enum(e) => (&*e.case, e.payload.first().map(|(_, v)| v.clone())),
            _ => ("deferredToDate", None),
        };
        Ok(match (case, payload) {
            ("formatted", Some(f)) => {
                let args = vec![CallArg::labeled("from", Value::Date(t), at.span)];
                self.call_on(None, f, "string", args, at.span, at.ctx, None)?
            }
            ("custom", Some(f)) => {
                let encoder = self.tree_encoder(at)?;
                let args = vec![Value::Date(t), encoder.clone()];
                self.call_func(&f, args, at.span, at.ctx)?;
                boxed(&field(&encoder, "box"), 0)
            }
            ("iso8601", _) => Value::str(&crate::foundation::iso8601(t)),
            ("secondsSince1970", _) => Value::Double(t),
            ("millisecondsSince1970", _) => Value::Double(t * 1000.0),
            _ => Value::Double(t - crate::foundation::REFERENCE_DATE),
        })
    }

    fn encode_enum(&mut self, e: &Rc<EnumValue>, at: &mut At<'_>) -> R<Value> {
        if e.ty.raw_type.is_some() {
            return self.raw_value(e, at.span);
        }
        let mut entries = Vec::new();
        for (i, (label, v)) in e.payload.iter().enumerate() {
            if v.is_nil() {
                continue;
            }
            let name = label
                .as_deref()
                .map_or_else(|| format!("_{i}"), str::to_owned);
            let name = self.encoded_key(&name, at)?;
            entries.push((Value::str(&name), self.encode_value(v, at)?));
        }
        let name = match self.coding_keys(&e.ty) {
            Some(k) if k.case(&e.case).is_some() => {
                self.key_string(&plain_case(&k, &e.case), at)?
            }
            _ => e.case.to_string(),
        };
        let name = self.encoded_key(&name, at)?;
        let entries = vec![(Value::str(&name), Value::Dict(Rc::new(Dict { entries })))];
        Ok(Value::Dict(Rc::new(Dict { entries })))
    }

    fn encode_fields(&mut self, v: &Value, def: &Rc<TypeDef>, at: &mut At<'_>) -> R<Value> {
        if def.conforms_to("RawRepresentable") && def.field_index("rawValue").is_some() {
            return self.encode_value(&field(v, "rawValue"), at);
        }
        let mut entries = Vec::new();
        for (i, key, text) in self.coded_properties(def, at)? {
            let Some(p) = def.stored.get(i) else {
                continue;
            };
            let value = match p.wrapper {
                Some(w) if w != Wrapper::Custom => {
                    self.get_member(v, &p.name, at.span, at.ctx, None)?
                }
                _ => field(v, &p.name),
            };
            if value.is_nil() {
                continue;
            }
            at.path.push(key);
            let x = self.encode_value(&value, at)?;
            at.path.pop();
            entries.push((Value::str(&self.encoded_key(&text, at)?), x));
        }
        Ok(Value::Dict(Rc::new(Dict { entries })))
    }

    /// A key converted by the encoder's `keyEncodingStrategy`.
    fn encoded_key(&mut self, key: &str, at: &At<'_>) -> R<String> {
        let strategy = field(&at.options, "keyEncodingStrategy");
        let Value::Enum(e) = &strategy else {
            return Ok(key.to_owned());
        };
        match (&*e.case, e.payload.first()) {
            ("convertToSnakeCase", _) => Ok(to_snake(key)),
            ("custom", Some((_, f))) => {
                let mut path = at.path.clone();
                path.push(Value::str(key));
                let path = self.key_values(&path, at)?;
                let key = self.call_func(f, vec![path], at.span, at.ctx)?;
                self.key_string(&key, at)
            }
            _ => Ok(key.to_owned()),
        }
    }
}

fn decoder_at<'a>(decoder: &Value, span: Span, ctx: &'a Ctx) -> At<'a> {
    At {
        path: keys_of(&field(decoder, "codingPath")),
        options: field(decoder, "options"),
        span,
        ctx,
    }
}

/// `true` for a value of the prelude type `name`.
fn is_prelude(v: &Value, name: &str) -> bool {
    match v {
        Value::Struct(s) => &*s.ty.name == name,
        Value::Object(o) => &*o.ty.name == name,
        _ => false,
    }
}

fn index_key(i: usize) -> Value {
    Value::Int(i64::try_from(i).unwrap_or(i64::MAX))
}

fn plain_case(def: &Rc<TypeDef>, case: &Str) -> Value {
    Value::Enum(Rc::new(EnumValue {
        ty: Rc::clone(def),
        case: Rc::clone(case),
        payload: Vec::new(),
    }))
}

/// `init(from decoder: Decoder)`, not `init(from dto: ItemDTO)`.
fn is_decoder(p: &ParamSpec) -> bool {
    match p.ty.name() {
        Some(n) => n == "Decoder" || n.ends_with(".Decoder"),
        None => p.name == "decoder",
    }
}

/// A stored property of a struct or object, without its accessors.
pub(crate) fn field(v: &Value, name: &str) -> Value {
    match v {
        Value::Struct(s) => {
            s.ty.field_index(name)
                .and_then(|i| s.fields.get(i).cloned())
        }
        Value::Object(o) => {
            o.ty.field_index(name)
                .and_then(|i| o.fields.try_borrow().ok().and_then(|f| f.get(i).cloned()))
        }
        _ => None,
    }
    .unwrap_or(Value::Nil)
}

fn set_field(v: &mut Value, i: usize, value: Value) {
    match v {
        Value::Struct(s) => {
            if let Some(slot) = Rc::make_mut(s).fields.get_mut(i) {
                *slot = value;
            }
        }
        Value::Object(o) => {
            if let Ok(mut f) = o.fields.try_borrow_mut()
                && let Some(slot) = f.get_mut(i)
            {
                *slot = value;
            }
        }
        _ => {}
    }
}

/// The last entry of an object named `key`.
fn entry<'a>(node: &'a Value, key: &str) -> Option<&'a Value> {
    let Value::Dict(d) = node else {
        return None;
    };
    d.entries
        .iter()
        .rev()
        .find(|(k, _)| matches!(k, Value::Str(s) if **s == *key))
        .map(|(_, v)| v)
}

/// What a container written by `encode(to:)` holds: an `_EncodingBox` as a tree.
fn boxed(b: &Value, depth: usize) -> Value {
    let Value::Object(o) = b else {
        return b.clone();
    };
    if &*o.ty.name != "_EncodingBox" || depth > crate::json::MAX_DEPTH {
        return Value::Nil;
    }
    let list =
        |v: &Value| -> Vec<Value> { keys_of(v).iter().map(|x| boxed(x, depth + 1)).collect() };
    let values = list(&field(b, "values"));
    match &field(b, "kind") {
        Value::Str(k) if **k == *"object" => {
            let mut d = Dict::default();
            for (k, v) in list(&field(b, "keys")).into_iter().zip(values) {
                d.insert(k, v);
            }
            Value::Dict(Rc::new(d))
        }
        Value::Str(k) if **k == *"array" => Value::array(values),
        _ => values.into_iter().next_back().unwrap_or(Value::Nil),
    }
}

/// A tree as `JSONSerialization` gives it: fractions are `Double`s.
fn untyped(v: &Value, null: &Value) -> Value {
    match v {
        Value::Nil => null.clone(),
        Value::Decimal(d) => Value::Double(d.to_f64()),
        Value::Array(l) => Value::array(l.iter().map(|v| untyped(v, null)).collect()),
        Value::Dict(d) => Value::Dict(Rc::new(Dict {
            entries: d
                .entries
                .iter()
                .map(|(k, v)| (k.clone(), untyped(v, null)))
                .collect(),
        })),
        _ => v.clone(),
    }
}

fn node_kind(v: &Value) -> &'static str {
    match v {
        Value::Nil => "null",
        Value::Bool(_) => "bool",
        Value::Int(_) | Value::Decimal(_) | Value::Double(_) => "number",
        Value::Str(_) => "a string",
        Value::Array(_) => "an array",
        _ => "a dictionary",
    }
}

fn int_fits(name: &str, i: i64) -> bool {
    match name {
        "Int8" => i8::try_from(i).is_ok(),
        "Int16" => i16::try_from(i).is_ok(),
        "Int32" => i32::try_from(i).is_ok(),
        "UInt8" => u8::try_from(i).is_ok(),
        "UInt16" => u16::try_from(i).is_ok(),
        "UInt32" => u32::try_from(i).is_ok(),
        "UInt" | "UInt64" => i >= 0,
        _ => true,
    }
}

/// `Array<Product>`, `Optional<Int>`: a type as Swift prints it.
pub(crate) fn type_text(t: &TypeRef) -> String {
    let name = match t.base() {
        TypeRef::User(def) => def.short.to_string(),
        other => other.name().to_owned(),
    };
    if t.args().is_empty() {
        return name;
    }
    let args: Vec<String> = t.args().iter().map(type_text).collect();
    format!("{name}<{}>", args.join(", "))
}

/// `image_url` → `imageUrl` (leading and trailing underscores stay).
fn from_snake(key: &str) -> String {
    let core = key.trim_matches('_');
    if core.is_empty() || !core.contains('_') {
        return key.to_owned();
    }
    let lead = key.len() - key.trim_start_matches('_').len();
    let trail = key.len() - key.trim_end_matches('_').len();
    let mut out = "_".repeat(lead);
    for (i, word) in core.split('_').filter(|w| !w.is_empty()).enumerate() {
        let lower = word.to_lowercase();
        let mut chars = lower.chars();
        match chars.next() {
            Some(c) if i > 0 => {
                out.extend(c.to_uppercase());
                out.push_str(chars.as_str());
            }
            _ => out.push_str(&lower),
        }
    }
    out.push_str(&"_".repeat(trail));
    out
}

/// `imageURL` → `image_url`, `myURLProperty` → `my_url_property`.
fn to_snake(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    let mut out = String::with_capacity(key.len() + 4);
    for (i, c) in chars.iter().enumerate() {
        let before = i.checked_sub(1).and_then(|j| chars.get(j));
        let after_lower = before.is_some_and(|p| !p.is_uppercase() && *p != '_');
        let before_lower = before.is_some_and(|p| p.is_uppercase())
            && chars.get(i + 1).is_some_and(|n| n.is_lowercase());
        if c.is_uppercase() && (after_lower || before_lower) {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snake_case() {
        for (snake, camel) in [
            ("image_url", "imageUrl"),
            ("id", "id"),
            ("_private_key", "_privateKey"),
            ("rating_count_", "ratingCount_"),
            ("alreadyCamel", "alreadyCamel"),
            ("__", "__"),
        ] {
            assert_eq!(from_snake(snake), camel);
        }
        for (camel, snake) in [
            ("imageURL", "image_url"),
            ("myURLProperty", "my_url_property"),
            ("id", "id"),
            ("ratingCount", "rating_count"),
        ] {
            assert_eq!(to_snake(camel), snake);
        }
    }
}
