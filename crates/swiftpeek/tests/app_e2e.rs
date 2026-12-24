//! End-to-end tests of the window app through its IPC (ROADMAP Stage 8: "e2e via bridge"):
//! `swiftpeek mcp` launches the app (hidden window, an instance of its own per test), agents
//! drive it over the named pipe, the file watcher hot-reloads an edited file keeping its view
//! state, a second `swiftpeek <file>` hands the file over, and `swiftpeek quit` closes it.

#![cfg(windows)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value as Json, json};

fn fixture(rel: &str) -> String {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(rel)
        .to_string_lossy()
        .into_owned()
}

/// `swiftpeek` with the test's instance and a hidden window.
fn swiftpeek(instance: &str) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_swiftpeek"));
    c.env("SWIFTPEEK_INSTANCE", instance)
        .env("SWIFTPEEK_HIDDEN", "1")
        .env("SWIFTPEEK_SYSTEM_FONTS", "0");
    c
}

/// Closes the test's app when the test ends (even on failure).
struct App(String);

impl App {
    fn new(test: &str) -> Self {
        Self(format!("e2e-{}-{test}", std::process::id()))
    }

    fn running(&self) -> bool {
        let out = swiftpeek(&self.0).arg("quit").output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        // `quit` closed it: it was running. Start it again is the caller's business.
        text.contains("Closing")
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = swiftpeek(&self.0).arg("quit").output();
    }
}

/// A running `swiftpeek mcp` bridge.
struct Bridge {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Bridge {
    fn start(app: &App) -> Self {
        let mut child = swiftpeek(&app.0)
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut b = Self {
            child,
            stdin,
            stdout,
            next_id: 0,
        };
        let r = b.request(
            "initialize",
            json!({ "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "app-e2e", "version": "1" } }),
        );
        assert_eq!(r["result"]["protocolVersion"], "2025-11-25");
        b
    }

    fn request(&mut self, method: &str, params: Json) -> Json {
        self.next_id += 1;
        let id = self.next_id;
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            "{}",
            json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
        )
        .unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        assert!(
            self.stdout.read_line(&mut line).unwrap() > 0,
            "bridge closed"
        );
        let r: Json = serde_json::from_str(&line).unwrap();
        assert_eq!(r["id"], id, "{r}");
        r
    }

    fn tool(&mut self, name: &str, args: Json) -> Json {
        let r = self.request("tools/call", json!({ "name": name, "arguments": args }));
        r["result"].clone()
    }

    fn ok(&mut self, name: &str, args: Json) -> Json {
        let r = self.tool(name, args.clone());
        assert_eq!(
            r["isError"], false,
            "{name} {args}: {}",
            r["content"][0]["text"]
        );
        r["structuredContent"].clone()
    }

    fn labels(&mut self) -> Vec<String> {
        self.labels_in(json!({}))
    }

    /// Labels of the UI tree of `args` (`{}` or `{"session": "s2"}`).
    fn labels_in(&mut self, args: Json) -> Vec<String> {
        let tree = self.ok("get_ui_tree", args);
        let mut out = Vec::new();
        let mut stack: Vec<Json> = tree["elements"].as_array().cloned().unwrap_or_default();
        while let Some(e) = stack.pop() {
            if let Some(k) = e["children"].as_array() {
                stack.extend(k.iter().cloned());
            }
            if let Some(l) = e["label"].as_str() {
                out.push(l.to_owned());
            }
        }
        out
    }

    fn shows(&mut self, label: &str) -> bool {
        self.labels().iter().any(|l| l == label)
    }

    /// Waits up to 10 s until session `session` shows `label`.
    fn wait_for(&mut self, session: &str, label: &str) {
        let start = Instant::now();
        while !self
            .labels_in(json!({ "session": session }))
            .iter()
            .any(|l| l == label)
        {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "{session} never showed {label}: {:?}",
                self.labels_in(json!({ "session": session }))
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn generation(&mut self, session: &str) -> Json {
        self.ok("get_ui_tree", json!({ "session": session }))["generation"].clone()
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.stdin = None;
        let _ = self.child.wait();
    }
}

#[test]
fn bridge_launches_and_shares_the_app() {
    let app = App::new("share");
    let root = fixture("acceptance/01_two_screen_app");
    let path = format!("{root}/ContentView.swift");
    let mut a = Bridge::start(&app);
    let open = a.ok("open_preview", json!({ "path": path, "root": root }));
    assert_eq!(open["title"], "Tasks", "{open}");
    // The same tools as headless, with images.
    let shot = a.tool("screenshot", json!({ "scale": 1, "frame": true }));
    assert_eq!(shot["isError"], false);
    assert_eq!(shot["content"][1]["type"], "image");
    a.ok(
        "type_text",
        json!({ "target": { "id": "titleField" }, "text": "Milk" }),
    );
    a.ok("tap", json!({ "target": { "id": "addButton" } }));
    assert!(a.shows("Milk"));
    // A second agent sees the same preview and state.
    let mut b = Bridge::start(&app);
    assert!(b.shows("Milk"));
    let gen_a = a.ok("get_ui_tree", json!({}))["generation"].clone();
    assert_eq!(b.ok("get_ui_tree", json!({}))["generation"], gen_a);
    // Errors stay structured through the pipe.
    let bad = b.tool("tap", json!({ "target": { "id": "nope" } }));
    assert_eq!(bad["isError"], true);
    assert_eq!(
        bad["structuredContent"]["error"]["code"],
        "target.not-found"
    );
    let bad = b.tool("screenshot", json!({ "scale": 9 }));
    assert_eq!(
        bad["structuredContent"]["error"]["code"],
        "arguments.invalid"
    );
    // A second preview side by side: a new session (a second window), its own state.
    let other = a.ok(
        "open_preview",
        json!({ "path": path, "root": root, "new_session": true }),
    );
    assert_eq!(other["session"], "s2", "{other}");
    assert!(
        !b.labels_in(json!({ "session": "s2" }))
            .contains(&"Milk".to_owned())
    );
    assert!(
        b.labels_in(json!({ "session": "s1" }))
            .contains(&"Milk".to_owned())
    );
    let list = b.ok("list_sessions", json!({}));
    assert_eq!(list["sessions"].as_array().map(Vec::len), Some(2), "{list}");
    assert_eq!(list["default"], "s2");
    let closed = b.ok("close_session", json!({ "session": "s2" }));
    assert_eq!(closed["default"], "s1");
    assert!(b.shows("Milk"));
    drop(a);
    drop(b);
    // The app outlives its bridges; `quit` closes it.
    assert!(app.running());
    let mut c = Bridge::start(&app); // relaunches a fresh app
    let r = c.tool("get_ui_tree", json!({}));
    assert_eq!(r["structuredContent"]["error"]["code"], "preview.none");
}

const COUNTER: &str = r#"import SwiftUI

struct Counter: View {
    @State private var count = 0
    var body: some View {
        VStack {
            Text("Count: \(count)")
            Button("Add") { count += 1 }
        }
    }
}

#Preview { Counter() }
"#;

#[test]
fn watcher_hot_reloads_and_keeps_state() {
    let app = App::new("watch");
    let dir = std::env::temp_dir().join(format!("swiftpeek-app-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // A project root of its own (the temp directory may hold anything).
    std::fs::write(dir.join("Package.swift"), "// swift-tools-version:5.9\n").unwrap();
    let file = dir.join("Counter.swift");
    std::fs::write(&file, COUNTER).unwrap();
    // `swiftpeek <file>` starts the app detached on the file and returns.
    let out = swiftpeek(&app.0).arg(&file).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("is running"));
    let mut b = Bridge::start(&app);
    let start = Instant::now();
    while !b.shows("Count: 0") {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{:?}",
            b.labels()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    b.ok("tap", json!({ "target": "Add" }));
    b.ok("tap", json!({ "target": "Add" }));
    assert!(b.shows("Count: 2"));
    // Save an edit: the watcher reloads it, the count survives.
    std::fs::write(&file, COUNTER.replace("Count: ", "Total: ")).unwrap();
    let start = Instant::now();
    while !b.shows("Total: 2") {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "no hot reload: {:?}",
            b.labels()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    // A broken save keeps the last good render, stale.
    std::fs::write(&file, COUNTER.replace("VStack {", "VStack {{")).unwrap();
    let start = Instant::now();
    loop {
        let shot = b.ok("screenshot", json!({ "scale": 1 }));
        if shot["stale"] == true {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "never stale: {shot}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(b.shows("Total: 2"));
    // `swiftpeek <file>` with the app running hands the file over: a file of another project
    // opens in a second window (session s2), the default.
    std::fs::write(&file, COUNTER.replace("Count: ", "Total: ")).unwrap();
    b.wait_for("s1", "Total: 2");
    let dir2 = dir.with_extension("other");
    let _ = std::fs::remove_dir_all(&dir2);
    std::fs::create_dir_all(&dir2).unwrap();
    std::fs::write(dir2.join("Package.swift"), "// swift-tools-version:5.9\n").unwrap();
    let other = dir2.join("Other.swift");
    let other_source = "import SwiftUI\n\n#Preview { Text(\"Other screen\") }\n";
    std::fs::write(&other, other_source).unwrap();
    let out = swiftpeek(&app.0).arg(&other).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("Opened"));
    assert!(b.shows("Other screen"));
    let list = b.ok("list_sessions", json!({}));
    assert_eq!(list["default"], "s2", "{list}");
    // Each project has its watcher: an edit reloads only the windows of its project.
    let gen1 = b.generation("s1");
    std::fs::write(
        &other,
        other_source.replace("Other screen", "Other screen 2"),
    )
    .unwrap();
    b.wait_for("s2", "Other screen 2");
    assert_eq!(b.generation("s1"), gen1, "s1 was not reloaded");
    let gen2 = b.generation("s2");
    std::fs::write(&file, COUNTER.replace("Count: ", "Sum: ")).unwrap();
    b.wait_for("s1", "Sum: 2");
    assert_eq!(b.generation("s2"), gen2, "s2 was not reloaded");
    // The first file again: its window (s1) is reused, not a third one.
    let out = swiftpeek(&app.0).arg(&file).output().unwrap();
    assert!(out.status.success());
    let list = b.ok("list_sessions", json!({}));
    assert_eq!(list["sessions"].as_array().map(Vec::len), Some(2), "{list}");
    assert_eq!(list["default"], "s1");
    drop(b);
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}
