//! Plan the SwiftPeek MCP entry in any agent configuration text (first byte: JSON or TOML and
//! the entry); `swiftpeek_agentconf::check` invariants must hold (no panic, idempotent writes,
//! the entry reads back, JSON outside the entry untouched).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Err(why) = swiftpeek_agentconf::check::check_bytes(data) {
        panic!("{why}");
    }
});
