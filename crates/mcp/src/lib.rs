//! MCP stdio server (synchronous JSON-RPC, no async runtime; ADR-0011).
//!
//! Messages are newline-delimited JSON-RPC 2.0 objects on stdin / stdout; nothing else is ever
//! written to stdout. Requests are handled one at a time, in order: each tool call is parsed
//! into a [`swiftpeek_protocol::Request`] and handed to a [`Backend`] (the engine actor in
//! `swiftpeek mcp --headless`, the window app's pipe in Stage 8), whose
//! [`swiftpeek_protocol::Outcome`] becomes the tool result: a text block (summary + JSON), the
//! PNG images, `structuredContent` and `isError`.
//!
//! Both protocol eras are served:
//! - **2024-11-05 … 2025-11-25** — `initialize` negotiates the version (the client's when it is
//!   supported, else the latest of these), then `tools/list` / `tools/call`, `ping`.
//! - **2026-07-28** (stateless) — no handshake: each request names its version in
//!   `params._meta["io.modelcontextprotocol/protocolVersion"]`; `server/discover` replaces
//!   `initialize`; results carry `resultType`; an unknown version is answered with error
//!   `-32022` listing the supported ones.

#![forbid(unsafe_code)]

use std::io::{BufRead, Write};

use serde_json::{Map, Value as Json, json};
use swiftpeek_protocol::{Outcome, Request, base64_encode, parse_request, tool_specs};

/// Name of this crate, used by `swiftpeek --version --verbose` and diagnostics.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// The stateless protocol revision.
pub const MODERN_VERSION: &str = "2026-07-28";
/// Handshake-era revisions, newest first.
pub const LEGACY_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
/// Key of the per-request protocol version (2026-07-28).
const VERSION_META: &str = "io.modelcontextprotocol/protocolVersion";
/// Largest message accepted (bytes); longer lines are rejected without being parsed.
pub const MAX_MESSAGE: usize = 32 * 1024 * 1024;

/// How long clients may cache `tools/list` and `server/discover` (ms).
const TTL_MS: u64 = 3_600_000;

/// JSON-RPC error codes.
mod code {
    pub(crate) const PARSE: i64 = -32700;
    pub(crate) const INVALID_REQUEST: i64 = -32600;
    pub(crate) const METHOD_NOT_FOUND: i64 = -32601;
    pub(crate) const INVALID_PARAMS: i64 = -32602;
    pub(crate) const UNSUPPORTED_VERSION: i64 = -32022;
}

const INSTRUCTIONS: &str = "SwiftPeek previews SwiftUI screens on a simulated iPhone, without a Mac. Loop: open_preview {path} → screenshot {appearance: \"both\"} → get_ui_tree (elements with refs like e12, roles, labels, ids, frames) → tap / drag / type_text / scroll / navigate_back (each settles and returns a UI diff; add screenshot: true to see the result) → get_diagnostics. Unsupported APIs (UIKit views, MapKit…) render as placeholders and are reported as diagnostics; the rest of the screen stays interactive. After editing a file, call open_preview again to reload it (the window app also reloads on save, keeping view state). Several previews side by side: open_preview {path, new_session: true} returns a new session id (\"s2\"); pass session to the other tools (default: the session opened last); list_sessions / close_session manage them.";

/// Executes tool requests.
pub trait Backend {
    /// Executes `req`.
    fn call(&mut self, req: Request) -> Outcome;

    /// Executes the tool call `tool` / `arguments`, already validated and parsed as `req`.
    /// The default runs `req`; the `swiftpeek mcp` bridge forwards the raw call to the app,
    /// which parses it again with the same code.
    fn call_tool(&mut self, tool: &str, arguments: &Json, req: Request) -> Outcome {
        let _ = (tool, arguments);
        self.call(req)
    }
}

impl<F: FnMut(Request) -> Outcome> Backend for F {
    fn call(&mut self, req: Request) -> Outcome {
        self(req)
    }
}

/// The protocol state of one stdio connection.
#[derive(Debug)]
pub struct Server<B> {
    backend: B,
    /// Version agreed by `initialize` (handshake era).
    negotiated: Option<String>,
    name: String,
    version: String,
}

impl<B: Backend> Server<B> {
    /// A server answering tool calls with `backend`; `version` is reported as the server's.
    pub fn new(backend: B, version: &str) -> Self {
        Self {
            backend,
            negotiated: None,
            name: "swiftpeek".to_owned(),
            version: version.to_owned(),
        }
    }

    /// The version agreed by `initialize`, if any.
    #[must_use]
    pub fn negotiated(&self) -> Option<&str> {
        self.negotiated.as_deref()
    }

    /// Handles one line of input: the response to write, if any (notifications and client
    /// responses get none).
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        let line = line.trim();
        if line.is_empty() {
            return None;
        }
        let response = match serde_json::from_str::<Json>(line) {
            Ok(msg) => self.handle(msg)?,
            Err(e) => error(Json::Null, code::PARSE, &format!("Parse error: {e}"), None),
        };
        Some(response.to_string())
    }

    /// Handles one message (or a batch).
    pub fn handle(&mut self, msg: Json) -> Option<Json> {
        match msg {
            Json::Array(items) => {
                if items.is_empty() {
                    return Some(error(
                        Json::Null,
                        code::INVALID_REQUEST,
                        "Empty batch",
                        None,
                    ));
                }
                let out: Vec<Json> = items.into_iter().filter_map(|m| self.handle(m)).collect();
                (!out.is_empty()).then_some(Json::Array(out))
            }
            Json::Object(m) => self.handle_object(m),
            _ => Some(error(
                Json::Null,
                code::INVALID_REQUEST,
                "A JSON-RPC message must be an object",
                None,
            )),
        }
    }

    fn handle_object(&mut self, m: Map<String, Json>) -> Option<Json> {
        let id = m.get("id").cloned();
        let Some(method) = m.get("method").and_then(Json::as_str) else {
            // A response from the client (the server sends no requests): nothing to answer.
            if m.contains_key("result") || m.contains_key("error") {
                return None;
            }
            return Some(error(
                id.unwrap_or(Json::Null),
                code::INVALID_REQUEST,
                "Missing `method`",
                None,
            ));
        };
        let Some(id) = id else {
            // Notifications (`notifications/initialized`, `notifications/cancelled`…): the
            // server is synchronous, nothing to do.
            return None;
        };
        if !matches!(id, Json::String(_) | Json::Number(_)) {
            return Some(error(
                Json::Null,
                code::INVALID_REQUEST,
                "`id` must be a string or a number",
                None,
            ));
        }
        let params = m.get("params").cloned().unwrap_or(Json::Null);
        if !matches!(params, Json::Object(_) | Json::Null) {
            return Some(error(
                id,
                code::INVALID_PARAMS,
                "`params` must be an object",
                None,
            ));
        }
        // 2026-07-28: the version travels with every request.
        let requested = params
            .get("_meta")
            .and_then(|meta| meta.get(VERSION_META))
            .map(|v| v.as_str().unwrap_or_default().to_owned());
        let modern = match &requested {
            None => false,
            Some(v) if v == MODERN_VERSION => true,
            Some(v) if LEGACY_VERSIONS.contains(&v.as_str()) => false,
            Some(v) => {
                return Some(error(
                    id,
                    code::UNSUPPORTED_VERSION,
                    "Unsupported protocol version",
                    Some(json!({ "supported": all_versions(), "requested": v })),
                ));
            }
        };
        let result = match method {
            "initialize" => Ok(self.initialize(&params)),
            "ping" => Ok(json!({})),
            "server/discover" => Ok(self.discover()),
            "tools/list" => {
                let mut r = json!({ "tools": tool_specs() });
                if modern && let Json::Object(o) = &mut r {
                    o.insert("ttlMs".into(), Json::from(TTL_MS));
                    o.insert("cacheScope".into(), Json::from("public"));
                }
                Ok(r)
            }
            "tools/call" => self.tools_call(&params),
            other => Err((code::METHOD_NOT_FOUND, format!("Method not found: {other}"))),
        };
        Some(match result {
            Ok(mut r) => {
                if modern && let Json::Object(o) = &mut r {
                    o.insert("resultType".into(), Json::from("complete"));
                }
                json!({ "jsonrpc": "2.0", "id": id, "result": r })
            }
            Err((c, msg)) => error(id, c, &msg, None),
        })
    }

    fn server_info(&self) -> Json {
        json!({ "name": self.name, "title": "SwiftPeek", "version": self.version })
    }

    fn initialize(&mut self, params: &Json) -> Json {
        let asked = params
            .get("protocolVersion")
            .and_then(Json::as_str)
            .unwrap_or_default();
        let version = if LEGACY_VERSIONS.contains(&asked) {
            asked
        } else {
            LEGACY_VERSIONS.first().copied().unwrap_or("2025-11-25")
        };
        self.negotiated = Some(version.to_owned());
        json!({
            "protocolVersion": version,
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": self.server_info(),
            "instructions": INSTRUCTIONS,
        })
    }

    fn discover(&self) -> Json {
        json!({
            "supportedVersions": all_versions(),
            "capabilities": { "tools": {} },
            "instructions": INSTRUCTIONS,
            "ttlMs": TTL_MS,
            "cacheScope": "public",
            "_meta": { "io.modelcontextprotocol/serverInfo": self.server_info() },
        })
    }

    fn tools_call(&mut self, params: &Json) -> Result<Json, (i64, String)> {
        let Some(name) = params.get("name").and_then(Json::as_str) else {
            return Err((
                code::INVALID_PARAMS,
                "`tools/call` requires `name`".to_owned(),
            ));
        };
        let args = params.get("arguments").cloned().unwrap_or(Json::Null);
        match parse_request(name, &args) {
            Ok(req) => Ok(tool_result(&self.backend.call_tool(name, &args, req))),
            Err(e) if e.unknown_tool => Err((code::INVALID_PARAMS, e.message)),
            // Bad arguments are a tool execution error the model can correct.
            Err(e) => Ok(tool_result(&Outcome::error(
                "arguments.invalid",
                e.message,
                json!({}),
            ))),
        }
    }
}

/// Every supported revision, newest first.
fn all_versions() -> Vec<&'static str> {
    std::iter::once(MODERN_VERSION)
        .chain(LEGACY_VERSIONS.iter().copied())
        .collect()
}

/// A tool result: text (summary, then the structured data as JSON), images,
/// `structuredContent`, `isError`.
#[must_use]
pub fn tool_result(out: &Outcome) -> Json {
    let mut content = vec![json!({
        "type": "text",
        "text": format!("{}\n{}", out.summary, out.data),
    })];
    for img in &out.images {
        content.push(json!({
            "type": "image",
            "data": base64_encode(&img.bytes),
            "mimeType": "image/png",
        }));
    }
    json!({
        "content": content,
        "structuredContent": out.data,
        "isError": out.is_error,
    })
}

fn error(id: Json, code: i64, message: &str, data: Option<Json>) -> Json {
    let mut e = Map::new();
    e.insert("code".into(), Json::from(code));
    e.insert("message".into(), Json::from(message));
    if let Some(d) = data {
        e.insert("data".into(), d);
    }
    json!({ "jsonrpc": "2.0", "id": id, "error": Json::Object(e) })
}

/// Serves MCP on `input` / `output` until the input ends (the client closed stdin).
///
/// # Errors
/// I/O errors of `input` or `output`.
pub fn serve<R: BufRead, W: Write, B: Backend>(
    mut input: R,
    mut output: W,
    backend: B,
    version: &str,
) -> std::io::Result<()> {
    let mut server = Server::new(backend, version);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let n = read_message(&mut input, &mut buf)?;
        if n == 0 {
            return Ok(());
        }
        let response = if buf.len() > MAX_MESSAGE {
            Some(error(Json::Null, code::INVALID_REQUEST, "Message too large", None).to_string())
        } else {
            match std::str::from_utf8(&buf) {
                Ok(line) => server.handle_line(line),
                Err(_) => Some(
                    error(Json::Null, code::PARSE, "Parse error: invalid UTF-8", None).to_string(),
                ),
            }
        };
        if let Some(r) = response {
            output.write_all(r.as_bytes())?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
}

/// Reads one line into `buf` (without its newline), keeping at most `MAX_MESSAGE + 1`
/// bytes of an over-long line. Returns the number of bytes consumed (0 at the end).
fn read_message<R: BufRead>(input: &mut R, buf: &mut Vec<u8>) -> std::io::Result<usize> {
    let mut consumed = 0;
    loop {
        let chunk = input.fill_buf()?;
        if chunk.is_empty() {
            return Ok(consumed);
        }
        let (part, done) = match chunk.iter().position(|&b| b == b'\n') {
            Some(i) => (chunk.get(..i).unwrap_or_default(), Some(i + 1)),
            None => (chunk, None),
        };
        if buf.len() <= MAX_MESSAGE {
            let room = MAX_MESSAGE + 1 - buf.len();
            buf.extend_from_slice(part.get(..part.len().min(room)).unwrap_or_default());
        }
        let used = done.unwrap_or(chunk.len());
        input.consume(used);
        consumed += used;
        if done.is_some() {
            if buf.last() == Some(&b'\r') {
                buf.pop();
            }
            return Ok(consumed);
        }
    }
}

#[cfg(test)]
mod tests;
