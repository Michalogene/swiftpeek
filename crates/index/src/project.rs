//! The project index: every `.swift` file under the project root, parsed, lowered and
//! summarized, with a cache keyed by modification time and content hash.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use swiftpeek_syntax::{ParsedFile, Severity};

use crate::diagnostic::{Category, Diagnostic};
use crate::file::{AppEntry, Extension, FileFacts, Preview, Symbol, extract};
use crate::modules::{ModuleSupport, module_info};
use crate::root::{find_project_root, local_modules, relative_key};
use crate::scope::{Scope, ScopeKind};

/// Largest file the index reads (bigger files are skipped with a diagnostic).
pub const MAX_FILE_BYTES: u64 = 4 << 20;

/// 64-bit FNV-1a: a tiny, dependency-free content hash for the cache.
#[must_use]
pub fn content_hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// One indexed file.
#[derive(Debug, Clone)]
pub struct IndexedFile {
    /// Key: path relative to the project root, `/` separators.
    pub key: String,
    /// Content hash ([`content_hash`]).
    pub hash: u64,
    /// The parsed file (shared with the interpreter).
    pub parsed: Arc<ParsedFile>,
    /// Extracted facts.
    pub facts: FileFacts,
    /// File-level diagnostics (syntax, imports, encoding).
    pub diagnostics: Vec<Diagnostic>,
    /// Cache stamp: modification time and length when read from disk; `None` for in-memory
    /// contents ([`ProjectIndex::set_file`]).
    stamp: Option<Stamp>,
}

/// Cache stamp of a file read from disk: modification time and length.
pub(crate) type Stamp = (Option<SystemTime>, u64);

/// The stamp of a directory entry, from the listing itself: on Windows the directory read
/// returns it, where [`std::fs::metadata`] would open each file.
pub(crate) fn entry_stamp(entry: &std::fs::DirEntry) -> Option<Stamp> {
    entry.metadata().ok().map(|m| (m.modified().ok(), m.len()))
}

/// A file to (re)parse: key, source, content hash, stamp, file-level diagnostics.
type Pending = (String, String, u64, Option<Stamp>, Vec<Diagnostic>);

/// What a [`ProjectIndex::refresh`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RefreshReport {
    /// New files.
    pub added: Vec<String>,
    /// Files whose content changed (reparsed).
    pub changed: Vec<String>,
    /// Files that disappeared.
    pub removed: Vec<String>,
    /// Files kept from the cache.
    pub unchanged: usize,
}

/// A preview with the file it belongs to.
#[derive(Debug, Clone, Copy)]
pub struct PreviewRef<'a> {
    /// File key.
    pub file: &'a str,
    /// Position among the previews of the file (the `--preview N` index, from 0).
    pub index: usize,
    /// The preview.
    pub preview: &'a Preview,
}

/// A symbol with the file it is declared in.
#[derive(Debug, Clone, Copy)]
pub struct SymbolRef<'a> {
    /// File key.
    pub file: &'a str,
    /// The declaration.
    pub symbol: &'a Symbol,
}

/// The index of a project.
#[derive(Debug, Clone)]
pub struct ProjectIndex {
    root: PathBuf,
    scope: Scope,
    local_modules: Vec<String>,
    files: BTreeMap<String, IndexedFile>,
}

impl ProjectIndex {
    /// An empty index rooted at `root` (nothing is read yet).
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self::with_scope(Scope::folder(root))
    }

    /// An empty index of `scope` (nothing is read yet).
    #[must_use]
    pub fn with_scope(scope: Scope) -> Self {
        let root = scope.root().to_path_buf();
        let local_modules = match scope.kind() {
            ScopeKind::Folder => local_modules(&root),
            _ => scope.modules().to_vec(),
        };
        Self {
            root,
            scope,
            local_modules,
            files: BTreeMap::new(),
        }
    }

    /// Indexes `path`: for a file, the SwiftPM / Xcode target it belongs to and the local
    /// targets that target depends on ([`Scope::detect`]); otherwise (a directory, a file no
    /// manifest lists) every Swift file under the project root of `path`.
    #[must_use]
    pub fn open(path: &Path) -> Self {
        let scope = path
            .is_file()
            .then(|| Scope::detect(path))
            .flatten()
            .unwrap_or_else(|| Scope::folder(find_project_root(path)));
        let mut index = Self::with_scope(scope);
        index.refresh();
        index
    }

    /// What the index covers.
    #[must_use]
    pub fn scope(&self) -> &Scope {
        &self.scope
    }

    /// The project root.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The key of `path` in this index (relative to the root), if it is under the root.
    #[must_use]
    pub fn key_of(&self, path: &Path) -> Option<String> {
        path.strip_prefix(&self.root).ok().map(relative_key)
    }

    /// Rescans the root: new and modified files are parsed (in parallel), files whose
    /// modification time, length or content hash did not change are kept, deleted files are
    /// dropped. In-memory files ([`Self::set_file`]) are kept as long as the file exists.
    pub fn refresh(&mut self) -> RefreshReport {
        let mut report = RefreshReport::default();
        let keys = self.scope.swift_files_stamped();
        let on_disk: BTreeSet<&str> = keys.iter().map(|(k, _)| k.as_str()).collect();
        let gone: Vec<String> = self
            .files
            .keys()
            .filter(|k| !on_disk.contains(k.as_str()))
            .cloned()
            .collect();
        for key in gone {
            self.files.remove(&key);
            report.removed.push(key);
        }

        // Decide what must be (re)parsed.
        let mut todo: Vec<Pending> = Vec::new();
        for (key, stamp) in keys {
            let path = self.root.join(&key);
            if let Some(existing) = self.files.get_mut(&key)
                && (existing.stamp.is_none() || (stamp.is_some() && existing.stamp == stamp))
            {
                report.unchanged += 1;
                continue;
            }
            let (source, hash, diags) = read_source(&key, &path, stamp.map(|(_, len)| len));
            if let Some(existing) = self.files.get_mut(&key) {
                if existing.hash == hash {
                    existing.stamp = stamp;
                    report.unchanged += 1;
                    continue;
                }
                report.changed.push(key.clone());
            } else {
                report.added.push(key.clone());
            }
            todo.push((key, source, hash, stamp, diags));
        }

        let parsed = parse_all(todo.iter().map(|(_, src, ..)| src.as_str()).collect());
        for ((key, _, hash, stamp, diags), parsed) in todo.into_iter().zip(parsed) {
            let file = self.build_file(key.clone(), hash, parsed, diags);
            self.files.insert(key, IndexedFile { stamp, ..file });
        }
        report
    }

    /// Sets the contents of a file from memory (an unsaved editor buffer, an agent's edit).
    /// The file stays in memory until [`Self::forget_file`] or until it disappears from disk.
    pub fn set_file(&mut self, key: &str, source: &str) {
        let hash = content_hash(source.as_bytes());
        if self.files.get(key).is_some_and(|f| f.hash == hash) {
            if let Some(f) = self.files.get_mut(key) {
                f.stamp = None;
            }
            return;
        }
        let parsed = parse_all(vec![source])
            .pop()
            .unwrap_or_else(|| Arc::new(swiftpeek_syntax::parse_file("")));
        let file = self.build_file(key.to_owned(), hash, parsed, Vec::new());
        self.files.insert(key.to_owned(), file);
    }

    /// Drops a file from the index (the next [`Self::refresh`] reads it again if it exists).
    pub fn forget_file(&mut self, key: &str) {
        self.files.remove(key);
    }

    fn build_file(
        &self,
        key: String,
        hash: u64,
        parsed: Arc<ParsedFile>,
        mut diags: Vec<Diagnostic>,
    ) -> IndexedFile {
        let mut facts = extract(&parsed);
        for import in &mut facts.imports {
            if self.local_modules.contains(&import.module) {
                import.support = ModuleSupport::Local;
            }
        }
        diags.extend(
            parsed
                .diagnostics
                .iter()
                .map(|d| Diagnostic::from_syntax(&key, d)),
        );
        diags.extend(import_diagnostics(&key, &facts));
        IndexedFile {
            key,
            hash,
            parsed,
            facts,
            diagnostics: diags,
            stamp: None,
        }
    }

    /// All indexed files, sorted by key.
    pub fn files(&self) -> impl Iterator<Item = &IndexedFile> {
        self.files.values()
    }

    /// The file with key `key`.
    #[must_use]
    pub fn file(&self, key: &str) -> Option<&IndexedFile> {
        self.files.get(key)
    }

    /// Number of indexed files.
    #[must_use]
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// `true` when no file is indexed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Every preview of the project, by file then source order.
    pub fn previews(&self) -> impl Iterator<Item = PreviewRef<'_>> {
        self.files.values().flat_map(|f| {
            f.facts
                .previews
                .iter()
                .enumerate()
                .map(|(index, preview)| PreviewRef {
                    file: &f.key,
                    index,
                    preview,
                })
        })
    }

    /// Previews of one file.
    pub fn previews_in<'a>(&'a self, key: &'a str) -> impl Iterator<Item = PreviewRef<'a>> {
        self.previews().filter(move |p| p.file == key)
    }

    /// Every declaration of the project.
    pub fn symbols(&self) -> impl Iterator<Item = SymbolRef<'_>> {
        self.files.values().flat_map(|f| {
            f.facts.symbols.iter().map(|symbol| SymbolRef {
                file: &f.key,
                symbol,
            })
        })
    }

    /// Declarations named `name` (qualified for nested types: `Order.Status`).
    pub fn lookup<'a>(&'a self, name: &'a str) -> impl Iterator<Item = SymbolRef<'a>> {
        self.symbols().filter(move |s| s.symbol.name == name)
    }

    /// Extensions of the type `name`, with their files.
    pub fn extensions_of<'a>(
        &'a self,
        name: &'a str,
    ) -> impl Iterator<Item = (&'a str, &'a Extension)> {
        self.files.values().flat_map(move |f| {
            f.facts
                .extensions
                .iter()
                .filter(move |e| e.extended == name)
                .map(|e| (f.key.as_str(), e))
        })
    }

    /// Types that conform to `View`, in their declaration or in an extension.
    #[must_use]
    pub fn view_types(&self) -> Vec<SymbolRef<'_>> {
        let extended: BTreeSet<&str> = self
            .files
            .values()
            .flat_map(|f| f.facts.extensions.iter())
            .filter(|e| e.adds_view)
            .map(|e| e.extended.as_str())
            .collect();
        self.symbols()
            .filter(|s| {
                s.symbol.kind.is_type()
                    && (s.symbol.is_view || extended.contains(s.symbol.name.as_str()))
            })
            .collect()
    }

    /// `@main` entry points.
    pub fn app_entries(&self) -> impl Iterator<Item = (&str, &AppEntry)> {
        self.files
            .values()
            .flat_map(|f| f.facts.entries.iter().map(|e| (f.key.as_str(), e)))
    }

    /// All diagnostics: per-file ones, then project-level ones (duplicate declarations,
    /// several `@main`), sorted by file, position and code.
    #[must_use]
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        let mut out: Vec<Diagnostic> = self
            .files
            .values()
            .flat_map(|f| f.diagnostics.iter().cloned())
            .collect();
        out.extend(self.scope.diagnostics().iter().cloned());
        out.extend(self.duplicate_diagnostics());
        out.extend(self.entry_diagnostics());
        out.sort_by(|a, b| {
            (
                &a.file,
                a.range.map(|r| (r.start.line, r.start.column)),
                a.code,
            )
                .cmp(&(
                    &b.file,
                    b.range.map(|r| (r.start.line, r.start.column)),
                    b.code,
                ))
        });
        out
    }

    /// A deterministic, human-readable report of the index (used by `swiftpeek index` and
    /// snapshot tests). Paths are relative to the root.
    #[must_use]
    pub fn report(&self) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        let _ = writeln!(out, "files: {}", self.files.len());
        for f in self.files.values() {
            let _ = writeln!(out, "\n{}", f.key);
            for i in &f.facts.imports {
                let _ = writeln!(
                    out,
                    "  import {} ({:?}) @{}",
                    i.module, i.support, i.range.start
                );
            }
            for s in &f.facts.symbols {
                let _ = writeln!(
                    out,
                    "  {} {}{}{} @{}",
                    s.kind.keyword(),
                    s.name,
                    if s.is_view { " : View" } else { "" },
                    if s.conditional { " #if" } else { "" },
                    s.range.start
                );
            }
            for e in &f.facts.extensions {
                let conf = if e.conformances.is_empty() {
                    String::new()
                } else {
                    format!(" : {}", e.conformances.join(", "))
                };
                let _ = writeln!(out, "  extension {}{conf} @{}", e.extended, e.range.start);
            }
            for e in &f.facts.entries {
                let _ = writeln!(
                    out,
                    "  @main {}{} @{}",
                    e.type_name,
                    if e.is_app { " : App" } else { "" },
                    e.range.start
                );
            }
            for (n, p) in f.facts.previews.iter().enumerate() {
                let source = match &p.source {
                    crate::file::PreviewSource::Macro => "#Preview".to_owned(),
                    crate::file::PreviewSource::Provider { type_name, child } => {
                        format!("{type_name}[{child}]")
                    }
                };
                let _ = write!(
                    out,
                    "  preview {n} {:?} from {source} @{}",
                    p.label, p.range.start
                );
                if !p.traits.is_empty() {
                    let _ = write!(out, " traits: {}", p.traits.join(", "));
                }
                for v in &p.previewables {
                    let wrapper = v
                        .wrapper
                        .as_deref()
                        .map(|w| format!("@{w} "))
                        .unwrap_or_default();
                    let _ = write!(out, " @Previewable {wrapper}{}", v.name);
                }
                let _ = writeln!(out);
            }
            for u in &f.facts.stub_uses {
                let _ = writeln!(
                    out,
                    "  stub {}.{} ({:?}) @{}",
                    u.module, u.symbol, u.kind, u.range.start
                );
            }
        }
        let diags = self.diagnostics();
        let _ = writeln!(out, "\ndiagnostics: {}", diags.len());
        for d in &diags {
            let _ = writeln!(out, "  {d}");
        }
        out
    }

    fn duplicate_diagnostics(&self) -> Vec<Diagnostic> {
        let mut by_name: BTreeMap<&str, Vec<SymbolRef<'_>>> = BTreeMap::new();
        for s in self.symbols() {
            // `#if` clauses legitimately declare the same name twice.
            if s.symbol.kind.is_type() && !s.symbol.conditional {
                by_name.entry(&s.symbol.name).or_default().push(s);
            }
        }
        let mut out = Vec::new();
        for (name, decls) in by_name {
            let Some((first, rest)) = decls.split_first() else {
                continue;
            };
            for dup in rest {
                out.push(Diagnostic {
                    code: "decl.duplicate",
                    severity: Severity::Warning,
                    category: Category::Semantic,
                    message: format!(
                        "`{name}` is declared again; the first declaration ({}:{}) is used.",
                        first.file, first.symbol.range.start
                    ),
                    file: dup.file.to_owned(),
                    range: Some(dup.symbol.range),
                    hint: Some("Rename one of the declarations.".to_owned()),
                });
            }
        }
        out
    }

    fn entry_diagnostics(&self) -> Vec<Diagnostic> {
        let entries: Vec<(&str, &AppEntry)> = self.app_entries().collect();
        let Some(((first_file, first), rest)) = entries.split_first() else {
            return Vec::new();
        };
        rest.iter()
            .map(|(file, e)| Diagnostic {
                code: "app.multiple-main",
                severity: Severity::Warning,
                category: Category::Semantic,
                message: format!(
                    "`@main` on `{}` too; `{}` ({first_file}) is the entry point.",
                    e.type_name, first.type_name
                ),
                file: (*file).to_owned(),
                range: Some(e.range),
                hint: None,
            })
            .collect()
    }
}

/// Reads a file for the index: lossy UTF-8 with a diagnostic, size limit.
fn read_source(key: &str, path: &Path, len: Option<u64>) -> (String, u64, Vec<Diagnostic>) {
    let mut diags = Vec::new();
    let file_diag = |code, message: String| Diagnostic {
        code,
        severity: Severity::Warning,
        category: Category::Syntax,
        message,
        file: key.to_owned(),
        range: None,
        hint: None,
    };
    if len.is_some_and(|l| l > MAX_FILE_BYTES) {
        diags.push(file_diag(
            "file.too-large",
            format!(
                "The file is larger than {} MiB and is not indexed.",
                MAX_FILE_BYTES >> 20
            ),
        ));
        return (String::new(), 0, diags);
    }
    match std::fs::read(path) {
        Ok(bytes) => {
            let hash = content_hash(&bytes);
            let source = match String::from_utf8(bytes) {
                Ok(s) => s,
                Err(err) => {
                    diags.push(file_diag(
                        "file.encoding",
                        "The file is not valid UTF-8; invalid bytes were replaced.".to_owned(),
                    ));
                    String::from_utf8_lossy(err.as_bytes()).into_owned()
                }
            };
            (source, hash, diags)
        }
        Err(err) => {
            diags.push(file_diag(
                "file.unreadable",
                format!("The file cannot be read: {err}."),
            ));
            (String::new(), 0, diags)
        }
    }
}

fn import_diagnostics(key: &str, facts: &FileFacts) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for import in &facts.imports {
        let info = module_info(&import.module);
        let (code, severity, message, hint) = match import.support {
            ModuleSupport::Unsupported => (
                "import.unsupported",
                Severity::Warning,
                format!(
                    "Module '{}' is not supported; {}.",
                    import.module, info.note
                ),
                "Keep the import; SwiftPeek previews the rest of the screen.",
            ),
            ModuleSupport::Partial => (
                "import.partial",
                Severity::Info,
                format!(
                    "Module '{}' is partially supported: {}.",
                    import.module, info.note
                ),
                "Unsupported symbols render as placeholders.",
            ),
            ModuleSupport::Unknown => (
                "import.unknown",
                Severity::Warning,
                format!("Module '{}' is unknown to SwiftPeek.", import.module),
                "Its views render as placeholders; local code still previews.",
            ),
            ModuleSupport::Supported | ModuleSupport::Local => continue,
        };
        out.push(Diagnostic {
            code,
            severity,
            category: Category::Semantic,
            message,
            file: key.to_owned(),
            range: Some(import.range),
            hint: Some(hint.to_owned()),
        });
    }
    out
}

/// Parses sources in parallel (at most 4 worker threads, each with the front-end stack size).
/// The result order matches the input order, so the index stays deterministic.
pub(crate) fn parse_all(sources: Vec<&str>) -> Vec<Arc<ParsedFile>> {
    if sources.is_empty() {
        return Vec::new();
    }
    let workers = std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .clamp(1, 4)
        .min(sources.len());
    let chunk = sources.len().div_ceil(workers);
    let mut results: Vec<Option<Arc<ParsedFile>>> = vec![None; sources.len()];
    std::thread::scope(|scope| {
        let handles: Vec<_> = sources
            .chunks(chunk)
            .map(|part| {
                std::thread::Builder::new()
                    .name("swiftpeek-index".to_owned())
                    .stack_size(swiftpeek_syntax::FRONTEND_STACK_SIZE)
                    .spawn_scoped(scope, move || {
                        part.iter()
                            .map(|s| Arc::new(swiftpeek_syntax::parse_file(s)))
                            .collect::<Vec<_>>()
                    })
            })
            .collect();
        for (i, handle) in handles.into_iter().enumerate() {
            if let Ok(Ok(parsed)) = handle.map(std::thread::ScopedJoinHandle::join) {
                for (j, p) in parsed.into_iter().enumerate() {
                    if let Some(slot) = results.get_mut(i * chunk + j) {
                        *slot = Some(p);
                    }
                }
            }
        }
    });
    // A failed worker (impossible unless the parser panics) leaves its files empty rather
    // than taking the index down.
    results
        .into_iter()
        .map(|r| r.unwrap_or_else(|| Arc::new(swiftpeek_syntax::parse_file(""))))
        .collect()
}
