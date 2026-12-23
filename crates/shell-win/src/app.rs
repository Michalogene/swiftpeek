//! The app instance (`swiftpeek app`): the engine actor, one floating window per preview
//! session, the named-pipe server and the file watchers, all clients of one command queue
//! (ARCHITECTURE §3, ADR-0012, ADR-0027).
//!
//! ```text
//!  windows (UI thread) ──post(input to their session)──┐
//!  pipe connections ─────call(req, session?)───────────┼──► engine thread ──hook──► frame slots ──WM_APP──► windows
//!  watchers (one per project root) ──post(reload_changed)┘                     └──► controller (create / close windows)
//! ```
//!
//! After every job the engine thread runs a hook that, for each window, compares its
//! session's [`View`] with the last published one and, when the screen changed (generation,
//! staleness, device, scale…), rasterizes it at the window's scale inside the device frame and
//! posts it to that window. When the engine's sessions change (an agent opened a preview with
//! `new_session`, or closed one), the hook tells the controller, a message-only window on the
//! UI thread that creates and closes device windows to match.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use swiftpeek_devices::DeviceProfile;
use swiftpeek_engine::{Engine, EngineHandle, SessionId, View};
use swiftpeek_protocol::wire::{self, ClientMsg, Hello};
use swiftpeek_protocol::{Command, Outcome, PreviewSel, Request, json, parse_request};
use swiftpeek_runtime::Scheme;
use swiftpeek_runtime::bezel::{self, Bezel};
use swiftpeek_text::TextSystem;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::instance::{Instance, SingleInstance};
use crate::pipe::PipeServer;
use crate::window;

/// Largest IPC message accepted (bytes).
const MAX_MESSAGE: u64 = 32 * 1024 * 1024;

/// Posted to a window when a new frame is in its slot.
pub(crate) const WM_APP_FRAME: u32 = 0x8000 + 1;
/// Posted to a window to bring it to the front.
pub(crate) const WM_APP_SHOW: u32 = 0x8000 + 2;
/// Posted to the controller to close the app.
pub(crate) const WM_APP_QUIT: u32 = 0x8000 + 3;
/// Posted to the controller when the engine's sessions changed: windows are created and
/// closed to match.
pub(crate) const WM_APP_SYNC: u32 = 0x8000 + 4;
/// Posted to the controller to bring every window to the front.
pub(crate) const WM_APP_SHOW_ALL: u32 = 0x8000 + 5;

/// How the app starts.
#[derive(Debug, Clone, Default)]
pub struct AppOptions {
    /// A file to open.
    pub file: Option<PathBuf>,
    /// Do not show the windows (tests; `SWIFTPEEK_HIDDEN=1`).
    pub hidden: bool,
    /// The `swiftpeek` version, reported to clients.
    pub version: String,
    /// Instance suffix (`SWIFTPEEK_INSTANCE`).
    pub instance: Option<String>,
}

/// A rendered window frame: the device frame around the screen, straight RGBA.
#[derive(Debug, Clone)]
pub(crate) struct WindowFrame {
    pub(crate) rgba: Vec<u8>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) scale: f32,
    pub(crate) device: &'static DeviceProfile,
    pub(crate) scheme: Scheme,
    pub(crate) dynamic_type: swiftpeek_runtime::DynamicTypeSize,
    pub(crate) locale: &'static swiftpeek_runtime::Locale,
    pub(crate) right_to_left: bool,
    pub(crate) ios26: bool,
    /// Pixel offset of the screen in the frame.
    pub(crate) screen_px: (u32, u32),
    /// What the window title and menus show.
    pub(crate) session: SessionId,
    pub(crate) file: Option<PathBuf>,
    pub(crate) key: Option<String>,
    pub(crate) previews: Vec<String>,
    pub(crate) preview: Option<usize>,
    pub(crate) has_preview: bool,
    /// The caret of the focused field (screen points), for the IME windows.
    pub(crate) caret: Option<swiftpeek_layout::Rect>,
    /// HIG findings drawn over the screen (`None`: the overlay is off).
    pub(crate) hig: Option<usize>,
    /// VoiceOver stops drawn by the accessibility inspector (`None`: it is off).
    pub(crate) voiceover: Option<usize>,
}

/// The state of one window shared by the UI thread and the engine hook.
#[derive(Debug)]
pub(crate) struct WinShared {
    /// The session the window shows.
    pub(crate) session: SessionId,
    /// The newest frame, taken by the window.
    pub(crate) frame: Mutex<Option<WindowFrame>>,
    /// Window scale (pixels per point) as `f32` bits.
    scale_bits: AtomicU32,
    /// Re-render even if nothing changed in the engine (scale change).
    pub(crate) force: AtomicBool,
    /// The window handle (0 before it exists).
    pub(crate) hwnd: AtomicUsize,
    /// Draw the HIG findings over the screen (window only; screenshots never show them).
    pub(crate) overlay: AtomicBool,
    /// Draw the accessibility inspector over the screen (window only, like the HIG overlay).
    pub(crate) inspector: AtomicBool,
    /// A pending drag (from, to), merged while the engine is busy.
    pub(crate) drag: Mutex<Option<(swiftpeek_layout::Point, swiftpeek_layout::Point)>>,
}

impl WinShared {
    /// The state of a window for `session` that will open at `scale`.
    pub(crate) fn new(session: SessionId, scale: f32) -> Self {
        Self {
            session,
            frame: Mutex::new(None),
            scale_bits: AtomicU32::new(scale.to_bits()),
            force: AtomicBool::new(false),
            hwnd: AtomicUsize::new(0),
            overlay: AtomicBool::new(false),
            inspector: AtomicBool::new(false),
            drag: Mutex::new(None),
        }
    }

    pub(crate) fn scale(&self) -> f32 {
        let s = f32::from_bits(self.scale_bits.load(Ordering::Relaxed));
        if s.is_finite() && s > 0.0 { s } else { 1.0 }
    }

    /// `true` once the window's scale is known.
    pub(crate) fn scale_known(&self) -> bool {
        self.scale_bits.load(Ordering::Relaxed) != 0
    }

    pub(crate) fn set_scale(&self, s: f32) {
        self.scale_bits.store(s.to_bits(), Ordering::Relaxed);
    }

    /// Posts `msg` to the window, if it exists.
    pub(crate) fn post(&self, msg: u32) {
        post_to(self.hwnd.load(Ordering::Acquire), msg);
    }
}

/// Posts `msg` to window `h` (0: nobody).
fn post_to(h: usize, msg: u32) {
    if h != 0 {
        // SAFETY: `h` is a window created by this process; `PostMessageW` only queues a
        // message (a destroyed window makes it fail harmlessly).
        unsafe { PostMessageW(h as windows_sys::Win32::Foundation::HWND, msg, 0, 0) };
    }
}

/// State shared by the windows, the controller, the engine hook, the pipe and the watchers.
#[derive(Debug, Default)]
pub(crate) struct Shared {
    /// The controller window (message-only; 0 before it exists).
    pub(crate) controller: AtomicUsize,
    /// One entry per window, created before the window itself (the engine can render the
    /// first frame while the window is being created).
    pub(crate) windows: Mutex<Vec<Arc<WinShared>>>,
    /// The engine's sessions as the hook saw them last (the controller matches the windows
    /// to them).
    pub(crate) sessions: Mutex<Vec<SessionId>>,
}

impl Shared {
    /// Posts `msg` to the controller, if it exists.
    pub(crate) fn post_controller(&self, msg: u32) {
        post_to(self.controller.load(Ordering::Acquire), msg);
    }

    /// The window of `session`.
    pub(crate) fn window(&self, session: SessionId) -> Option<Arc<WinShared>> {
        self.windows
            .lock()
            .ok()?
            .iter()
            .find(|w| w.session == session)
            .cloned()
    }

    /// Brings the window of `session` to the front (a new window shows itself with its
    /// first frame).
    pub(crate) fn show(&self, session: Option<SessionId>) {
        match session.and_then(|s| self.window(s)) {
            Some(w) => w.post(WM_APP_SHOW),
            None => self.post_controller(WM_APP_SHOW_ALL),
        }
    }
}

/// The app: the engine handle and the shared state.
pub(crate) struct App {
    pub(crate) engine: EngineHandle<Engine>,
    pub(crate) shared: Arc<Shared>,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App").finish_non_exhaustive()
    }
}

/// What a published frame shows: generation, stale message, device, orientation, appearance,
/// Dynamic Type size, locale, right to left, scale bits, HIG overlay, accessibility inspector.
type FrameKey = (
    u64,
    Option<String>,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    bool,
    u32,
    bool,
    bool,
);

/// What the hook published last.
#[derive(Default)]
struct Published {
    keys: BTreeMap<SessionId, FrameKey>,
    /// The device frame of each window, drawn once.
    bezels: BTreeMap<SessionId, Bezel>,
    sessions: Vec<SessionId>,
    roots: BTreeSet<PathBuf>,
}

/// Runs the app until its last window closes. Returns the process exit code.
#[must_use]
pub fn run_app(opts: &AppOptions) -> i32 {
    timing("app started");
    let inst = match Instance::current(opts.instance.as_deref()) {
        Ok(i) => i,
        Err(e) => {
            log(&format!("cannot identify the user: {e}"));
            return 2;
        }
    };
    let _single = match SingleInstance::acquire(&inst) {
        Ok(Some(s)) => s,
        Ok(None) => {
            // Another app runs: hand the file over to it.
            return match hand_over(&inst, opts.file.as_deref()) {
                Ok(()) => 0,
                Err(e) => {
                    log(&format!(
                        "another SwiftPeek app is running but does not answer: {e}"
                    ));
                    2
                }
            };
        }
        Err(e) => {
            log(&format!("cannot create the instance mutex: {e}"));
            return 2;
        }
    };
    let mut server = match PipeServer::bind(&inst.pipe_name(), &inst.sid) {
        Ok(s) => s,
        Err(e) => {
            log(&format!("cannot create the pipe {}: {e}", inst.pipe_name()));
            return 2;
        }
    };
    timing("pipe created");
    window::init_dpi();
    let placement = window::initial_placement();
    let shared = Arc::new(Shared::default());
    // The first window (session s1 of a fresh engine) exists before its window does.
    let first = SessionId(1);
    if let Ok(mut w) = shared.windows.lock() {
        w.push(Arc::new(WinShared::new(first, placement.scale())));
    }
    let (roots_tx, roots_rx) = mpsc::channel::<BTreeSet<PathBuf>>();
    let hook_shared = Arc::clone(&shared);
    let mut published = Published::default();
    let mut text: Option<TextSystem> = None;
    let cwd = std::env::current_dir().unwrap_or_default();
    let engine = match EngineHandle::spawn_with_hook(
        move || {
            let engine = Engine::new(cwd);
            timing("engine created");
            engine
        },
        move |e: &mut Engine| publish(e, &hook_shared, &mut published, &mut text, &roots_tx),
    ) {
        Ok(e) => e,
        Err(e) => {
            log(&format!("cannot start the engine: {e}"));
            return 2;
        }
    };
    let app = Arc::new(App { engine, shared });
    // The empty window's session, and the file to show in it.
    {
        let file = opts.file.as_ref().map(|f| f.display().to_string());
        app.engine.post(move |e: &mut Engine| {
            let id = e.new_session();
            debug_assert_eq!(id, first);
            if let Some(path) = file {
                let _ = e.execute(open_request(&path, None).in_session(id));
            }
        });
    }
    // Pipe server.
    {
        let app = Arc::clone(&app);
        let version = opts.version.clone();
        let _ = std::thread::Builder::new()
            .name("swiftpeek-pipe".to_owned())
            .spawn(move || {
                loop {
                    match server.accept() {
                        Ok(conn) => {
                            let app = Arc::clone(&app);
                            let version = version.clone();
                            let _ = std::thread::Builder::new()
                                .name("swiftpeek-conn".to_owned())
                                .spawn(move || serve_connection(conn, &app, &version));
                        }
                        Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
                    }
                }
            });
    }
    // File watchers: one per project root of the open previews.
    {
        let app = Arc::clone(&app);
        let _ = std::thread::Builder::new()
            .name("swiftpeek-watch-roots".to_owned())
            .spawn(move || {
                let mut watchers: BTreeMap<PathBuf, crate::watch::Watcher> = BTreeMap::new();
                while let Ok(roots) = roots_rx.recv() {
                    let wanted = outermost(&roots);
                    watchers.retain(|r, _| wanted.contains(r));
                    for root in wanted {
                        if watchers.contains_key(&root) {
                            continue;
                        }
                        let app = Arc::clone(&app);
                        if let Ok(w) = crate::watch::watch(&root, move |changed| {
                            // An empty batch means "too many changes to list".
                            let overflow = changed.is_empty();
                            let paths: Vec<PathBuf> =
                                changed.into_iter().filter(|p| relevant(p)).collect();
                            if overflow || !paths.is_empty() {
                                app.engine.post(move |e: &mut Engine| {
                                    let _ = e.reload_changed(&paths);
                                });
                            }
                        }) {
                            watchers.insert(root, w);
                        }
                    }
                }
            });
    }
    window::run(&app, opts.hidden, placement)
}

/// After every engine job: tells the controller when the sessions changed and the watchers
/// when the project roots did, and publishes a new frame to each window whose screen changed.
fn publish(
    e: &mut Engine,
    shared: &Shared,
    published: &mut Published,
    text: &mut Option<TextSystem>,
    roots_tx: &mpsc::Sender<BTreeSet<PathBuf>>,
) {
    let ids = e.sessions();
    if ids != published.sessions {
        published.sessions.clone_from(&ids);
        published.keys.retain(|k, _| ids.contains(k));
        published.bezels.retain(|k, _| ids.contains(k));
        if let Ok(mut s) = shared.sessions.lock() {
            s.clone_from(&ids);
        }
        shared.post_controller(WM_APP_SYNC);
    }
    let roots: BTreeSet<PathBuf> = ids
        .iter()
        .filter_map(|&id| e.view_of(id).and_then(|v| v.root))
        .collect();
    if roots != published.roots {
        published.roots.clone_from(&roots);
        let _ = roots_tx.send(roots);
    }
    let windows: Vec<Arc<WinShared>> = shared.windows.lock().map(|w| w.clone()).unwrap_or_default();
    for w in windows {
        // Nothing to draw before the window knows its scale.
        if !w.scale_known() {
            continue;
        }
        let Some(view) = e.view_of(w.session) else {
            continue;
        };
        let scale = w.scale();
        let overlay = w.overlay.load(Ordering::Acquire);
        let inspector = w.inspector.load(Ordering::Acquire);
        let key = (
            view.generation,
            view.stale.clone(),
            view.device.id,
            view.device.orientation.as_str(),
            view.scheme.as_str(),
            view.dynamic_type.as_str(),
            view.locale.id,
            view.right_to_left,
            scale.to_bits(),
            overlay,
            inspector,
        );
        let forced = w.force.swap(false, Ordering::AcqRel);
        if !forced && published.keys.get(&w.session) == Some(&key) {
            continue;
        }
        published.keys.insert(w.session, key);
        if view.list.is_some() {
            timing("preview evaluated");
        }
        let text = text.get_or_insert_with(TextSystem::new);
        timing("text system ready");
        let findings = (overlay && view.list.is_some()).then(|| e.hig_findings_of(w.session));
        let stops = (inspector && view.list.is_some()).then(|| e.accessibility_items_of(w.session));
        if !published
            .bezels
            .get(&w.session)
            .is_some_and(|b| b.is_for(view.device, scale))
        {
            published
                .bezels
                .insert(w.session, Bezel::new(view.device, scale));
        }
        let Some(bezel) = published.bezels.get(&w.session) else {
            continue;
        };
        let (findings, stops) = (findings.as_deref(), stops.as_deref());
        let frame = render_frame(&view, scale, bezel, text, findings, stops);
        timing("first frame rendered");
        if let Ok(mut slot) = w.frame.lock() {
            *slot = Some(frame);
        }
        w.post(WM_APP_FRAME);
    }
}

/// The roots to watch: those not inside another one (a watcher is recursive).
pub(crate) fn outermost(roots: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    roots
        .iter()
        .filter(|r| !roots.iter().any(|o| o != *r && r.starts_with(o)))
        .cloned()
        .collect()
}

/// The request opening `path` (preview `n`) in the default session.
pub(crate) fn open_request(path: &str, n: Option<usize>) -> Request {
    Request::new(Command::OpenPreview {
        path: path.to_owned(),
        preview: n.map(PreviewSel::Index),
        view: None,
        root: None,
        new_session: false,
    })
}

/// `true` for a changed path that can change the preview: Swift sources and manifests, Xcode
/// projects, assets and fonts, outside hidden and build directories.
pub(crate) fn relevant(p: &Path) -> bool {
    let skipped = p.components().any(|c| {
        let s = c.as_os_str().to_string_lossy();
        (s.starts_with('.') && s.len() > 1 && s != "..")
            || matches!(
                s.as_ref(),
                "build" | "DerivedData" | "target" | "node_modules" | "Pods"
            )
    });
    if skipped {
        return false;
    }
    let ext = p
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "swift"
            | "pbxproj"
            | "png"
            | "jpg"
            | "jpeg"
            | "pdf"
            | "svg"
            | "json"
            | "heic"
            | "ttf"
            | "otf"
            | "ttc"
    ) || p
        .components()
        .any(|c| c.as_os_str().to_string_lossy().ends_with(".xcassets"))
}

/// The file to open for paths dropped on the window: the first Swift file, or the first Swift
/// file with a preview (`#Preview` / `PreviewProvider`) inside a dropped folder (searched in
/// name order, hidden and build directories skipped; else its first Swift file).
pub(crate) fn dropped_file(paths: &[PathBuf]) -> Option<PathBuf> {
    fn is_swift(p: &Path) -> bool {
        p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("swift"))
    }
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = rd.filter_map(Result::ok).map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                if depth < 8 && relevant(&p.join("x.swift")) {
                    walk(&p, depth + 1, out);
                }
            } else if is_swift(&p) && out.len() < 2000 {
                out.push(p);
            }
        }
    }
    if let Some(f) = paths.iter().find(|p| p.is_file() && is_swift(p)) {
        return Some(f.clone());
    }
    let dir = paths.iter().find(|p| p.is_dir())?;
    let mut files = Vec::new();
    walk(dir, 0, &mut files);
    let has_preview = |p: &&PathBuf| {
        std::fs::read_to_string(p)
            .is_ok_and(|s| s.contains("#Preview") || s.contains("PreviewProvider"))
    };
    files
        .iter()
        .find(has_preview)
        .or_else(|| files.first())
        .cloned()
}

/// The window frame of `view` (or of the empty screen) at `scale`, in the device frame `around`;
/// `hig`: findings to draw over the screen (overlay on); `stops`: the accessibility
/// inspector's VoiceOver stops (inspector on).
pub(crate) fn render_frame(
    view: &View,
    scale: f32,
    around: &Bezel,
    text: &mut TextSystem,
    hig: Option<&[swiftpeek_lint::Finding]>,
    stops: Option<&[swiftpeek_engine::AccessibilityItem]>,
) -> WindowFrame {
    let device = view.device;
    let mut list = match &view.list {
        Some(l) => l.clone(),
        None => bezel::message_screen(
            device,
            view.scheme,
            "SwiftPeek",
            &[
                "Drop a .swift file here",
                "or run: swiftpeek <file.swift>",
                "Agents: open_preview through MCP",
            ],
            text,
        ),
    };
    if let Some(findings) = hig {
        swiftpeek_lint::overlay(&mut list, findings, text);
    }
    if let Some(stops) = stops {
        inspector_overlay(&mut list, stops, text);
    }
    if let Some(msg) = &view.stale {
        bezel::banner(&mut list, device, msg, text);
    }
    let screen = swiftpeek_render::rasterize(&list, scale);
    let framed = around.around(&screen);
    WindowFrame {
        width: framed.width,
        height: framed.height,
        rgba: framed.rgba,
        scale,
        device,
        scheme: view.scheme,
        dynamic_type: view.dynamic_type,
        locale: view.locale,
        right_to_left: view.right_to_left,
        ios26: view.ios26,
        screen_px: bezel::screen_origin_px(device, scale),
        session: view.session,
        file: view.file.clone(),
        key: view.key.clone(),
        previews: view.previews.clone(),
        preview: view.preview,
        has_preview: view.list.is_some(),
        caret: view.caret,
        hig: hig.map(<[_]>::len),
        voiceover: stops.map(<[_]>::len),
    }
}

/// Draws the accessibility inspector: each VoiceOver stop outlined with its number (blue),
/// or its number and `!` (orange) when it has an issue (no label, a symbol name as label,
/// a small touch target).
fn inspector_overlay(
    list: &mut swiftpeek_render::DisplayList,
    stops: &[swiftpeek_engine::AccessibilityItem],
    text: &mut TextSystem,
) {
    for s in stops {
        let (tag, color) = if s.issues.is_empty() {
            (
                s.index.to_string(),
                swiftpeek_render::Color::rgb8(0, 122, 255, 1.0),
            )
        } else {
            (
                format!("{} !", s.index),
                swiftpeek_render::Color::rgb8(255, 149, 0, 1.0),
            )
        };
        swiftpeek_lint::callout(list, s.rect, &tag, color, text);
    }
}

/// Serves one pipe client until it disconnects.
fn serve_connection(conn: std::fs::File, app: &App, version: &str) {
    let Ok(read_half) = conn.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(read_half);
    let mut writer = conn;
    let mut line = String::new();
    loop {
        line.clear();
        match (&mut reader).take(MAX_MESSAGE).read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let reply = match wire::decode_client(line.trim_end()) {
            Ok(ClientMsg::Hello) => wire::encode_hello(&Hello {
                version: version.to_owned(),
                wire: wire::WIRE_VERSION,
                pid: std::process::id(),
            }),
            Ok(ClientMsg::Show) => {
                app.shared.post_controller(WM_APP_SHOW_ALL);
                wire::encode_outcome(&Outcome::ok("Shown.", json!({})))
            }
            Ok(ClientMsg::Open { path }) => {
                let out = app
                    .engine
                    .run(move |e: &mut Engine| e.open_for_person(&path))
                    .unwrap_or_else(|| {
                        Outcome::error("engine.internal-error", "The engine failed.", json!({}))
                    });
                app.shared.show(session_of(&out));
                wire::encode_outcome(&out)
            }
            Ok(ClientMsg::Quit) => {
                let _ = writer.write_all(
                    format!(
                        "{}\n",
                        wire::encode_outcome(&Outcome::ok("Closing.", json!({})))
                    )
                    .as_bytes(),
                );
                let _ = writer.flush();
                app.shared.post_controller(WM_APP_QUIT);
                return;
            }
            Ok(ClientMsg::Call {
                tool,
                arguments,
                show,
            }) => {
                let out = match parse_request(&tool, &arguments) {
                    Ok(req) => app.engine.call(req),
                    Err(e) => Outcome::error(
                        if e.unknown_tool {
                            "tool.unknown"
                        } else {
                            "arguments.invalid"
                        },
                        e.message,
                        json!({}),
                    ),
                };
                if show {
                    app.shared.show(session_of(&out));
                }
                wire::encode_outcome(&out)
            }
            Err(e) => wire::encode_outcome(&Outcome::error("ipc.invalid", e, json!({}))),
        };
        if writer.write_all(reply.as_bytes()).is_err()
            || writer.write_all(b"\n").is_err()
            || writer.flush().is_err()
        {
            return;
        }
    }
}

/// Gives `file` (or just the focus) to the running app.
fn hand_over(inst: &Instance, file: Option<&Path>) -> std::io::Result<()> {
    let mut client =
        crate::client::Client::connect(&inst.pipe_name(), std::time::Duration::from_secs(5))?;
    let msg = match file {
        Some(f) => ClientMsg::Open {
            path: absolute(f).display().to_string(),
        },
        None => ClientMsg::Show,
    };
    let out = client.send(&msg)?;
    if out.is_error {
        log(&out.summary);
    }
    Ok(())
}

/// The session an outcome names (`data.session`).
fn session_of(out: &Outcome) -> Option<SessionId> {
    out.data
        .get("session")
        .and_then(swiftpeek_protocol::Json::as_str)
        .and_then(SessionId::parse)
}

/// `p` made absolute against the current directory.
pub(crate) fn absolute(p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    }
}

/// Writes a line to stderr (the app has no other log yet).
#[allow(clippy::print_stderr)]
pub(crate) fn log(msg: &str) {
    eprintln!("swiftpeek: {msg}");
}

/// Logs a startup milestone with the time since the process was created (budget
/// measurements, ARCHITECTURE §1): `SWIFTPEEK_TIMING=1` writes to stderr, any other value is a
/// file the lines are appended to (the app started by `swiftpeek` or the bridge has no
/// stderr). Each event is logged once; nothing happens when the variable is unset.
pub fn timing(event: &'static str) {
    static TARGET: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    static SEEN: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let Some(target) = TARGET.get_or_init(|| {
        std::env::var("SWIFTPEEK_TIMING")
            .ok()
            .filter(|v| !v.is_empty())
    }) else {
        return;
    };
    if let Ok(mut seen) = SEEN.lock() {
        if seen.contains(&event) {
            return;
        }
        seen.push(event);
    }
    let line = match since_process_start() {
        Some(ms) => format!("timing: {event} at {ms:.1} ms (pid {})", std::process::id()),
        None => format!("timing: {event} (process start time unavailable)"),
    };
    if target == "1" {
        log(&line);
    } else if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(target)
    {
        let _ = writeln!(f, "swiftpeek: {line}");
    }
}

/// Milliseconds since this process was created (wall clock; diagnostics only).
fn since_process_start() -> Option<f64> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: the pseudo-handle of this process and four valid out pointers.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &raw mut created,
            &raw mut exited,
            &raw mut kernel,
            &raw mut user,
        )
    };
    if ok == 0 {
        return None;
    }
    // FILETIME counts 100 ns since 1601-01-01; the Unix epoch is 11 644 473 600 s later.
    let created = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    let now = u64::try_from(now.as_nanos() / 100).ok()? + 116_444_736_000_000_000;
    Some(now.saturating_sub(created) as f64 / 10_000.0)
}
