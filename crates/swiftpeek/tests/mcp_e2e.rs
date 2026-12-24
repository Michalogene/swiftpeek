//! End-to-end MCP tests: spawn `swiftpeek mcp --headless` and play scripted JSON-RPC
//! sessions over its stdin / stdout (ARCHITECTURE §6.4). The two v0.1 acceptance scenarios
//! (`docs/ROADMAP.md`) are encoded here, step by step as `fixtures/acceptance/*/EXPECTED.md`
//! describes them.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value as Json, json};

fn fixture(rel: &str) -> String {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(rel)
        .to_string_lossy()
        .into_owned()
}

/// A running `swiftpeek mcp --headless`.
struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Client {
    fn start() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_swiftpeek"))
            .args(["mcp", "--headless"])
            .env("SWIFTPEEK_SYSTEM_FONTS", "0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            stdin,
            stdout,
            next_id: 0,
        }
    }

    /// A client after the 2025-11-25 handshake.
    fn initialized() -> Self {
        let mut c = Self::start();
        let r = c.request(
            "initialize",
            json!({
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": { "name": "swiftpeek-e2e", "version": "1" }
            }),
        );
        assert_eq!(r["result"]["protocolVersion"], "2025-11-25");
        c.notify("notifications/initialized");
        c
    }

    fn send(&mut self, msg: &Json) {
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{msg}").unwrap();
        stdin.flush().unwrap();
    }

    fn read(&mut self) -> Json {
        let mut line = String::new();
        let n = self.stdout.read_line(&mut line).unwrap();
        assert!(n > 0, "the server closed its stdout");
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("not JSON on stdout ({e}): {line}"))
    }

    fn notify(&mut self, method: &str) {
        self.send(&json!({ "jsonrpc": "2.0", "method": method }));
    }

    fn request(&mut self, method: &str, params: Json) -> Json {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        let r = self.read();
        assert_eq!(r["id"], id, "{r}");
        r
    }

    /// Calls a tool; returns its result (content, structuredContent, isError).
    fn tool(&mut self, name: &str, args: Json) -> Json {
        let r = self.request("tools/call", json!({ "name": name, "arguments": args }));
        assert!(r.get("error").is_none(), "{name}: {r}");
        r["result"].clone()
    }

    /// Calls a tool that must succeed; returns its structured content.
    fn ok(&mut self, name: &str, args: Json) -> Json {
        let r = self.tool(name, args.clone());
        assert_eq!(
            r["isError"], false,
            "{name} {args}: {}",
            r["content"][0]["text"]
        );
        assert!(r["content"][0]["text"].as_str().is_some());
        r["structuredContent"].clone()
    }

    /// The elements of the UI tree, depth first.
    fn elements(&mut self) -> Vec<Json> {
        let tree = self.ok("get_ui_tree", json!({}));
        flatten(&tree["elements"])
    }

    fn element(&mut self, f: impl Fn(&Json) -> bool) -> Option<Json> {
        self.elements().into_iter().find(|e| f(e))
    }

    fn by_id(&mut self, id: &str) -> Json {
        self.element(|e| e["id"] == id)
            .unwrap_or_else(|| panic!("no element #{id}"))
    }

    fn rows(&mut self) -> Vec<String> {
        self.elements()
            .into_iter()
            .filter(|e| e["role"] == "link")
            .map(|e| e["label"].as_str().unwrap().to_owned())
            .collect()
    }

    fn shows(&mut self, label: &str) -> bool {
        self.element(|e| e["label"] == label).is_some()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // Closing stdin ends the server.
        self.stdin = None;
        let _ = self.child.wait();
    }
}

fn flatten(elements: &Json) -> Vec<Json> {
    let mut out = Vec::new();
    let mut stack: Vec<Json> = elements
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .rev()
        .collect();
    while let Some(e) = stack.pop() {
        if let Some(kids) = e["children"].as_array() {
            stack.extend(kids.iter().rev().cloned());
        }
        out.push(e);
    }
    out
}

/// The images of a tool result.
fn images(result: &Json) -> Vec<String> {
    result["content"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["type"] == "image")
        .map(|c| {
            assert_eq!(c["mimeType"], "image/png");
            c["data"].as_str().unwrap().to_owned()
        })
        .collect()
}

fn no_warnings(c: &mut Client) {
    let d = c.ok("get_diagnostics", json!({ "severity": "warning" }));
    assert_eq!(d["diagnostics"], json!([]), "{d}");
}

/// Acceptance scenario 1, through MCP (`fixtures/acceptance/01_two_screen_app/EXPECTED.md`).
fn scenario_1(appearance: &str) {
    let root = fixture("acceptance/01_two_screen_app");
    let mut c = Client::initialized();
    let tools = c.request("tools/list", json!({}));
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 15);

    let open = c.ok(
        "open_preview",
        json!({ "path": format!("{root}/ContentView.swift"), "root": root }),
    );
    assert_eq!(open["title"], "Tasks");
    assert_eq!(open["previews"][0]["name"], "Preview");
    if appearance == "dark" {
        let env = c.ok("set_environment", json!({ "appearance": "dark" }));
        assert_eq!(env["appearance"], "dark");
    }
    no_warnings(&mut c);

    // Initial look.
    let shot = c.tool("screenshot", json!({ "appearance": "both" }));
    let pngs = images(&shot);
    assert_eq!(pngs.len(), 2);
    assert!(pngs.iter().all(|p| p.starts_with("iVBORw0KGgo")));
    assert_ne!(pngs[0], pngs[1]);
    assert!(c.shows("Tasks") && c.shows("NEW TASK") && c.shows("TASKS (2)"));
    assert_eq!(c.rows(), ["Buy milk", "Call Alice"]);
    assert_eq!(c.by_id("addButton")["enabled"], false);
    assert_eq!(c.by_id("titleField")["label"], "Title");

    // 1. Typing enables Add.
    let out = c.ok(
        "type_text",
        json!({ "target": { "id": "titleField" }, "text": "Walk the dog" }),
    );
    assert_eq!(out["reacted"], true);
    let changed = out["diff"]["changed"].as_array().unwrap();
    assert!(
        changed
            .iter()
            .any(|ch| ch["id"] == "addButton" && ch["enabled"]["to"] == true),
        "{out}"
    );
    let field = c.by_id("titleField");
    assert_eq!(field["value"], "Walk the dog");
    assert_eq!(field["focused"], true);

    // 2. Add appends a row, clears the field and disables Add again.
    let out = c.ok("tap", json!({ "target": { "id": "addButton" } }));
    assert_eq!(out["target"]["label"], "Add");
    assert!(
        out["diff"]["added"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["role"] == "link" && a["label"] == "Walk the dog"),
        "{out}"
    );
    assert_eq!(c.rows(), ["Buy milk", "Call Alice", "Walk the dog"]);
    assert!(c.shows("TASKS (3)"));
    assert_eq!(c.by_id("titleField")["value"], "");
    assert_eq!(c.by_id("addButton")["enabled"], false);

    // 3. Spaces only: Add stays disabled, submitting adds nothing.
    c.ok(
        "type_text",
        json!({ "target": { "id": "titleField" }, "text": "  " }),
    );
    assert_eq!(c.by_id("addButton")["enabled"], false);
    let out = c.ok("tap", json!({ "target": { "id": "addButton" } }));
    assert_eq!(out["reacted"], false, "a disabled button does not react");
    let gen_before = out["generation"].clone();
    let out = c.ok("press_key", json!({ "key": "return" }));
    assert_eq!(out["reacted"], true);
    assert_eq!(c.rows().len(), 3);
    c.ok(
        "type_text",
        json!({ "target": { "id": "titleField" }, "text": "", "replace": true }),
    );
    c.ok("press_key", json!({ "key": "escape" }));
    let tree = c.ok("get_ui_tree", json!({}));
    assert!(tree.get("focused").is_none(), "{tree}");
    assert!(tree["generation"].as_u64() >= gen_before.as_u64());

    // 4. Opening the new task pushes the detail screen.
    let out = c.ok(
        "tap",
        json!({ "target": { "text": "Walk the dog" }, "screenshot": true }),
    );
    assert_eq!(out["diff"]["title"]["to"], "Detail");
    assert_eq!(out["title"], "Detail");
    assert_eq!(c.by_id("detailTitle")["label"], "Walk the dog");
    let tree = c.ok("get_ui_tree", json!({}));
    assert_eq!(tree["navigation"][0]["depth"], 1);
    assert_eq!(tree["navigation"][0]["back"], "Tasks");
    assert_eq!(c.by_id("doneToggle")["value"], "off");
    assert_eq!(c.by_id("statusLabel")["label"], "In progress");
    assert_eq!(c.by_id("likesLabel")["label"], "0 likes");
    assert!(!c.shows("TASKS (3)"), "the list is covered");
    no_warnings(&mut c);

    // 5. Likes.
    let out = c.ok("tap", json!({ "target": { "id": "likeButton" } }));
    assert!(
        out["diff"]["changed"]
            .as_array()
            .unwrap()
            .iter()
            .any(|ch| ch["id"] == "likesLabel" && ch["label"]["to"] == "1 like"),
        "{out}"
    );
    c.ok("tap", json!({ "target": { "id": "likeButton" } }));
    assert_eq!(c.by_id("likesLabel")["label"], "2 likes");

    // 6. Done.
    c.ok("tap", json!({ "target": { "id": "doneToggle" } }));
    assert_eq!(c.by_id("doneToggle")["value"], "on");
    assert_eq!(c.by_id("statusLabel")["label"], "Completed");

    // 9. Light and dark frames at any step, state kept.
    let shot = c.tool("screenshot", json!({ "appearance": "both", "scale": 1 }));
    assert_eq!(images(&shot).len(), 2);
    assert_eq!(c.by_id("likesLabel")["label"], "2 likes");
    assert_eq!(shot["structuredContent"]["appearance"], appearance);

    // 7. Back to the list, its state intact.
    let out = c.ok("navigate_back", json!({}));
    assert_eq!(out["diff"]["title"]["to"], "Tasks");
    assert_eq!(c.rows(), ["Buy milk", "Call Alice", "Walk the dog"]);
    assert_eq!(c.by_id("titleField")["value"], "");
    assert!(c.element(|e| e["id"] == "detailTitle").is_none());

    // 8. Reopening shows a fresh detail.
    c.ok(
        "tap",
        json!({ "target": { "role": "link", "name": "Walk the dog" } }),
    );
    assert_eq!(c.by_id("likesLabel")["label"], "0 likes");
    assert_eq!(c.by_id("doneToggle")["value"], "off");

    // The back button pops too.
    let back = c
        .element(|e| e["role"] == "button" && e["value"] == "back")
        .unwrap();
    assert_eq!(back["label"], "Tasks");
    c.ok("tap", json!({ "target": back["ref"] }));
    assert!(c.element(|e| e["id"] == "detailTitle").is_none());
    no_warnings(&mut c);
}

#[test]
fn acceptance_01_light_over_mcp() {
    scenario_1("light");
}

#[test]
fn acceptance_01_dark_over_mcp() {
    scenario_1("dark");
}

/// Acceptance scenario 2 (`fixtures/acceptance/02_unsupported_apis/EXPECTED.md`): unsupported
/// modules and a missing asset degrade to placeholders with structured warnings; the screen
/// stays interactive.
#[test]
fn acceptance_02_over_mcp() {
    let root = fixture("acceptance/02_unsupported_apis");
    let mut c = Client::initialized();
    let open = c.ok(
        "open_preview",
        json!({ "path": format!("{root}/StoreView.swift"), "root": root }),
    );
    assert_eq!(open["diagnostics"]["error"], 0, "{open}");
    // `Map` and a missing image; coordinates and regions are values since Stage 20a.
    assert_eq!(open["diagnostics"]["warning"], 2, "{open}");

    // Renders in both appearances.
    let shot = c.tool("screenshot", json!({ "appearance": "both" }));
    assert_eq!(images(&shot).len(), 2);

    // Placeholders for the map and the missing asset; the rest is real.
    let els = c.elements();
    let placeholders: Vec<&Json> = els.iter().filter(|e| e["role"] == "placeholder").collect();
    assert_eq!(placeholders.len(), 2, "{els:?}");
    assert!(
        placeholders.iter().any(|p| p["label"] == "Map"),
        "{placeholders:?}"
    );
    let map = placeholders.iter().find(|p| p["label"] == "Map").unwrap();
    assert_eq!(map["frame"][3], 220);
    assert!(c.shows("Corner Café"));
    assert!(c.shows("12 Harbour Street, Portsmouth"));

    // Structured warnings with their source ranges.
    let d = c.ok("get_diagnostics", json!({}));
    let list = d["diagnostics"].as_array().unwrap();
    let at = |code: &str, line: u64| {
        list.iter()
            .find(|x| x["code"] == code && x["range"]["start"]["line"] == line)
            .unwrap_or_else(|| panic!("no {code} at line {line}: {d}"))
    };
    // UIKit is partial since Stage 19b (ADR-0033), MapKit since 20a: notes, not warnings.
    assert_eq!(at("import.partial", 2)["severity"], "info");
    assert_eq!(at("import.partial", 3)["severity"], "info");
    for (code, line) in [("runtime.stubbed", 35), ("asset.missing", 24)] {
        let x = at(code, line);
        assert_eq!(x["severity"], "warning", "{x}");
        assert_eq!(x["file"], "StoreView.swift");
    }
    assert!(
        at("runtime.stubbed", 35)["message"]
            .as_str()
            .unwrap()
            .contains("Map")
    );
    let asset = at("asset.missing", 24);
    assert!(asset["message"].as_str().unwrap().contains("storefront"));
    // The diagnostic points at the placeholder element of the image.
    let image = asset["element"].as_str().unwrap();
    let tree = c.ok(
        "get_ui_tree",
        json!({ "root": image, "include": ["source"] }),
    );
    assert_eq!(tree["elements"][0]["source"], "StoreView.swift:24:17");
    assert_eq!(d["counts"]["error"], 0);
    assert!(list.iter().all(|x| x["category"] != "syntax"));

    // Still interactive.
    let out = c.ok("tap", json!({ "target": { "id": "favoriteButton" } }));
    assert_eq!(out["reacted"], true);
    assert_eq!(c.by_id("favoritesLabel")["label"], "Favorited 1 times");
    let out = c.ok(
        "tap",
        json!({ "target": { "id": "copyButton" }, "screenshot": true }),
    );
    assert_eq!(c.by_id("copyButton")["label"], "Copied");
    assert_eq!(out["diff"]["changed"][0]["label"]["to"], "Copied");
    let errors = c.ok("get_diagnostics", json!({ "severity": "error" }));
    assert_eq!(errors["diagnostics"], json!([]));
    // The pasteboard and the haptics run: nothing new is reported on line 45 or 57.
    for x in c.ok("get_diagnostics", json!({}))["diagnostics"]
        .as_array()
        .unwrap()
    {
        assert_ne!(x["severity"], "error", "{x}");
        let line = x["range"]["start"]["line"].as_u64();
        assert!(!matches!(line, Some(45 | 57)), "{x}");
    }
}

/// The stateless 2026-07-28 revision: no handshake, the version in `_meta`.
#[test]
fn modern_protocol_without_handshake() {
    let root = fixture("acceptance/01_two_screen_app");
    let mut c = Client::start();
    let meta = json!({ "io.modelcontextprotocol/protocolVersion": "2026-07-28" });
    let r = c.request("server/discover", json!({ "_meta": meta }));
    assert_eq!(r["result"]["resultType"], "complete");
    assert!(
        r["result"]["supportedVersions"]
            .as_array()
            .unwrap()
            .contains(&json!("2026-07-28"))
    );
    let r = c.request(
        "tools/call",
        json!({
            "_meta": meta,
            "name": "open_preview",
            "arguments": { "path": format!("{root}/DetailView.swift"), "root": root, "screenshot": true }
        }),
    );
    assert_eq!(r["result"]["resultType"], "complete");
    assert_eq!(r["result"]["isError"], false);
    assert_eq!(images(&r["result"]).len(), 1);
    let r = c.request(
        "tools/list",
        json!({ "_meta": { "io.modelcontextprotocol/protocolVersion": "2030-01-01" } }),
    );
    assert_eq!(r["error"]["code"], -32022);
}

/// Errors are structured and the server keeps serving after them.
#[test]
fn errors_are_structured_and_survivable() {
    let mut c = Client::initialized();
    let r = c.tool("tap", json!({ "target": "e1" }));
    assert_eq!(r["isError"], true);
    assert_eq!(r["structuredContent"]["error"]["code"], "preview.none");
    let r = c.tool("open_preview", json!({ "path": "does/not/exist.swift" }));
    assert_eq!(r["structuredContent"]["error"]["code"], "file.not-found");
    let r = c.tool("scroll", json!({}));
    assert_eq!(r["structuredContent"]["error"]["code"], "arguments.invalid");
    let r = c.request("tools/call", json!({ "name": "teleport" }));
    assert_eq!(r["error"]["code"], -32602);
    // Garbage on stdin gets a parse error, then the server goes on.
    c.send(&json!("not a request"));
    let r = c.read();
    assert_eq!(r["error"]["code"], -32600);
    let caps = c.ok("capabilities", json!({}));
    assert_eq!(caps["devices"][0]["id"], "iphone-16-pro");
}

/// Scrolling a long list brings a row into view.
#[test]
fn scroll_to_an_element() {
    let dir = std::env::temp_dir().join(format!("swiftpeek-e2e-scroll-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("LongList.swift");
    std::fs::write(
        &file,
        r#"import SwiftUI

struct LongList: View {
    var body: some View {
        NavigationStack {
            List(0..<40, id: \.self) { i in
                Text("Row \(i)")
            }
            .navigationTitle("Rows")
        }
    }
}

#Preview { LongList() }
"#,
    )
    .unwrap();
    let mut c = Client::initialized();
    c.ok(
        "open_preview",
        json!({ "path": file.to_string_lossy(), "root": dir.to_string_lossy() }),
    );
    assert!(c.shows("Row 0"));
    let screen_bottom = 874.0;
    let last = c.element(|e| e["label"] == "Row 39").unwrap();
    assert!(last["frame"][1].as_f64().unwrap() > screen_bottom, "{last}");
    let out = c.ok("scroll", json!({ "to": { "text": "Row 39" } }));
    assert_eq!(out["reacted"], true, "{out}");
    let moved = c.element(|e| e["label"] == "Row 39").unwrap();
    let f = &moved["frame"];
    assert_eq!(moved["ref"], last["ref"], "refs are stable while scrolling");
    assert!(
        f[1].as_f64().unwrap() + f[3].as_f64().unwrap() <= screen_bottom,
        "{moved}"
    );
    let row0 = c.element(|e| e["label"] == "Row 0").unwrap();
    assert!(row0["frame"][1].as_f64().unwrap() < 0.0, "{row0}");
    let up = c.ok("scroll", json!({ "direction": "up", "amount": 100000 }));
    assert_eq!(up["reacted"], true);
    let row0 = c.element(|e| e["label"] == "Row 0").unwrap();
    assert!(row0["frame"][1].as_f64().unwrap() > 100.0, "{row0}");
    let again = c.ok("scroll", json!({ "direction": "up" }));
    assert_eq!(again["reacted"], false, "already at the top");
    drop(c);
    let _ = std::fs::remove_dir_all(&dir);
}
