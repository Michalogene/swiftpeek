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
    "Task",
    "Bundle",
    "Duration",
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
                | "range"
                | "ordinality"
                | "compare"
                | "dateInterval"
        ),
        "Duration" => name == "formatted",
        "TimeZone" => matches!(
            name,
            "secondsFromGMT" | "abbreviation" | "isDaylightSavingTime"
        ),
        "DispatchQueue" => matches!(
            name,
            "async" | "asyncAfter" | "sync" | "global" | "concurrentPerform"
        ),
        "DispatchTime" | "DispatchWallTime" => name == "now",
        "Task" => matches!(name, "cancel" | "sleep" | "checkCancellation" | "detached"),
        "Bundle" => matches!(
            name,
            "url" | "path" | "urls" | "object" | "localizedString" | "image" | "_fontNames"
        ),
        _ => false,
    }
}

/// `true` for the properties of `Calendar` that a program may set.
pub(crate) fn is_calendar_setting(name: &str) -> bool {
    matches!(
        name,
        "timeZone" | "locale" | "firstWeekday" | "minimumDaysInFirstWeek"
    )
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
pub(crate) const REFERENCE_DATE: f64 = 978_307_200.0;

/// Properties of `Date` and `UUID`.
pub(crate) fn property(interp: &Interp, v: &Value, name: &str) -> Option<Value> {
    Some(match (v, name) {
        (Value::Date(t), "timeIntervalSince1970") => Value::Double(*t),
        (Value::Date(t), "timeIntervalSinceNow") => Value::Double(t - interp.now()),
        (Value::Date(t), "timeIntervalSinceReferenceDate") => Value::Double(t - REFERENCE_DATE),
        (Value::Date(t), "description") => Value::str(&iso_date(*t)),
        (Value::Uuid(n), "uuidString" | "description") => Value::str(&uuid_string(**n)),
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
            | ("DispatchQueue", "main" | "global" | "concurrentPerform")
            | ("DispatchTime" | "DispatchWallTime", "now")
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
        ("DispatchQueue", "main") => Value::native(ty, name, None, Vec::new()),
        // Not the types an `extension Bundle` names (`Bundle.main`, `Locale.current`): they are
        // first looked for among its own static members.
        ("Calendar" | "Locale" | "TimeZone" | "Bundle", _)
            if !name.starts_with(char::is_uppercase) =>
        {
            Value::native(ty, name, None, Vec::new())
        }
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
        "Date"
            | "UUID"
            | "Task"
            | "DateComponents"
            | "Calendar"
            | "Locale"
            | "TimeZone"
            | "Bundle"
            | "DispatchQueue"
    )
}

/// Where the files of the bundle are said to be.
pub(crate) const BUNDLE_ROOT: &str = "/SwiftPeek/Preview.app";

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
    const ROOT: &str = BUNDLE_ROOT;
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
        "urls" | "paths" => {
            let ext = get("forResourcesWithExtension").or_else(|| get("forResourcesOfType"));
            let dir = get("subdirectory").or_else(|| get("inDirectory"));
            let files = interp.asset_symbols.files.iter().filter(|f| {
                let (parent, name) = f.rsplit_once('/').unwrap_or(("", f));
                parent == dir.as_deref().unwrap_or("")
                    && ext
                        .as_ref()
                        .is_none_or(|e| name.ends_with(&format!(".{e}")))
            });
            Value::array(
                files
                    .map(|f| match member {
                        "urls" => url_value(&format!("{ROOT}/{f}")),
                        _ => Value::str(&format!("{ROOT}/{f}")),
                    })
                    .collect(),
            )
        }
        "object" => match get("forInfoDictionaryKey").as_deref() {
            Some("CFBundleShortVersionString") => Value::str("1.0"),
            Some("CFBundleVersion") => Value::str("1"),
            Some("CFBundleName" | "CFBundleDisplayName") => Value::str("Preview"),
            Some(key) => info_plist(interp)
                .and_then(|d| d.get(&Value::str(key)).cloned())
                .unwrap_or(Value::Nil),
            None => Value::Nil,
        },
        "preferredLocalizations" | "localizations" => {
            Value::array(vec![Value::str(interp.config.locale.language())])
        }
        "_fontFamilies" => {
            let mut names: Vec<&str> = Vec::new();
            for (family, _) in &interp.asset_symbols.fonts {
                if !names.contains(&family.as_str()) {
                    names.push(family);
                }
            }
            Value::array(names.into_iter().map(Value::str).collect())
        }
        "_fontNames" => {
            let family = first();
            let fonts = interp.asset_symbols.fonts.iter();
            Value::array(
                fonts
                    .filter(|(f, _)| Some(f) == family.as_ref())
                    .map(|(_, name)| Value::str(name))
                    .collect(),
            )
        }
        "infoDictionary" | "localizedInfoDictionary" => {
            Value::Dict(info_plist(interp).unwrap_or_else(|| {
                Rc::new(crate::value::Dict {
                    entries: Vec::new(),
                })
            }))
        }
        _ => Value::Nil,
    }
}

/// The modules of a QR code with the margin of one module Core Image leaves around it, row
/// after row (`1` is black); empty when the message is too long.
pub(crate) fn qr_code(message: &[u8], level: &str) -> String {
    use qrcodegen::{QrCode, QrCodeEcc};
    let level = match level {
        "L" => QrCodeEcc::Low,
        "Q" => QrCodeEcc::Quartile,
        "H" => QrCodeEcc::High,
        _ => QrCodeEcc::Medium,
    };
    let Ok(code) = QrCode::encode_binary(message, level) else {
        return String::new();
    };
    let range = -1..=code.size();
    let cells = range
        .clone()
        .flat_map(|y| range.clone().map(move |x| (x, y)));
    cells
        .map(|(x, y)| if code.get_module(x, y) { '1' } else { '0' })
        .collect()
}

/// The `Info.plist` of the previewed target. The build settings it names (`$(GROUP_ID)`) are
/// kept as written.
fn info_plist(interp: &Interp) -> Option<Rc<crate::value::Dict>> {
    let bytes = interp.resource(&format!("{BUNDLE_ROOT}/Info.plist"))?;
    match crate::plist::parse(&bytes) {
        Some(Value::Dict(d)) => Some(d),
        _ => None,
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
                return Ok(parse_uuid(&s).map_or(Value::Nil, |u| Value::Uuid(Rc::new(u))));
            }
            let n = interp.next_uuid;
            interp.next_uuid += 1;
            Value::Uuid(Rc::new(generated_uuid(n)))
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
        "TimeZone" => Value::native(name, "current", None, named_args(args)),
        // `DispatchQueue(label:)`: its work runs like on the main queue.
        "DispatchQueue" => Value::native(name, "init", None, named_args(args)),
        "Calendar" => Value::native(name, "current", None, Vec::new()),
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
                    // `date(byAdding: DateComponents(day: -1), to: date)`.
                    if let Value::Tuple(parts) = &c {
                        let mut t = Some(base);
                        for (label, v) in &parts.0 {
                            if let (Some(l), Value::Int(n)) = (label, v) {
                                t = t.and_then(|t| add_component(t, l, *n));
                            }
                        }
                        return Ok(t.map_or(Value::Nil, Value::Date));
                    }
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
                    .or_else(|| get("equalTo"))
                    .as_ref()
                    .and_then(date_arg)
                    .unwrap_or(0.0);
                let unit = get("toGranularity")
                    .as_ref()
                    .and_then(component)
                    .unwrap_or_default();
                let order = interval(a, &unit).0.total_cmp(&interval(b, &unit).0);
                Value::Bool(order.is_eq())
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
            "range" | "ordinality" => {
                let of = get("of").as_ref().or(Some(&first)).and_then(component);
                let inside = get("in").as_ref().and_then(component).unwrap_or_default();
                let of = of.unwrap_or_default();
                let d = get("for")
                    .as_ref()
                    .and_then(date_arg)
                    .unwrap_or(interp.now());
                if method == "ordinality" {
                    let unit = match (of.as_str(), inside.as_str()) {
                        ("day", "year") => "dayOfYear",
                        (c, _) => c,
                    };
                    return Ok(Value::Int(component_of(d, unit)));
                }
                let (y, m) = (component_of(d, "year"), component_of(d, "month"));
                let count = match (of.as_str(), inside.as_str()) {
                    ("day", "year") => days_from_civil(y + 1, 1, 1) - days_from_civil(y, 1, 1),
                    ("day", "weekOfYear" | "weekOfMonth") => 7,
                    ("day", _) => days_in_month(y, m),
                    ("month", _) => 12,
                    ("weekOfMonth", _) => {
                        let last = days_from_civil(y, m, days_in_month(y, m));
                        component_of(to_f64(last) * 86_400.0, "weekOfMonth")
                    }
                    ("hour", _) => 24,
                    _ => 60,
                };
                let first = i64::from(!matches!(of.as_str(), "hour" | "minute" | "second"));
                Value::Range(Rc::new(crate::value::RangeValue {
                    lower: Some(Value::Int(first)),
                    upper: Some(Value::Int(first + count)),
                    closed: false,
                }))
            }
            "dateInterval" => {
                let unit = get("of").as_ref().and_then(component).unwrap_or_default();
                let d = get("for")
                    .as_ref()
                    .and_then(date_arg)
                    .unwrap_or(interp.now());
                let (start, end) = interval(d, &unit);
                let args = vec![("start", Value::Date(start)), ("end", Value::Date(end))];
                interp.prelude_value("DateInterval", args, span, ctx)?
            }
            "compare" => {
                let a = date_arg(&first).unwrap_or(0.0);
                let b = get("to").as_ref().and_then(date_arg).unwrap_or(a);
                let unit = get("toGranularity")
                    .as_ref()
                    .and_then(component)
                    .unwrap_or_default();
                let order = interval(a, &unit).0.total_cmp(&interval(b, &unit).0);
                let case = match order {
                    std::cmp::Ordering::Less => "orderedAscending",
                    std::cmp::Ordering::Equal => "orderedSame",
                    std::cmp::Ordering::Greater => "orderedDescending",
                };
                Value::native("ComparisonResult", case, None, Vec::new())
            }
            // Set on a copy: `calendar.timeZone = zone`.
            _ if is_calendar_setting(method)
                && let Some(Value::Native(n)) = recv
                && let Some(v) = n.arg(method) =>
            {
                v.clone()
            }
            "firstWeekday" | "minimumDaysInFirstWeek" => Value::Int(1),
            "locale" => Value::native("Locale", "current", None, Vec::new()),
            "timeZone" => Value::native("TimeZone", "current", None, Vec::new()),
            "shortStandaloneWeekdaySymbols" => symbols(interp.config.locale, "shortWeekdaySymbols"),
            "standaloneWeekdaySymbols" => symbols(interp.config.locale, "weekdaySymbols"),
            "veryShortStandaloneWeekdaySymbols" => {
                symbols(interp.config.locale, "veryShortWeekdaySymbols")
            }
            "standaloneMonthSymbols" => symbols(interp.config.locale, "monthSymbols"),
            "shortStandaloneMonthSymbols" => symbols(interp.config.locale, "shortMonthSymbols"),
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
        ("TimeZone", recv) => Ok(match method {
            "identifier" => match recv {
                Some(Value::Native(n)) => n
                    .arg("identifier")
                    .or_else(|| n.arg("abbreviation"))
                    .cloned()
                    .unwrap_or_else(|| Value::str("GMT")),
                _ => Value::str("GMT"),
            },
            "abbreviation" => Value::str("GMT"),
            "secondsFromGMT" => Value::Int(0),
            _ => Value::Bool(false),
        }),
        ("URL", Some(Value::Native(n))) => Ok(crate::url::call(n, method, &args)),
        ("Duration", Some(d)) => {
            let secs = duration_seconds(d).unwrap_or(0.0);
            Ok(match method {
                "components" => {
                    #[allow(clippy::cast_possible_truncation)]
                    let (s, f) = (secs.trunc() as i64, (secs.fract() * 1e18) as i64);
                    Value::tuple(vec![
                        (Some(Rc::from("seconds")), Value::Int(s)),
                        (Some(Rc::from("attoseconds")), Value::Int(f)),
                    ])
                }
                "formatted" => {
                    Value::str(&interp.format_duration(secs, args.first().map(|(_, v)| v)))
                }
                _ => Value::Void,
            })
        }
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
            // `async(execute: item)`.
            let item = args
                .iter()
                .find(|(l, _)| l.as_deref() == Some("execute"))
                .map(|(_, v)| v.clone());
            let work = match (work, item) {
                (None, Some(item @ Value::Object(_))) => {
                    Some(interp.get_member(&item, "perform", span, ctx, None)?)
                }
                (work, _) => work,
            };
            match (method, work) {
                ("global", _) => Ok(Value::native("DispatchQueue", "global", None, Vec::new())),
                ("label", _) => Ok(match recv {
                    Some(Value::Native(n)) => n
                        .arg("label")
                        .cloned()
                        .unwrap_or_else(|| Value::str("main")),
                    _ => Value::str(""),
                }),
                ("concurrentPerform", Some(w)) => {
                    let n = match get("iterations") {
                        Some(Value::Int(n)) => n,
                        _ => 0,
                    };
                    for i in 0..n {
                        interp.tick(ctx.file, span)?;
                        interp.call_func(&w, vec![Value::Int(i)], span, ctx)?;
                    }
                    Ok(Value::Void)
                }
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

/// The start and the end of the year, month, week, hour… (a day by default) around `t`.
fn interval(t: f64, unit: &str) -> (f64, f64) {
    let day = (t / 86_400.0).floor() * 86_400.0;
    let (start, unit) = match unit {
        "second" => (t.floor(), unit),
        "minute" => ((t / 60.0).floor() * 60.0, unit),
        "hour" => ((t / 3600.0).floor() * 3600.0, unit),
        "weekOfYear" | "weekOfMonth" => {
            let before = to_f64(component_of(t, "weekday") - 1);
            (day - before * 86_400.0, unit)
        }
        "month" => (day - to_f64(component_of(t, "day") - 1) * 86_400.0, unit),
        "year" => {
            let jan1 = days_from_civil(component_of(t, "year"), 1, 1);
            (to_f64(jan1) * 86_400.0, unit)
        }
        _ => (day, "day"),
    };
    (start, add_component(start, unit, 1).unwrap_or(start))
}

fn add_component(base: f64, comp: &str, n: i64) -> Option<f64> {
    let secs = match comp {
        "second" => Some(1.0),
        "nanosecond" => Some(1e-9),
        "minute" => Some(60.0),
        "hour" => Some(3600.0),
        "day" | "weekday" | "dayOfYear" => Some(86_400.0),
        "weekOfYear" | "weekOfMonth" => Some(604_800.0),
        _ => None,
    };
    if let Some(unit) = secs {
        return Some(base + to_f64(n) * unit);
    }
    let months = match comp {
        "month" => n,
        "quarter" => n.checked_mul(3)?,
        "year" | "yearForWeekOfYear" => n.checked_mul(12)?,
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

pub(crate) fn difference(from: f64, to: f64, comp: &str) -> i64 {
    let delta = to - from;
    #[allow(clippy::cast_possible_truncation)]
    let by = |unit: f64| (delta / unit).trunc() as i64;
    match comp {
        "second" => by(1.0),
        "minute" => by(60.0),
        "hour" => by(3600.0),
        "day" => by(86_400.0),
        "weekOfYear" => by(604_800.0),
        // Whole months: from June 30th to July 1st there is none.
        "month" | "year" | "quarter" => {
            let a = component_of(from, "year") * 12 + component_of(from, "month");
            let b = component_of(to, "year") * 12 + component_of(to, "month");
            let mut n = b - a;
            if let Some(reached) = add_component(from, "month", n) {
                if n > 0 && reached > to {
                    n -= 1;
                } else if n < 0 && reached < to {
                    n += 1;
                }
            }
            match comp {
                "month" => n,
                "quarter" => n / 3,
                _ => n / 12,
            }
        }
        _ => 0,
    }
}

/// A component of a date (UTC Gregorian calendar).
pub(crate) fn component_of(t: f64, comp: &str) -> i64 {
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
        "quarter" => (m + 2) / 3,
        "dayOfYear" => days - days_from_civil(y, 1, 1) + 1,
        "weekOfMonth" => {
            let first = (days - d + 1 + 4).rem_euclid(7);
            (d - 1 + first) / 7 + 1
        }
        // Weeks start on Sunday and the first one contains January 1st.
        "weekOfYear" | "yearForWeekOfYear" => {
            let jan1 = days_from_civil(y, 1, 1);
            let next = days_from_civil(y + 1, 1, 1);
            let in_next = days >= next - (next + 4).rem_euclid(7);
            match (comp, in_next) {
                ("weekOfYear", true) => 1,
                ("weekOfYear", false) => (days - jan1 + (jan1 + 4).rem_euclid(7)) / 7 + 1,
                (_, true) => y + 1,
                _ => y,
            }
        }
        "weekdayOrdinal" => (d - 1) / 7 + 1,
        "era" => 1,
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
pub(crate) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub(crate) fn days_in_month(y: i64, m: i64) -> i64 {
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

/// The fields of a date (UTC Gregorian calendar).
pub(crate) struct Parts {
    pub(crate) year: i64,
    pub(crate) month: i64,
    pub(crate) day: i64,
    pub(crate) hour: i64,
    pub(crate) minute: i64,
    pub(crate) second: i64,
    /// 1 = Sunday.
    pub(crate) weekday: i64,
}

pub(crate) fn parts(t: f64) -> Parts {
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

pub(crate) fn iso8601(t: f64) -> String {
    let p = parts(t);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        p.year, p.month, p.day, p.hour, p.minute, p.second
    )
}

/// The deterministic UUID of sequence number `n`: `00000000-0000-4000-8000-00000000002A`.
fn generated_uuid(n: u64) -> u128 {
    (0x4000_u128 << 64) | (0x8000_u128 << 48) | u128::from(n & 0xFFFF_FFFF_FFFF)
}

/// The text of a UUID, in uppercase like Foundation's.
pub(crate) fn uuid_string(u: u128) -> String {
    format!(
        "{:08X}-{:04X}-{:04X}-{:04X}-{:012X}",
        u >> 96,
        (u >> 80) & 0xFFFF,
        (u >> 64) & 0xFFFF,
        (u >> 48) & 0xFFFF,
        u & 0xFFFF_FFFF_FFFF
    )
}

pub(crate) fn parse_uuid(s: &str) -> Option<u128> {
    let groups: Vec<&str> = s.split('-').collect();
    let hex = |g: &&str| g.chars().all(|c| c.is_ascii_hexdigit());
    if !groups.iter().map(|g| g.len()).eq([8, 4, 4, 4, 12]) || !groups.iter().all(hex) {
        return None;
    }
    u128::from_str_radix(&groups.concat(), 16).ok()
}

/// Groups the integer part with commas.
pub(crate) fn group(int_part: &str) -> String {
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
pub(crate) fn decimal(x: f64, min_frac: usize, max_frac: usize, grouping: bool) -> String {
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
        Value::Decimal(_) => locale.number(&crate::formatters::number(v, false, 0, 38, true)),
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
    /// `.notation(.compactName)`.
    compact: bool,
    /// `.sign(strategy: .always())`.
    plus: bool,
}

/// `x` as `.rounded(rule: .down, increment: 5)` of a format style writes it.
fn round_to(x: f64, args: &[(String, Value)]) -> f64 {
    let step = (args.iter())
        .find(|(k, _)| k == "increment")
        .and_then(|(_, v)| as_f64(v))
        .filter(|s| *s > 0.0);
    let Some(step) = step else {
        return x;
    };
    let rule = args.iter().find_map(|(k, v)| match v {
        Value::Native(n) if k == "rule" => Some(n.member.to_string()),
        _ => None,
    });
    let q = x / step;
    step * match rule.as_deref() {
        Some("up") => q.ceil(),
        Some("down") => q.floor(),
        Some("towardZero") => q.trunc(),
        Some("awayFromZero") => q.abs().ceil().copysign(q),
        Some("toNearestOrAwayFromZero") => q.round(),
        _ => q.round_ties_even(),
    }
}

/// `1.2K`, `34M`: the compact notation of `en_US`.
fn compact(x: f64, max_frac: Option<usize>) -> Option<String> {
    let (unit, name) = match x.abs() {
        a if a >= 999_500_000_000.0 => (1e12, "T"),
        a if a >= 999_500_000.0 => (1e9, "B"),
        a if a >= 999_500.0 => (1e6, "M"),
        a if a >= 999.5 => (1e3, "K"),
        _ => return None,
    };
    let v = x / unit;
    let digits = max_frac.unwrap_or(usize::from(v.abs() < 9.95));
    Some(format!("{}{name}", decimal(v, 0, digits, false)))
}

impl Interp {
    /// Formats `v` with a `FormatStyle` value (`.number.precision(.fractionLength(1))`,
    /// `.currency(code: "EUR")`, `.percent`, `.dateTime.hour().minute()`).
    pub(crate) fn format_with_style(&self, v: &Value, style: &Value) -> String {
        let mut chain: Vec<(String, Vec<(String, Value)>)> = Vec::new();
        let mut cur = Some(style.clone());
        while let Some(Value::Native(n)) = cur {
            // `Decimal.FormatStyle.Currency(code:)`, `Date.FormatStyle()`.
            let member = match (&*n.member, &*n.ty) {
                ("init", "NumberFormatStyle") => "number",
                ("init", ty) if ty.ends_with("Currency") => "currency",
                ("init", ty) if ty.ends_with("Percent") => "percent",
                ("init", "DateFormatStyle") => "dateTime",
                (member, _) => member,
            };
            chain.push((
                member.to_owned(),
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
        let mut rounding: Option<Vec<(String, Value)>> = None;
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
                "rounded" => rounding = Some(args.clone()),
                "grouping" => {
                    let never = args.first().is_some_and(
                        |(_, v)| matches!(v, Value::Native(n) if &*n.member == "never"),
                    );
                    opts.grouping = Some(!never);
                }
                "notation" => {
                    opts.compact = args.first().is_some_and(
                        |(_, v)| matches!(v, Value::Native(n) if &*n.member == "compactName"),
                    );
                }
                "sign" => {
                    opts.plus = args.first().is_some_and(
                        |(_, v)| matches!(v, Value::Native(n) if &*n.member == "always"),
                    );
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
        let rounded = rounding.and_then(|args| {
            // The increment of a percentage counts percents.
            let scale = if base == "percent" && !matches!(v, Value::Int(_)) {
                100.0
            } else {
                1.0
            };
            as_f64(v).map(|x| Value::Double(round_to(x * scale, &args) / scale))
        });
        let v = rounded.as_ref().unwrap_or(v);
        let of_text = matches!(style, Value::Native(n) if &*n.ty == "DateStyle" || n.ty.ends_with(".DateStyle"));
        let x = as_f64(v);
        if let Some(s) = self.special_style(v, &base, &base_args, of_text) {
            return s;
        }
        let plus = if opts.plus && x.is_some_and(|x| x > 0.0) {
            "+"
        } else {
            ""
        };
        if opts.compact
            && matches!(base.as_str(), "number" | "currency")
            && let Some(s) = x.and_then(|x| compact(x, opts.max_frac))
        {
            if base == "currency" {
                let code = currency_code(&base_args);
                let (symbol, _) = crate::formatters::currency_symbol(&code);
                let body = s.strip_prefix('-');
                let s = locale.currency(body.is_some(), symbol, body.unwrap_or(&s));
                return format!("{plus}{s}");
            }
            return format!("{plus}{}", locale.number(&s));
        }
        let text = match base.as_str() {
            "number" => match (v, opts.max_frac) {
                (Value::Int(_), None) => {
                    if opts.grouping == Some(false) {
                        locale.digits(&crate::describe::description(v))
                    } else {
                        format_number_default(locale, v)
                    }
                }
                _ => locale.number(&crate::formatters::number(
                    v,
                    false,
                    opts.min_frac.unwrap_or(0),
                    opts.max_frac.unwrap_or(6),
                    opts.grouping.unwrap_or(true),
                )),
            },
            "percent" => locale.percent(&format!(
                "{}%",
                crate::formatters::number(
                    v,
                    !matches!(v, Value::Int(_)),
                    opts.min_frac.unwrap_or(0),
                    opts.max_frac.unwrap_or(6),
                    opts.grouping.unwrap_or(true)
                )
            )),
            "currency" => currency(locale, v, &currency_code(&base_args), &opts),
            "dateTime" => match v {
                Value::Date(t) if date_fields.is_empty() => {
                    let style = |label: &str| {
                        base_args
                            .iter()
                            .find(|(k, _)| k == label)
                            .and_then(|(_, v)| match v {
                                Value::Native(n) => Some(n.member.to_string()),
                                _ => None,
                            })
                    };
                    match (style("date"), style("time")) {
                        (None, None) => format_fields(locale, *t, &date_fields),
                        (d, h) => format_date_in(
                            locale,
                            *t,
                            d.as_deref().filter(|s| *s != "omitted"),
                            h.as_deref().filter(|s| *s != "omitted"),
                        ),
                    }
                }
                Value::Date(t) => format_fields(locale, *t, &date_fields),
                other => format_number_default(locale, other),
            },
            "iso8601" => match v {
                Value::Date(t) => iso8601(*t),
                other => format_number_default(locale, other),
            },
            _ => format_number_default(locale, v),
        };
        if plus.is_empty() || !matches!(base.as_str(), "number" | "percent" | "currency") {
            return text;
        }
        format!("{plus}{text}")
    }
}

/// The `code:` of `.currency(code: "EUR")`.
fn currency_code(args: &[(String, Value)]) -> String {
    let code = args.iter().find_map(|(k, v)| match v {
        Value::Str(s) if k == "code" => Some(s.to_string()),
        _ => None,
    });
    code.unwrap_or_else(|| "USD".to_owned())
}

fn currency(locale: &Locale, v: &Value, code: &str, opts: &NumberOptions) -> String {
    let (symbol, digits) = crate::formatters::currency_symbol(code);
    let min = opts.min_frac.unwrap_or(digits);
    let max = opts.max_frac.unwrap_or(digits);
    let n = crate::formatters::number(v, false, min, max, opts.grouping.unwrap_or(true));
    let body = n.strip_prefix('-');
    locale.currency(body.is_some(), symbol, body.unwrap_or(&n))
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
        // "Monday, Dec 21 at 4:30 PM" with a named month, "12/21, 4:30 PM" with a number
        // (iOS 18.6 Simulator).
        (false, false) if month.is_some() && !numeric_month => {
            format!("{date_part} at {time_part}")
        }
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

/// `true` for a `Duration` (`.milliseconds(300)`).
pub(crate) fn is_duration(v: &Value) -> bool {
    matches!(v, Value::Native(_)) && duration_seconds(v).is_some()
}

/// Seconds of a `Duration` value (`.seconds(2)`, `.milliseconds(500)`) or a number.
pub(crate) fn duration_seconds(v: &Value) -> Option<f64> {
    if let Some(n) = as_f64(v) {
        return Some(n);
    }
    let Value::Native(n) = v else { return None };
    if &*n.member == "zero" {
        return Some(0.0);
    }
    let x = n.args.first().and_then(|(_, a)| as_f64(a))?;
    Some(match &*n.member {
        "seconds" => x,
        "milliseconds" => x / 1e3,
        "microseconds" => x / 1e6,
        "nanoseconds" => x / 1e9,
        _ => return None,
    })
}

/// The labelled arguments of an initializer, kept by the value it makes.
fn named_args(args: Args) -> Vec<(Rc<str>, Value)> {
    args.into_iter()
        .filter_map(|(l, v)| Some((l?, v)))
        .collect()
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
                &Value::Double(1234.5),
                "USD",
                &NumberOptions::default()
            ),
            "$1,234.50"
        );
        assert_eq!(
            currency(
                &crate::locale::EN_US,
                &Value::Double(-5.0),
                "EUR",
                &NumberOptions::default()
            ),
            "-€5.00"
        );
        assert_eq!(
            currency(
                &crate::locale::EN_US,
                &Value::Double(1234.5),
                "JPY",
                &NumberOptions::default()
            ),
            "¥1,234"
        );
        assert_eq!(
            uuid_string(generated_uuid(1)),
            "00000000-0000-4000-8000-000000000001"
        );
        let text = "E621E1F8-C36C-495A-93FC-0C247A3E6E5F";
        assert_eq!(parse_uuid(text).map(uuid_string).as_deref(), Some(text));
        assert_eq!(parse_uuid("E621E1F8-C36C-495A-93FC"), None);
    }
}
