//! Shared command / response types for the MCP server and the IPC bridge (ADR-0011).
//!
//! An agent's tool call (`tap { "target": { "id": "addButton" } }`) is parsed once, here, into
//! a typed [`Request`]; the engine executes it and answers an [`Outcome`]: a one-line summary,
//! structured JSON data, optional PNG images and an error flag. The MCP server (stdio) and the
//! Stage 8 named-pipe bridge both carry these types, so a tool behaves the same in headless
//! mode and against the window.
//!
//! Parsing is strict (unknown arguments are rejected with the list of accepted ones) so that
//! an agent's typo is reported instead of silently ignored.

#![forbid(unsafe_code)]

mod base64;
mod tools;
pub mod wire;

pub use serde_json::{Map, Value as Json, json};

pub use crate::base64::{decode as base64_decode, encode as base64_encode};
pub use crate::tools::{TOOL_NAMES, tool_specs};

/// Name of this crate, used by `swiftpeek --version --verbose` and diagnostics.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// A preview session of the engine (`s1`, `s2`…): one open preview with its own view state,
/// element refs, generation and environment. The window app shows one window per session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionId(pub u32);

impl SessionId {
    /// Parses `s<digits>` (`s1`, `s12`); `None` otherwise.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        let digits = s.strip_prefix('s')?;
        if digits.is_empty() || digits.len() > 9 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok().filter(|&n| n > 0).map(Self)
    }
}

impl std::fmt::Display for SessionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "s{}", self.0)
    }
}

/// What a target designates on screen (Playwright-like locators, ARCHITECTURE §4.10).
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// `"e12"` or `{ "ref": "e12" }`: an element ref from the last UI tree.
    Ref(String),
    /// `{ "id": "loginButton" }`: an `accessibilityIdentifier`.
    Id(String),
    /// `{ "text": "Sign in" }` or a plain string: a text on screen (exact match first, then
    /// containment).
    Text(String),
    /// `{ "role": "button", "name": "Save" }`: an element of that role, with that label when
    /// a name is given.
    Role {
        /// Role (`button`, `link`, `textField`, `toggle`…).
        role: String,
        /// Label (exact, then containment).
        name: Option<String>,
    },
    /// `{ "point": { "x": 120, "y": 300 } }`: a point in screen points.
    Point {
        /// X in points.
        x: f32,
        /// Y in points.
        y: f32,
    },
}

impl Target {
    /// Short description for messages (`{"id":"addButton"}` → `#addButton`).
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Self::Ref(r) => r.clone(),
            Self::Id(i) => format!("#{i}"),
            Self::Text(t) => format!("text \"{t}\""),
            Self::Role { role, name: None } => format!("role {role}"),
            Self::Role {
                role,
                name: Some(n),
            } => format!("{role} \"{n}\""),
            Self::Point { x, y } => format!("point ({x}, {y})"),
        }
    }
}

/// Which appearance to screenshot or to switch to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appearance {
    /// The current one.
    Current,
    /// Light.
    Light,
    /// Dark.
    Dark,
    /// Light then dark.
    Both,
}

/// How the device is held (`set_environment {orientation}`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientation {
    /// Upright.
    Portrait,
    /// Turned a quarter counter-clockwise (the top of the phone on the left).
    Landscape,
}

/// Where a `drag` goes.
#[derive(Debug, Clone, PartialEq)]
pub enum DragTo {
    /// An element's centre or a point.
    Target(Target),
    /// A distance from the start, in points.
    By {
        /// Horizontal distance (positive: to the right).
        dx: f32,
        /// Vertical distance (positive: down).
        dy: f32,
    },
}

/// A scroll direction: the direction the content moves into view (`down` reveals what is
/// below, as a finger moving up does).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Reveal content above.
    Up,
    /// Reveal content below.
    Down,
    /// Reveal content on the left.
    Left,
    /// Reveal content on the right.
    Right,
}

/// A key of the hardware keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyName {
    /// Return: submits a single-line field.
    Return,
    /// Escape: ends editing, or goes back without a focused field.
    Escape,
    /// Deletes the character before the caret.
    Backspace,
    /// Deletes the character after the caret.
    Delete,
    /// Caret one character left.
    Left,
    /// Caret one character right.
    Right,
    /// Caret to the start.
    Home,
    /// Caret to the end.
    End,
}

/// Which preview of a file to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewSel {
    /// By position in the file, from 0.
    Index(usize),
    /// By name (`#Preview("Dark")`).
    Name(String),
}

/// Optional parts of the UI tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct Include {
    /// Frames in points (on by default).
    pub frames: bool,
    /// Elements that are laid out but hidden (`hidden()`, zero opacity).
    pub hidden: bool,
    /// Raw view properties (`isOn`, `style`, `cornerRadius`…).
    pub state: bool,
    /// Source locations (`File.swift:12:9`).
    pub source: bool,
    /// The raw view tree (every layout node) in addition to the elements.
    pub nodes: bool,
    /// The accessibility inspector: VoiceOver stops in order, what VoiceOver says and the
    /// problems found.
    pub accessibility: bool,
}

impl Default for Include {
    fn default() -> Self {
        Self {
            frames: true,
            hidden: false,
            state: false,
            source: false,
            nodes: false,
            accessibility: false,
        }
    }
}

/// A command for the engine.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Open (or reopen) a preview.
    OpenPreview {
        /// File path (absolute, or relative to the server's working directory).
        path: String,
        /// Which preview of the file.
        preview: Option<PreviewSel>,
        /// A view type to show when the file has no preview.
        view: Option<String>,
        /// Project root (default: found from the file: `Package.swift`, `*.xcodeproj`,
        /// `.git`).
        root: Option<String>,
        /// Open it in a new session (instead of the addressed or default one).
        new_session: bool,
    },
    /// PNG screenshot(s).
    Screenshot {
        /// Appearance.
        appearance: Appearance,
        /// Pixels per point (1–3; default 2).
        scale: Option<f32>,
        /// Draw the device frame (bezel, buttons, shadow) around the screen.
        frame: bool,
    },
    /// The semantic UI tree.
    GetUiTree {
        /// Subtree root.
        root: Option<Target>,
        /// Most levels below the root.
        depth: Option<usize>,
        /// Optional parts.
        include: Include,
    },
    /// Tap an element or a point.
    Tap {
        /// What to tap.
        target: Target,
        /// Taps in a row (1–3; `onTapGesture(count:)`).
        count: u32,
        /// Press for this many seconds instead (a long press).
        duration: Option<f64>,
    },
    /// Drag a finger from an element or point to another place (drag gestures, scrolling,
    /// pull to refresh).
    Drag {
        /// Where the finger goes down (an element's centre or a point).
        from: Target,
        /// Where it goes.
        to: DragTo,
        /// Moves along the way (one frame of virtual time each; default from the distance).
        steps: Option<u32>,
        /// Seconds the finger rests before it moves (0.5 lifts a `draggable` view).
        hold: f64,
    },
    /// Type into a text field.
    TypeText {
        /// The field (default: the focused one).
        target: Option<Target>,
        /// The text.
        text: String,
        /// Clear the field first.
        replace: bool,
        /// Press return after typing.
        submit: bool,
    },
    /// Press a key in the focused field.
    PressKey {
        /// The key.
        key: KeyName,
    },
    /// Scroll a scroll view or list.
    Scroll {
        /// The scroll view (or an element inside it); default: the largest one on screen.
        target: Option<Target>,
        /// Direction.
        direction: Option<Direction>,
        /// Distance in points (default: 80 % of the scroll view).
        amount: Option<f32>,
        /// Scroll until this element is fully visible.
        to: Option<Target>,
    },
    /// Pop the navigation stack or dismiss the top presentation.
    NavigateBack,
    /// Device, orientation, appearance, Dynamic Type, locale, layout direction, theme.
    SetEnvironment {
        /// Device id (`iphone-16-pro`, `iphone-se-3`, …).
        device: Option<String>,
        /// `light` or `dark`.
        appearance: Option<Appearance>,
        /// `portrait` or `landscape`.
        orientation: Option<Orientation>,
        /// Dynamic Type size (`xSmall` … `accessibility5`, validated by the engine).
        dynamic_type: Option<String>,
        /// Locale identifier (`fr_FR`, `ar`…, validated by the engine).
        locale: Option<String>,
        /// `Some(true)`: right to left (`layout_direction: "rightToLeft"`); `None`: the
        /// locale's direction when the locale changes, else unchanged.
        right_to_left: Option<bool>,
        /// Chrome theme: `Some(Some(26))` for `theme: "ios26"`, `Some(None)` for `"auto"`
        /// (the device's iOS), `None`: unchanged.
        theme: Option<Option<u8>>,
    },
    /// Structured diagnostics.
    GetDiagnostics {
        /// Minimum severity (`error`, `warning`, `info`).
        severity: Option<String>,
        /// Categories to keep (`syntax`, `semantic`, `runtime`, `layout`, `asset`, `hig`);
        /// empty: all.
        categories: Vec<String>,
        /// Code or code prefix to keep (`hig.contrast`, `hig`, `runtime.`).
        code: Option<String>,
        /// Only diagnostics about this element (a ref from the UI tree, `e12`).
        element: Option<String>,
    },
    /// Forget all view state and navigation.
    ResetState,
    /// What this build supports.
    Capabilities,
    /// The open sessions.
    ListSessions,
    /// Close the addressed session.
    CloseSession,
}

impl Command {
    /// `true` for commands that change the state of the preview (they return a UI diff).
    #[must_use]
    pub fn is_action(&self) -> bool {
        matches!(
            self,
            Self::Tap { .. }
                | Self::TypeText { .. }
                | Self::PressKey { .. }
                | Self::Scroll { .. }
                | Self::Drag { .. }
                | Self::NavigateBack
                | Self::SetEnvironment { .. }
                | Self::ResetState
        )
    }
}

/// A command and its delivery options.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// The command.
    pub command: Command,
    /// Inline a screenshot of the resulting state (actions and `open_preview`).
    pub screenshot: bool,
    /// The session it addresses (`None`: the default one, the session opened last).
    pub session: Option<SessionId>,
}

impl Request {
    /// `command` for the default session, without an inline screenshot.
    #[must_use]
    pub fn new(command: Command) -> Self {
        Self {
            command,
            screenshot: false,
            session: None,
        }
    }

    /// The same request addressed to `session`.
    #[must_use]
    pub fn in_session(mut self, session: SessionId) -> Self {
        self.session = Some(session);
        self
    }
}

/// A PNG image of an outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Png {
    /// What it shows (`light`, `dark`).
    pub label: String,
    /// The encoded PNG.
    pub bytes: Vec<u8>,
}

/// The answer to a [`Request`].
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// One-line human summary.
    pub summary: String,
    /// Structured result (a JSON object).
    pub data: Json,
    /// Images (screenshots).
    pub images: Vec<Png>,
    /// The command failed (bad target, no preview open…); `data` holds `error` details.
    pub is_error: bool,
}

impl Outcome {
    /// A successful outcome.
    #[must_use]
    pub fn ok(summary: impl Into<String>, data: Json) -> Self {
        Self {
            summary: summary.into(),
            data,
            images: Vec::new(),
            is_error: false,
        }
    }

    /// A failed outcome: `{ "error": { "code", "message", …extra } }`.
    #[must_use]
    pub fn error(code: &str, message: impl Into<String>, extra: Json) -> Self {
        let message = message.into();
        let mut err = Map::new();
        err.insert("code".to_owned(), Json::from(code));
        err.insert("message".to_owned(), Json::from(message.as_str()));
        if let Json::Object(m) = extra {
            for (k, v) in m {
                err.insert(k, v);
            }
        }
        Self {
            summary: message,
            data: json!({ "error": Json::Object(err) }),
            images: Vec::new(),
            is_error: true,
        }
    }
}

/// An invalid tool call: unknown tool or bad arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgError {
    /// `true` when the tool itself is unknown.
    pub unknown_tool: bool,
    /// What is wrong.
    pub message: String,
}

impl ArgError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            unknown_tool: false,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ArgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// Arguments of one tool call.
struct Args<'a> {
    tool: &'a str,
    map: Map<String, Json>,
}

impl<'a> Args<'a> {
    fn new(tool: &'a str, args: &Json, allowed: &[&str]) -> Result<Self, ArgError> {
        let map = match args {
            Json::Null => Map::new(),
            Json::Object(m) => m.clone(),
            _ => {
                return Err(ArgError::new(format!(
                    "`{tool}` expects an object of arguments"
                )));
            }
        };
        if let Some(k) = map.keys().find(|k| !allowed.contains(&k.as_str())) {
            let list = if allowed.is_empty() {
                "none".to_owned()
            } else {
                allowed.join(", ")
            };
            return Err(ArgError::new(format!(
                "`{tool}` has no argument `{k}` (accepted: {list})"
            )));
        }
        Ok(Self { tool, map })
    }

    fn bad(&self, key: &str, expected: &str) -> ArgError {
        ArgError::new(format!(
            "`{}`: argument `{key}` must be {expected}",
            self.tool
        ))
    }

    fn get(&self, key: &str) -> Option<&Json> {
        self.map.get(key).filter(|v| !v.is_null())
    }

    fn string(&self, key: &str) -> Result<Option<String>, ArgError> {
        match self.get(key) {
            None => Ok(None),
            Some(Json::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(self.bad(key, "a string")),
        }
    }

    fn required_string(&self, key: &str) -> Result<String, ArgError> {
        self.string(key)?
            .ok_or_else(|| ArgError::new(format!("`{}` requires the argument `{key}`", self.tool)))
    }

    fn bool(&self, key: &str) -> Result<bool, ArgError> {
        match self.get(key) {
            None => Ok(false),
            Some(Json::Bool(b)) => Ok(*b),
            Some(_) => Err(self.bad(key, "true or false")),
        }
    }

    fn number(&self, key: &str) -> Result<Option<f64>, ArgError> {
        match self.get(key) {
            None => Ok(None),
            Some(v) => match v.as_f64().filter(|n| n.is_finite()) {
                Some(n) => Ok(Some(n)),
                None => Err(self.bad(key, "a number")),
            },
        }
    }

    fn target(&self, key: &str) -> Result<Option<Target>, ArgError> {
        match self.get(key) {
            None => Ok(None),
            Some(v) => parse_target(v)
                .map(Some)
                .map_err(|m| ArgError::new(format!("`{}`: argument `{key}`: {m}", self.tool))),
        }
    }

    fn appearance(&self, key: &str, allow_both: bool) -> Result<Option<Appearance>, ArgError> {
        let Some(s) = self.string(key)? else {
            return Ok(None);
        };
        match s.as_str() {
            "current" => Ok(Some(Appearance::Current)),
            "light" => Ok(Some(Appearance::Light)),
            "dark" => Ok(Some(Appearance::Dark)),
            "both" if allow_both => Ok(Some(Appearance::Both)),
            _ if allow_both => Err(self.bad(key, "`current`, `light`, `dark` or `both`")),
            _ => Err(self.bad(key, "`light` or `dark`")),
        }
    }
}

/// Parses a target: a ref string (`e12`), any other string (a text), or an object with one
/// of `ref`, `id`, `text`, `role` (+ `name`), `point`.
///
/// # Errors
/// A message when the value is not a target.
pub fn parse_target(v: &Json) -> Result<Target, String> {
    const FORMS: &str = "expected \"e12\", {\"ref\": \"e12\"}, {\"id\": …}, {\"text\": …}, {\"role\": …, \"name\": …} or {\"point\": {\"x\": …, \"y\": …}}";
    match v {
        Json::String(s) if is_ref(s) => Ok(Target::Ref(s.clone())),
        Json::String(s) if !s.is_empty() => Ok(Target::Text(s.clone())),
        Json::Object(m) => {
            let str_of = |k: &str| m.get(k).and_then(Json::as_str).map(str::to_owned);
            let keys: Vec<&str> = m.keys().map(String::as_str).collect();
            match keys.as_slice() {
                ["ref"] => match str_of("ref") {
                    Some(r) if is_ref(&r) => Ok(Target::Ref(r)),
                    _ => Err("`ref` must look like \"e12\"".to_owned()),
                },
                ["id"] => str_of("id")
                    .filter(|s| !s.is_empty())
                    .map(Target::Id)
                    .ok_or_else(|| "`id` must be a non-empty string".to_owned()),
                ["text"] => str_of("text")
                    .filter(|s| !s.is_empty())
                    .map(Target::Text)
                    .ok_or_else(|| "`text` must be a non-empty string".to_owned()),
                ["role"] | ["name", "role"] => {
                    let role = str_of("role")
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| "`role` must be a non-empty string".to_owned())?;
                    let name = match m.get("name") {
                        None | Some(Json::Null) => None,
                        Some(Json::String(n)) => Some(n.clone()),
                        Some(_) => return Err("`name` must be a string".to_owned()),
                    };
                    Ok(Target::Role { role, name })
                }
                ["point"] => {
                    let p = m.get("point");
                    let coord = |k: &str| {
                        p.and_then(|p| p.get(k))
                            .and_then(Json::as_f64)
                            .filter(|n| n.is_finite())
                    };
                    match (coord("x"), coord("y")) {
                        #[allow(clippy::cast_possible_truncation)]
                        (Some(x), Some(y)) => Ok(Target::Point {
                            x: x as f32,
                            y: y as f32,
                        }),
                        _ => Err("`point` must be {\"x\": number, \"y\": number}".to_owned()),
                    }
                }
                _ => Err(FORMS.to_owned()),
            }
        }
        _ => Err(FORMS.to_owned()),
    }
}

/// `true` for an element ref (`e` followed by digits).
#[must_use]
pub fn is_ref(s: &str) -> bool {
    s.len() > 1 && s.starts_with('e') && s.bytes().skip(1).all(|b| b.is_ascii_digit())
}

/// Parses an MCP tool call into a [`Request`].
///
/// # Errors
/// An unknown tool, a missing or ill-typed argument, an unknown argument.
pub fn parse_request(tool: &str, args: &Json) -> Result<Request, ArgError> {
    const SHOT: &str = "screenshot";
    const SESSION: &str = "session";
    // Every tool but `capabilities` and `list_sessions` takes `session` (its arms accept it).
    let session = match args.get(SESSION).filter(|v| !v.is_null()) {
        None => None,
        Some(v) if !matches!(tool, "capabilities" | "list_sessions") => {
            match v.as_str().and_then(SessionId::parse) {
                Some(id) => Some(id),
                None => {
                    return Err(ArgError::new(format!(
                        "`{tool}`: argument `session` must be a session id such as \"s1\" (open_preview returns it; list_sessions lists them)"
                    )));
                }
            }
        }
        Some(_) => None,
    };
    let (command, screenshot) = match tool {
        "open_preview" => {
            let a = Args::new(
                tool,
                args,
                &[
                    "path",
                    "preview",
                    "view",
                    "root",
                    "new_session",
                    SESSION,
                    SHOT,
                ],
            )?;
            let preview = match a.get("preview") {
                None => None,
                Some(Json::String(s)) => Some(PreviewSel::Name(s.clone())),
                Some(v) => match v.as_u64() {
                    #[allow(clippy::cast_possible_truncation)]
                    Some(n) => Some(PreviewSel::Index(n.min(u64::from(u32::MAX)) as usize)),
                    None => return Err(a.bad("preview", "an index (from 0) or a preview name")),
                },
            };
            let view = a.string("view")?;
            if let Some(v) = &view
                && !is_type_name(v)
            {
                return Err(a.bad("view", "a type name such as `ContentView`"));
            }
            let new_session = a.bool("new_session")?;
            if new_session && session.is_some() {
                return Err(ArgError::new(
                    "`open_preview`: `session` and `new_session` cannot be combined",
                ));
            }
            (
                Command::OpenPreview {
                    path: a.required_string("path")?,
                    preview,
                    view,
                    root: a.string("root")?,
                    new_session,
                },
                a.bool(SHOT)?,
            )
        }
        "screenshot" => {
            let a = Args::new(tool, args, &["appearance", "scale", "frame", SESSION])?;
            let scale = a.number("scale")?;
            if let Some(s) = scale
                && !(0.5..=3.0).contains(&s)
            {
                return Err(a.bad("scale", "between 0.5 and 3"));
            }
            #[allow(clippy::cast_possible_truncation)]
            let scale = scale.map(|s| s as f32);
            (
                Command::Screenshot {
                    appearance: a
                        .appearance("appearance", true)?
                        .unwrap_or(Appearance::Current),
                    scale,
                    frame: a.bool("frame")?,
                },
                false,
            )
        }
        "get_ui_tree" => {
            let a = Args::new(tool, args, &["root", "depth", "include", SESSION])?;
            let depth = match a.number("depth")? {
                None => None,
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                Some(d) if d >= 0.0 => Some(d.min(1000.0) as usize),
                Some(_) => return Err(a.bad("depth", "a positive number")),
            };
            let mut include = Include::default();
            if let Some(v) = a.get("include") {
                let Json::Array(items) = v else {
                    return Err(a.bad("include", "an array"));
                };
                include.frames = false;
                for it in items {
                    match it.as_str() {
                        Some("frames") => include.frames = true,
                        Some("hidden") => include.hidden = true,
                        Some("state") => include.state = true,
                        Some("source") => include.source = true,
                        Some("nodes") => include.nodes = true,
                        Some("accessibility") => include.accessibility = true,
                        _ => {
                            return Err(a.bad(
                                "include",
                                "a list of `frames`, `hidden`, `state`, `source`, `nodes`, \
                                 `accessibility`",
                            ));
                        }
                    }
                }
            }
            (
                Command::GetUiTree {
                    root: a.target("root")?,
                    depth,
                    include,
                },
                false,
            )
        }
        "tap" => {
            let a = Args::new(tool, args, &["target", "count", "duration", SESSION, SHOT])?;
            let target = a
                .target("target")?
                .ok_or_else(|| ArgError::new("`tap` requires the argument `target`"))?;
            let count = match a.number("count")? {
                None => 1,
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                Some(n) if n.fract() == 0.0 && (1.0..=3.0).contains(&n) => n as u32,
                Some(_) => return Err(a.bad("count", "1, 2 or 3")),
            };
            let duration = match a.number("duration")? {
                None => None,
                Some(d) if (0.0..=60.0).contains(&d) => Some(d),
                Some(_) => return Err(a.bad("duration", "a number of seconds from 0 to 60")),
            };
            if duration.is_some() && count > 1 {
                return Err(ArgError::new(
                    "`tap`: `count` and `duration` cannot be combined",
                ));
            }
            (
                Command::Tap {
                    target,
                    count,
                    duration,
                },
                a.bool(SHOT)?,
            )
        }
        "drag" => {
            let a = Args::new(
                tool,
                args,
                &["from", "to", "by", "steps", "hold", SESSION, SHOT],
            )?;
            let from = a
                .target("from")?
                .ok_or_else(|| ArgError::new("`drag` requires the argument `from`"))?;
            let to = match (a.target("to")?, a.get("by")) {
                (Some(t), None) => DragTo::Target(t),
                (None, Some(by)) => {
                    let n = |k: &str| by.get(k).and_then(Json::as_f64).filter(|v| v.is_finite());
                    match (n("dx"), n("dy")) {
                        #[allow(clippy::cast_possible_truncation)]
                        (dx, dy) if dx.is_some() || dy.is_some() => DragTo::By {
                            dx: dx.unwrap_or(0.0).clamp(-1e5, 1e5) as f32,
                            dy: dy.unwrap_or(0.0).clamp(-1e5, 1e5) as f32,
                        },
                        _ => return Err(a.bad("by", "an object {\"dx\": …, \"dy\": …}")),
                    }
                }
                _ => {
                    return Err(ArgError::new(
                        "`drag` requires exactly one of `to` (an element or a point) and `by` ({\"dx\", \"dy\"})",
                    ));
                }
            };
            let steps = match a.number("steps")? {
                None => None,
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                Some(n) if n.fract() == 0.0 && (1.0..=120.0).contains(&n) => Some(n as u32),
                Some(_) => return Err(a.bad("steps", "an integer from 1 to 120")),
            };
            let hold = match a.number("hold")? {
                None => 0.0,
                Some(n) if (0.0..=10.0).contains(&n) => n,
                Some(_) => return Err(a.bad("hold", "a number of seconds from 0 to 10")),
            };
            (
                Command::Drag {
                    from,
                    to,
                    steps,
                    hold,
                },
                a.bool(SHOT)?,
            )
        }
        "type_text" => {
            let a = Args::new(
                tool,
                args,
                &["target", "text", "replace", "submit", SESSION, SHOT],
            )?;
            (
                Command::TypeText {
                    target: a.target("target")?,
                    text: a.string("text")?.unwrap_or_default(),
                    replace: a.bool("replace")?,
                    submit: a.bool("submit")?,
                },
                a.bool(SHOT)?,
            )
        }
        "press_key" => {
            let a = Args::new(tool, args, &["key", SESSION, SHOT])?;
            let key = match a.required_string("key")?.to_ascii_lowercase().as_str() {
                "return" | "enter" => KeyName::Return,
                "escape" | "esc" => KeyName::Escape,
                "backspace" => KeyName::Backspace,
                "delete" => KeyName::Delete,
                "left" => KeyName::Left,
                "right" => KeyName::Right,
                "home" => KeyName::Home,
                "end" => KeyName::End,
                _ => {
                    return Err(a.bad(
                        "key",
                        "one of return, escape, backspace, delete, left, right, home, end",
                    ));
                }
            };
            (Command::PressKey { key }, a.bool(SHOT)?)
        }
        "scroll" => {
            let a = Args::new(
                tool,
                args,
                &["target", "direction", "amount", "to", SESSION, SHOT],
            )?;
            let direction = match a.string("direction")?.as_deref() {
                None => None,
                Some("up") => Some(Direction::Up),
                Some("down") => Some(Direction::Down),
                Some("left") => Some(Direction::Left),
                Some("right") => Some(Direction::Right),
                Some(_) => return Err(a.bad("direction", "`up`, `down`, `left` or `right`")),
            };
            let amount = match a.number("amount")? {
                None => None,
                #[allow(clippy::cast_possible_truncation)]
                Some(n) if n > 0.0 => Some(n.min(1e6) as f32),
                Some(_) => return Err(a.bad("amount", "a positive number of points")),
            };
            let to = a.target("to")?;
            if direction.is_none() && to.is_none() {
                return Err(ArgError::new(
                    "`scroll` requires `direction` (with an optional `amount`) or `to`",
                ));
            }
            (
                Command::Scroll {
                    target: a.target("target")?,
                    direction,
                    amount,
                    to,
                },
                a.bool(SHOT)?,
            )
        }
        "navigate_back" => {
            let a = Args::new(tool, args, &[SESSION, SHOT])?;
            (Command::NavigateBack, a.bool(SHOT)?)
        }
        "set_environment" => {
            let a = Args::new(
                tool,
                args,
                &[
                    "device",
                    "appearance",
                    "orientation",
                    "dynamic_type",
                    "locale",
                    "layout_direction",
                    "theme",
                    SESSION,
                    SHOT,
                ],
            )?;
            let theme = match a.string("theme")?.as_deref() {
                None => None,
                Some("auto") => Some(None),
                Some("ios18") => Some(Some(18)),
                Some("ios26") => Some(Some(26)),
                Some(_) => return Err(a.bad("theme", "`ios18`, `ios26` or `auto`")),
            };
            let right_to_left = match a.string("layout_direction")?.as_deref() {
                None => None,
                Some("leftToRight") => Some(false),
                Some("rightToLeft") => Some(true),
                Some(_) => return Err(a.bad("layout_direction", "`leftToRight` or `rightToLeft`")),
            };
            let orientation = match a.string("orientation")?.as_deref() {
                None => None,
                Some("portrait") => Some(Orientation::Portrait),
                Some("landscape") => Some(Orientation::Landscape),
                Some(_) => return Err(a.bad("orientation", "`portrait` or `landscape`")),
            };
            (
                Command::SetEnvironment {
                    device: a.string("device")?,
                    appearance: a.appearance("appearance", false)?,
                    orientation,
                    dynamic_type: a.string("dynamic_type")?,
                    locale: a.string("locale")?,
                    right_to_left,
                    theme,
                },
                a.bool(SHOT)?,
            )
        }
        "get_diagnostics" => {
            let a = Args::new(
                tool,
                args,
                &["severity", "category", "code", "element", SESSION],
            )?;
            let severity = a.string("severity")?;
            if let Some(s) = &severity
                && !matches!(s.as_str(), "error" | "warning" | "info")
            {
                return Err(a.bad("severity", "`error`, `warning` or `info`"));
            }
            const CATEGORIES: &[&str] =
                &["syntax", "semantic", "runtime", "layout", "asset", "hig"];
            let expected =
                "`syntax`, `semantic`, `runtime`, `layout`, `asset` or `hig`, or an array of them";
            let categories: Vec<String> = match a.get("category") {
                None => Vec::new(),
                Some(Json::String(s)) => vec![s.clone()],
                Some(Json::Array(items)) => {
                    let mut v = Vec::new();
                    for i in items {
                        match i {
                            Json::String(s) => v.push(s.clone()),
                            _ => return Err(a.bad("category", expected)),
                        }
                    }
                    v
                }
                Some(_) => return Err(a.bad("category", expected)),
            };
            if categories.iter().any(|c| !CATEGORIES.contains(&c.as_str())) {
                return Err(a.bad("category", expected));
            }
            let code = a.string("code")?;
            let element = a.string("element")?;
            (
                Command::GetDiagnostics {
                    severity,
                    categories,
                    code,
                    element,
                },
                false,
            )
        }
        "reset_state" => {
            let a = Args::new(tool, args, &[SESSION, SHOT])?;
            (Command::ResetState, a.bool(SHOT)?)
        }
        "capabilities" => {
            Args::new(tool, args, &[])?;
            (Command::Capabilities, false)
        }
        "list_sessions" => {
            Args::new(tool, args, &[])?;
            (Command::ListSessions, false)
        }
        "close_session" => {
            Args::new(tool, args, &[SESSION])?;
            if session.is_none() {
                return Err(ArgError::new(
                    "`close_session` requires the argument `session`",
                ));
            }
            (Command::CloseSession, false)
        }
        _ => {
            return Err(ArgError {
                unknown_tool: true,
                message: format!("Unknown tool `{tool}`"),
            });
        }
    };
    Ok(Request {
        command,
        screenshot,
        session,
    })
}

/// `true` for a (possibly qualified) Swift type name.
fn is_type_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 200
        && s.split('.').all(|part| {
            let mut chars = part.chars();
            chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
                && chars.all(|c| c.is_alphanumeric() || c == '_')
        })
}

#[cfg(test)]
mod tests;
