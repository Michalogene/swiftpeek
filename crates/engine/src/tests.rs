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
        assert_eq!(env["locale"], "fr_FR");
        assert_eq!(env["layoutDirection"], "leftToRight");
        let shot = c.try_call("screenshot", json!({}));
        assert_eq!(shot.data["images"][0]["width"], 750);
        let bad = c.try_call("set_environment", json!({ "device": "pixel" }));
        assert_eq!(bad.data["error"]["code"], "environment.unknown-device");
        // Landscape keeps the device; a new device keeps the orientation.
        let env = c.call(
            "set_environment",
            json!({ "orientation": "landscape", "dynamic_type": "ax2" }),
        );
        assert_eq!(env["device"], "iphone-se-3");
        assert_eq!(env["orientation"], "landscape");
        assert_eq!(env["dynamicType"], "accessibility2");
        let shot = c.try_call("screenshot", json!({ "scale": 1 }));
        assert_eq!(shot.data["images"][0]["width"], 667);
        let env = c.call("set_environment", json!({ "device": "iphone-16e" }));
        assert_eq!(env["orientation"], "landscape");
        assert_eq!(env["dynamicType"], "accessibility2");
        let shot = c.try_call("screenshot", json!({ "scale": 1 }));
        assert_eq!(shot.data["images"][0]["width"], 844);
        let bad = c.try_call("set_environment", json!({ "dynamic_type": "huge" }));
        assert_eq!(
            bad.data["error"]["code"],
            "environment.unknown-dynamic-type"
        );
        assert_eq!(bad.data["error"]["dynamicType"][11], "accessibility5");
        // A right-to-left locale turns the layout; an explicit direction wins.
        let env = c.call("set_environment", json!({ "locale": "ar_SA" }));
        assert_eq!(env["locale"], "ar");
        assert_eq!(env["layoutDirection"], "rightToLeft");
        let env = c.call(
            "set_environment",
            json!({ "layout_direction": "leftToRight" }),
        );
        assert_eq!(env["locale"], "ar");
        assert_eq!(env["layoutDirection"], "leftToRight");
        let env = c.call("set_environment", json!({ "locale": "en_US" }));
        assert_eq!(env["layoutDirection"], "leftToRight");
        for (asked, got) in [("zh-Hant", "zh_TW"), ("zh", "zh_CN"), ("ko", "ko_KR")] {
            let env = c.call("set_environment", json!({ "locale": asked }));
            assert_eq!(env["locale"], got);
        }
        let env = c.call("set_environment", json!({ "locale": "en_US" }));
        assert_eq!(env["layoutDirection"], "leftToRight");
        let bad = c.try_call("set_environment", json!({ "locale": "tlh" }));
        assert_eq!(bad.data["error"]["code"], "environment.unknown-locale");
        assert!(parse_request("set_environment", &json!({ "layout_direction": "up" })).is_err());
        let caps = c.call("capabilities", json!({}));
        let locales = caps["locales"].as_array().unwrap();
        assert_eq!(locales.len(), 13);
        let rtl: Vec<_> = locales
            .iter()
            .filter(|l| l["rightToLeft"] == true)
            .map(|l| &l["id"])
            .collect();
        assert_eq!(rtl, ["ar", "he_IL"]);
        assert_eq!(caps["orientations"], json!(["portrait", "landscape"]));
        assert_eq!(caps["dynamicType"].as_array().unwrap().len(), 12);
        assert_eq!(caps["devices"].as_array().unwrap().len(), 6);
        assert_eq!(caps["devices"][2]["cutout"], "notch");
        assert_eq!(caps["themes"], json!(["ios18", "ios26"]));
        // The look follows the device's iOS unless `theme` forces one.
        assert_eq!(env["theme"], "ios18");
        let shot = c.try_call("screenshot", json!({ "scale": 1 }));
        let env = c.call("set_environment", json!({ "theme": "ios26" }));
        assert_eq!(env["theme"], "ios26");
        let glass = c.try_call("screenshot", json!({ "scale": 1 }));
        assert_ne!(glass.images[0].bytes, shot.images[0].bytes);
        let env = c.call(
            "set_environment",
            json!({ "theme": "auto", "device": "iphone-17-pro" }),
        );
        assert_eq!(env["theme"], "ios26");
        let env = c.call("set_environment", json!({ "device": "iphone-16-pro" }));
        assert_eq!(env["theme"], "ios18");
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
        // UIKit is partial since Stage 19b (ADR-0033), MapKit since Stage 20a.
        assert!(has("import.partial", 2), "{d}");
        assert!(has("import.partial", 3), "{d}");
        assert!(has("runtime.stubbed", 35), "{d}");
        assert!(has("asset.missing", 24), "{d}");
        let asset = list.iter().find(|x| x["code"] == "asset.missing").unwrap();
        assert!(asset["element"].as_str().is_some(), "{asset}");
        let tree = flatten(&c.tree());
        let placeholders: Vec<&Json> = tree.iter().filter(|e| e["role"] == "placeholder").collect();
        assert_eq!(placeholders.len(), 2, "{tree:?}");
        // The `scaledToFill` asset placeholder is laid out larger than the 200 pt `.clipped()`
        // frame that shows it: its visible frame says what is drawn (Stage 9 live finding).
        let hero = placeholders[0];
        assert!(hero["frame"][3].as_f64().unwrap() > 200.0, "{hero}");
        assert_eq!(hero["visibleFrame"][3], 200, "{hero}");
        assert!(hero["visibleFrame"][1].as_f64().unwrap() >= 0.0, "{hero}");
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
            ("import.partial", 2),
            ("import.partial", 3),
            ("import.partial", 4),
            ("import.partial", 6),
            ("runtime.fault", 27),
            ("runtime.fuel", 34),
            ("runtime.stubbed", 53),
            ("asset.missing", 58),
            ("asset.missing", 59),
            ("runtime.stubbed", 60),
            ("runtime.unknown-symbol", 62),
            ("runtime.unknown-modifier", 63),
            ("runtime.fault", 66),
        ] {
            assert!(at(code, line), "no {code} at line {line}: {d}");
        }
        let els = flatten(&c.tree());
        let labels: Vec<&str> = els
            .iter()
            .filter(|e| e["role"] == "placeholder")
            .map(|e| e["label"].as_str().unwrap())
            .collect();
        for l in ["Map", "missing-banner", "VideoPlayer", "MysteryView"] {
            assert!(labels.contains(&l), "{labels:?}");
        }
        // The photo picker is a button since Stage 19b.
        assert!(
            find(&els, |e| e["label"] == "Pick a photo"
                && e["role"] == "button")
            .is_some()
        );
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

const COUNTER_V1: &str = r#"import SwiftUI

enum Mode { case list, grid }
struct Item: Identifiable { let id: Int; var name: String }

struct Counter: View {
    @State private var count = 0
    @State private var items: [Item] = []
    @State private var mode: Mode = .list
    @State private var label = "A"
    var body: some View {
        VStack {
            Text("Count: \(count)")
            Text("Items: \(items.count)")
            Text(mode == .grid ? "Mode: grid" : "Mode: list")
            Text("Label: \(label)")
            Button("Add") {
                count += 1
                items.append(Item(id: count, name: "n\(count)"))
                mode = .grid
                label = "B"
            }
        }
    }
}

#Preview { Counter() }
"#;

fn shows(c: &mut Call, label: &str) -> bool {
    flatten(&c.tree()).iter().any(|e| e["label"] == label)
}

#[test]
fn hot_reload_keeps_state_by_identity() {
    let dir = std::env::temp_dir().join(format!("swiftpeek-hot-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("Counter.swift");
    std::fs::write(&file, COUNTER_V1).unwrap();
    let path = file.to_string_lossy().into_owned();
    let root = dir.to_string_lossy().into_owned();
    with_engine(|c| {
        c.call("open_preview", json!({ "path": path, "root": root }));
        c.call("tap", json!({ "target": "Add" }));
        c.call("tap", json!({ "target": "Add" }));
        assert!(shows(c, "Count: 2"));
        // A cosmetic edit: every state value survives.
        std::fs::write(&file, COUNTER_V1.replace("Count: ", "Total: ")).unwrap();
        let re = c.call("open_preview", json!({ "path": path, "root": root }));
        assert_eq!(re["reloaded"], true, "{re}");
        assert_eq!(re["state"], json!({ "kept": 4, "reset": 0 }), "{re}");
        for l in ["Total: 2", "Items: 2", "Mode: grid", "Label: B"] {
            assert!(shows(c, l), "{l} missing after reload");
        }
        // A changed initial value takes effect; the rest is kept.
        let v2 = COUNTER_V1
            .replace("Count: ", "Total: ")
            .replace("label = \"A\"", "label = \"C\"");
        std::fs::write(&file, &v2).unwrap();
        let re = c.call("open_preview", json!({ "path": path, "root": root }));
        assert_eq!(re["state"], json!({ "kept": 3, "reset": 1 }), "{re}");
        assert!(shows(c, "Label: C"));
        assert!(shows(c, "Total: 2"));
        // A changed type (`Item` gains a property, `count` becomes a String) starts fresh.
        let v3 = v2
            .replace("var name: String }", "var name: String; var done = false }")
            .replace(
                "@State private var count = 0",
                "@State private var count = 0.5",
            )
            .replace("count += 1", "count += 1.0")
            .replace("Item(id: count,", "Item(id: 1,");
        std::fs::write(&file, &v3).unwrap();
        let re = c.call("open_preview", json!({ "path": path, "root": root }));
        assert_eq!(re["state"], json!({ "kept": 2, "reset": 2 }), "{re}");
        assert!(shows(c, "Items: 0"));
        assert!(shows(c, "Mode: grid"));
        // reset_state still starts over.
        let r = c.call("reset_state", json!({}));
        assert!(shows(c, "Mode: list"), "{r} {}", c.tree());
        // A broken edit keeps the last good render; the next good one still has the state.
        c.call("tap", json!({ "target": "Add" }));
        std::fs::write(&file, v3.replace("VStack {", "VStack {{")).unwrap();
        let re = c.call("open_preview", json!({ "path": path, "root": root }));
        assert_eq!(re["stale"], true, "{re}");
        let view = c.0.view();
        assert!(view.stale.is_some() && view.list.is_some());
        std::fs::write(&file, &v3).unwrap();
        let re = c.0.reload().unwrap();
        assert!(!re.is_error, "{}", re.summary);
        assert_eq!(re.data["stale"], false);
        assert!(shows(c, "Items: 1"));
    });
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn framed_screenshots_and_window_input() {
    with_engine(|c| {
        c.open("acceptance/01_two_screen_app", "ContentView.swift");
        let shot = c.try_call("screenshot", json!({ "scale": 1, "frame": true }));
        assert!(!shot.is_error);
        let g = swiftpeek_runtime::bezel::geometry(swiftpeek_devices::default_device());
        let img = swiftpeek_render::decode_png(&shot.images[0].bytes).unwrap();
        assert_eq!(
            (img.width, img.height),
            (g.size.width.ceil() as u32, g.size.height.ceil() as u32)
        );
        // Transparent corner, opaque screen centre.
        assert_eq!(img.rgba[3], 0);
        let (cx, cy) = (
            (g.screen.x + g.screen.width / 2.0) as usize,
            (g.screen.y + g.screen.height / 2.0) as usize,
        );
        assert_eq!(img.rgba[(cy * img.width as usize + cx) * 4 + 3], 255);
        // Window input: a click on the first button's centre is a tap.
        let view = c.0.view();
        assert!(view.list.is_some() && view.stale.is_none() && !view.editing);
        assert!(view.caret.is_none());
        let els = flatten(&c.tree());
        let field = find(&els, |e| e["role"] == "textField").unwrap().clone();
        let f = &field["frame"];
        let (x, y) = (
            f[0].as_f64().unwrap() + f[2].as_f64().unwrap() / 2.0,
            f[1].as_f64().unwrap() + f[3].as_f64().unwrap() / 2.0,
        );
        let out = c.0.input(crate::Input::Tap(swiftpeek_layout::Point::new(
            x as f32, y as f32,
        )));
        assert!(!out.is_error, "{}", out.summary);
        assert!(c.0.view().editing, "the field should have the focus");
        let out = c.0.input(crate::Input::Text("Milk".into()));
        assert!(!out.is_error, "{}", out.summary);
        // The caret (for the IME windows) sits inside the field, after the typed text.
        let caret = c.0.view().caret.expect("a caret while editing");
        let (fx, fy, fw, fh) = (
            f[0].as_f64().unwrap() as f32,
            f[1].as_f64().unwrap() as f32,
            f[2].as_f64().unwrap() as f32,
            f[3].as_f64().unwrap() as f32,
        );
        assert!(caret.x > fx && caret.x < fx + fw, "{caret:?} in {f}");
        assert!(
            caret.y >= fy - 1.0 && caret.y + caret.height <= fy + fh + 1.0,
            "{caret:?} in {f}"
        );
        let out = c.0.input(crate::Input::Wheel {
            at: swiftpeek_layout::Point::new(200.0, 500.0),
            dx: 0.0,
            dy: 40.0,
        });
        assert!(!out.is_error, "{}", out.summary);
    });
}

#[test]
fn hot_reload_keeps_observable_objects() {
    let src = r#"import SwiftUI
import Observation

@Observable class Model {
    var n = 0
    var tags: [String] = []
}

struct Screen: View {
    @State private var model = Model()
    var body: some View {
        VStack {
            Text("N: \(model.n) \(model.tags.count)")
            Button("Bump") { model.n += 1; model.tags.append("t") }
        }
    }
}

#Preview { Screen() }
"#;
    let dir = std::env::temp_dir().join(format!("swiftpeek-hot-obj-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("Screen.swift");
    std::fs::write(&file, src).unwrap();
    let path = file.to_string_lossy().into_owned();
    let root = dir.to_string_lossy().into_owned();
    with_engine(|c| {
        c.call("open_preview", json!({ "path": path, "root": root }));
        c.call("tap", json!({ "target": "Bump" }));
        c.call("tap", json!({ "target": "Bump" }));
        assert!(shows(c, "N: 2 2"));
        std::fs::write(&file, src.replace("N: ", "Value: ")).unwrap();
        let re = c.call("open_preview", json!({ "path": path, "root": root }));
        assert_eq!(re["state"], json!({ "kept": 1, "reset": 0 }), "{re}");
        assert!(shows(c, "Value: 2 2"), "{}", c.tree());
        // The ported object still works with the new code.
        c.call("tap", json!({ "target": "Bump" }));
        assert!(shows(c, "Value: 3 3"));
    });
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hig_diagnostics_name_elements_and_filter() {
    with_engine(|c| {
        let open = c.open("hig", "TouchTargets.swift");
        // HIG checks run on demand: opening reports no HIG count.
        assert_eq!(open["diagnostics"]["warning"], 0, "{open}");
        let d = c.call("get_diagnostics", json!({ "category": "hig" }));
        let list = d["diagnostics"].as_array().unwrap();
        assert_eq!(list.len(), 3, "{d}");
        assert_eq!(d["byCategory"]["hig"], 3, "{d}");
        let tree = flatten(&c.tree());
        for x in list {
            assert_eq!(x["category"], "hig");
            assert_eq!(x["code"], "hig.touch-target");
            assert_eq!(x["file"], "TouchTargets.swift");
            assert!(x["range"]["start"]["line"].as_u64().unwrap() > 0, "{x}");
            assert_eq!(x["frame"].as_array().unwrap().len(), 4, "{x}");
            // The ref names an element of the tree.
            let r = x["element"].as_str().unwrap();
            assert!(tree.iter().any(|e| e["ref"] == r), "{x}");
        }
        let edit = list
            .iter()
            .find(|x| x["message"].as_str().unwrap().contains("“Edit”"))
            .unwrap();
        let edit_ref = edit["element"].as_str().unwrap();
        let el = tree.iter().find(|e| e["ref"] == edit_ref).unwrap();
        assert_eq!(el["label"], "Edit", "{el}");
        // Filters: element, code prefix, several categories, no match.
        let one = c.call("get_diagnostics", json!({ "element": edit_ref }));
        assert_eq!(one["diagnostics"].as_array().unwrap().len(), 1, "{one}");
        let by_code = c.call("get_diagnostics", json!({ "code": "hig.touch-target" }));
        assert_eq!(by_code["diagnostics"].as_array().unwrap().len(), 3);
        let by_prefix = c.call("get_diagnostics", json!({ "code": "hig" }));
        assert_eq!(by_prefix["diagnostics"].as_array().unwrap().len(), 3);
        let none = c.call("get_diagnostics", json!({ "code": "hig.contrast" }));
        assert_eq!(none["diagnostics"].as_array().unwrap().len(), 0);
        let not_partial = c.call("get_diagnostics", json!({ "code": "hig.touch" }));
        assert_eq!(not_partial["diagnostics"].as_array().unwrap().len(), 0);
        let several = c.call("get_diagnostics", json!({ "category": ["asset", "hig"] }));
        assert_eq!(several["diagnostics"].as_array().unwrap().len(), 3);
        let other = c.call("get_diagnostics", json!({ "category": "runtime" }));
        assert_eq!(other["diagnostics"].as_array().unwrap().len(), 0);
        assert!(other["byCategory"].get("hig").is_none(), "{other}");
        // Actions do not report HIG findings in their diff.
        let tap = c.call("tap", json!({ "target": "Large" }));
        assert!(tap.get("diagnostics").is_none(), "{tap}");
        // Bad category.
        let bad = parse_request("get_diagnostics", &json!({ "category": ["hig", "nope"] }));
        assert!(bad.is_err());
        // Findings follow the screen: the same answer twice (cached), and after a change of
        // appearance they are computed again.
        let again = c.call("get_diagnostics", json!({ "category": "hig" }));
        assert_eq!(again["diagnostics"], d["diagnostics"]);
        c.call("set_environment", json!({ "appearance": "dark" }));
        let dark = c.call("get_diagnostics", json!({ "category": "hig" }));
        assert_eq!(dark["diagnostics"].as_array().unwrap().len(), 3);
    });
}

#[test]
fn hig_checks_follow_navigation() {
    with_engine(|c| {
        c.open("acceptance/01_two_screen_app", "ContentView.swift");
        // The task list follows the HIG (rows are 44 pt targets).
        let list = c.call("get_diagnostics", json!({ "category": "hig" }));
        assert_eq!(list["diagnostics"].as_array().unwrap().len(), 0, "{list}");
        c.call("tap", json!({ "target": "Buy milk" }));
        // On the detail screen, findings concern its own elements only (the covered list is
        // not checked), and each names a visible element.
        let tree = flatten(&c.tree());
        let d = c.call("get_diagnostics", json!({ "category": "hig" }));
        for x in d["diagnostics"].as_array().unwrap() {
            let r = x["element"].as_str().unwrap();
            let el = tree.iter().find(|e| e["ref"] == r).unwrap();
            assert!(el.get("hidden").is_none(), "{x} {el}");
            assert!(
                !x["message"].as_str().unwrap().contains("Call Alice"),
                "{x}"
            );
        }
    });
}

#[test]
fn a_held_drag_moves_a_card_to_another_column() {
    with_engine(|c| {
        c.open("agent-code/KanbanBoard", "KanbanBoard.swift");
        let column = |c: &mut Call, card: &str| {
            let els = flatten(&c.tree());
            let el = find(&els, |e| {
                e["label"].as_str().is_some_and(|l| l.contains(card))
            });
            el.unwrap()["frame"][0].as_f64().unwrap()
        };
        let before = column(c, "Draft pricing page");
        let drag = |hold: f64| {
            json!({
                "from": { "text": "Draft pricing page" },
                "to": { "text": "Empty state illustrations" },
                "hold": hold,
            })
        };
        // The column of the target is cut by the screen: the card lands on what shows of it.
        let out = c.call("drag", drag(0.6));
        assert_eq!(out["reacted"], true, "{out}");
        assert!(column(c, "Draft pricing page") > before + 200.0, "{out}");
    });
}

#[test]
fn drags_counted_taps_and_long_presses_drive_gestures() {
    with_engine(|c| {
        c.open("corpus/30_gesture_board", "GestureBoardView.swift");
        let status = |c: &mut Call| {
            let els = flatten(&c.tree());
            find(&els, |e| e["id"] == "status").unwrap()["label"].clone()
        };
        assert_eq!(status(c), "Drag the card or tap a sticker");
        let els = flatten(&c.tree());
        let card = find(&els, |e| e["id"] == "card").unwrap();
        assert_eq!(card["gestures"], "drag", "{card}");
        // A drag by an offset, in steps on the virtual clock.
        let out = c.call(
            "drag",
            json!({ "from": { "id": "card" }, "by": { "dx": 150, "dy": 0 } }),
        );
        assert_eq!(out["reacted"], true, "{out}");
        assert_eq!(status(c), "Swiped right");
        // A short drag to a point.
        c.call(
            "drag",
            json!({ "from": { "id": "card" }, "by": { "dx": 30, "dy": 10 }, "steps": 3 }),
        );
        assert_eq!(status(c), "Dropped at 30, 10");
        // A double tap.
        let out = c.call(
            "tap",
            json!({ "target": { "id": "sticker-2" }, "count": 2 }),
        );
        assert_eq!(out["reacted"], true, "{out}");
        assert_eq!(status(c), "Favorited sun.max.fill");
        // A single tap is not a double tap.
        let out = c.call("tap", json!({ "target": { "id": "sticker-3" } }));
        assert_eq!(out["reacted"], false, "{out}");
        // A long press (seconds on the virtual clock).
        let out = c.call(
            "tap",
            json!({ "target": { "id": "sticker-1" }, "duration": 1 }),
        );
        assert_eq!(out["reacted"], true, "{out}");
        assert_eq!(status(c), "Removed a sticker");
        let els = flatten(&c.tree());
        assert!(find(&els, |e| e["id"] == "sticker-1").is_none());
        // Bad arguments are refused by the protocol.
        assert!(
            parse_request(
                "tap",
                &json!({ "target": { "id": "card" }, "count": 2, "duration": 1 })
            )
            .is_err()
        );
    });
}

/// Accessibility modifiers reach the UI tree, and the inspector lists the VoiceOver stops in
/// order with what VoiceOver says and the issues found.
#[test]
fn accessibility_inspector_reads_modifiers_and_reports_issues() {
    with_engine(|c| {
        c.open("accessibility", "Inspector.swift");
        let tree = c.call(
            "get_ui_tree",
            json!({ "include": ["frames", "accessibility"] }),
        );
        let els = flatten(&tree);
        let by_id = |id: &str| find(&els, |e| e["id"] == id).cloned().unwrap();
        assert_eq!(by_id("title")["traits"], json!(["header"]));
        let profile = by_id("profile");
        assert_eq!(profile["label"], "Ada Lovelace Administrator");
        assert!(profile.get("children").is_none(), "{profile}");
        let share = by_id("share");
        assert_eq!(share["label"], "Share");
        assert_eq!(share["hint"], "Shares the profile");
        assert_eq!(by_id("volume")["label"], "Volume");
        assert_eq!(by_id("volume")["value"], "50 percent");
        assert_eq!(by_id("decoration")["accessibilityHidden"], true);
        assert_eq!(by_id("traits")["traits"], json!(["selected"]));

        let stops = tree["accessibility"].as_array().unwrap().clone();
        let speech: Vec<&str> = stops
            .iter()
            .map(|s| s["speech"].as_str().unwrap())
            .collect();
        let at = |id: &str| {
            stops
                .iter()
                .find(|s| s["id"] == id)
                .unwrap_or_else(|| panic!("no stop {id}: {speech:?}"))
                .clone()
        };
        assert_eq!(at("title")["speech"], "Settings, Heading");
        assert_eq!(at("share")["speech"], "Share, Button, Shares the profile");
        assert_eq!(at("volume")["speech"], "Volume, 50 percent, Adjustable");
        assert_eq!(at("toggle")["speech"], "Notifications, On, Switch button");
        assert_eq!(at("traits")["speech"], "Selected, Selected tab");
        assert_eq!(
            at("unlabeled")["issues"],
            json!(["symbol-label", "small-target"])
        );
        assert!(at("share").get("issues").is_none());
        assert!(stops.iter().all(|s| s["id"] != "decoration"), "{speech:?}");
        // VoiceOver order follows the declarations; indices count from 1.
        let order: Vec<i64> = ["title", "profile", "unlabeled", "share", "volume", "toggle"]
            .iter()
            .map(|id| at(id)["index"].as_i64().unwrap())
            .collect();
        assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
        assert!(order[0] >= 1);
        // Without the option, no inspector.
        assert!(c.tree().get("accessibility").is_none());
    });
}

/// Copies a directory tree.
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &target);
        } else {
            std::fs::copy(e.path(), target).unwrap();
        }
    }
}

#[test]
fn a_target_is_opened_and_reloads_read_only_what_changed() {
    let work = repo().join("target/test-engine-targets");
    let _ = std::fs::remove_dir_all(&work);
    for p in ["Shop", "DesignKit", "XcodeShop"] {
        copy_dir(&repo().join("fixtures/projects").join(p), &work.join(p));
    }
    let card = work.join("Shop/Sources/ShopUI/ProductCard.swift");
    let path = card.to_string_lossy().into_owned();
    with_engine(|c| {
        let data = c.call("open_preview", json!({ "path": path }));
        assert_eq!(data["file"], "Shop/Sources/ShopUI/ProductCard.swift");
        assert_eq!(
            data["target"],
            json!({
                "name": "ShopUI",
                "kind": "library",
                "project": "Shop/Package.swift",
                "dependencies": ["ShopCore", "DesignKit"],
            })
        );
        assert!(data.get("warnings").is_none(), "{data}");
        let first = c.0.last_open();
        assert_eq!((first.files, first.parsed), (3, 3));
        assert_eq!(first.assets.sets_read, 2);

        // Unchanged: nothing is parsed or read again.
        let data = c.call("open_preview", json!({ "path": path }));
        assert_eq!(data["reloaded"], true);
        let again = c.0.last_open();
        assert_eq!(again.parsed, 0);
        assert_eq!((again.assets.sets_read, again.assets.sets_reused), (0, 2));
        assert!(again.assets.fonts_reused);
        assert_eq!(again.assets.images_kept, 3, "banner and the two photos");

        // An edit of the previewed file: only it is parsed again.
        let source = std::fs::read_to_string(&card).unwrap();
        std::fs::write(&card, source.replace("Add to cart", "Buy now")).unwrap();
        assert!(c.0.reload().is_some());
        assert_eq!(c.0.last_open().parsed, 1);
        let labels: Vec<Json> = flatten(&c.tree())
            .into_iter()
            .map(|e| e["label"].clone())
            .collect();
        assert!(labels.contains(&json!("Buy now")), "{labels:?}");

        // A color set changes: only it is read again, and the new color is drawn.
        std::fs::write(
            work.join("DesignKit/Sources/DesignKit/Resources/DesignKit.xcassets/pill.colorset/Contents.json"),
            r#"{"colors":[{"idiom":"universal","color":{"color-space":"srgb","components":{"red":"1.000","green":"0.000","blue":"0.000","alpha":"1.000"}}}]}"#,
        )
        .unwrap();
        c.0.reload();
        let st = c.0.last_open();
        assert_eq!(
            (st.parsed, st.assets.sets_read, st.assets.sets_reused),
            (0, 1, 1)
        );

        // Another target: a new scope, a new index.
        let app = work.join("XcodeShop/XcodeShop/ContentView.swift");
        let data = c.call("open_preview", json!({ "path": app.to_string_lossy() }));
        assert_eq!(data["target"]["name"], "XcodeShop");
        assert_eq!(data["target"]["kind"], "app");
        assert_eq!(data["target"]["project"], "XcodeShop/XcodeShop.xcodeproj");
        assert_eq!(data["reloaded"], false);
        assert_eq!(c.0.last_open().parsed, 4);
        // A file of no target: the folder, as before.
        let notes = work.join("XcodeShop/Scratch/Notes.swift");
        let data = c.call("open_preview", json!({ "path": notes.to_string_lossy() }));
        assert!(data.get("target").is_none(), "{data}");
        assert_eq!(c.0.last_open().files, 7);
    });
}

#[test]
fn sessions_are_independent_and_addressed_by_id() {
    let root = fixture("acceptance/01_two_screen_app");
    let path = format!("{root}/ContentView.swift");
    with_engine(|c| {
        // No session yet: tools explain, `list_sessions` is empty.
        let out = c.try_call("get_ui_tree", json!({}));
        assert_eq!(out.data["error"]["code"], "preview.none");
        assert_eq!(c.call("list_sessions", json!({}))["sessions"], json!([]));
        let first = c.call("open_preview", json!({ "path": path, "root": root }));
        assert_eq!(first["session"], "s1");
        // Without `session` or `new_session`, open_preview reuses the default session.
        let again = c.call("open_preview", json!({ "path": path, "root": root }));
        assert_eq!(
            (again["session"].clone(), again["reloaded"].clone()),
            (json!("s1"), json!(true))
        );
        let second = c.call(
            "open_preview",
            json!({ "path": path, "root": root, "new_session": true }),
        );
        assert_eq!(second["session"], "s2");
        assert_eq!(second["reloaded"], false, "a new session starts fresh");
        // State, environment and generation are per session.
        c.call(
            "type_text",
            json!({ "target": { "id": "titleField" }, "text": "Milk", "session": "s1" }),
        );
        c.call(
            "tap",
            json!({ "target": { "id": "addButton" }, "session": "s1" }),
        );
        c.call(
            "set_environment",
            json!({ "appearance": "dark", "session": "s2" }),
        );
        let labels = |c: &mut Call, s: &str| -> Vec<Json> {
            flatten(&c.call("get_ui_tree", json!({ "session": s })))
                .into_iter()
                .map(|e| e["label"].clone())
                .collect()
        };
        assert!(labels(c, "s1").contains(&json!("Milk")));
        assert!(!labels(c, "s2").contains(&json!("Milk")));
        // The default is the session opened last: s2.
        let tree = c.call("get_ui_tree", json!({}));
        assert_eq!(
            (tree["session"].clone(), tree["appearance"].clone()),
            (json!("s2"), json!("dark"))
        );
        let s1 = c.call("screenshot", json!({ "session": "s1", "scale": 1 }));
        assert_eq!(s1["appearance"], "light");
        let list = c.call("list_sessions", json!({}));
        assert_eq!(list["default"], "s2");
        assert_eq!(list["sessions"][0]["session"], "s1");
        assert_eq!(list["sessions"][0]["default"], false);
        assert_eq!(list["sessions"][1]["appearance"], "dark");
        assert_eq!(list["sessions"][1]["title"], "Tasks");
        // Reopening s1 makes it the default again.
        c.call(
            "open_preview",
            json!({ "path": path, "root": root, "session": "s1" }),
        );
        assert_eq!(c.call("list_sessions", json!({}))["default"], "s1");
        // Unknown sessions are errors listing the open ones.
        let out = c.try_call("tap", json!({ "target": "Add", "session": "s9" }));
        assert_eq!(out.data["error"]["code"], "session.not-found");
        assert_eq!(out.data["error"]["sessions"], json!(["s1", "s2"]));
        let out = c.try_call("open_preview", json!({ "path": path, "session": "s9" }));
        assert_eq!(out.data["error"]["code"], "session.not-found");
        // A failed open in a new session leaves no session behind.
        let out = c.try_call(
            "open_preview",
            json!({ "path": format!("{root}/Missing.swift"), "new_session": true }),
        );
        assert_eq!(out.data["error"]["code"], "file.not-found");
        assert_eq!(c.0.sessions().len(), 2);
        // Closing the default falls back to the session opened before it.
        let closed = c.call("close_session", json!({ "session": "s1" }));
        assert_eq!(
            (closed["closed"].clone(), closed["default"].clone()),
            (json!("s1"), json!("s2"))
        );
        let out = c.try_call("close_session", json!({ "session": "s1" }));
        assert_eq!(out.data["error"]["code"], "session.not-found");
        assert_eq!(c.tree()["session"], "s2");
        // Session numbers are never reused.
        let third = c.call(
            "open_preview",
            json!({ "path": path, "root": root, "new_session": true }),
        );
        assert_eq!(third["session"], "s3");
        // An inline screenshot shows the addressed session.
        let out = c.try_call(
            "reset_state",
            json!({ "session": "s2", "screenshot": true }),
        );
        assert_eq!(out.images.len(), 1);
    });
}

#[test]
fn sessions_of_one_target_share_its_index_and_reload_together() {
    let work = repo().join("target/test-engine-sessions");
    let _ = std::fs::remove_dir_all(&work);
    for p in ["Shop", "DesignKit"] {
        copy_dir(&repo().join("fixtures/projects").join(p), &work.join(p));
    }
    let card = work.join("Shop/Sources/ShopUI/ProductCard.swift");
    let legacy = work.join("Shop/Sources/Legacy/ProductCard.swift");
    with_engine(|c| {
        let open = |c: &mut Call, file: &Path, new: bool| {
            c.call(
                "open_preview",
                json!({ "path": file.to_string_lossy(), "new_session": new }),
            )
        };
        open(c, &card, false);
        assert_eq!(c.0.last_open().parsed, 3);
        // A second window on the same target: its index and resources are not read again.
        let s2 = open(c, &card, true);
        assert_eq!(s2["session"], "s2");
        let st = c.0.last_open();
        assert_eq!((st.parsed, st.assets.sets_read), (0, 0), "{st:?}");
        open(c, &legacy, true);
        assert_eq!(c.0.sessions().len(), 3);

        // An edit of the shared target reloads its two sessions, not the Legacy one, and
        // parses the file once.
        let source = std::fs::read_to_string(&card).unwrap();
        std::fs::write(&card, source.replace("Add to cart", "Buy now")).unwrap();
        assert_eq!(
            c.0.sessions_affected_by(std::slice::from_ref(&card)),
            [
                swiftpeek_protocol::SessionId(1),
                swiftpeek_protocol::SessionId(2)
            ]
        );
        let reloaded = c.0.reload_changed(std::slice::from_ref(&card));
        let ids: Vec<String> = reloaded.iter().map(|(id, _)| id.to_string()).collect();
        assert_eq!(ids, ["s1", "s2"]);
        assert!(
            reloaded
                .iter()
                .all(|(_, o)| !o.is_error && o.data["reloaded"] == true)
        );
        let st = c.0.last_open();
        assert_eq!(
            (st.parsed, st.assets.dirs, st.assets.sets_read),
            (0, 0, 0),
            "the second session reuses the batch's refresh: {st:?}"
        );
        for s in ["s1", "s2"] {
            let labels: Vec<Json> = flatten(&c.call("get_ui_tree", json!({ "session": s })))
                .into_iter()
                .map(|e| e["label"].clone())
                .collect();
            assert!(labels.contains(&json!("Buy now")), "{s}: {labels:?}");
        }
        // The Legacy target only reloads for its own files; a manifest change reaches all.
        assert_eq!(
            c.0.sessions_affected_by(std::slice::from_ref(&legacy)),
            [swiftpeek_protocol::SessionId(3)]
        );
        assert_eq!(
            c.0.sessions_affected_by(&[work.join("Shop/Package.swift")])
                .len(),
            3
        );
        assert!(
            c.0.sessions_affected_by(&[work.join("Shop/README.md")])
                .is_empty()
        );
        assert_eq!(
            c.0.sessions_affected_by(&[]).len(),
            3,
            "overflow: everything"
        );
        // An unchanged reload of everything parses nothing.
        let all = c.0.reload_changed(&[]);
        assert_eq!(all.len(), 3);
        assert_eq!(c.0.last_open().parsed, 0);
    });
}

#[test]
fn a_person_opening_a_file_gets_the_window_showing_it() {
    let root = fixture("acceptance/01_two_screen_app");
    let first = format!("{root}/ContentView.swift");
    let second = fixture("acceptance/02_unsupported_apis/StoreView.swift");
    with_engine(|c| {
        // The app's empty window is session s1: the first file goes there.
        let empty = c.0.new_session();
        assert_eq!(empty.to_string(), "s1");
        let out = c.0.open_for_person(&first);
        assert_eq!(out.data["session"], "s1", "{}", out.summary);
        // Another file: a new window.
        let out = c.0.open_for_person(&second);
        assert_eq!(out.data["session"], "s2", "{}", out.summary);
        // The first file again: its window, reloaded, becomes the default.
        let out = c.0.open_for_person(&first);
        assert_eq!(out.data["session"], "s1");
        assert_eq!(out.data["reloaded"], true);
        assert_eq!(
            c.0.default_session().map(|s| s.to_string()).as_deref(),
            Some("s1")
        );
        assert_eq!(c.0.sessions().len(), 2);
        // Window views and input are per session.
        let v2 = c.0.view_of(swiftpeek_protocol::SessionId(2)).unwrap();
        assert_eq!(v2.session.to_string(), "s2");
        assert!(v2.list.is_some());
        assert!(c.0.view_of(swiftpeek_protocol::SessionId(7)).is_none());
        let out = c.0.input_to(
            swiftpeek_protocol::SessionId(7),
            crate::Input::Key(swiftpeek_protocol::KeyName::Return),
        );
        assert_eq!(out.data["error"]["code"], "session.not-found");
        assert!(c.0.close_session(swiftpeek_protocol::SessionId(2)));
        assert_eq!(c.0.sessions().len(), 1);
    });
}
