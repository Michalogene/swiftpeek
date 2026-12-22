//! The MCP tools: names, descriptions and input schemas (ARCHITECTURE §4.10). The order is
//! the order of `tools/list` (deterministic).

use serde_json::{Value as Json, json};

/// Tool names, in `tools/list` order.
pub const TOOL_NAMES: &[&str] = &[
    "open_preview",
    "screenshot",
    "get_ui_tree",
    "tap",
    "type_text",
    "press_key",
    "scroll",
    "drag",
    "navigate_back",
    "set_environment",
    "get_diagnostics",
    "reset_state",
    "list_sessions",
    "close_session",
    "capabilities",
];

fn target_schema(what: &str) -> Json {
    json!({
        "description": format!(
            "{what}: an element ref from get_ui_tree (\"e12\"), {{\"id\": accessibilityIdentifier}}, {{\"text\": visible text}}, {{\"role\": \"button\", \"name\": label}} or {{\"point\": {{\"x\": 120, \"y\": 300}}}} in points. A plain string other than a ref is a text. Several matches are an error listing the candidates."
        ),
        "anyOf": [{ "type": "string" }, { "type": "object" }]
    })
}

fn shot() -> Json {
    json!({
        "type": "boolean",
        "description": "Also return a PNG screenshot of the resulting state (saves a round trip)."
    })
}

fn session() -> Json {
    json!({
        "type": "string",
        "pattern": "^s[0-9]+$",
        "description": "The session to act on (\"s1\", returned by open_preview). Default: the session opened last."
    })
}

fn tool(name: &str, title: &str, description: &str, properties: Json, required: &[&str]) -> Json {
    // Every tool but `capabilities` and `list_sessions` addresses a session.
    let mut properties = properties;
    if !matches!(name, "capabilities" | "list_sessions")
        && let Json::Object(m) = &mut properties
    {
        m.insert("session".to_owned(), session());
    }
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false
        }
    })
}

/// The tool definitions of `tools/list`.
#[must_use]
pub fn tool_specs() -> Vec<Json> {
    vec![
        tool(
            "open_preview",
            "Open preview",
            "Open a SwiftUI preview (#Preview / PreviewProvider) of a .swift file and render it on a simulated iPhone. Returns the file's previews, the active one, a diagnostics summary and the generation number. Call it again after editing the file to reload (a file that no longer parses keeps the last good render, with stale: true). Typical loop: open_preview → screenshot {appearance: both} → get_ui_tree → tap / type_text → get_diagnostics. The result names its session (\"s1\"); without `session` or `new_session` the preview opens in the default session (the one opened last), replacing what it showed. new_session: true opens a second preview side by side (its own state, refs, generation and environment; another window in the app); pass `session` to the other tools to address it.",
            json!({
                "path": { "type": "string", "description": "The .swift file (absolute, or relative to the server's working directory)." },
                "preview": { "anyOf": [{ "type": "integer", "minimum": 0 }, { "type": "string" }], "description": "Preview index (from 0) or name. Default: the first preview." },
                "view": { "type": "string", "description": "A View type to show when the file has no preview (e.g. ContentView)." },
                "root": { "type": "string", "description": "Project root (default: the nearest directory with Package.swift, *.xcodeproj or .git)." },
                "new_session": { "type": "boolean", "description": "Open in a new session (a new window in the app) instead of the default or given one." },
                "screenshot": shot()
            }),
            &["path"],
        ),
        tool(
            "screenshot",
            "Screenshot",
            "PNG screenshot of the current state of the preview (status bar and home indicator included). appearance: both returns a light and a dark image of the same state.",
            json!({
                "appearance": { "type": "string", "enum": ["current", "light", "dark", "both"], "description": "Default: current." },
                "scale": { "type": "number", "minimum": 0.5, "maximum": 3, "description": "Pixels per point. Default 2 (the device is 3x)." },
                "frame": { "type": "boolean", "description": "Draw a device frame (bezel, side buttons, shadow, transparent background) around the screen. Default false." }
            }),
            &[],
        ),
        tool(
            "get_ui_tree",
            "Get UI tree",
            "The semantic UI tree of the screen: elements with a stable ref (e12), role (button, link, text, textField, toggle, image, list, navigation…), label and value (an .accessibilityLabel / .accessibilityValue wins over the text shown), hint and traits when set, accessibility id, frame in points [x, y, width, height] (the layout frame), visibleFrame when only part of it is drawn (cut by .clipped(), a scroll view or the screen), offscreen: true when none of it is (scrolled out or clipped away), and enabled state; plus the navigation stacks and presentations (sheets, alerts, menus). Refs stay stable while the view's identity is stable.",
            json!({
                "root": target_schema("Only the subtree of this element"),
                "depth": { "type": "integer", "minimum": 0, "description": "Most levels below the root." },
                "include": { "type": "array", "items": { "type": "string", "enum": ["frames", "hidden", "state", "source", "nodes", "accessibility"] }, "description": "Optional parts (default [\"frames\"]): frames, hidden elements, raw view properties (state), source locations, the raw layout nodes, the accessibility inspector (VoiceOver stops in order with what VoiceOver says and issues: no-label, symbol-label, small-target)." }
            }),
            &[],
        ),
        tool(
            "tap",
            "Tap",
            "Tap an element (button, link, toggle, tab, row, text field…) or a point. The action runs and the preview settles (tasks, timers and scrolling finish on a virtual clock) before the answer: a compact UI diff, new diagnostics and the new generation. count: 2 double-taps (onTapGesture(count: 2)); duration presses that long, on the virtual clock (onLongPressGesture, LongPressGesture).",
            json!({
                "target": target_schema("What to tap"),
                "count": { "type": "integer", "minimum": 1, "maximum": 3, "description": "Taps in a row. Default 1." },
                "duration": { "type": "number", "minimum": 0, "maximum": 60, "description": "Hold for this many seconds (a long press)." },
                "screenshot": shot()
            }),
            &["target"],
        ),
        tool(
            "type_text",
            "Type text",
            "Type into a TextField / SecureField / TextEditor / search field (focusing it), at its caret. replace clears it first; submit presses return after typing (runs onSubmit).",
            json!({
                "target": target_schema("The field (default: the focused one)"),
                "text": { "type": "string" },
                "replace": { "type": "boolean", "description": "Clear the field first." },
                "submit": { "type": "boolean", "description": "Press return after typing." },
                "screenshot": shot()
            }),
            &["text"],
        ),
        tool(
            "press_key",
            "Press key",
            "Press a key in the focused text field. escape ends editing (and goes back when no field is focused); return submits.",
            json!({
                "key": { "type": "string", "enum": ["return", "escape", "backspace", "delete", "left", "right", "home", "end"] },
                "screenshot": shot()
            }),
            &["key"],
        ),
        tool(
            "scroll",
            "Scroll",
            "Scroll a ScrollView or List: by direction (down reveals content below) and amount in points, or until the element `to` is fully visible.",
            json!({
                "target": target_schema("The scroll view or an element inside it (default: the largest scroll view on screen)"),
                "direction": { "type": "string", "enum": ["up", "down", "left", "right"] },
                "amount": { "type": "number", "exclusiveMinimum": 0, "description": "Points (default: 80% of the scroll view)." },
                "to": target_schema("Scroll until this element is visible"),
                "screenshot": shot()
            }),
            &[],
        ),
        tool(
            "drag",
            "Drag",
            "Drag a finger from an element (its centre) or a point to another element or point, or by a distance: drives DragGesture (onChanged on every step, then onEnded; @GestureState resets), scrolls the scroll view under the finger otherwise, and a pull of 60 pt or more on a scroll view at its top runs refreshable. With hold 0.5, lifts a draggable view (gestures: draggable / onDrag in the UI tree) and drops it where the finger ends (dropDestination / onDrop). Each step is one frame of virtual time. Answers like tap.",
            json!({
                "from": target_schema("Where the finger goes down"),
                "to": target_schema("Where it ends (an element's centre or {\"point\": …})"),
                "by": { "type": "object", "properties": { "dx": { "type": "number" }, "dy": { "type": "number" } }, "additionalProperties": false, "description": "Instead of to: the distance in points (positive dy moves down)." },
                "steps": { "type": "integer", "minimum": 1, "maximum": 120, "description": "Moves along the way. Default: one per 10 pt, 2 to 30." },
                "hold": { "type": "number", "minimum": 0, "maximum": 10, "description": "Seconds the finger rests before it moves; 0.5 or more lifts a draggable view (drag and drop). Default 0." },
                "screenshot": shot()
            }),
            &["from"],
        ),
        tool(
            "navigate_back",
            "Navigate back",
            "Close the open menu or the top presentation (sheet, alert, dialog), else pop the visible navigation stack.",
            json!({ "screenshot": shot() }),
            &[],
        ),
        tool(
            "set_environment",
            "Set environment",
            "Change the device, its orientation, the appearance (light / dark), the Dynamic Type size, the locale, the layout direction or the iOS look (theme). View state is kept.",
            json!({
                "device": { "type": "string", "description": "Device id, see capabilities (iphone-16-pro, iphone-se-3, iphone-16e, iphone-17-pro, iphone-17-pro-max, iphone-air)." },
                "appearance": { "type": "string", "enum": ["light", "dark"] },
                "orientation": { "type": "string", "enum": ["portrait", "landscape"] },
                "dynamic_type": {
                    "type": "string",
                    "enum": ["xSmall", "small", "medium", "large", "xLarge", "xxLarge", "xxxLarge", "accessibility1", "accessibility2", "accessibility3", "accessibility4", "accessibility5"],
                    "description": "Dynamic Type size (default `large`)."
                },
                "locale": { "type": "string", "description": "Locale identifier, see capabilities (en_US, en_GB, fr_FR, de_DE, es_ES, it_IT, pt_BR, ja_JP, ar, he_IL). Formats numbers and dates; Arabic and Hebrew also turn the layout right to left." },
                "layout_direction": { "type": "string", "enum": ["leftToRight", "rightToLeft"], "description": "Mirror the screen (default: the locale's direction)." },
                "theme": { "type": "string", "enum": ["auto", "ios18", "ios26"], "description": "iOS look of the bars and controls: `ios26` (Liquid Glass, approximated without blur) or `ios18`; `auto` (default) follows the device (iOS 26 on the iPhone 17 family and Air)." },
                "screenshot": shot()
            }),
            &[],
        ),
        tool(
            "get_diagnostics",
            "Get diagnostics",
            "Structured diagnostics of the project and the current render: code, severity, category, message, file, range (1-based lines and columns), hint, and the ref of the element they concern. Unsupported APIs (UIKit views, MapKit…), missing assets and runtime faults are reported here while the rest of the screen keeps rendering. Category hig holds Human Interface Guidelines checks of the screen as rendered (touch targets under 44×44 pt, content under the Dynamic Island / status bar / home indicator, offscreen content, low text contrast measured on the pixels, truncated text, overlaps), each with the element ref and the frame concerned; they are computed when asked for here, not in action diffs.",
            json!({
                "severity": { "type": "string", "enum": ["error", "warning", "info"], "description": "Minimum severity." },
                "category": {
                    "description": "Only these categories (one or an array).",
                    "anyOf": [
                        { "type": "string", "enum": ["syntax", "semantic", "runtime", "layout", "asset", "hig"] },
                        { "type": "array", "items": { "type": "string", "enum": ["syntax", "semantic", "runtime", "layout", "asset", "hig"] } }
                    ]
                },
                "code": { "type": "string", "description": "Only this code or code prefix (hig.contrast, hig.touch-target, runtime.)." },
                "element": { "type": "string", "description": "Only diagnostics about this element ref (e12)." }
            }),
            &[],
        ),
        tool(
            "reset_state",
            "Reset state",
            "Forget all view state (@State, navigation, focus, scroll offsets), as a fresh launch of the preview.",
            json!({ "screenshot": shot() }),
            &[],
        ),
        tool(
            "list_sessions",
            "List sessions",
            "The open preview sessions: id, file, preview, screen title, device, appearance, generation, and which one is the default (the session opened last, used when a tool gets no `session`).",
            json!({}),
            &[],
        ),
        tool(
            "close_session",
            "Close session",
            "Close a preview session (its window in the app). The default becomes the session opened last among the others.",
            json!({}),
            &["session"],
        ),
        tool(
            "capabilities",
            "Capabilities",
            "What this SwiftPeek build supports: version, devices, appearances, supported and stubbed modules, SwiftUI views and modifiers, SF Symbol coverage.",
            json!({}),
            &[],
        ),
    ]
}
