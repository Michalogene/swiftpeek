//! Wire format of the IPC between `swiftpeek mcp` (the bridge) or a second `swiftpeek`
//! process and the running app (ADR-0012): one JSON object per line over a named pipe.
//!
//! The client sends [`ClientMsg`]s; the app answers each with one line: a [`Hello`] for
//! [`ClientMsg::Hello`], an [`Outcome`] for the others. Tool calls travel as the tool name and
//! its raw arguments, so the app parses them with [`crate::parse_request`] exactly like the
//! headless server does. Images are base64 PNGs.

use serde_json::{Map, Value as Json, json};

use crate::{Outcome, Png, base64_decode, base64_encode};

/// Version of this wire format (a bridge and an app of different versions refuse each
/// other through [`Hello`]).
pub const WIRE_VERSION: u64 = 2;

/// A message to the app.
#[derive(Debug, Clone, PartialEq)]
pub enum ClientMsg {
    /// Who are you? Answered with a [`Hello`].
    Hello,
    /// A tool call: the MCP tool name and its arguments.
    Call {
        /// Tool name (`tap`, `open_preview`…).
        tool: String,
        /// Arguments (a JSON object or `null`).
        arguments: Json,
        /// Bring the window to the front (a `swiftpeek <file>` started by a person).
        show: bool,
    },
    /// Show a file to the person (`swiftpeek <file>`): in the window already showing it, else
    /// in the empty window, else in a new window; that window comes to the front.
    Open {
        /// The `.swift` file (absolute).
        path: String,
    },
    /// Bring the window to the front.
    Show,
    /// Close the app (`swiftpeek quit`).
    Quit,
}

/// The app's answer to [`ClientMsg::Hello`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hello {
    /// `swiftpeek` version of the app.
    pub version: String,
    /// Wire format version.
    pub wire: u64,
    /// Process id of the app.
    pub pid: u32,
}

/// Encodes a client message (one line, without the newline).
#[must_use]
pub fn encode_client(msg: &ClientMsg) -> String {
    match msg {
        ClientMsg::Hello => json!({ "op": "hello", "wire": WIRE_VERSION }),
        ClientMsg::Call {
            tool,
            arguments,
            show,
        } => json!({ "op": "call", "tool": tool, "arguments": arguments, "show": show }),
        ClientMsg::Open { path } => json!({ "op": "open", "path": path }),
        ClientMsg::Show => json!({ "op": "show" }),
        ClientMsg::Quit => json!({ "op": "quit" }),
    }
    .to_string()
}

/// Decodes a client message.
///
/// # Errors
/// A message when the line is not a valid client message.
pub fn decode_client(line: &str) -> Result<ClientMsg, String> {
    let v: Json = serde_json::from_str(line).map_err(|e| format!("invalid JSON: {e}"))?;
    let op = v.get("op").and_then(Json::as_str).unwrap_or_default();
    match op {
        "hello" => Ok(ClientMsg::Hello),
        "show" => Ok(ClientMsg::Show),
        "quit" => Ok(ClientMsg::Quit),
        "open" => Ok(ClientMsg::Open {
            path: v
                .get("path")
                .and_then(Json::as_str)
                .ok_or("`open` requires `path`")?
                .to_owned(),
        }),
        "call" => {
            let tool = v
                .get("tool")
                .and_then(Json::as_str)
                .ok_or("`call` requires `tool`")?
                .to_owned();
            let arguments = v.get("arguments").cloned().unwrap_or(Json::Null);
            let show = v.get("show").and_then(Json::as_bool).unwrap_or(false);
            Ok(ClientMsg::Call {
                tool,
                arguments,
                show,
            })
        }
        other => Err(format!("unknown operation `{other}`")),
    }
}

/// Encodes the app's hello.
#[must_use]
pub fn encode_hello(h: &Hello) -> String {
    json!({ "op": "hello", "app": "swiftpeek", "version": h.version, "wire": h.wire, "pid": h.pid })
        .to_string()
}

/// Decodes the app's hello.
///
/// # Errors
/// A message when the line is not a hello of a SwiftPeek app.
pub fn decode_hello(line: &str) -> Result<Hello, String> {
    let v: Json = serde_json::from_str(line).map_err(|e| format!("invalid JSON: {e}"))?;
    if v.get("app").and_then(Json::as_str) != Some("swiftpeek") {
        return Err("not a SwiftPeek app".to_owned());
    }
    Ok(Hello {
        version: v
            .get("version")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_owned(),
        wire: v.get("wire").and_then(Json::as_u64).unwrap_or(0),
        pid: v
            .get("pid")
            .and_then(Json::as_u64)
            .and_then(|p| u32::try_from(p).ok())
            .unwrap_or(0),
    })
}

/// Encodes an outcome (one line).
#[must_use]
pub fn encode_outcome(out: &Outcome) -> String {
    let images: Vec<Json> = out
        .images
        .iter()
        .map(|i| json!({ "label": i.label, "png": base64_encode(&i.bytes) }))
        .collect();
    let mut m = Map::new();
    m.insert("summary".into(), Json::from(out.summary.as_str()));
    m.insert("data".into(), out.data.clone());
    m.insert("images".into(), Json::Array(images));
    m.insert("isError".into(), Json::Bool(out.is_error));
    Json::Object(m).to_string()
}

/// Decodes an outcome.
///
/// # Errors
/// A message when the line is not an outcome.
pub fn decode_outcome(line: &str) -> Result<Outcome, String> {
    let v: Json = serde_json::from_str(line).map_err(|e| format!("invalid JSON: {e}"))?;
    let summary = v
        .get("summary")
        .and_then(Json::as_str)
        .ok_or("an outcome requires `summary`")?
        .to_owned();
    let mut images = Vec::new();
    for img in v
        .get("images")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
    {
        let label = img
            .get("label")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_owned();
        let bytes = img
            .get("png")
            .and_then(Json::as_str)
            .and_then(base64_decode)
            .ok_or("an image requires valid base64 `png`")?;
        images.push(Png { label, bytes });
    }
    Ok(Outcome {
        summary,
        data: v.get("data").cloned().unwrap_or_else(|| json!({})),
        images,
        is_error: v.get("isError").and_then(Json::as_bool).unwrap_or(false),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_messages_round_trip() {
        for msg in [
            ClientMsg::Hello,
            ClientMsg::Show,
            ClientMsg::Quit,
            ClientMsg::Open {
                path: "C:/p/A.swift".into(),
            },
            ClientMsg::Call {
                tool: "tap".into(),
                arguments: json!({ "target": { "id": "add" }, "screenshot": true }),
                show: false,
            },
            ClientMsg::Call {
                tool: "open_preview".into(),
                arguments: json!({ "path": "C:\\a b\\ContentView.swift" }),
                show: true,
            },
        ] {
            let line = encode_client(&msg);
            assert!(!line.contains('\n'));
            assert_eq!(decode_client(&line), Ok(msg));
        }
        assert!(decode_client("{\"op\":\"nope\"}").is_err());
        assert!(decode_client("{\"op\":\"call\"}").is_err());
        assert!(decode_client("not json").is_err());
    }

    #[test]
    fn outcomes_round_trip() {
        let mut out = Outcome::ok("Tapped \"Add\".\nsecond line", json!({ "generation": 3 }));
        out.images.push(Png {
            label: "light".into(),
            bytes: vec![0x89, b'P', b'N', b'G', 0, 255, 10, 13],
        });
        let line = encode_outcome(&out);
        assert!(!line.contains('\n'));
        assert_eq!(decode_outcome(&line), Ok(out));
        let err = Outcome::error("target.not-found", "No element", json!({ "x": 1 }));
        assert_eq!(decode_outcome(&encode_outcome(&err)), Ok(err));
        assert!(decode_outcome("{}").is_err());
        assert!(
            decode_outcome("{\"summary\":\"s\",\"images\":[{\"label\":\"l\",\"png\":\"%%\"}]}")
                .is_err()
        );
    }

    #[test]
    fn hello_round_trips() {
        let h = Hello {
            version: "0.0.1".into(),
            wire: WIRE_VERSION,
            pid: 4242,
        };
        assert_eq!(decode_hello(&encode_hello(&h)), Ok(h));
        assert!(decode_hello("{\"app\":\"other\"}").is_err());
    }
}
