//! Developer tasks: `cargo xtask <task>`.
//!
//! - `docs [--check]` — the reference pages generated from the code, `docs/tools.md` and
//!   `docs/compatibility.md` (see `docs.rs`, ADR-0028).
//! - `site [--out dir] [--repo owner/name] [--check]` — the static documentation site, and the
//!   link check of every Markdown file (see `site.rs`).
//! - `vsix [--out dir]` — the VS Code extension package (see `vsix.rs`).
//! - `icon [--check]` — the PNG icons of the extension and the plugin, from `assets/icon/` (see
//!   `icon.rs`).
//! - `parse-report [dir]` — parse every `.swift` file under `dir` (default `fixtures/`) and print
//!   a Markdown table: lines, `ERROR` / `MISSING` nodes, clean-byte ratio, median parse time.
//! - `size-report <exe> [--budget-mb N]` — print the size of a binary and fail above the budget
//!   (default 20 MiB, ARCHITECTURE §1, ADR-0023).
//! - `budgets <exe> [--runs N] [--startup-ms MS] [--idle-seconds S] [--hidden] …` — the
//!   ARCHITECTURE §1 budgets of a release build as a gate: size, first preview frame, idle CPU
//!   and RAM (Windows; see `budgets.rs`).
//! - `bench-project [--files N] [--runs R] [--budget]` — generate a large SwiftPM project and
//!   time the cold open, screenshot and reloads through the engine (build xtask in release;
//!   see `bench_project.rs`, ADR-0026).
//! - `dist <exe> [--repo owner/name] [--out dir] [--target triple]` — the release zip, its
//!   SHA-256 and the Scoop / winget manifests (see `dist.rs`).
//! - `fuzz [--seconds N] [--seed S] [--jobs J] [--target parse|eval|render|setup|assets|project|all]` — stable mutation
//!   fuzzer for parse + lower, evaluation, rendering, agent configuration planning and project
//!   resources (see
//!   `fuzz.rs`); `fuzz --replay <file>…` re-checks
//!   saved inputs.
//! - `real-code [--exe E] [--projects a,b] [--jobs N] [--check] …` — render the sample of
//!   `docs/real-code.md` (real projects at pinned commits) and compare with a baseline (see
//!   `real_code.rs`; needs the network the first time).
//! - `conformance prepare|run|compare …` — differential conformance against SwiftUI in the
//!   iOS Simulator (see `conformance.rs`, ADR-0016).

#![forbid(unsafe_code)]
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

mod bench_project;
mod budgets;
mod conformance;
mod dist;
mod docs;
mod fuzz;
mod icon;
mod real_code;
mod site;
mod symbols;
mod vsix;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["docs"] => exit_with("docs", docs::run(&workspace_root(), false)),
        ["docs", "--check"] => exit_with("docs", docs::run(&workspace_root(), true)),
        ["site", rest @ ..] => match site::SiteOptions::parse(&workspace_root(), rest) {
            Some(o) => exit_with("site", site::run(&workspace_root(), &o)),
            None => usage(),
        },
        ["vsix"] => exit_with(
            "vsix",
            vsix::run(&workspace_root(), &workspace_root().join("target/dist")),
        ),
        ["vsix", "--out", dir] => exit_with("vsix", vsix::run(&workspace_root(), Path::new(dir))),
        ["icon"] => exit_with("icon", icon::run(&workspace_root(), false)),
        ["icon", "--check"] => exit_with("icon", icon::run(&workspace_root(), true)),
        ["parse-report"] => parse_report(&workspace_root().join("fixtures")),
        ["parse-report", dir] => parse_report(Path::new(dir)),
        ["size-report", exe] => size_report(Path::new(exe), 20.0),
        ["size-report", exe, "--budget-mb", mb] => match mb.parse::<f64>() {
            Ok(mb) => size_report(Path::new(exe), mb),
            Err(_) => usage(),
        },
        ["bench-project", rest @ ..] => {
            match bench_project::BenchOptions::parse(&workspace_root(), rest) {
                Some(o) => exit_for(bench_project::run(&workspace_root(), &o)),
                None => usage(),
            }
        }
        ["budgets", rest @ ..] => match budgets::BudgetOptions::parse(&workspace_root(), rest) {
            Some(o) => exit_for(budgets::run(&workspace_root(), &o)),
            None => usage(),
        },
        ["dist", rest @ ..] => match dist::DistOptions::parse(&workspace_root(), rest) {
            Some(o) => match dist::run(&workspace_root(), &o) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("dist: {e}");
                    ExitCode::FAILURE
                }
            },
            None => usage(),
        },
        ["fuzz", "--replay", files @ ..] if !files.is_empty() => {
            exit_for(fuzz::replay(files, fuzz::Target::All))
        }
        ["fuzz", "--target", target, "--replay", files @ ..] if !files.is_empty() => {
            match fuzz::Target::parse(target) {
                Some(t) => exit_for(fuzz::replay(files, t)),
                None => usage(),
            }
        }
        ["fuzz", rest @ ..] => match fuzz_options(rest) {
            Some(options) => exit_for(fuzz::fuzz(&workspace_root(), &options)),
            None => usage(),
        },
        ["conformance", rest @ ..] => {
            if conformance::run(&workspace_root(), rest) {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        ["real-code", rest @ ..] => {
            match real_code::RealCodeOptions::parse(&workspace_root(), rest) {
                Some(o) => exit_with("real-code", real_code::run(&o)),
                None => usage(),
            }
        }
        ["symbols", rest @ ..] => {
            if symbols::run(&workspace_root(), rest) {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        _ => usage(),
    }
}

/// Prints the summary or the error of a task.
fn exit_with(task: &str, result: Result<String, String>) -> ExitCode {
    match result {
        Ok(summary) => {
            println!("{summary}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{task}: {e}");
            ExitCode::FAILURE
        }
    }
}

fn exit_for(failures: usize) -> ExitCode {
    if failures == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn fuzz_options(args: &[&str]) -> Option<fuzz::FuzzOptions> {
    let mut options = fuzz::FuzzOptions {
        seconds: 60,
        seed: 0x5eed_5eed,
        jobs: 2,
        target: fuzz::Target::All,
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let raw = it.next()?;
        if *flag == "--target" {
            options.target = fuzz::Target::parse(raw)?;
            continue;
        }
        let value = raw.parse::<u64>().ok()?;
        match *flag {
            "--seconds" => options.seconds = value,
            "--seed" => options.seed = value,
            "--jobs" => options.jobs = usize::try_from(value).ok()?.clamp(1, 16),
            _ => return None,
        }
    }
    Some(options)
}

fn usage() -> ExitCode {
    eprintln!(
        "usage: cargo xtask docs [--check] | site [--out dir] [--repo owner/name] [--check]\n       \
         | vsix [--out dir] | icon [--check]\n       \
         | parse-report [dir] | size-report <exe> [--budget-mb N]\n       \
         | budgets <exe> [--runs N] [--startup-ms MS] [--idle-seconds S] [--idle-cpu-ms MS]\n       \
           [--ram-mb MB] [--size-mb MB] [--settle-ms MS] [--fixture file.swift] [--hidden]\n       \
         | bench-project [--files N] [--runs R] [--budget] [--dir D]\n       \
         | dist <exe> [--repo owner/name] [--out dir] [--target triple]\n       \
         | fuzz [--seconds N] [--seed S] [--jobs J] [--target parse|eval|render|setup|assets|project|all]\n       \
         | fuzz [--target parse|eval|render|setup|assets|project|all] --replay <file>...\n       \
         | symbols [--check | --import <phosphor-pkg> <lucide-pkg>]\n       \
         | real-code [--exe E] [--baseline F] [--projects a,b] [--jobs N] [--out F] [--dir D]\n       \
           [--timeout S] [--top N] [--check] [--report-only]\n       \
         | conformance prepare|run|compare ... (see xtask/src/conformance.rs)"
    );
    ExitCode::from(2)
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn swift_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            swift_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "swift") {
            out.push(path);
        }
    }
}

fn parse_report(dir: &Path) -> ExitCode {
    let mut files = Vec::new();
    swift_files(dir, &mut files);
    if files.is_empty() {
        eprintln!("no .swift files under {}", dir.display());
        return ExitCode::from(2);
    }
    const RUNS: usize = 21;
    println!("| file | lines | ERROR | MISSING | clean bytes | parse (median of {RUNS}) |");
    println!("|---|---:|---:|---:|---:|---:|");
    let (mut clean_files, mut total_lines, mut total_bytes, mut total_error_bytes) = (0, 0, 0, 0);
    let mut total_ms = 0.0;
    for path in &files {
        let Ok(source) = std::fs::read_to_string(path) else {
            eprintln!("cannot read {}", path.display());
            continue;
        };
        let summary = swiftpeek_syntax::parse(&source);
        let mut times: Vec<f64> = (0..RUNS)
            .map(|_| {
                let t = Instant::now();
                let tree = swiftpeek_syntax::parse_tree(&source);
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                drop(tree);
                ms
            })
            .collect();
        times.sort_by(f64::total_cmp);
        let median = times.get(RUNS / 2).copied().unwrap_or(0.0);
        total_ms += median;
        let rel = path
            .strip_prefix(dir)
            .unwrap_or(path)
            .display()
            .to_string()
            .replace('\\', "/");
        println!(
            "| {rel} | {} | {} | {} | {:.1} % | {median:.2} ms |",
            summary.lines,
            summary.error_nodes,
            summary.missing_nodes,
            summary.clean_ratio() * 100.0
        );
        if summary.is_clean() {
            clean_files += 1;
        }
        total_lines += summary.lines;
        total_bytes += summary.bytes;
        total_error_bytes += summary.error_bytes;
    }
    #[allow(clippy::cast_precision_loss)]
    let clean_bytes = 100.0 * (1.0 - total_error_bytes as f64 / total_bytes.max(1) as f64);
    println!();
    println!(
        "**Total**: {} files, {total_lines} lines; {clean_files}/{} files parse with no \
         ERROR/MISSING node; {clean_bytes:.2} % of bytes outside ERROR nodes; \
         {total_ms:.2} ms total parse time.",
        files.len(),
        files.len()
    );
    ExitCode::SUCCESS
}

fn size_report(exe: &Path, budget_mb: f64) -> ExitCode {
    let Ok(meta) = std::fs::metadata(exe) else {
        eprintln!("cannot stat {}", exe.display());
        return ExitCode::from(2);
    };
    #[allow(clippy::cast_precision_loss)]
    let mb = meta.len() as f64 / (1024.0 * 1024.0);
    println!(
        "{}: {} bytes ({mb:.2} MiB), budget {budget_mb:.2} MiB",
        exe.display(),
        meta.len()
    );
    if mb > budget_mb {
        eprintln!("size budget exceeded");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
