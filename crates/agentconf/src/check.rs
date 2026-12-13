//! Invariants of the configuration planner, for the fuzzers (`cargo xtask fuzz --target setup`,
//! `cargo fuzz run setup_plan`) and the tests.
//!
//! For any text (valid or not) and any entry:
//! - [`read_entry`] and [`plan`] return without panicking;
//! - a planned write is idempotent: planning again on the result gives [`Plan::Unchanged`], and
//!   [`read_entry`] on the result finds exactly the entry;
//! - in JSON, everything but `mcpServers.swiftpeek` keeps its parsed value (the edit is local);
//! - [`Plan::Unchanged`] means [`read_entry`] already finds an equivalent entry;
//! - [`unified_diff`] of the edit does not panic.

use serde_json::Value;

use crate::{Entry, Format, Found, Plan, SERVER, plan, read_entry, unified_diff};

/// Entries the fuzzers try (plain, with spaces, quotes, backslashes and non-ASCII characters).
pub fn sample_entries() -> Vec<Entry> {
    let mcp = || vec!["mcp".to_owned()];
    vec![
        Entry {
            command: r"C:\Tools\SwiftPeek\swiftpeek.exe".to_owned(),
            args: mcp(),
        },
        Entry {
            command: r"C:\Users\Zoë O'Brien\scoop\apps\swiftpeek\current\swiftpeek.exe".to_owned(),
            args: mcp(),
        },
        Entry {
            command: "D:/odd \"dir\"/\t#[x]/swiftpeek.exe".to_owned(),
            args: vec!["mcp".to_owned(), "--headless".to_owned()],
        },
    ]
}

/// Checks the invariants for `text` in `format` with `entry`.
pub fn check_config(format: Format, text: &str, entry: &Entry) -> Result<(), String> {
    let read = read_entry(format, text);
    let planned = plan(format, Some(text), entry);
    match planned {
        Err(_) => Ok(()),
        Ok(Plan::Unchanged) => match read {
            Ok(Found::Entry(e)) if e.same_as(entry) => Ok(()),
            other => Err(format!(
                "plan says unchanged but read_entry gives {other:?}"
            )),
        },
        Ok(Plan::Write { old, new, .. }) => {
            if old.as_deref() != Some(text) {
                return Err("plan's `old` is not the input".to_owned());
            }
            let _ = unified_diff(old.as_deref(), &new, "cfg");
            match plan(format, Some(&new), entry) {
                Ok(Plan::Unchanged) => {}
                other => return Err(format!("not idempotent: second plan gives {other:?}")),
            }
            match read_entry(format, &new) {
                Ok(Found::Entry(e)) if e == *entry => {}
                other => return Err(format!("written entry reads back as {other:?}")),
            }
            if format == Format::Json {
                json_rest_preserved(text, &new)?;
            }
            Ok(())
        }
    }
}

/// Checks the invariants for raw fuzzer bytes: the first byte picks the format and the entry.
pub fn check_bytes(data: &[u8]) -> Result<(), String> {
    let Some((&first, rest)) = data.split_first() else {
        return Ok(());
    };
    let format = if first & 1 == 0 {
        Format::Json
    } else {
        Format::Toml
    };
    let entries = sample_entries();
    let entry = entries
        .get(usize::from(first >> 1) % entries.len())
        .cloned()
        .unwrap_or_else(|| Entry {
            command: "swiftpeek.exe".to_owned(),
            args: Vec::new(),
        });
    let text = String::from_utf8_lossy(rest);
    check_config(format, &text, &entry)
}

/// The JSON document without `mcpServers.swiftpeek` (and without an `mcpServers` object left
/// empty by that removal when `drop_empty`).
fn without_ours(text: &str, drop_empty: bool) -> Option<Value> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty() {
        return Some(Value::Object(serde_json::Map::new()));
    }
    let mut doc: Value = serde_json::from_str(text).ok()?;
    if let Some(Value::Object(servers)) = doc.get_mut("mcpServers") {
        servers.remove(SERVER);
        if drop_empty
            && servers.is_empty()
            && let Value::Object(root) = &mut doc
        {
            root.remove("mcpServers");
        }
    }
    Some(doc)
}

fn json_rest_preserved(old: &str, new: &str) -> Result<(), String> {
    let had_servers = old
        .strip_prefix('\u{feff}')
        .unwrap_or(old)
        .parse::<Value>()
        .ok()
        .is_some_and(|d| d.get("mcpServers").is_some());
    let before = without_ours(old, false);
    let after = without_ours(new, !had_servers);
    match (before, after) {
        (Some(b), Some(a)) if a == b => Ok(()),
        (Some(_), Some(_)) => Err("the edit changed JSON outside mcpServers.swiftpeek".to_owned()),
        (_, None) => Err("the written JSON does not parse".to_owned()),
        (None, Some(_)) => Err("planned a write over JSON that does not parse".to_owned()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    const SEEDS: &[(Format, &str)] = &[
        (Format::Json, ""),
        (Format::Json, "{}"),
        (Format::Json, "\u{feff}{\r\n\t\"a\": 1\r\n}\r\n"),
        (
            Format::Json,
            r#"{"numStartups": 3, "mcpServers": {"other": {"command": "x"}}, "projects": {}}"#,
        ),
        (
            Format::Json,
            r#"{"mcpServers": {"swiftpeek": {"command": "old.exe", "args": ["mcp"]}}}"#,
        ),
        (Format::Json, r#"{"mcpServers": []}"#),
        (Format::Json, "[1, 2]"),
        (Format::Json, "{\"a\": \"\\u00e9\\\"}\"}"),
        (Format::Toml, ""),
        (
            Format::Toml,
            "model = \"o3\"\n# comment\n[mcp_servers.other]\ncommand = 'x'\n",
        ),
        (
            Format::Toml,
            "[mcp_servers.swiftpeek]\ncommand = \"a\"\nargs = [\n  \"mcp\",\n]\n[mcp_servers.swiftpeek.env]\nA = \"1\"\n",
        ),
        (
            Format::Toml,
            "a = \"\"\"\n[mcp_servers.swiftpeek]\n\"\"\"\n",
        ),
        (Format::Toml, "mcp_servers.swiftpeek.command = 'x'\n"),
    ];

    #[test]
    fn invariants_hold_on_the_seeds() {
        for (format, text) in SEEDS {
            for entry in sample_entries() {
                check_config(*format, text, &entry)
                    .unwrap_or_else(|e| panic!("{format:?} {text:?}: {e}"));
            }
        }
    }

    #[test]
    fn invariants_hold_on_truncations_of_the_seeds() {
        for (format, text) in SEEDS {
            for cut in 0..=text.len() {
                if let Some(prefix) = text.get(..cut) {
                    for entry in sample_entries() {
                        check_config(*format, prefix, &entry)
                            .unwrap_or_else(|e| panic!("{format:?} {prefix:?}: {e}"));
                    }
                }
            }
        }
    }

    #[test]
    fn raw_bytes_never_panic() {
        for data in [
            &b""[..],
            b"\x00",
            b"\x01[mcp_servers.swiftpeek]",
            b"\x02{\"mcpServers\":{}}",
        ] {
            let _ = check_bytes(data);
        }
    }
}
