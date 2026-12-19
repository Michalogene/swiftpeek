//! `cargo xtask real-code` — the survey of real projects of `docs/real-code.md`.
//!
//! Reads the sample from a baseline file (pinned projects and the files to render), fetches the
//! projects into `target/real-code/projects` (shallow, without LFS, read only), renders every
//! file with a `swiftpeek` executable and prints the table of `docs/real-code.md`, the causes
//! ranked by files and projects, and the differences with the baseline. It needs the network the
//! first time, so it is not part of `cargo test`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// The 0.3.0 survey cut the messages of its diagnostics.
const MESSAGE_CHARS: usize = 160;
/// The placeholder fill (`#e5e5ea`).
const GREY: [u8; 3] = [0xe5, 0xe5, 0xea];

/// Options of `real-code`.
#[derive(Debug, Clone)]
pub(crate) struct RealCodeOptions {
    /// The survey to compare with, which also holds the sample.
    baseline: PathBuf,
    /// The executable that renders.
    exe: PathBuf,
    /// Renders at once.
    jobs: usize,
    /// Only these projects (empty: all).
    projects: Vec<String>,
    /// Result file.
    out: PathBuf,
    /// Where the projects are cloned.
    dir: PathBuf,
    /// Seconds before a render is stopped.
    timeout: u64,
    /// Causes printed.
    top: usize,
    /// Check that the result is the baseline's (same executable version).
    check: bool,
    /// Do not render: compare the result file with the baseline.
    report_only: bool,
}

impl RealCodeOptions {
    pub(crate) fn parse(root: &Path, args: &[&str]) -> Option<Self> {
        let work = root.join("target/real-code");
        let mut o = Self {
            baseline: root.join("fixtures/real-code/baseline-0.3.0.json"),
            exe: root.join(if cfg!(windows) {
                "target/release/swiftpeek.exe"
            } else {
                "target/release/swiftpeek"
            }),
            jobs: 4,
            projects: Vec::new(),
            out: work.join("latest.json"),
            dir: work.join("projects"),
            timeout: 120,
            top: 40,
            check: false,
            report_only: false,
        };
        let mut it = args.iter();
        while let Some(flag) = it.next() {
            match *flag {
                "--check" => o.check = true,
                "--report-only" => o.report_only = true,
                "--baseline" => o.baseline = PathBuf::from(it.next()?),
                "--exe" => o.exe = PathBuf::from(it.next()?),
                "--out" => o.out = PathBuf::from(it.next()?),
                "--dir" => o.dir = PathBuf::from(it.next()?),
                "--jobs" => o.jobs = it.next()?.parse::<usize>().ok()?.clamp(1, 16),
                "--timeout" => o.timeout = it.next()?.parse().ok()?,
                "--top" => o.top = it.next()?.parse().ok()?,
                "--projects" => o.projects = it.next()?.split(',').map(str::to_owned).collect(),
                _ => return None,
            }
        }
        Some(o)
    }
}

/// A pinned project of the sample.
#[derive(Debug, Clone)]
struct Project {
    id: String,
    repository: String,
    commit: String,
    set: String,
}

/// One surveyed file.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    project: String,
    file: String,
    /// Exit code of the render (`None`: stopped after the timeout or killed).
    exit: Option<i32>,
    /// Share of placeholder pixels (`None`: nothing was rendered).
    grey: Option<f64>,
    /// Distinct `severity code message` lines.
    diagnostics: Vec<String>,
}

/// How a file came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Outcome {
    NoPreview,
    Grey,
    PartlyGrey,
    Warned,
    Clean,
}

impl Outcome {
    fn name(self) -> &'static str {
        match self {
            Self::NoPreview => "no preview",
            Self::Grey => "grey",
            Self::PartlyGrey => "partly grey",
            Self::Warned => "with warnings",
            Self::Clean => "clean",
        }
    }
}

impl Entry {
    fn outcome(&self) -> Outcome {
        let Some(grey) = self.grey else {
            return Outcome::NoPreview;
        };
        if grey > 0.8 {
            Outcome::Grey
        } else if grey > 0.05 {
            Outcome::PartlyGrey
        } else if self
            .diagnostics
            .iter()
            .any(|d| d.starts_with("error ") || d.starts_with("warning "))
        {
            Outcome::Warned
        } else {
            Outcome::Clean
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "project": self.project,
            "file": self.file,
            "exit": self.exit,
            "grey": self.grey,
            "diagnostics": self.diagnostics,
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            project: v.get("project")?.as_str()?.to_owned(),
            file: v.get("file")?.as_str()?.to_owned(),
            exit: v
                .get("exit")
                .and_then(Value::as_i64)
                .and_then(|e| i32::try_from(e).ok()),
            grey: v.get("grey").and_then(Value::as_f64),
            diagnostics: v
                .get("diagnostics")?
                .as_array()?
                .iter()
                .filter_map(|d| d.as_str().map(str::to_owned))
                .collect(),
        })
    }
}

/// A survey file: the projects and the entries.
#[derive(Debug, Clone)]
struct Survey {
    version: String,
    projects: Vec<Project>,
    projects_json: Value,
    entries: Vec<Entry>,
}

impl Survey {
    fn read(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let v: Value =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let field = |p: &Value, k: &str| p.get(k).and_then(Value::as_str).map(str::to_owned);
        let projects = v
            .get("projects")
            .and_then(Value::as_array)
            .ok_or("no `projects`")?
            .iter()
            .map(|p| {
                Some(Project {
                    id: field(p, "id")?,
                    repository: field(p, "repository")?,
                    commit: field(p, "commit")?,
                    set: field(p, "set")?,
                })
            })
            .collect::<Option<Vec<_>>>()
            .ok_or("a project lacks `id`, `repository`, `commit` or `set`")?;
        let entries = v
            .get("files")
            .and_then(Value::as_array)
            .ok_or("no `files`")?
            .iter()
            .map(Entry::from_json)
            .collect::<Option<Vec<_>>>()
            .ok_or("a file lacks `project`, `file` or `diagnostics`")?;
        Ok(Self {
            version: field(&v, "version").unwrap_or_default(),
            projects,
            projects_json: v.get("projects").cloned().unwrap_or_default(),
            entries,
        })
    }
}

/// Runs the survey; the text to print, or an error.
pub(crate) fn run(o: &RealCodeOptions) -> Result<String, String> {
    let baseline = Survey::read(&o.baseline)?;
    let wanted = |id: &str| o.projects.is_empty() || o.projects.iter().any(|p| p == id);
    let entries = if o.report_only {
        Survey::read(&o.out)?.entries
    } else {
        for p in baseline.projects.iter().filter(|p| wanted(&p.id)) {
            fetch(&o.dir, p)?;
        }
        let version = exe_version(&o.exe)?;
        let sample: Vec<&Entry> = baseline
            .entries
            .iter()
            .filter(|e| wanted(&e.project))
            .collect();
        let entries = render_all(o, &sample)?;
        let survey = json!({
            "version": version,
            "device": "iphone-16-pro",
            "preview": 0,
            "projects": baseline.projects_json,
            "files": entries.iter().map(Entry::to_json).collect::<Vec<_>>(),
        });
        if let Some(dir) = o.out.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(&survey).map_err(|e| e.to_string())?;
        std::fs::write(&o.out, text + "\n").map_err(|e| format!("{}: {e}", o.out.display()))?;
        entries
    };
    let entries: Vec<Entry> = entries.into_iter().filter(|e| wanted(&e.project)).collect();
    let mut text = table(&baseline.projects, &entries);
    text.push_str(&causes(&baseline.projects, &entries, o.top));
    text.push_str(&differences(&baseline, &entries));
    if o.check {
        let changed = changed(&baseline, &entries);
        if !changed.is_empty() {
            return Err(format!(
                "{text}\n{} file(s) differ from the baseline:\n{}",
                changed.len(),
                changed.join("\n")
            ));
        }
        let _ = writeln!(text, "\nEvery file matches the baseline.");
    }
    Ok(text)
}

fn exe_version(exe: &Path) -> Result<String, String> {
    let out = Command::new(exe)
        .arg("--version")
        .output()
        .map_err(|e| format!("{}: {e}", exe.display()))?;
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text
        .trim()
        .strip_prefix("swiftpeek ")
        .unwrap_or("unknown")
        .to_owned())
}

/// Clones `p` at its commit (shallow, no LFS content) unless it is already there.
fn fetch(dir: &Path, p: &Project) -> Result<(), String> {
    let target = dir.join(&p.id);
    let marker = target.join(".fetched");
    if marker.is_file() {
        return Ok(());
    }
    eprintln!("fetching {} at {}", p.repository, p.commit);
    std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    let url = format!("https://github.com/{}.git", p.repository);
    let steps: [&[&str]; 5] = [
        &["init", "-q", "."],
        &["config", "core.longpaths", "true"],
        &["config", "core.autocrlf", "false"],
        &["fetch", "-q", "--depth", "1", &url, &p.commit],
        &["checkout", "-q", "--detach", "FETCH_HEAD"],
    ];
    for args in steps {
        let ok = Command::new("git")
            .args(args)
            .current_dir(&target)
            .env("GIT_LFS_SKIP_SMUDGE", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .status()
            .map_err(|e| format!("git: {e}"))?
            .success();
        if !ok {
            return Err(format!("git {} failed for {}", args.join(" "), p.id));
        }
    }
    std::fs::write(&marker, "").map_err(|e| e.to_string())
}

/// Renders the sample on `jobs` threads; results in the order of the sample.
fn render_all(o: &RealCodeOptions, sample: &[&Entry]) -> Result<Vec<Entry>, String> {
    let png_dir = o.out.with_extension("png");
    std::fs::create_dir_all(&png_dir).map_err(|e| e.to_string())?;
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, Entry, f64)>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..o.jobs {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(e) = sample.get(i) else {
                        break;
                    };
                    let start = Instant::now();
                    let png = png_dir.join(format!("{i:03}-{}.png", e.project));
                    let entry = render(o, e, &png);
                    if let Ok(mut r) = results.lock() {
                        r.push((i, entry, start.elapsed().as_secs_f64()));
                        if r.len() % 50 == 0 {
                            eprintln!("{} / {}", r.len(), sample.len());
                        }
                    }
                }
            });
        }
    });
    let mut results = results.into_inner().map_err(|e| e.to_string())?;
    results.sort_by_key(|(i, ..)| *i);
    let mut slow: Vec<(f64, &str, &str)> = results
        .iter()
        .map(|(_, e, s)| (*s, e.project.as_str(), e.file.as_str()))
        .collect();
    slow.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (s, p, f) in slow.iter().take(5) {
        eprintln!("slowest: {s:.1} s {p} {f}");
    }
    Ok(results.into_iter().map(|(_, e, _)| e).collect())
}

fn render(o: &RealCodeOptions, e: &Entry, png: &Path) -> Entry {
    let mut out = Entry {
        project: e.project.clone(),
        file: e.file.clone(),
        exit: None,
        grey: None,
        diagnostics: Vec::new(),
    };
    let _ = std::fs::remove_file(png);
    let log = png.with_extension("log");
    let Ok(file) = std::fs::File::create(&log) else {
        return out;
    };
    let source = o.dir.join(&e.project).join(&e.file);
    let child = Command::new(&o.exe)
        .arg("render")
        .arg(&source)
        .arg("-o")
        .arg(png)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(file)
        .spawn();
    let Ok(mut child) = child else {
        return out;
    };
    let deadline = Instant::now() + Duration::from_secs(o.timeout);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                out.exit = status.code();
                break;
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(5));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                out.diagnostics = vec![format!("error survey.timeout {} s", o.timeout)];
                return out;
            }
        }
    }
    let text = std::fs::read(&log).unwrap_or_default();
    out.diagnostics = diagnostics(&String::from_utf8_lossy(&text));
    out.grey = std::fs::read(png).ok().and_then(|b| grey_share(&b));
    out
}

/// The distinct diagnostics of a render log, as `severity code message`.
fn diagnostics(log: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for line in log.lines().filter_map(|l| l.strip_prefix("// ")) {
        // `file:range  severity code [category]  message`
        let Some((_, rest)) = ["error ", "warning ", "info "]
            .iter()
            .filter_map(|s| line.find(&format!("  {s}")).map(|i| (i, *s)))
            .min_by_key(|(i, _)| *i)
            .and_then(|(i, _)| line.split_at_checked(i + 2))
        else {
            continue;
        };
        let Some((head, message)) = rest.split_once("]  ") else {
            continue;
        };
        let head = head.split(" [").next().unwrap_or(head);
        let text = format!("{head} {message}");
        if seen.insert(text.clone()) {
            out.push(text);
        }
    }
    out
}

/// The share of placeholder pixels: content cropped to x 0–1206, y 200–2500, sampled on a
/// 120 × 230 grid (nearest neighbour).
fn grey_share(png: &[u8]) -> Option<f64> {
    let image = swiftpeek_render::decode_png(png).ok()?;
    let (w, h) = (image.width as usize, image.height as usize);
    let (cw, ch) = (w.min(1206), h.min(2500).checked_sub(200)?);
    let mut grey = 0u32;
    for gy in 0..230usize {
        for gx in 0..120usize {
            let x = (gx * 2 + 1) * cw / 240;
            let y = 200 + (gy * 2 + 1) * ch / 460;
            let i = (y * w + x) * 4;
            if image.rgba.get(i..i + 3) == Some(&GREY[..]) {
                grey += 1;
            }
        }
    }
    // Three decimals, like the survey files: the outcome does not depend on where it is read.
    Some((f64::from(grey) / f64::from(120 * 230) * 1000.0).round() / 1000.0)
}

fn counts(entries: &[&Entry]) -> BTreeMap<Outcome, usize> {
    let mut out = BTreeMap::new();
    for e in entries {
        *out.entry(e.outcome()).or_insert(0) += 1;
    }
    out
}

#[allow(clippy::cast_precision_loss)]
fn percent(n: usize, total: usize) -> String {
    if total == 0 {
        return "0 %".to_owned();
    }
    format!("{:.1} %", 100.0 * n as f64 / total as f64)
}

/// The table of `docs/real-code.md`, then one row per project.
fn table(projects: &[Project], entries: &[Entry]) -> String {
    let mut out = String::from(
        "| Set | Files | No preview | Grey | Partly grey | With warnings | Clean |\n\
         |---|---:|---:|---:|---:|---:|---:|\n",
    );
    let mut row = |name: &str, rows: &[&Entry]| {
        if rows.is_empty() {
            return;
        }
        let c = counts(rows);
        let n = |k: Outcome| c.get(&k).copied().unwrap_or(0);
        let share = |k: Outcome| format!("{} ({})", n(k), percent(n(k), rows.len()));
        let _ = writeln!(
            out,
            "| {name} | {} | {} | {} | {} | {} | {} |",
            rows.len(),
            n(Outcome::NoPreview),
            share(Outcome::Grey),
            n(Outcome::PartlyGrey),
            n(Outcome::Warned),
            share(Outcome::Clean),
        );
    };
    let sets: BTreeSet<&str> = projects.iter().map(|p| p.set.as_str()).collect();
    for set in sets.iter().rev() {
        let ids: BTreeSet<&str> = projects
            .iter()
            .filter(|p| p.set == *set)
            .map(|p| p.id.as_str())
            .collect();
        let rows: Vec<&Entry> = entries
            .iter()
            .filter(|e| ids.contains(e.project.as_str()))
            .collect();
        row(&format!("**{set}**"), &rows);
    }
    for p in projects {
        let rows: Vec<&Entry> = entries.iter().filter(|e| e.project == p.id).collect();
        row(&p.id, &rows);
    }
    out
}

/// The diagnostics of the recent projects ranked by projects and files.
fn causes(projects: &[Project], entries: &[Entry], top: usize) -> String {
    let modern: BTreeSet<&str> = projects
        .iter()
        .filter(|p| p.set != "legacy")
        .map(|p| p.id.as_str())
        .collect();
    // message → (projects, files, grey files)
    let mut by: BTreeMap<String, (BTreeSet<&str>, usize, usize)> = BTreeMap::new();
    for e in entries
        .iter()
        .filter(|e| modern.contains(e.project.as_str()))
    {
        let grey = e.outcome() == Outcome::Grey;
        for d in &e.diagnostics {
            let key = d
                .trim_end_matches("; it renders as a placeholder.")
                .to_owned();
            let slot = by.entry(key).or_default();
            slot.0.insert(e.project.as_str());
            slot.1 += 1;
            slot.2 += usize::from(grey);
        }
    }
    let mut rows: Vec<_> = by
        .into_iter()
        .filter(|(k, _)| !k.starts_with("info "))
        .collect();
    rows.sort_by(|a, b| {
        (b.1.1, b.1.0.len(), b.1.2)
            .cmp(&(a.1.1, a.1.0.len(), a.1.2))
            .then_with(|| a.0.cmp(&b.0))
    });
    let mut out = format!(
        "\nCauses in the recent projects ({} distinct), by files:\n\n\
         | Files | Grey | Projects | Diagnostic |\n|---:|---:|---:|---|\n",
        rows.len()
    );
    for (text, (p, files, grey)) in rows.iter().take(top) {
        let _ = writeln!(
            out,
            "| {files} | {grey} | {} | {} |",
            p.len(),
            text.replace('|', "\\|")
        );
    }
    out
}

/// The files whose outcome changed, worse ones first.
fn differences(baseline: &Survey, entries: &[Entry]) -> String {
    let before: BTreeMap<(&str, &str), &Entry> = baseline
        .entries
        .iter()
        .map(|e| ((e.project.as_str(), e.file.as_str()), e))
        .collect();
    let mut worse = Vec::new();
    let mut better = 0usize;
    for e in entries {
        let Some(b) = before.get(&(e.project.as_str(), e.file.as_str())) else {
            continue;
        };
        match e.outcome().cmp(&b.outcome()) {
            std::cmp::Ordering::Less => worse.push(format!(
                "  {} → {}: {} {}",
                b.outcome().name(),
                e.outcome().name(),
                e.project,
                e.file
            )),
            std::cmp::Ordering::Greater => better += 1,
            std::cmp::Ordering::Equal => {}
        }
    }
    let mut out = format!(
        "\nAgainst {}: {better} file(s) better, {} worse.\n",
        baseline.version,
        worse.len()
    );
    for w in worse {
        let _ = writeln!(out, "{w}");
    }
    out
}

/// The files whose exit code, grey share (to 0.002) or diagnostics are not the baseline's.
fn changed(baseline: &Survey, entries: &[Entry]) -> Vec<String> {
    let before: BTreeMap<(&str, &str), &Entry> = baseline
        .entries
        .iter()
        .map(|e| ((e.project.as_str(), e.file.as_str()), e))
        .collect();
    entries
        .iter()
        .filter_map(|e| {
            let b = before.get(&(e.project.as_str(), e.file.as_str()))?;
            let same_grey = match (b.grey, e.grey) {
                (Some(x), Some(y)) => (x - y).abs() <= 0.002,
                (None, None) => true,
                _ => false,
            };
            // `severity code message`.
            let set = |d: &[String]| {
                d.iter()
                    .map(|d| {
                        let head: usize = d.split(' ').take(2).map(|w| w.len() + 1).sum();
                        d.chars().take(head + MESSAGE_CHARS).collect::<String>()
                    })
                    .collect::<BTreeSet<_>>()
            };
            let same = same_grey && b.exit == e.exit && set(&b.diagnostics) == set(&e.diagnostics);
            (!same).then(|| {
                format!(
                    "  {} {}: exit {:?} → {:?}, grey {:?} → {:?}",
                    e.project, e.file, b.exit, e.exit, b.grey, e.grey
                )
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn entry(project: &str, file: &str, grey: Option<f64>, diags: &[&str]) -> Entry {
        Entry {
            project: project.into(),
            file: file.into(),
            exit: Some(0),
            grey,
            diagnostics: diags.iter().map(|d| (*d).to_owned()).collect(),
        }
    }

    #[test]
    fn outcomes_follow_the_documented_thresholds() {
        let of = |g, d: &[&str]| entry("p", "f", g, d).outcome();
        assert_eq!(of(None, &[]), Outcome::NoPreview);
        assert_eq!(of(Some(0.81), &[]), Outcome::Grey);
        assert_eq!(of(Some(0.8), &[]), Outcome::PartlyGrey);
        assert_eq!(of(Some(0.05), &["info a b"]), Outcome::Clean);
        assert_eq!(of(Some(0.0), &["warning a b"]), Outcome::Warned);
    }

    #[test]
    fn diagnostics_are_read_from_the_log_once_each() {
        let log = "// A b.swift:3:1-3:5  warning runtime.unknown-symbol [runtime]  Cannot find `X`.\n\
                   // A b.swift:4:1-4:5  warning runtime.unknown-symbol [runtime]  Cannot find `X`.\n\
                   rendered preview 0\n";
        assert_eq!(
            diagnostics(log),
            ["warning runtime.unknown-symbol Cannot find `X`."]
        );
    }

    #[test]
    fn the_committed_baseline_is_the_documented_one() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let b = Survey::read(&root.join("fixtures/real-code/baseline-0.3.0.json")).unwrap();
        let t = table(&b.projects, &b.entries);
        assert!(
            t.contains("| **modern** | 417 | 23 | 152 (36.5 %) | 72 | 130 | 40 (9.6 %) |"),
            "{t}"
        );
        assert!(changed(&b, &b.entries).is_empty());
        assert!(differences(&b, &b.entries).contains("0 file(s) better, 0 worse"));
    }
}
