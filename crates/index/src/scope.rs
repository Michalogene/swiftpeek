//! Which files and resources a preview sees (Stage 14b, ADR-0026): the target of the previewed
//! file in its SwiftPM package or Xcode project, plus the local targets it depends on.
//!
//! [`Scope::detect`] walks up from the file; at each directory a `Package.swift` and the
//! `*.xcodeproj` bundles are read, and the first target whose sources contain the file wins
//! (apps, then libraries, extensions, other targets, tests last). Its dependencies are followed
//! through the package (`"Core"`, `.target(name:)`), local packages (`.package(path:)` and
//! `.product(name:package:)`) and, in Xcode, target dependencies and the products of local
//! Swift packages. The index root becomes the closest directory that holds every involved
//! project, so index keys stay relative paths. Without a manifest target the scope is a folder
//! (every Swift file under a root, as before Stage 14b).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Component, Path, PathBuf};

use swiftpeek_syntax::Severity;

use crate::diagnostic::{Category, Diagnostic};
use crate::manifest::{self, Dep, TargetKind};
use crate::project::Stamp;
use crate::root::{MAX_FILES, is_cache, relative_key, skipped_dir};
use crate::xcode;

/// Most projects (packages and Xcode projects) loaded for one scope.
const MAX_CONTAINERS: usize = 32;
/// Most ancestor directories searched for a manifest.
const MAX_ANCESTORS: usize = 32;

/// How the scope was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeKind {
    /// Every Swift file under the root (no manifest target).
    Folder,
    /// A target of a SwiftPM package.
    Package,
    /// A target of an Xcode project.
    Xcode,
}

impl ScopeKind {
    /// Lower-case name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Folder => "folder",
            Self::Package => "package",
            Self::Xcode => "xcode",
        }
    }
}

/// The files that belong to a scope.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Sources {
    dirs: Vec<PathBuf>,
    files: Vec<PathBuf>,
    exclude: Vec<PathBuf>,
}

impl Sources {
    /// `true` when `path` is in a source directory and not excluded.
    fn walks(&self, path: &Path) -> bool {
        self.dirs.iter().any(|d| path.starts_with(d))
            && !self.exclude.iter().any(|e| path.starts_with(e))
    }

    fn contains(&self, file: &Path) -> bool {
        self.files.iter().any(|f| f == file) || self.walks(file)
    }
}

/// What a preview sees: Swift sources and resources of its target and the local targets it
/// depends on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    root: PathBuf,
    kind: ScopeKind,
    project: Option<PathBuf>,
    target: Option<(String, TargetKind)>,
    deps: Vec<String>,
    modules: Vec<String>,
    /// The sources of each target; `None`: every Swift file under the root. What one target
    /// excludes may belong to another one (an Xcode folder shared by two targets).
    sources: Option<Vec<Sources>>,
    /// What no target of the scope takes.
    excluded: Vec<PathBuf>,
    resources: Vec<PathBuf>,
    manifests: Vec<PathBuf>,
    diagnostics: Vec<Diagnostic>,
}

impl Scope {
    /// Every Swift file under `root`; the resources are the root itself.
    #[must_use]
    pub fn folder(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            resources: vec![root.clone()],
            root,
            kind: ScopeKind::Folder,
            project: None,
            target: None,
            deps: Vec::new(),
            modules: Vec::new(),
            sources: None,
            excluded: Vec::new(),
            manifests: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    /// The target of `file` in the nearest package or Xcode project that has one containing
    /// it; `None` when no manifest lists the file (callers then use a folder scope).
    #[must_use]
    pub fn detect(file: &Path) -> Option<Self> {
        // Absolute but not canonical: Windows' canonical paths carry a `\\?\` prefix the
        // caller's paths may not have (the engine canonicalizes its paths itself).
        let file = std::path::absolute(file).map_or_else(|_| normalize(file), |p| normalize(&p));
        for dir in file.ancestors().skip(1).take(MAX_ANCESTORS) {
            if dir.join("Package.swift").is_file() {
                let mut ws = Workspace::default();
                if let Some(c) = ws.load_package(dir, 0)
                    && let Some(scope) = ws.scope_for(c, &file)
                {
                    return Some(scope);
                }
            }
            let mut projects: Vec<PathBuf> = std::fs::read_dir(dir)
                .map(|entries| {
                    entries
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| p.extension().is_some_and(|e| e == "xcodeproj") && p.is_dir())
                        .collect()
                })
                .unwrap_or_default();
            projects.sort();
            for p in projects {
                let mut ws = Workspace::default();
                if let Some(c) = ws.load_xcode(&p)
                    && let Some(scope) = ws.scope_for(c, &file)
                {
                    return Some(scope);
                }
            }
            if dir.join(".git").exists() {
                break;
            }
        }
        None
    }

    /// The index root: index keys are relative to it.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// How the scope was found.
    #[must_use]
    pub fn kind(&self) -> ScopeKind {
        self.kind
    }

    /// The `Package.swift` or `*.xcodeproj` of the target.
    #[must_use]
    pub fn project(&self) -> Option<&Path> {
        self.project.as_deref()
    }

    /// The previewed file's target and what it builds.
    #[must_use]
    pub fn target(&self) -> Option<(&str, TargetKind)> {
        self.target.as_ref().map(|(n, k)| (n.as_str(), *k))
    }

    /// The local targets the target depends on (directly or not), in dependency order.
    #[must_use]
    pub fn dependencies(&self) -> &[String] {
        &self.deps
    }

    /// Names of the local modules (every target of the loaded projects but tests), for
    /// `import` support.
    #[must_use]
    pub fn modules(&self) -> &[String] {
        &self.modules
    }

    /// Resource locations (directories, asset catalogs, files), the target's first.
    #[must_use]
    pub fn resources(&self) -> &[PathBuf] {
        &self.resources
    }

    /// Paths excluded from the targets (`exclude:`, synchronized-folder exceptions): neither
    /// sources nor resources.
    #[must_use]
    pub fn excluded(&self) -> &[PathBuf] {
        &self.excluded
    }

    /// The manifests the scope was read from (`Package.swift`, `project.pbxproj`): when one
    /// changes, the scope must be detected again.
    #[must_use]
    pub fn manifests(&self) -> &[PathBuf] {
        &self.manifests
    }

    /// Problems found while reading the manifests.
    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// One line describing the scope (`swiftpeek index`).
    #[must_use]
    pub fn summary(&self) -> String {
        match &self.target {
            None => "folder (every Swift file under the root)".to_owned(),
            Some((name, kind)) => {
                let project = self
                    .project
                    .as_deref()
                    .and_then(|p| p.strip_prefix(&self.root).ok())
                    .map(relative_key)
                    .unwrap_or_default();
                let mut s = format!(
                    "{} target {name} ({}) of {project}",
                    self.kind.as_str(),
                    kind.as_str()
                );
                if !self.deps.is_empty() {
                    s.push_str(&format!(" + {}", self.deps.join(", ")));
                }
                s
            }
        }
    }

    /// `true` when a change of `path` (created, modified or deleted) can change a preview of
    /// this scope: one of its manifests, a new `Package.swift` under its root, a file under a
    /// source directory or a source file (not excluded), or a resource. A folder scope covers
    /// everything under its root. The window app reloads only the sessions whose scope
    /// covers a changed path (Stage 14c). Paths compare without the `\\?\` prefix of
    /// canonical Windows paths.
    #[must_use]
    pub fn covers(&self, path: &Path) -> bool {
        let path = plain(path);
        let under = |base: &Path| path.starts_with(plain(base));
        if self.manifests.iter().any(|m| plain(m) == path) {
            return true;
        }
        if path.file_name().is_some_and(|n| n == "Package.swift") && under(&self.root) {
            return true;
        }
        let Some(src) = &self.sources else {
            return under(&self.root);
        };
        if src.iter().any(|s| {
            s.files.iter().any(|f| plain(f) == path)
                || s.dirs.iter().any(|d| under(d)) && !s.exclude.iter().any(|e| under(e))
        }) {
            return true;
        }
        !self.excluded.iter().any(|e| under(e)) && self.resources.iter().any(|r| under(r))
    }

    /// The Swift files of the scope, as sorted index keys.
    #[must_use]
    pub fn swift_files(&self) -> Vec<String> {
        self.swift_files_stamped()
            .into_iter()
            .map(|(k, _)| k)
            .collect()
    }

    /// [`Self::swift_files`] with the stamp of each file, read from the directory listings.
    pub(crate) fn swift_files_stamped(&self) -> Vec<(String, Option<Stamp>)> {
        let Some(src) = &self.sources else {
            return crate::root::swift_files_stamped(&self.root);
        };
        let mut found: Vec<(PathBuf, Option<Stamp>)> = Vec::new();
        // A directory outside the root holds no indexable file; one that contains the root
        // (`..` in a project file) is walked from the root, so a hostile project cannot make
        // the walk cover the whole disk.
        let mut walked: BTreeSet<&Path> = BTreeSet::new();
        for d in src.iter().flat_map(|s| &s.dirs) {
            let start = if d.starts_with(&self.root) {
                d.as_path()
            } else if self.root.starts_with(d) {
                self.root.as_path()
            } else {
                continue;
            };
            if walked.insert(start) {
                walk_swift(start, &mut found);
            }
        }
        found.retain(|(p, _)| src.iter().any(|s| s.walks(p)));
        for f in src.iter().flat_map(|s| &s.files) {
            if let Ok(meta) = std::fs::metadata(f)
                && meta.is_file()
            {
                found.push((f.clone(), Some((meta.modified().ok(), meta.len()))));
            }
        }
        let mut keys: Vec<(String, Option<Stamp>)> = found
            .into_iter()
            .filter_map(|(p, st)| {
                p.strip_prefix(&self.root)
                    .ok()
                    .map(|rel| (relative_key(rel), st))
            })
            .collect::<BTreeMap<String, Option<Stamp>>>()
            .into_iter()
            .collect();
        keys.truncate(MAX_FILES);
        keys
    }
}

/// Most directories one source directory walk visits.
const MAX_WALKED_DIRS: usize = 20_000;

/// Every `.swift` file under `dir` (absolute paths) with its stamp, hidden and build
/// directories skipped.
fn walk_swift(dir: &Path, out: &mut Vec<(PathBuf, Option<Stamp>)>) {
    let mut stack = vec![dir.to_path_buf()];
    let mut visited = 0usize;
    while let Some(d) = stack.pop() {
        visited += 1;
        if out.len() >= MAX_FILES || visited > MAX_WALKED_DIRS {
            return;
        }
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        let entries: Vec<std::fs::DirEntry> = entries.flatten().collect();
        if d != dir && is_cache(&entries) {
            continue;
        }
        for e in entries {
            let Ok(t) = e.file_type() else { continue };
            let name = e.file_name();
            let name = name.to_string_lossy();
            if t.is_dir() {
                if !skipped_dir(&name) {
                    stack.push(e.path());
                }
            } else if t.is_file() && name.ends_with(".swift") {
                out.push((e.path(), crate::project::entry_stamp(&e)));
            }
        }
    }
}

/// Bytes read of a source file to find its imports.
const IMPORTS_LENGTH: u64 = 4096;

/// The modules imported at the top of a Swift file.
fn imports_at_top(file: &Path) -> Vec<String> {
    use std::io::Read as _;
    let mut head = Vec::new();
    if !file.extension().is_some_and(|e| e == "swift") {
        return Vec::new();
    }
    let read =
        std::fs::File::open(file).and_then(|f| f.take(IMPORTS_LENGTH).read_to_end(&mut head));
    if read.is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&head);
    (text.lines())
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            // `@testable import Core`, `public import Core`
            words.by_ref().take(3).find(|w| *w == "import")?;
            words.next().map(str::to_owned)
        })
        .collect()
}

/// `path` without the verbatim prefix of canonical Windows paths (`\\?\C:\…` → `C:\…`),
/// `.` and `..` resolved.
fn plain(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => normalize(Path::new(rest)),
        _ => normalize(path),
    }
}

/// `path` with `.` and `..` components resolved lexically.
#[must_use]
pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut parts: Vec<Component<'_>> = Vec::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => match parts.last() {
                Some(Component::Normal(_)) => {
                    parts.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => parts.push(c),
            },
            other => parts.push(other),
        }
    }
    parts.iter().map(|c| c.as_os_str()).collect()
}

/// The deepest directory containing every path of `paths`.
fn common_ancestor(paths: &[PathBuf]) -> Option<PathBuf> {
    let (first, rest) = paths.split_first()?;
    let mut common: Vec<Component<'_>> = first.components().collect();
    for p in rest {
        let n = common
            .iter()
            .zip(p.components())
            .take_while(|(a, b)| *a == b)
            .count();
        common.truncate(n);
    }
    (!common.is_empty()).then(|| common.iter().map(|c| c.as_os_str()).collect())
}

// ---- loading projects ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContainerKind {
    Package,
    Xcode,
}

#[derive(Debug, Default)]
struct Workspace {
    containers: Vec<Container>,
    units: Vec<Unit>,
    manifests: Vec<PathBuf>,
    /// Manifest notes: file, message, hint.
    diagnostics: Vec<(PathBuf, String, &'static str)>,
}

#[derive(Debug)]
struct Container {
    kind: ContainerKind,
    /// The package directory, or the `.xcodeproj` bundle.
    path: PathBuf,
    /// The directory holding the project's files.
    dir: PathBuf,
    name: Option<String>,
    products: Vec<manifest::Product>,
    /// Some of its products cannot be read ([`manifest::Manifest::computed_products`]).
    computed_products: bool,
    /// Indices of the local packages it references.
    packages: Vec<usize>,
}

#[derive(Debug)]
enum RawDep {
    /// A target of the same container.
    Target(String),
    /// A target of the same container, else a product of one of its local packages.
    ByName(String),
    /// A product of a local package (by identity / name), if known.
    Product {
        name: String,
        package: Option<String>,
    },
    /// A product of the local package at a directory.
    ProductAt { name: String, dir: PathBuf },
}

#[derive(Debug)]
struct Unit {
    container: usize,
    name: String,
    kind: TargetKind,
    sources: Sources,
    resources: Vec<PathBuf>,
    deps: Vec<RawDep>,
}

/// Swift's module name for a target name.
fn module_name(target: &str) -> String {
    target
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn kind_rank(k: TargetKind) -> u8 {
    match k {
        TargetKind::App => 0,
        TargetKind::Library => 1,
        TargetKind::Extension => 2,
        TargetKind::Other => 3,
        TargetKind::Test => 4,
    }
}

impl Workspace {
    fn find(&self, path: &Path) -> Option<usize> {
        self.containers.iter().position(|c| c.path == path)
    }

    /// Loads the package at `dir` and, recursively, its local packages.
    fn load_package(&mut self, dir: &Path, depth: usize) -> Option<usize> {
        let dir = normalize(dir);
        if let Some(i) = self.find(&dir) {
            return Some(i);
        }
        if self.containers.len() >= MAX_CONTAINERS || depth > MAX_CONTAINERS {
            return None;
        }
        let file = dir.join("Package.swift");
        let source = std::fs::metadata(&file)
            .ok()
            .filter(|m| m.len() <= manifest::MAX_MANIFEST_BYTES)
            .and_then(|_| std::fs::read(&file).ok())
            .map(|b| String::from_utf8_lossy(&b).into_owned())?;
        self.manifests.push(file.clone());
        let m = manifest::read(&source);
        let index = self.containers.len();
        self.containers.push(Container {
            kind: ContainerKind::Package,
            path: dir.clone(),
            dir: dir.clone(),
            name: m.name.clone(),
            products: m.products.clone(),
            computed_products: m.computed_products,
            packages: Vec::new(),
        });
        let regular = m
            .targets
            .iter()
            .filter(|t| !matches!(t.kind, TargetKind::Test | TargetKind::Other))
            .count();
        for t in &m.targets {
            let target_dir = match &t.path {
                Some(p) => Some(normalize(&dir.join(p))),
                None => manifest::default_target_dir(&dir, t, regular == 1),
            };
            let Some(target_dir) = target_dir else {
                continue;
            };
            // SwiftPM rejects a target path outside the package root; following it would let
            // a hostile manifest (`path: "/"`) make the scope root the whole disk.
            if !target_dir.starts_with(&dir) {
                self.diagnostics.push((
                    file.clone(),
                    format!(
                        "Target `{}` has a path outside the package root; it is ignored, as \
                         SwiftPM does.",
                        t.name
                    ),
                    "Move the target's sources inside the package directory.",
                ));
                continue;
            }
            let sources = Sources {
                dirs: match &t.sources {
                    Some(list) => list
                        .iter()
                        .map(|s| normalize(&target_dir.join(s)))
                        .filter(|s| s.starts_with(&dir))
                        .collect(),
                    None => vec![target_dir.clone()],
                },
                files: Vec::new(),
                exclude: t
                    .exclude
                    .iter()
                    .map(|e| normalize(&target_dir.join(e)))
                    .collect(),
            };
            self.units.push(Unit {
                container: index,
                name: t.name.clone(),
                kind: t.kind,
                sources,
                resources: vec![target_dir],
                deps: t
                    .deps
                    .iter()
                    .map(|d| match d {
                        Dep::Target(n) => RawDep::Target(n.clone()),
                        Dep::ByName(n) => RawDep::ByName(n.clone()),
                        Dep::Product { name, package } => RawDep::Product {
                            name: name.clone(),
                            package: Some(package.clone()),
                        },
                    })
                    .collect(),
            });
        }
        if m.targets.is_empty() {
            // Nothing readable (a computed manifest): SwiftPM's conventions, every module of
            // `Sources/` depending on the others.
            let mut dirs: Vec<PathBuf> = std::fs::read_dir(dir.join("Sources"))
                .map(|e| {
                    e.flatten()
                        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                        .map(|e| e.path())
                        .collect()
                })
                .unwrap_or_default();
            dirs.sort();
            let names: Vec<String> = dirs
                .iter()
                .filter_map(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
                .collect();
            for (d, name) in dirs.iter().zip(&names) {
                self.units.push(Unit {
                    container: index,
                    name: name.clone(),
                    kind: TargetKind::Library,
                    sources: Sources {
                        dirs: vec![d.clone()],
                        ..Sources::default()
                    },
                    resources: vec![d.clone()],
                    deps: names
                        .iter()
                        .filter(|n| *n != name)
                        .map(|n| RawDep::Target(n.clone()))
                        .collect(),
                });
            }
            self.diagnostics.push((
                file.clone(),
                "Package.swift declares no target SwiftPeek can read (targets are read from \
                 literal `.target(name: …)` calls); every module of Sources/ is indexed."
                    .to_owned(),
                "Write the targets as literal `.target(name:)` calls, or open the preview with \
                 an explicit `root`.",
            ));
        }
        for p in &m.local_packages {
            if let Some(c) = self.load_package(&dir.join(p), depth + 1)
                && let Some(container) = self.containers.get_mut(index)
                && !container.packages.contains(&c)
            {
                container.packages.push(c);
            }
        }
        Some(index)
    }

    /// Loads an Xcode project and the local packages it references.
    fn load_xcode(&mut self, xcodeproj: &Path) -> Option<usize> {
        let path = normalize(xcodeproj);
        if let Some(i) = self.find(&path) {
            return Some(i);
        }
        let project = match xcode::read(&path) {
            Ok(p) => p,
            Err(_) => return None,
        };
        self.manifests.push(path.join("project.pbxproj"));
        let dir = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        // A folder that contains the project directory itself (`/`, `../..`) is confined to
        // the project directory: Xcode would index the whole disk, a preview cannot.
        let mut confined = false;
        let mut confine = |p: &PathBuf| -> PathBuf {
            if dir.starts_with(p) && *p != dir {
                confined = true;
                dir.clone()
            } else {
                p.clone()
            }
        };
        let index = self.containers.len();
        let units: Vec<Unit> = project
            .targets
            .iter()
            .map(|t| {
                let mut sources = Sources {
                    files: t.sources.clone(),
                    ..Sources::default()
                };
                let mut resources: Vec<PathBuf> = t.resources.iter().map(&mut confine).collect();
                for (d, excluded) in &t.synced {
                    let d = confine(d);
                    sources.dirs.push(d.clone());
                    sources.exclude.extend(excluded.iter().cloned());
                    if !resources.contains(&d) {
                        resources.push(d);
                    }
                }
                let mut deps: Vec<RawDep> =
                    t.deps.iter().map(|d| RawDep::Target(d.clone())).collect();
                for (name, dir) in &t.products {
                    deps.push(match dir {
                        Some(dir) => RawDep::ProductAt {
                            name: name.clone(),
                            dir: dir.clone(),
                        },
                        None => RawDep::Product {
                            name: name.clone(),
                            package: None,
                        },
                    });
                }
                Unit {
                    container: index,
                    name: t.name.clone(),
                    kind: t.kind.unwrap_or(TargetKind::Other),
                    sources,
                    resources,
                    deps,
                }
            })
            .collect();
        if confined {
            self.diagnostics.push((
                path.join("project.pbxproj"),
                "A folder of the project contains the project directory itself; SwiftPeek \
                 confines it to the project directory."
                    .to_owned(),
                "Point the folder at a directory inside the project, or open the preview with \
                 an explicit `root`.",
            ));
        }
        self.containers.push(Container {
            kind: ContainerKind::Xcode,
            path: path.clone(),
            dir,
            name: path.file_stem().map(|s| s.to_string_lossy().into_owned()),
            products: Vec::new(),
            computed_products: false,
            packages: Vec::new(),
        });
        self.units.extend(units);
        for p in &project.local_packages {
            if let Some(c) = self.load_package(p, 1)
                && let Some(container) = self.containers.get_mut(index)
                && !container.packages.contains(&c)
            {
                container.packages.push(c);
            }
        }
        Some(index)
    }

    fn unit_named(&self, container: usize, name: &str) -> Option<usize> {
        self.units
            .iter()
            .position(|u| u.container == container && u.name == name)
    }

    /// The targets of product `name` of `container` (a target of that name if no product
    /// declares it).
    fn product_units(&self, container: usize, name: &str) -> Vec<usize> {
        let Some(c) = self.containers.get(container) else {
            return Vec::new();
        };
        match c.products.iter().find(|p| p.name == name) {
            Some(p) => p
                .targets
                .iter()
                .filter_map(|t| self.unit_named(container, t))
                .collect(),
            None => self.unit_named(container, name).into_iter().collect(),
        }
    }

    /// The modules a product without a readable declaration may hold.
    fn computed_units(&self, container: usize) -> Vec<usize> {
        if !self
            .containers
            .get(container)
            .is_some_and(|c| c.computed_products)
        {
            return Vec::new();
        }
        self.units
            .iter()
            .enumerate()
            .filter(|(_, u)| u.container == container && u.kind == TargetKind::Library)
            .map(|(i, _)| i)
            .collect()
    }

    fn package_matches(&self, container: usize, identity: &str) -> bool {
        let Some(c) = self.containers.get(container) else {
            return false;
        };
        let dir_name = c
            .path
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        dir_name == identity.to_lowercase()
            || c.name
                .as_deref()
                .is_some_and(|n| n.eq_ignore_ascii_case(identity))
    }

    fn resolve(&self, unit: usize) -> Vec<usize> {
        let Some(u) = self.units.get(unit) else {
            return Vec::new();
        };
        let packages: &[usize] = self
            .containers
            .get(u.container)
            .map_or(&[], |c| c.packages.as_slice());
        let mut out = Vec::new();
        for d in &u.deps {
            match d {
                RawDep::Target(n) => out.extend(self.unit_named(u.container, n)),
                RawDep::ByName(n) => match self.unit_named(u.container, n) {
                    Some(t) => out.push(t),
                    None => {
                        for &p in packages {
                            out.extend(self.product_units(p, n));
                        }
                    }
                },
                RawDep::Product { name, package } => {
                    let candidates: Vec<usize> = match package {
                        Some(id) => packages
                            .iter()
                            .copied()
                            .filter(|&p| self.package_matches(p, id))
                            .collect(),
                        None => (0..self.containers.len())
                            .filter(|&c| {
                                self.containers
                                    .get(c)
                                    .is_some_and(|c| c.kind == ContainerKind::Package)
                            })
                            .collect(),
                    };
                    let known = out.len();
                    for &p in &candidates {
                        out.extend(self.product_units(p, name));
                    }
                    // A product a local package computes (`XcodeSupport.products + […]`): any
                    // of its modules may be behind it.
                    if package.is_none() && out.len() == known {
                        out.extend(candidates.iter().flat_map(|&p| self.computed_units(p)));
                    }
                }
                RawDep::ProductAt { name, dir } => {
                    if let Some(p) = self.find(dir) {
                        out.extend(self.product_units(p, name));
                    }
                }
            }
        }
        out
    }

    /// Adds the dependencies of the units of `order` from `at` on, breadth first.
    fn follow(&self, order: &mut Vec<usize>, seen: &mut BTreeSet<usize>, at: &mut usize) {
        while let Some(&u) = order.get(*at) {
            *at += 1;
            for d in self.resolve(u) {
                // Apps, extensions and tests are built before the target (Xcode target
                // dependencies) but are not modules it imports.
                let importable = self.units.get(d).is_some_and(|d| {
                    !matches!(
                        d.kind,
                        TargetKind::App | TargetKind::Extension | TargetKind::Test
                    )
                });
                if importable && seen.insert(d) {
                    order.push(d);
                }
            }
        }
    }

    /// The libraries of the project's local packages that sources of the Xcode target `unit`
    /// import although the project does not list them.
    fn unlisted_imports(&self, unit: usize, seen: &BTreeSet<usize>) -> Vec<usize> {
        let kind = |u: &Unit| self.containers.get(u.container).map(|c| c.kind);
        let Some(target) = self.units.get(unit) else {
            return Vec::new();
        };
        if kind(target) != Some(ContainerKind::Xcode) {
            return Vec::new();
        }
        let mut wanted: BTreeMap<String, usize> = (self.units.iter().enumerate())
            .filter(|(i, u)| {
                u.kind == TargetKind::Library
                    && kind(u) == Some(ContainerKind::Package)
                    && !seen.contains(i)
            })
            .map(|(i, u)| (module_name(&u.name), i))
            .collect();
        let mut found = Vec::new();
        if wanted.is_empty() {
            return found;
        }
        let mut files: Vec<PathBuf> = target.sources.files.clone();
        let mut walked = Vec::new();
        for d in &target.sources.dirs {
            walk_swift(d, &mut walked);
        }
        let walked = walked.into_iter().map(|(p, _)| p);
        files.extend(walked.filter(|p| target.sources.walks(p)));
        files.sort();
        for f in files.iter().take(MAX_FILES) {
            if wanted.is_empty() {
                break;
            }
            for name in imports_at_top(f) {
                found.extend(wanted.remove(&name));
            }
        }
        found.sort_unstable();
        found
    }

    fn scope_for(&self, container: usize, file: &Path) -> Option<Scope> {
        let target = self
            .units
            .iter()
            .enumerate()
            .filter(|(_, u)| u.container == container && u.sources.contains(file))
            .min_by_key(|(i, u)| (kind_rank(u.kind), *i))
            .map(|(i, _)| i)?;
        // The target, then its dependencies breadth first.
        let mut order = vec![target];
        let mut seen: BTreeSet<usize> = order.iter().copied().collect();
        let mut at = 0;
        self.follow(&mut order, &mut seen, &mut at);
        // Xcode builds every module into one folder: a target may import a local package it
        // does not list.
        for u in self.unlisted_imports(target, &seen) {
            if seen.insert(u) {
                order.push(u);
            }
        }
        self.follow(&mut order, &mut seen, &mut at);
        let mut sources: Vec<Sources> = Vec::new();
        let mut resources: Vec<PathBuf> = Vec::new();
        // Projects list thousands of resource files.
        let mut listed: HashSet<&Path> = HashSet::new();
        let mut anchors: Vec<PathBuf> = Vec::new();
        for &u in &order {
            let Some(unit) = self.units.get(u) else {
                continue;
            };
            sources.push(unit.sources.clone());
            for r in &unit.resources {
                if listed.insert(r.as_path()) {
                    resources.push(r.clone());
                }
            }
            if let Some(c) = self.containers.get(unit.container) {
                anchors.push(c.dir.clone());
            }
            anchors.extend(unit.sources.dirs.iter().cloned());
            anchors.extend(
                unit.sources
                    .files
                    .iter()
                    .filter_map(|f| f.parent().map(Path::to_path_buf)),
            );
        }
        let excluded = sources
            .iter()
            .flat_map(|s| &s.exclude)
            .filter(|e| !sources.iter().any(|s| s.walks(e)))
            .cloned()
            .collect();
        let root = common_ancestor(&anchors)?;
        let unit = self.units.get(target)?;
        let c = self.containers.get(container)?;
        let mut modules: Vec<String> = self
            .units
            .iter()
            .filter(|u| u.kind != TargetKind::Test)
            .map(|u| module_name(&u.name))
            .collect();
        modules.sort();
        modules.dedup();
        let diagnostics = self
            .diagnostics
            .iter()
            .map(|(file, message, hint)| Diagnostic {
                code: "project.manifest",
                severity: Severity::Info,
                category: Category::Semantic,
                message: message.clone(),
                file: file
                    .strip_prefix(&root)
                    .map(relative_key)
                    .unwrap_or_else(|_| file.to_string_lossy().into_owned()),
                range: None,
                hint: Some((*hint).to_owned()),
            })
            .collect();
        Some(Scope {
            kind: match c.kind {
                ContainerKind::Package => ScopeKind::Package,
                ContainerKind::Xcode => ScopeKind::Xcode,
            },
            project: Some(match c.kind {
                ContainerKind::Package => c.path.join("Package.swift"),
                ContainerKind::Xcode => c.path.clone(),
            }),
            target: Some((unit.name.clone(), unit.kind)),
            deps: order
                .iter()
                .skip(1)
                .filter_map(|&u| self.units.get(u).map(|u| u.name.clone()))
                .collect(),
            modules,
            sources: Some(sources),
            excluded,
            resources,
            manifests: self.manifests.clone(),
            diagnostics,
            root,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_finds_ancestors() {
        assert_eq!(normalize(Path::new("/a/b/../c/./d")), Path::new("/a/c/d"));
        assert_eq!(normalize(Path::new("a/../../b")), Path::new("../b"));
        assert_eq!(normalize(Path::new("/../a")), Path::new("/a"));
        assert_eq!(
            common_ancestor(&[
                PathBuf::from("/w/App/Sources"),
                PathBuf::from("/w/Packages/DS")
            ]),
            Some(PathBuf::from("/w"))
        );
        assert_eq!(common_ancestor(&[]), None);
    }

    #[test]
    fn module_names_replace_punctuation() {
        assert_eq!(module_name("My App-Widgets"), "My_App_Widgets");
    }
}
