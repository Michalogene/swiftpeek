//! The Swift standard library subset UI code uses: global functions, initializers and methods
//! of `Int`, `Double`, `Bool`, `String`, `Array`, `Set`, `Dictionary` and ranges.
//!
//! Builtin methods are identified by `"Kind.name"` strings ([`method_name`]) and implemented in
//! [`call`] (non-mutating) and [`call_mut`] (mutating, applied in place through a place).
//! `String.Index` is modelled as an `Int` character offset.

use std::cmp::Ordering;
use std::rc::Rc;

use swiftpeek_api::Ty;
use swiftpeek_syntax::Span;

use crate::call::{ArgSrc, CallArg};
use crate::decimal::Dec;
use crate::interp::{Ctx, Flow, Interp, R};
use crate::ops::{as_f64, range_contains, to_f64};
use crate::value::{BindingValue, Dict, List, RangeValue, Str, TypeRef, Value};

/// Evaluated arguments with their labels.
pub(crate) type Args = Vec<(Option<Str>, Value)>;

const GLOBALS: &[&str] = &[
    "print",
    "debugPrint",
    "dump",
    "min",
    "max",
    "abs",
    "zip",
    "stride",
    "fatalError",
    "precondition",
    "preconditionFailure",
    "assert",
    "assertionFailure",
    "type",
    "round",
    "floor",
    "ceil",
    "sqrt",
    "pow",
    "sin",
    "cos",
    "tan",
    "asin",
    "acos",
    "atan",
    "atan2",
    "exp",
    "log",
    "log10",
    "log2",
    "repeatElement",
    "withAnimation",
    "withTransaction",
    "numericCast",
    "fmod",
    "hypot",
    "trunc",
    "srand48",
    "drand48",
    "lrand48",
    "arc4random",
    "arc4random_uniform",
    "_resourceData",
];

/// `true` for global functions implemented here.
pub(crate) fn is_global_builtin(name: &str) -> bool {
    GLOBALS.contains(&name)
        || (name.starts_with('_')
            && (crate::codable::BUILTINS.contains(&name)
                || crate::formatters::BUILTINS.contains(&name)
                || crate::observe::BUILTINS.contains(&name)
                || crate::swiftdata::BUILTINS.contains(&name)
                || crate::canvas::BUILTINS.contains(&name)
                || crate::matching::BUILTINS.contains(&name)
                || crate::uikit::BUILTINS.contains(&name)))
}

const INT_METHODS: &[&str] = &[
    "isMultiple",
    "formatted",
    "signum",
    "advanced",
    "distance",
    "quotientAndRemainder",
    "clamped",
];
const DOUBLE_METHODS: &[&str] = &[
    "rounded",
    "squareRoot",
    "truncatingRemainder",
    "remainder",
    "formatted",
    "advanced",
    "distance",
    "round",
    "clamped",
];
const STRING_METHODS: &[&str] = &[
    "uppercased",
    "lowercased",
    "hasPrefix",
    "hasSuffix",
    "contains",
    "prefix",
    "suffix",
    "dropFirst",
    "dropLast",
    "split",
    "components",
    "trimmingCharacters",
    "replacingOccurrences",
    "reversed",
    "sorted",
    "map",
    "filter",
    "compactMap",
    "allSatisfy",
    "first",
    "last",
    "firstIndex",
    "lastIndex",
    "index",
    "starts",
    "append",
    "appending",
    "localizedCaseInsensitiveContains",
    "localizedStandardContains",
    "localizedCompare",
    "caseInsensitiveCompare",
    "count",
    "localizedCaseInsensitiveCompare",
    "localizedStandardCompare",
    "removeAll",
    "removeLast",
    "removeFirst",
    "insert",
    "enumerated",
    "forEach",
    "reduce",
    "distance",
    "range",
    "padding",
    "lowercased",
    "flatMap",
    "max",
    "min",
    "joined",
    "localizedLowercase",
    "applying",
    "trimmingPrefix",
    "replacing",
    "formatted",
    "data",
    "addingPercentEncoding",
    "compare",
    "isEqual",
    "substring",
    "appendingPathComponent",
    "appendingPathExtension",
    "write",
    "wholeMatch",
    "firstMatch",
    "prefixMatch",
    "matches",
    "ranges",
    "firstRange",
    "replace",
];
/// Methods of `Decimal`.
const DECIMAL_METHODS: &[&str] = &["formatted", "isEqual", "advanced", "distance", "clamped"];
const SEQ_METHODS: &[&str] = &[
    "contains",
    "firstIndex",
    "lastIndex",
    "first",
    "last",
    "map",
    "compactMap",
    "flatMap",
    "filter",
    "reduce",
    "forEach",
    "sorted",
    "reversed",
    "enumerated",
    "joined",
    "prefix",
    "suffix",
    "dropFirst",
    "dropLast",
    "min",
    "max",
    "allSatisfy",
    "shuffled",
    "randomElement",
    "count",
    "elementsEqual",
    "starts",
    "split",
    "drop",
    "lazy",
    "union",
    "intersection",
    "subtracting",
    "symmetricDifference",
    "isSubset",
    "isSuperset",
    "isDisjoint",
    "chunked",
    "formatted",
];
const ARRAY_MUTATING: &[&str] = &[
    "append",
    "insert",
    "remove",
    "removeFirst",
    "removeLast",
    "removeAll",
    "popLast",
    "sort",
    "reverse",
    "shuffle",
    "swapAt",
    "move",
    "removeSubrange",
    "replaceSubrange",
];
const SET_MUTATING: &[&str] = &[
    "insert",
    "remove",
    "removeAll",
    "formUnion",
    "subtract",
    "formIntersection",
    "update",
    "popFirst",
    "toggle",
];
/// `true` for the methods every `Sequence` has.
pub(crate) fn is_sequence_method(name: &str) -> bool {
    SEQ_METHODS.contains(&name)
}

const DICT_METHODS: &[&str] = &[
    "mapValues",
    "compactMapValues",
    "filter",
    "map",
    "compactMap",
    "sorted",
    "contains",
    "forEach",
    "reduce",
    "first",
    "min",
    "max",
    "allSatisfy",
    "merging",
    "index",
    "flatMap",
    "randomElement",
    "count",
];
const DICT_MUTATING: &[&str] = &["updateValue", "removeValue", "removeAll", "merge"];
const RANGE_METHODS: &[&str] = &[
    "contains",
    "map",
    "filter",
    "reduce",
    "forEach",
    "reversed",
    "sorted",
    "compactMap",
    "flatMap",
    "allSatisfy",
    "randomElement",
    "shuffled",
    "prefix",
    "enumerated",
    "min",
    "max",
    "first",
    "clamped",
    "count",
    "joined",
    "dropFirst",
    "suffix",
    "last",
];

/// The builtin method id for `recv.name`, if any.
pub(crate) fn method_name(recv: &Value, name: &str) -> Option<String> {
    if name == "reserveCapacity"
        && matches!(
            recv,
            Value::Array(_) | Value::Set(_) | Value::Dict(_) | Value::Str(_)
        )
    {
        return Some("noop.reserveCapacity".to_owned());
    }
    let kind = match recv {
        Value::Int(_) if INT_METHODS.contains(&name) => "Int",
        Value::Double(_) if DOUBLE_METHODS.contains(&name) => "Double",
        Value::Bool(_) if name == "toggle" => "Bool",
        Value::Decimal(_) if DECIMAL_METHODS.contains(&name) => "Decimal",
        Value::Data(_) if crate::data::METHODS.contains(&name) => "Data",
        Value::Str(_) if STRING_METHODS.contains(&name) => "String",
        Value::Array(_) if ARRAY_MUTATING.contains(&name) || SEQ_METHODS.contains(&name) => "Array",
        Value::Set(_) if SET_MUTATING.contains(&name) || SEQ_METHODS.contains(&name) => "Set",
        Value::Dict(_) if DICT_MUTATING.contains(&name) || DICT_METHODS.contains(&name) => {
            "Dictionary"
        }
        Value::Range(_) if RANGE_METHODS.contains(&name) => "Range",
        Value::Date(_) if crate::foundation::DATE_METHODS.contains(&name) => "Date",
        Value::Native(n) if crate::foundation::is_foundation_native(&n.ty) => {
            return Some(format!("{}.{name}", n.ty));
        }
        Value::Binding(_) if name == "animation" || name == "transaction" => "Binding",
        _ => return None,
    };
    Some(format!("{kind}.{name}"))
}

/// `true` if `v` has a builtin property or method `name`.
pub(crate) fn has_member(v: &Value, name: &str) -> bool {
    method_name(v, name).is_some() || property_exists(v, name)
}

fn property_exists(v: &Value, name: &str) -> bool {
    if name == "debugDescription" {
        return property_exists(v, "description");
    }
    match v {
        Value::Int(_) => matches!(name, "description" | "magnitude" | "isZero"),
        Value::Double(_) => matches!(
            name,
            "description"
                | "isNaN"
                | "isFinite"
                | "isInfinite"
                | "isZero"
                | "magnitude"
                | "ulp"
                | "sign"
        ),
        Value::Decimal(_) => matches!(
            name,
            "description" | "isNaN" | "isFinite" | "isZero" | "magnitude" | "sign" | "isSignMinus"
        ),
        Value::Data(_) => matches!(
            name,
            "count" | "isEmpty" | "first" | "last" | "description" | "startIndex" | "endIndex"
        ),
        Value::Bool(_) => name == "description",
        Value::Str(_) => matches!(
            name,
            "count"
                | "isEmpty"
                | "first"
                | "last"
                | "description"
                | "capitalized"
                | "startIndex"
                | "endIndex"
                | "indices"
                | "isLetter"
                | "isNumber"
                | "isWhitespace"
                | "isUppercase"
                | "isLowercase"
                | "isPunctuation"
                | "wholeNumberValue"
                | "asciiValue"
                | "isASCII"
                | "isNewline"
                | "isHexDigit"
                | "localizedCapitalized"
                | "localizedUppercase"
                | "value"
                | "utf8"
                | "utf16"
                | "hash"
                | "hashValue"
                | "removingPercentEncoding"
                | "unicodeScalars"
                | "characters"
                | "isSymbol"
                | "isEmoji"
        ),
        Value::Array(_) | Value::Set(_) => matches!(
            name,
            "count"
                | "isEmpty"
                | "first"
                | "last"
                | "indices"
                | "startIndex"
                | "endIndex"
                | "description"
                | "lazy"
        ),
        Value::Dict(_) => matches!(
            name,
            "count" | "isEmpty" | "keys" | "values" | "first" | "description"
        ),
        Value::Range(_) => matches!(
            name,
            "lowerBound" | "upperBound" | "count" | "isEmpty" | "first" | "last" | "description"
        ),
        Value::Date(_) | Value::Uuid(_) => crate::foundation::property_exists(v, name),
        _ => false,
    }
}

/// `true` for statics implemented here (`Int.max`, `Double.pi`, `Date.now`).
pub(crate) fn std_static_exists(ty: &str, name: &str) -> bool {
    match ty {
        t if swiftpeek_api::is_int_name(t) => matches!(name, "max" | "min" | "zero" | "random"),
        t if swiftpeek_api::is_float_name(t) => matches!(
            name,
            "pi" | "infinity"
                | "nan"
                | "zero"
                | "greatestFiniteMagnitude"
                | "leastNonzeroMagnitude"
                | "ulpOfOne"
                | "random"
        ),
        "Bool" => name == "random",
        "String" => matches!(name, "init"),
        "Decimal" => matches!(
            name,
            "zero" | "pi" | "nan" | "greatestFiniteMagnitude" | "leastNormalMagnitude"
        ),
        "Binding" => name == "constant",
        _ => crate::foundation::static_exists(ty, name),
    }
}

/// `true` for type names whose initializers are implemented here.
pub(crate) fn constructs(name: &str) -> bool {
    swiftpeek_api::is_int_name(name)
        || swiftpeek_api::is_float_name(name)
        || matches!(
            name,
            "String"
                | "Character"
                | "UnicodeScalar"
                | "Substring"
                | "Bool"
                | "Array"
                | "Set"
                | "Dictionary"
                | "Optional"
                | "State"
                | "StateObject"
                | "ObservedObject"
                | "Bindable"
                | "Published"
                | "Binding"
                | "IndexSet"
                | "Range"
                | "ClosedRange"
                | "Decimal"
                | "NSNumber"
                | "NSDecimalNumber"
                | "NSString"
                | "LocalizedStringResource"
                | "LocalizedStringKey"
                | "Data"
                | "AnyHashable"
        )
        || crate::foundation::constructs(name)
}

/// The values of a sequence (arrays, sets, strings, closed ranges, dictionaries as pairs).
pub(crate) fn elements(interp: &mut Interp, v: &Value, span: Span, ctx: &Ctx) -> R<Vec<Value>> {
    match v {
        Value::Array(l) | Value::Set(l) => Ok(l.0.clone()),
        _ => {
            let mut seq = interp.sequence(v, span, ctx)?;
            let mut out = Vec::new();
            while let Some(x) = seq.next_value() {
                out.push(x);
                if out.len() % 1024 == 0 {
                    interp.burn(1024, ctx.file, span)?;
                    interp.check_len(out.len(), ctx.file, span)?;
                }
            }
            Ok(out)
        }
    }
}

/// The `Character`s of a string.
fn chars(s: &str) -> Vec<Value> {
    crate::chars::graphemes(s)
        .into_iter()
        .map(Value::str)
        .collect()
}

/// The Unicode scalars of a string.
fn scalars(s: &str) -> Vec<Value> {
    s.chars()
        .map(|c| Value::str(c.encode_utf8(&mut [0u8; 4])))
        .collect()
}

fn char_count(s: &str) -> i64 {
    i64::try_from(crate::chars::count(s)).unwrap_or(i64::MAX)
}

fn int(i: usize) -> Value {
    Value::Int(i64::try_from(i).unwrap_or(i64::MAX))
}

fn first_arg(args: &Args) -> Value {
    args.first().map_or(Value::Void, |(_, v)| v.clone())
}

fn arg(args: &Args, i: usize) -> Value {
    args.get(i).map_or(Value::Void, |(_, v)| v.clone())
}

fn labeled(args: &Args, label: &str) -> Option<Value> {
    args.iter()
        .find(|(l, _)| l.as_deref() == Some(label))
        .map(|(_, v)| v.clone())
}

fn first_label(args: &Args) -> Option<&str> {
    args.first().and_then(|(l, _)| l.as_deref())
}

pub(crate) fn to_int(v: &Value) -> Option<i64> {
    match v {
        Value::Int(i) => Some(*i),
        #[allow(clippy::cast_possible_truncation)]
        Value::Double(d) if d.is_finite() => Some(d.trunc() as i64),
        Value::Decimal(d) => d.to_int(),
        _ => None,
    }
}

fn str_of(v: &Value) -> Option<&str> {
    match v {
        Value::Str(s) => Some(s),
        _ => None,
    }
}

/// Wraps values back into the kind of collection `like` is (sets stay sets).
fn same_kind(like: &Value, values: Vec<Value>) -> Value {
    match like {
        Value::Set(_) => Value::Set(Rc::new(List(dedup(values)))),
        Value::Str(_) => {
            let s: String = values.iter().filter_map(str_of).collect();
            Value::str(&s)
        }
        _ => Value::array(values),
    }
}

pub(crate) fn dedup(values: Vec<Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::with_capacity(values.len());
    for v in values {
        if !out.iter().any(|u| crate::value::values_equal(u, &v)) {
            out.push(v);
        }
    }
    out
}

fn truthy(v: &Value) -> bool {
    matches!(v, Value::Bool(true))
}

impl Interp {
    /// Builtin properties of standard values.
    pub(crate) fn std_property(
        &mut self,
        recv: &Value,
        name: &str,
        span: Span,
        ctx: &Ctx,
    ) -> R<Option<Value>> {
        let v = match (recv, name) {
            (Value::Str(_), "debugDescription") => Value::str(&crate::describe::debug_text(recv)),
            (_, "description" | "debugDescription") => Value::str(&self.describe(recv, ctx, span)?),
            (Value::Int(i), "magnitude") => Value::Int(i.checked_abs().unwrap_or(i64::MAX)),
            (Value::Int(i), "isZero") => Value::Bool(*i == 0),
            (Value::Double(d), "isNaN") => Value::Bool(d.is_nan()),
            (Value::Double(d), "isFinite") => Value::Bool(d.is_finite()),
            (Value::Double(d), "isInfinite") => Value::Bool(d.is_infinite()),
            (Value::Double(d), "isZero") => Value::Bool(*d == 0.0),
            (Value::Double(d), "magnitude") => Value::Double(d.abs()),
            (Value::Double(_), "ulp") => Value::Double(f64::EPSILON),
            (Value::Double(d), "sign") => sign(d.is_sign_negative()),
            (Value::Decimal(d), "isZero") => Value::Bool(d.is_zero()),
            (Value::Decimal(_), "isNaN") => Value::Bool(false),
            (Value::Decimal(_), "isFinite") => Value::Bool(true),
            (Value::Decimal(d), "isSignMinus") => Value::Bool(d.is_negative()),
            (Value::Decimal(d), "sign") => sign(d.is_negative()),
            (Value::Decimal(d), "magnitude") => {
                Value::decimal(if d.is_negative() { d.negated() } else { **d })
            }
            (Value::Data(d), _) => match crate::data::property(d, name) {
                Some(v) => v,
                None => return Ok(None),
            },
            // `NSNumber`: the number itself.
            (
                Value::Int(_) | Value::Double(_) | Value::Decimal(_) | Value::Bool(_),
                "intValue" | "int32Value" | "int64Value" | "integerValue" | "uintValue"
                | "doubleValue" | "floatValue" | "decimalValue" | "stringValue" | "boolValue",
            ) => number_value(recv, name),
            (Value::Str(s), _) => match string_property(s, name) {
                Some(v) => v,
                None => return Ok(None),
            },
            (Value::Array(l) | Value::Set(l), _) => match name {
                "count" => int(l.len()),
                "isEmpty" => Value::Bool(l.is_empty()),
                "first" => l.first().cloned().unwrap_or(Value::Nil),
                "last" => l.last().cloned().unwrap_or(Value::Nil),
                "indices" => range(0, i64::try_from(l.len()).unwrap_or(0)),
                "startIndex" => Value::Int(0),
                "endIndex" => int(l.len()),
                "lazy" => recv.clone(),
                _ => return Ok(None),
            },
            (Value::Dict(d), _) => match name {
                "count" => int(d.entries.len()),
                "isEmpty" => Value::Bool(d.entries.is_empty()),
                "keys" => Value::array(d.entries.iter().map(|(k, _)| k.clone()).collect()),
                "values" => Value::array(d.entries.iter().map(|(_, v)| v.clone()).collect()),
                "first" => d
                    .entries
                    .first()
                    .map_or(Value::Nil, |(k, v)| pair(k.clone(), v.clone())),
                _ => return Ok(None),
            },
            (Value::Range(r), _) => match name {
                "lowerBound" => r.lower.clone().unwrap_or(Value::Nil),
                "upperBound" => r.upper.clone().unwrap_or(Value::Nil),
                "count" => match r.int_bounds() {
                    Some((lo, hi)) => Value::Int((hi - lo).max(0)),
                    None => return Ok(None),
                },
                "isEmpty" => match r.int_bounds() {
                    Some((lo, hi)) => Value::Bool(hi <= lo),
                    None => Value::Bool(false),
                },
                "first" => match r.int_bounds() {
                    Some((lo, hi)) if lo < hi => Value::Int(lo),
                    _ => Value::Nil,
                },
                "last" => match r.int_bounds() {
                    Some((lo, hi)) if lo < hi => Value::Int(hi - 1),
                    _ => Value::Nil,
                },
                _ => return Ok(None),
            },
            (Value::Date(_) | Value::Uuid(_), _) => {
                return Ok(crate::foundation::property(self, recv, name));
            }
            _ => return Ok(None),
        };
        Ok(Some(v))
    }

    /// Statics of standard and Foundation types.
    pub(crate) fn std_static(
        &mut self,
        ty: &str,
        name: &str,
        span: Span,
        ctx: &Ctx,
    ) -> R<Option<Value>> {
        let _ = (span, ctx);
        let builtin = |n: &str| {
            Some(Value::Func(Rc::new(crate::value::Func::Builtin {
                name: Rc::from(n),
                recv: None,
            })))
        };
        Ok(match (ty, name) {
            (t, "max") if swiftpeek_api::is_int_name(t) => Some(crate::ops::int_max(t)),
            (t, "min") if swiftpeek_api::is_int_name(t) => Some(crate::ops::int_min(t)),
            (t, "zero") if swiftpeek_api::is_int_name(t) => Some(Value::Int(0)),
            (t, "random") if swiftpeek_api::is_int_name(t) => builtin("Int.random"),
            (t, n) if swiftpeek_api::is_float_name(t) => match n {
                "pi" => Some(Value::Double(std::f64::consts::PI)),
                "infinity" => Some(Value::Double(f64::INFINITY)),
                // `CGPoint(x: .max, y: 0)` takes the `Int` initializer.
                "max" => Some(Value::Double(to_f64(i64::MAX))),
                "min" => Some(Value::Double(to_f64(i64::MIN))),
                "nan" => Some(Value::Double(f64::NAN)),
                "zero" => Some(Value::Double(0.0)),
                "greatestFiniteMagnitude" => Some(Value::Double(f64::MAX)),
                "leastNonzeroMagnitude" => Some(Value::Double(f64::from_bits(1))),
                "ulpOfOne" => Some(Value::Double(f64::EPSILON)),
                "random" => builtin("Double.random"),
                _ => None,
            },
            ("Decimal", "zero") => Some(Value::decimal(Dec::ZERO)),
            ("Decimal", "pi") => Dec::from_f64(std::f64::consts::PI).map(Value::decimal),
            ("Decimal", "nan") => Some(Value::Double(f64::NAN)),
            ("Decimal", "greatestFiniteMagnitude") => Dec::new(i128::MAX, 0).map(Value::decimal),
            ("Decimal", "leastNormalMagnitude") => Some(Value::decimal(Dec::ZERO)),
            ("Bool", "random") => builtin("Bool.random"),
            ("Binding", "constant") => builtin("Binding.constant"),
            _ => crate::foundation::static_member(self, ty, name),
        })
    }
}

fn sign(negative: bool) -> Value {
    let case = if negative { "minus" } else { "plus" };
    Value::native("FloatingPointSign", case, None, Vec::new())
}

/// `number.doubleValue` and the other readings of an `NSNumber`.
fn number_value(v: &Value, name: &str) -> Value {
    let x = match v {
        Value::Bool(b) => f64::from(u8::from(*b)),
        v => as_f64(v).unwrap_or(0.0),
    };
    match name {
        "doubleValue" | "floatValue" => Value::Double(x),
        "boolValue" => Value::Bool(x != 0.0),
        "stringValue" => Value::str(&crate::describe::description(v)),
        "decimalValue" => match v {
            Value::Decimal(_) => v.clone(),
            _ => Dec::from_f64(x).map_or(Value::Nil, Value::decimal),
        },
        _ => Value::Int(to_int(v).unwrap_or(i64::from(x != 0.0))),
    }
}

fn pair(k: Value, v: Value) -> Value {
    Value::tuple(vec![
        (Some(Rc::from("key")), k),
        (Some(Rc::from("value")), v),
    ])
}

pub(crate) fn range(lo: i64, hi: i64) -> Value {
    Value::Range(Rc::new(RangeValue {
        lower: Some(Value::Int(lo)),
        upper: Some(Value::Int(hi)),
        closed: false,
    }))
}

fn string_property(s: &str, name: &str) -> Option<Value> {
    let first = s.chars().next();
    let single = |f: fn(char) -> bool| Value::Bool(first.is_some_and(f));
    Some(match name {
        "count" => Value::Int(char_count(s)),
        "isEmpty" => Value::Bool(s.is_empty()),
        "first" => crate::chars::graphemes(s)
            .first()
            .map_or(Value::Nil, |c| Value::str(c)),
        "last" => crate::chars::graphemes(s)
            .last()
            .map_or(Value::Nil, |c| Value::str(c)),
        "capitalized" | "localizedCapitalized" => Value::str(&capitalized(s)),
        "localizedUppercase" => Value::str(&s.to_uppercase()),
        "startIndex" => Value::Int(0),
        "endIndex" => Value::Int(char_count(s)),
        "indices" => range(0, char_count(s)),
        "isLetter" => single(char::is_alphabetic),
        "isNumber" => single(char::is_numeric),
        "isWhitespace" => single(char::is_whitespace),
        "isNewline" => single(|c| c == '\n' || c == '\r'),
        "isUppercase" => single(char::is_uppercase),
        "isLowercase" => single(char::is_lowercase),
        "isPunctuation" => single(|c| c.is_ascii_punctuation()),
        "isSymbol" => single(|c| matches!(c, '+' | '<' | '=' | '>' | '^' | '`' | '|' | '~' | '$')),
        "isASCII" => single(|c| c.is_ascii()),
        "isHexDigit" => single(|c| c.is_ascii_hexdigit()),
        "isEmoji" => single(|c| u32::from(c) >= 0x1F300),
        "wholeNumberValue" => first
            .and_then(|c| c.to_digit(10))
            .map_or(Value::Nil, |d| Value::Int(i64::from(d))),
        "value" => first.map_or(Value::Nil, |c| Value::Int(i64::from(u32::from(c)))),
        "asciiValue" => first
            .filter(char::is_ascii)
            .map_or(Value::Nil, |c| Value::Int(i64::from(u32::from(c)))),
        "unicodeScalars" => Value::array(scalars(s)),
        "utf8" => Value::array(s.bytes().map(|b| Value::Int(i64::from(b))).collect()),
        "utf16" => Value::array(s.encode_utf16().map(|u| Value::Int(i64::from(u))).collect()),
        "characters" => Value::array(chars(s)),
        "removingPercentEncoding" => crate::url::decode(s).map_or(Value::Nil, |s| Value::str(&s)),
        "hash" | "hashValue" => Value::Int(hash(s)),
        // `NSString`.
        "length" => Value::Int(i64::try_from(s.encode_utf16().count()).unwrap_or(i64::MAX)),
        "integerValue" | "intValue" => Value::Int(leading_number(s).map_or(0, |x| {
            #[allow(clippy::cast_possible_truncation)]
            let i = x as i64;
            i
        })),
        "doubleValue" | "floatValue" => Value::Double(leading_number(s).unwrap_or(0.0)),
        "boolValue" => Value::Bool(matches!(
            s.trim().chars().next(),
            Some('1'..='9' | 'y' | 'Y' | 't' | 'T')
        )),
        "lastPathComponent" => Value::str(s.trim_end_matches('/').rsplit('/').next().unwrap_or(s)),
        "pathExtension" => Value::str(split_extension(s).1),
        "deletingPathExtension" => Value::str(split_extension(s).0),
        "deletingLastPathComponent" => Value::str(
            s.trim_end_matches('/')
                .rsplit_once('/')
                .map_or("", |(d, _)| d),
        ),
        "pathComponents" => Value::array(
            s.split('/')
                .filter(|p| !p.is_empty())
                .map(Value::str)
                .collect(),
        ),
        _ => return None,
    })
}

/// A hash of a string that never changes (Swift's is different at each launch).
fn hash(s: &str) -> i64 {
    let h = s.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    i64::from_ne_bytes(h.to_ne_bytes())
}

/// The number a string starts with (`NSString.doubleValue`).
fn leading_number(s: &str) -> Option<f64> {
    let s = s.trim_start();
    let end = s
        .char_indices()
        .find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || (*i == 0 && matches!(c, '-' | '+'))))
        .map_or(s.len(), |(i, _)| i);
    s.get(..end)?.trim_end_matches('.').parse().ok()
}

/// A path without its extension, and the extension.
fn split_extension(s: &str) -> (&str, &str) {
    let start = s.rfind('/').map_or(0, |i| i + 1);
    match s.rfind('.') {
        Some(i) if i > start => (s.get(..i).unwrap_or(s), s.get(i + 1..).unwrap_or("")),
        _ => (s, ""),
    }
}

fn capitalized(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut start = true;
    for c in s.chars() {
        if start {
            out.extend(c.to_uppercase());
        } else {
            out.extend(c.to_lowercase());
        }
        start = !c.is_alphanumeric();
    }
    out
}

/// `true` for mutating builtins (called through a place).
pub(crate) fn is_mutating(name: &str) -> bool {
    let Some((kind, method)) = name.split_once('.') else {
        return false;
    };
    match kind {
        "Array" => ARRAY_MUTATING.contains(&method),
        "Set" => SET_MUTATING.contains(&method),
        "Dictionary" => DICT_MUTATING.contains(&method),
        "Bool" => method == "toggle",
        "String" => matches!(
            method,
            "append" | "removeAll" | "removeLast" | "removeFirst" | "insert" | "replace"
        ),
        "Double" => method == "round",
        "Data" => method == "append",
        _ => false,
    }
}

/// Calls a non-mutating builtin.
#[allow(clippy::too_many_lines)]
pub(crate) fn call(
    interp: &mut Interp,
    name: &str,
    recv: Option<&Value>,
    args: Args,
    span: Span,
    ctx: &Ctx,
    exp: Option<&Ty>,
) -> R<Value> {
    if let Some(r) = recv
        && is_mutating(name)
    {
        // A mutating method called on a temporary: mutate a copy.
        let mut tmp = r.clone();
        return call_mut(interp, name, &mut tmp, args, span, ctx);
    }
    let recv_v = recv.cloned().unwrap_or(Value::Void);
    if let Some(sup) = name.strip_prefix("Coding.encode") {
        let sup = sup.strip_prefix(':');
        return interp.encode_into(&recv_v, sup, &args, span, ctx);
    }
    let Some((kind, method)) = name.split_once('.') else {
        return global(interp, name, args, span, ctx, exp);
    };
    match kind {
        "Data" => match &recv_v {
            Value::Data(d) => crate::data::call(interp, d, method, args, span, ctx),
            _ => Ok(Value::Void),
        },
        "Int" | "Double" | "Decimal" => {
            numeric_method(interp, &recv_v, kind, method, &args, span, ctx)
        }
        "String" => string_method(interp, &recv_v, method, args, span, ctx),
        "Array" | "Set" | "Range" => seq_method(interp, &recv_v, method, args, span, ctx),
        "Dictionary" => dict_method(interp, &recv_v, method, args, span, ctx),
        "Bool" => match method {
            "random" => {
                let source = crate::random::Source::of(&args);
                Ok(Value::Bool(source.bool(interp, span, ctx)?))
            }
            _ => Ok(Value::Void),
        },
        "Binding" => match method {
            "constant" => Ok(Value::Binding(Rc::new(BindingValue::Constant(first_arg(
                &args,
            ))))),
            _ => Ok(recv_v),
        },
        "Optional" => Ok(first_arg(&args)),
        "noop" => Ok(Value::Void),
        _ => crate::foundation::call(interp, kind, method, recv, args, span, ctx),
    }
}

fn global(
    interp: &mut Interp,
    name: &str,
    args: Args,
    span: Span,
    ctx: &Ctx,
    exp: Option<&Ty>,
) -> R<Value> {
    let fault = |interp: &Interp, msg: String| interp.fault(ctx.file, span, "runtime.fault", msg);
    match name {
        "print" | "debugPrint" | "dump" => {
            let separator = labeled(&args, "separator")
                .and_then(|v| str_of(&v).map(str::to_owned))
                .unwrap_or_else(|| " ".to_owned());
            let terminator = labeled(&args, "terminator")
                .and_then(|v| str_of(&v).map(str::to_owned))
                .unwrap_or_else(|| "\n".to_owned());
            let mut line = String::new();
            let items = args.iter().filter(|(l, _)| l.is_none());
            for (i, (_, v)) in items.enumerate() {
                if i > 0 {
                    line.push_str(&separator);
                }
                if name == "debugPrint" {
                    line.push_str(&crate::describe::debug_text(v));
                } else {
                    line.push_str(&interp.describe(v, ctx, span)?);
                }
            }
            line.push_str(&terminator);
            interp.check_str(interp.output.len() + line.len(), ctx.file, span)?;
            interp.output.push_str(&line);
            Ok(Value::Void)
        }
        "min" | "max" => {
            let values: Vec<Value> = match args.as_slice() {
                [(_, Value::Array(l))] => l.0.clone(),
                _ => args.into_iter().map(|(_, v)| v).collect(),
            };
            let mut it = values.into_iter();
            let Some(mut best) = it.next() else {
                return Ok(Value::Nil);
            };
            for v in it {
                let (a, b) = promote(best.clone(), v.clone());
                let o = interp.order(&b, &a, span, ctx)?;
                let better = if name == "min" {
                    o == Some(Ordering::Less)
                } else {
                    o == Some(Ordering::Greater)
                };
                best = if better { b } else { a };
            }
            Ok(best)
        }
        "abs" => Ok(match first_arg(&args) {
            Value::Int(i) => Value::Int(
                i.checked_abs()
                    .ok_or_else(|| fault(interp, "Arithmetic overflow in `abs`.".into()))?,
            ),
            Value::Double(d) => Value::Double(d.abs()),
            Value::Decimal(d) if d.is_negative() => Value::decimal(d.negated()),
            other => other,
        }),
        "zip" => {
            let a = elements(interp, &arg(&args, 0), span, ctx)?;
            let b = elements(interp, &arg(&args, 1), span, ctx)?;
            Ok(Value::array(
                a.into_iter()
                    .zip(b)
                    .map(|(x, y)| Value::tuple(vec![(None, x), (None, y)]))
                    .collect(),
            ))
        }
        "stride" => {
            let from = labeled(&args, "from").unwrap_or(Value::Int(0));
            let by = labeled(&args, "by").unwrap_or(Value::Int(1));
            let (end, inclusive) = match (labeled(&args, "to"), labeled(&args, "through")) {
                (Some(t), _) => (t, false),
                (None, Some(t)) => (t, true),
                (None, None) => (Value::Int(0), false),
            };
            stride(interp, &from, &end, &by, inclusive, span, ctx)
        }
        "fatalError" | "preconditionFailure" | "assertionFailure" => {
            let msg = args
                .first()
                .and_then(|(_, v)| str_of(v).map(str::to_owned))
                .unwrap_or_default();
            Err(fault(
                interp,
                if msg.is_empty() {
                    "Fatal error.".to_owned()
                } else {
                    format!("Fatal error: {msg}")
                },
            ))
        }
        "precondition" | "assert" => {
            if truthy(&first_arg(&args)) || first_arg(&args).is_opaque() {
                Ok(Value::Void)
            } else {
                let msg = args
                    .get(1)
                    .and_then(|(_, v)| str_of(v).map(str::to_owned))
                    .unwrap_or_default();
                Err(fault(
                    interp,
                    format!(
                        "Precondition failed{}{msg}",
                        if msg.is_empty() { "." } else { ": " }
                    ),
                ))
            }
        }
        "type" => Ok(match first_arg(&args) {
            Value::Struct(s) => Value::Type(TypeRef::User(Rc::clone(&s.ty))),
            Value::Object(o) => Value::Type(TypeRef::User(Rc::clone(&o.ty))),
            Value::Enum(e) => Value::Type(TypeRef::User(Rc::clone(&e.ty))),
            other => Value::Type(TypeRef::Named(Rc::from(other.type_name().as_str()))),
        }),
        "round" | "floor" | "ceil" | "sqrt" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan"
        | "exp" | "log" | "log10" | "log2" | "trunc" => {
            let x = as_f64(&first_arg(&args)).unwrap_or(f64::NAN);
            Ok(Value::Double(match name {
                "round" => x.round(),
                "floor" => x.floor(),
                "ceil" => x.ceil(),
                "sqrt" => x.sqrt(),
                "sin" => x.sin(),
                "cos" => x.cos(),
                "tan" => x.tan(),
                "asin" => x.asin(),
                "acos" => x.acos(),
                "atan" => x.atan(),
                "exp" => x.exp(),
                "log" => x.ln(),
                "log10" => x.log10(),
                "trunc" => x.trunc(),
                _ => x.log2(),
            }))
        }
        "pow" if matches!(first_arg(&args), Value::Decimal(_)) => {
            let n = to_int(&arg(&args, 1)).unwrap_or(0);
            let n = u32::try_from(n).unwrap_or(0);
            Ok(match first_arg(&args) {
                Value::Decimal(d) => d.pow(n).map_or(Value::Double(f64::NAN), Value::decimal),
                other => other,
            })
        }
        "srand48" => {
            interp.seed48(to_int(&first_arg(&args)).unwrap_or(0));
            Ok(Value::Void)
        }
        #[allow(clippy::cast_precision_loss)]
        "drand48" => Ok(Value::Double(interp.next48() as f64 / (1_u64 << 48) as f64)),
        "lrand48" => Ok(Value::Int(
            i64::try_from(interp.next48() >> 17).unwrap_or(0),
        )),
        "arc4random" => Ok(Value::Int(i64::from(
            u32::try_from(interp.next_random() >> 32).unwrap_or(0),
        ))),
        "arc4random_uniform" => {
            let n = u64::try_from(to_int(&first_arg(&args)).unwrap_or(0)).unwrap_or(0);
            let i = interp.next_random() % n.max(1);
            Ok(Value::Int(i64::try_from(i).unwrap_or(0)))
        }
        // The bytes of a resource of the bundle, `nil` if there is none.
        "_resourceData" => Ok(match &first_arg(&args) {
            Value::Native(n) => interp
                .resource(&crate::url::absolute(n))
                .map_or(Value::Nil, |b| Value::data(&b)),
            Value::Str(s) => interp.resource(s).map_or(Value::Nil, |b| Value::data(&b)),
            _ => Value::Nil,
        }),
        n if crate::codable::BUILTINS.contains(&n) => interp.coding_builtin(n, args, span, ctx),
        n if crate::swiftdata::BUILTINS.contains(&n) => interp.data_builtin(n, args, span, ctx),
        n if crate::observe::BUILTINS.contains(&n) => interp.observe_builtin(n, &args, span, ctx),
        n if crate::canvas::BUILTINS.contains(&n) => Ok(interp.canvas_builtin(&args)),
        n if crate::matching::BUILTINS.contains(&n) => interp.regex_builtin(n, &args, span, ctx),
        n if crate::uikit::BUILTINS.contains(&n) => Ok(interp.uikit_builtin(n, &args)),
        n if crate::formatters::BUILTINS.contains(&n) => {
            crate::formatters::call(interp, n, &args, span, ctx)
        }
        "pow" | "atan2" | "fmod" | "hypot" => {
            let x = as_f64(&arg(&args, 0)).unwrap_or(f64::NAN);
            let y = as_f64(&arg(&args, 1)).unwrap_or(f64::NAN);
            Ok(Value::Double(match name {
                "pow" => x.powf(y),
                "atan2" => x.atan2(y),
                "fmod" => x % y,
                _ => x.hypot(y),
            }))
        }
        "repeatElement" => {
            let v = first_arg(&args);
            let n = labeled(&args, "count")
                .and_then(|c| to_int(&c))
                .unwrap_or(0)
                .max(0);
            let n = usize::try_from(n).unwrap_or(0);
            interp.check_len(n, ctx.file, span)?;
            interp.burn(n, ctx.file, span)?;
            Ok(Value::array(vec![v; n]))
        }
        "withAnimation" | "withTransaction" => {
            // The body runs immediately; animations are the runtime's business.
            let body = args
                .iter()
                .rev()
                .find(|(_, v)| matches!(v, Value::Func(_)))
                .map(|(_, v)| v.clone());
            match body {
                Some(f) => interp.call_func(&f, Vec::new(), span, ctx),
                None => Ok(Value::Void),
            }
        }
        "numericCast" => Ok(first_arg(&args)),
        _ => {
            let _ = exp;
            Err(fault(interp, format!("Unknown builtin `{name}`.")))
        }
    }
}

fn promote(a: Value, b: Value) -> (Value, Value) {
    match (a, b) {
        (Value::Int(x), Value::Double(y)) => (Value::Double(to_f64(x)), Value::Double(y)),
        (Value::Double(x), Value::Int(y)) => (Value::Double(x), Value::Double(to_f64(y))),
        p => p,
    }
}

#[allow(clippy::too_many_arguments)]
fn stride(
    interp: &mut Interp,
    from: &Value,
    end: &Value,
    by: &Value,
    inclusive: bool,
    span: Span,
    ctx: &Ctx,
) -> R<Value> {
    let mut out = Vec::new();
    match (from, end, by) {
        (Value::Int(a), Value::Int(b), Value::Int(s)) => {
            if *s == 0 {
                return Err(interp.fault(
                    ctx.file,
                    span,
                    "runtime.fault",
                    "Stride step must not be zero.",
                ));
            }
            let mut x = *a;
            loop {
                let more = if *s > 0 {
                    if inclusive { x <= *b } else { x < *b }
                } else if inclusive {
                    x >= *b
                } else {
                    x > *b
                };
                if !more {
                    break;
                }
                out.push(Value::Int(x));
                interp.check_len(out.len(), ctx.file, span)?;
                interp.tick(ctx.file, span)?;
                let Some(next) = x.checked_add(*s) else {
                    break;
                };
                x = next;
            }
        }
        _ => {
            let (Some(a), Some(b), Some(s)) = (as_f64(from), as_f64(end), as_f64(by)) else {
                return Err(interp.fault(
                    ctx.file,
                    span,
                    "runtime.type-mismatch",
                    "stride needs numbers.",
                ));
            };
            if s == 0.0 || s.is_nan() {
                return Err(interp.fault(
                    ctx.file,
                    span,
                    "runtime.fault",
                    "Stride step must not be zero.",
                ));
            }
            let mut i = 0.0_f64;
            loop {
                let x = a + i * s;
                let more = if s > 0.0 {
                    if inclusive { x <= b + s * 1e-9 } else { x < b }
                } else if inclusive {
                    x >= b + s * 1e-9
                } else {
                    x > b
                };
                if !more {
                    break;
                }
                out.push(Value::Double(x));
                interp.check_len(out.len(), ctx.file, span)?;
                interp.tick(ctx.file, span)?;
                i += 1.0;
            }
        }
    }
    Ok(Value::array(out))
}

fn numeric_method(
    interp: &mut Interp,
    recv: &Value,
    kind: &str,
    method: &str,
    args: &Args,
    span: Span,
    ctx: &Ctx,
) -> R<Value> {
    match (recv, method) {
        (_, "random") => {
            let r = first_arg(args);
            let Value::Range(range) = &r else {
                return Ok(Value::Int(0));
            };
            let source = crate::random::Source::of(args);
            if kind == "Int" {
                let Some((lo, hi)) = range.int_bounds().filter(|(lo, hi)| lo < hi) else {
                    return Err(interp.fault(
                        ctx.file,
                        span,
                        "runtime.fault",
                        "Cannot pick a random number in an empty range.",
                    ));
                };
                let width = u64::try_from(i128::from(hi) - i128::from(lo)).unwrap_or(u64::MAX);
                let off = source.below(interp, width, span, ctx)?;
                Ok(Value::Int(lo.wrapping_add_unsigned(off)))
            } else {
                let lo = range.lower.as_ref().and_then(as_f64).unwrap_or(0.0);
                let hi = range.upper.as_ref().and_then(as_f64).unwrap_or(1.0);
                let unit = source.unit(interp, range.closed, span, ctx)?;
                Ok(Value::Double((hi - lo) * unit + lo))
            }
        }
        (Value::Int(i), "isMultiple") => match to_int(&first_arg(args)) {
            Some(0) => Ok(Value::Bool(*i == 0)),
            Some(d) => Ok(Value::Bool(i.checked_rem(d).is_none_or(|r| r == 0))),
            None => Ok(Value::Bool(false)),
        },
        (Value::Int(i), "signum") => Ok(Value::Int(i.signum())),
        (Value::Int(i), "advanced") => Ok(Value::Int(
            i.saturating_add(to_int(&first_arg(args)).unwrap_or(0)),
        )),
        (Value::Int(i), "distance") => Ok(Value::Int(
            to_int(&first_arg(args)).unwrap_or(0).saturating_sub(*i),
        )),
        (Value::Int(i), "quotientAndRemainder") => {
            let d = to_int(&first_arg(args)).unwrap_or(0);
            if d == 0 {
                return Err(interp.fault(ctx.file, span, "runtime.fault", "Division by zero."));
            }
            Ok(Value::tuple(vec![
                (Some(Rc::from("quotient")), Value::Int(i.wrapping_div(d))),
                (Some(Rc::from("remainder")), Value::Int(i.wrapping_rem(d))),
            ]))
        }
        (Value::Double(d), "rounded") => {
            Ok(Value::Double(round_rule(*d, args.first().map(|(_, v)| v))))
        }
        (Value::Double(d), "squareRoot") => Ok(Value::Double(d.sqrt())),
        (Value::Double(d), "truncatingRemainder") => Ok(Value::Double(
            d % as_f64(&first_arg(args)).unwrap_or(f64::NAN),
        )),
        (Value::Double(d), "remainder") => {
            let y = as_f64(&first_arg(args)).unwrap_or(f64::NAN);
            Ok(Value::Double(d - (d / y).round() * y))
        }
        (Value::Double(d), "advanced") => {
            Ok(Value::Double(d + as_f64(&first_arg(args)).unwrap_or(0.0)))
        }
        (Value::Double(d), "distance") => {
            Ok(Value::Double(as_f64(&first_arg(args)).unwrap_or(0.0) - d))
        }
        (_, "clamped") => match first_arg(args) {
            Value::Range(r) => {
                let mut v = recv.clone();
                if let Some(lo) = &r.lower
                    && crate::ops::compare(&v, lo) == Some(Ordering::Less)
                {
                    v = lo.clone();
                }
                if let Some(hi) = &r.upper
                    && crate::ops::compare(&v, hi) == Some(Ordering::Greater)
                {
                    v = hi.clone();
                }
                Ok(v)
            }
            _ => Ok(recv.clone()),
        },
        (_, "formatted") => {
            let style = args.first().map(|(_, v)| v.clone());
            Ok(Value::str(&match style {
                Some(s) => interp.format_with_style(recv, &s),
                None => crate::foundation::format_number_default(interp.config.locale, recv),
            }))
        }
        (Value::Decimal(_), "isEqual") => Ok(Value::Bool(crate::value::values_equal(
            recv,
            &first_arg(args),
        ))),
        _ => Ok(interp.opaque(
            ctx.file,
            span,
            "runtime.unknown-member",
            format!("`{kind}.{method}` is not supported."),
        )),
    }
}

fn round_rule(d: f64, rule: Option<&Value>) -> f64 {
    let name = match rule {
        Some(Value::Native(n)) => n.member.to_string(),
        _ => "toNearestOrAwayFromZero".to_owned(),
    };
    match name.as_str() {
        "up" => d.ceil(),
        "down" => d.floor(),
        "towardZero" => d.trunc(),
        "awayFromZero" => {
            if d < 0.0 {
                d.floor()
            } else {
                d.ceil()
            }
        }
        "toNearestOrEven" => {
            let r = d.round();
            if (d - d.trunc()).abs() == 0.5 && r % 2.0 != 0.0 {
                r - d.signum()
            } else {
                r
            }
        }
        _ => d.round(),
    }
}

/// Applies a predicate / transform closure.
fn apply(interp: &mut Interp, f: &Value, x: Value, span: Span, ctx: &Ctx) -> R<Value> {
    interp.call_func(f, vec![x], span, ctx)
}

#[allow(clippy::too_many_lines)]
fn string_method(
    interp: &mut Interp,
    recv: &Value,
    method: &str,
    args: Args,
    span: Span,
    ctx: &Ctx,
) -> R<Value> {
    let s: Str = match recv {
        Value::Str(s) => Rc::clone(s),
        _ => Rc::from(""),
    };
    if let Some(v) = interp.regex_method(&s, method, &args, span, ctx)? {
        return Ok(v);
    }
    let arg_str = |i: usize| -> String {
        match args.get(i).map(|(_, v)| v) {
            Some(Value::Str(x)) => x.to_string(),
            Some(other) => crate::describe::description(other),
            None => String::new(),
        }
    };
    Ok(match method {
        "uppercased" => Value::str(&s.to_uppercase()),
        "lowercased" | "localizedLowercase" => Value::str(&s.to_lowercase()),
        "hasPrefix" => Value::Bool(s.starts_with(arg_str(0).as_str())),
        "hasSuffix" => Value::Bool(s.ends_with(arg_str(0).as_str())),
        "starts" => Value::Bool(s.starts_with(arg_str(0).as_str())),
        "contains" => match first_arg(&args) {
            f @ Value::Func(_) => {
                for c in chars(&s) {
                    if truthy(&apply(interp, &f, c, span, ctx)?) {
                        return Ok(Value::Bool(true));
                    }
                }
                Value::Bool(false)
            }
            _ => Value::Bool(s.contains(arg_str(0).as_str())),
        },
        "localizedCaseInsensitiveContains" | "localizedStandardContains" => {
            Value::Bool(s.to_lowercase().contains(&arg_str(0).to_lowercase()))
        }
        "compare"
        | "caseInsensitiveCompare"
        | "localizedCompare"
        | "localizedCaseInsensitiveCompare"
        | "localizedStandardCompare" => {
            let other = arg_str(0);
            let numeric = args.iter().skip(1).any(|(_, v)| option_named(v, "numeric"))
                || method == "localizedStandardCompare";
            let plain = method == "compare"
                && !args
                    .iter()
                    .skip(1)
                    .any(|(_, v)| option_named(v, "caseInsensitive"));
            let (a, b) = if plain {
                (s.to_string(), other)
            } else {
                (s.to_lowercase(), other.to_lowercase())
            };
            let o = if numeric {
                compare_numeric(&a, &b)
            } else {
                a.cmp(&b)
            };
            Value::native(
                "ComparisonResult",
                match o {
                    Ordering::Less => "orderedAscending",
                    Ordering::Equal => "orderedSame",
                    Ordering::Greater => "orderedDescending",
                },
                None,
                Vec::new(),
            )
        }
        "prefix" | "suffix" | "dropFirst" | "dropLast" => {
            if let Value::Func(_) = first_arg(&args) {
                return seq_method(interp, &Value::array(chars(&s)), method, args, span, ctx)
                    .map(|v| same_kind(recv, list_of(&v)));
            }
            let n = if args.is_empty() {
                1
            } else {
                to_int(&first_arg(&args)).unwrap_or(0)
            };
            let n = usize::try_from(n.max(0)).unwrap_or(0);
            let cs = crate::chars::graphemes(&s);
            let len = cs.len();
            let slice: String = match method {
                "prefix" => cs.iter().take(n).copied().collect(),
                "suffix" => cs.iter().skip(len.saturating_sub(n)).copied().collect(),
                "dropFirst" => cs.iter().skip(n).copied().collect(),
                _ => cs.iter().take(len.saturating_sub(n)).copied().collect(),
            };
            Value::str(&slice)
        }
        "split" => {
            let omit = labeled(&args, "omittingEmptySubsequences").is_none_or(|v| truthy(&v));
            let parts: Vec<Value> = match labeled(&args, "separator")
                .or_else(|| args.first().map(|(_, v)| v.clone()))
            {
                Some(Value::Str(sep)) if !sep.is_empty() => s
                    .split(&*sep)
                    .filter(|p| !omit || !p.is_empty())
                    .map(Value::str)
                    .collect(),
                Some(f @ Value::Func(_)) => {
                    let mut out = Vec::new();
                    let mut cur = String::new();
                    for c in crate::chars::graphemes(&s) {
                        let cv = Value::str(c);
                        if truthy(&apply(interp, &f, cv, span, ctx)?) {
                            if !omit || !cur.is_empty() {
                                out.push(Value::str(&cur));
                            }
                            cur.clear();
                        } else {
                            cur.push_str(c);
                        }
                    }
                    if !omit || !cur.is_empty() {
                        out.push(Value::str(&cur));
                    }
                    out
                }
                _ => s.split_whitespace().map(Value::str).collect(),
            };
            Value::array(parts)
        }
        "components" => {
            if let Value::Native(n) = first_arg(&args) {
                Value::array(s.split(|c| in_char_set(&n, c, 0)).map(Value::str).collect())
            } else {
                let sep = arg_str(0);
                if sep.is_empty() {
                    Value::array(vec![Value::str(&s)])
                } else {
                    Value::array(s.split(sep.as_str()).map(Value::str).collect())
                }
            }
        }
        "trimmingCharacters" => Value::str(match first_arg(&args) {
            Value::Native(n) => s.trim_matches(|c| in_char_set(&n, c, 0)),
            _ => s.trim_matches(|c: char| c.is_whitespace()),
        }),
        "replacingOccurrences" | "replacing" => {
            let of = labeled(&args, "of")
                .map_or_else(|| arg_str(0), |v| crate::describe::description(&v));
            let with = labeled(&args, "with")
                .map_or_else(|| arg_str(1), |v| crate::describe::description(&v));
            if of.is_empty() {
                Value::str(&s)
            } else {
                let out = s.replace(of.as_str(), &with);
                interp.check_str(out.len(), ctx.file, span)?;
                Value::str(&out)
            }
        }
        "trimmingPrefix" => {
            let p = arg_str(0);
            Value::str(s.strip_prefix(p.as_str()).unwrap_or(&s))
        }
        "appending" => Value::str(&format!("{s}{}", arg_str(0))),
        "padding" => {
            let len = labeled(&args, "toLength")
                .and_then(|v| to_int(&v))
                .unwrap_or(0);
            let pad = labeled(&args, "withPad")
                .map_or_else(|| " ".to_owned(), |v| crate::describe::description(&v));
            let len = usize::try_from(len.max(0)).unwrap_or(0);
            interp.check_str(len, ctx.file, span)?;
            let mut out: String = s.chars().take(len).collect();
            let mut pad_chars = pad.chars().cycle();
            while out.chars().count() < len {
                match pad_chars.next() {
                    Some(c) => out.push(c),
                    None => break,
                }
            }
            Value::str(&out)
        }
        "index" => {
            let base = to_int(&first_arg(&args)).unwrap_or(0);
            match first_label(&args) {
                Some("after") => Value::Int(base + 1),
                Some("before") => Value::Int(base - 1),
                _ => {
                    let off = labeled(&args, "offsetBy")
                        .and_then(|v| to_int(&v))
                        .unwrap_or(0);
                    let idx = base + off;
                    if idx < 0 || idx > char_count(&s) {
                        return Err(interp.fault(
                            ctx.file,
                            span,
                            "runtime.fault",
                            "String index is out of bounds.",
                        ));
                    }
                    Value::Int(idx)
                }
            }
        }
        "distance" => {
            let from = labeled(&args, "from").and_then(|v| to_int(&v)).unwrap_or(0);
            let to = labeled(&args, "to").and_then(|v| to_int(&v)).unwrap_or(0);
            Value::Int(to - from)
        }
        "range" => {
            let needle = arg_str(0);
            match s.find(needle.as_str()) {
                Some(byte) => {
                    let start = char_count(s.get(..byte).unwrap_or(""));
                    range(start, start + char_count(&needle))
                }
                None => Value::Nil,
            }
        }
        "data" => Value::data(s.as_bytes()),
        "write" => Value::Void,
        "isEqual" => Value::Bool(*s == *arg_str(0)),
        "substring" => {
            let cs = crate::chars::graphemes(&s);
            let (from, to) = match (first_label(&args), first_arg(&args)) {
                (Some("from"), v) => (to_int(&v).unwrap_or(0), i64::MAX),
                (Some("to"), v) => (0, to_int(&v).unwrap_or(0)),
                (_, Value::Range(r)) => r.int_bounds().unwrap_or((0, 0)),
                _ => (0, i64::MAX),
            };
            let at = |i: i64| usize::try_from(i).unwrap_or(0).min(cs.len());
            Value::str(&cs.get(at(from)..at(to)).unwrap_or_default().concat())
        }
        "addingPercentEncoding" => {
            let set = match first_arg(&args) {
                Value::Native(n) => n.member.to_string(),
                _ => String::new(),
            };
            let kept = match set.as_str() {
                "urlQueryAllowed" => "!$&'()*+,;=:@/?",
                "urlPathAllowed" => "!$&'()*+,;=:@/",
                "urlHostAllowed" => "!$&'()*+,;=:[]",
                "urlFragmentAllowed" => "!$&'()*+,;=:@/?",
                "urlUserAllowed" | "urlPasswordAllowed" => "!$&'()*+,;=",
                _ => "",
            };
            Value::str(&crate::url::encode(&s, kept))
        }
        "appendingPathComponent" => {
            Value::str(&format!("{}/{}", s.trim_end_matches('/'), arg_str(0)))
        }
        "appendingPathExtension" => Value::str(&format!("{s}.{}", arg_str(0))),
        "firstIndex" | "lastIndex" => {
            let cs = chars(&s);
            return seq_method(interp, &Value::array(cs), method, args, span, ctx);
        }
        "formatted" => Value::str(&s),
        _ => {
            // Character-sequence methods (`map`, `filter`, `reversed`, `sorted`, …).
            let cs = Value::array(chars(&s));
            let r = seq_method(interp, &cs, method, args, span, ctx)?;
            return Ok(match (method, r) {
                ("reversed" | "filter", v @ Value::Array(_)) => same_kind(recv, list_of(&v)),
                (_, v) => v,
            });
        }
    })
}

/// `true` if `v` is the option `name`, or a set that has it.
fn option_named(v: &Value, name: &str) -> bool {
    match v {
        Value::Native(n) => &*n.member == name,
        Value::Array(l) | Value::Set(l) => l.iter().any(|x| option_named(x, name)),
        _ => false,
    }
}

/// Order of two strings whose digits count as numbers (`2` before `10`).
pub(crate) fn compare_numeric(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a, b);
    loop {
        let digits = |s: &str| s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
        let (da, db) = (digits(a), digits(b));
        if da > 0 && db > 0 {
            let (x, rest_a) = a.split_at(da);
            let (y, rest_b) = b.split_at(db);
            let (x, y) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
            let o = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
            if o != Ordering::Equal {
                return o;
            }
            (a, b) = (rest_a, rest_b);
            continue;
        }
        let (mut ca, mut cb) = (a.chars(), b.chars());
        match (ca.next(), cb.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x != y => return x.cmp(&y),
            _ => (a, b) = (ca.as_str(), cb.as_str()),
        }
    }
}

fn list_of(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(l) | Value::Set(l) => l.0.clone(),
        _ => Vec::new(),
    }
}

/// Stable merge sort with a fallible comparator (`less(a, b)`).
pub(crate) fn sort_values(
    interp: &mut Interp,
    mut v: Vec<Value>,
    span: Span,
    ctx: &Ctx,
    less: &mut dyn FnMut(&mut Interp, &Value, &Value) -> R<bool>,
) -> R<Vec<Value>> {
    let n = v.len();
    let mut width = 1;
    let mut buf: Vec<Value> = Vec::with_capacity(n);
    while width < n {
        let mut i = 0;
        buf.clear();
        while i < n {
            let mid = (i + width).min(n);
            let end = (i + 2 * width).min(n);
            let (mut a, mut b) = (i, mid);
            while a < mid && b < end {
                interp.tick(ctx.file, span)?;
                let (Some(x), Some(y)) = (v.get(a), v.get(b)) else {
                    break;
                };
                if less(interp, y, x)? {
                    buf.push(y.clone());
                    b += 1;
                } else {
                    buf.push(x.clone());
                    a += 1;
                }
            }
            buf.extend(v.get(a..mid).unwrap_or_default().iter().cloned());
            buf.extend(v.get(b..end).unwrap_or_default().iter().cloned());
            i = end;
        }
        std::mem::swap(&mut v, &mut buf);
        width *= 2;
    }
    Ok(v)
}

fn sorted(
    interp: &mut Interp,
    values: Vec<Value>,
    by: Option<Value>,
    span: Span,
    ctx: &Ctx,
) -> R<Vec<Value>> {
    match by {
        Some(f) => sort_values(interp, values, span, ctx, &mut |i, a, b| {
            Ok(truthy(&i.call_func(
                &f,
                vec![a.clone(), b.clone()],
                span,
                ctx,
            )?))
        }),
        None => sort_values(interp, values, span, ctx, &mut |i, a, b| {
            Ok(i.order(a, b, span, ctx)? == Some(Ordering::Less))
        }),
    }
}

#[allow(clippy::too_many_lines)]
pub(crate) fn seq_method(
    interp: &mut Interp,
    recv: &Value,
    method: &str,
    args: Args,
    span: Span,
    ctx: &Ctx,
) -> R<Value> {
    // Range operations that do not enumerate (and work on `Double` bounds).
    if let Value::Range(r) = recv {
        let first = first_arg(&args);
        match (method, &first) {
            ("contains", v) if !matches!(v, Value::Func(_)) => {
                return Ok(Value::Bool(range_contains(r, v)));
            }
            ("clamped", Value::Range(limits)) => return Ok(clamp_range(r, limits)),
            _ => {}
        }
    }
    let items = elements(interp, recv, span, ctx)?;
    interp.burn(items.len() / 8, ctx.file, span)?;
    let f = args
        .first()
        .map(|(_, v)| v.clone())
        .filter(|v| matches!(v, Value::Func(_) | Value::KeyPath(_) | Value::Type(_)));
    let as_fn = |v: Value| match v {
        Value::KeyPath(k) => Value::Func(Rc::new(crate::value::Func::KeyPath(k))),
        other => other,
    };
    let f = f.map(as_fn);
    let label = first_label(&args).map(str::to_owned);
    Ok(match method {
        "contains" => match (&f, label.as_deref()) {
            (Some(f), _) => {
                for x in items {
                    if truthy(&apply(interp, f, x, span, ctx)?) {
                        return Ok(Value::Bool(true));
                    }
                }
                Value::Bool(false)
            }
            _ => {
                let needle = first_arg(&args);
                if let Value::Range(r) = recv {
                    return Ok(Value::Bool(range_contains(r, &needle)));
                }
                for x in &items {
                    if interp.equal(x, &needle, span, ctx)? {
                        return Ok(Value::Bool(true));
                    }
                }
                Value::Bool(false)
            }
        },
        "firstIndex" | "lastIndex" => {
            let n = items.len();
            let order: Vec<usize> = if method == "firstIndex" {
                (0..n).collect()
            } else {
                (0..n).rev().collect()
            };
            for i in order {
                let Some(x) = items.get(i).cloned() else {
                    continue;
                };
                let hit = match &f {
                    Some(f) => truthy(&apply(interp, f, x, span, ctx)?),
                    None => interp.equal(&x, &first_arg(&args), span, ctx)?,
                };
                if hit {
                    return Ok(int(i));
                }
            }
            Value::Nil
        }
        "first" | "last" => match &f {
            Some(f) => {
                let mut it: Box<dyn Iterator<Item = Value>> = if method == "first" {
                    Box::new(items.into_iter())
                } else {
                    Box::new(items.into_iter().rev())
                };
                loop {
                    let Some(x) = it.next() else { break Value::Nil };
                    if truthy(&apply(interp, f, x.clone(), span, ctx)?) {
                        break x;
                    }
                }
            }
            None => {
                if method == "first" {
                    items.into_iter().next().unwrap_or(Value::Nil)
                } else {
                    items.into_iter().last().unwrap_or(Value::Nil)
                }
            }
        },
        "map" | "compactMap" | "flatMap" => {
            let Some(f) = f else {
                return Ok(Value::array(items));
            };
            let mut out = Vec::with_capacity(items.len());
            for x in items {
                let y = apply(interp, &f, x, span, ctx)?;
                match method {
                    "compactMap" => {
                        if !y.is_nil() {
                            out.push(y);
                        }
                    }
                    "flatMap" => match &y {
                        Value::Array(l) | Value::Set(l) => out.extend(l.iter().cloned()),
                        Value::Nil => {}
                        _ => out.push(y),
                    },
                    _ => out.push(y),
                }
                interp.check_len(out.len(), ctx.file, span)?;
            }
            Value::array(out)
        }
        "filter" => {
            let Some(f) = f else {
                return Ok(recv.clone());
            };
            let mut out = Vec::new();
            for x in items {
                if truthy(&apply(interp, &f, x.clone(), span, ctx)?) {
                    out.push(x);
                }
            }
            same_kind(recv, out)
        }
        "reduce" => {
            let into = label.as_deref() == Some("into");
            let mut acc = first_arg(&args);
            let g = args
                .get(1)
                .map(|(_, v)| as_fn(v.clone()))
                .unwrap_or(Value::Void);
            for x in items {
                if into {
                    acc = reduce_into(interp, &g, acc, x, span, ctx)?;
                } else {
                    acc = interp.call_func(&g, vec![acc, x], span, ctx)?;
                }
            }
            acc
        }
        "forEach" => {
            if let Some(f) = f {
                for x in items {
                    apply(interp, &f, x, span, ctx)?;
                }
            }
            Value::Void
        }
        "sorted" if labeled(&args, "using").is_some() => {
            let by = match labeled(&args, "using") {
                Some(Value::Array(l)) => l.0.clone(),
                by => by.into_iter().collect(),
            };
            Value::array(interp.sorted_using(items, &by, span, ctx)?)
        }
        "sorted" => {
            let by = args
                .iter()
                .find(|(l, _)| l.as_deref() == Some("by"))
                .map(|(_, v)| as_fn(v.clone()))
                .or(f);
            Value::array(sorted(interp, items, by, span, ctx)?)
        }
        "reversed" => {
            let mut v = items;
            v.reverse();
            Value::array(v)
        }
        "enumerated" => Value::array(
            items
                .into_iter()
                .enumerate()
                .map(|(i, x)| {
                    Value::tuple(vec![
                        (Some(Rc::from("offset")), int(i)),
                        (Some(Rc::from("element")), x),
                    ])
                })
                .collect(),
        ),
        "joined" => {
            let sep = labeled(&args, "separator")
                .map(|v| crate::describe::description(&v))
                .unwrap_or_default();
            if items.iter().all(|x| matches!(x, Value::Array(_))) && !items.is_empty() {
                let mut out = Vec::new();
                for x in items {
                    out.extend(list_of(&x));
                }
                return Ok(Value::array(out));
            }
            let mut out = String::new();
            for (i, x) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(&sep);
                }
                out.push_str(&interp.describe(x, ctx, span)?);
                interp.check_str(out.len(), ctx.file, span)?;
            }
            Value::str(&out)
        }
        "prefix" | "suffix" | "dropFirst" | "dropLast" | "drop" => {
            if let Some(f) = &f {
                // `prefix(while:)` / `drop(while:)`.
                let mut n = 0;
                for x in &items {
                    if !truthy(&apply(interp, f, x.clone(), span, ctx)?) {
                        break;
                    }
                    n += 1;
                }
                let v: Vec<Value> = if method == "prefix" {
                    items.into_iter().take(n).collect()
                } else {
                    items.into_iter().skip(n).collect()
                };
                return Ok(Value::array(v));
            }
            let n = if args.is_empty() {
                1
            } else {
                to_int(&first_arg(&args)).unwrap_or(0)
            };
            let n = usize::try_from(n.max(0)).unwrap_or(0);
            let len = items.len();
            Value::array(match method {
                "prefix" => items.into_iter().take(n).collect(),
                "suffix" => items.into_iter().skip(len.saturating_sub(n)).collect(),
                "dropFirst" => items.into_iter().skip(n).collect(),
                _ => items.into_iter().take(len.saturating_sub(n)).collect(),
            })
        }
        "min" | "max" => {
            // `max(by:)`, `max { … }` (trailing closure) or `max()`.
            let by = f.clone();
            let mut best: Option<Value> = None;
            for x in items {
                best = Some(match best {
                    None => x,
                    Some(b) => {
                        // Swift keeps the first of equal elements: `min` replaces when
                        // `x < best`, `max` when `best < x`.
                        let (lhs, rhs) = if method == "min" { (&x, &b) } else { (&b, &x) };
                        let less = match &by {
                            Some(f) => truthy(&interp.call_func(
                                f,
                                vec![lhs.clone(), rhs.clone()],
                                span,
                                ctx,
                            )?),
                            None => interp.order(lhs, rhs, span, ctx)? == Some(Ordering::Less),
                        };
                        if less { x } else { b }
                    }
                });
            }
            best.unwrap_or(Value::Nil)
        }
        "allSatisfy" => {
            let Some(f) = f else {
                return Ok(Value::Bool(true));
            };
            for x in items {
                if !truthy(&apply(interp, &f, x, span, ctx)?) {
                    return Ok(Value::Bool(false));
                }
            }
            Value::Bool(true)
        }
        "count" => {
            // `count(where:)`.
            let Some(f) = f else {
                return Ok(int(items.len()));
            };
            let mut n = 0;
            for x in items {
                if truthy(&apply(interp, &f, x, span, ctx)?) {
                    n += 1;
                }
            }
            int(n)
        }
        "shuffled" => {
            let source = crate::random::Source::of(&args);
            Value::array(source.shuffle(interp, items, span, ctx)?)
        }
        "randomElement" => {
            if items.is_empty() {
                Value::Nil
            } else {
                let len = u64::try_from(items.len()).unwrap_or(1);
                let source = crate::random::Source::of(&args);
                let i = usize::try_from(source.below(interp, len, span, ctx)?).unwrap_or(0);
                items.get(i).cloned().unwrap_or(Value::Nil)
            }
        }
        "elementsEqual" | "starts" => {
            let other = elements(interp, &first_arg(&args), span, ctx)?;
            if method == "starts" {
                if other.len() > items.len() {
                    return Ok(Value::Bool(false));
                }
                for (a, b) in items.iter().zip(&other) {
                    if !interp.equal(a, b, span, ctx)? {
                        return Ok(Value::Bool(false));
                    }
                }
                Value::Bool(true)
            } else {
                if other.len() != items.len() {
                    return Ok(Value::Bool(false));
                }
                for (a, b) in items.iter().zip(&other) {
                    if !interp.equal(a, b, span, ctx)? {
                        return Ok(Value::Bool(false));
                    }
                }
                Value::Bool(true)
            }
        }
        "split" => {
            let sep = labeled(&args, "separator").unwrap_or_else(|| first_arg(&args));
            let mut out = Vec::new();
            let mut cur = Vec::new();
            for x in items {
                let hit = match &f {
                    Some(f) => truthy(&apply(interp, f, x.clone(), span, ctx)?),
                    None => interp.equal(&x, &sep, span, ctx)?,
                };
                if hit {
                    if !cur.is_empty() {
                        out.push(Value::array(std::mem::take(&mut cur)));
                    }
                } else {
                    cur.push(x);
                }
            }
            if !cur.is_empty() {
                out.push(Value::array(cur));
            }
            Value::array(out)
        }
        "chunked" => {
            let n = labeled(&args, "into")
                .and_then(|v| to_int(&v))
                .unwrap_or(1)
                .max(1);
            let n = usize::try_from(n).unwrap_or(1);
            Value::array(items.chunks(n).map(|c| Value::array(c.to_vec())).collect())
        }
        "lazy" => recv.clone(),
        "formatted" => {
            let text = match args.first() {
                Some((_, style)) => interp.format_with_style(&Value::array(items), style),
                None => {
                    let mut words = Vec::with_capacity(items.len());
                    for x in &items {
                        words.push(interp.describe(x, ctx, span)?);
                    }
                    crate::formatters::list(&words, "and")
                }
            };
            Value::str(&text)
        }
        "union"
        | "intersection"
        | "subtracting"
        | "symmetricDifference"
        | "isSubset"
        | "isSuperset"
        | "isDisjoint" => {
            let other = elements(interp, &first_arg(&args), span, ctx)?;
            let has =
                |set: &[Value], x: &Value| set.iter().any(|y| crate::value::values_equal(x, y));
            let set = |v: Vec<Value>| Value::Set(Rc::new(List(dedup(v))));
            match method {
                "union" => {
                    let mut v = items;
                    v.extend(other);
                    set(v)
                }
                "intersection" => set(items.into_iter().filter(|x| has(&other, x)).collect()),
                "subtracting" => set(items.into_iter().filter(|x| !has(&other, x)).collect()),
                "symmetricDifference" => {
                    let mut v: Vec<Value> =
                        items.iter().filter(|x| !has(&other, x)).cloned().collect();
                    v.extend(other.iter().filter(|x| !has(&items, x)).cloned());
                    set(v)
                }
                "isSubset" => Value::Bool(items.iter().all(|x| has(&other, x))),
                "isSuperset" => Value::Bool(other.iter().all(|x| has(&items, x))),
                _ => Value::Bool(!items.iter().any(|x| has(&other, x))),
            }
        }
        _ => interp.opaque(
            ctx.file,
            span,
            "runtime.unknown-member",
            format!("`{method}` is not supported on {}.", recv.type_name()),
        ),
    })
}

/// `reduce(into:)`: the closure mutates its first (`inout`) parameter.
fn reduce_into(
    interp: &mut Interp,
    f: &Value,
    acc: Value,
    x: Value,
    span: Span,
    ctx: &Ctx,
) -> R<Value> {
    let Value::Func(func) = f else {
        return Ok(acc);
    };
    let crate::value::Func::Closure(c) = &**func else {
        let _ = interp.call_func(f, vec![acc.clone(), x], span, ctx)?;
        return Ok(acc);
    };
    // Bind the accumulator as a variable of a scope the closure body can assign to.
    let holder = crate::value::Scope::child(&c.env);
    let name = match &c.code.params {
        Some(ps) => ps
            .first()
            .map_or_else(|| "$0".to_owned(), |p| p.name.name.clone()),
        None => "$0".to_owned(),
    };
    holder.define(&name, acc);
    let closure = crate::value::ClosureFn {
        code: Rc::clone(&c.code),
        env: Rc::clone(&holder),
        file: c.file,
        builder: c.builder,
        self_ty: c.self_ty.clone(),
        result: c.result.clone(),
    };
    // The closure redefines its parameters in a child scope; pass the accumulator through
    // the holder by giving the parameter a fresh name binding that shadows only reads.
    let r = invoke_inout(interp, &closure, &name, x, span);
    r?;
    Ok(holder.take_here(&name).map_or(Value::Void, |(v, _)| v))
}

/// Runs a two-parameter closure whose first parameter is `inout` and lives in `env`.
fn invoke_inout(
    interp: &mut Interp,
    c: &crate::value::ClosureFn,
    acc_name: &str,
    x: Value,
    span: Span,
) -> R<Value> {
    interp.enter_call(c.file, span)?;
    let scope = crate::value::Scope::child(&c.env);
    match &c.code.params {
        Some(ps) => {
            if let Some(p) = ps.get(1)
                && p.name.name != "_"
            {
                scope.define(p.name.as_str(), x);
            }
        }
        None => scope.define("$1", x),
    }
    let _ = acc_name;
    let ctx = Ctx {
        scope,
        file: c.file,
        ty: c.self_ty.clone(),
        ret: None,
    };
    let r = interp.exec_body(&c.code.body, &ctx);
    interp.leave_call();
    r
}

fn dict_method(
    interp: &mut Interp,
    recv: &Value,
    method: &str,
    args: Args,
    span: Span,
    ctx: &Ctx,
) -> R<Value> {
    let Value::Dict(d) = recv else {
        return Ok(Value::Void);
    };
    let d = Rc::clone(d);
    let f = args
        .first()
        .map(|(_, v)| v.clone())
        .filter(|v| matches!(v, Value::Func(_)));
    Ok(match method {
        "mapValues" | "compactMapValues" => {
            let Some(f) = f else {
                return Ok(recv.clone());
            };
            let mut out = Dict::default();
            for (k, v) in &d.entries {
                let y = apply(interp, &f, v.clone(), span, ctx)?;
                if method == "mapValues" || !y.is_nil() {
                    out.entries.push((k.clone(), y));
                }
            }
            Value::Dict(Rc::new(out))
        }
        "filter" => {
            let Some(f) = f else {
                return Ok(recv.clone());
            };
            let mut out = Dict::default();
            for (k, v) in &d.entries {
                if truthy(&apply(interp, &f, pair(k.clone(), v.clone()), span, ctx)?) {
                    out.entries.push((k.clone(), v.clone()));
                }
            }
            Value::Dict(Rc::new(out))
        }
        "merging" => {
            let mut out = (*d).clone();
            merge_into(
                interp,
                &mut out,
                &first_arg(&args),
                args.get(1).map(|(_, v)| v.clone()),
                span,
                ctx,
            )?;
            Value::Dict(Rc::new(out))
        }
        "index" => {
            let key = labeled(&args, "forKey").unwrap_or_else(|| first_arg(&args));
            d.find(&key).map_or(Value::Nil, int)
        }
        _ => {
            let pairs = Value::array(
                d.entries
                    .iter()
                    .map(|(k, v)| pair(k.clone(), v.clone()))
                    .collect(),
            );
            return seq_method(interp, &pairs, method, args, span, ctx);
        }
    })
}

fn merge_into(
    interp: &mut Interp,
    d: &mut Dict,
    other: &Value,
    combine: Option<Value>,
    span: Span,
    ctx: &Ctx,
) -> R<()> {
    let entries: Vec<(Value, Value)> = match other {
        Value::Dict(o) => o.entries.clone(),
        Value::Array(l) => l
            .iter()
            .filter_map(|p| match p {
                Value::Tuple(t) => Some((t.0.first()?.1.clone(), t.0.get(1)?.1.clone())),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    for (k, v) in entries {
        let new = match (d.get(&k).cloned(), &combine) {
            (Some(old), Some(f)) => interp.call_func(f, vec![old, v], span, ctx)?,
            _ => v,
        };
        d.insert(k, new);
    }
    Ok(())
}

/// Calls a mutating builtin on the value in `slot`.
#[allow(clippy::too_many_lines)]
pub(crate) fn call_mut(
    interp: &mut Interp,
    name: &str,
    slot: &mut Value,
    args: Args,
    span: Span,
    ctx: &Ctx,
) -> R<Value> {
    let (kind, method) = name.split_once('.').unwrap_or(("", name));
    let file = ctx.file;
    let oob = |interp: &Interp, i: i64, len: usize| {
        interp.fault(
            file,
            span,
            "runtime.fault",
            format!("Index {i} out of range (count {len})."),
        )
    };
    match (kind, &mut *slot) {
        ("Bool", Value::Bool(b)) => {
            *b = !*b;
            Ok(Value::Void)
        }
        ("Data", Value::Data(d)) => {
            let more = crate::data::bytes_of(&first_arg(&args))
                .or_else(|| match first_arg(&args) {
                    Value::Int(i) => u8::try_from(i).ok().map(|b| vec![b]),
                    _ => None,
                })
                .unwrap_or_default();
            interp.check_str(d.len() + more.len(), file, span)?;
            *slot = Value::data(&[&**d, &*more].concat());
            Ok(Value::Void)
        }
        ("Double", Value::Double(d)) => {
            *d = round_rule(*d, args.first().map(|(_, v)| v));
            Ok(Value::Void)
        }
        ("String", Value::Str(s)) => {
            let mut text = s.to_string();
            let r = match method {
                "append" => {
                    text.push_str(&match first_arg(&args) {
                        Value::Str(x) => x.to_string(),
                        Value::Array(l) => l.iter().filter_map(str_of).collect(),
                        other => crate::describe::description(&other),
                    });
                    interp.check_str(text.len(), file, span)?;
                    Value::Void
                }
                "replace" => {
                    let new =
                        string_method(interp, &Value::str(&text), "replacing", args, span, ctx)?;
                    text = crate::describe::description(&new);
                    Value::Void
                }
                "removeAll" => {
                    if let Some(f) = args.first().map(|(_, v)| v.clone()) {
                        let mut kept = String::new();
                        for c in text.chars() {
                            let cv = Value::str(c.encode_utf8(&mut [0u8; 4]));
                            if !truthy(&apply(interp, &f, cv, span, ctx)?) {
                                kept.push(c);
                            }
                        }
                        text = kept;
                    } else {
                        text.clear();
                    }
                    Value::Void
                }
                "removeLast" | "removeFirst" => {
                    let c = if method == "removeLast" {
                        text.pop()
                    } else if text.is_empty() {
                        None
                    } else {
                        Some(text.remove(0))
                    };
                    match c {
                        Some(c) => Value::str(c.encode_utf8(&mut [0u8; 4])),
                        None => {
                            return Err(interp.fault(
                                file,
                                span,
                                "runtime.fault",
                                "Cannot remove from an empty string.",
                            ));
                        }
                    }
                }
                "insert" => {
                    let at = labeled(&args, "at").and_then(|v| to_int(&v)).unwrap_or(0);
                    let ins = crate::describe::description(&first_arg(&args));
                    let byte = text
                        .char_indices()
                        .nth(usize::try_from(at).unwrap_or(0))
                        .map_or(text.len(), |(b, _)| b);
                    text.insert_str(byte, &ins);
                    Value::Void
                }
                _ => Value::Void,
            };
            *slot = Value::str(&text);
            Ok(r)
        }
        ("Array", Value::Array(l)) => {
            let list = Rc::make_mut(l);
            let r = match method {
                "append" => {
                    match labeled(&args, "contentsOf") {
                        Some(other) => {
                            let more = elements(interp, &other, span, ctx)?;
                            list.extend(more);
                        }
                        None => list.push(first_arg(&args)),
                    }
                    interp.check_len(list.len(), file, span)?;
                    Value::Void
                }
                "insert" => {
                    let at = labeled(&args, "at").and_then(|v| to_int(&v)).unwrap_or(0);
                    let len = list.len();
                    let Some(i) = usize::try_from(at).ok().filter(|i| *i <= len) else {
                        return Err(oob(interp, at, len));
                    };
                    match first_label(&args) {
                        Some("contentsOf") => {
                            let more = elements(interp, &first_arg(&args), span, ctx)?;
                            for (k, v) in more.into_iter().enumerate() {
                                list.insert(i + k, v);
                            }
                        }
                        _ => list.insert(i, first_arg(&args)),
                    }
                    Value::Void
                }
                "remove" => {
                    if let Some(offsets) = labeled(&args, "atOffsets") {
                        let mut idx: Vec<i64> =
                            list_of(&offsets).iter().filter_map(to_int).collect();
                        idx.sort_unstable();
                        idx.dedup();
                        for i in idx.into_iter().rev() {
                            if let Ok(i) = usize::try_from(i)
                                && i < list.len()
                            {
                                list.remove(i);
                            }
                        }
                        Value::Void
                    } else {
                        let at = labeled(&args, "at").and_then(|v| to_int(&v)).unwrap_or(0);
                        let len = list.len();
                        match usize::try_from(at).ok().filter(|i| *i < len) {
                            Some(i) => list.remove(i),
                            None => return Err(oob(interp, at, len)),
                        }
                    }
                }
                "removeFirst" | "removeLast" => {
                    let n = args.first().and_then(|(_, v)| to_int(v));
                    if list.is_empty()
                        || n.is_some_and(|n| usize::try_from(n).map_or(true, |n| n > list.len()))
                    {
                        return Err(interp.fault(
                            file,
                            span,
                            "runtime.fault",
                            "Cannot remove from an empty collection.",
                        ));
                    }
                    match n {
                        Some(n) => {
                            let n = usize::try_from(n).unwrap_or(0);
                            if method == "removeFirst" {
                                list.drain(..n);
                            } else {
                                let len = list.len();
                                list.truncate(len - n);
                            }
                            Value::Void
                        }
                        None => {
                            if method == "removeFirst" {
                                list.remove(0)
                            } else {
                                list.pop().unwrap_or(Value::Void)
                            }
                        }
                    }
                }
                "popLast" => list.pop().unwrap_or(Value::Nil),
                "removeAll" => {
                    match args.first().map(|(_, v)| v.clone()) {
                        Some(f @ Value::Func(_)) => {
                            let old = std::mem::take(&mut list.0);
                            let mut kept = Vec::with_capacity(old.len());
                            for x in old {
                                if !truthy(&apply(interp, &f, x.clone(), span, ctx)?) {
                                    kept.push(x);
                                }
                            }
                            list.0 = kept;
                        }
                        _ => list.clear(),
                    }
                    Value::Void
                }
                "removeSubrange" => {
                    if let Value::Range(r) = first_arg(&args)
                        && let Some((lo, hi)) = r.int_bounds()
                    {
                        let len = list.len();
                        let (Ok(lo), Ok(hi)) = (usize::try_from(lo), usize::try_from(hi)) else {
                            return Err(oob(interp, lo, len));
                        };
                        if lo > hi || hi > len {
                            return Err(oob(interp, i64::try_from(hi).unwrap_or(0), len));
                        }
                        list.drain(lo..hi);
                    }
                    Value::Void
                }
                "sort" => {
                    let by = args.first().map(|(_, v)| v.clone());
                    let items = std::mem::take(&mut list.0);
                    list.0 = sorted(interp, items, by, span, ctx)?;
                    Value::Void
                }
                "reverse" => {
                    list.reverse();
                    Value::Void
                }
                "shuffle" => {
                    let items = std::mem::take(&mut list.0);
                    let source = crate::random::Source::of(&args);
                    list.0 = source.shuffle(interp, items, span, ctx)?;
                    Value::Void
                }
                "swapAt" => {
                    let a = to_int(&arg(&args, 0)).unwrap_or(0);
                    let b = to_int(&arg(&args, 1)).unwrap_or(0);
                    let len = list.len();
                    match (
                        usize::try_from(a).ok().filter(|i| *i < len),
                        usize::try_from(b).ok().filter(|i| *i < len),
                    ) {
                        (Some(x), Some(y)) => list.swap(x, y),
                        _ => return Err(oob(interp, a.max(b), len)),
                    }
                    Value::Void
                }
                "move" => {
                    let from: Vec<usize> = labeled(&args, "fromOffsets")
                        .map(|v| {
                            list_of(&v)
                                .iter()
                                .filter_map(to_int)
                                .filter_map(|i| usize::try_from(i).ok())
                                .collect()
                        })
                        .unwrap_or_default();
                    let to = labeled(&args, "toOffset")
                        .and_then(|v| to_int(&v))
                        .unwrap_or(0);
                    let mut to = usize::try_from(to).unwrap_or(0);
                    let mut moved = Vec::new();
                    let mut sorted_from = from;
                    sorted_from.sort_unstable();
                    sorted_from.dedup();
                    for &i in sorted_from.iter().rev() {
                        if i < list.len() {
                            moved.push(list.remove(i));
                            if i < to {
                                to -= 1;
                            }
                        }
                    }
                    moved.reverse();
                    let to = to.min(list.len());
                    for (k, v) in moved.into_iter().enumerate() {
                        list.insert(to + k, v);
                    }
                    Value::Void
                }
                _ => Value::Void,
            };
            Ok(r)
        }
        ("Set", Value::Set(l)) => {
            let list = Rc::make_mut(l);
            let x = first_arg(&args);
            let pos = list.iter().position(|y| crate::value::values_equal(y, &x));
            Ok(match method {
                "insert" | "update" => {
                    let inserted = pos.is_none();
                    if inserted {
                        list.push(x.clone());
                    }
                    Value::tuple(vec![
                        (Some(Rc::from("inserted")), Value::Bool(inserted)),
                        (Some(Rc::from("memberAfterInsert")), x),
                    ])
                }
                "remove" => match pos {
                    Some(i) => list.remove(i),
                    None => Value::Nil,
                },
                "toggle" => {
                    match pos {
                        Some(i) => {
                            list.remove(i);
                        }
                        None => list.push(x),
                    }
                    Value::Void
                }
                "popFirst" => {
                    if list.is_empty() {
                        Value::Nil
                    } else {
                        list.remove(0)
                    }
                }
                "removeAll" => {
                    list.clear();
                    Value::Void
                }
                "formUnion" | "subtract" | "formIntersection" => {
                    let other = elements(interp, &x, span, ctx)?;
                    let has = |set: &[Value], v: &Value| {
                        set.iter().any(|y| crate::value::values_equal(v, y))
                    };
                    match method {
                        "formUnion" => {
                            for v in other {
                                if !has(list, &v) {
                                    list.push(v);
                                }
                            }
                        }
                        "subtract" => list.retain(|v| !has(&other, v)),
                        _ => list.retain(|v| has(&other, v)),
                    }
                    Value::Void
                }
                _ => Value::Void,
            })
        }
        ("Dictionary", Value::Dict(d)) => {
            let dict = Rc::make_mut(d);
            Ok(match method {
                "updateValue" => {
                    let key = labeled(&args, "forKey").unwrap_or(Value::Void);
                    let old = dict.get(&key).cloned().unwrap_or(Value::Nil);
                    dict.insert(key, first_arg(&args));
                    old
                }
                "removeValue" => {
                    let key = labeled(&args, "forKey").unwrap_or_else(|| first_arg(&args));
                    dict.remove(&key).unwrap_or(Value::Nil)
                }
                "removeAll" => {
                    dict.entries.clear();
                    Value::Void
                }
                "merge" => {
                    let combine = args.get(1).map(|(_, v)| v.clone());
                    merge_into(interp, dict, &first_arg(&args), combine, span, ctx)?;
                    Value::Void
                }
                _ => Value::Void,
            })
        }
        (_, Value::Opaque(_)) => Ok(Value::Void),
        _ => {
            let recv = slot.clone();
            call(
                interp,
                &format!("{kind}.{method}"),
                Some(&recv),
                args,
                span,
                ctx,
                None,
            )
            .or_else(|e| match e {
                Flow::Fault(_) => Ok(Value::Void),
                other => Err(other),
            })
        }
    }
}

/// `recv[index]` for built-in collections.
pub(crate) fn subscript(
    interp: &mut Interp,
    recv: &Value,
    index: &Value,
    span: Span,
    ctx: &Ctx,
) -> R<Value> {
    let file = ctx.file;
    match (recv, index) {
        // `subview[Key.self]` in a custom `Layout`: the `.layoutValue` of that subview.
        (Value::Native(n), key) if &*n.ty == "LayoutSubview" => {
            let name = interp.type_name_of(key);
            let set = n.arg("_values").and_then(|pairs| match pairs {
                Value::Array(l) => l.iter().find_map(|pair| match pair {
                    Value::Array(kv) => match (kv.first(), kv.get(1)) {
                        (Some(Value::Str(k)), Some(v)) if name.as_deref() == Some(&**k) => {
                            Some(v.clone())
                        }
                        _ => None,
                    },
                    _ => None,
                }),
                _ => None,
            });
            match set {
                Some(v) => Ok(v),
                None => interp.prelude_call("_layoutDefault", vec![key.clone()], span, ctx),
            }
        }
        (Value::Array(l), Value::Int(i)) => match usize::try_from(*i).ok().and_then(|i| l.get(i)) {
            Some(v) => Ok(v.clone()),
            None => Err(interp.fault(
                file,
                span,
                "runtime.fault",
                format!("Index {i} out of range (count {}).", l.len()),
            )),
        },
        (Value::Array(l), Value::Range(r)) => {
            let (lo, hi) = slice_bounds(r, l.len());
            match l.get(lo..hi) {
                Some(s) if lo <= hi => Ok(Value::array(s.to_vec())),
                _ => Err(interp.fault(file, span, "runtime.fault", "Array slice out of range.")),
            }
        }
        (Value::Data(d), Value::Int(i)) => match usize::try_from(*i).ok().and_then(|i| d.get(i)) {
            Some(b) => Ok(Value::Int(i64::from(*b))),
            None => Err(interp.fault(
                file,
                span,
                "runtime.fault",
                format!("Index {i} out of range (count {}).", d.len()),
            )),
        },
        (Value::Data(d), Value::Range(r)) => {
            let (lo, hi) = slice_bounds(r, d.len());
            match d.get(lo..hi) {
                Some(s) if lo <= hi => Ok(Value::data(s)),
                _ => Err(interp.fault(file, span, "runtime.fault", "Data slice out of range.")),
            }
        }
        (Value::Str(s), Value::Int(i)) => match usize::try_from(*i)
            .ok()
            .and_then(|i| crate::chars::graphemes(s).get(i).copied())
        {
            Some(c) => Ok(Value::str(c)),
            None => Err(interp.fault(
                file,
                span,
                "runtime.fault",
                "String index is out of bounds.",
            )),
        },
        (Value::Str(s), Value::Range(r)) => {
            let cs = crate::chars::graphemes(s);
            let count = cs.len();
            let (lo, hi) = slice_bounds(r, count);
            if lo > hi || hi > count {
                return Err(interp.fault(
                    file,
                    span,
                    "runtime.fault",
                    "String index is out of bounds.",
                ));
            }
            let sub: String = cs.iter().skip(lo).take(hi - lo).copied().collect();
            Ok(Value::str(&sub))
        }
        (Value::Tuple(t), Value::Int(i)) => Ok(usize::try_from(*i)
            .ok()
            .and_then(|i| t.0.get(i))
            .map_or(Value::Nil, |(_, v)| v.clone())),
        (Value::Opaque(_), _) => Ok(recv.clone()),
        (_, Value::Opaque(_)) => Ok(index.clone()),
        (Value::Native(p), Value::Native(a)) if &*p.ty == "GeometryProxy" && &*a.ty == "Anchor" => {
            Ok(Interp::anchor_in_proxy(p, a).unwrap_or(Value::Nil))
        }
        _ => Ok(interp.opaque(
            file,
            span,
            "runtime.unsupported",
            format!(
                "Subscript of {} with {} is not supported.",
                recv.type_name(),
                index.type_name()
            ),
        )),
    }
}

fn slice_bounds(r: &RangeValue, len: usize) -> (usize, usize) {
    let lo = match &r.lower {
        Some(Value::Int(i)) => usize::try_from(*i).unwrap_or(usize::MAX),
        _ => 0,
    };
    let hi = match &r.upper {
        Some(Value::Int(i)) => {
            let h = usize::try_from(*i).unwrap_or(usize::MAX);
            if r.closed { h.saturating_add(1) } else { h }
        }
        _ => len,
    };
    (lo, hi)
}

/// Initializers of standard types (`Int("42")`, `String(format:)`, `Array(repeating:count:)`).
#[allow(clippy::too_many_lines)]
pub(crate) fn construct(
    interp: &mut Interp,
    name: &str,
    args: Vec<CallArg<'_>>,
    span: Span,
    ctx: &Ctx,
) -> R<Value> {
    let mut values: Args = Vec::with_capacity(args.len());
    for a in args {
        let v = match a.src {
            ArgSrc::Value(v) => v,
            ArgSrc::Closure(c) => interp.eval_closure(c, ctx, false),
            ArgSrc::Expr(e) => {
                let exp = match (name, a.label.as_deref()) {
                    (n, _) if swiftpeek_api::is_float_name(n) => Some(Ty::named("Double")),
                    // `String(format: .Tabs.title, n)`: a constant of an extension of `String`.
                    ("String", Some("format" | "repeating")) => Some(Ty::named("String")),
                    ("Date", Some("since")) => Some(Ty::named("Date")),
                    ("Calendar", Some("identifier")) => Some(Ty::named("Calendar.Identifier")),
                    ("String" | "Data", Some("encoding" | "using")) => {
                        Some(Ty::named("String.Encoding"))
                    }
                    ("Data", Some("options")) => Some(Ty::named("Data.Options")),
                    _ => None,
                };
                interp.eval(e, ctx, exp.as_ref())?
            }
        };
        values.push((a.label, v));
    }
    let args = values;
    let file = ctx.file;
    let label = first_label(&args).map(str::to_owned);
    let v = first_arg(&args);
    if v.is_opaque() {
        return Ok(v);
    }
    Ok(match name {
        n if swiftpeek_api::is_int_name(n) => match (&v, label.as_deref()) {
            (Value::Int(_) | Value::UInt(_), Some("truncatingIfNeeded" | "bitPattern")) => {
                crate::ops::fit_int(&v, n).unwrap_or(v)
            }
            (Value::UInt(_), l) if !matches!(n, "UInt" | "UInt64") => {
                if l == Some("exactly") {
                    Value::Nil
                } else {
                    return Err(interp.fault(
                        file,
                        span,
                        "runtime.fault",
                        format!("Not enough bits to represent the passed value in {n}."),
                    ));
                }
            }
            (Value::Int(i), _) => Value::Int(*i),
            (Value::UInt(u), _) => Value::UInt(*u),
            (Value::Double(d), Some("exactly")) => {
                if d.fract() == 0.0 && d.is_finite() {
                    to_int(&v).map_or(Value::Nil, Value::Int)
                } else {
                    Value::Nil
                }
            }
            // `UInt64(random * Double(UInt64.max))`
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            (Value::Double(d), _)
                if matches!(n, "UInt" | "UInt64")
                    && (0.0..18_446_744_073_709_551_616.0).contains(d) =>
            {
                crate::ops::unsigned(*d as u64)
            }
            (Value::Double(d), _) => {
                if !d.is_finite() || d.abs() >= 9.223_372_036_854_776e18 {
                    return Err(interp.fault(
                        file,
                        span,
                        "runtime.fault",
                        format!("Double value {d} cannot be converted to Int."),
                    ));
                }
                to_int(&v).map_or(Value::Nil, Value::Int)
            }
            (Value::Str(s), _) => {
                let radix = labeled(&args, "radix")
                    .and_then(|r| to_int(&r))
                    .unwrap_or(10);
                let radix = u32::try_from(radix).unwrap_or(10).clamp(2, 36);
                let digits = s.strip_prefix('+').unwrap_or(s);
                i64::from_str_radix(digits, radix)
                    .map(Value::Int)
                    .or_else(|_| u64::from_str_radix(digits, radix).map(crate::ops::unsigned))
                    .ok()
                    .filter(|v| matches!(v, Value::Int(_)) || matches!(n, "UInt" | "UInt64"))
                    .unwrap_or(Value::Nil)
            }
            (Value::Bool(b), _) => Value::Int(i64::from(*b)),
            (Value::Decimal(d), _) => d.to_int().map_or(Value::Nil, Value::Int),
            (Value::Nil, _) => Value::Nil,
            _ => Value::Void,
        },
        n if swiftpeek_api::is_float_name(n) => match &v {
            Value::Int(i) => Value::Double(to_f64(*i)),
            Value::UInt(_) => Value::Double(as_f64(&v).unwrap_or(0.0)),
            Value::Double(d) => Value::Double(*d),
            Value::Decimal(d) => Value::Double(d.to_f64()),
            Value::Str(s) => s.trim().parse::<f64>().map_or(Value::Nil, Value::Double),
            Value::Void => Value::Double(0.0),
            _ => Value::Nil,
        },
        "Decimal" | "NSDecimalNumber" => {
            let exponent = labeled(&args, "exponent").and_then(|v| to_int(&v));
            let digits = labeled(&args, "significand").or_else(|| labeled(&args, "mantissa"));
            let number = |v: &Value| match v {
                Value::Decimal(d) => Some(**d),
                Value::Int(i) => Some(Dec::from_int(*i)),
                Value::Double(d) => Dec::from_f64(*d),
                Value::Str(s) => s.trim().parse::<Dec>().ok(),
                Value::Void => Some(Dec::ZERO),
                _ => None,
            };
            let d = match (digits, exponent) {
                (Some(m), Some(e)) => number(&m).and_then(|m| {
                    let ten = Dec::from_int(10);
                    let p = ten.pow(u32::try_from(e.unsigned_abs()).ok()?)?;
                    if e < 0 {
                        m.checked_div(p)
                    } else {
                        m.checked_mul(p)
                    }
                }),
                _ => number(&v),
            };
            let minus = matches!(&v, Value::Native(n) if &*n.member == "minus");
            d.map_or(Value::Nil, |d| {
                Value::decimal(if minus { d.negated() } else { d })
            })
        }
        // Bridged types: the Swift value itself.
        "NSNumber" | "AnyHashable" => v,
        "NSString" | "LocalizedStringResource" | "LocalizedStringKey" => {
            let v = labeled(&args, "defaultValue").unwrap_or(v);
            match &v {
                // `LocalizedStringKey(answer)`, `Text(.init(answer))`: the Markdown of a string.
                Value::Str(s) if name != "NSString" && !crate::markdown::is_marked(s) => {
                    Value::str(&crate::markdown::localized(s, &[]))
                }
                Value::Str(_) => v,
                Value::Void => Value::str(""),
                other => Value::str(&interp.describe(other, ctx, span)?),
            }
        }
        "Data" => match (label.as_deref(), &v) {
            (Some("base64Encoded"), v) => crate::data::bytes_of(v)
                .and_then(|b| crate::data::from_base64(&String::from_utf8_lossy(&b)))
                .map_or(Value::Nil, |b| Value::data(&b)),
            (Some("contentsOf"), _) => interp.read_resource(&v, span, ctx)?,
            (Some("repeating"), Value::Int(b)) => {
                let n = labeled(&args, "count")
                    .and_then(|c| to_int(&c))
                    .unwrap_or(0);
                let n = usize::try_from(n).unwrap_or(0);
                interp.check_str(n, file, span)?;
                Value::data(&vec![u8::try_from(*b).unwrap_or(0); n])
            }
            (Some("count"), Value::Int(n)) => {
                let n = usize::try_from(*n).unwrap_or(0);
                interp.check_str(n, file, span)?;
                Value::data(&vec![0; n])
            }
            (_, Value::Range(_)) => {
                let items = Value::array(elements(interp, &v, span, ctx)?);
                crate::data::bytes_of(&items).map_or(Value::Nil, |b| Value::data(&b))
            }
            _ => crate::data::bytes_of(&v).map_or(Value::Nil, |b| Value::data(&b)),
        },
        "UnicodeScalar" => match &v {
            Value::Int(i) => u32::try_from(*i)
                .ok()
                .and_then(char::from_u32)
                .map_or(Value::Nil, |c| Value::str(c.encode_utf8(&mut [0u8; 4]))),
            Value::Str(s) => s
                .chars()
                .next()
                .map_or(Value::Nil, |c| Value::str(c.encode_utf8(&mut [0u8; 4]))),
            _ => Value::Nil,
        },
        "String" | "Substring" | "Character" => {
            match (label.as_deref(), &v) {
                // The text of the key: no strings file is read.
                (Some("localized"), _) => {
                    let v = labeled(&args, "defaultValue").unwrap_or(v);
                    let text = interp.describe(&v, ctx, span)?;
                    return Ok(Value::str(&crate::markdown::unmarked(&text)));
                }
                (Some("data" | "decoding" | "bytes" | "validatingUTF8" | "cString"), _) => {
                    let Some(bytes) = crate::data::bytes_of(&v) else {
                        return Ok(Value::Nil);
                    };
                    return Ok(match String::from_utf8(bytes) {
                        Ok(s) => Value::str(&s),
                        Err(e) if label.as_deref() == Some("decoding") => {
                            Value::str(&String::from_utf8_lossy(e.as_bytes()))
                        }
                        Err(_) => Value::Nil,
                    });
                }
                (Some("contentsOf" | "contentsOfFile"), _) => {
                    let data = interp.read_resource(&v, span, ctx)?;
                    let bytes = crate::data::bytes_of(&data).unwrap_or_default();
                    return Ok(Value::str(&String::from_utf8_lossy(&bytes)));
                }
                _ => {}
            }
            if let Some(fmt) = labeled(&args, "format") {
                let rest: Vec<Value> = args.iter().skip(1).map(|(_, v)| v.clone()).collect();
                let rest = match rest.as_slice() {
                    [Value::Array(l)]
                        if label.as_deref() == Some("format")
                            && args
                                .get(1)
                                .is_some_and(|(l, _)| l.as_deref() == Some("arguments")) =>
                    {
                        l.0.clone()
                    }
                    _ => rest,
                };
                return Ok(Value::str(&crate::format::sprintf(
                    str_of(&fmt).unwrap_or(""),
                    &rest,
                )));
            }
            if let Some(n) = labeled(&args, "count") {
                let n = usize::try_from(to_int(&n).unwrap_or(0).max(0)).unwrap_or(0);
                let unit = crate::describe::description(&v);
                interp.check_str(unit.len().saturating_mul(n), file, span)?;
                return Ok(Value::str(&unit.repeat(n)));
            }
            if let (Value::Int(i), Some(r)) = (&v, labeled(&args, "radix")) {
                return Ok(Value::str(&radix_string(*i, to_int(&r).unwrap_or(10))));
            }
            match (&v, label.as_deref()) {
                (Value::Void, _) => Value::str(""),
                (_, Some("reflecting")) => Value::str(&crate::describe::debug_text(&v)),
                (Value::Array(l), None) if l.iter().all(|x| matches!(x, Value::Str(_))) => {
                    let s: String = l.iter().filter_map(str_of).collect();
                    Value::str(&s)
                }
                _ => Value::str(&interp.describe(&v, ctx, span)?),
            }
        }
        "Bool" => match &v {
            Value::Str(s) => match &**s {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                _ => Value::Nil,
            },
            Value::Bool(b) => Value::Bool(*b),
            _ => Value::Bool(false),
        },
        "Array" | "Set" | "IndexSet" => {
            let items = match (label.as_deref(), &v) {
                (_, Value::Void) => Vec::new(),
                (Some("repeating"), _) => {
                    let n = labeled(&args, "count")
                        .and_then(|c| to_int(&c))
                        .unwrap_or(0)
                        .max(0);
                    let n = usize::try_from(n).unwrap_or(0);
                    interp.check_len(n, file, span)?;
                    interp.burn(n, file, span)?;
                    vec![v.clone(); n]
                }
                (Some("integer"), Value::Int(_)) => vec![v.clone()],
                (Some("integersIn"), _) => elements(interp, &v, span, ctx)?,
                _ => elements(interp, &v, span, ctx)?,
            };
            if name == "Array" {
                Value::array(items)
            } else {
                Value::Set(Rc::new(List(dedup(items))))
            }
        }
        "Dictionary" => {
            let mut d = Dict::default();
            match label.as_deref() {
                Some("grouping") => {
                    // `Dictionary(grouping: xs) { … }`: the trailing closure has no label.
                    let by = labeled(&args, "by")
                        .or_else(|| {
                            args.iter()
                                .skip(1)
                                .find(|(_, v)| matches!(v, Value::Func(_)))
                                .map(|(_, v)| v.clone())
                        })
                        .unwrap_or(Value::Void);
                    let by = match by {
                        Value::KeyPath(k) => Value::Func(Rc::new(crate::value::Func::KeyPath(k))),
                        other => other,
                    };
                    for x in elements(interp, &v, span, ctx)? {
                        let k = interp.call_func(&by, vec![x.clone()], span, ctx)?;
                        let mut group = match d.get(&k) {
                            Some(Value::Array(l)) => l.0.clone(),
                            _ => Vec::new(),
                        };
                        group.push(x);
                        d.insert(k, Value::array(group));
                    }
                }
                Some("uniqueKeysWithValues") | None if !matches!(v, Value::Void) => {
                    for p in elements(interp, &v, span, ctx)? {
                        if let Value::Tuple(t) = &p
                            && let (Some((_, k)), Some((_, x))) = (t.0.first(), t.0.get(1))
                        {
                            if d.find(k).is_some() {
                                return Err(interp.fault(
                                    file,
                                    span,
                                    "runtime.fault",
                                    "Duplicate keys in Dictionary(uniqueKeysWithValues:).",
                                ));
                            }
                            d.insert(k.clone(), x.clone());
                        }
                    }
                }
                _ => {}
            }
            Value::Dict(Rc::new(d))
        }
        // The storage of these wrappers is the value itself (`_model = StateObject(wrappedValue:
        // Model())`, `@Bindable var model = model`).
        "Optional" | "StateObject" | "ObservedObject" | "Bindable" | "Published" => v,
        "State" => Value::Binding(Rc::new(BindingValue::Cell(Rc::new(
            std::cell::RefCell::new(v),
        )))),
        "Binding" => match (labeled(&args, "get"), labeled(&args, "set")) {
            (Some(get), Some(set)) => Value::Binding(Rc::new(BindingValue::Custom { get, set })),
            _ => match v {
                b @ Value::Binding(_) => b,
                other => Value::Binding(Rc::new(BindingValue::Constant(other))),
            },
        },
        // `Range(match.range, in: text)`.
        "Range" | "ClosedRange" => match &v {
            Value::Struct(s) if &*s.ty.name == "NSRange" => {
                match (s.fields.first(), s.fields.get(1)) {
                    (Some(Value::Int(at)), Some(Value::Int(n))) if *at != i64::MAX => {
                        range(*at, at.saturating_add(*n))
                    }
                    _ => Value::Nil,
                }
            }
            _ => v,
        },
        _ => return crate::foundation::construct(interp, name, args, span, ctx),
    })
}

fn radix_string(mut i: i64, radix: i64) -> String {
    let radix = radix.clamp(2, 36);
    if i == 0 {
        return "0".to_owned();
    }
    let neg = i < 0;
    let mut digits = Vec::new();
    while i != 0 {
        let d = (i % radix).unsigned_abs();
        digits.push(
            char::from_digit(
                u32::try_from(d).unwrap_or(0),
                u32::try_from(radix).unwrap_or(10),
            )
            .unwrap_or('0'),
        );
        i /= radix;
    }
    if neg {
        digits.push('-');
    }
    digits.iter().rev().collect()
}

/// Whether `c` belongs to a `CharacterSet`: a static set, `CharacterSet(charactersIn:)`, or
/// `inverted`, `union(_:)`… of another one (unknown sets: whitespace and newlines).
fn in_char_set(n: &crate::value::NativeValue, c: char, depth: u8) -> bool {
    if depth > 32 {
        return false;
    }
    let of = |v: Option<&Value>| match v {
        Some(Value::Native(n)) => in_char_set(n, c, depth + 1),
        _ => false,
    };
    let other = || of(n.args.first().map(|(_, v)| v));
    match (&n.recv, &*n.member) {
        (Some(base), "inverted") => return !of(Some(base)),
        (Some(base), "union") => return of(Some(base)) || other(),
        (Some(base), "subtracting") => return of(Some(base)) && !other(),
        (Some(base), "intersection") => return of(Some(base)) && other(),
        _ => {}
    }
    match n.arg("charactersIn") {
        Some(Value::Str(s)) => s.contains(c),
        Some(Value::Range(r)) => {
            let bound = |v: &Option<Value>| match v {
                Some(Value::Str(s)) => s.chars().next(),
                _ => None,
            };
            bound(&r.lower).is_none_or(|lo| lo <= c)
                && bound(&r.upper).is_none_or(|hi| c < hi || (r.closed && c == hi))
        }
        _ => in_named_char_set(&n.member, c),
    }
}

fn in_named_char_set(set: &str, c: char) -> bool {
    match set {
        "whitespaces" => c == ' ' || c == '\t' || (c.is_whitespace() && c != '\n' && c != '\r'),
        "newlines" => matches!(
            c,
            '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
        ),
        "punctuationCharacters" => c.is_ascii_punctuation(),
        "decimalDigits" => c.is_numeric(),
        "letters" => c.is_alphabetic(),
        "alphanumerics" => c.is_alphanumeric(),
        "symbols" => {
            !c.is_alphanumeric()
                && !c.is_whitespace()
                && !c.is_ascii_punctuation()
                && !c.is_control()
        }
        "urlQueryAllowed" | "urlPathAllowed" | "urlHostAllowed" | "urlFragmentAllowed" => {
            c.is_ascii_alphanumeric() || "-._~!$&'()*+,;=:@/?".contains(c)
        }
        "lowercaseLetters" => c.is_lowercase(),
        "uppercaseLetters" => c.is_uppercase(),
        "urlUserAllowed" | "urlPasswordAllowed" => {
            c.is_ascii_alphanumeric() || "-._~!$&'()*+,;=".contains(c)
        }
        _ => c.is_whitespace(),
    }
}

/// `range.clamped(to: limits)`.
fn clamp_range(r: &RangeValue, limits: &RangeValue) -> Value {
    let clamp = |v: &Option<Value>| -> Option<Value> {
        let mut v = v.clone()?;
        if let Some(lo) = &limits.lower
            && crate::ops::compare(&v, lo) == Some(Ordering::Less)
        {
            v = lo.clone();
        }
        if let Some(hi) = &limits.upper
            && crate::ops::compare(&v, hi) == Some(Ordering::Greater)
        {
            v = hi.clone();
        }
        Some(v)
    };
    Value::Range(Rc::new(RangeValue {
        lower: clamp(&r.lower).or_else(|| limits.lower.clone()),
        upper: clamp(&r.upper).or_else(|| limits.upper.clone()),
        closed: r.closed,
    }))
}
