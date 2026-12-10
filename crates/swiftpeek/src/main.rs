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
  swiftpeek parse --sexp <file>     Print the raw tree-sitter CST as an S-expression
  swiftpeek --help                  Print this help

Exit codes: 0 = success, 1 = syntax errors found, 2 = usage or I/O error.";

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
        ["parse", "--sexp", file] => parse_command(Path::new(file), true),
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
