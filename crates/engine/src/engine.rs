//! The engine: preview sessions (each with its open preview, its runtime session, its last
//! render and its elements) and the caches they share by scope; commands are executed to a
//! settled state and answered with structured data.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Map, Value as Json, json};
use swiftpeek_devices::{DeviceProfile, Orientation};
use swiftpeek_index::{Category, Diagnostic, ProjectIndex, Scope, Severity, find_project_root};
use swiftpeek_layout::{Kind, Point, Rect};
use swiftpeek_protocol::{
    Appearance, Command, Direction, DragTo, Include, KeyName, Outcome, Png, PreviewSel, Request,
    SessionId, Target,
};
use swiftpeek_runtime::{
    Assets, DynamicTypeSize, Key, Locale, NodeId, RenderOptions, Rendered, Scheme, Session,
};

use crate::a11y::{self, AccessibilityItem};
use crate::ui::{self, Refs, Snapshot};

/// Most render + settle rounds after one action (a program that keeps scheduling work, such
/// as a repeating timer, never becomes idle).
const MAX_SETTLE_ROUNDS: usize = 4;
/// Most scroll steps of `scroll {to}`.
const MAX_SCROLL_STEPS: usize = 30;
/// Default screenshot scale (pixels per point).
const DEFAULT_SCALE: f32 = 2.0;
/// Key of the in-memory preview made for `open_preview {view}`.
const VIEW_PREVIEW_KEY: &str = ".swiftpeek/ViewPreview.swift";

/// What HIG findings were computed for: generation, device id, appearance.
type HigKey = (u64, &'static str, &'static str);

/// The open preview.
struct Active {
    /// The index of its scope (shared with the sessions of the same scope, unless the preview
    /// is an in-memory view preview).
    index: Arc<ProjectIndex>,
    /// The file, canonical.
    path: PathBuf,
    /// Its index key.
    key: String,
    /// Index key of the preview's file (the file, or the in-memory view preview).
    preview_key: String,
    /// Preview number in `preview_key`.
    preview: usize,
    /// The view shown when there is no preview.
    view: Option<String>,
    /// The command that opened it (re-run after an internal failure).
    open: Command,
    session: Session,
    rendered: Rendered,
    snap: Snapshot,
    /// Diagnostics of a newer version of the file that could not replace this render.
    stale: Vec<Diagnostic>,
    /// Names of the file's previews.
    previews: Vec<String>,
    /// HIG findings of `rendered`, computed on demand: (generation, device, appearance) they
    /// were computed for, and the findings.
    hig: Option<(HigKey, Vec<swiftpeek_lint::Finding>)>,
}

/// One preview session: its open preview (if any), element refs, generation, environment
/// and the diagnostics already reported. Sessions are independent: two windows can show two
/// previews (or the same one on two devices) without sharing view state.
struct Slot {
    id: SessionId,
    active: Option<Active>,
    refs: Refs,
    generation: u64,
    device: &'static DeviceProfile,
    scheme: Scheme,
    dynamic_type: DynamicTypeSize,
    locale: &'static Locale,
    right_to_left: bool,
    /// The iOS look forced by `set_environment {theme}` (`None`: the device's).
    ios: Option<u8>,
    /// Diagnostics already reported (the next action reports only new ones).
    reported: BTreeSet<String>,
}

/// The engine: the preview sessions and the caches they share. It is single-threaded (the
/// interpreter holds `Rc`s and recurses deeply): run it on a large stack through
/// [`crate::EngineHandle`].
#[allow(missing_debug_implementations)]
pub struct Engine {
    cwd: PathBuf,
    sessions: BTreeMap<SessionId, Slot>,
    /// Number of the next session.
    next_id: u32,
    /// Sessions in the order they were last opened: the last one is the default.
    order: Vec<SessionId>,
    caches: Caches,
    /// What the last `open_preview` read.
    last_open: OpenStats,
    /// The session a command is running on (reopened if the command fails internally).
    busy: Option<SessionId>,
}

/// What an `open_preview` read from disk (tests and `cargo xtask bench-project`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OpenStats {
    /// Swift files in the index.
    pub files: usize,
    /// Files parsed (new or changed); the others came from the previous index.
    pub parsed: usize,
    /// What the resource scan read and reused.
    pub assets: swiftpeek_runtime::ScanStats,
}

/// A detected scope and what it was detected from.
struct ScopeCache {
    file: PathBuf,
    stamps: Vec<Option<(Option<std::time::SystemTime>, u64)>>,
    scope: Scope,
}

/// Most files whose detected scope is remembered.
const MAX_SCOPES: usize = 32;

/// What the sessions share, by scope (Stage 14c): two sessions previewing the same target
/// share its index and resources, and a reload of both after an edit reads the disk once.
#[derive(Default)]
struct Caches {
    /// Detected scopes by file, with the stamps of their manifests: reopening the same file
    /// reads no manifest while they do not change.
    scopes: Vec<ScopeCache>,
    /// The newest index of each scope in use (and of the last opened one), the newest last.
    indexes: Vec<Arc<ProjectIndex>>,
    /// The resources of each scope in use (and of the last opened one): the next open of the
    /// same scope re-reads only what changed on disk (Stage 14b).
    assets: Vec<(Scope, Assets)>,
    /// During a reload of several sessions ([`Engine::reload_changed`]): the scopes whose
    /// index and resources were already refreshed (they are not read again).
    batch: Option<Batch>,
}

/// Scopes refreshed during a reload batch.
#[derive(Default)]
struct Batch {
    indexes: Vec<Scope>,
    assets: Vec<Scope>,
}

/// What a session's `open_preview` uses outside its session.
struct Cx<'a> {
    cwd: &'a Path,
    caches: &'a mut Caches,
    last_open: &'a mut OpenStats,
}

/// Modification time and length of each file.
fn stamps(files: &[PathBuf]) -> Vec<Option<(Option<std::time::SystemTime>, u64)>> {
    files
        .iter()
        .map(|f| {
            std::fs::metadata(f)
                .ok()
                .map(|m| (m.modified().ok(), m.len()))
        })
        .collect()
}

impl Caches {
    /// The scope of `file`: its SwiftPM / Xcode target and the local targets it depends on,
    /// else every Swift file under its project root (cached while its manifests do not change).
    fn scope_for(&mut self, file: &Path) -> Scope {
        if let Some(c) = self.scopes.iter().find(|c| c.file == file)
            && c.stamps == stamps(c.scope.manifests())
        {
            return c.scope.clone();
        }
        self.scopes.retain(|c| c.file != file);
        match Scope::detect(file) {
            Some(scope) => {
                if self.scopes.len() >= MAX_SCOPES {
                    self.scopes.remove(0);
                }
                self.scopes.push(ScopeCache {
                    file: file.to_path_buf(),
                    stamps: stamps(scope.manifests()),
                    scope: scope.clone(),
                });
                scope
            }
            None => Scope::folder(find_project_root(file)),
        }
    }

    /// The index of `scope`, refreshed from disk (only changed files are parsed again; nothing
    /// is read when this reload batch already refreshed it), and the number of files parsed.
    fn index(&mut self, scope: Scope) -> (Arc<ProjectIndex>, usize) {
        let pos = self.indexes.iter().position(|i| i.scope() == &scope);
        if let Some(b) = &self.batch
            && b.indexes.contains(&scope)
            && let Some(i) = pos.and_then(|p| self.indexes.get(p))
        {
            return (Arc::clone(i), 0);
        }
        let mut index = match pos {
            Some(p) => Arc::unwrap_or_clone(self.indexes.remove(p)),
            None => ProjectIndex::with_scope(scope.clone()),
        };
        let refreshed = index.refresh();
        let index = Arc::new(index);
        self.indexes.push(Arc::clone(&index));
        if let Some(b) = &mut self.batch {
            b.indexes.push(scope);
        }
        (index, refreshed.added.len() + refreshed.changed.len())
    }

    /// The resources of `scope` and what reading them did (only what changed on disk is read
    /// again; nothing when this reload batch already scanned them).
    fn assets(&mut self, scope: &Scope) -> (Assets, swiftpeek_runtime::ScanStats) {
        let pos = self.assets.iter().position(|(s, _)| s == scope);
        if let Some(b) = &self.batch
            && b.assets.contains(scope)
            && let Some((_, a)) = pos.and_then(|p| self.assets.get(p))
        {
            return (a.clone(), swiftpeek_runtime::ScanStats::default());
        }
        let previous = pos.map(|p| self.assets.remove(p).1);
        let assets = Assets::for_scope(scope, previous.as_ref());
        let stats = assets.stats();
        self.assets.push((scope.clone(), assets.clone()));
        if let Some(b) = &mut self.batch {
            b.assets.push(scope.clone());
        }
        (assets, stats)
    }

    /// Forgets the indexes and resources of scopes no session uses, but the newest.
    fn prune(&mut self, in_use: &[&Scope]) {
        let n = self.indexes.len();
        let mut i = 0;
        self.indexes.retain(|x| {
            i += 1;
            i == n || in_use.contains(&x.scope())
        });
        let n = self.assets.len();
        let mut i = 0;
        self.assets.retain(|(s, _)| {
            i += 1;
            i == n || in_use.contains(&s)
        });
    }
}

/// `p` resolved against `cwd`, canonical when it exists.
fn resolve_path(cwd: &Path, p: &str) -> PathBuf {
    let p = Path::new(p);
    let p = if p.is_absolute() {
        p.to_path_buf()
    } else {
        cwd.join(p)
    };
    std::fs::canonicalize(&p).unwrap_or(p)
}

/// The error of a command addressed to a session that does not exist.
fn session_not_found(id: SessionId, known: &[SessionId]) -> Outcome {
    Outcome::error(
        "session.not-found",
        format!("There is no session {id}: call list_sessions, or open_preview to open one."),
        json!({
            "session": id.to_string(),
            "sessions": known.iter().map(ToString::to_string).collect::<Vec<_>>(),
        }),
    )
}

/// The error of a command when no preview is open.
fn preview_none() -> Outcome {
    Outcome::error(
        "preview.none",
        "No preview is open: call open_preview first.",
        json!({}),
    )
}

impl Engine {
    /// An engine resolving relative paths against `cwd`, without sessions (the first
    /// `open_preview` opens `s1`).
    #[must_use]
    pub fn new(cwd: PathBuf) -> Self {
        Self {
            cwd,
            sessions: BTreeMap::new(),
            next_id: 1,
            order: Vec::new(),
            caches: Caches::default(),
            last_open: OpenStats::default(),
            busy: None,
        }
    }

    /// What the last `open_preview` (or reload) read from disk.
    #[must_use]
    pub fn last_open(&self) -> OpenStats {
        self.last_open
    }

    /// The generation of the default session (`0` without one): it increases with every
    /// settled state that differs from the previous one.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.default_slot().map_or(0, |s| s.generation)
    }

    /// The open sessions, in creation order.
    #[must_use]
    pub fn sessions(&self) -> Vec<SessionId> {
        self.sessions.keys().copied().collect()
    }

    /// The default session: the one opened last (tools without `session` act on it).
    #[must_use]
    pub fn default_session(&self) -> Option<SessionId> {
        self.order.last().copied()
    }

    fn default_slot(&self) -> Option<&Slot> {
        self.default_session().and_then(|id| self.sessions.get(&id))
    }

    /// A new session without a preview (the window app's empty window); it becomes the
    /// default.
    pub fn new_session(&mut self) -> SessionId {
        let id = SessionId(self.next_id);
        self.next_id += 1;
        self.sessions.insert(id, Slot::new(id));
        self.order.push(id);
        id
    }

    /// Closes session `id`; `false` if there is none.
    pub fn close_session(&mut self, id: SessionId) -> bool {
        self.order.retain(|&s| s != id);
        let closed = self.sessions.remove(&id).is_some();
        self.prune();
        closed
    }

    /// Makes `id` the default session (it was just opened).
    fn touch(&mut self, id: SessionId) {
        self.order.retain(|&s| s != id);
        self.order.push(id);
    }

    /// Runs `f` on session `id` with what it shares with the others; `None` if there is no
    /// such session.
    fn with_slot<R>(
        &mut self,
        id: SessionId,
        f: impl FnOnce(&mut Slot, &mut Cx<'_>) -> R,
    ) -> Option<R> {
        self.busy = Some(id);
        let Self {
            sessions,
            cwd,
            caches,
            last_open,
            ..
        } = self;
        let slot = sessions.get_mut(&id)?;
        let mut cx = Cx {
            cwd,
            caches,
            last_open,
        };
        let r = f(slot, &mut cx);
        self.busy = None;
        Some(r)
    }

    /// Forgets cached indexes and resources no session uses (but the newest).
    fn prune(&mut self) {
        let Self {
            sessions, caches, ..
        } = self;
        let in_use: Vec<&Scope> = sessions
            .values()
            .filter_map(|s| s.active.as_ref().map(|a| a.index.scope()))
            .collect();
        caches.prune(&in_use);
    }

    /// The session a request addresses: the given one or the default; an error outcome when
    /// it does not exist.
    fn addressed(&self, session: Option<SessionId>) -> Result<SessionId, Outcome> {
        match session.or_else(|| self.default_session()) {
            None => Err(preview_none()),
            Some(id) if self.sessions.contains_key(&id) => Ok(id),
            Some(id) => Err(session_not_found(id, &self.sessions())),
        }
    }

    /// Executes a request.
    pub fn execute(&mut self, req: Request) -> Outcome {
        match req.command {
            Command::Capabilities => capabilities(),
            Command::ListSessions => self.list_sessions(),
            Command::CloseSession => match self.addressed(req.session) {
                Err(e) => e,
                Ok(id) => {
                    self.close_session(id);
                    let default = self.default_session().map(|d| d.to_string());
                    Outcome::ok(
                        format!(
                            "Closed session {id}; {} session(s) left{}.",
                            self.sessions.len(),
                            default
                                .as_ref()
                                .map(|d| format!(", default {d}"))
                                .unwrap_or_default()
                        ),
                        json!({ "closed": id.to_string(), "default": default }),
                    )
                }
            },
            Command::OpenPreview {
                path,
                preview,
                view,
                root,
                new_session,
            } => {
                let (id, created) = if new_session {
                    (self.new_session(), true)
                } else {
                    match self.addressed(req.session) {
                        Ok(id) => (id, false),
                        Err(e) if req.session.is_some() => return e,
                        Err(_) => (self.new_session(), true),
                    }
                };
                let out = self
                    .with_slot(id, |s, cx| s.open_preview(cx, &path, preview, view, root))
                    .unwrap_or_else(preview_none);
                if out.is_error {
                    if created {
                        // It never existed for the client: its number is given again.
                        self.close_session(id);
                        if id.0 + 1 == self.next_id {
                            self.next_id = id.0;
                        }
                    }
                    return out;
                }
                self.touch(id);
                self.prune();
                if req.screenshot {
                    self.with_screenshot(id, out)
                } else {
                    out
                }
            }
            cmd => {
                let id = match self.addressed(req.session) {
                    Ok(id) => id,
                    Err(e) => return e,
                };
                let out = self
                    .with_slot(id, |s, _| {
                        if s.active.is_none() {
                            preview_none()
                        } else {
                            s.run(cmd)
                        }
                    })
                    .unwrap_or_else(preview_none);
                if out.is_error || !req.screenshot {
                    out
                } else {
                    self.with_screenshot(id, out)
                }
            }
        }
    }

    /// `out` with a screenshot of session `id` appended (`screenshot: true`).
    fn with_screenshot(&mut self, id: SessionId, mut out: Outcome) -> Outcome {
        let shot = self.with_slot(id, |s, _| {
            s.active
                .is_some()
                .then(|| s.screenshot(Appearance::Current, None, false))
        });
        match shot.flatten() {
            Some(Ok(mut shot)) => {
                out.images.append(&mut shot.images);
                out
            }
            Some(Err(e)) => e,
            None => out,
        }
    }
    /// The `list_sessions` answer.
    fn list_sessions(&self) -> Outcome {
        let default = self.default_session();
        let list: Vec<Json> = self
            .sessions
            .values()
            .map(|s| {
                let mut j = s.brief_json();
                if let Json::Object(m) = &mut j {
                    m.insert("default".into(), Json::Bool(Some(s.id) == default));
                }
                j
            })
            .collect();
        let names: Vec<String> = self
            .sessions
            .values()
            .map(|s| {
                let what = s.active.as_ref().map_or("no preview", |a| a.key.as_str());
                if Some(s.id) == default {
                    format!("{} ({what}, default)", s.id)
                } else {
                    format!("{} ({what})", s.id)
                }
            })
            .collect();
        Outcome::ok(
            if names.is_empty() {
                "No session is open: call open_preview.".to_owned()
            } else {
                format!("{} session(s): {}.", names.len(), names.join(", "))
            },
            json!({
                "sessions": list,
                "default": default.map(|d| d.to_string()),
            }),
        )
    }

    /// After an internal failure: the session the command ran on may be inconsistent; reopen
    /// its preview from scratch (its view state is lost). Every session is reopened when the
    /// failure happened outside one.
    pub fn recover(&mut self) {
        self.caches.batch = None;
        let ids = match self.busy.take() {
            Some(id) => vec![id],
            None => self.sessions(),
        };
        for id in ids {
            let _ = self.with_slot(id, Slot::recover);
        }
        self.busy = None;
    }

    /// Applies a window input event to the default session (settled like an MCP action).
    pub fn input(&mut self, input: Input) -> Outcome {
        match self.default_session() {
            Some(id) => self.input_to(id, input),
            None => preview_none(),
        }
    }

    /// Applies a window input event to session `id` (settled like an MCP action).
    pub fn input_to(&mut self, id: SessionId, input: Input) -> Outcome {
        self.with_slot(id, |s, _| s.input(input))
            .unwrap_or_else(|| session_not_found(id, &self.sessions()))
    }

    /// What the window of the default session shows (the empty screen without a session).
    #[must_use]
    pub fn view(&self) -> View {
        self.default_slot()
            .map_or_else(|| Slot::new(SessionId(0)).view(), Slot::view)
    }

    /// What the window of session `id` shows.
    #[must_use]
    pub fn view_of(&self, id: SessionId) -> Option<View> {
        self.sessions.get(&id).map(Slot::view)
    }

    /// The HIG findings of the default session's render, for the window's overlay.
    pub fn hig_findings(&mut self) -> Vec<swiftpeek_lint::Finding> {
        self.default_session()
            .map(|id| self.hig_findings_of(id))
            .unwrap_or_default()
    }

    /// The HIG findings of session `id`'s render.
    pub fn hig_findings_of(&mut self, id: SessionId) -> Vec<swiftpeek_lint::Finding> {
        self.with_slot(id, |s, _| s.hig().to_vec())
            .unwrap_or_default()
    }

    /// The accessibility inspector's VoiceOver stops of the default session, in order.
    pub fn accessibility_items(&mut self) -> Vec<AccessibilityItem> {
        self.default_session()
            .map(|id| self.accessibility_items_of(id))
            .unwrap_or_default()
    }

    /// The accessibility inspector's VoiceOver stops of session `id`, in order (for the
    /// window's overlay and `get_ui_tree`).
    pub fn accessibility_items_of(&mut self, id: SessionId) -> Vec<AccessibilityItem> {
        self.with_slot(id, |s, _| s.accessibility_items())
            .unwrap_or_default()
    }

    /// Reopens the default session's preview from disk (hot reload after a file change): its
    /// state is kept where identity and type still match; a version with syntax errors keeps
    /// the last good render. `None` when no preview is open.
    pub fn reload(&mut self) -> Option<Outcome> {
        let id = self.default_session()?;
        self.reload_session(id)
    }

    /// Reopens session `id`'s preview from disk; `None` when it shows no preview.
    pub fn reload_session(&mut self, id: SessionId) -> Option<Outcome> {
        let out = self.with_slot(id, Slot::reload).flatten();
        self.prune();
        out
    }

    /// The sessions whose scope covers one of `changed` (every session with a preview when
    /// `changed` is empty: "too many changes to list").
    #[must_use]
    pub fn sessions_affected_by(&self, changed: &[PathBuf]) -> Vec<SessionId> {
        self.sessions
            .values()
            .filter(|s| {
                s.active.as_ref().is_some_and(|a| {
                    changed.is_empty()
                        || changed
                            .iter()
                            .any(|p| a.index.scope().covers(p) || same_file(p, &a.path))
                })
            })
            .map(|s| s.id)
            .collect()
    }

    /// Hot reload after file changes: reopens every session whose scope covers a changed path
    /// (all sessions when `changed` is empty). Sessions of the same scope share one refresh
    /// of its index and one scan of its resources.
    pub fn reload_changed(&mut self, changed: &[PathBuf]) -> Vec<(SessionId, Outcome)> {
        let ids = self.sessions_affected_by(changed);
        self.caches.batch = Some(Batch::default());
        let mut out = Vec::new();
        for id in ids {
            if let Some(o) = self.with_slot(id, Slot::reload).flatten() {
                out.push((id, o));
            }
        }
        self.caches.batch = None;
        self.prune();
        out
    }

    /// Shows `path` to a person (`swiftpeek <file>`): reloads the session already showing it,
    /// else opens it in the default session when that one shows nothing (the empty window),
    /// else in a new session. The outcome's data names the session.
    pub fn open_for_person(&mut self, path: &str) -> Outcome {
        let file = resolve_path(&self.cwd, path);
        let showing = self.order.iter().rev().copied().find(|id| {
            self.sessions
                .get(id)
                .and_then(|s| s.active.as_ref())
                .is_some_and(|a| a.path == file)
        });
        if let Some(id) = showing
            && let Some(out) = self.reload_session(id)
        {
            self.touch(id);
            return out;
        }
        let empty = self
            .default_slot()
            .filter(|s| s.active.is_none())
            .map(|s| s.id);
        let open = |session: Option<SessionId>| Request {
            command: Command::OpenPreview {
                path: path.to_owned(),
                preview: None,
                view: None,
                root: None,
                new_session: session.is_none(),
            },
            screenshot: false,
            session,
        };
        self.execute(open(empty))
    }
}

/// `true` when `a` and `b` name the same file (spelled canonically or not).
fn same_file(a: &Path, b: &Path) -> bool {
    a == b
        || std::fs::canonicalize(a)
            .ok()
            .zip(std::fs::canonicalize(b).ok())
            .is_some_and(|(x, y)| x == y)
}

impl Slot {
    fn new(id: SessionId) -> Self {
        Self {
            id,
            active: None,
            refs: Refs::default(),
            generation: 0,
            device: swiftpeek_devices::default_device(),
            scheme: Scheme::Light,
            dynamic_type: DynamicTypeSize::Large,
            locale: &swiftpeek_runtime::locale::EN_US,
            right_to_left: false,
            ios: None,
            reported: BTreeSet::new(),
        }
    }

    /// After an internal failure: reopens the preview from scratch (view state is lost).
    fn recover(&mut self, cx: &mut Cx<'_>) {
        let Some(active) = self.active.take() else {
            return;
        };
        let open = active.open.clone();
        drop(active);
        if let Command::OpenPreview {
            path,
            preview,
            view,
            root,
            ..
        } = open
        {
            let _ = self.open_preview(cx, &path, preview, view, root);
        }
    }

    /// Reopens the preview from disk (hot reload); `None` when there is none.
    fn reload(&mut self, cx: &mut Cx<'_>) -> Option<Outcome> {
        let open = self.active.as_ref()?.open.clone();
        match open {
            Command::OpenPreview {
                path,
                preview,
                view,
                root,
                ..
            } => Some(self.open_preview(cx, &path, preview, view, root)),
            _ => None,
        }
    }

    /// Session, file, preview, title, device, appearance, generation (`list_sessions`).
    fn brief_json(&self) -> Json {
        let mut m = Map::new();
        m.insert("session".into(), Json::from(self.id.to_string()));
        if let Some(a) = &self.active {
            m.insert("file".into(), Json::from(a.key.as_str()));
            m.insert("root".into(), Json::from(display_path(a.index.root())));
            m.insert(
                "preview".into(),
                match &a.view {
                    Some(v) => json!({ "view": v }),
                    None => json!({ "index": a.preview, "name": a.previews.get(a.preview) }),
                },
            );
            if let Some(t) = a.snap.title() {
                m.insert("title".into(), Json::from(t));
            }
            m.insert("stale".into(), Json::Bool(!a.stale.is_empty()));
        }
        m.insert("generation".into(), Json::from(self.generation));
        m.insert("device".into(), Json::from(self.device.id));
        m.insert("appearance".into(), Json::from(self.scheme.as_str()));
        Json::Object(m)
    }

    fn run(&mut self, cmd: Command) -> Outcome {
        match cmd {
            Command::Screenshot {
                appearance,
                scale,
                frame,
            } => self
                .screenshot(appearance, scale, frame)
                .unwrap_or_else(|e| e),
            Command::GetUiTree {
                root,
                depth,
                include,
            } => self.ui_tree(root.as_ref(), depth, include),
            Command::GetDiagnostics {
                severity,
                categories,
                code,
                element,
            } => self.diagnostics(
                severity.as_deref(),
                &categories,
                code.as_deref(),
                element.as_deref(),
            ),
            Command::Tap {
                target,
                count,
                duration,
            } => match (count, duration) {
                (1, None) => self.tap(&target),
                _ => self.press(&target, count, duration),
            },
            Command::Drag {
                from,
                to,
                steps,
                hold,
            } => self.drag(&from, &to, steps, hold),
            Command::TypeText {
                target,
                text,
                replace,
                submit,
            } => self.type_text(target.as_ref(), &text, replace, submit),
            Command::PressKey { key } => {
                let k = match key {
                    KeyName::Return => Key::Return,
                    KeyName::Escape => Key::Escape,
                    KeyName::Backspace => Key::Backspace,
                    KeyName::Delete => Key::Delete,
                    KeyName::Left => Key::Left,
                    KeyName::Right => Key::Right,
                    KeyName::Home => Key::Home,
                    KeyName::End => Key::End,
                };
                self.act(None, |a| Ok(a.session.key(k)))
            }
            Command::Scroll {
                target,
                direction,
                amount,
                to,
            } => self.scroll(target.as_ref(), direction, amount, to.as_ref()),
            Command::NavigateBack => self.act(None, |a| Ok(a.session.navigate_back())),
            Command::SetEnvironment {
                device,
                appearance,
                orientation,
                dynamic_type,
                locale,
                right_to_left,
                theme,
            } => self.set_environment(
                device.as_deref(),
                appearance,
                orientation.map(|o| match o {
                    swiftpeek_protocol::Orientation::Portrait => Orientation::Portrait,
                    swiftpeek_protocol::Orientation::Landscape => Orientation::Landscape,
                }),
                dynamic_type.as_deref(),
                (locale.as_deref(), right_to_left),
                theme,
            ),
            Command::ResetState => self.act(None, |a| {
                a.session.reset_state();
                Ok(true)
            }),
            // Handled by `Engine::execute`.
            Command::Capabilities
            | Command::OpenPreview { .. }
            | Command::ListSessions
            | Command::CloseSession => capabilities(),
        }
    }

    // ---- open / reload ----------------------------------------------------------------

    fn open_preview(
        &mut self,
        cx: &mut Cx<'_>,
        path: &str,
        preview: Option<PreviewSel>,
        view: Option<String>,
        root: Option<String>,
    ) -> Outcome {
        let open_cmd = Command::OpenPreview {
            path: path.to_owned(),
            preview: preview.clone(),
            view: view.clone(),
            root: root.clone(),
            new_session: false,
        };
        let file = resolve_path(cx.cwd, path);
        if !file.is_file() {
            return Outcome::error(
                "file.not-found",
                format!("{} is not a file.", display_path(&file)),
                json!({ "path": path }),
            );
        }
        let scope = match &root {
            Some(r) => {
                let r = resolve_path(cx.cwd, r);
                if !r.is_dir() {
                    return Outcome::error(
                        "file.not-found",
                        format!("The root {} is not a directory.", r.display()),
                        json!({ "root": r.display().to_string() }),
                    );
                }
                Scope::folder(r)
            }
            None => cx.caches.scope_for(&file),
        };
        // The index of the scope (shared with the sessions of the same scope): only changed
        // files are parsed again.
        let (index, parsed) = cx.caches.index(scope);
        let Some(key) = key_in(&index, &file) else {
            return Outcome::error(
                "file.outside-root",
                format!(
                    "{} is not under the project root {}.",
                    file.display(),
                    index.root().display()
                ),
                json!({}),
            );
        };
        // Last-good-render: a reload that breaks the file keeps the previous render (checked
        // before choosing the preview: a broken file may have lost its `#Preview`).
        let same_request = self
            .active
            .as_ref()
            .is_some_and(|a| a.path == file && a.open == open_cmd);
        if same_request && let Some(out) = self.keep_if_broken(&index, &key) {
            return out;
        }
        let (assets, scan) = cx.caches.assets(index.scope());
        let previews: Vec<String> = swiftpeek_runtime::screens(&index, &key, &assets)
            .into_iter()
            .map(|s| s.label)
            .collect();
        let mut note = None;
        // Which preview: a view by name, a preview by index or name, or the first one.
        let view = match view {
            Some(v) => Some(v),
            None if previews.is_empty() && preview.is_none() => {
                let views: Vec<String> = index
                    .view_types()
                    .into_iter()
                    .filter(|s| s.file == key)
                    .map(|s| s.symbol.name.clone())
                    .collect();
                let Some(first) = views.first().cloned() else {
                    return Outcome::error(
                        "preview.not-found",
                        format!(
                            "{key} has no preview (#Preview, PreviewProvider) and declares no View."
                        ),
                        json!({ "file": key }),
                    );
                };
                note = Some(format!(
                    "{key} has no preview; showing `{first}` (pass `view` to choose among: {})",
                    views.join(", ")
                ));
                Some(first)
            }
            None => None,
        };
        let (index, preview_key, n) = match &view {
            Some(v) => {
                // An index of its own: the in-memory preview is not shared.
                let mut own = (*index).clone();
                own.set_file(
                    VIEW_PREVIEW_KEY,
                    &format!("import SwiftUI\n\n#Preview {{\n    {v}()\n}}\n"),
                );
                (Arc::new(own), VIEW_PREVIEW_KEY.to_owned(), 0)
            }
            None => {
                let n = match &preview {
                    None => 0,
                    Some(PreviewSel::Index(i)) => *i,
                    Some(PreviewSel::Name(name)) => match previews.iter().position(|l| l == name) {
                        Some(i) => i,
                        None => {
                            return Outcome::error(
                                "preview.not-found",
                                format!("{key} has no preview named \"{name}\"."),
                                json!({ "previews": previews }),
                            );
                        }
                    },
                };
                if n >= previews.len() {
                    return Outcome::error(
                        "preview.not-found",
                        format!(
                            "{key} has {} preview(s); there is no preview {n}.",
                            previews.len()
                        ),
                        json!({ "previews": previews }),
                    );
                }
                (index, key.clone(), n)
            }
        };
        let same = self.active.as_ref().is_some_and(|a| {
            a.path == file && a.preview_key == preview_key && a.preview == n && a.view == view
        });
        if same && let Some(out) = self.keep_if_broken(&index, &key) {
            return out;
        }
        let options = RenderOptions {
            device: self.device,
            scheme: self.scheme,
            chrome: true,
            dynamic_type: self.dynamic_type,
            locale: self.locale,
            right_to_left: self.right_to_left,
            ios: self.ios,
        };
        *cx.last_open = OpenStats {
            files: index.len(),
            parsed,
            assets: scan,
        };
        let Some(mut session) = Session::open(&index, &preview_key, n, options, assets) else {
            return Outcome::error(
                "preview.not-found",
                format!("Preview {n} of {preview_key} cannot be evaluated."),
                json!({ "previews": previews }),
            );
        };
        session.set_rasterize(false);
        if !same {
            self.refs.clear();
        }
        // Hot reload: the new version takes over the view state of the previous one.
        if same && let Some(old) = &self.active {
            session.adopt_state(&old.session);
        }
        let rendered = settle(&mut session);
        let adopted = session.adopted_state();
        let snap = ui::snapshot(&rendered, &mut session, &mut self.refs);
        self.active = Some(Active {
            index,
            path: file,
            key: key.clone(),
            preview_key,
            preview: n,
            view: view.clone(),
            open: open_cmd,
            session,
            rendered,
            snap,
            stale: Vec::new(),
            previews: previews.clone(),
            hig: None,
        });
        self.generation += 1;
        let all = self.all_diagnostics();
        self.reported = all.iter().map(diag_key).collect();
        let mut data = self.status_json();
        let counts = severity_counts(&all);
        if let Json::Object(m) = &mut data {
            m.insert("reloaded".into(), Json::Bool(same));
            if same {
                m.insert(
                    "state".into(),
                    json!({ "kept": adopted.0, "reset": adopted.1 }),
                );
            }
            m.insert(
                "previews".into(),
                Json::Array(
                    previews
                        .iter()
                        .enumerate()
                        .map(|(i, l)| json!({ "index": i, "name": l }))
                        .collect(),
                ),
            );
            let active_preview = match &view {
                Some(v) => json!({ "view": v }),
                None => json!({ "index": n, "name": previews.get(n) }),
            };
            m.insert("active".into(), active_preview);
            m.insert("diagnostics".into(), counts.clone());
            let notable: Vec<Json> = all
                .iter()
                .filter(|d| d.severity != Severity::Info)
                .take(10)
                .map(|d| self.diag_with_element(d))
                .collect();
            if !notable.is_empty() {
                m.insert("warnings".into(), Json::Array(notable));
            }
            if let Some(n) = &note {
                m.insert("note".into(), Json::from(n.as_str()));
            }
        }
        let shown = match &view {
            Some(v) => format!("view {v}"),
            None => format!(
                "preview {n} ({})",
                previews.get(n).map_or("?", String::as_str)
            ),
        };
        let title = self
            .active
            .as_ref()
            .and_then(|a| a.snap.title())
            .map(|t| format!(", title \"{t}\""))
            .unwrap_or_default();
        Outcome::ok(
            format!(
                "Opened {shown} of {key} in session {} on {} ({}){title}; generation {}; {} error(s), {} warning(s).",
                self.id,
                self.device.name,
                self.scheme.as_str(),
                self.generation,
                counts.get("error").unwrap_or(&Json::Null),
                counts.get("warning").unwrap_or(&Json::Null)
            ),
            data,
        )
    }

    /// When file `key` of `index` has syntax errors: keeps the active preview's last good
    /// render, marked stale with the file's diagnostics, and answers so.
    fn keep_if_broken(&mut self, index: &ProjectIndex, key: &str) -> Option<Outcome> {
        let file_diags: Vec<Diagnostic> = index
            .diagnostics()
            .into_iter()
            .filter(|d| d.file == key)
            .collect();
        let broken: Vec<&Diagnostic> = file_diags
            .iter()
            .filter(|d| d.category == Category::Syntax && d.severity == Severity::Error)
            .collect();
        let first = broken.first().map(|d| d.to_string())?;
        let errors: Vec<Json> = broken.iter().map(|d| diag_json(d, None)).collect();
        self.active.as_mut()?.stale = file_diags;
        let mut data = self.status_json();
        if let Json::Object(m) = &mut data {
            m.insert("reloaded".into(), Json::Bool(false));
            m.insert("errors".into(), Json::Array(errors));
        }
        Some(Outcome::ok(
            format!(
                "{key} has syntax errors; keeping the last good render (stale). First error: {first}"
            ),
            data,
        ))
    }

    /// `generation`, `stale`, file, device, appearance, title, navigation.
    /// The theme drawn: `ios26` or `ios18`.
    fn theme_name(&self) -> &'static str {
        if self.ios.unwrap_or(self.device.ios) >= 26 {
            "ios26"
        } else {
            "ios18"
        }
    }

    fn status_json(&self) -> Json {
        let mut m = Map::new();
        m.insert("session".into(), Json::from(self.id.to_string()));
        m.insert("generation".into(), Json::from(self.generation));
        if let Some(a) = &self.active {
            m.insert("stale".into(), Json::Bool(!a.stale.is_empty()));
            m.insert("file".into(), Json::from(a.key.as_str()));
            m.insert("root".into(), Json::from(display_path(a.index.root())));
            if let Some((name, kind)) = a.index.scope().target() {
                let project = a
                    .index
                    .scope()
                    .project()
                    .and_then(|p| p.strip_prefix(a.index.root()).ok())
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                m.insert(
                    "target".into(),
                    json!({
                        "name": name,
                        "kind": kind.as_str(),
                        "project": project,
                        "dependencies": a.index.scope().dependencies(),
                    }),
                );
            }
            if let Some(t) = a.snap.title() {
                m.insert("title".into(), Json::from(t));
            }
        }
        m.insert("device".into(), Json::from(self.device.id));
        m.insert(
            "orientation".into(),
            Json::from(self.device.orientation.as_str()),
        );
        m.insert("appearance".into(), Json::from(self.scheme.as_str()));
        m.insert("dynamicType".into(), Json::from(self.dynamic_type.as_str()));
        m.insert("locale".into(), Json::from(self.locale.id));
        m.insert(
            "layoutDirection".into(),
            Json::from(if self.right_to_left {
                "rightToLeft"
            } else {
                "leftToRight"
            }),
        );
        m.insert("theme".into(), Json::from(self.theme_name()));
        Json::Object(m)
    }

    // ---- actions ------------------------------------------------------------------------

    /// Runs `f` on the active preview, settles, and answers the UI diff, the new diagnostics
    /// and the generation. `f` answers whether anything reacted, or a failed outcome.
    fn act(
        &mut self,
        target: Option<Json>,
        f: impl FnOnce(&mut Active) -> Result<bool, Outcome>,
    ) -> Outcome {
        let Some(a) = self.active.as_mut() else {
            return Outcome::error("preview.none", "No preview is open.", json!({}));
        };
        let reacted = match f(a) {
            Ok(r) => r,
            Err(o) => return o,
        };
        let rendered = settle(&mut a.session);
        let snap = ui::snapshot(&rendered, &mut a.session, &mut self.refs);
        let diff = ui::diff(&a.snap, &snap);
        // Equal display lists give equal pixels: no rasterization needed to know.
        let changed = rendered.tree != a.rendered.tree || rendered.list != a.rendered.list;
        a.rendered = rendered;
        a.snap = snap;
        if changed {
            self.generation += 1;
        }
        let fresh: Vec<Diagnostic> = self
            .all_diagnostics()
            .into_iter()
            .filter(|d| !self.reported.contains(&diag_key(d)))
            .collect();
        for d in &fresh {
            self.reported.insert(diag_key(d));
        }
        let mut data = self.status_json();
        let summary = summarize(reacted, changed, &diff, &fresh, self.generation);
        if let Json::Object(m) = &mut data {
            m.insert("reacted".into(), Json::Bool(reacted));
            m.insert("changed".into(), Json::Bool(changed));
            if let Some(t) = target {
                m.insert("target".into(), t);
            }
            m.insert("diff".into(), diff);
            if !fresh.is_empty() {
                m.insert(
                    "diagnostics".into(),
                    Json::Array(fresh.iter().map(|d| self.diag_with_element(d)).collect()),
                );
            }
        }
        Outcome::ok(summary, data)
    }

    fn tap(&mut self, target: &Target) -> Outcome {
        if let Target::Point { x, y } = *target {
            return self.act(Some(json!({ "point": { "x": x, "y": y } })), |a| {
                Ok(a.session.tap_at(Point::new(x, y)))
            });
        }
        let a = match self.active.as_ref() {
            Some(a) => a,
            None => return Outcome::error("preview.none", "No preview is open.", json!({})),
        };
        let nodes = match candidates(a, target) {
            Ok(n) => n,
            Err(e) => return e,
        };
        let tree = &a.rendered.tree;
        let mut tappable: Vec<NodeId> = Vec::new();
        for n in &nodes {
            let t = tappable_for(a, *n);
            if let Some(t) = t
                && !tappable.contains(&t)
            {
                tappable.push(t);
            }
        }
        if tappable.is_empty() {
            // A disabled control does not react; that is a fact about the screen, not an error.
            let disabled = nodes.iter().find_map(|&n| {
                a.snap
                    .element_of(n)
                    .and_then(|i| a.snap.elements.get(i))
                    .filter(|e| !e.enabled)
            });
            if let Some(e) = disabled {
                let brief = ui::brief(e);
                return self.act(Some(brief), |_| Ok(false));
            }
        }
        let node = match one(a, target, &tappable, &nodes, "tappable") {
            Ok(n) => n,
            Err(e) => return e,
        };
        let identity = tree.get(node).map(|n| n.id.clone()).unwrap_or_default();
        let brief = a
            .snap
            .element_of(node)
            .and_then(|i| a.snap.elements.get(i))
            .map(ui::brief);
        self.act(brief, move |a| Ok(a.session.tap(&identity)))
    }

    /// A long press (`duration`, seconds) or `count` taps in a row on `target`.
    fn press(&mut self, target: &Target, count: u32, duration: Option<f64>) -> Outcome {
        if let Target::Point { x, y } = *target {
            let p = Point::new(x, y);
            return self.act(Some(json!({ "point": { "x": x, "y": y } })), |a| {
                Ok(match duration {
                    Some(d) => a.session.long_press_at(p, d * 1000.0),
                    None => a.session.tap_count_at(p, count),
                })
            });
        }
        let a = match self.active.as_ref() {
            Some(a) => a,
            None => return Outcome::error("preview.none", "No preview is open.", json!({})),
        };
        let nodes = match candidates(a, target) {
            Ok(n) => n,
            Err(e) => return e,
        };
        let node = match one(a, target, &nodes, &nodes, "an element") {
            Ok(n) => n,
            Err(e) => return e,
        };
        let identity = a
            .rendered
            .tree
            .get(node)
            .map(|n| n.id.clone())
            .unwrap_or_default();
        let brief = a
            .snap
            .element_of(node)
            .and_then(|i| a.snap.elements.get(i))
            .map(ui::brief);
        self.act(brief, move |a| {
            Ok(match duration {
                Some(d) => a.session.long_press(&identity, d * 1000.0),
                None => a.session.tap_count(&identity, count),
            })
        })
    }

    /// The point a drag starts or ends at: a point, or an element's centre.
    fn drag_point(&self, target: &Target) -> Result<Point, Outcome> {
        if let Target::Point { x, y } = *target {
            return Ok(Point::new(x, y));
        }
        let Some(a) = self.active.as_ref() else {
            return Err(Outcome::error(
                "preview.none",
                "No preview is open.",
                json!({}),
            ));
        };
        let nodes = candidates(a, target)?;
        let node = one(a, target, &nodes, &nodes, "an element")?;
        // The middle of what shows: a finger stays on the screen.
        let shown = a.rendered.visible_frames().get(node).copied().flatten();
        let f = shown
            .or_else(|| a.rendered.frames.get(node).copied())
            .unwrap_or_default();
        Ok(Point::new(f.x + f.width / 2.0, f.y + f.height / 2.0))
    }

    /// Drags a finger from `from` to `to` in `steps` moves (default: one per 10 pt), after it
    /// rested `hold` seconds.
    fn drag(&mut self, from: &Target, to: &DragTo, steps: Option<u32>, hold: f64) -> Outcome {
        let start = match self.drag_point(from) {
            Ok(p) => p,
            Err(e) => return e,
        };
        let end = match to {
            DragTo::Target(t) => match self.drag_point(t) {
                Ok(p) => p,
                Err(e) => return e,
            },
            DragTo::By { dx, dy } => Point::new(start.x + dx, start.y + dy),
        };
        let distance = (end.x - start.x).hypot(end.y - start.y);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = steps.unwrap_or_else(|| (distance / 10.0).round().clamp(2.0, 30.0) as u32);
        let brief = json!({
            "from": { "x": start.x, "y": start.y },
            "to": { "x": end.x, "y": end.y },
        });
        self.act(Some(brief), move |a| {
            Ok(a.session.swipe_held(start, end, steps, hold))
        })
    }

    fn type_text(
        &mut self,
        target: Option<&Target>,
        text: &str,
        replace: bool,
        submit: bool,
    ) -> Outcome {
        let Some(a) = self.active.as_ref() else {
            return Outcome::error("preview.none", "No preview is open.", json!({}));
        };
        let (identity, brief) = match target {
            None => {
                if a.session.focused().is_none() {
                    return Outcome::error(
                        "target.no-focus",
                        "No text field is focused: pass a `target`.",
                        json!({ "fields": fields_json(a) }),
                    );
                }
                (None, None)
            }
            Some(t) => {
                let nodes = match candidates(a, t) {
                    Ok(n) => n,
                    Err(e) => return e,
                };
                let mut fields: Vec<NodeId> = Vec::new();
                for &n in &nodes {
                    if let Some(f) = field_for(a, n)
                        && !fields.contains(&f)
                    {
                        fields.push(f);
                    }
                }
                let node = match one(a, t, &fields, &nodes, "a text field") {
                    Ok(n) => n,
                    Err(e) => return e,
                };
                let brief = a
                    .snap
                    .element_of(node)
                    .and_then(|i| a.snap.elements.get(i))
                    .map(ui::brief);
                (a.rendered.tree.get(node).map(|n| n.id.clone()), brief)
            }
        };
        let text = text.to_owned();
        self.act(brief, move |a| {
            Ok(a.session
                .type_text(identity.as_deref(), &text, replace, submit))
        })
    }

    fn scroll(
        &mut self,
        target: Option<&Target>,
        direction: Option<Direction>,
        amount: Option<f32>,
        to: Option<&Target>,
    ) -> Outcome {
        let Some(a) = self.active.as_ref() else {
            return Outcome::error("preview.none", "No preview is open.", json!({}));
        };
        // The scroll view.
        let scroll_node = match target {
            Some(t) => {
                let nodes = match candidates(a, t) {
                    Ok(n) => n,
                    Err(e) => return e,
                };
                let mut views: Vec<NodeId> = Vec::new();
                for &n in &nodes {
                    if let Some(s) = scroll_ancestor(a, n)
                        && !views.contains(&s)
                    {
                        views.push(s);
                    }
                }
                match one(a, t, &views, &nodes, "inside a scroll view") {
                    Ok(n) => Some(n),
                    Err(e) => return e,
                }
            }
            None => None,
        };
        if let Some(to) = to {
            return self.scroll_to(to, scroll_node);
        }
        let scroll_node = match scroll_node.or_else(|| largest_scroll_view(a)) {
            Some(n) => n,
            None => {
                return Outcome::error(
                    "target.no-scroll-view",
                    "There is no scroll view or list on screen.",
                    json!({}),
                );
            }
        };
        let frame = a
            .rendered
            .frames
            .get(scroll_node)
            .copied()
            .unwrap_or_default();
        let identity = a
            .rendered
            .tree
            .get(scroll_node)
            .map(|n| n.id.clone())
            .unwrap_or_default();
        let brief = a
            .snap
            .element_of(scroll_node)
            .and_then(|i| a.snap.elements.get(i))
            .map(ui::brief);
        let dir = direction.unwrap_or(Direction::Down);
        let amount = amount.unwrap_or(
            0.8 * match dir {
                Direction::Up | Direction::Down => frame.height,
                Direction::Left | Direction::Right => frame.width,
            },
        );
        let (dx, dy) = match dir {
            Direction::Down => (0.0, amount),
            Direction::Up => (0.0, -amount),
            Direction::Right => (amount, 0.0),
            Direction::Left => (-amount, 0.0),
        };
        self.act(brief, move |a| Ok(a.session.scroll(&identity, dx, dy)))
    }

    /// Scrolls until the element `to` is fully visible in its scroll view.
    fn scroll_to(&mut self, to: &Target, within: Option<NodeId>) -> Outcome {
        let Some(a) = self.active.as_ref() else {
            return Outcome::error("preview.none", "No preview is open.", json!({}));
        };
        let nodes = match candidates(a, to) {
            Ok(n) => n,
            Err(e) => return e,
        };
        let elements: Vec<NodeId> = {
            let mut v = Vec::new();
            for &n in &nodes {
                if !v.contains(&n) {
                    v.push(n);
                }
            }
            v
        };
        let node = match one(a, to, &elements, &nodes, "on screen") {
            Ok(n) => n,
            Err(e) => return e,
        };
        let Some(identity) = a.rendered.tree.get(node).map(|n| n.id.clone()) else {
            return Outcome::error("target.not-found", "The element went away.", json!({}));
        };
        let Some(scroll) = within.or_else(|| scroll_ancestor(a, node)) else {
            return Outcome::error(
                "target.no-scroll-view",
                format!("{} is not inside a scroll view.", to.describe()),
                json!({}),
            );
        };
        let Some(scroll_id) = a.rendered.tree.get(scroll).map(|n| n.id.clone()) else {
            return Outcome::error("target.not-found", "The scroll view went away.", json!({}));
        };
        let brief = a
            .snap
            .element_of(node)
            .and_then(|i| a.snap.elements.get(i))
            .map(ui::brief);
        self.act(brief, move |a| {
            let mut moved = false;
            for _ in 0..MAX_SCROLL_STEPS {
                let find = |r: &Rendered, id: &str| r.tree.nodes.iter().position(|n| n.id == id);
                let (Some(t), Some(s)) =
                    (find(&a.rendered, &identity), find(&a.rendered, &scroll_id))
                else {
                    break;
                };
                let (Some(tf), Some(sf)) = (a.rendered.frames.get(t), a.rendered.frames.get(s))
                else {
                    break;
                };
                let (dx, dy) = (
                    delta(tf.x, tf.width, sf.x, sf.width),
                    delta(tf.y, tf.height, sf.y, sf.height),
                );
                if dx.abs() < 0.5 && dy.abs() < 0.5 {
                    break;
                }
                if !a.session.scroll(&scroll_id, dx, dy) {
                    break;
                }
                moved = true;
                a.rendered = a.session.render();
            }
            Ok(moved)
        })
    }

    fn set_environment(
        &mut self,
        device: Option<&str>,
        appearance: Option<Appearance>,
        orientation: Option<Orientation>,
        dynamic_type: Option<&str>,
        (locale, right_to_left): (Option<&str>, Option<bool>),
        theme: Option<Option<u8>>,
    ) -> Outcome {
        let orientation = orientation.unwrap_or(self.device.orientation);
        let device = match device {
            None => self.device.oriented(orientation),
            Some(id) => match swiftpeek_devices::by_id_oriented(id, orientation) {
                Some(d) => d,
                None => {
                    let ids: Vec<&str> = swiftpeek_devices::ALL.iter().map(|d| d.id).collect();
                    return Outcome::error(
                        "environment.unknown-device",
                        format!("Unknown device `{id}`."),
                        json!({ "devices": ids }),
                    );
                }
            },
        };
        let dynamic_type = match dynamic_type {
            None => self.dynamic_type,
            Some(name) => match DynamicTypeSize::from_name(name) {
                Some(d) => d,
                None => {
                    let sizes: Vec<&str> =
                        DynamicTypeSize::ALL.iter().map(|d| d.as_str()).collect();
                    return Outcome::error(
                        "environment.unknown-dynamic-type",
                        format!("Unknown Dynamic Type size `{name}`."),
                        json!({ "dynamicType": sizes }),
                    );
                }
            },
        };
        let locale = match locale {
            None => self.locale,
            Some(id) => match swiftpeek_runtime::locale::by_id(id) {
                Some(l) => l,
                None => {
                    let ids: Vec<&str> = swiftpeek_runtime::locale::ALL
                        .iter()
                        .map(|l| l.id)
                        .collect();
                    return Outcome::error(
                        "environment.unknown-locale",
                        format!("Locale `{id}` is not supported."),
                        json!({ "locales": ids }),
                    );
                }
            },
        };
        // A new locale brings its direction unless one is given.
        let right_to_left = right_to_left.unwrap_or(if std::ptr::eq(locale, self.locale) {
            self.right_to_left
        } else {
            locale.rtl
        });
        self.device = device;
        self.dynamic_type = dynamic_type;
        self.locale = locale;
        self.right_to_left = right_to_left;
        if let Some(t) = theme {
            self.ios = t;
        }
        let ios = self.ios;
        if let Some(ap) = appearance {
            self.scheme = if ap == Appearance::Dark {
                Scheme::Dark
            } else {
                Scheme::Light
            };
        }
        let (dev, scheme) = (self.device, self.scheme);
        self.act(None, move |a| {
            let o = a.session.options();
            let before = (
                o.device.id,
                o.device.orientation,
                o.scheme,
                o.dynamic_type,
                o.locale.id,
                o.right_to_left,
                o.ios_major(),
            );
            a.session.set_device(dev);
            a.session.set_scheme(scheme);
            a.session.set_dynamic_type(dynamic_type);
            a.session.set_locale(locale, right_to_left);
            a.session.set_ios(ios);
            let major = a.session.options().ios_major();
            Ok(before
                != (
                    dev.id,
                    dev.orientation,
                    scheme,
                    dynamic_type,
                    locale.id,
                    right_to_left,
                    major,
                ))
        })
    }

    // ---- observation --------------------------------------------------------------------

    fn screenshot(
        &mut self,
        appearance: Appearance,
        scale: Option<f32>,
        framed: bool,
    ) -> Result<Outcome, Outcome> {
        let current = self.scheme;
        let scale = scale.unwrap_or(DEFAULT_SCALE);
        let Some(a) = self.active.as_mut() else {
            return Err(Outcome::error(
                "preview.none",
                "No preview is open.",
                json!({}),
            ));
        };
        let schemes: Vec<Scheme> = match appearance {
            Appearance::Current => vec![current],
            Appearance::Light => vec![Scheme::Light],
            Appearance::Dark => vec![Scheme::Dark],
            Appearance::Both => vec![Scheme::Light, Scheme::Dark],
        };
        let mut images = Vec::new();
        let mut sizes = Vec::new();
        let mut switched = false;
        for s in schemes {
            let frame = if s == current {
                raster(&a.rendered, scale)
            } else {
                a.session.set_scheme(s);
                switched = true;
                let r = settle(&mut a.session);
                raster(&r, scale)
            };
            let frame = if framed {
                swiftpeek_runtime::bezel::framed(&frame, a.session.options().device, scale)
            } else {
                frame
            };
            let png = swiftpeek_render::encode_png(&frame).map_err(|e| {
                Outcome::error("engine.png", format!("PNG encoding failed: {e}"), json!({}))
            })?;
            sizes.push(json!({ "appearance": s.as_str(), "width": frame.width, "height": frame.height, "bytes": png.len() }));
            images.push(Png {
                label: s.as_str().to_owned(),
                bytes: png,
            });
        }
        if switched {
            a.session.set_scheme(current);
            a.rendered = settle(&mut a.session);
            a.snap = ui::snapshot(&a.rendered, &mut a.session, &mut self.refs);
        }
        let mut data = self.status_json();
        if let Json::Object(m) = &mut data {
            m.insert("images".into(), Json::Array(sizes));
            m.insert("scale".into(), json!(scale));
            if framed {
                m.insert("frame".into(), Json::Bool(true));
            }
        }
        let labels: Vec<&str> = images.iter().map(|i| i.label.as_str()).collect();
        let mut out = Outcome::ok(
            format!(
                "Screenshot ({}) at {scale}x, generation {}{}.",
                labels.join(" + "),
                self.generation,
                if self.active.as_ref().is_some_and(|a| !a.stale.is_empty()) {
                    ", stale (the file has errors; last good render)"
                } else {
                    ""
                }
            ),
            data,
        );
        out.images = images;
        Ok(out)
    }

    fn ui_tree(
        &mut self,
        root: Option<&Target>,
        depth: Option<usize>,
        include: Include,
    ) -> Outcome {
        let inspector = if include.accessibility {
            self.accessibility_items()
        } else {
            Vec::new()
        };
        let Some(a) = self.active.as_ref() else {
            return Outcome::error("preview.none", "No preview is open.", json!({}));
        };
        let root_el = match root {
            None => None,
            Some(t) => {
                let nodes = match candidates(a, t) {
                    Ok(n) => n,
                    Err(e) => return e,
                };
                let mut els: Vec<usize> = Vec::new();
                for &n in &nodes {
                    if let Some(e) = a.snap.element_of(n)
                        && !els.contains(&e)
                    {
                        els.push(e);
                    }
                }
                match els.as_slice() {
                    [e] => Some(*e),
                    [] => {
                        return Outcome::error(
                            "target.not-found",
                            format!("No element matches {}.", t.describe()),
                            json!({}),
                        );
                    }
                    _ => {
                        return Outcome::error(
                            "target.ambiguous",
                            format!("{} matches {} elements.", t.describe(), els.len()),
                            json!({ "candidates": els.iter().filter_map(|&e| a.snap.elements.get(e)).map(ui::brief).collect::<Vec<_>>() }),
                        );
                    }
                }
            }
        };
        let mut data = self.status_json();
        let count = a
            .snap
            .elements
            .iter()
            .filter(|e| include.hidden || !e.hidden)
            .count();
        if let Json::Object(m) = &mut data {
            m.insert("navigation".into(), a.snap.navigation_json());
            let pres: Vec<Json> = a.snap.presentations().into_iter().map(ui::brief).collect();
            m.insert("presentations".into(), Json::Array(pres));
            if let Some(f) = a.session.focused().and_then(|f| {
                a.rendered
                    .tree
                    .nodes
                    .iter()
                    .position(|n| n.id == f)
                    .and_then(|i| a.snap.element_of(i))
                    .and_then(|e| a.snap.elements.get(e))
            }) {
                m.insert("focused".into(), Json::from(f.r#ref.as_str()));
            }
            m.insert("elements".into(), a.snap.to_json(root_el, depth, include));
            if include.accessibility {
                m.insert("accessibility".into(), a11y::to_json(&inspector, &a.snap));
            }
            if include.nodes {
                let raw = a.rendered.ui_tree_json(a.session.options());
                m.insert(
                    "nodes".into(),
                    serde_json::from_str(&raw).unwrap_or(Json::Null),
                );
            }
        }
        let title = a
            .snap
            .title()
            .map(|t| format!(" \"{t}\""))
            .unwrap_or_default();
        Outcome::ok(
            format!(
                "UI tree of screen{title}: {count} element(s), generation {}.",
                self.generation
            ),
            data,
        )
    }

    /// Project diagnostics, then those of the last render (deduplicated, sorted).
    fn all_diagnostics(&self) -> Vec<Diagnostic> {
        let Some(a) = &self.active else {
            return Vec::new();
        };
        let mut out: Vec<Diagnostic> = Vec::new();
        let mut seen = BTreeSet::new();
        let stale_files: BTreeSet<&str> = a.stale.iter().map(|d| d.file.as_str()).collect();
        let index_diags = a
            .index
            .diagnostics()
            .into_iter()
            .filter(|d| !stale_files.contains(d.file.as_str()));
        for d in index_diags
            .chain(a.stale.iter().cloned())
            .chain(a.rendered.diagnostics.iter().cloned())
        {
            if seen.insert(diag_key(&d)) {
                out.push(d);
            }
        }
        out.sort_by(|x, y| {
            (&x.file, x.range, x.code, &x.message).cmp(&(&y.file, y.range, y.code, &y.message))
        });
        out
    }

    fn diag_with_element(&self, d: &Diagnostic) -> Json {
        let element = self.active.as_ref().and_then(|a| {
            let r = d.range?;
            let at = format!("{}:{}:{}", d.file, r.start.line, r.start.column);
            a.snap
                .elements
                .iter()
                .find(|e| e.source.as_deref() == Some(at.as_str()))
                .map(|e| e.r#ref.clone())
        });
        diag_json(d, element.as_deref())
    }

    /// The HIG findings of the current render (computed once per generation, device and
    /// appearance).
    fn hig(&mut self) -> &[swiftpeek_lint::Finding] {
        let key = (self.generation, self.device.id, self.scheme.as_str());
        let Some(a) = self.active.as_mut() else {
            return &[];
        };
        if a.hig.as_ref().is_none_or(|(k, _)| *k != key) {
            let findings = swiftpeek_lint::check(&a.rendered, a.session.options().device);
            a.hig = Some((key, findings));
        }
        a.hig.as_ref().map_or(&[], |(_, f)| f.as_slice())
    }

    /// The accessibility inspector's VoiceOver stops of the current render, in order (for
    /// the window's overlay and `get_ui_tree`).
    fn accessibility_items(&mut self) -> Vec<AccessibilityItem> {
        let small: Vec<NodeId> = self
            .hig()
            .iter()
            .filter(|f| f.code == swiftpeek_lint::TOUCH_TARGET)
            .map(|f| f.node)
            .collect();
        let Some(a) = self.active.as_ref() else {
            return Vec::new();
        };
        let small: Vec<usize> = small
            .into_iter()
            .filter_map(|n| a.snap.element_of(n))
            .collect();
        a11y::items(&a.snap, &small)
    }

    /// A HIG finding as a diagnostic: its element and the frame concerned are added.
    fn hig_json(&self, f: &swiftpeek_lint::Finding) -> Json {
        let d = Diagnostic {
            code: f.code,
            severity: f.severity,
            category: Category::Hig,
            message: f.message.clone(),
            file: f
                .source
                .as_ref()
                .map(|s| s.file.clone())
                .unwrap_or_default(),
            range: f.source.as_ref().map(|s| s.range),
            hint: f.hint.clone(),
        };
        let element = self.active.as_ref().and_then(|a| {
            a.snap
                .element_of(f.node)
                .and_then(|e| a.snap.elements.get(e))
                .map(|e| e.r#ref.clone())
        });
        let mut j = diag_json(&d, element.as_deref());
        if let Json::Object(m) = &mut j {
            m.insert("frame".into(), ui::frame_json(f.rect));
        }
        j
    }

    fn diagnostics(
        &mut self,
        severity: Option<&str>,
        categories: &[String],
        code: Option<&str>,
        element: Option<&str>,
    ) -> Outcome {
        let min = severity.map_or(2, rank_of);
        let wants = |c: &str| categories.is_empty() || categories.iter().any(|x| x == c);
        let hig: Vec<swiftpeek_lint::Finding> = if wants("hig") {
            self.hig().to_vec()
        } else {
            Vec::new()
        };
        let all = self.all_diagnostics();
        let code_ok = |c: &str| {
            code.is_none_or(|p| {
                c == p
                    || (p.ends_with('.') && c.starts_with(p))
                    || c.strip_prefix(p).is_some_and(|rest| rest.starts_with('.'))
            })
        };
        let mut entries: Vec<(Severity, &'static str, Json)> = all
            .iter()
            .map(|d| (d.severity, d.category.as_str(), self.diag_with_element(d)))
            .collect();
        entries.extend(
            hig.iter()
                .map(|f| (f.severity, Category::Hig.as_str(), self.hig_json(f))),
        );
        let mut by_category = Map::new();
        for (_, c, _) in &entries {
            let n = by_category.get(*c).and_then(Json::as_u64).unwrap_or(0);
            by_category.insert((*c).to_owned(), Json::from(n + 1));
        }
        let severities: Vec<Severity> = entries.iter().map(|e| e.0).collect();
        let list: Vec<Json> = entries
            .into_iter()
            .filter(|(s, c, j)| {
                rank(*s) <= min
                    && wants(c)
                    && code_ok(j.get("code").and_then(Json::as_str).unwrap_or(""))
                    && element.is_none_or(|e| j.get("element").and_then(Json::as_str) == Some(e))
            })
            .map(|(_, _, j)| j)
            .collect();
        let mut data = self.status_json();
        let counts = counts_of(&severities);
        if let Json::Object(m) = &mut data {
            m.insert("counts".into(), counts.clone());
            m.insert("byCategory".into(), Json::Object(by_category));
            m.insert("diagnostics".into(), Json::Array(list.clone()));
        }
        Outcome::ok(
            format!(
                "{} diagnostic(s) shown; total: {} error(s), {} warning(s), {} info{}.",
                list.len(),
                counts.get("error").unwrap_or(&Json::Null),
                counts.get("warning").unwrap_or(&Json::Null),
                counts.get("info").unwrap_or(&Json::Null),
                if wants("hig") {
                    format!(" ({} from HIG checks)", hig.len())
                } else {
                    String::new()
                }
            ),
            data,
        )
    }
}

/// An input event of the window, in points of the device screen.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// A click.
    Tap(Point),
    /// The button went down and the mouse started moving (a touch begins at `at`).
    TouchBegin {
        /// Position.
        at: Point,
        /// How long the button was down before the mouse moved, in seconds.
        held: f64,
    },
    /// The button went up after a drag (the touch ends at `0`).
    TouchEnd(Point),
    /// The button was held without moving for `seconds` (a long press at `at`).
    LongPress {
        /// Position.
        at: Point,
        /// How long the button was held.
        seconds: f64,
    },
    /// A drag with the button down, from one mouse position to the next.
    Drag {
        /// Previous position.
        from: Point,
        /// New position.
        to: Point,
    },
    /// The mouse wheel over `at`: positive `dy` reveals content below.
    Wheel {
        /// Pointer position.
        at: Point,
        /// Horizontal distance in points.
        dx: f32,
        /// Vertical distance in points.
        dy: f32,
    },
    /// Typed text (characters, IME results, paste) for the focused field.
    Text(String),
    /// A key.
    Key(KeyName),
}

/// What the window shows: the screen of the active preview and what its chrome needs.
#[derive(Debug, Clone)]
pub struct View {
    /// The session shown.
    pub session: SessionId,
    /// Generation of the shown state.
    pub generation: u64,
    /// The screen to draw (`None` before a preview is open).
    pub list: Option<swiftpeek_render::DisplayList>,
    /// The first error of a newer version of the file when the screen is the last good
    /// render.
    pub stale: Option<String>,
    /// Device.
    pub device: &'static DeviceProfile,
    /// Appearance.
    pub scheme: Scheme,
    /// Dynamic Type size.
    pub dynamic_type: DynamicTypeSize,
    /// Locale.
    pub locale: &'static Locale,
    /// Right to left.
    pub right_to_left: bool,
    /// The iOS 26 (Liquid Glass) theme is drawn.
    pub ios26: bool,
    /// The file (canonical path).
    pub file: Option<PathBuf>,
    /// Its project root.
    pub root: Option<PathBuf>,
    /// Its index key (`Sources/App/ContentView.swift`).
    pub key: Option<String>,
    /// Navigation title of the screen.
    pub title: Option<String>,
    /// Previews of the file.
    pub previews: Vec<String>,
    /// The shown preview (`None` for a view shown without a preview).
    pub preview: Option<usize>,
    /// A text field has the focus (keys go to it).
    pub editing: bool,
    /// The caret of the focused field (screen points), to place the IME windows.
    pub caret: Option<Rect>,
}

impl Slot {
    /// Applies a window input event (settled like an MCP action).
    fn input(&mut self, input: Input) -> Outcome {
        if self.active.is_none() {
            return Outcome::error("preview.none", "No preview is open.", json!({}));
        }
        match input {
            Input::Tap(p) => self.tap(&Target::Point { x: p.x, y: p.y }),
            Input::TouchBegin { at, held } => {
                self.act(None, |a| Ok(a.session.touch_begin_held(at, held)))
            }
            Input::TouchEnd(p) => self.act(None, |a| Ok(a.session.touch_end(p))),
            Input::LongPress { at, seconds } => self.act(None, |a| {
                Ok(a.session.long_press_at(at, seconds * 1000.0) || a.session.tap_at(at))
            }),
            Input::Drag { from, to } => self.act(None, |a| {
                Ok(if a.session.is_touching() {
                    a.session.touch_move(to)
                } else {
                    a.session.drag(from, to)
                })
            }),
            Input::Wheel { at, dx, dy } => self.act(None, |a| {
                let to = Point::new(at.x - dx, at.y - dy);
                Ok(a.session.drag(at, to))
            }),
            Input::Text(t) => self.type_text(None, &t, false, false),
            Input::Key(k) => self.run(Command::PressKey { key: k }),
        }
    }

    /// What the window shows.
    fn view(&self) -> View {
        let a = self.active.as_ref();
        View {
            session: self.id,
            generation: self.generation,
            list: a.map(|a| a.rendered.list.clone()),
            stale: a.and_then(|a| {
                a.stale
                    .iter()
                    .find(|d| d.severity == Severity::Error)
                    .or_else(|| a.stale.first())
                    .map(ToString::to_string)
            }),
            device: self.device,
            scheme: self.scheme,
            dynamic_type: self.dynamic_type,
            locale: self.locale,
            right_to_left: self.right_to_left,
            ios26: self.theme_name() == "ios26",
            file: a.map(|a| a.path.clone()),
            root: a.map(|a| a.index.root().to_path_buf()),
            key: a.map(|a| a.key.clone()),
            title: a.and_then(|a| a.snap.title().map(|t| t.to_string())),
            previews: a.map(|a| a.previews.clone()).unwrap_or_default(),
            preview: a.and_then(|a| a.view.is_none().then_some(a.preview)),
            editing: a.is_some_and(|a| a.session.focused().is_some()),
            caret: a
                .filter(|a| a.session.focused().is_some())
                .and_then(|a| a.rendered.caret()),
        }
    }
}

/// Renders, then lets pending work finish (bounded).
fn settle(session: &mut Session) -> Rendered {
    let mut r = session.render();
    for _ in 0..MAX_SETTLE_ROUNDS {
        if session.is_idle() {
            break;
        }
        session.settle();
        r = session.render();
    }
    r
}

/// The frame of `r` at `scale` (sessions of the engine do not rasterize: screenshots do).
fn raster(r: &Rendered, scale: f32) -> swiftpeek_render::Frame {
    swiftpeek_render::rasterize(&r.list, scale)
}

/// How far to scroll so that `[t, t + tl]` fits in `[s, s + sl]` (with an 8 pt margin).
fn delta(t: f32, tl: f32, s: f32, sl: f32) -> f32 {
    const MARGIN: f32 = 8.0;
    if t < s {
        t - s - MARGIN
    } else if t + tl > s + sl {
        if tl > sl {
            t - s - MARGIN
        } else {
            t + tl - (s + sl) + MARGIN
        }
    } else {
        0.0
    }
}

/// A path for people: without the `\\?\` prefix of canonical Windows paths.
fn display_path(p: &Path) -> String {
    let s = p.display().to_string();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => rest.to_owned(),
        _ => s,
    }
}

/// The index key of `file`.
fn key_in(index: &ProjectIndex, file: &Path) -> Option<String> {
    let root = std::fs::canonicalize(index.root()).ok()?;
    let canon = std::fs::canonicalize(file).ok()?;
    canon
        .strip_prefix(root)
        .ok()
        .map(|r| r.to_string_lossy().replace('\\', "/"))
        .or_else(|| index.key_of(file))
}

/// Nodes on screen that `target` designates.
fn candidates(a: &Active, target: &Target) -> Result<Vec<NodeId>, Outcome> {
    let r = &a.rendered;
    let visible = r.visible();
    let shown = |pred: &dyn Fn(&swiftpeek_runtime::ViewNode) -> bool| -> Vec<NodeId> {
        visible
            .iter()
            .copied()
            .filter(|&i| r.tree.get(i).is_some_and(pred))
            .collect()
    };
    let found = match target {
        Target::Ref(re) => match a.snap.by_ref(re) {
            Some(e) => vec![e.node],
            None => {
                return Err(Outcome::error(
                    "target.stale-ref",
                    format!("{re} is not on screen any more; call get_ui_tree for fresh refs."),
                    json!({ "ref": re }),
                ));
            }
        },
        Target::Id(id) => shown(&|n| n.identifier.as_deref() == Some(id.as_str())),
        Target::Text(t) => {
            let is_text = |n: &swiftpeek_runtime::ViewNode, exact: bool| matches!(&n.draw, swiftpeek_runtime::Draw::Text(d) if if exact { d.text == *t } else { d.text.contains(t.as_str()) });
            let mut v = shown(&|n| is_text(n, true));
            if v.is_empty() {
                v = elements_where(a, |e| e.label == *t);
            }
            if v.is_empty() {
                v = shown(&|n| is_text(n, false));
            }
            if v.is_empty() {
                v = elements_where(a, |e| !t.is_empty() && e.label.contains(t.as_str()));
            }
            v
        }
        Target::Role { role, name } => {
            let exact = elements_where(a, |e| {
                e.role == role && name.as_ref().is_none_or(|n| e.label == *n)
            });
            if exact.is_empty()
                && let Some(n) = name
            {
                elements_where(a, |e| e.role == role && e.label.contains(n.as_str()))
            } else {
                exact
            }
        }
        Target::Point { x, y } => r
            .hit_test(Point::new(*x, *y))
            .and_then(|n| r.tree.nodes.iter().position(|m| m.id == n.id))
            .into_iter()
            .collect(),
    };
    if found.is_empty() {
        return Err(Outcome::error(
            "target.not-found",
            format!("Nothing on screen matches {}.", target.describe()),
            json!({ "hint": "Call get_ui_tree to see the elements, their refs, labels and ids." }),
        ));
    }
    Ok(found)
}

fn elements_where(a: &Active, f: impl Fn(&ui::Element) -> bool) -> Vec<NodeId> {
    a.snap
        .elements
        .iter()
        .filter(|e| !e.hidden && f(e))
        .map(|e| e.node)
        .collect()
}

/// Exactly one of `nodes` (mapped from `found`), or a structured error.
fn one(
    a: &Active,
    target: &Target,
    nodes: &[NodeId],
    found: &[NodeId],
    what: &str,
) -> Result<NodeId, Outcome> {
    let brief_of = |n: NodeId| -> Json {
        let el = a.snap.element_of(n).and_then(|i| a.snap.elements.get(i));
        let mut j = el.map_or_else(|| json!({}), ui::brief);
        if let (Json::Object(m), Some(f)) = (&mut j, a.rendered.frames.get(n)) {
            m.insert("frame".into(), ui::frame_json(*f));
        }
        j
    };
    match nodes {
        [n] => Ok(*n),
        [] => Err(Outcome::error(
            "target.not-actionable",
            format!(
                "{} matches {} element(s), none of them {what}.",
                target.describe(),
                found.len()
            ),
            json!({ "matches": found.iter().take(10).map(|&n| brief_of(n)).collect::<Vec<_>>() }),
        )),
        many => Err(Outcome::error(
            "target.ambiguous",
            format!(
                "{} matches {} different elements; use a ref or an id.",
                target.describe(),
                many.len()
            ),
            json!({ "candidates": many.iter().take(20).map(|&n| brief_of(n)).collect::<Vec<_>>() }),
        )),
    }
}

/// The tappable node that receives a tap on `node`: itself or its nearest tappable
/// ancestor, else its first tappable descendant (a toggle's switch).
fn tappable_for(a: &Active, node: NodeId) -> Option<NodeId> {
    let tree = &a.rendered.tree;
    let mut cur = Some(node);
    let mut guard = 0;
    while let Some(i) = cur {
        if tree.get(i).is_some_and(|n| n.tappable) {
            return Some(i);
        }
        cur = a.snap.parents.get(i).copied().flatten();
        guard += 1;
        if guard > 10_000 {
            break;
        }
    }
    descendant(a, node, |n| n.tappable)
}

/// The text field `node` designates (itself, an ancestor or a descendant).
fn field_for(a: &Active, node: NodeId) -> Option<NodeId> {
    let tree = &a.rendered.tree;
    let mut cur = Some(node);
    let mut guard = 0;
    while let Some(i) = cur {
        if tree.get(i).is_some_and(|n| a.session.is_field(&n.id)) {
            return Some(i);
        }
        cur = a.snap.parents.get(i).copied().flatten();
        guard += 1;
        if guard > 10_000 {
            break;
        }
    }
    descendant(a, node, |n| a.session.is_field(&n.id))
}

fn descendant(
    a: &Active,
    node: NodeId,
    f: impl Fn(&swiftpeek_runtime::ViewNode) -> bool,
) -> Option<NodeId> {
    let tree = &a.rendered.tree;
    let mut stack = vec![node];
    let mut steps = 0;
    while let Some(i) = stack.pop() {
        steps += 1;
        if steps > 50_000 {
            break;
        }
        let n = tree.get(i)?;
        if i != node && f(n) && !matches!(n.draw, swiftpeek_runtime::Draw::Hidden) {
            return Some(i);
        }
        stack.extend(n.children.iter().rev().copied());
    }
    None
}

/// The innermost scroll view containing `node` (or `node` itself).
fn scroll_ancestor(a: &Active, node: NodeId) -> Option<NodeId> {
    let tree = &a.rendered.tree;
    let mut cur = Some(node);
    let mut guard = 0;
    while let Some(i) = cur {
        if tree
            .get(i)
            .is_some_and(|n| matches!(n.layout, Kind::Scroll { .. }))
        {
            return Some(i);
        }
        cur = a.snap.parents.get(i).copied().flatten();
        guard += 1;
        if guard > 10_000 {
            break;
        }
    }
    None
}

/// The largest scroll view on screen.
fn largest_scroll_view(a: &Active) -> Option<NodeId> {
    let r = &a.rendered;
    r.visible()
        .into_iter()
        .filter(|&i| {
            r.tree
                .get(i)
                .is_some_and(|n| matches!(n.layout, Kind::Scroll { .. }))
        })
        .max_by(|&x, &y| {
            let area = |i: NodeId| r.frames.get(i).map_or(0.0, |f: &Rect| f.width * f.height);
            area(x).total_cmp(&area(y)).then(y.cmp(&x))
        })
}

/// The text fields on screen (for an error message).
fn fields_json(a: &Active) -> Json {
    Json::Array(
        a.snap
            .elements
            .iter()
            .filter(|e| e.role == "textField" && !e.hidden)
            .map(ui::brief)
            .collect(),
    )
}

fn rank(s: Severity) -> u8 {
    match s {
        Severity::Error => 0,
        Severity::Warning => 1,
        Severity::Info => 2,
    }
}

fn rank_of(s: &str) -> u8 {
    match s {
        "error" => 0,
        "warning" => 1,
        _ => 2,
    }
}

fn severity_counts(all: &[Diagnostic]) -> Json {
    counts_of(&all.iter().map(|d| d.severity).collect::<Vec<_>>())
}

fn counts_of(all: &[Severity]) -> Json {
    let count = |s: Severity| all.iter().filter(|&&d| d == s).count();
    json!({
        "error": count(Severity::Error),
        "warning": count(Severity::Warning),
        "info": count(Severity::Info),
    })
}

/// Identity of a diagnostic (to report each one once).
fn diag_key(d: &Diagnostic) -> String {
    format!("{}|{}|{:?}|{}", d.code, d.file, d.range, d.message)
}

/// A diagnostic in the shape of ARCHITECTURE §4.11.
pub(crate) fn diag_json(d: &Diagnostic, element: Option<&str>) -> Json {
    let mut m = Map::new();
    m.insert("code".into(), Json::from(d.code));
    m.insert("severity".into(), Json::from(d.severity.as_str()));
    m.insert("category".into(), Json::from(d.category.as_str()));
    m.insert("message".into(), Json::from(d.message.as_str()));
    if !d.file.is_empty() {
        m.insert("file".into(), Json::from(d.file.as_str()));
    }
    if let Some(r) = d.range {
        m.insert(
            "range".into(),
            json!({
                "start": { "line": r.start.line, "column": r.start.column },
                "end": { "line": r.end.line, "column": r.end.column }
            }),
        );
    }
    if let Some(e) = element {
        m.insert("element".into(), Json::from(e));
    }
    if let Some(h) = &d.hint {
        m.insert("hint".into(), Json::from(h.as_str()));
    }
    Json::Object(m)
}

/// One-line summary of an action.
fn summarize(
    reacted: bool,
    changed: bool,
    diff: &Json,
    fresh: &[Diagnostic],
    generation: u64,
) -> String {
    let mut parts = Vec::new();
    if !reacted {
        parts.push("Nothing reacted (disabled, already at the edge, or nothing to do).".to_owned());
    }
    if changed {
        parts.push(format!("Generation {generation}."));
    } else {
        parts.push(format!("No visible change (generation {generation})."));
    }
    if let Some(t) = diff
        .get("title")
        .and_then(|t| t.get("to"))
        .and_then(Json::as_str)
    {
        parts.push(format!("Screen: \"{t}\"."));
    }
    let count = |k: &str| diff.get(k).and_then(Json::as_array).map_or(0, Vec::len);
    let mut changes = Vec::new();
    for (k, word) in [
        ("presented", "presented"),
        ("dismissed", "dismissed"),
        ("added", "added"),
        ("removed", "removed"),
        ("changed", "changed"),
    ] {
        let n = count(k);
        if n > 0 {
            changes.push(format!("{n} {word}"));
        }
    }
    if !changes.is_empty() {
        parts.push(format!("Elements: {}.", changes.join(", ")));
    }
    if !fresh.is_empty() {
        parts.push(format!("{} new diagnostic(s).", fresh.len()));
    }
    parts.join(" ")
}

/// The `capabilities` answer.
fn capabilities() -> Outcome {
    let api = swiftpeek_api::api();
    let mut views: Vec<String> = api
        .types()
        .filter(|t| api.is_view(&t.name) && !t.name.starts_with('_'))
        .map(|t| t.name.clone())
        .collect();
    views.sort();
    views.dedup();
    let mut modifiers: Vec<String> = api
        .get("View")
        .map(|t| t.methods.keys().cloned().collect())
        .unwrap_or_default();
    modifiers.sort();
    let modules: Vec<Json> = swiftpeek_index::modules::MODULES
        .iter()
        .map(|m| {
            json!({
                "name": m.name,
                "support": format!("{:?}", m.support).to_lowercase(),
                "note": m.note,
                "stubs": m.stubs.iter().map(|s| s.name).collect::<Vec<_>>(),
            })
        })
        .collect();
    let devices: Vec<Json> = swiftpeek_devices::ALL
        .iter()
        .map(|d| {
            json!({
                "id": d.id,
                "name": d.name,
                "points": [d.screen.width, d.screen.height],
                "scale": d.scale,
                "cutout": match d.top_cutout {
                    swiftpeek_devices::TopCutout::DynamicIsland { .. } => "dynamic-island",
                    swiftpeek_devices::TopCutout::Notch { .. } => "notch",
                    swiftpeek_devices::TopCutout::None => "none",
                },
                "theme": if d.ios >= 26 { "ios26" } else { "ios18" },
                "default": d.id == swiftpeek_devices::default_device().id,
            })
        })
        .collect();
    let data = json!({
        "name": "SwiftPeek",
        "version": env!("CARGO_PKG_VERSION"),
        "theme": "auto",
        "themes": ["ios18", "ios26"],
        "devices": devices,
        "appearances": ["light", "dark"],
        "orientations": ["portrait", "landscape"],
        "dynamicType": DynamicTypeSize::ALL.iter().map(|d| d.as_str()).collect::<Vec<_>>(),
        "locales": swiftpeek_runtime::locale::ALL
            .iter()
            .map(|l| json!({ "id": l.id, "name": l.name, "rightToLeft": l.rtl }))
            .collect::<Vec<_>>(),
        "layoutDirections": ["leftToRight", "rightToLeft"],
        "modules": modules,
        "views": views,
        "modifiers": modifiers,
        "symbols": { "mapped": swiftpeek_symbols::count(), "list": "docs/symbols.md" },
        "deterministic": true,
        "virtualClock": true,
    });
    Outcome::ok(
        format!(
            "SwiftPeek {}: {} devices, {} views, {} modifiers, {} SF Symbols mapped.",
            env!("CARGO_PKG_VERSION"),
            swiftpeek_devices::ALL.len(),
            views.len(),
            modifiers.len(),
            swiftpeek_symbols::count()
        ),
        data,
    )
}
