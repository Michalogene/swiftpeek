//! Evaluate any input as a script and through its previews; every evaluation invariant must
//! hold (no panic, bounded steps, diagnostics inside the file, determinism).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let source = String::from_utf8_lossy(data).into_owned();
    // libFuzzer's main thread has a small stack: evaluate on a front-end-sized thread.
    let result = std::thread::Builder::new()
        .stack_size(swiftpeek_syntax::FRONTEND_STACK_SIZE)
        .spawn(move || swiftpeek_interp::check::check_eval(&source, data_len_is_odd(&source)))
        .expect("spawn")
        .join();
    match result {
        Ok(Ok(())) => {}
        Ok(Err(why)) => panic!("{why}"),
        Err(payload) => std::panic::resume_unwind(payload),
    }
});

/// Determinism is checked on half of the inputs (it doubles the cost).
fn data_len_is_odd(source: &str) -> bool {
    source.len() % 2 == 1
}
