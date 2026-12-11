//! Parse + lower any input; every front-end invariant must hold (no panic, valid spans and
//! diagnostic ranges, printable AST, edits equal a fresh parse).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let source = String::from_utf8_lossy(data);
    if let Err(why) = swiftpeek_syntax::check::check_source(&source) {
        panic!("{why}");
    }
    // Use the first bytes to pick an edit for the edit-history invariant.
    if let [a, b, len, ..] = data {
        let cut = usize::from(u16::from_le_bytes([*a, *b]));
        if let Err(why) = swiftpeek_syntax::check::check_incremental(&source, cut, usize::from(*len)) {
            panic!("{why}");
        }
    }
});
