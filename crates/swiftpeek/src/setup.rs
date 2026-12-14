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

pub(crate) use swiftpeek_agentconf::{
    Entry, Format, Found, Plan, SERVER, json_found, manual_entry, plan, read_entry, same_path,
    unified_diff,
};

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

/// Options of `swiftpeek setup`.
#[derive(Debug, Default)]
pub(crate) struct SetupArgs {
    pub(crate) agent: Option<Agent>,
    pub(crate) project: bool,
    pub(crate) dry_run: bool,
    pub(crate) force: bool,
    /// `--exe <path>`: the program the entry launches (default: this binary, or its
    /// upgrade-stable Scoop path).
    pub(crate) exe: Option<PathBuf>,
}

pub(crate) fn parse_args(args: &[&str]) -> Result<SetupArgs, String> {
    let mut out = SetupArgs::default();
    let mut it = args.iter();
    while let Some(&a) = it.next() {
        match a {
            "--exe" => {
                let path = it.next().ok_or("--exe expects a path")?;
                out.exe = Some(PathBuf::from(path));
            }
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
    let entry = match &args.exe {
        Some(path) => {
            let abs = std::path::absolute(path)
                .map_err(|e| format!("invalid --exe path {}: {e}", path.display()))?;
            if !abs.is_file() {
                return Err(format!("--exe {}: no such file", abs.display()));
            }
            Entry::for_exe(&abs)
        }
        None => installed_entry(exe),
    };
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

/// The entry for the running binary; a Scoop install is pointed at its `current` junction so the
/// entry survives `scoop update`.
fn installed_entry(exe: &Path) -> Entry {
    let entry = Entry::for_exe(exe);
    match swiftpeek_agentconf::stable_exe_path(&entry.command) {
        Some(stable) if Path::new(&stable).is_file() => Entry {
            command: stable,
            ..entry
        },
        _ => entry,
    }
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

    #[test]
    fn targets_follow_the_environment() {
        let env = Env {
            home: Some(PathBuf::from(r"C:\Users\u")),
            cwd: PathBuf::from(r"C:\proj"),
            claude_config_dir: None,
            codex_home: Some(PathBuf::from(r"D:\codex")),
        };
        let t = |a, p| target(a, p, &env).unwrap().path;
        // Joined like the code joins them, so the test holds on every OS.
        let home = Path::new(r"C:\Users\u");
        let proj = Path::new(r"C:\proj");
        assert_eq!(t(Agent::Claude, false), home.join(".claude.json"));
        assert_eq!(t(Agent::Claude, true), proj.join(".mcp.json"));
        assert_eq!(
            t(Agent::Cursor, false),
            home.join(".cursor").join("mcp.json")
        );
        assert_eq!(
            t(Agent::Cursor, true),
            proj.join(".cursor").join("mcp.json")
        );
        assert_eq!(
            t(Agent::Codex, false),
            Path::new(r"D:\codex").join("config.toml")
        );
        assert!(target(Agent::Codex, true, &env).is_err());
    }

    #[test]
    fn args_parse() {
        let a = parse_args(&["cursor", "--project", "--dry-run"]).unwrap();
        assert_eq!(a.agent, Some(Agent::Cursor));
        assert!(a.project && a.dry_run && !a.force);
        assert!(parse_args(&[]).is_err());
        assert!(parse_args(&["vim"]).is_err());
        assert!(parse_args(&["codex", "--yes"]).is_err());
        let a = parse_args(&["--exe", r"C:\s\swiftpeek.exe", "claude"]).unwrap();
        assert_eq!(a.exe.as_deref(), Some(Path::new(r"C:\s\swiftpeek.exe")));
        assert!(parse_args(&["claude", "--exe"]).is_err());
    }
}
