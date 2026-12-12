#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use std::path::{Path, PathBuf};

use swiftpeek_protocol::{Json, Outcome, json, parse_request};

use crate::{Engine, EngineHandle, Execute};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(dir: &str) -> String {
    repo()
        .join("fixtures")
        .join(dir)
        .to_string_lossy()
        .into_owned()
}

/// Runs `f` with a fresh engine on a large stack.
fn with_engine(f: impl FnOnce(&mut Call) + Send) {
    swiftpeek_interp::on_large_stack(|| {
        let mut c = Call(Engine::new(repo()));
        f(&mut c);
    })
    .unwrap();
}

struct Call(Engine);

impl Call {
    fn try_call(&mut self, tool: &str, args: Json) -> Outcome {
        let req = parse_request(tool, &args).unwrap_or_else(|e| panic!("{tool}: {e}"));
        self.0.execute(req)
    }

    fn call(&mut self, tool: &str, args: Json) -> Json {
        let out = self.try_call(tool, args);
        assert!(!out.is_error, "{tool} failed: {} {}", out.summary, out.data);
        out.data
    }

    fn open(&mut self, dir: &str, file: &str) -> Json {
        let root = fixture(dir);
        let path = format!("{root}/{file}");
        self.call("open_preview", json!({ "path": path, "root": root }))
    }

    /// The element whose label is `label` in the current UI tree.
    fn tree(&mut self) -> Json {
        self.call("get_ui_tree", json!({}))
    }
}

/// Every element of a `get_ui_tree` answer, depth first.
fn flatten(tree: &Json) -> Vec<Json> {
    let mut out = Vec::new();
    let mut stack: Vec<Json> = tree["elements"]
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

fn find(els: &[Json], f: impl Fn(&Json) -> bool) -> Option<&Json> {
    els.iter().find(|e| f(e))
}

#[test]
fn semantic_tree_of_the_two_screen_app() {
    with_engine(|c| {
        let open = c.open("acceptance/01_two_screen_app", "ContentView.swift");
        assert_eq!(open["generation"], 1);
        assert_eq!(open["title"], "Tasks");
        assert_eq!(open["stale"], false);
        assert_eq!(open["diagnostics"]["warning"], 0, "{open}");
        let tree = c.tree();
        let els = flatten(&tree);
        let field = find(&els, |e| e["id"] == "titleField").unwrap();
        assert_eq!(field["role"], "textField");
        assert_eq!(field["label"], "Title");
        assert_eq!(field["value"], "");
        let add = find(&els, |e| e["id"] == "addButton").unwrap();
        assert_eq!(add["role"], "button");
        assert_eq!(add["label"], "Add");
        assert_eq!(add["enabled"], false);
        let links: Vec<&Json> = els.iter().filter(|e| e["role"] == "link").collect();
        let labels: Vec<&str> = links.iter().map(|e| e["label"].as_str().unwrap()).collect();
        assert_eq!(labels, ["Buy milk", "Call Alice"]);
        assert!(find(&els, |e| e["role"] == "list").is_some());
        assert_eq!(tree["navigation"][0]["title"], "Tasks");
        assert_eq!(tree["navigation"][0]["depth"], 0);
        // Refs are stable.
        let again = flatten(&c.tree());
        assert_eq!(els, again);
    });
}

#[test]
fn targets_resolve_or_explain() {
    with_engine(|c| {
        c.open("acceptance/01_two_screen_app", "ContentView.swift");
        // A disabled button does not react; it is not an error.
        let out = c.call("tap", json!({ "target": { "id": "addButton" } }));
        assert_eq!(out["reacted"], false);
        assert_eq!(out["changed"], false);
        assert_eq!(out["generation"], 1);
        let missing = c.try_call("tap", json!({ "target": { "text": "Nope" } }));
        assert!(missing.is_error);
        assert_eq!(missing.data["error"]["code"], "target.not-found");
        let stale = c.try_call("tap", json!({ "target": "e9999" }));
        assert_eq!(stale.data["error"]["code"], "target.stale-ref");
        // A role that matches two links is ambiguous.
        let amb = c.try_call("tap", json!({ "target": { "role": "link" } }));
        assert!(amb.is_error);
        assert_eq!(amb.data["error"]["code"], "target.ambiguous");
        assert_eq!(amb.data["error"]["candidates"].as_array().unwrap().len(), 2);
        // Text that is not tappable.
        let header = c.try_call("tap", json!({ "target": { "text": "NEW TASK" } }));
        assert_eq!(header.data["error"]["code"], "target.not-actionable");
        // No focused field.
        let nofocus = c.try_call("type_text", json!({ "text": "x" }));
        assert_eq!(nofocus.data["error"]["code"], "target.no-focus");
        // By role and name.
        let out = c.call(
            "tap",
            json!({ "target": { "role": "link", "name": "Call Alice" } }),
        );
        assert_eq!(out["diff"]["title"]["to"], "Detail");
        assert_eq!(out["generation"], 2);
        let out = c.call("navigate_back", json!({}));
        assert_eq!(out["diff"]["title"]["to"], "Tasks");
        let none = c.call("navigate_back", json!({}));
        assert_eq!(none["reacted"], false);
    });
}

#[test]
fn screenshots_and_environment() {
    with_engine(|c| {
        c.open("acceptance/01_two_screen_app", "ContentView.swift");
        let out = c.try_call("screenshot", json!({ "appearance": "both", "scale": 1 }));
        assert!(!out.is_error);
        assert_eq!(out.images.len(), 2);
        assert_eq!(out.images[0].label, "light");
        assert_eq!(out.images[1].label, "dark");
        assert!(out.images[0].bytes.starts_with(b"\x89PNG"));
        assert_ne!(out.images[0].bytes, out.images[1].bytes);
        assert_eq!(out.data["images"][0]["width"], 402);
        // Screenshots do not change the state.
        assert_eq!(out.data["generation"], 1);
        assert_eq!(out.data["appearance"], "light");
        let again = c.try_call("screenshot", json!({ "appearance": "light", "scale": 1 }));
        assert_eq!(again.images[0].bytes, out.images[0].bytes, "deterministic");
        let env = c.call(
            "set_environment",
            json!({ "device": "iphone-se-3", "appearance": "dark", "locale": "fr_FR" }),
        );
        assert_eq!(env["device"], "iphone-se-3");
        assert_eq!(env["appearance"], "dark");
        assert!(env["ignored"][0].as_str().unwrap().contains("fr_FR"));
        let shot = c.try_call("screenshot", json!({}));
        assert_eq!(shot.data["images"][0]["width"], 750);
        let bad = c.try_call("set_environment", json!({ "device": "pixel" }));
        assert_eq!(bad.data["error"]["code"], "environment.unknown-device");
    });
}

#[test]
fn unsupported_apis_degrade_with_located_diagnostics() {
    with_engine(|c| {
        let open = c.open("acceptance/02_unsupported_apis", "StoreView.swift");
        assert_eq!(open["diagnostics"]["error"], 0, "{open}");
        let d = c.call("get_diagnostics", json!({}));
        let list = d["diagnostics"].as_array().unwrap();
        let has = |code: &str, line: u64| {
            list.iter()
                .any(|x| x["code"] == code && x["range"]["start"]["line"] == line)
        };
        assert!(has("import.unsupported", 2), "{d}");
        assert!(has("import.unsupported", 3), "{d}");
        assert!(has("runtime.stubbed", 35), "{d}");
        assert!(has("asset.missing", 24), "{d}");
        let asset = list.iter().find(|x| x["code"] == "asset.missing").unwrap();
        assert!(asset["element"].as_str().is_some(), "{asset}");
        let tree = flatten(&c.tree());
        let placeholders = tree.iter().filter(|e| e["role"] == "placeholder").count();
        assert_eq!(placeholders, 2, "{tree:?}");
        let out = c.call("tap", json!({ "target": { "id": "favoriteButton" } }));
        assert_eq!(out["reacted"], true);
        let label = flatten(&c.tree())
            .into_iter()
            .find(|e| e["id"] == "favoritesLabel")
            .unwrap();
        assert_eq!(label["label"], "Favorited 1 times");
        let out = c.call("tap", json!({ "target": { "id": "copyButton" } }));
        assert_eq!(out["diff"]["changed"][0]["label"]["to"], "Copied", "{out}");
        let w = c.call("get_diagnostics", json!({ "severity": "error" }));
        assert_eq!(w["diagnostics"].as_array().unwrap().len(), 0);
    });
}

#[test]
fn reload_keeps_the_last_good_render_and_view_option() {
    let dir = std::env::temp_dir().join(format!("swiftpeek-engine-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("Card.swift");
    std::fs::write(
        &file,
        "import SwiftUI\nstruct Card: View {\n    var body: some View { Text(\"Hello\") }\n}\n",
    )
    .unwrap();
    let path = file.to_string_lossy().into_owned();
    let root = dir.to_string_lossy().into_owned();
    with_engine(|c| {
        // No preview: the file's view is shown, with a note.
        let open = c.call("open_preview", json!({ "path": path, "root": root }));
        assert!(open["note"].as_str().unwrap().contains("Card"), "{open}");
        assert_eq!(open["active"]["view"], "Card");
        // Break the file: the last good render stays, stale.
        std::fs::write(
            &file,
            "import SwiftUI\nstruct Card: View {\n    var body: some View { Text(\"Hello\" }\n}\n",
        )
        .unwrap();
        let re = c.call("open_preview", json!({ "path": path, "root": root }));
        assert_eq!(re["stale"], true, "{re}");
        assert_eq!(re["reloaded"], false);
        assert_eq!(re["generation"], 1);
        let shot = c.try_call("screenshot", json!({ "scale": 1 }));
        assert!(shot.summary.contains("stale"));
        let d = c.call("get_diagnostics", json!({ "category": "syntax" }));
        assert!(!d["diagnostics"].as_array().unwrap().is_empty());
        // Fix it: a new render.
        std::fs::write(
            &file,
            "import SwiftUI\nstruct Card: View {\n    var body: some View { Text(\"Fixed\") }\n}\n",
        )
        .unwrap();
        let re = c.call("open_preview", json!({ "path": path, "root": root }));
        assert_eq!(re["stale"], false);
        assert_eq!(re["generation"], 2);
        let els = flatten(&c.tree());
        assert!(els.iter().any(|e| e["label"] == "Fixed"));
        let bad = c.try_call(
            "open_preview",
            json!({ "path": path, "root": root, "preview": 3 }),
        );
        assert_eq!(bad.data["error"]["code"], "preview.not-found");
    });
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn commands_need_an_open_preview() {
    with_engine(|c| {
        let out = c.try_call("tap", json!({ "target": "e1" }));
        assert_eq!(out.data["error"]["code"], "preview.none");
        let caps = c.call("capabilities", json!({}));
        assert!(
            caps["views"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "Text")
        );
        assert!(
            caps["modifiers"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "padding")
        );
        assert!(caps["symbols"]["mapped"].as_u64().unwrap() > 1000);
        let missing = c.try_call("open_preview", json!({ "path": "nope/Missing.swift" }));
        assert_eq!(missing.data["error"]["code"], "file.not-found");
    });
}

/// An executor that panics on its first request.
struct Fragile {
    calls: usize,
    recovered: bool,
}

impl Execute for Fragile {
    fn execute(&mut self, _req: swiftpeek_protocol::Request) -> Outcome {
        self.calls += 1;
        if self.calls == 1 {
            panic!("boom");
        }
        Outcome::ok(format!("ok, recovered: {}", self.recovered), json!({}))
    }

    fn recover(&mut self) {
        self.recovered = true;
    }
}

#[test]
fn the_actor_survives_a_panic() {
    let handle = EngineHandle::spawn_with(|| Fragile {
        calls: 0,
        recovered: false,
    })
    .unwrap();
    let req = parse_request("capabilities", &json!({})).unwrap();
    let first = handle.call(req.clone());
    assert!(first.is_error);
    assert_eq!(first.data["error"]["code"], "engine.internal-error");
    assert_eq!(first.data["error"]["recovered"], true);
    let second = handle.call(req);
    assert_eq!(second.summary, "ok, recovered: true");
}

#[test]
fn the_real_engine_runs_behind_its_handle() {
    let handle = EngineHandle::spawn().unwrap();
    let root = fixture("acceptance/01_two_screen_app");
    let req = parse_request(
        "open_preview",
        &json!({ "path": format!("{root}/DetailView.swift"), "root": root, "screenshot": true }),
    )
    .unwrap();
    let out = handle.call(req);
    assert!(!out.is_error, "{}", out.summary);
    assert_eq!(out.images.len(), 1);
    assert_eq!(out.data["active"]["name"], "Detail");
}

/// `fixtures/degradation`: everything SwiftPeek cannot render stays local to the smallest
/// view; the screen renders, stays interactive and reports located diagnostics.
#[test]
fn degradation_fixture() {
    with_engine(|c| {
        let open = c.open("degradation", "Degradation.swift");
        assert_eq!(open["stale"], false);
        let d = c.call("get_diagnostics", json!({}));
        let list = d["diagnostics"].as_array().unwrap();
        let at = |code: &str, line: u64| {
            list.iter()
                .any(|x| x["code"] == code && x["range"]["start"]["line"] == line)
        };
        for (code, line) in [
            ("import.unsupported", 2),
            ("import.unsupported", 6),
            ("runtime.fault", 27),
            ("runtime.fuel", 34),
            ("runtime.stubbed", 53),
            ("runtime.stubbed", 57),
            ("view.unsupported", 58),
            ("asset.missing", 59),
            ("runtime.stubbed", 60),
            ("runtime.unknown-symbol", 62),
            ("runtime.unknown-modifier", 63),
            ("runtime.fault", 66),
            ("runtime.stubbed", 79),
        ] {
            assert!(at(code, line), "no {code} at line {line}: {d}");
        }
        let els = flatten(&c.tree());
        let labels: Vec<&str> = els
            .iter()
            .filter(|e| e["role"] == "placeholder")
            .map(|e| e["label"].as_str().unwrap())
            .collect();
        for l in [
            "Chart",
            "PhotosPicker",
            "missing-banner",
            "VideoPlayer",
            "MysteryView",
        ] {
            assert!(labels.contains(&l), "{labels:?}");
        }
        assert!(find(&els, |e| e["label"] == "Glow").is_some());
        assert!(find(&els, |e| e["label"] == "Trips: 0").is_some());
        let out = c.call("tap", json!({ "target": { "id": "tapMe" } }));
        assert_eq!(out["reacted"], true);
        let taps = find(&flatten(&c.tree()), |e| e["id"] == "tapsLabel")
            .unwrap()
            .clone();
        assert_eq!(taps["label"], "Taps: 1");
    });
}
