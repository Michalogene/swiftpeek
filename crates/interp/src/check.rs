//! Evaluation invariants shared by the fuzzers (`cargo xtask fuzz`, `fuzz/fuzz_targets/eval.rs`)
//! and the tests: evaluating any source, as a script and through each of its previews, never
//! panics, stays within its limits, reports diagnostics inside the file, and gives the same
//! result twice.

use swiftpeek_index::ProjectIndex;

use crate::{Config, Evaluation, Limits};

/// Previews evaluated per input.
const MAX_PREVIEWS: usize = 3;

/// A configuration with small limits, so that one input stays fast.
#[must_use]
pub fn fuzz_config() -> Config {
    Config {
        limits: Limits {
            fuel: 200_000,
            max_elements: 1 << 16,
            max_string: 1 << 20,
            ..Limits::default()
        },
        ..Config::default()
    }
}

/// Evaluates `source` as `main.swift` (script mode, then each preview); `Err` describes the
/// first broken invariant. Panics are not caught here: call it under `catch_unwind` (the
/// fuzzers do) on a thread with [`swiftpeek_syntax::FRONTEND_STACK_SIZE`] bytes of stack.
///
/// With `twice`, every evaluation runs a second time and must give identical results.
///
/// # Errors
/// A description of the broken invariant.
pub fn check_eval(source: &str, twice: bool) -> Result<(), String> {
    let config = fuzz_config();
    let script = crate::run_script("main.swift", source, config.clone());
    check_evaluation("script", source, &script, &config)?;
    if twice {
        let again = crate::run_script("main.swift", source, config.clone());
        if again != script {
            return Err("script mode: two evaluations differ".to_owned());
        }
    }
    let mut index = ProjectIndex::new("in-memory");
    index.set_file("main.swift", source);
    let count = index.previews_in("main.swift").count().min(MAX_PREVIEWS);
    for n in 0..count {
        let Some(e) = crate::evaluate_preview(&index, "main.swift", n, config.clone()) else {
            return Err(format!("preview {n} was listed but not evaluated"));
        };
        check_evaluation(&format!("preview {n}"), source, &e, &config)?;
        if twice
            && crate::evaluate_preview(&index, "main.swift", n, config.clone()).as_ref() != Some(&e)
        {
            return Err(format!("preview {n}: two evaluations differ"));
        }
    }
    Ok(())
}

fn check_evaluation(
    what: &str,
    source: &str,
    e: &Evaluation,
    config: &Config,
) -> Result<(), String> {
    // Each entry point gets `fuel` steps; a script is one entry point, a preview renders lazily
    // stored closures (rows, modifiers' content) as further entry points.
    let entry_points = if what == "script" {
        1
    } else {
        1 + e.tree.lines().count() as u64
    };
    let budget = config
        .limits
        .fuel
        .saturating_mul(entry_points)
        .saturating_add(1_000);
    if e.steps > budget {
        return Err(format!(
            "{what}: {} steps exceed the budget {budget}",
            e.steps
        ));
    }
    let lines = u32::try_from(source.lines().count() + 1).unwrap_or(u32::MAX);
    for d in &e.diagnostics {
        if !d.code.starts_with("runtime.") {
            return Err(format!("{what}: unexpected diagnostic code {}", d.code));
        }
        if let Some(r) = d.range
            && d.file == "main.swift"
            && (r.start > r.end || r.end.line > lines || r.start.line == 0)
        {
            return Err(format!(
                "{what}: diagnostic range {r:?} outside the file ({lines} lines): {d}"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::check_eval;

    #[test]
    fn fixtures_and_hostile_inputs_pass_the_invariants() {
        let inputs = [
            "print(1)",
            "while true { }",
            "func f() -> Int { f() }\nprint(f())",
            "var s = \"x\"\nfor _ in 0..<64 { s += s }",
            "import SwiftUI\n#Preview { ForEach(0..<100000) { Text(\"\\($0)\") } }",
            "import SwiftUI\nstruct V: View { var body: some View { V() } }\n#Preview { V() }",
            "import SwiftUI\n#Preview { Text(\"a\").padding(-1).frame(width: .nan) }",
            include_str!("../../../fixtures/corpus/19_swift_language/LanguageFeaturesView.swift"),
            include_str!("../../../fixtures/corpus/18_half_typed/HalfTypedView.swift"),
        ];
        for input in inputs {
            let source = input.to_owned();
            let r = crate::on_large_stack(move || check_eval(&source, true));
            assert_eq!(r, Some(Ok(())), "input:\n{input}");
        }
    }
}
