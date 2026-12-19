//! Foundation shims with deterministic sources: a fixed clock (`Config::now`), sequential
//! UUIDs, the UTC Gregorian calendar, and en_US formatting of numbers, currencies, percents
//! and dates (`formatted()`, `FormatStyle` chains, `String(format:)` lives in `format.rs`).

use std::rc::Rc;

use swiftpeek_syntax::Span;

use crate::interp::{Ctx, Flow, Interp, R};
use crate::locale::Locale;
use crate::ops::{as_f64, to_f64};
use crate::stdlib::Args;
use crate::value::Value;

/// Methods of `Date`.
pub(crate) const DATE_METHODS: &[&str] = &[
    "addingTimeInterval",
    "advanced",
    "timeIntervalSince",
    "distance",
    "formatted",
    "ISO8601Format",
    "addingDays",
];

const FOUNDATION_NATIVES: &[&str] = &[
    "Calendar",
    "Locale",
    "TimeZone",
    "DispatchQueue",
    "UserDefaults",
    "Task",
    "FileManager",
    "Bundle",
    "ProcessInfo",
    "NotificationCenter",
];

/// `true` for Foundation objects represented as natives and implemented here.
pub(crate) fn is_foundation_native(ty: &str) -> bool {
    FOUNDATION_NATIVES.contains(&ty)
}

/// `true` if `name` is a method (rather than a property) of the Foundation native `ty`.
pub(crate) fn is_method(ty: &str, name: &str) -> bool {
    match ty {
        "Calendar" => matches!(
            name,
            "date"
                | "component"
                | "startOfDay"
                | "isDateInToday"
                | "isDateInYesterday"
                | "isDateInTomorrow"
                | "isDateInWeekend"
                | "isDate"
                | "dateComponents"
        ),
        "UserDefaults" => matches!(
            name,
            "integer"
                | "double"
                | "bool"
                | "string"
                | "object"
                | "array"
                | "dictionary"
                | "data"
                | "url"
                | "set"
                | "removeObject"
                | "register"
                | "synchronize"
                | "setValue"
                | "addSuite"
                | "removePersistentDomain"
        ),
        "DispatchQueue" => matches!(name, "async" | "asyncAfter" | "sync"),
        "DispatchTime" | "DispatchWallTime" => name == "now",
        "Task" => matches!(name, "cancel" | "sleep" | "checkCancellation" | "detached"),
        "Bundle" => matches!(
            name,
            "url" | "path" | "urls" | "object" | "localizedString" | "image"
        ),
        _ => false,
    }
}

/// `true` if `v` (a `Date` or `UUID`) has the property `name`.
pub(crate) fn property_exists(v: &Value, name: &str) -> bool {
    match v {
        Value::Date(_) => matches!(
            name,
            "timeIntervalSince1970"
                | "timeIntervalSinceNow"
                | "timeIntervalSinceReferenceDate"
                | "description"
        ),
        Value::Uuid(_) => matches!(name, "uuidString" | "description"),
        _ => false,
    }
}

/// Seconds between 1970 and 2001 (`timeIntervalSinceReferenceDate`).
const REFERENCE_DATE: f64 = 978_307_200.0;

/// Properties of `Date` and `UUID`.
pub(crate) fn property(interp: &Interp, v: &Value, name: &str) -> Option<Value> {
    Some(match (v, name) {
        (Value::Date(t), "timeIntervalSince1970") => Value::Double(*t),
        (Value::Date(t), "timeIntervalSinceNow") => Value::Double(t - interp.now()),
        (Value::Date(t), "timeIntervalSinceReferenceDate") => Value::Double(t - REFERENCE_DATE),
        (Value::Date(t), "description") => Value::str(&iso_date(*t)),
        (Value::Uuid(n), "uuidString" | "description") => Value::str(&uuid_string(*n)),
        _ => return None,
    })
}

/// `true` for Foundation statics implemented here.
pub(crate) fn static_exists(ty: &str, name: &str) -> bool {
    matches!(
        (ty, name),
        ("Date", "now" | "distantPast" | "distantFuture")
            | ("Calendar", "current" | "autoupdatingCurrent")
            | ("Locale", "current" | "autoupdatingCurrent")
            | ("TimeZone", "current" | "autoupdatingCurrent" | "gmt")
            | ("DispatchQueue", "main" | "global")
            | ("DispatchTime" | "DispatchWallTime", "now")
            | ("UserDefaults", "standard")
            | ("Bundle", "main" | "module")
            | (
                "Task",
                "sleep" | "detached" | "isCancelled" | "checkCancellation" | "yield"
            )
            | ("UUID", "init")
    )
}

/// Foundation statics.
pub(crate) fn static_member(interp: &Interp, ty: &str, name: &str) -> Option<Value> {
    Some(match (ty, name) {
        ("Date", "now") => Value::Date(interp.now()),
        ("Date", "distantPast") => Value::Date(-62_135_769_600.0),
        ("Date", "distantFuture") => Value::Date(64_092_211_200.0),
        ("Calendar" | "Locale" | "TimeZone" | "UserDefaults" | "Bundle", _)
        | ("DispatchQueue", "main") => Value::native(ty, name, None, Vec::new()),
        ("Task", "isCancelled") => Value::Bool(interp.cancelled),
        ("DispatchQueue" | "Task" | "DispatchTime" | "DispatchWallTime", _) => {
            Value::Func(Rc::new(crate::value::Func::Builtin {
                name: Rc::from(format!("{ty}.{name}").as_str()),
                recv: None,
            }))
        }
        _ => return None,
    })
}

/// `true` for Foundation types whose initializers are implemented here.
pub(crate) fn constructs(name: &str) -> bool {
    matches!(
        name,
        "Date" | "UUID" | "Task" | "DateComponents" | "Calendar" | "Locale" | "TimeZone" | "Bundle"
    )
}

/// The members of a `Bundle` (Stage 14b, ADR-0026). Every bundle — `.main`, `.module`,
/// `Bundle(for:)`, `Bundle(identifier:)` — is the previewed target's: its resource files are
/// those of the scope (`AssetSymbols::files`), and a found resource is a `URL` value under a
/// fixed, machine-independent bundle path.
fn bundle(interp: &Interp, recv: Option<&Value>, member: &str, args: &Args) -> Value {
    let get = |label: &str| {
        args.iter()
            .find(|(l, _)| l.as_deref() == Some(label))
            .and_then(|(_, v)| match v {
                Value::Str(s) => Some(s.to_string()),
                _ => None,
            })
    };
    let first = || match args.first() {
        Some((_, Value::Str(s))) => Some(s.to_string()),
        _ => None,
    };
    let which = match recv {
        Some(Value::Native(n)) if &*n.member == "module" => "module",
        _ => "main",
    };
    const ROOT: &str = "/SwiftPeek/Preview.app";
    let id = if which == "module" {
        "swiftpeek.preview.module"
    } else {
        "swiftpeek.preview"
    };
    match member {
        "bundleIdentifier" => Value::str(id),
        "bundlePath" | "resourcePath" => Value::str(ROOT),
        "bundleURL" | "resourceURL" => url_value(ROOT),
        "url" | "path" => {
            let Some(name) = get("forResource").or_else(first) else {
                return Value::Nil;
            };
            let ext = get("withExtension").or_else(|| get("ofType"));
            let file = match ext.as_deref() {
                Some(e) if !e.is_empty() && !name.ends_with(&format!(".{e}")) => {
                    format!("{name}.{e}")
                }
                _ => name,
            };
            let file = match get("subdirectory").or_else(|| get("inDirectory")) {
                Some(d) if !d.is_empty() => format!("{}/{file}", d.trim_end_matches('/')),
                _ => file,
            };
            if !interp.asset_symbols.files.contains(&file) {
                return Value::Nil;
            }
            let path = format!("{ROOT}/{file}");
            if member == "url" {
                url_value(&path)
            } else {
                Value::str(&path)
            }
        }
        "localizedString" => get("value")
            .filter(|v| !v.is_empty())
            .or_else(|| get("forKey"))
            .map_or(Value::str(""), |s| Value::str(&s)),
        "infoDictionary" => Value::Dict(Rc::new(crate::value::Dict {
            entries: Vec::new(),
        })),
        _ => Value::Nil,
    }
}

/// A file `URL` value: its `path`, `absoluteString` and `lastPathComponent` can be read.
fn url_value(path: &str) -> Value {
    let last = path.rsplit('/').next().unwrap_or(path);
    let ext = last.rsplit_once('.').map_or("", |(_, e)| e);
    Value::native(
        "URL",
        "init",
        None,
        vec![
            ("fileURLWithPath".into(), Value::str(path)),
            ("path".into(), Value::str(path)),
            (
                "absoluteString".into(),
                Value::str(&format!("file://{path}")),
            ),
            ("lastPathComponent".into(), Value::str(last)),
            ("pathExtension".into(), Value::str(ext)),
        ],
    )
}

/// Foundation initializers.
pub(crate) fn construct(
    interp: &mut Interp,
    name: &str,
    args: Args,
    span: Span,
    ctx: &Ctx,
) -> R<Value> {
    let get = |label: &str| {
        args.iter()
            .find(|(l, _)| l.as_deref() == Some(label))
            .map(|(_, v)| v.clone())
    };
    Ok(match name {
        "Date" => {
            let now = interp.now();
            let secs = |v: Option<Value>| v.as_ref().and_then(as_f64).unwrap_or(0.0);
            if let Some(v) = get("timeIntervalSinceNow") {
                Value::Date(now + secs(Some(v)))
            } else if let Some(v) = get("timeIntervalSince1970") {
                Value::Date(secs(Some(v)))
            } else if let Some(v) = get("timeIntervalSinceReferenceDate") {
                Value::Date(REFERENCE_DATE + secs(Some(v)))
            } else if let Some(v) = get("timeInterval") {
                let base = match get("since") {
                    Some(Value::Date(d)) => d,
                    _ => now,
                };
                Value::Date(base + secs(Some(v)))
            } else {
                Value::Date(now)
            }
        }
        "UUID" => {
            if let Some(Value::Str(s)) = get("uuidString") {
                return Ok(parse_uuid(&s).map_or(Value::Nil, Value::Uuid));
            }
            let n = interp.next_uuid;
            interp.next_uuid += 1;
            Value::Uuid(n)
        }
        "DateComponents" => Value::tuple(args.into_iter().filter(|(l, _)| l.is_some()).collect()),
        "Task" => {
            // `Task { … }`: the closure runs when the runtime settles (virtual clock).
            if let Some(work) = args.iter().rev().find(|(_, v)| matches!(v, Value::Func(_))) {
                interp.schedule(interp.clock, work.1.clone());
            }
            Value::native("Task", "init", None, Vec::new())
        }
        // `Locale(identifier: "fr_FR")` keeps its identifier.
        "Locale" => match get("identifier") {
            Some(id @ Value::Str(_)) => {
                Value::native("Locale", "init", None, vec![(Rc::from("identifier"), id)])
            }
            _ => Value::native(name, "current", None, Vec::new()),
        },
        "Calendar" | "TimeZone" => Value::native(name, "current", None, Vec::new()),
        // `Bundle(for: Self.self)`, `Bundle(identifier:)`: the previewed target's bundle.
        "Bundle" => Value::native("Bundle", "module", None, Vec::new()),
        _ => {
            let _ = (span, ctx);
            Value::Void
        }
    })
}

/// Methods of `Date` and of Foundation natives (`Calendar`, `UserDefaults`, …).
#[allow(clippy::too_many_lines)]
pub(crate) fn call(
    interp: &mut Interp,
    kind: &str,
    method: &str,
    recv: Option<&Value>,
    args: Args,
    span: Span,
    ctx: &Ctx,
) -> R<Value> {
    let get = |label: &str| {
        args.iter()
            .find(|(l, _)| l.as_deref() == Some(label))
            .map(|(_, v)| v.clone())
    };
    let first = args.first().map_or(Value::Void, |(_, v)| v.clone());
    let date_arg = |v: &Value| match v {
        Value::Date(d) => Some(*d),
        _ => None,
    };
    match (kind, recv) {
        ("Date", Some(Value::Date(t))) => Ok(match method {
            "addingTimeInterval" | "advanced" => Value::Date(t + as_f64(&first).unwrap_or(0.0)),
            "timeIntervalSince" => Value::Double(t - date_arg(&first).unwrap_or(*t)),
            "distance" => Value::Double(date_arg(&first).unwrap_or(*t) - t),
            "ISO8601Format" => Value::str(&iso8601(*t)),
            "formatted" => {
                let locale = interp.config.locale;
                let s = if args.is_empty() {
                    format_date_in(locale, *t, Some("numeric"), Some("shortened"))
                } else if get("date").is_some() || get("time").is_some() {
                    let style = |v: Option<Value>| match v {
                        Some(Value::Native(n)) => Some(n.member.to_string()),
                        _ => None,
                    };
                    let d = style(get("date"));
                    let tm = style(get("time"));
                    format_date_in(
                        locale,
                        *t,
                        d.as_deref().filter(|s| *s != "omitted"),
                        tm.as_deref().filter(|s| *s != "omitted"),
                    )
                } else {
                    interp.format_with_style(&Value::Date(*t), &first)
                };
                Value::str(&s)
            }
            _ => Value::Void,
        }),
        ("Calendar", _) => Ok(match method {
            "date" => {
                if let Some(c) = get("byAdding") {
                    let n = get("value").and_then(|v| match v {
                        Value::Int(i) => Some(i),
                        _ => None,
                    });
                    let base = get("to")
                        .as_ref()
                        .and_then(date_arg)
                        .unwrap_or(interp.now());
                    match (component(&c), n) {
                        (Some(comp), Some(n)) => {
                            add_component(base, &comp, n).map_or(Value::Nil, Value::Date)
                        }
                        _ => Value::Nil,
                    }
                } else if let Some(h) = get("bySettingHour") {
                    let base = get("of")
                        .as_ref()
                        .and_then(date_arg)
                        .unwrap_or(interp.now());
                    let num = |v: Option<Value>| match v {
                        Some(Value::Int(i)) => i,
                        _ => 0,
                    };
                    let day = (base / 86_400.0).floor() * 86_400.0;
                    Value::Date(
                        day + to_f64(
                            num(Some(h)) * 3600 + num(get("minute")) * 60 + num(get("second")),
                        ),
                    )
                } else if let Some(Value::Tuple(t)) = get("from") {
                    let field = |n: &str| match t.element(n) {
                        Some(Value::Int(i)) => Some(*i),
                        _ => None,
                    };
                    let days = days_from_civil(
                        field("year").unwrap_or(2001),
                        field("month").unwrap_or(1),
                        field("day").unwrap_or(1),
                    );
                    let secs = field("hour").unwrap_or(0) * 3600
                        + field("minute").unwrap_or(0) * 60
                        + field("second").unwrap_or(0);
                    Value::Date(to_f64(days) * 86_400.0 + to_f64(secs))
                } else {
                    Value::Nil
                }
            }
            "component" => {
                let d = args
                    .get(1)
                    .and_then(|(_, v)| date_arg(v))
                    .or_else(|| get("from").as_ref().and_then(date_arg));
                match (component(&first), d) {
                    (Some(c), Some(d)) => Value::Int(component_of(d, &c)),
                    _ => Value::Nil,
                }
            }
            "startOfDay" => {
                let d = get("for")
                    .as_ref()
                    .and_then(date_arg)
                    .unwrap_or(interp.now());
                Value::Date((d / 86_400.0).floor() * 86_400.0)
            }
            "isDateInToday" | "isDateInYesterday" | "isDateInTomorrow" | "isDateInWeekend" => {
                let d = date_arg(&first).unwrap_or(0.0);
                let day = |x: f64| (x / 86_400.0).floor();
                let today = day(interp.now());
                Value::Bool(match method {
                    "isDateInToday" => day(d) == today,
                    "isDateInYesterday" => day(d) == today - 1.0,
                    "isDateInTomorrow" => day(d) == today + 1.0,
                    _ => matches!(component_of(d, "weekday"), 1 | 7),
                })
            }
            "isDate" => {
                let a = date_arg(&first).unwrap_or(0.0);
                let b = get("inSameDayAs")
                    .as_ref()
                    .and_then(date_arg)
                    .unwrap_or(0.0);
                Value::Bool((a / 86_400.0).floor() == (b / 86_400.0).floor())
            }
            "dateComponents" => {
                let comps: Vec<String> = match &first {
                    Value::Array(l) | Value::Set(l) => l.iter().filter_map(component).collect(),
                    other => component(other).into_iter().collect(),
                };
                let from = get("from").as_ref().and_then(date_arg).unwrap_or(0.0);
                let fields = match get("to").as_ref().and_then(date_arg) {
                    Some(to) => comps
                        .iter()
                        .map(|c| {
                            (
                                Some(Rc::from(c.as_str())),
                                Value::Int(difference(from, to, c)),
                            )
                        })
                        .collect(),
                    None => comps
                        .iter()
                        .map(|c| {
                            (
                                Some(Rc::from(c.as_str())),
                                Value::Int(component_of(from, c)),
                            )
                        })
                        .collect(),
                };
                Value::tuple(fields)
            }
            "shortWeekdaySymbols"
            | "weekdaySymbols"
            | "monthSymbols"
            | "shortMonthSymbols"
            | "veryShortWeekdaySymbols" => symbols(interp.config.locale, method),
            _ => Value::Void,
        }),
        ("Locale", recv) => Ok(match method {
            "identifier" => Value::str(&locale_of(interp, recv).0),
            "languageCode" => Value::str(locale_of(interp, recv).0.split('_').next().unwrap_or("")),
            _ => Value::Void,
        }),
        ("UserDefaults", _) => Ok(match method {
            "integer" => Value::Int(0),
            "double" => Value::Double(0.0),
            "bool" => Value::Bool(false),
            "string" | "object" | "array" | "dictionary" | "data" | "url" => Value::Nil,
            _ => Value::Void,
        }),
        // `DispatchTime.now()`: the virtual clock, in seconds (`.now() + 1.5`).
        ("DispatchTime" | "DispatchWallTime", _) if method == "now" => {
            Ok(Value::Double(interp.clock))
        }
        ("Task", _) => match method {
            "sleep" => {
                let secs = sleep_seconds(&args);
                interp.sleep(secs)
            }
            "checkCancellation" if interp.cancelled => Err(Flow::Throw(cancellation_error())),
            "detached" => {
                if let Some(work) = args.iter().rev().find(|(_, v)| matches!(v, Value::Func(_))) {
                    interp.schedule(interp.clock, work.1.clone());
                }
                Ok(Value::native("Task", "init", None, Vec::new()))
            }
            _ => Ok(Value::Void),
        },
        ("DispatchQueue", _) => {
            let work = args
                .iter()
                .rev()
                .find(|(_, v)| matches!(v, Value::Func(_)))
                .map(|(_, v)| v.clone());
            match (method, work) {
                ("sync", Some(w)) => interp.call_func(&w, Vec::new(), span, ctx),
                ("async", Some(w)) => {
                    interp.schedule(interp.clock, w);
                    Ok(Value::Void)
                }
                ("asyncAfter", Some(w)) => {
                    // `deadline: .now() + 1.5` evaluates to a virtual time in seconds.
                    let due = get("deadline")
                        .or_else(|| get("wallDeadline"))
                        .as_ref()
                        .and_then(as_f64)
                        .filter(|d| d.is_finite())
                        .map_or(interp.clock, |d| d.max(interp.clock));
                    interp.schedule(due, w);
                    Ok(Value::Void)
                }
                _ => Ok(Value::Void),
            }
        }
        ("Bundle", recv) => Ok(bundle(interp, recv, method, &args)),
        ("FileManager" | "ProcessInfo" | "NotificationCenter", _) => Ok(Value::Void),
        _ => Ok(interp.opaque(
            ctx.file,
            span,
            "runtime.unknown-member",
            format!("`{kind}.{method}` is not supported."),
        )),
    }
}

/// The identifier of a `Locale` value (`Locale(identifier:)`, else the session's locale)
/// and whether it is the session's.
fn locale_of(interp: &Interp, recv: Option<&Value>) -> (String, bool) {
    if let Some(Value::Native(n)) = recv
        && let Some((_, Value::Str(s))) = n.args.iter().find(|(k, _)| &**k == "identifier")
    {
        return (s.to_string(), false);
    }
    (interp.config.locale.id.to_owned(), true)
}

/// `Calendar.current.monthSymbols` and friends, in the session's locale.
fn symbols(locale: &Locale, name: &str) -> Value {
    let list: Vec<String> = match name {
        "shortWeekdaySymbols" => locale
            .weekday_names(true)
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
        "veryShortWeekdaySymbols" => locale
            .weekday_names(false)
            .iter()
            .map(|s| s.chars().next().map(String::from).unwrap_or_default())
            .collect(),
        "weekdaySymbols" => locale
            .weekday_names(false)
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
        "monthSymbols" => locale
            .month_names(false)
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
        _ => locale
            .month_names(true)
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
    };
    Value::array(list.iter().map(|s| Value::str(s)).collect())
}

/// A calendar component (`.day`, `.hour`) named by a native value.
fn component(v: &Value) -> Option<String> {
    match v {
        Value::Native(n) => Some(n.member.to_string()),
        _ => None,
    }
}

fn add_component(base: f64, comp: &str, n: i64) -> Option<f64> {
    let secs = match comp {
        "second" | "nanosecond" => Some(1.0),
        "minute" => Some(60.0),
        "hour" => Some(3600.0),
        "day" | "weekday" => Some(86_400.0),
        "weekOfYear" | "weekOfMonth" => Some(604_800.0),
        _ => None,
    };
    if let Some(unit) = secs {
        return Some(base + to_f64(n) * unit);
    }
    let months = match comp {
        "month" => n,
        "year" => n.checked_mul(12)?,
        _ => return None,
    };
    let days = (base / 86_400.0).floor();
    let tod = base - days * 86_400.0;
    #[allow(clippy::cast_possible_truncation)]
    let (y, m, d) = civil_from_days(days as i64);
    let total = y.checked_mul(12)? + (m - 1) + months;
    let ny = total.div_euclid(12);
    let nm = total.rem_euclid(12) + 1;
    let nd = d.min(days_in_month(ny, nm));
    Some(to_f64(days_from_civil(ny, nm, nd)) * 86_400.0 + tod)
}

fn difference(from: f64, to: f64, comp: &str) -> i64 {
    let delta = to - from;
    #[allow(clippy::cast_possible_truncation)]
    let by = |unit: f64| (delta / unit).trunc() as i64;
    match comp {
        "second" => by(1.0),
        "minute" => by(60.0),
        "hour" => by(3600.0),
        "day" => by(86_400.0),
        "weekOfYear" => by(604_800.0),
        "month" | "year" => {
            let a = component_of(from, "year") * 12 + component_of(from, "month");
            let b = component_of(to, "year") * 12 + component_of(to, "month");
            if comp == "month" { b - a } else { (b - a) / 12 }
        }
        _ => 0,
    }
}

/// A component of a date (UTC Gregorian calendar).
fn component_of(t: f64, comp: &str) -> i64 {
    let days = (t / 86_400.0).floor();
    #[allow(clippy::cast_possible_truncation)]
    let secs = (t - days * 86_400.0) as i64;
    #[allow(clippy::cast_possible_truncation)]
    let days = days as i64;
    let (y, m, d) = civil_from_days(days);
    match comp {
        "year" => y,
        "month" => m,
        "day" => d,
        "hour" => secs / 3600,
        "minute" => secs / 60 % 60,
        "second" => secs % 60,
        // 1 = Sunday.
        "weekday" => (days + 4).rem_euclid(7) + 1,
        _ => 0,
    }
}

/// Days since 1970-01-01 → (year, month, day) (Howard Hinnant's algorithm).
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// (year, month, day) → days since 1970-01-01.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
    }
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

struct Parts {
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    weekday: i64,
}

fn parts(t: f64) -> Parts {
    Parts {
        year: component_of(t, "year"),
        month: component_of(t, "month"),
        day: component_of(t, "day"),
        hour: component_of(t, "hour"),
        minute: component_of(t, "minute"),
        second: component_of(t, "second"),
        weekday: component_of(t, "weekday"),
    }
}

fn month_name(m: i64) -> &'static str {
    usize::try_from(m - 1)
        .ok()
        .and_then(|i| MONTHS.get(i))
        .copied()
        .unwrap_or("")
}

fn weekday_name(w: i64) -> &'static str {
    usize::try_from(w - 1)
        .ok()
        .and_then(|i| WEEKDAYS.get(i))
        .copied()
        .unwrap_or("")
}

fn abbrev(s: &str) -> &str {
    s.get(..3).unwrap_or(s)
}

fn time_12h(p: &Parts, seconds: bool) -> String {
    let h = match p.hour % 12 {
        0 => 12,
        h => h,
    };
    let ampm = if p.hour < 12 { "AM" } else { "PM" };
    if seconds {
        format!("{h}:{:02}:{:02}\u{202f}{ampm}", p.minute, p.second)
    } else {
        format!("{h}:{:02}\u{202f}{ampm}", p.minute)
    }
}

/// `date.formatted(date:time:)` in en_US, UTC.
#[cfg(test)]
pub(crate) fn format_date(t: f64, date: Option<&str>, time: Option<&str>) -> String {
    format_date_in(&crate::locale::EN_US, t, date, time)
}

/// `date.formatted(date:time:)` in `locale`, UTC.
pub(crate) fn format_date_in(
    locale: &Locale,
    t: f64,
    date: Option<&str>,
    time: Option<&str>,
) -> String {
    let p = parts(t);
    let dp = crate::locale::DateParts {
        year: p.year,
        month: p.month,
        day: p.day,
        hour: p.hour,
        minute: p.minute,
        second: p.second,
        weekday: p.weekday,
    };
    locale.date(&dp, date, time)
}

/// `Date.description`: `2025-06-09 09:41:00 +0000`.
pub(crate) fn iso_date(t: f64) -> String {
    let p = parts(t);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} +0000",
        p.year, p.month, p.day, p.hour, p.minute, p.second
    )
}

fn iso8601(t: f64) -> String {
    let p = parts(t);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        p.year, p.month, p.day, p.hour, p.minute, p.second
    )
}

/// A deterministic UUID string for sequence number `n`.
pub(crate) fn uuid_string(n: u64) -> String {
    format!("00000000-0000-4000-8000-{:012X}", n & 0xFFFF_FFFF_FFFF)
}

fn parse_uuid(s: &str) -> Option<u64> {
    let hex: String = s.chars().filter(char::is_ascii_hexdigit).collect();
    if hex.len() != 32 {
        return None;
    }
    u64::from_str_radix(hex.get(20..)?, 16).ok()
}

/// Groups the integer part with commas.
fn group(int_part: &str) -> String {
    let mut out = String::new();
    let digits: Vec<char> = int_part.chars().collect();
    for (i, c) in digits.iter().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(*c);
    }
    out
}

/// Formats `x` with `min..=max` fraction digits, grouping optional.
fn decimal(x: f64, min_frac: usize, max_frac: usize, grouping: bool) -> String {
    if x.is_nan() {
        return "NaN".to_owned();
    }
    if x.is_infinite() {
        return if x > 0.0 {
            "∞".to_owned()
        } else {
            "-∞".to_owned()
        };
    }
    let s = format!("{:.*}", max_frac, x.abs());
    let (int_part, frac) = s.split_once('.').unwrap_or((&s, ""));
    let mut frac = frac.to_owned();
    while frac.len() > min_frac && frac.ends_with('0') {
        frac.pop();
    }
    let int_part = if grouping {
        group(int_part)
    } else {
        int_part.to_owned()
    };
    let neg = x < 0.0
        && (int_part.chars().any(|c| c != '0' && c != ',') || frac.chars().any(|c| c != '0'));
    let sign = if neg { "-" } else { "" };
    if frac.is_empty() {
        format!("{sign}{int_part}")
    } else {
        format!("{sign}{int_part}.{frac}")
    }
}

/// `value.formatted()` for numbers: grouped, up to six fraction digits, in `locale`.
pub(crate) fn format_number_default(locale: &Locale, v: &Value) -> String {
    match v {
        Value::Int(i) => {
            let s = i.unsigned_abs().to_string();
            locale.number(&format!("{}{}", if *i < 0 { "-" } else { "" }, group(&s)))
        }
        Value::Double(d) => locale.number(&decimal(*d, 0, 6, true)),
        Value::Date(t) => format_date_in(locale, *t, Some("numeric"), Some("shortened")),
        other => crate::describe::description(other),
    }
}

/// Precision and grouping options collected from a format-style chain.
#[derive(Default)]
struct NumberOptions {
    min_frac: Option<usize>,
    max_frac: Option<usize>,
    grouping: Option<bool>,
}

impl Interp {
    /// Formats `v` with a `FormatStyle` value (`.number.precision(.fractionLength(1))`,
    /// `.currency(code: "EUR")`, `.percent`, `.dateTime.hour().minute()`).
    pub(crate) fn format_with_style(&self, v: &Value, style: &Value) -> String {
        let mut chain: Vec<(String, Vec<(String, Value)>)> = Vec::new();
        let mut cur = Some(style.clone());
        while let Some(Value::Native(n)) = cur {
            chain.push((
                n.member.to_string(),
                n.args
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.clone()))
                    .collect(),
            ));
            cur = n.recv.clone();
        }
        chain.reverse();
        let locale = self.config.locale;
        let Some((base, base_args)) = chain.first().cloned() else {
            return format_number_default(locale, v);
        };
        let mut opts = NumberOptions::default();
        let mut date_fields: Vec<(String, Option<String>)> = Vec::new();
        for (member, args) in &chain {
            match member.as_str() {
                "precision" => {
                    if let Some((_, Value::Native(p))) = args.first() {
                        let n = p.args.first().map(|(_, v)| v.clone());
                        match (&*p.member, n) {
                            ("fractionLength", Some(Value::Int(n))) => {
                                let n = usize::try_from(n).unwrap_or(0);
                                opts.min_frac = Some(n);
                                opts.max_frac = Some(n);
                            }
                            ("fractionLength", Some(Value::Range(r))) => {
                                let lo = r.lower.as_ref().and_then(as_f64).unwrap_or(0.0);
                                let hi = r.upper.as_ref().and_then(as_f64).unwrap_or(6.0);
                                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                                {
                                    opts.min_frac = Some(lo.max(0.0) as usize);
                                    opts.max_frac = Some(hi.max(0.0) as usize);
                                }
                            }
                            ("significantDigits", Some(Value::Int(n))) => {
                                let x = as_f64(v).unwrap_or(0.0).abs();
                                #[allow(clippy::cast_possible_truncation)]
                                let int_digits = if x >= 1.0 {
                                    x.log10().floor() as i64 + 1
                                } else {
                                    0
                                };
                                let frac = usize::try_from((n - int_digits).max(0)).unwrap_or(0);
                                opts.min_frac = Some(0);
                                opts.max_frac = Some(frac);
                            }
                            _ => {}
                        }
                    }
                }
                "grouping" => {
                    let never = args.first().is_some_and(
                        |(_, v)| matches!(v, Value::Native(n) if &*n.member == "never"),
                    );
                    opts.grouping = Some(!never);
                }
                "weekday" | "month" | "day" | "year" | "hour" | "minute" | "second" => {
                    let width = args.first().and_then(|(_, v)| match v {
                        Value::Native(n) => Some(n.member.to_string()),
                        _ => None,
                    });
                    date_fields.push((member.clone(), width));
                }
                _ => {}
            }
        }
        let x = as_f64(v);
        match base.as_str() {
            "number" => match (v, opts.max_frac) {
                (Value::Int(_), None) => {
                    if opts.grouping == Some(false) {
                        locale.digits(&crate::describe::description(v))
                    } else {
                        format_number_default(locale, v)
                    }
                }
                _ => locale.number(&decimal(
                    x.unwrap_or(0.0),
                    opts.min_frac.unwrap_or(0),
                    opts.max_frac.unwrap_or(6),
                    opts.grouping.unwrap_or(true),
                )),
            },
            "percent" => {
                let pct = match v {
                    Value::Int(i) => to_f64(*i),
                    _ => x.unwrap_or(0.0) * 100.0,
                };
                locale.percent(&format!(
                    "{}%",
                    decimal(
                        pct,
                        opts.min_frac.unwrap_or(0),
                        opts.max_frac.unwrap_or(6),
                        opts.grouping.unwrap_or(true)
                    )
                ))
            }
            "currency" => {
                let code = base_args
                    .iter()
                    .find(|(k, _)| k == "code")
                    .and_then(|(_, v)| match v {
                        Value::Str(s) => Some(s.to_string()),
                        _ => None,
                    })
                    .unwrap_or_else(|| "USD".to_owned());
                currency(locale, x.unwrap_or(0.0), &code, &opts)
            }
            "dateTime" => match v {
                Value::Date(t) => format_fields(locale, *t, &date_fields),
                other => format_number_default(locale, other),
            },
            "iso8601" => match v {
                Value::Date(t) => iso8601(*t),
                other => format_number_default(locale, other),
            },
            _ => format_number_default(locale, v),
        }
    }
}

fn currency(locale: &Locale, x: f64, code: &str, opts: &NumberOptions) -> String {
    let (symbol, digits) = match code {
        "USD" => ("$", 2),
        "EUR" => ("€", 2),
        "GBP" => ("£", 2),
        "JPY" => ("¥", 0),
        "CNY" => ("CN¥", 2),
        "INR" => ("₹", 2),
        "CAD" => ("CA$", 2),
        "AUD" => ("A$", 2),
        "CHF" => ("CHF\u{a0}", 2),
        _ => ("", 2),
    };
    let min = opts.min_frac.unwrap_or(digits);
    let max = opts.max_frac.unwrap_or(digits);
    let body = decimal(x.abs(), min, max, opts.grouping.unwrap_or(true));
    let symbol = if symbol.is_empty() { code } else { symbol };
    locale.currency(x < 0.0, symbol, &body)
}

/// `.dateTime.<fields>`: the en_US field builder (other locales get their digits only).
fn format_fields(locale: &Locale, t: f64, fields: &[(String, Option<String>)]) -> String {
    if fields.is_empty() {
        return format_date_in(locale, t, Some("numeric"), Some("shortened"));
    }
    locale.digits(&format_fields_en(t, fields))
}

fn format_fields_en(t: f64, fields: &[(String, Option<String>)]) -> String {
    let p = parts(t);
    let has = |n: &str| fields.iter().find(|(f, _)| f == n).map(|(_, w)| w.clone());
    let mut date_part = String::new();
    let weekday = has("weekday").map(|w| match w.as_deref() {
        Some("wide") => weekday_name(p.weekday).to_owned(),
        Some("narrow") => weekday_name(p.weekday).chars().take(1).collect(),
        _ => abbrev(weekday_name(p.weekday)).to_owned(),
    });
    let month = has("month").map(|w| match w.as_deref() {
        Some("wide") => month_name(p.month).to_owned(),
        Some("narrow") => month_name(p.month).chars().take(1).collect(),
        Some("defaultDigits") => p.month.to_string(),
        Some("twoDigits") => format!("{:02}", p.month),
        _ => abbrev(month_name(p.month)).to_owned(),
    });
    let numeric_month = month
        .as_deref()
        .is_some_and(|m| m.chars().all(|c| c.is_ascii_digit()));
    let day = has("day").map(|_| p.day.to_string());
    let year = has("year").map(|_| p.year.to_string());
    match (&month, &day, &year) {
        (Some(m), Some(d), Some(y)) if numeric_month => date_part = format!("{m}/{d}/{y}"),
        (Some(m), Some(d), None) if numeric_month => date_part = format!("{m}/{d}"),
        (Some(m), Some(d), Some(y)) => date_part = format!("{m} {d}, {y}"),
        (Some(m), Some(d), None) => date_part = format!("{m} {d}"),
        (Some(m), None, Some(y)) => date_part = format!("{m} {y}"),
        (Some(m), None, None) => date_part = m.clone(),
        (None, Some(d), Some(y)) => date_part = format!("{d} {y}"),
        (None, Some(d), None) => date_part = d.clone(),
        (None, None, Some(y)) => date_part = y.clone(),
        _ => {}
    }
    if let Some(w) = weekday {
        date_part = if date_part.is_empty() {
            w
        } else {
            format!("{w}, {date_part}")
        };
    }
    let time_part = match (
        has("hour").is_some(),
        has("minute").is_some(),
        has("second").is_some(),
    ) {
        (true, _, true) => time_12h(&p, true),
        (true, _, false) => {
            if has("minute").is_some() {
                time_12h(&p, false)
            } else {
                let h = match p.hour % 12 {
                    0 => 12,
                    h => h,
                };
                format!("{h}\u{202f}{}", if p.hour < 12 { "AM" } else { "PM" })
            }
        }
        (false, true, true) => format!("{:02}:{:02}", p.minute, p.second),
        (false, true, false) => format!("{:02}", p.minute),
        (false, false, true) => format!("{:02}", p.second),
        (false, false, false) => String::new(),
    };
    match (date_part.is_empty(), time_part.is_empty()) {
        (false, false) => format!("{date_part}, {time_part}"),
        (false, true) => date_part,
        _ => time_part,
    }
}

/// The duration of a `Task.sleep` call in seconds: `nanoseconds:`, `for: .seconds(2)` /
/// `.milliseconds(500)`, `seconds:`; 0 when it cannot be read.
fn sleep_seconds(args: &Args) -> f64 {
    let mut secs = 0.0;
    for (label, v) in args {
        let s = match (label.as_deref(), v) {
            (Some("nanoseconds"), v) => as_f64(v).map(|n| n / 1e9),
            (Some("seconds"), v) => as_f64(v),
            (Some("for") | None, v) => duration_seconds(v),
            _ => None,
        };
        if let Some(s) = s.filter(|s| s.is_finite() && *s > 0.0) {
            secs = s;
        }
    }
    secs
}

/// Seconds of a `Duration` value (`.seconds(2)`, `.milliseconds(500)`) or a number.
pub(crate) fn duration_seconds(v: &Value) -> Option<f64> {
    if let Some(n) = as_f64(v) {
        return Some(n);
    }
    let Value::Native(n) = v else { return None };
    let x = n.args.first().and_then(|(_, a)| as_f64(a))?;
    Some(match &*n.member {
        "seconds" => x,
        "milliseconds" => x / 1e3,
        "microseconds" => x / 1e6,
        "nanoseconds" => x / 1e9,
        _ => return None,
    })
}

/// The error `Task.sleep` throws when its task is cancelled.
pub(crate) fn cancellation_error() -> Value {
    Value::native("CancellationError", "init", None, Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: f64 = 1_749_462_060.0;

    #[test]
    fn calendar_math() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(days_from_civil(2025, 6, 9), 20_248);
        assert_eq!(component_of(NOW, "weekday"), 2); // Monday
        assert_eq!(component_of(NOW, "hour"), 9);
        assert_eq!(iso_date(NOW), "2025-06-09 09:41:00 +0000");
        let next_month = add_component(NOW, "month", 1).unwrap_or(0.0);
        assert_eq!(iso_date(next_month), "2025-07-09 09:41:00 +0000");
        let jan31 = to_f64(days_from_civil(2024, 1, 31)) * 86_400.0;
        assert_eq!(
            iso_date(add_component(jan31, "month", 1).unwrap_or(0.0)),
            "2024-02-29 00:00:00 +0000"
        );
    }

    #[test]
    fn date_styles() {
        assert_eq!(format_date(NOW, Some("abbreviated"), None), "Jun 9, 2025");
        assert_eq!(
            format_date(NOW, Some("complete"), None),
            "Monday, June 9, 2025"
        );
        assert_eq!(
            format_date(NOW, Some("numeric"), Some("shortened")),
            "6/9/2025, 9:41\u{202f}AM"
        );
        let f = |names: &[&str]| -> Vec<(String, Option<String>)> {
            names.iter().map(|n| ((*n).to_owned(), None)).collect()
        };
        assert_eq!(
            format_fields(&crate::locale::EN_US, NOW, &f(&["hour", "minute"])),
            "9:41\u{202f}AM"
        );
        assert_eq!(
            format_fields(&crate::locale::EN_US, NOW, &f(&["month", "day"])),
            "Jun 9"
        );
        assert_eq!(
            format_fields(
                &crate::locale::EN_US,
                NOW,
                &[("weekday".into(), Some("wide".into()))]
            ),
            "Monday"
        );
    }

    #[test]
    fn numbers() {
        assert_eq!(
            format_number_default(&crate::locale::EN_US, &Value::Int(1_234_567)),
            "1,234,567"
        );
        assert_eq!(
            format_number_default(&crate::locale::EN_US, &Value::Int(-1_000)),
            "-1,000"
        );
        assert_eq!(
            format_number_default(&crate::locale::EN_US, &Value::Double(3.5)),
            "3.5"
        );
        assert_eq!(decimal(2.0 / 3.0, 0, 6, true), "0.666667");
        assert_eq!(decimal(1234.5, 2, 2, true), "1,234.50");
        assert_eq!(
            currency(
                &crate::locale::EN_US,
                1234.5,
                "USD",
                &NumberOptions::default()
            ),
            "$1,234.50"
        );
        assert_eq!(
            currency(
                &crate::locale::EN_US,
                -5.0,
                "EUR",
                &NumberOptions::default()
            ),
            "-€5.00"
        );
        assert_eq!(
            currency(
                &crate::locale::EN_US,
                1234.5,
                "JPY",
                &NumberOptions::default()
            ),
            "¥1,234"
        );
        assert_eq!(uuid_string(1), "00000000-0000-4000-8000-000000000001");
        assert_eq!(parse_uuid(&uuid_string(42)), Some(42));
    }
}
