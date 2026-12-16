//! `cargo xtask budgets <swiftpeek.exe>`: the ARCHITECTURE §1 budgets of a release build as a
//! gate (Windows only).
//!
//! - **size**: the executable is at most `--size-mb` MiB (default 20, ADR-0023);
//! - **startup**: `swiftpeek <fixture>` is launched `--runs` times (default 5), each on its own
//!   app instance (`SWIFTPEEK_INSTANCE`) with `SWIFTPEEK_TIMING=<file>`; the app logs "first
//!   preview frame presented at X ms" from its own process creation. The median must be below
//!   `--startup-ms` (default 300) and every run below the 1 s hard limit;
//! - **idle CPU**: on the last instance, after `--settle-ms` (default 2000), the app's CPU time
//!   is sampled twice `--idle-seconds` apart (default 10); the app may use at most
//!   `--idle-cpu-ms` (default 20 ms, about one scheduler tick: 0 % in practice);
//! - **RAM**: its working set stays below `--ram-mb` (default 50 MiB).
//!
//! Process counters come from PowerShell's `Get-Process` (no Win32 code in `xtask`). The window
//! is shown like a user's (keep the mouse away from it while the idle sample runs: hovering the
//! window animates its toolbar).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Options of `cargo xtask budgets`.
#[derive(Debug, Clone)]
pub(crate) struct BudgetOptions {
    pub(crate) exe: PathBuf,
    pub(crate) fixture: PathBuf,
    pub(crate) runs: usize,
    pub(crate) size_mb: f64,
    pub(crate) startup_ms: f64,
    pub(crate) settle_ms: u64,
    pub(crate) idle_seconds: u64,
    pub(crate) idle_cpu_ms: f64,
    pub(crate) ram_mb: f64,
    pub(crate) hidden: bool,
}

impl BudgetOptions {
    pub(crate) fn parse(root: &Path, args: &[&str]) -> Option<Self> {
        let (exe, rest) = args.split_first()?;
        let mut o = Self {
            exe: PathBuf::from(exe),
            fixture: root.join("fixtures/acceptance/01_two_screen_app/ContentView.swift"),
            runs: 5,
            size_mb: 20.0,
            startup_ms: 300.0,
            settle_ms: 2000,
            idle_seconds: 10,
            idle_cpu_ms: 20.0,
            ram_mb: 50.0,
            hidden: false,
        };
        let mut it = rest.iter();
        while let Some(&flag) = it.next() {
            if flag == "--hidden" {
                o.hidden = true;
                continue;
            }
            let value = *it.next()?;
            match flag {
                "--fixture" => o.fixture = PathBuf::from(value),
                "--runs" => o.runs = value.parse::<usize>().ok()?.clamp(1, 50),
                "--size-mb" => o.size_mb = value.parse().ok()?,
                "--startup-ms" => o.startup_ms = value.parse().ok()?,
                "--settle-ms" => o.settle_ms = value.parse().ok()?,
                "--idle-seconds" => o.idle_seconds = value.parse::<u64>().ok()?.max(1),
                "--idle-cpu-ms" => o.idle_cpu_ms = value.parse().ok()?,
                "--ram-mb" => o.ram_mb = value.parse().ok()?,
                _ => return None,
            }
        }
        Some(o)
    }
}

/// The milestones one app process logged (`timing: <event> at <ms> ms (pid <pid>)`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Timings {
    pub(crate) pid: u32,
    pub(crate) events: Vec<(String, f64)>,
}

impl Timings {
    pub(crate) fn get(&self, event: &str) -> Option<f64> {
        self.events
            .iter()
            .find(|(e, _)| e == event)
            .map(|(_, ms)| *ms)
    }
}

/// Parses a timing file (lines appended by the app, see `shell-win::app::timing`). The launcher
/// (`swiftpeek <file>`) logs its own `main entered` under another pid: only the lines of the app
/// process (the one that logged `app started`) are kept.
pub(crate) fn parse_timings(text: &str) -> Option<Timings> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.split_once("timing: ").map(|(_, r)| r) else {
            continue;
        };
        let Some((event, rest)) = rest.rsplit_once(" at ") else {
            continue;
        };
        let Some((ms, rest)) = rest.split_once(" ms (pid ") else {
            continue;
        };
        let (Ok(ms), Ok(p)) = (
            ms.trim().parse::<f64>(),
            rest.trim_end_matches(')').trim().parse::<u32>(),
        ) else {
            continue;
        };
        lines.push((event, ms, p));
    }
    let pid = lines
        .iter()
        .find(|(e, _, _)| *e == "app started")
        .or_else(|| lines.first())?
        .2;
    let events = lines
        .into_iter()
        .filter(|(_, _, p)| *p == pid)
        .map(|(e, ms, _)| (e.to_owned(), ms))
        .collect();
    Some(Timings { pid, events })
}

/// Median of a non-empty list.
pub(crate) fn median(values: &[f64]) -> f64 {
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    match v.len() {
        0 => 0.0,
        n if n % 2 == 1 => v.get(n / 2).copied().unwrap_or(0.0),
        n => {
            (v.get(n / 2 - 1).copied().unwrap_or(0.0) + v.get(n / 2).copied().unwrap_or(0.0)) / 2.0
        }
    }
}

/// CPU time (ms) and working set (bytes) of process `pid`.
fn process_counters(pid: u32) -> Option<(f64, u64)> {
    let script = format!(
        "$p = Get-Process -Id {pid} -ErrorAction Stop; \
         [Console]::Out.Write(('{{0:R}} {{1}}' -f $p.TotalProcessorTime.TotalMilliseconds, $p.WorkingSet64))"
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let (cpu, ws) = text.trim().split_once(' ')?;
    Some((cpu.replace(',', ".").parse().ok()?, ws.parse().ok()?))
}

fn quit(exe: &Path, instance: &str) {
    let _ = Command::new(exe)
        .arg("quit")
        .env("SWIFTPEEK_INSTANCE", instance)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Copies the fixture's Swift files into `dir/project`, marked as a SwiftPM package root, and
/// returns the copied fixture. A fixture inside this repository would otherwise belong to the
/// repository's project (`.git`): the app would index every fixture and corpus screen, which is
/// not the cold start of a user's app.
fn isolate(fixture: &Path, dir: &Path) -> Result<PathBuf, String> {
    let (Some(src), Some(name)) = (fixture.parent(), fixture.file_name()) else {
        return Err(format!("{} is not a file", fixture.display()));
    };
    let project = dir.join("project");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).map_err(|e| format!("{}: {e}", project.display()))?;
    let entries = std::fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))?;
    for e in entries.flatten() {
        let path = e.path();
        if path.is_file() && path.extension().is_some_and(|x| x == "swift") {
            std::fs::copy(&path, project.join(e.file_name()))
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    let manifest = project.join("Package.swift");
    if !manifest.is_file() {
        std::fs::write(&manifest, "// swift-tools-version: 5.9\n")
            .map_err(|e| format!("{}: {e}", manifest.display()))?;
    }
    Ok(project.join(name))
}

/// Launches one instance and waits for its first preview frame; returns its timings.
fn launch(
    o: &BudgetOptions,
    fixture: &Path,
    instance: &str,
    log: &Path,
) -> Result<Timings, String> {
    let _ = std::fs::remove_file(log);
    let mut cmd = Command::new(&o.exe);
    cmd.arg(fixture)
        .env("SWIFTPEEK_INSTANCE", instance)
        .env("SWIFTPEEK_TIMING", log)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if o.hidden {
        cmd.env("SWIFTPEEK_HIDDEN", "1");
    }
    let status = cmd
        .status()
        .map_err(|e| format!("cannot run {}: {e}", o.exe.display()))?;
    if !status.success() {
        return Err(format!("the launcher exited with {status}"));
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(t) = std::fs::read_to_string(log)
            .ok()
            .and_then(|s| parse_timings(&s))
            && t.get("first preview frame presented").is_some()
        {
            return Ok(t);
        }
        if Instant::now() > deadline {
            return Err(format!(
                "no \"first preview frame presented\" in {} after 15 s",
                log.display()
            ));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// Runs the gate; returns the number of budgets missed (0 = pass).
pub(crate) fn run(root: &Path, o: &BudgetOptions) -> usize {
    if !cfg!(windows) {
        eprintln!("budgets: the window app is Windows-only");
        return 1;
    }
    let mut failures = 0;
    let mut check = |ok: bool, line: String| {
        println!("{} {line}", if ok { "ok  " } else { "FAIL" });
        if !ok {
            failures += 1;
        }
    };

    // Size.
    match std::fs::metadata(&o.exe) {
        Ok(m) => {
            #[allow(clippy::cast_precision_loss)]
            let mib = m.len() as f64 / (1024.0 * 1024.0);
            check(
                mib <= o.size_mb,
                format!(
                    "size: {} bytes ({mib:.2} MiB), budget {:.2} MiB",
                    m.len(),
                    o.size_mb
                ),
            );
        }
        Err(e) => {
            check(false, format!("size: cannot stat {}: {e}", o.exe.display()));
            return failures;
        }
    }

    // Startup.
    let dir = root.join("target").join("budgets");
    let _ = std::fs::create_dir_all(&dir);
    let fixture = match isolate(&o.fixture, &dir) {
        Ok(f) => f,
        Err(e) => {
            check(false, format!("startup: cannot copy the fixture: {e}"));
            return failures;
        }
    };
    let tag = std::process::id();
    let mut firsts = Vec::new();
    let mut last: Option<(String, Timings)> = None;
    for i in 0..o.runs {
        let instance = format!("budgets-{tag}-{i}");
        let log = dir.join(format!("timing-{i}.log"));
        match launch(o, &fixture, &instance, &log) {
            Ok(t) => {
                let first = t.get("first preview frame presented").unwrap_or(f64::NAN);
                let detail: Vec<String> = t
                    .events
                    .iter()
                    .map(|(e, ms)| format!("{e} {ms:.0}"))
                    .collect();
                println!("     run {}: {first:.1} ms ({})", i + 1, detail.join(", "));
                firsts.push(first);
                if i + 1 < o.runs {
                    quit(&o.exe, &instance);
                } else {
                    last = Some((instance, t));
                }
            }
            Err(e) => {
                check(false, format!("startup run {}: {e}", i + 1));
                quit(&o.exe, &instance);
            }
        }
    }
    if !firsts.is_empty() {
        let med = median(&firsts);
        let max = firsts.iter().copied().fold(0.0, f64::max);
        check(
            med < o.startup_ms && max < 1000.0,
            format!(
                "startup: first preview frame median {med:.1} ms, max {max:.1} ms over {} runs \
                 (budget {:.0} ms, hard limit 1000 ms)",
                firsts.len(),
                o.startup_ms
            ),
        );
    }

    // Idle CPU and RAM on the last instance.
    if let Some((instance, t)) = last {
        std::thread::sleep(Duration::from_millis(o.settle_ms));
        let before = process_counters(t.pid);
        std::thread::sleep(Duration::from_secs(o.idle_seconds));
        let after = process_counters(t.pid);
        match (before, after) {
            (Some((c0, _)), Some((c1, ws))) => {
                let used = c1 - c0;
                check(
                    used <= o.idle_cpu_ms,
                    format!(
                        "idle CPU: {used:.1} ms over {} s (budget {:.0} ms ≈ 0 %)",
                        o.idle_seconds, o.idle_cpu_ms
                    ),
                );
                #[allow(clippy::cast_precision_loss)]
                let mib = ws as f64 / (1024.0 * 1024.0);
                check(
                    mib < o.ram_mb,
                    format!("RAM: working set {mib:.1} MiB (budget {:.0} MiB)", o.ram_mb),
                );
            }
            _ => check(
                false,
                format!("idle: cannot read the counters of pid {}", t.pid),
            ),
        }
        quit(&o.exe, &instance);
    }
    println!(
        "{}",
        if failures == 0 {
            "all budgets met"
        } else {
            "budgets missed"
        }
    );
    failures
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn timing_lines_parse() {
        let text = "swiftpeek: timing: main entered at 24.5 ms (pid 4242)\n\
                    noise\n\
                    swiftpeek: timing: first preview frame presented at 201.25 ms (pid 4242)\n\
                    swiftpeek: timing: preview evaluated (process start time unavailable)\n";
        let t = parse_timings(text).unwrap();
        assert_eq!(t.pid, 4242);
        assert_eq!(t.get("main entered"), Some(24.5));
        assert_eq!(t.get("first preview frame presented"), Some(201.25));
        assert_eq!(t.events.len(), 2);
        assert!(parse_timings("nothing here").is_none());
    }

    #[test]
    fn the_fixture_is_copied_into_its_own_package() {
        let tmp = std::env::temp_dir().join(format!("xtask-isolate-{}", std::process::id()));
        let src = tmp.join("app");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("ContentView.swift"), "struct A {}").unwrap();
        std::fs::write(src.join("DetailView.swift"), "struct B {}").unwrap();
        std::fs::write(src.join("EXPECTED.md"), "notes").unwrap();
        let out = tmp.join("out");
        let copied = isolate(&src.join("ContentView.swift"), &out).unwrap();
        assert_eq!(copied, out.join("project").join("ContentView.swift"));
        assert!(out.join("project/DetailView.swift").is_file());
        assert!(out.join("project/Package.swift").is_file());
        assert!(!out.join("project/EXPECTED.md").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_launcher_lines_are_ignored() {
        let text = "swiftpeek: timing: main entered at 16.1 ms (pid 1)\n\
                    swiftpeek: timing: main entered at 22.4 ms (pid 2)\n\
                    swiftpeek: timing: app started at 23.0 ms (pid 2)\n\
                    swiftpeek: timing: first preview frame presented at 200.0 ms (pid 2)\n";
        let t = parse_timings(text).unwrap();
        assert_eq!(t.pid, 2);
        assert_eq!(t.get("main entered"), Some(22.4));
        assert_eq!(t.events.len(), 3);
    }

    #[test]
    fn medians() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&[4.0, 1.0, 2.0, 3.0]), 2.5);
        assert_eq!(median(&[]), 0.0);
    }

    #[test]
    fn options_parse() {
        let root = Path::new("/r");
        let o = BudgetOptions::parse(root, &["x.exe", "--runs", "3", "--hidden"]).unwrap();
        assert_eq!((o.runs, o.hidden, o.startup_ms), (3, true, 300.0));
        assert!(BudgetOptions::parse(root, &[]).is_none());
        assert!(BudgetOptions::parse(root, &["x.exe", "--runs"]).is_none());
        assert!(BudgetOptions::parse(root, &["x.exe", "--bogus", "1"]).is_none());
    }
}
