//! `swiftpeek doctor [--json] [file.swift]`: environment and configuration checks
//! (ARCHITECTURE §3; ADR-0013). It never launches the app and never writes anything.

use std::fmt::Write as _;
use std::path::Path;
use std::time::Instant;

use serde_json::{Value, json};

use crate::setup::{self, Agent, Entry, Env, Format, Found};

/// Outcome of one check, from best to worst.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Status {
    Ok,
    Info,
    Warn,
    Fail,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Fail => "FAIL",
        }
    }
}

/// One line of the report.
#[derive(Debug, Clone)]
pub(crate) struct Check {
    pub(crate) id: String,
    pub(crate) status: Status,
    pub(crate) message: String,
    pub(crate) data: Value,
}

impl Check {
    fn new(id: impl Into<String>, status: Status, message: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            status,
            message: message.into(),
            data: Value::Null,
        }
    }

    fn with(mut self, data: Value) -> Self {
        self.data = data;
        self
    }
}

/// Options of `swiftpeek doctor`.
#[derive(Debug, Default)]
pub(crate) struct DoctorArgs<'a> {
    pub(crate) json: bool,
    pub(crate) file: Option<&'a str>,
}

pub(crate) fn parse_args<'a>(args: &[&'a str]) -> Result<DoctorArgs<'a>, String> {
    let mut out = DoctorArgs::default();
    for &a in args {
        match a {
            "--json" => out.json = true,
            f if !f.starts_with('-') && out.file.is_none() => out.file = Some(f),
            other => return Err(format!("unexpected argument `{other}`")),
        }
    }
    Ok(out)
}

/// Runs every check.
pub(crate) fn checks(exe: &Path, env: &Env, file: Option<&str>) -> Vec<Check> {
    let mut out = vec![
        Check::new(
            "version",
            Status::Ok,
            format!(
                "swiftpeek {} at {}",
                env!("CARGO_PKG_VERSION"),
                exe.display()
            ),
        )
        .with(json!({ "version": env!("CARGO_PKG_VERSION"), "exe": exe.display().to_string() })),
        platform_check(),
        engine_check(),
        app_check(),
    ];
    for agent in Agent::ALL {
        out.extend(agent_checks(agent, exe, env));
    }
    if let Some(f) = file {
        out.push(file_check(Path::new(f)));
    }
    out
}

fn platform_check() -> Check {
    match swiftpeek_shell_win::system_dpi() {
        Some(dpi) => Check::new(
            "platform",
            Status::Ok,
            format!(
                "Windows ({}), system DPI {dpi} ({} %)",
                std::env::consts::ARCH,
                dpi * 100 / 96
            ),
        )
        .with(json!({ "os": "windows", "arch": std::env::consts::ARCH, "dpi": dpi })),
        None => Check::new(
            "platform",
            Status::Info,
            format!(
                "{} ({}): the preview window needs Windows; `swiftpeek mcp` serves headless here",
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
        )
        .with(json!({ "os": std::env::consts::OS, "arch": std::env::consts::ARCH })),
    }
}

/// A preview with text and an SF Symbol: exercises the interpreter, layout, the bundled fonts,
/// the symbol table and the rasterizer.
const SELF_TEST: &str = r#"import SwiftUI

struct DoctorView: View {
    var body: some View {
        VStack(spacing: 12) {
            Image(systemName: "checkmark.circle.fill")
                .font(.largeTitle)
                .foregroundStyle(.green)
            Text("SwiftPeek doctor")
                .font(.headline)
        }
    }
}

#Preview { DoctorView() }
"#;

fn engine_check() -> Check {
    let start = Instant::now();
    let mut index = swiftpeek_index::ProjectIndex::new("swiftpeek-doctor");
    index.set_file("Doctor.swift", SELF_TEST);
    let options = swiftpeek_runtime::RenderOptions {
        chrome: false,
        ..swiftpeek_runtime::RenderOptions::default()
    };
    let rendered = swiftpeek_runtime::render_preview(
        &index,
        "Doctor.swift",
        0,
        options,
        swiftpeek_runtime::Assets::empty(),
    );
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    let Some(r) = rendered else {
        return Check::new(
            "engine",
            Status::Fail,
            "the self-test preview did not evaluate",
        );
    };
    let (mut text, mut green) = (0usize, 0usize);
    for &[red, g, b, _] in r.frame.rgba.as_chunks::<4>().0 {
        if red < 90 && g < 90 && b < 90 {
            text += 1;
        }
        if u32::from(g) > u32::from(red) + 60 && u32::from(g) > u32::from(b) + 60 {
            green += 1;
        }
    }
    let problems: Vec<String> = r
        .diagnostics
        .iter()
        .filter(|d| d.severity != swiftpeek_index::Severity::Info)
        .map(ToString::to_string)
        .collect();
    let data = json!({
        "ms": (ms * 10.0).round() / 10.0,
        "width": r.frame.width,
        "height": r.frame.height,
        "textPixels": text,
        "symbolPixels": green,
        "diagnostics": problems,
    });
    if text == 0 || green == 0 || !problems.is_empty() {
        return Check::new(
            "engine",
            Status::Fail,
            format!(
                "the self-test preview rendered incorrectly (text pixels {text}, symbol pixels {green}, {} diagnostic(s))",
                problems.len()
            ),
        )
        .with(data);
    }
    Check::new(
        "engine",
        Status::Ok,
        format!(
            "rendered a test preview (text, symbol) at {}×{} px in {ms:.0} ms",
            r.frame.width, r.frame.height
        ),
    )
    .with(data)
}

#[cfg(windows)]
fn app_check() -> Check {
    use std::time::Duration;
    use swiftpeek_protocol::wire::WIRE_VERSION;
    use swiftpeek_shell_win::client::Client;

    let suffix = std::env::var("SWIFTPEEK_INSTANCE").ok();
    let inst = match swiftpeek_shell_win::instance::Instance::current(suffix.as_deref()) {
        Ok(i) => i,
        Err(e) => {
            return Check::new(
                "app",
                Status::Fail,
                format!("cannot identify the user: {e}"),
            );
        }
    };
    let pipe = inst.pipe_name();
    let named = suffix
        .as_deref()
        .map_or_else(String::new, |s| format!(" (instance `{s}`)"));
    let client = match Client::connect(&pipe, Duration::ZERO) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Check::new(
                "app",
                Status::Info,
                format!(
                    "the window app is not running{named}; `swiftpeek` or the first MCP tool call starts it"
                ),
            )
            .with(json!({ "running": false, "pipe": pipe }));
        }
        Err(e) => {
            return Check::new(
                "app",
                Status::Warn,
                format!("the app's pipe {pipe} exists but cannot be opened: {e}"),
            )
            .with(json!({ "running": true, "pipe": pipe }));
        }
    };
    // Ask who it is without hanging on an app that no longer answers.
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("doctor-hello".to_owned())
        .spawn(move || {
            let mut client = client;
            let _ = tx.send(client.hello());
        });
    match rx.recv_timeout(Duration::from_secs(3)) {
        Ok(Ok(hello)) => {
            let data = json!({
                "running": true,
                "pipe": pipe,
                "pid": hello.pid,
                "version": hello.version,
                "wire": hello.wire,
            });
            if hello.version == env!("CARGO_PKG_VERSION") && hello.wire == WIRE_VERSION {
                Check::new(
                    "app",
                    Status::Ok,
                    format!(
                        "the window app is running{named}: pid {}, version {}, answering on its pipe",
                        hello.pid, hello.version
                    ),
                )
                .with(data)
            } else {
                Check::new(
                    "app",
                    Status::Warn,
                    format!(
                        "a SwiftPeek app of another version is running{named} (pid {}, version {}, wire {}); bridges of this version refuse it: run `swiftpeek quit`",
                        hello.pid, hello.version, hello.wire
                    ),
                )
                .with(data)
            }
        }
        Ok(Err(e)) => Check::new(
            "app",
            Status::Warn,
            format!("the app's pipe answered with an error: {e}"),
        )
        .with(json!({ "running": true, "pipe": pipe })),
        Err(_) => Check::new(
            "app",
            Status::Warn,
            format!("the app{named} holds its pipe but did not answer within 3 s"),
        )
        .with(json!({ "running": true, "pipe": pipe })),
    }
}

#[cfg(not(windows))]
fn app_check() -> Check {
    Check::new(
        "app",
        Status::Info,
        "no window app on this platform (`swiftpeek mcp` runs headless)",
    )
}

/// The configuration files an agent reads, with how to find the server in each.
fn agent_sources(agent: Agent, env: &Env) -> Vec<(&'static str, std::path::PathBuf, Format)> {
    let mut out = Vec::new();
    match agent {
        Agent::Claude => {
            if let Ok(p) = env.claude_user() {
                out.push(("user", p.clone(), Format::Json));
                out.push(("local", p, Format::Json));
            }
            out.push(("project", env.cwd.join(".mcp.json"), Format::Json));
        }
        Agent::Cursor => {
            if let Some(home) = &env.home {
                out.push(("user", home.join(".cursor").join("mcp.json"), Format::Json));
            }
            out.push((
                "project",
                env.cwd.join(".cursor").join("mcp.json"),
                Format::Json,
            ));
        }
        Agent::Codex => {
            if let Ok(p) = env.codex_config() {
                out.push(("user", p, Format::Toml));
            }
        }
    }
    out
}

/// Claude Code's key for a project in `~/.claude.json` (`C:/path/to/project`).
fn claude_project_key(cwd: &Path) -> String {
    cwd.display().to_string().replace('\\', "/")
}

fn agent_checks(agent: Agent, exe: &Path, env: &Env) -> Vec<Check> {
    let mut out = Vec::new();
    let mut seen_file = false;
    for (scope, path, format) in agent_sources(agent, env) {
        let id = format!("{}.{scope}", agent.id());
        let label = path.display().to_string();
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                out.push(Check::new(
                    id,
                    Status::Warn,
                    format!("cannot read {label}: {e}"),
                ));
                continue;
            }
        };
        seen_file = true;
        let found = if scope == "local" {
            // Claude Code's local scope: `projects["C:/…"].mcpServers` in the user file.
            match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
                Ok(doc) => Ok(setup::json_found(
                    doc.get("projects")
                        .and_then(|p| p.get(claude_project_key(&env.cwd)))
                        .and_then(|p| p.get("mcpServers"))
                        .and_then(|s| s.get(setup::SERVER)),
                )),
                Err(e) => Err(format!("invalid JSON: {e}")),
            }
        } else {
            setup::read_entry(format, &text)
        };
        let where_ = if scope == "local" {
            format!("{label} (project {})", env.cwd.display())
        } else {
            label.clone()
        };
        match found {
            Err(e) => out.push(Check::new(
                id,
                Status::Warn,
                format!("cannot read {where_}: {e}"),
            )),
            Ok(Found::Absent) => {}
            Ok(Found::Other(s)) => out.push(
                Check::new(
                    id,
                    Status::Warn,
                    format!(
                        "{where_}: the `swiftpeek` server is not a command ({s}); run `swiftpeek setup {}{} --force`",
                        agent.id(),
                        if scope == "project" { " --project" } else { "" }
                    ),
                )
                .with(json!({ "file": label, "entry": s })),
            ),
            Ok(Found::Entry(e)) => out.push(entry_check(agent, scope, &id, &where_, &e, exe)),
        }
    }
    if out.is_empty() {
        let hint = if seen_file {
            "SwiftPeek is not configured"
        } else {
            "no configuration found"
        };
        out.push(Check::new(
            agent.id(),
            Status::Info,
            format!(
                "{}: {hint}; run `swiftpeek setup {}` to add it",
                agent.display(),
                agent.id()
            ),
        ));
    }
    out
}

fn entry_check(agent: Agent, scope: &str, id: &str, where_: &str, e: &Entry, exe: &Path) -> Check {
    let this = Entry::for_exe(exe);
    let data = json!({
        "file": where_,
        "command": e.command,
        "args": e.args,
    });
    let fix = format!(
        "run `swiftpeek setup {}{} --force`",
        agent.id(),
        if scope == "project" { " --project" } else { "" }
    );
    let headless = e.args.len() == 2 && e.args.get(1).is_some_and(|a| a == "--headless");
    if e.args.first().is_none_or(|a| a != "mcp") || (e.args.len() > 1 && !headless) {
        return Check::new(
            id,
            Status::Warn,
            format!(
                "{} ({scope}): `swiftpeek` runs {} with unexpected arguments {:?}; {fix}",
                agent.display(),
                e.command,
                e.args
            ),
        )
        .with(data);
    }
    let mode = if headless {
        " (headless: no window)"
    } else {
        ""
    };
    if setup::same_path(&e.command, &this.command) {
        return Check::new(
            id,
            Status::Ok,
            format!(
                "{} ({scope}): `swiftpeek` runs this binary{mode}",
                agent.display()
            ),
        )
        .with(data);
    }
    if Path::new(&e.command).is_file() {
        Check::new(
            id,
            Status::Info,
            format!(
                "{} ({scope}): `swiftpeek` runs another binary, {}{mode}",
                agent.display(),
                e.command
            ),
        )
        .with(data)
    } else {
        Check::new(
            id,
            Status::Warn,
            format!(
                "{} ({scope}): `swiftpeek` runs {}, which does not exist; {fix}",
                agent.display(),
                e.command
            ),
        )
        .with(data)
    }
}

fn file_check(path: &Path) -> Check {
    if !path.is_file() {
        return Check::new(
            "file",
            Status::Fail,
            format!("{} is not a file", path.display()),
        );
    }
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let index = swiftpeek_index::ProjectIndex::open(&abs);
    let root = index.root().to_path_buf();
    let key = std::fs::canonicalize(&root)
        .ok()
        .and_then(|r| {
            abs.strip_prefix(r)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
        })
        .or_else(|| index.key_of(&abs));
    let previews = key.as_deref().map_or(0, |k| index.previews_in(k).count());
    let errors = index
        .diagnostics()
        .iter()
        .filter(|d| d.severity == swiftpeek_index::Severity::Error)
        .count();
    let data = json!({
        "file": path.display().to_string(),
        "root": root.display().to_string(),
        "key": key,
        "previews": previews,
        "projectErrors": errors,
    });
    let root_text = root.display().to_string();
    let root_text = root_text.strip_prefix(r"\\?\").unwrap_or(&root_text);
    if previews == 0 {
        Check::new(
            "file",
            Status::Warn,
            format!(
                "{}: no #Preview or PreviewProvider found (project root {root_text}); the window would show \"No preview\"",
                path.display()
            ),
        )
        .with(data)
    } else {
        Check::new(
            "file",
            Status::Ok,
            format!(
                "{}: {previews} preview(s), project root {root_text}, {errors} syntax error(s) in the project",
                path.display()
            ),
        )
        .with(data)
    }
}

/// The text report.
pub(crate) fn render_text(checks: &[Check]) -> String {
    let mut out = String::from("SwiftPeek doctor\n");
    let width = checks.iter().map(|c| c.id.len()).max().unwrap_or(0);
    for c in checks {
        let _ = writeln!(
            out,
            "  {:<4}  {:<width$}  {}",
            c.status.label(),
            c.id,
            c.message
        );
    }
    let (fails, warns) = counts(checks);
    let _ = writeln!(out, "{fails} failure(s), {warns} warning(s).");
    out
}

/// The JSON report.
pub(crate) fn render_json(checks: &[Check]) -> Value {
    let (fails, warns) = counts(checks);
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "checks": checks.iter().map(|c| json!({
            "id": c.id,
            "status": c.status.label().to_ascii_lowercase(),
            "message": c.message,
            "data": c.data,
        })).collect::<Vec<_>>(),
        "failures": fails,
        "warnings": warns,
    })
}

pub(crate) fn counts(checks: &[Check]) -> (usize, usize) {
    (
        checks.iter().filter(|c| c.status == Status::Fail).count(),
        checks.iter().filter(|c| c.status == Status::Warn).count(),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("swiftpeek-doctor-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn engine_self_test_passes() {
        // Front-end recursion needs a large stack (ADR-0006).
        let check = std::thread::Builder::new()
            .stack_size(swiftpeek_syntax::FRONTEND_STACK_SIZE)
            .spawn(engine_check)
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(check.status, Status::Ok, "{} {}", check.message, check.data);
    }

    #[test]
    fn agent_entries_are_classified() {
        let dir = temp("agents");
        let exe = dir.join("swiftpeek.exe");
        std::fs::write(&exe, b"").unwrap();
        let other = dir.join("other.exe");
        std::fs::write(&other, b"").unwrap();
        let home = dir.join("home");
        let cwd = dir.join("proj");
        std::fs::create_dir_all(home.join(".cursor")).unwrap();
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        std::fs::create_dir_all(&cwd).unwrap();
        let env = Env {
            home: Some(home.clone()),
            cwd: cwd.clone(),
            claude_config_dir: None,
            codex_home: None,
        };
        let entry = |cmd: &Path, args: &[&str]| json!({ "command": cmd.display().to_string(), "args": args });
        // Claude: user entry = this binary; local scope (project key) = a missing binary.
        let claude = json!({
            "mcpServers": { "swiftpeek": entry(&exe, &["mcp"]) },
            "projects": { claude_project_key(&cwd): { "mcpServers": {
                "swiftpeek": entry(&dir.join("gone.exe"), &["mcp"]) } } },
        });
        std::fs::write(home.join(".claude.json"), claude.to_string()).unwrap();
        // Cursor: another existing binary, headless.
        let cursor =
            json!({ "mcpServers": { "swiftpeek": entry(&other, &["mcp", "--headless"]) } });
        std::fs::write(home.join(".cursor").join("mcp.json"), cursor.to_string()).unwrap();
        // Cursor project: unexpected arguments.
        std::fs::create_dir_all(cwd.join(".cursor")).unwrap();
        let bad = json!({ "mcpServers": { "swiftpeek": entry(&exe, &["serve"]) } });
        std::fs::write(cwd.join(".cursor").join("mcp.json"), bad.to_string()).unwrap();
        // Codex: a config file without SwiftPeek.
        std::fs::write(home.join(".codex").join("config.toml"), "model = \"x\"\n").unwrap();

        let all: Vec<Check> = Agent::ALL
            .iter()
            .flat_map(|a| agent_checks(*a, &exe, &env))
            .collect();
        let get = |id: &str| {
            all.iter()
                .find(|c| c.id == id)
                .unwrap_or_else(|| panic!("{id}: {all:?}"))
        };
        assert_eq!(get("claude.user").status, Status::Ok);
        assert_eq!(get("claude.local").status, Status::Warn);
        assert!(get("claude.local").message.contains("does not exist"));
        assert_eq!(get("cursor.user").status, Status::Info);
        assert!(get("cursor.user").message.contains("headless"));
        assert_eq!(get("cursor.project").status, Status::Warn);
        assert!(get("cursor.project").message.contains("--project --force"));
        assert_eq!(get("codex").status, Status::Info);
        assert!(get("codex").message.contains("not configured"));
        assert!(all.iter().all(|c| c.id != "claude.project"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_configs_suggest_setup() {
        let dir = temp("none");
        let env = Env {
            home: Some(dir.join("nohome")),
            cwd: dir.clone(),
            claude_config_dir: None,
            codex_home: None,
        };
        let checks = agent_checks(Agent::Codex, &dir.join("swiftpeek.exe"), &env);
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].status, Status::Info);
        assert!(checks[0].message.contains("swiftpeek setup codex"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn report_counts_and_json() {
        let checks = vec![
            Check::new("a", Status::Ok, "fine"),
            Check::new("b", Status::Warn, "hm"),
            Check::new("c", Status::Fail, "no"),
        ];
        let text = render_text(&checks);
        assert!(text.contains("  FAIL  c  no"), "{text}");
        assert!(text.ends_with("1 failure(s), 1 warning(s).\n"));
        let j = render_json(&checks);
        assert_eq!(j["failures"], 1);
        assert_eq!(j["checks"][2]["status"], "fail");
    }

    #[test]
    fn args_parse() {
        let a = parse_args(&["--json", "x.swift"]).unwrap();
        assert!(a.json);
        assert_eq!(a.file, Some("x.swift"));
        assert!(parse_args(&["--fix"]).is_err());
    }
}
