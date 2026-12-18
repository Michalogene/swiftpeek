#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use swiftpeek_protocol::{Command, Png};

use super::*;

/// A backend that echoes the command and returns one tiny image for screenshots.
fn fake(req: Request) -> Outcome {
    match req.command {
        Command::Screenshot { .. } => {
            let mut o = Outcome::ok("shot", json!({ "generation": 1 }));
            o.images.push(Png {
                label: "light".into(),
                bytes: b"\x89PNG".to_vec(),
            });
            o
        }
        Command::Tap { target, .. } => Outcome::error(
            "target.not-found",
            format!("Nothing matches {}.", target.describe()),
            json!({}),
        ),
        other => Outcome::ok(format!("{other:?}"), json!({ "ok": true })),
    }
}

fn server() -> Server<fn(Request) -> Outcome> {
    Server::new(fake as fn(Request) -> Outcome, "0.0.1")
}

fn ask(s: &mut Server<fn(Request) -> Outcome>, msg: Json) -> Json {
    serde_json::from_str(&s.handle_line(&msg.to_string()).unwrap()).unwrap()
}

#[test]
fn legacy_handshake_negotiates() {
    let mut s = server();
    let r = ask(
        &mut s,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}}),
    );
    assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(r["result"]["serverInfo"]["name"], "swiftpeek");
    assert!(r["result"]["capabilities"]["tools"].is_object());
    assert!(r["result"].get("resultType").is_none());
    assert_eq!(s.negotiated(), Some("2025-06-18"));
    // Unknown version: the latest handshake-era one.
    let r = ask(
        &mut s,
        json!({"jsonrpc": "2.0", "id": 2, "method": "initialize", "params": {"protocolVersion": "1999-01-01"}}),
    );
    assert_eq!(r["result"]["protocolVersion"], LEGACY_VERSIONS[0]);
    assert!(
        s.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .is_none()
    );
    let r = ask(
        &mut s,
        json!({"jsonrpc": "2.0", "id": "p", "method": "ping"}),
    );
    assert_eq!(r["id"], "p");
    assert_eq!(r["result"], json!({}));
}

#[test]
fn modern_requests_carry_their_version() {
    let mut s = server();
    let meta = json!({ "io.modelcontextprotocol/protocolVersion": MODERN_VERSION });
    let r = ask(
        &mut s,
        json!({"jsonrpc": "2.0", "id": 1, "method": "server/discover", "params": {"_meta": meta}}),
    );
    assert_eq!(r["result"]["resultType"], "complete");
    assert_eq!(r["result"]["supportedVersions"][0], MODERN_VERSION);
    assert_eq!(
        r["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "swiftpeek"
    );
    let r = ask(
        &mut s,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {"_meta": meta}}),
    );
    assert_eq!(r["result"]["resultType"], "complete");
    assert_eq!(r["result"]["cacheScope"], "public");
    assert_eq!(r["result"]["tools"].as_array().unwrap().len(), 15);
    let r = ask(
        &mut s,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": {"_meta": {"io.modelcontextprotocol/protocolVersion": "1900-01-01"}}}),
    );
    assert_eq!(r["error"]["code"], -32022);
    assert_eq!(r["error"]["data"]["requested"], "1900-01-01");
    assert_eq!(r["error"]["data"]["supported"][0], MODERN_VERSION);
}

#[test]
fn tool_calls() {
    let mut s = server();
    let r = ask(
        &mut s,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "screenshot", "arguments": {}}}),
    );
    let content = r["result"]["content"].as_array().unwrap();
    assert_eq!(content[0]["type"], "text");
    assert!(content[0]["text"].as_str().unwrap().starts_with("shot\n{"));
    assert_eq!(content[1]["type"], "image");
    assert_eq!(content[1]["mimeType"], "image/png");
    assert_eq!(content[1]["data"], "iVBORw==");
    assert_eq!(r["result"]["isError"], false);
    assert_eq!(r["result"]["structuredContent"]["generation"], 1);
    // Execution errors are tool results with isError.
    let r = ask(
        &mut s,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "tap", "arguments": {"target": {"id": "x"}}}}),
    );
    assert_eq!(r["result"]["isError"], true);
    assert_eq!(
        r["result"]["structuredContent"]["error"]["code"],
        "target.not-found"
    );
    // Bad arguments too (the model can correct them).
    let r = ask(
        &mut s,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "tap", "arguments": {"tgt": 1}}}),
    );
    assert_eq!(r["result"]["isError"], true);
    assert_eq!(
        r["result"]["structuredContent"]["error"]["code"],
        "arguments.invalid"
    );
    // An unknown tool is a protocol error.
    let r = ask(
        &mut s,
        json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "fly"}}),
    );
    assert_eq!(r["error"]["code"], -32602);
    let r = ask(
        &mut s,
        json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call"}),
    );
    assert_eq!(r["error"]["code"], -32602);
}

#[test]
fn malformed_input_never_breaks_the_server() {
    let mut s = server();
    for bad in [
        "{",
        "[]",
        "42",
        "\"x\"",
        "null",
        r#"{"id": {}, "method": "ping"}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"ping","params":[1]}"#,
        r#"{"jsonrpc":"2.0","id":1}"#,
    ] {
        let out = s.handle_line(bad).unwrap();
        let v: Json = serde_json::from_str(&out).unwrap();
        assert!(v["error"]["code"].as_i64().unwrap() < 0, "{bad} → {out}");
    }
    // Client responses and notifications get no answer.
    assert!(
        s.handle_line(r#"{"jsonrpc":"2.0","id":9,"result":{}}"#)
            .is_none()
    );
    assert!(
        s.handle_line(
            r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}"#
        )
        .is_none()
    );
    assert!(s.handle_line("   ").is_none());
    let r = ask(
        &mut s,
        json!({"jsonrpc": "2.0", "id": 1, "method": "resources/list"}),
    );
    assert_eq!(r["error"]["code"], -32601);
    // A batch.
    let out = s
        .handle_line(r#"[{"jsonrpc":"2.0","id":1,"method":"ping"},{"jsonrpc":"2.0","method":"notifications/initialized"}]"#)
        .unwrap();
    let v: Json = serde_json::from_str(&out).unwrap();
    assert_eq!(v.as_array().unwrap().len(), 1);
}

#[test]
fn serve_reads_lines_until_eof() {
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#,
        "\r\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n\n",
        "\u{fffd}garbage\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"capabilities","arguments":{}}}"#
    );
    let mut out = Vec::new();
    serve(
        input.as_bytes(),
        &mut out,
        fake as fn(Request) -> Outcome,
        "0.0.1",
    )
    .unwrap();
    let text = String::from_utf8(out).unwrap();
    let lines: Vec<Json> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["id"], 1);
    assert_eq!(lines[1]["error"]["code"], -32700);
    assert_eq!(lines[2]["id"], 2);
    assert!(text.ends_with('\n'));
    // Invalid UTF-8 and over-long lines are rejected, not fatal.
    let mut long = vec![b'x'; MAX_MESSAGE + 10];
    long.push(b'\n');
    long.extend_from_slice(b"\xff\xfe\n");
    long.extend_from_slice(br#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#);
    let mut out = Vec::new();
    serve(&long[..], &mut out, fake as fn(Request) -> Outcome, "0.0.1").unwrap();
    let text = String::from_utf8(out).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "{text}");
    assert!(lines[0].contains("too large"));
    assert!(lines[1].contains("UTF-8"));
    assert!(lines[2].contains("\"id\":3"));
}

/// Seeded mutations of valid messages (byte flips, truncations, JSON tokens spliced in) never
/// panic and always get a JSON answer or none.
#[test]
fn mutated_messages_never_panic() {
    let seeds = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{}}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"tap","arguments":{"target":{"point":{"x":10,"y":20}},"screenshot":true}}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"type_text","arguments":{"target":"e4","text":"hi","replace":true}}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"get_ui_tree","arguments":{"include":["frames","source"],"depth":3,"root":{"role":"button","name":"Add"}}}}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"scroll","arguments":{"direction":"down","amount":120,"to":{"text":"Row 9"}}}}"#,
        r#"{"jsonrpc":"2.0","id":6,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}}}"#,
        r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"open_preview","arguments":{"path":"A.swift","preview":"Dark","view":"ContentView"}}}"#,
    ];
    let tokens: [&str; 14] = [
        "null",
        "true",
        "{}",
        "[]",
        "\"\"",
        "-1",
        "1e400",
        "\"e0\"",
        ",",
        ":",
        "}",
        "]",
        "\\u0000",
        "\u{1F600}",
    ];
    let mut s = server();
    let mut state: u64 = 0x5eed;
    let mut next = |n: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(state >> 33).unwrap_or(0) % n.max(1)
    };
    for _ in 0..4000 {
        let mut msg = seeds[next(seeds.len())].as_bytes().to_vec();
        for _ in 0..=next(3) {
            let at = next(msg.len() + 1);
            match next(4) {
                0 => {
                    if let Some(b) = msg.get_mut(at) {
                        *b = u8::try_from(next(128)).unwrap_or(b' ');
                    }
                }
                1 => msg.truncate(at),
                2 => {
                    let t = tokens[next(tokens.len())].as_bytes();
                    msg.splice(at..at, t.iter().copied());
                }
                _ => {
                    let end = (at + next(8)).min(msg.len());
                    msg.drain(at..end);
                }
            }
        }
        let line = String::from_utf8_lossy(&msg);
        if let Some(out) = s.handle_line(&line) {
            let v: Json = serde_json::from_str(&out).unwrap();
            assert!(v.is_object() || v.is_array(), "{out}");
        }
    }
}
