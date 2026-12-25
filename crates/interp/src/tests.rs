//! Interpreter tests: script mode (`print` output and diagnostics), preview trees, the corpus,
//! limits and determinism.
//!
//! Script cases are written with [`script_tests!`]: each case runs a Swift snippet in script
//! mode and compares its `print` output (trailing newlines trimmed). A case expecting output
//! must produce no diagnostic; fault cases use [`expect_codes`].

mod agent_habits;
mod collections;
mod corpus;
mod data;
mod faults;
mod foundation;
mod lang;
mod matching;
mod real_code;
mod state;
mod strings;
mod types;
mod unseen_code;
mod views;

use crate::{Config, Evaluation, run_script};

/// Runs `source` as `main.swift` in script mode on a large stack.
pub(super) fn eval_with(source: &str, config: Config) -> Evaluation {
    let source = source.to_owned();
    crate::on_large_stack(move || run_script("main.swift", &source, config)).unwrap_or_else(|| {
        Evaluation {
            tree: String::new(),
            output: "<evaluation thread panicked>".to_owned(),
            diagnostics: Vec::new(),
            steps: 0,
        }
    })
}

/// Runs `source` with the default configuration.
pub(super) fn eval(source: &str) -> Evaluation {
    eval_with(source, Config::default())
}

/// Diagnostics as `code: message` lines, for assertion messages.
pub(super) fn diag_lines(e: &Evaluation) -> String {
    e.diagnostics
        .iter()
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Asserts that `source` prints `expected` (trailing newlines ignored) without diagnostics.
#[track_caller]
pub(super) fn check(source: &str, expected: &str) {
    let e = eval(source);
    assert_eq!(
        e.output.trim_end_matches('\n'),
        expected,
        "\n--- source ---\n{source}\n--- diagnostics ---\n{}",
        diag_lines(&e)
    );
    assert!(
        e.diagnostics.is_empty(),
        "unexpected diagnostics:\n{}\n--- source ---\n{source}",
        diag_lines(&e)
    );
}

/// Asserts that `source` reports at least one diagnostic with each code of `codes`, and prints
/// `expected` (the output up to the fault).
#[track_caller]
pub(super) fn expect_codes(source: &str, expected: &str, codes: &[&str]) {
    let e = eval(source);
    assert_eq!(
        e.output.trim_end_matches('\n'),
        expected,
        "\n--- source ---\n{source}\n--- diagnostics ---\n{}",
        diag_lines(&e)
    );
    for code in codes {
        assert!(
            e.diagnostics.iter().any(|d| d.code == *code),
            "expected a `{code}` diagnostic, got:\n{}\n--- source ---\n{source}",
            diag_lines(&e)
        );
    }
}

/// One `#[test]` per case: `name: "swift source" => "expected output";`.
macro_rules! script_tests {
    ($($name:ident : $src:expr => $out:expr ;)*) => {
        $(
            #[test]
            fn $name() {
                $crate::tests::check($src, $out);
            }
        )*
    };
}
pub(super) use script_tests;

#[test]
fn hello() {
    check("print(\"Hello\", 1 + 2)", "Hello 3");
}
