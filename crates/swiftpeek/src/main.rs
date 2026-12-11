//! `swiftpeek` — the single SwiftPeek binary (CLI dispatch).
//!
//! Stage 1 commands: `--version` and `parse <file>`. The other roles of ARCHITECTURE §3
//! (`mcp`, `render`, `setup`, `doctor`, the window) arrive in later stages.

#![forbid(unsafe_code)]
// The CLI talks to the terminal by design.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "\
SwiftPeek — native Windows preview engine for SwiftUI

Usage:
  swiftpeek --version [--verbose]   Print the version
  swiftpeek parse <file.swift>      Print a CST summary and the syntax errors
  swiftpeek parse --ast <file>      Print the typed AST and all syntax diagnostics
  swiftpeek parse --sexp <file>     Print the raw tree-sitter CST as an S-expression
  swiftpeek parse --cst <file>      Print the full CST (anonymous tokens and fields included)
  swiftpeek index <path>            Index the project of <path>: files, declarations,
                                    previews, imports, stubs and diagnostics
  swiftpeek eval <file.swift>       Evaluate the first preview of <file> (with the Swift
                                    files of its directory) and print its view tree, or run
                                    the file as a script (top-level statements, print
                                    output) when it has no preview
  swiftpeek eval --preview <N> <file>   Evaluate preview N (from 0)
  swiftpeek eval --script <file>    Run <file> alone as a script
  swiftpeek --help                  Print this help

Exit codes: 0 = success, 1 = errors found (syntax or runtime errors), 2 = usage or I/O error.";

/// Engine crates linked into this binary, reported by `--version --verbose`.
const COMPONENTS: &[&str] = &[
    swiftpeek_syntax::CRATE_NAME,
    swiftpeek_index::CRATE_NAME,
    swiftpeek_api::CRATE_NAME,
    swiftpeek_interp::CRATE_NAME,
    swiftpeek_runtime::CRATE_NAME,
    swiftpeek_layout::CRATE_NAME,
    swiftpeek_text::CRATE_NAME,
    swiftpeek_symbols::CRATE_NAME,
    swiftpeek_render::CRATE_NAME,
    swiftpeek_devices::CRATE_NAME,
    swiftpeek_lint::CRATE_NAME,
    swiftpeek_engine::CRATE_NAME,
    swiftpeek_protocol::CRATE_NAME,
    swiftpeek_mcp::CRATE_NAME,
    swiftpeek_shell_win::CRATE_NAME,
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The front-end recurses up to `MAX_DEPTH` levels: run on a thread with a large stack
    // instead of the 1 MiB main thread of Windows (ADR-0006).
    let worker = std::thread::Builder::new()
        .name("swiftpeek-cli".to_owned())
        .stack_size(swiftpeek_syntax::FRONTEND_STACK_SIZE)
        .spawn(move || run(&args));
    match worker.map(std::thread::JoinHandle::join) {
        Ok(Ok(code)) => code,
        _ => {
            eprintln!("error: internal failure (this is a bug, please report it)");
            ExitCode::from(3)
        }
    }
}

fn run(args: &[String]) -> ExitCode {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--version" | "-V"] => {
            println!("{}", version_line());
            ExitCode::SUCCESS
        }
        ["--version" | "-V", "--verbose" | "-v"] => {
            println!("{}", version_line());
            println!("grammar: {}", swiftpeek_syntax::GRAMMAR_VERSION);
            println!(
                "default device: {}",
                swiftpeek_devices::default_device().name
            );
            println!("components: {}", COMPONENTS.join(", "));
            ExitCode::SUCCESS
        }
        [] | ["--help" | "-h" | "help"] => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        ["parse", file] => parse_command(Path::new(file), false),
        ["index", path] => index_command(Path::new(path)),
        ["parse", "--sexp", file] => parse_command(Path::new(file), true),
        ["parse", "--cst", file] => cst_command(Path::new(file)),
        ["parse", "--ast", file] => ast_command(Path::new(file)),
        ["eval", file] => eval_command(Path::new(file), None, false),
        ["eval", "--script", file] => eval_command(Path::new(file), None, true),
        ["eval", "--preview", n, file] => match n.parse::<usize>() {
            Ok(n) => eval_command(Path::new(file), Some(n), false),
            Err(_) => {
                eprintln!("error: --preview expects a number, got `{n}`");
                ExitCode::from(2)
            }
        },
        _ => {
            eprintln!(
                "error: unrecognized arguments: {}\n\n{USAGE}",
                args.join(" ")
            );
            ExitCode::from(2)
        }
    }
}

fn version_line() -> String {
    format!("swiftpeek {}", env!("CARGO_PKG_VERSION"))
}

fn read_source(path: &Path) -> Result<String, ExitCode> {
    match std::fs::read(path) {
        Ok(bytes) => {
            let source = String::from_utf8_lossy(&bytes).into_owned();
            if std::str::from_utf8(&bytes).is_err() {
                eprintln!(
                    "warning: {} is not valid UTF-8; invalid bytes were replaced",
                    path.display()
                );
            }
            Ok(source)
        }
        Err(err) => {
            eprintln!("error: cannot read {}: {err}", path.display());
            Err(ExitCode::from(2))
        }
    }
}

fn index_command(path: &Path) -> ExitCode {
    if !path.exists() {
        eprintln!("error: {} does not exist", path.display());
        return ExitCode::from(2);
    }
    let index = swiftpeek_index::ProjectIndex::open(path);
    println!("root: {}", index.root().display());
    print!("{}", index.report());
    let has_errors = index
        .diagnostics()
        .iter()
        .any(|d| d.severity == swiftpeek_index::Severity::Error);
    if has_errors {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn eval_command(path: &Path, preview: Option<usize>, script: bool) -> ExitCode {
    let source = match read_source(path) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let config = swiftpeek_interp::Config::default();
    let evaluation = if script {
        None
    } else {
        // The file and its siblings: fixtures live in one directory each, and the project
        // root (Stage 4 runtime) may hold several unrelated sample apps.
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut index = swiftpeek_index::ProjectIndex::new(dir);
        index.refresh();
        let key = std::fs::canonicalize(path)
            .ok()
            .and_then(|p| {
                let root = std::fs::canonicalize(index.root()).ok()?;
                p.strip_prefix(root)
                    .ok()
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
            })
            .or_else(|| index.key_of(path));
        let count = key.as_deref().map_or(0, |k| index.previews_in(k).count());
        match (key, preview) {
            (Some(key), Some(n)) if n < count => {
                println!("preview {n} of {key}");
                swiftpeek_interp::evaluate_preview(&index, &key, n, config.clone())
            }
            (_, Some(n)) => {
                eprintln!(
                    "error: {} has {count} preview(s); there is no preview {n}",
                    path.display()
                );
                return ExitCode::from(2);
            }
            (Some(key), None) if count > 0 => {
                println!("preview 0 of {key}");
                swiftpeek_interp::evaluate_preview(&index, &key, 0, config.clone())
            }
            _ => None,
        }
    };
    let evaluation = evaluation.unwrap_or_else(|| {
        let key = path
            .file_name()
            .map_or_else(|| "main.swift".into(), |n| n.to_string_lossy().into_owned());
        swiftpeek_interp::run_script(&key, &source, config)
    });
    print!("{}", evaluation.tree);
    print!("{}", evaluation.output);
    for d in &evaluation.diagnostics {
        println!("// {d}");
    }
    let failed = evaluation
        .diagnostics
        .iter()
        .any(|d| d.severity == swiftpeek_index::Severity::Error);
    if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn ast_command(path: &Path) -> ExitCode {
    let source = match read_source(path) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let parsed = swiftpeek_syntax::parse_file(&source);
    println!("file: {}", path.display());
    for d in &parsed.diagnostics {
        println!("// {d}");
    }
    print!("{}", parsed.dump_ast());
    if parsed.has_errors() {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn cst_command(path: &Path) -> ExitCode {
    match std::fs::read(path) {
        Ok(bytes) => {
            print!(
                "{}",
                swiftpeek_syntax::cst_dump(&String::from_utf8_lossy(&bytes))
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: cannot read {}: {err}", path.display());
            ExitCode::from(2)
        }
    }
}

fn parse_command(path: &Path, sexp: bool) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("error: cannot read {}: {err}", path.display());
            return ExitCode::from(2);
        }
    };
    let source = String::from_utf8_lossy(&bytes);
    if matches!(source, std::borrow::Cow::Owned(_)) {
        eprintln!(
            "warning: {} is not valid UTF-8; invalid bytes were replaced",
            path.display()
        );
    }
    if sexp {
        return match swiftpeek_syntax::parse_tree(&source) {
            Some(tree) => {
                println!("{}", pretty_sexp(&tree.root_node().to_sexp()));
                if tree.root_node().has_error() {
                    ExitCode::from(1)
                } else {
                    ExitCode::SUCCESS
                }
            }
            None => {
                eprintln!("error: the Swift parser produced no tree");
                ExitCode::from(2)
            }
        };
    }
    let summary = swiftpeek_syntax::parse(&source);
    println!("file: {}", path.display());
    print!("{summary}");
    if summary.is_clean() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

/// Indents a one-line S-expression, one node per line.
fn pretty_sexp(sexp: &str) -> String {
    let mut out = String::with_capacity(sexp.len() * 2);
    let mut depth = 0usize;
    for (i, ch) in sexp.char_indices() {
        match ch {
            '(' => {
                if i > 0 {
                    out.push('\n');
                    out.push_str(&"  ".repeat(depth));
                }
                depth += 1;
                out.push('(');
            }
            ')' => {
                depth = depth.saturating_sub(1);
                out.push(')');
            }
            _ => out.push(ch),
        }
    }
    out
}
