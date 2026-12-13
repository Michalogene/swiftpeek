//! `swiftpeek setup <claude|cursor|codex>`: writes the SwiftPeek MCP entry
//! (`command` = this binary, `args` = `["mcp"]`) into an agent's configuration file
//! (ARCHITECTURE §3, §7; ADR-0013).
//!
//! The edit is idempotent and never silent: the change is shown as a diff, an equivalent entry
//! is left alone, and a *different* `swiftpeek` entry is only replaced with `--force`. Files are
//! edited textually so that everything else (key order, indentation, comments in TOML, line
//! endings, a BOM) is preserved byte for byte, then re-parsed to check the result. No TOML or
//! JSON-editing dependency is needed: the JSON is validated by `serde_json` first and the TOML
//! subset touched is the `[mcp_servers.swiftpeek]` table only.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// The MCP server name written into every agent configuration.
pub(crate) const SERVER: &str = "swiftpeek";

/// An agent SwiftPeek can be configured for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Agent {
    Claude,
    Cursor,
    Codex,
}

impl Agent {
    pub(crate) const ALL: [Self; 3] = [Self::Claude, Self::Cursor, Self::Codex];

    pub(crate) fn parse(s: &str) -> Option<Self> {
        match s {
            "claude" | "claude-code" => Some(Self::Claude),
            "cursor" => Some(Self::Cursor),
            "codex" => Some(Self::Codex),
            _ => None,
        }
    }

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Cursor => "cursor",
            Self::Codex => "codex",
        }
    }

    pub(crate) fn display(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Cursor => "Cursor",
            Self::Codex => "Codex",
        }
    }

    /// What to do after a change so the agent loads the server.
    fn reload_hint(self) -> &'static str {
        match self {
            Self::Claude => "Restart Claude Code (or run /mcp) to load SwiftPeek.",
            Self::Cursor => "Reload Cursor's MCP servers (Settings › MCP) to load SwiftPeek.",
            Self::Codex => "Restart Codex to load SwiftPeek.",
        }
    }
}

/// Where configuration files live (from the process environment, or set by tests).
#[derive(Debug, Clone)]
pub(crate) struct Env {
    /// The user's home directory (`USERPROFILE`, else `HOME`).
    pub(crate) home: Option<PathBuf>,
    /// The current directory (project-scope files).
    pub(crate) cwd: PathBuf,
    /// `CLAUDE_CONFIG_DIR`, when set.
    pub(crate) claude_config_dir: Option<PathBuf>,
    /// `CODEX_HOME`, when set.
    pub(crate) codex_home: Option<PathBuf>,
}

impl Env {
    pub(crate) fn from_process() -> Self {
        let var = |name: &str| {
            std::env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let home = if cfg!(windows) {
            var("USERPROFILE").or_else(|| var("HOME"))
        } else {
            var("HOME")
        };
        Self {
            home,
            cwd: std::env::current_dir().unwrap_or_default(),
            claude_config_dir: var("CLAUDE_CONFIG_DIR"),
            codex_home: var("CODEX_HOME"),
        }
    }

    fn home(&self) -> Result<&Path, String> {
        self.home
            .as_deref()
            .ok_or_else(|| "cannot find the home directory (USERPROFILE / HOME)".to_owned())
    }

    /// Claude Code's user configuration (`~/.claude.json`, or in `CLAUDE_CONFIG_DIR`).
    pub(crate) fn claude_user(&self) -> Result<PathBuf, String> {
        match &self.claude_config_dir {
            Some(dir) => Ok(dir.join(".claude.json")),
            None => Ok(self.home()?.join(".claude.json")),
        }
    }

    /// Codex's configuration (`~/.codex/config.toml`, or in `CODEX_HOME`).
    pub(crate) fn codex_config(&self) -> Result<PathBuf, String> {
        match &self.codex_home {
            Some(dir) => Ok(dir.join("config.toml")),
            None => Ok(self.home()?.join(".codex").join("config.toml")),
        }
    }
}

/// File format of a configuration file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    /// `{"mcpServers": {"swiftpeek": {…}}}` (Claude Code, Cursor).
    Json,
    /// `[mcp_servers.swiftpeek]` (Codex).
    Toml,
}

/// A configuration file to write the entry into.
#[derive(Debug, Clone)]
pub(crate) struct Target {
    pub(crate) agent: Agent,
    pub(crate) scope: &'static str,
    pub(crate) path: PathBuf,
    pub(crate) format: Format,
}

/// The file `setup` writes for `agent` (user scope, or the project in the current directory).
pub(crate) fn target(agent: Agent, project: bool, env: &Env) -> Result<Target, String> {
    let (scope, path, format) = match (agent, project) {
        (Agent::Claude, false) => ("user", env.claude_user()?, Format::Json),
        (Agent::Claude, true) => ("project", env.cwd.join(".mcp.json"), Format::Json),
        (Agent::Cursor, false) => (
            "user",
            env.home()?.join(".cursor").join("mcp.json"),
            Format::Json,
        ),
        (Agent::Cursor, true) => (
            "project",
            env.cwd.join(".cursor").join("mcp.json"),
            Format::Json,
        ),
        (Agent::Codex, false) => ("user", env.codex_config()?, Format::Toml),
        (Agent::Codex, true) => {
            return Err(
                "Codex reads MCP servers from its user configuration only; run `swiftpeek setup codex` without --project"
                    .to_owned(),
            );
        }
    };
    Ok(Target {
        agent,
        scope,
        path,
        format,
    })
}

/// The MCP server entry: a command and its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) command: String,
    pub(crate) args: Vec<String>,
}

impl Entry {
    /// The entry for this binary: `<exe> mcp`.
    pub(crate) fn for_exe(exe: &Path) -> Self {
        let text = exe.display().to_string();
        // `\\?\C:\…` verbatim paths confuse some agents' process spawners.
        let command = text
            .strip_prefix(r"\\?\")
            .filter(|rest| !rest.starts_with("UNC\\"))
            .map_or_else(|| text.clone(), str::to_owned);
        Self {
            command,
            args: vec!["mcp".to_owned()],
        }
    }

    fn to_json(&self) -> Value {
        serde_json::json!({ "command": self.command, "args": self.args })
    }

    /// `true` when `other` launches the same program with the same arguments (paths compared
    /// the Windows way: case and separators ignored).
    pub(crate) fn same_as(&self, other: &Self) -> bool {
        same_path(&self.command, &other.command) && self.args == other.args
    }

    pub(crate) fn describe(&self) -> String {
        format!("command {}, args {:?}", self.command, self.args)
    }
}

/// Paths compared the Windows way (ASCII case-insensitive, `/` = `\`).
pub(crate) fn same_path(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.replace('/', "\\").to_ascii_lowercase();
    norm(a) == norm(b)
}

/// The edit `setup` would make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Plan {
    /// An equivalent entry is already there.
    Unchanged,
    /// Write `new` (the file did not exist when `old` is `None`). `replaces` describes a
    /// different `swiftpeek` entry that would be overwritten (needs `--force`).
    Write {
        old: Option<String>,
        new: String,
        replaces: Option<String>,
    },
}

/// Plans the edit of a configuration file whose current contents are `existing`.
pub(crate) fn plan(format: Format, existing: Option<&str>, entry: &Entry) -> Result<Plan, String> {
    match format {
        Format::Json => plan_json(existing, entry),
        Format::Toml => plan_toml(existing, entry),
    }
}

/// The `swiftpeek` entry found in a configuration file, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Found {
    /// No `swiftpeek` server.
    Absent,
    /// A `swiftpeek` server launching a command.
    Entry(Entry),
    /// A `swiftpeek` server that is not a plain command (URL transport, unexpected shape).
    Other(String),
}

/// Reads the `swiftpeek` entry of a configuration file (for `doctor`).
pub(crate) fn read_entry(format: Format, text: &str) -> Result<Found, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match format {
        Format::Json => {
            if text.trim().is_empty() {
                return Ok(Found::Absent);
            }
            let doc: Value =
                serde_json::from_str(text).map_err(|e| format!("invalid JSON: {e}"))?;
            Ok(json_found(
                doc.get("mcpServers").and_then(|s| s.get(SERVER)),
            ))
        }
        Format::Toml => {
            let scan = scan_toml(text);
            if let Some(why) = scan.unsupported {
                return Err(why);
            }
            Ok(match scan.ours {
                None => Found::Absent,
                Some(t) => {
                    let command = t.command.as_ref().and_then(|c| c.value.clone());
                    let args = match &t.args {
                        None => Some(Vec::new()),
                        Some(a) => a.value.clone(),
                    };
                    match (command, args) {
                        (Some(command), Some(args)) => Found::Entry(Entry { command, args }),
                        _ => Found::Other(t.describe()),
                    }
                }
            })
        }
    }
}

/// Interprets a JSON server entry.
pub(crate) fn json_found(value: Option<&Value>) -> Found {
    let Some(value) = value else {
        return Found::Absent;
    };
    let command = value.get("command").and_then(Value::as_str);
    let args = match value.get("args") {
        None => Some(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|a| a.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>(),
        Some(_) => None,
    };
    match (command, args) {
        (Some(c), Some(a)) => Found::Entry(Entry {
            command: c.to_owned(),
            args: a,
        }),
        _ => Found::Other(compact(value)),
    }
}

fn compact(value: &Value) -> String {
    let s = value.to_string();
    if s.chars().count() > 120 {
        let cut: String = s.chars().take(117).collect();
        format!("{cut}...")
    } else {
        s
    }
}

// ---------------------------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------------------------

fn plan_json(existing: Option<&str>, entry: &Entry) -> Result<Plan, String> {
    let raw = existing.unwrap_or("");
    let (bom, text) = match raw.strip_prefix('\u{feff}') {
        Some(rest) => ("\u{feff}", rest),
        None => ("", raw),
    };
    if text.trim().is_empty() {
        let new = fresh_json(entry, "\n");
        return Ok(Plan::Write {
            old: existing.map(str::to_owned),
            new: format!("{bom}{new}"),
            replaces: None,
        });
    }
    let doc: Value = serde_json::from_str(text).map_err(|e| format!("invalid JSON: {e}"))?;
    let Some(root) = doc.as_object() else {
        return Err("the top level is not a JSON object".to_owned());
    };
    let nl = line_ending(text);
    let s = text.as_bytes();
    let open = skip_ws(s, 0);
    let (members, close) = object_members(text, open).ok_or("cannot scan the JSON object")?;
    let unit = indent_unit(text, open, &members);
    let new_text = match root.get("mcpServers") {
        None => insert_member(
            text,
            open,
            &members,
            close,
            "mcpServers",
            Piece::Servers(entry),
            &unit,
            nl,
        ),
        Some(Value::Object(servers)) => {
            let m = members
                .iter()
                .rev()
                .find(|m| m.key == "mcpServers")
                .ok_or("cannot find `mcpServers`")?;
            let (inner, inner_close) =
                object_members(text, m.value_start).ok_or("cannot scan `mcpServers`")?;
            match servers.get(SERVER) {
                Some(current) => {
                    let replaces = match json_found(Some(current)) {
                        Found::Entry(e) if e.same_as(entry) => return Ok(Plan::Unchanged),
                        Found::Entry(e) => e.describe(),
                        Found::Other(s) => s,
                        Found::Absent => compact(current),
                    };
                    let ours = inner
                        .iter()
                        .rev()
                        .find(|m| m.key == SERVER)
                        .ok_or("cannot find the `swiftpeek` entry")?;
                    let indent = line_indent(text, ours.key_start);
                    let value = render_piece(Piece::Entry(entry), &indent, &unit, nl);
                    let new = splice(text, ours.value_start, ours.value_end, &value);
                    return finish_json(existing, bom, new, entry, Some(replaces));
                }
                None => insert_member(
                    text,
                    m.value_start,
                    &inner,
                    inner_close,
                    SERVER,
                    Piece::Entry(entry),
                    &unit,
                    nl,
                ),
            }
        }
        Some(_) => return Err("`mcpServers` is not a JSON object".to_owned()),
    };
    finish_json(existing, bom, new_text, entry, None)
}

/// Checks the edited document and builds the plan.
fn finish_json(
    existing: Option<&str>,
    bom: &str,
    new: String,
    entry: &Entry,
    replaces: Option<String>,
) -> Result<Plan, String> {
    let doc: Value = serde_json::from_str(&new)
        .map_err(|e| format!("internal error: the edited JSON does not parse ({e})"))?;
    match json_found(doc.get("mcpServers").and_then(|s| s.get(SERVER))) {
        Found::Entry(e) if e == *entry => {}
        _ => return Err("internal error: the edited JSON lacks the entry".to_owned()),
    }
    Ok(Plan::Write {
        old: existing.map(str::to_owned),
        new: format!("{bom}{new}"),
        replaces,
    })
}

fn fresh_json(entry: &Entry, nl: &str) -> String {
    format!(
        "{{{nl}  \"mcpServers\": {}{nl}}}{nl}",
        render_piece(Piece::Servers(entry), "  ", "  ", nl)
    )
}

fn line_ending(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

fn splice(text: &str, start: usize, end: usize, with: &str) -> String {
    let mut out = String::with_capacity(text.len() + with.len());
    out.push_str(text.get(..start).unwrap_or(text));
    out.push_str(with);
    out.push_str(text.get(end..).unwrap_or(""));
    out
}

/// A JSON value written by `setup`, rendered with the document's indentation and key order
/// (`serde_json` sorts object keys).
#[derive(Debug, Clone, Copy)]
enum Piece<'a> {
    /// `{"command": …, "args": […]}`.
    Entry(&'a Entry),
    /// `{"swiftpeek": <entry>}`.
    Servers(&'a Entry),
}

/// Renders `piece` with `unit` indentation, continuation lines prefixed by `base`.
fn render_piece(piece: Piece<'_>, base: &str, unit: &str, nl: &str) -> String {
    let inner = format!("{base}{unit}");
    match piece {
        Piece::Entry(e) => {
            let mut out = format!(
                "{{{nl}{inner}\"command\": {},{nl}{inner}\"args\": [",
                jstr(&e.command)
            );
            for (i, a) in e.args.iter().enumerate() {
                let sep = if i + 1 < e.args.len() { "," } else { "" };
                let _ = write!(out, "{nl}{inner}{unit}{}{sep}", jstr(a));
            }
            if !e.args.is_empty() {
                let _ = write!(out, "{nl}{inner}");
            }
            let _ = write!(out, "]{nl}{base}}}");
            out
        }
        Piece::Servers(e) => format!(
            "{{{nl}{inner}{}: {}{nl}{base}}}",
            jstr(SERVER),
            render_piece(Piece::Entry(e), &inner, unit, nl)
        ),
    }
}

/// A JSON string literal.
fn jstr(s: &str) -> String {
    Value::String(s.to_owned()).to_string()
}

/// A member of a JSON object: its key and byte spans.
#[derive(Debug)]
struct Member {
    key: String,
    key_start: usize,
    value_start: usize,
    value_end: usize,
}

fn skip_ws(s: &[u8], mut i: usize) -> usize {
    while let Some(c) = s.get(i) {
        if matches!(c, b' ' | b'\t' | b'\n' | b'\r') {
            i += 1;
        } else {
            break;
        }
    }
    i
}

/// End (exclusive) of the string starting at `i` (`"`).
fn skip_string(s: &[u8], i: usize) -> Option<usize> {
    if s.get(i) != Some(&b'"') {
        return None;
    }
    let mut j = i + 1;
    loop {
        match s.get(j)? {
            b'\\' => j += 2,
            b'"' => return Some(j + 1),
            _ => j += 1,
        }
    }
}

/// End (exclusive) of the JSON value starting at `i`.
fn skip_value(s: &[u8], i: usize) -> Option<usize> {
    match s.get(i)? {
        b'"' => skip_string(s, i),
        b'{' | b'[' => {
            let mut depth = 0usize;
            let mut j = i;
            loop {
                match s.get(j)? {
                    b'"' => {
                        j = skip_string(s, j)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth = depth.checked_sub(1)?;
                        if depth == 0 {
                            return Some(j + 1);
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
        }
        _ => {
            let mut j = i;
            while let Some(c) = s.get(j) {
                if matches!(c, b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r') {
                    break;
                }
                j += 1;
            }
            (j > i).then_some(j)
        }
    }
}

/// The members of the object whose `{` is at `open`, and the index of its `}`.
fn object_members(text: &str, open: usize) -> Option<(Vec<Member>, usize)> {
    let s = text.as_bytes();
    if s.get(open) != Some(&b'{') {
        return None;
    }
    let mut out = Vec::new();
    let mut i = skip_ws(s, open + 1);
    if s.get(i) == Some(&b'}') {
        return Some((out, i));
    }
    loop {
        let key_start = i;
        let key_end = skip_string(s, i)?;
        let key: String = serde_json::from_str(text.get(key_start..key_end)?).ok()?;
        i = skip_ws(s, key_end);
        if s.get(i) != Some(&b':') {
            return None;
        }
        i = skip_ws(s, i + 1);
        let value_start = i;
        let value_end = skip_value(s, i)?;
        out.push(Member {
            key,
            key_start,
            value_start,
            value_end,
        });
        i = skip_ws(s, value_end);
        match s.get(i)? {
            b',' => i = skip_ws(s, i + 1),
            b'}' => return Some((out, i)),
            _ => return None,
        }
    }
}

/// Leading whitespace of the line containing byte `i`.
fn line_indent(text: &str, i: usize) -> String {
    let before = text.get(..i).unwrap_or("");
    let line_start = before.rfind('\n').map_or(0, |p| p + 1);
    text.get(line_start..)
        .unwrap_or("")
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect()
}

/// The indentation step of the document (from the root's first member), default 2 spaces.
fn indent_unit(text: &str, open: usize, members: &[Member]) -> String {
    if let Some(first) = members.first()
        && text
            .get(open..first.key_start)
            .is_some_and(|gap| gap.contains('\n'))
    {
        let unit = line_indent(text, first.key_start);
        if !unit.is_empty() {
            return unit;
        }
    }
    "  ".to_owned()
}

/// Inserts `"key": value` as the last member of the object at `open`.
#[allow(clippy::too_many_arguments)]
fn insert_member(
    text: &str,
    open: usize,
    members: &[Member],
    close: usize,
    key: &str,
    value: Piece<'_>,
    unit: &str,
    nl: &str,
) -> String {
    let outer = line_indent(text, open);
    let indent = match members.first() {
        Some(first)
            if text
                .get(open..first.key_start)
                .is_some_and(|gap| gap.contains('\n')) =>
        {
            line_indent(text, first.key_start)
        }
        _ => format!("{outer}{unit}"),
    };
    let member = format!("{}: {}", jstr(key), render_piece(value, &indent, unit, nl));
    match members.last() {
        Some(last) => splice(
            text,
            last.value_end,
            last.value_end,
            &format!(",{nl}{indent}{member}"),
        ),
        None => splice(
            text,
            open + 1,
            close,
            &format!("{nl}{indent}{member}{nl}{outer}"),
        ),
    }
}

// ---------------------------------------------------------------------------------------------
// TOML (the `[mcp_servers.swiftpeek]` table only)
// ---------------------------------------------------------------------------------------------

const TOML_TABLE: &str = "mcp_servers.swiftpeek";

/// A `key = value` of our table: its value (`None` when it is not a plain string / string
/// array), the byte range of its lines and its source.
#[derive(Debug, Clone)]
struct Slot<T> {
    value: Option<T>,
    start: usize,
    end: usize,
    src: String,
}

/// Our table in a TOML document.
#[derive(Debug, Default)]
struct OurTable {
    /// End of the header line (start of the body).
    body_start: usize,
    command: Option<Slot<String>>,
    args: Option<Slot<Vec<String>>>,
}

impl OurTable {
    /// The entry, when `command` and `args` are both plain values.
    fn entry(&self) -> Option<Entry> {
        Some(Entry {
            command: self.command.as_ref()?.value.clone()?,
            args: self.args.as_ref()?.value.clone()?,
        })
    }

    fn describe(&self) -> String {
        let command = self.command.as_ref().and_then(|c| c.value.clone());
        let args = match &self.args {
            None => Some(Vec::new()),
            Some(a) => a.value.clone(),
        };
        match (command, args) {
            (Some(command), Some(args)) => Entry { command, args }.describe(),
            _ => {
                let srcs: Vec<&str> = [
                    self.command.as_ref().map(|c| c.src.trim()),
                    self.args.as_ref().map(|a| a.src.trim()),
                ]
                .into_iter()
                .flatten()
                .collect();
                if srcs.is_empty() {
                    "a table without `command`".to_owned()
                } else {
                    srcs.join("; ")
                }
            }
        }
    }
}

#[derive(Debug, Default)]
struct TomlScan {
    ours: Option<OurTable>,
    /// The server is defined in a way this editor does not change (inline table, dotted keys).
    unsupported: Option<String>,
}

/// Lines of `text` with their byte offsets (`start`, end without the line break, next start).
fn lines_with_offsets(text: &str) -> Vec<(usize, &str, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    for piece in text.split_inclusive('\n') {
        let next = start + piece.len();
        let line = piece.trim_end_matches(['\n', '\r']);
        out.push((start, line, next));
        start = next;
    }
    out
}

/// The normalized name of a table header line (`[a . "b"]` → `a.b`), if it is one.
fn header_name(line: &str) -> Option<String> {
    let t = line.trim_start();
    let inner = t.strip_prefix('[')?;
    let (inner, double) = match inner.strip_prefix('[') {
        Some(rest) => (rest, true),
        None => (inner, false),
    };
    let close = inner.find(']')?;
    let name: String = inner
        .get(..close)?
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '"' && *c != '\'')
        .collect();
    Some(if double { format!("[{name}]") } else { name })
}

/// The normalized key of a `key = value` line.
fn key_of(line: &str) -> Option<String> {
    let t = line.trim_start();
    if t.is_empty() || t.starts_with('#') || t.starts_with('[') {
        return None;
    }
    let eq = t.find('=')?;
    Some(
        t.get(..eq)?
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '"' && *c != '\'')
            .collect(),
    )
}

/// Bracket depth change of a TOML value fragment (strings and comments skipped), and whether
/// a multi-line string opens or closes in it.
fn bracket_delta(s: &str) -> (i32, bool) {
    let mut depth = 0i32;
    let mut chars = s.chars().peekable();
    let mut toggles = false;
    while let Some(c) = chars.next() {
        match c {
            '#' => break,
            '"' | '\'' => {
                // Multi-line string delimiters.
                let rest: String = chars.clone().take(2).collect();
                if rest.chars().all(|r| r == c) && rest.len() == 2 {
                    chars.next();
                    chars.next();
                    toggles = !toggles;
                    continue;
                }
                let mut escaped = false;
                for d in chars.by_ref() {
                    if c == '"' && d == '\\' && !escaped {
                        escaped = true;
                        continue;
                    }
                    if d == c && !escaped {
                        break;
                    }
                    escaped = false;
                }
            }
            '[' | '{' => depth += 1,
            ']' | '}' => depth -= 1,
            _ => {}
        }
    }
    (depth, toggles)
}

fn scan_toml(text: &str) -> TomlScan {
    let lines = lines_with_offsets(text);
    let mut scan = TomlScan::default();
    let mut table = String::new();
    let mut in_ml_string = false;
    let mut i = 0usize;
    while let Some(&(start, line, next)) = lines.get(i) {
        i += 1;
        if in_ml_string {
            if bracket_delta(line).1 {
                in_ml_string = false;
            }
            continue;
        }
        if let Some(name) = header_name(line) {
            if name == TOML_TABLE {
                if scan.ours.is_some() {
                    scan.unsupported = Some(format!("`[{TOML_TABLE}]` is defined twice"));
                }
                scan.ours = Some(OurTable {
                    body_start: next,
                    ..OurTable::default()
                });
            } else if name.starts_with(&format!("{TOML_TABLE}."))
                && scan.ours.is_none()
                && !name.starts_with('[')
            {
                scan.unsupported = Some(format!(
                    "`[{name}]` defines the server without a `[{TOML_TABLE}]` table"
                ));
            }
            table = name;
            continue;
        }
        let Some(key) = key_of(line) else {
            continue;
        };
        let full = if table.is_empty() {
            key.clone()
        } else {
            format!("{table}.{key}")
        };
        let eq = line.find('=').map_or(line.len(), |p| p + 1);
        let value_text = line.get(eq..).unwrap_or("");
        let (delta, toggles) = bracket_delta(value_text);
        // The value's lines: up to where its brackets close.
        let mut end = next;
        if delta > 0 {
            let mut d = delta;
            while d > 0 {
                let Some(&(_, l, n)) = lines.get(i) else {
                    break;
                };
                i += 1;
                d += bracket_delta(l).0;
                end = n;
            }
        } else if toggles {
            in_ml_string = true;
        }
        if table == TOML_TABLE {
            let src = text.get(start..end).unwrap_or("");
            let value_src = src
                .find('=')
                .and_then(|p| src.get(p + 1..))
                .unwrap_or("")
                .trim_start();
            if let Some(ours) = scan.ours.as_mut() {
                let src = src.trim_end().to_owned();
                match key.as_str() {
                    "command" => {
                        ours.command = Some(Slot {
                            value: parse_toml_string(value_src)
                                .filter(|(_, rest)| {
                                    let rest = rest.trim_start();
                                    rest.is_empty() || rest.starts_with('#')
                                })
                                .map(|(v, _)| v),
                            start,
                            end,
                            src,
                        });
                    }
                    "args" => {
                        ours.args = Some(Slot {
                            value: parse_toml_string_array(value_src),
                            start,
                            end,
                            src,
                        });
                    }
                    _ => {}
                }
            }
        } else if (table.is_empty() || table == "mcp_servers")
            && (full == TOML_TABLE || full.starts_with(&format!("{TOML_TABLE}.")))
        {
            scan.unsupported = Some(format!(
                "the `swiftpeek` server is defined as `{}` (inline table or dotted keys)",
                line.trim()
            ));
        }
    }
    scan
}

/// Parses a basic (`"…"`) or literal (`'…'`) TOML string at the start of `s`.
fn parse_toml_string(s: &str) -> Option<(String, &str)> {
    let mut chars = s.char_indices();
    let (_, quote) = chars.next()?;
    if quote == '\'' {
        if s.starts_with("'''") {
            return None;
        }
        let rest = s.get(1..)?;
        let end = rest.find(['\'', '\n'])?;
        if rest.get(end..end + 1)? != "'" {
            return None;
        }
        return Some((rest.get(..end)?.to_owned(), rest.get(end + 1..)?));
    }
    if quote != '"' || s.starts_with("\"\"\"") {
        return None;
    }
    let mut out = String::new();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, s.get(i + 1..)?)),
            '\n' => return None,
            '\\' => {
                let (_, e) = chars.next()?;
                match e {
                    '\\' => out.push('\\'),
                    '"' => out.push('"'),
                    'b' => out.push('\u{8}'),
                    't' => out.push('\t'),
                    'n' => out.push('\n'),
                    'f' => out.push('\u{c}'),
                    'r' => out.push('\r'),
                    'e' => out.push('\u{1b}'),
                    'u' | 'U' => {
                        let n = if e == 'u' { 4 } else { 8 };
                        let mut hex = String::new();
                        for _ in 0..n {
                            hex.push(chars.next()?.1);
                        }
                        out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                    }
                    _ => return None,
                }
            }
            c => out.push(c),
        }
    }
    None
}

/// Skips whitespace, line breaks and comments.
fn skip_toml_space(mut s: &str) -> &str {
    loop {
        let t = s.trim_start();
        match t.strip_prefix('#') {
            Some(comment) => {
                s = comment
                    .find('\n')
                    .map_or("", |p| comment.get(p..).unwrap_or(""))
            }
            None => return t,
        }
    }
}

/// Parses an array of TOML strings at the start of `s`.
fn parse_toml_string_array(s: &str) -> Option<Vec<String>> {
    let mut rest = skip_toml_space(s.strip_prefix('[')?);
    let mut out = Vec::new();
    loop {
        if let Some(after) = rest.strip_prefix(']') {
            let tail = after.trim_start();
            return (tail.is_empty() || tail.starts_with('#') || tail.starts_with('\n'))
                .then_some(out);
        }
        let (item, after) = parse_toml_string(rest)?;
        out.push(item);
        rest = skip_toml_space(after);
        if let Some(after) = rest.strip_prefix(',') {
            rest = skip_toml_space(after);
        } else if !rest.starts_with(']') {
            return None;
        }
    }
}

/// A TOML string for `s`: literal when possible (Windows paths read naturally), else basic.
fn toml_string(s: &str) -> String {
    if !s.contains('\'') && !s.chars().any(char::is_control) {
        return format!("'{s}'");
    }
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04X}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn toml_array(items: &[String]) -> String {
    let inner: Vec<String> = items
        .iter()
        .map(|s| {
            // Basic strings for arguments, as Codex's documentation writes them.
            let mut q = String::from("\"");
            for c in s.chars() {
                match c {
                    '\\' => q.push_str("\\\\"),
                    '"' => q.push_str("\\\""),
                    c => q.push(c),
                }
            }
            q.push('"');
            q
        })
        .collect();
    format!("[{}]", inner.join(", "))
}

fn plan_toml(existing: Option<&str>, entry: &Entry) -> Result<Plan, String> {
    let raw = existing.unwrap_or("");
    let (bom, text) = match raw.strip_prefix('\u{feff}') {
        Some(rest) => ("\u{feff}", rest),
        None => ("", raw),
    };
    let nl = line_ending(text);
    let command_line = format!("command = {}{nl}", toml_string(&entry.command));
    let args_line = format!("args = {}{nl}", toml_array(&entry.args));
    let scan = scan_toml(text);
    if let Some(why) = scan.unsupported {
        return Err(format!(
            "{why}; edit it by hand or remove it, then run setup again"
        ));
    }
    let new = match scan.ours {
        None => {
            let mut new = text.to_owned();
            if !new.is_empty() {
                if !new.ends_with('\n') {
                    new.push_str(nl);
                }
                if !new.ends_with(&format!("{nl}{nl}")) && new.trim() != "" {
                    new.push_str(nl);
                }
            }
            let _ = write!(new, "[{TOML_TABLE}]{nl}{command_line}{args_line}");
            (new, None)
        }
        Some(ours) => {
            if ours.entry().is_some_and(|e| e.same_as(entry)) {
                return Ok(Plan::Unchanged);
            }
            let replaces = ours.describe();
            // A header on the last line without a line break: start the body on a new line.
            let at_body = if ours.body_start >= text.len() && !text.ends_with('\n') {
                nl
            } else {
                ""
            };
            // Replace (or insert) the two keys, from the end so offsets stay valid.
            let mut edits: Vec<(usize, usize, String)> = Vec::new();
            match (&ours.command, &ours.args) {
                (Some(c), Some(a)) => {
                    edits.push((c.start, c.end, command_line.clone()));
                    edits.push((a.start, a.end, args_line.clone()));
                }
                (Some(c), None) => {
                    edits.push((c.start, c.end, format!("{command_line}{args_line}")));
                }
                (None, Some(a)) => {
                    edits.push((a.start, a.end, format!("{command_line}{args_line}")));
                }
                (None, None) => {
                    let at = ours.body_start.min(text.len());
                    edits.push((at, at, format!("{at_body}{command_line}{args_line}")));
                }
            }
            edits.sort_by_key(|e| std::cmp::Reverse(e.0));
            let mut new = text.to_owned();
            for (start, end, with) in edits {
                new = splice(&new, start, end, &with);
            }
            (new, Some(replaces))
        }
    };
    let (new, replaces) = new;
    // Check the result reads back as the entry.
    let check = scan_toml(&new);
    if check.unsupported.is_some() || check.ours.and_then(|t| t.entry()).as_ref() != Some(entry) {
        return Err("internal error: the edited TOML lacks the entry".to_owned());
    }
    Ok(Plan::Write {
        old: existing.map(str::to_owned),
        new: format!("{bom}{new}"),
        replaces,
    })
}

// ---------------------------------------------------------------------------------------------
// Diff and the command
// ---------------------------------------------------------------------------------------------

/// A unified diff of a one-region edit: common prefix and suffix lines are context (3 lines
/// shown), the rest is removed / added.
pub(crate) fn unified_diff(old: Option<&str>, new: &str, label: &str) -> String {
    let old_text = old.unwrap_or("");
    let a: Vec<&str> = old_text.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let max_suffix = a.len().min(b.len()) - prefix;
    let suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take(max_suffix)
        .take_while(|(x, y)| x == y)
        .count();
    let ctx = 3;
    let from = prefix.saturating_sub(ctx);
    let a_end = a.len() - suffix;
    let b_end = b.len() - suffix;
    let a_ctx_end = (a_end + ctx).min(a.len());
    let mut out = String::new();
    let old_label = if old.is_some() {
        label.to_owned()
    } else {
        "/dev/null".to_owned()
    };
    let _ = writeln!(out, "--- {old_label}");
    let _ = writeln!(out, "+++ {label}");
    let a_count = a_ctx_end - from;
    let b_count = (b_end + (a_ctx_end - a_end)) - from;
    let _ = writeln!(
        out,
        "@@ -{},{} +{},{} @@",
        if a_count == 0 { from } else { from + 1 },
        a_count,
        if b_count == 0 { from } else { from + 1 },
        b_count
    );
    for line in a.get(from..prefix).unwrap_or(&[]) {
        let _ = writeln!(out, " {line}");
    }
    for line in a.get(prefix..a_end).unwrap_or(&[]) {
        let _ = writeln!(out, "-{line}");
    }
    for line in b.get(prefix..b_end).unwrap_or(&[]) {
        let _ = writeln!(out, "+{line}");
    }
    for line in a.get(a_end..a_ctx_end).unwrap_or(&[]) {
        let _ = writeln!(out, " {line}");
    }
    out
}

/// Options of `swiftpeek setup`.
#[derive(Debug, Default)]
pub(crate) struct SetupArgs {
    pub(crate) agent: Option<Agent>,
    pub(crate) project: bool,
    pub(crate) dry_run: bool,
    pub(crate) force: bool,
}

pub(crate) fn parse_args(args: &[&str]) -> Result<SetupArgs, String> {
    let mut out = SetupArgs::default();
    for &a in args {
        match a {
            "--project" => out.project = true,
            "--dry-run" | "-n" => out.dry_run = true,
            "--force" | "-f" => out.force = true,
            a if !a.starts_with('-') && out.agent.is_none() => {
                out.agent = Some(Agent::parse(a).ok_or_else(|| {
                    format!("unknown agent `{a}` (known: claude, cursor, codex)")
                })?);
            }
            other => return Err(format!("unexpected argument `{other}`")),
        }
    }
    if out.agent.is_none() {
        return Err("setup expects an agent: claude, cursor or codex".to_owned());
    }
    Ok(out)
}

/// What `run` did, for the exit code.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Unchanged,
    Written,
    DryRun,
    Refused,
}

/// Runs `swiftpeek setup`: prints to `out`, returns the outcome or an error message.
pub(crate) fn run(
    args: &SetupArgs,
    exe: &Path,
    env: &Env,
    out: &mut String,
) -> Result<Outcome, String> {
    let agent = args.agent.ok_or("no agent")?;
    let target = target(agent, args.project, env)?;
    let entry = Entry::for_exe(exe);
    let label = target.path.display().to_string();
    let existing = match std::fs::read(&target.path) {
        Ok(bytes) => {
            Some(String::from_utf8(bytes).map_err(|_| format!("{label} is not valid UTF-8"))?)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("cannot read {label}: {e}")),
    };
    let plan = plan(target.format, existing.as_deref(), &entry).map_err(|e| {
        format!(
            "cannot update {label}: {e}\nAdd this MCP server by hand instead: {}",
            manual_entry(target.format, &entry)
        )
    })?;
    let _ = writeln!(
        out,
        "{} ({} scope): {label}",
        target.agent.display(),
        target.scope
    );
    let (old, new, replaces) = match plan {
        Plan::Unchanged => {
            let _ = writeln!(
                out,
                "Already configured: `{SERVER}` runs {} {}. Nothing to do.",
                entry.command,
                entry.args.join(" ")
            );
            dev_build_note(&entry, out);
            return Ok(Outcome::Unchanged);
        }
        Plan::Write { old, new, replaces } => (old, new, replaces),
    };
    out.push_str(&unified_diff(old.as_deref(), &new, &label));
    if let Some(current) = &replaces
        && !args.force
    {
        let _ = writeln!(
            out,
            "\n{label} already has a different `{SERVER}` server ({current}).\nNothing was written. Run `swiftpeek setup {}{} --force` to replace it with the entry above.",
            agent.id(),
            if args.project { " --project" } else { "" }
        );
        return Ok(Outcome::Refused);
    }
    if args.dry_run {
        let _ = writeln!(out, "\nDry run: nothing was written.");
        return Ok(Outcome::DryRun);
    }
    write_atomically(&target.path, &new)?;
    let verb = if old.is_none() {
        "Created"
    } else if replaces.is_some() {
        "Replaced the `swiftpeek` server in"
    } else {
        "Added the `swiftpeek` server to"
    };
    let _ = writeln!(out, "\n{verb} {label}. {}", agent.reload_hint());
    dev_build_note(&entry, out);
    Ok(Outcome::Written)
}

fn dev_build_note(entry: &Entry, out: &mut String) {
    let lower = entry.command.replace('/', "\\").to_ascii_lowercase();
    if lower.contains("\\target\\debug\\") || lower.contains("\\target\\release\\") {
        let _ = writeln!(
            out,
            "note: this entry points to a development build; run `swiftpeek setup` again from the installed swiftpeek.exe."
        );
    }
}

fn manual_entry(format: Format, entry: &Entry) -> String {
    match format {
        Format::Json => format!("\"{SERVER}\": {}", entry.to_json()),
        Format::Toml => format!(
            "[{TOML_TABLE}] command = {} args = {}",
            toml_string(&entry.command),
            toml_array(&entry.args)
        ),
    }
}

/// Writes `path` through a temporary file in the same directory and a rename, so an agent
/// reading it never sees half a file.
fn write_atomically(path: &Path, contents: &str) -> Result<(), String> {
    let label = path.display();
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".swiftpeek-tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, contents).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("cannot replace {label}: {e}")
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn entry() -> Entry {
        Entry {
            command: r"C:\Tools\SwiftPeek\swiftpeek.exe".to_owned(),
            args: vec!["mcp".to_owned()],
        }
    }

    fn write(plan: Plan) -> (Option<String>, String, Option<String>) {
        match plan {
            Plan::Write { old, new, replaces } => (old, new, replaces),
            Plan::Unchanged => panic!("expected a write"),
        }
    }

    /// Applies the plan, then checks a second run is a no-op (idempotence).
    fn apply(format: Format, existing: Option<&str>) -> String {
        let (_, new, replaces) = write(plan(format, existing, &entry()).unwrap());
        assert!(replaces.is_none());
        assert_eq!(plan(format, Some(&new), &entry()).unwrap(), Plan::Unchanged);
        new
    }

    #[test]
    fn json_creates_a_fresh_file() {
        let new = apply(Format::Json, None);
        assert_eq!(
            new,
            "{\n  \"mcpServers\": {\n    \"swiftpeek\": {\n      \"command\": \"C:\\\\Tools\\\\SwiftPeek\\\\swiftpeek.exe\",\n      \"args\": [\n        \"mcp\"\n      ]\n    }\n  }\n}\n"
        );
        assert_eq!(apply(Format::Json, Some("  \n")), new);
    }

    #[test]
    fn json_adds_beside_other_servers_preserving_the_rest() {
        let old = "{\n    \"numStartups\": 3,\n    \"mcpServers\": {\n        \"other\": {\n            \"command\": \"x\"\n        }\n    },\n    \"zeta\": [1, 2]\n}\n";
        let new = apply(Format::Json, Some(old));
        assert_eq!(
            new,
            "{\n    \"numStartups\": 3,\n    \"mcpServers\": {\n        \"other\": {\n            \"command\": \"x\"\n        },\n        \"swiftpeek\": {\n            \"command\": \"C:\\\\Tools\\\\SwiftPeek\\\\swiftpeek.exe\",\n            \"args\": [\n                \"mcp\"\n            ]\n        }\n    },\n    \"zeta\": [1, 2]\n}\n"
        );
    }

    #[test]
    fn json_adds_mcp_servers_to_a_config_without_it() {
        let old = "{\n\t\"b\": 1,\n\t\"a\": {\"nested\": {\"mcpServers\": {}}}\n}";
        let new = apply(Format::Json, Some(old));
        assert!(new.starts_with("{\n\t\"b\": 1,\n\t\"a\": {\"nested\": {\"mcpServers\": {}}},\n\t\"mcpServers\": {\n\t\t\"swiftpeek\": {\n\t\t\t\"command\""));
        // Key order is untouched: `b` still comes before `a`.
        assert!(new.find("\"b\"").unwrap() < new.find("\"a\"").unwrap());
    }

    #[test]
    fn json_fills_an_empty_servers_object_and_keeps_crlf_and_bom() {
        let old = "\u{feff}{\r\n  \"mcpServers\": {}\r\n}\r\n";
        let new = apply(Format::Json, Some(old));
        assert!(new.starts_with('\u{feff}'));
        assert!(!new.replace("\r\n", "").contains('\n'), "{new:?}");
        assert!(new.contains("\"mcpServers\": {\r\n    \"swiftpeek\": {\r\n      \"command\""));
        let doc: Value = serde_json::from_str(new.trim_start_matches('\u{feff}')).unwrap();
        assert_eq!(doc["mcpServers"]["swiftpeek"]["args"][0], "mcp");
    }

    #[test]
    fn json_equivalent_entry_is_left_alone() {
        // Same program with other spelling, extra fields: nothing to do.
        let old = r#"{"mcpServers":{"swiftpeek":{"type":"stdio","command":"c:/tools/swiftpeek/SWIFTPEEK.exe","args":["mcp"],"env":{}}}}"#;
        assert_eq!(
            plan(Format::Json, Some(old), &entry()).unwrap(),
            Plan::Unchanged
        );
    }

    #[test]
    fn json_different_entry_is_reported_as_a_replacement() {
        let old = "{\n  \"mcpServers\": {\n    \"swiftpeek\": {\n      \"command\": \"D:\\\\old\\\\swiftpeek.exe\",\n      \"args\": [\"mcp\", \"--headless\"]\n    },\n    \"z\": {}\n  }\n}\n";
        let (_, new, replaces) = write(plan(Format::Json, Some(old), &entry()).unwrap());
        let replaces = replaces.unwrap();
        assert!(replaces.contains(r"D:\old\swiftpeek.exe"), "{replaces}");
        assert!(new.contains("\"z\": {}"));
        assert!(new.contains("    \"swiftpeek\": {\n      \"command\": \"C:"));
        assert_eq!(
            plan(Format::Json, Some(&new), &entry()).unwrap(),
            Plan::Unchanged
        );
        // A server with another transport is replaced too (with --force).
        let url = r#"{"mcpServers":{"swiftpeek":{"url":"http://x"}}}"#;
        let (_, _, replaces) = write(plan(Format::Json, Some(url), &entry()).unwrap());
        assert!(replaces.unwrap().contains("http://x"));
    }

    #[test]
    fn json_rejects_what_it_must_not_rewrite() {
        assert!(plan(Format::Json, Some("{ // comment\n}"), &entry()).is_err());
        assert!(plan(Format::Json, Some("[1, 2]"), &entry()).is_err());
        assert!(plan(Format::Json, Some(r#"{"mcpServers": []}"#), &entry()).is_err());
    }

    #[test]
    fn json_escapes_unusual_paths() {
        let odd = Entry {
            command: "C:\\Users\\Zoë \"Q\"\\swiftpeek.exe".to_owned(),
            args: vec!["mcp".to_owned()],
        };
        let (_, new, _) = write(plan(Format::Json, None, &odd).unwrap());
        assert_eq!(
            plan(Format::Json, Some(&new), &odd).unwrap(),
            Plan::Unchanged
        );
        assert_eq!(read_entry(Format::Json, &new).unwrap(), Found::Entry(odd));
    }

    #[test]
    fn toml_appends_the_table() {
        assert_eq!(
            apply(Format::Toml, None),
            "[mcp_servers.swiftpeek]\ncommand = 'C:\\Tools\\SwiftPeek\\swiftpeek.exe'\nargs = [\"mcp\"]\n"
        );
        let old = "model = \"o4\" # comment\n\n[mcp_servers.other]\ncommand = \"npx\"\nargs = [\n  \"-y\", # why\n  \"pkg\",\n]\n";
        let new = apply(Format::Toml, Some(old));
        assert_eq!(
            new,
            format!(
                "{old}\n[mcp_servers.swiftpeek]\ncommand = 'C:\\Tools\\SwiftPeek\\swiftpeek.exe'\nargs = [\"mcp\"]\n"
            )
        );
        let no_newline = apply(Format::Toml, Some("model = \"o4\""));
        assert!(no_newline.starts_with("model = \"o4\"\n\n[mcp_servers.swiftpeek]\n"));
    }

    #[test]
    fn toml_equivalent_entry_is_left_alone() {
        let old = "[mcp_servers.swiftpeek]\ncommand = \"C:\\\\Tools\\\\SwiftPeek\\\\swiftpeek.exe\"   # installed\nargs = [\n  \"mcp\",\n]\nstartup_timeout_sec = 20\n\n[mcp_servers.swiftpeek.env]\nA = \"1\"\n";
        assert_eq!(
            plan(Format::Toml, Some(old), &entry()).unwrap(),
            Plan::Unchanged
        );
        assert_eq!(
            read_entry(Format::Toml, old).unwrap(),
            Found::Entry(entry())
        );
    }

    #[test]
    fn toml_replacement_keeps_other_keys_and_tables() {
        let old = "[mcp_servers.swiftpeek]\r\ncommand = 'D:\\old\\swiftpeek.exe'\r\nargs = [\r\n  \"mcp\",\r\n  \"--headless\",\r\n]\r\nstartup_timeout_sec = 20\r\n\r\n[mcp_servers.swiftpeek.env]\r\nA = \"1\"\r\n[other]\r\nx = 1\r\n";
        let (_, new, replaces) = write(plan(Format::Toml, Some(old), &entry()).unwrap());
        assert!(replaces.unwrap().contains(r"D:\old"));
        assert_eq!(
            new,
            "[mcp_servers.swiftpeek]\r\ncommand = 'C:\\Tools\\SwiftPeek\\swiftpeek.exe'\r\nargs = [\"mcp\"]\r\nstartup_timeout_sec = 20\r\n\r\n[mcp_servers.swiftpeek.env]\r\nA = \"1\"\r\n[other]\r\nx = 1\r\n"
        );
        assert_eq!(
            plan(Format::Toml, Some(&new), &entry()).unwrap(),
            Plan::Unchanged
        );
    }

    #[test]
    fn toml_fills_missing_keys() {
        let (_, new, replaces) =
            write(plan(Format::Toml, Some("[mcp_servers.swiftpeek]"), &entry()).unwrap());
        assert!(replaces.is_some());
        assert_eq!(
            new,
            "[mcp_servers.swiftpeek]\ncommand = 'C:\\Tools\\SwiftPeek\\swiftpeek.exe'\nargs = [\"mcp\"]\n"
        );
        let only_args = "[mcp_servers.swiftpeek]\nargs = [\"x\"]\n";
        let (_, new, _) = write(plan(Format::Toml, Some(only_args), &entry()).unwrap());
        assert_eq!(
            plan(Format::Toml, Some(&new), &entry()).unwrap(),
            Plan::Unchanged
        );
    }

    #[test]
    fn toml_refuses_inline_or_dotted_definitions() {
        for old in [
            "[mcp_servers]\nswiftpeek = { command = \"x\", args = [] }\n",
            "mcp_servers.swiftpeek.command = \"x\"\n",
            "[mcp_servers.swiftpeek.env]\nA = \"1\"\n",
        ] {
            assert!(plan(Format::Toml, Some(old), &entry()).is_err(), "{old}");
        }
        // A header-looking line inside a multi-line string or array is not a header.
        let tricky = "note = '''\n[mcp_servers.swiftpeek]\n'''\nlist = [\n[1, 2],\n]\n";
        let new = apply(Format::Toml, Some(tricky));
        assert!(new.starts_with(tricky));
    }

    #[test]
    fn toml_strings_round_trip() {
        for s in [r"C:\a b\swiftpeek.exe", "it's", "tab\there", "quote\"d"] {
            let lit = toml_string(s);
            assert_eq!(parse_toml_string(&lit).unwrap().0, s, "{lit}");
        }
        assert_eq!(
            parse_toml_string(r#""\u00e9\U0001F600""#).unwrap().0,
            "é\u{1F600}"
        );
        assert!(parse_toml_string("\"open").is_none());
        assert_eq!(
            parse_toml_string_array("[ 'a', \"b\" , # c\n ]").unwrap(),
            ["a", "b"]
        );
        assert!(parse_toml_string_array("[1]").is_none());
    }

    #[test]
    fn diff_shows_one_region_with_context() {
        let old = "a\nb\nc\nd\ne\nf\ng\n";
        let new = "a\nb\nc\nd\nX\nY\nf\ng\n";
        let d = unified_diff(Some(old), new, "cfg");
        assert_eq!(
            d,
            "--- cfg\n+++ cfg\n@@ -2,6 +2,7 @@\n b\n c\n d\n-e\n+X\n+Y\n f\n g\n"
        );
        let created = unified_diff(None, "x\ny\n", "cfg");
        assert_eq!(created, "--- /dev/null\n+++ cfg\n@@ -0,0 +1,2 @@\n+x\n+y\n");
    }

    #[test]
    fn targets_follow_the_environment() {
        let env = Env {
            home: Some(PathBuf::from(r"C:\Users\u")),
            cwd: PathBuf::from(r"C:\proj"),
            claude_config_dir: None,
            codex_home: Some(PathBuf::from(r"D:\codex")),
        };
        let t = |a, p| target(a, p, &env).unwrap().path;
        assert_eq!(
            t(Agent::Claude, false),
            Path::new(r"C:\Users\u\.claude.json")
        );
        assert_eq!(t(Agent::Claude, true), Path::new(r"C:\proj\.mcp.json"));
        assert_eq!(
            t(Agent::Cursor, false),
            Path::new(r"C:\Users\u\.cursor\mcp.json")
        );
        assert_eq!(
            t(Agent::Cursor, true),
            Path::new(r"C:\proj\.cursor\mcp.json")
        );
        assert_eq!(t(Agent::Codex, false), Path::new(r"D:\codex\config.toml"));
        assert!(target(Agent::Codex, true, &env).is_err());
    }

    #[test]
    fn verbatim_exe_paths_are_simplified() {
        let e = Entry::for_exe(Path::new(r"\\?\C:\x\swiftpeek.exe"));
        assert_eq!(e.command, r"C:\x\swiftpeek.exe");
        assert_eq!(e.args, ["mcp"]);
    }

    #[test]
    fn args_parse() {
        let a = parse_args(&["cursor", "--project", "--dry-run"]).unwrap();
        assert_eq!(a.agent, Some(Agent::Cursor));
        assert!(a.project && a.dry_run && !a.force);
        assert!(parse_args(&[]).is_err());
        assert!(parse_args(&["vim"]).is_err());
        assert!(parse_args(&["codex", "--yes"]).is_err());
    }
}
