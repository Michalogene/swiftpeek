//! End-to-end tests of `swiftpeek setup` and `swiftpeek doctor` (ROADMAP Stage 8b): agent
//! configuration files in a temporary home, idempotence, the diff, refusal to replace a
//! different entry without `--force`, and doctor's checks without launching the app.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value as Json;

const EXE: &str = env!("CARGO_BIN_EXE_swiftpeek");

/// A temporary home directory and project directory.
struct Sandbox {
    dir: PathBuf,
}

impl Sandbox {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("swiftpeek-setup-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("home")).unwrap();
        std::fs::create_dir_all(dir.join("proj")).unwrap();
        Self { dir }
    }

    fn home(&self) -> PathBuf {
        self.dir.join("home")
    }

    fn proj(&self) -> PathBuf {
        self.dir.join("proj")
    }

    /// `swiftpeek` with this sandbox as home and current directory.
    fn cmd(&self) -> Command {
        let mut c = Command::new(EXE);
        c.env("USERPROFILE", self.home())
            .env("HOME", self.home())
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME")
            .current_dir(self.proj());
        c
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let out: Output = self.cmd().args(args).output().unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap()
}

fn same_path(a: &str, b: &str) -> bool {
    let n = |s: &str| s.replace('/', "\\").to_ascii_lowercase();
    n(a) == n(b)
}

fn server(doc: &str) -> Json {
    let v: Json = serde_json::from_str(doc).unwrap();
    v["mcpServers"]["swiftpeek"].clone()
}

#[test]
fn setup_claude_is_idempotent_and_never_overwrites_silently() {
    let sb = Sandbox::new("claude");
    let cfg = sb.home().join(".claude.json");
    let original = "{\n  \"numStartups\": 7,\n  \"projects\": {\n    \"C:/x\": {}\n  }\n}\n";
    std::fs::write(&cfg, original).unwrap();

    // First run: adds the server, shows the diff, keeps everything else.
    let (code, out, err) = sb.run(&["setup", "claude"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("Claude Code (user scope)"), "{out}");
    assert!(
        out.contains("+++ ") && out.contains("+  \"mcpServers\": {"),
        "{out}"
    );
    assert!(out.contains("Added the `swiftpeek` server"), "{out}");
    let written = read(&cfg);
    assert!(
        written
            .starts_with("{\n  \"numStartups\": 7,\n  \"projects\": {\n    \"C:/x\": {}\n  },\n")
    );
    let entry = server(&written);
    assert!(
        same_path(entry["command"].as_str().unwrap(), EXE),
        "{entry}"
    );
    assert_eq!(entry["args"], serde_json::json!(["mcp"]));

    // Second run: nothing to do, the file is byte-for-byte the same.
    let (code, out, _) = sb.run(&["setup", "claude"]);
    assert_eq!(code, 0);
    assert!(out.contains("Already configured"), "{out}");
    assert_eq!(read(&cfg), written);

    // A different entry is not replaced without --force (exit 1, diff shown, file untouched).
    let other = written.replace(
        &serde_json::to_string(entry["command"].as_str().unwrap()).unwrap(),
        "\"D:\\\\old\\\\swiftpeek.exe\"",
    );
    assert_ne!(other, written);
    std::fs::write(&cfg, &other).unwrap();
    let (code, out, _) = sb.run(&["setup", "claude"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("-      \"command\": \"D:\\\\old\\\\swiftpeek.exe\","),
        "{out}"
    );
    assert!(
        out.contains("already has a different `swiftpeek` server"),
        "{out}"
    );
    assert!(out.contains("swiftpeek setup claude --force"), "{out}");
    assert_eq!(read(&cfg), other);

    // --dry-run never writes, even with --force.
    let (code, out, _) = sb.run(&["setup", "claude", "--dry-run", "--force"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Dry run: nothing was written."), "{out}");
    assert_eq!(read(&cfg), other);

    // --force replaces it, and the result is the same as a clean setup.
    let (code, out, _) = sb.run(&["setup", "claude", "--force"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Replaced the `swiftpeek` server"), "{out}");
    assert_eq!(read(&cfg), written);
    assert!(!sb.home().join(".claude.json.swiftpeek-tmp").exists());
}

#[test]
fn setup_project_scopes_and_codex() {
    let sb = Sandbox::new("scopes");
    // Claude project scope: a new .mcp.json in the current directory.
    let (code, out, _) = sb.run(&["setup", "claude", "--project"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("--- /dev/null"), "{out}");
    assert!(out.contains("Created"), "{out}");
    assert!(same_path(
        server(&read(&sb.proj().join(".mcp.json")))["command"]
            .as_str()
            .unwrap(),
        EXE
    ));

    // Cursor, user and project scopes.
    for (args, path) in [
        (
            vec!["setup", "cursor"],
            sb.home().join(".cursor").join("mcp.json"),
        ),
        (
            vec!["setup", "cursor", "--project"],
            sb.proj().join(".cursor").join("mcp.json"),
        ),
    ] {
        let (code, out, _) = sb.run(&args);
        assert_eq!(code, 0, "{out}");
        assert_eq!(server(&read(&path))["args"][0], "mcp");
        let (code, out, _) = sb.run(&args);
        assert_eq!(code, 0);
        assert!(out.contains("Already configured"), "{out}");
    }

    // Codex: appended to an existing config.toml, which keeps its content.
    let codex = sb.home().join(".codex");
    std::fs::create_dir_all(&codex).unwrap();
    let toml = "# my settings\nmodel = \"o4\"\n\n[mcp_servers.other]\ncommand = \"npx\"\n";
    std::fs::write(codex.join("config.toml"), toml).unwrap();
    let (code, out, _) = sb.run(&["setup", "codex"]);
    assert_eq!(code, 0, "{out}");
    let written = read(&codex.join("config.toml"));
    assert_eq!(
        written,
        format!("{toml}\n[mcp_servers.swiftpeek]\ncommand = '{EXE}'\nargs = [\"mcp\"]\n")
    );
    let (code, out, _) = sb.run(&["setup", "codex"]);
    assert_eq!(code, 0);
    assert!(out.contains("Already configured"), "{out}");
    assert_eq!(read(&codex.join("config.toml")), written);

    // CODEX_HOME moves the file.
    let alt = sb.dir.join("codex-home");
    let out = sb
        .cmd()
        .env("CODEX_HOME", &alt)
        .args(["setup", "codex"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(read(&alt.join("config.toml")).contains("[mcp_servers.swiftpeek]"));

    // Usage errors.
    assert_eq!(sb.run(&["setup", "codex", "--project"]).0, 2);
    assert_eq!(sb.run(&["setup"]).0, 2);
    assert_eq!(sb.run(&["setup", "vscode"]).0, 2);
}

#[test]
fn setup_refuses_a_file_it_cannot_edit() {
    let sb = Sandbox::new("invalid");
    let cfg = sb.home().join(".cursor").join("mcp.json");
    std::fs::create_dir_all(cfg.parent().unwrap()).unwrap();
    let broken = "{ \"mcpServers\": { // a comment\n } }";
    std::fs::write(&cfg, broken).unwrap();
    let (code, _, err) = sb.run(&["setup", "cursor"]);
    assert_eq!(code, 2);
    assert!(err.contains("invalid JSON"), "{err}");
    assert!(err.contains("Add this MCP server by hand"), "{err}");
    assert_eq!(read(&cfg), broken);
}

fn doctor_json(sb: &Sandbox, instance: &str, args: &[&str]) -> (i32, Json) {
    let out = sb
        .cmd()
        .env("SWIFTPEEK_INSTANCE", instance)
        .args(["doctor", "--json"])
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let json: Json = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
    (out.status.code().unwrap_or(-1), json)
}

fn check<'a>(report: &'a Json, id: &str) -> &'a Json {
    report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no check `{id}` in {report:#}"))
}

#[test]
fn doctor_checks_without_launching_the_app() {
    let sb = Sandbox::new("doctor");
    let instance = format!("doctor-{}", std::process::id());
    assert_eq!(sb.run(&["setup", "claude"]).0, 0);
    // Codex points to a binary that does not exist.
    let codex = sb.home().join(".codex");
    std::fs::create_dir_all(&codex).unwrap();
    std::fs::write(
        codex.join("config.toml"),
        "[mcp_servers.swiftpeek]\ncommand = 'C:\\nowhere\\swiftpeek.exe'\nargs = [\"mcp\"]\n",
    )
    .unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/corpus/01_counter/CounterView.swift");
    let (code, report) = doctor_json(&sb, &instance, &[fixture.to_str().unwrap()]);
    assert_eq!(code, 0, "{report:#}");
    assert_eq!(report["failures"], 0);
    assert_eq!(check(&report, "version")["status"], "ok");
    assert_eq!(check(&report, "engine")["status"], "ok", "{report:#}");
    assert_eq!(check(&report, "claude.user")["status"], "ok");
    assert_eq!(check(&report, "cursor")["status"], "info");
    let codex_check = check(&report, "codex.user");
    assert_eq!(codex_check["status"], "warn");
    assert!(
        codex_check["message"]
            .as_str()
            .unwrap()
            .contains("swiftpeek setup codex --force")
    );
    let file = check(&report, "file");
    assert_eq!(file["status"], "ok", "{file}");
    assert!(file["data"]["previews"].as_u64().unwrap() >= 1);
    if cfg!(windows) {
        let app = check(&report, "app");
        assert_eq!(app["status"], "info");
        assert_eq!(app["data"]["running"], false);
        // Doctor did not start the app: its pipe still does not exist.
        let out = sb
            .cmd()
            .env("SWIFTPEEK_INSTANCE", &instance)
            .arg("quit")
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("not running"));
    }

    // The text report, and a failure for a missing file (exit 1).
    let out = sb
        .cmd()
        .env("SWIFTPEEK_INSTANCE", &instance)
        .args(["doctor", "missing.swift"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.starts_with("SwiftPeek doctor\n"), "{text}");
    assert!(text.contains("FAIL  file"), "{text}");
    assert!(text.contains("1 failure(s), 1 warning(s)."), "{text}");
    assert_eq!(sb.run(&["doctor", "--fix"]).0, 2);
}

/// Closes the test's app when the test ends (even on failure).
#[cfg(windows)]
struct App<'a>(&'a Sandbox, String);

#[cfg(windows)]
impl Drop for App<'_> {
    fn drop(&mut self) {
        let _ = self
            .0
            .cmd()
            .env("SWIFTPEEK_INSTANCE", &self.1)
            .arg("quit")
            .output();
    }
}

#[cfg(windows)]
#[test]
fn doctor_sees_the_running_app() {
    let sb = Sandbox::new("running");
    let app = App(&sb, format!("doctor-run-{}", std::process::id()));
    let out = sb
        .cmd()
        .env("SWIFTPEEK_INSTANCE", &app.1)
        .env("SWIFTPEEK_HIDDEN", "1")
        .output()
        .unwrap();
    let started = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{started}");
    let (code, report) = doctor_json(&sb, &app.1, &[]);
    assert_eq!(code, 0, "{report:#}");
    let check = check(&report, "app");
    assert_eq!(check["status"], "ok", "{check}");
    assert_eq!(check["data"]["running"], true);
    assert_eq!(check["data"]["version"], env!("CARGO_PKG_VERSION"));
    assert!(
        started.contains(&format!("pid {}", check["data"]["pid"])),
        "{started}"
    );
}
