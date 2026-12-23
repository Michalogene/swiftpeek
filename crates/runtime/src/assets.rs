//! The resources of a project (Stage 14a, ADR-0025; target resources Stage 14b, ADR-0026):
//! asset catalogs, loose images, resource files and fonts.
//!
//! Resources are read from the locations of a preview's scope — its target's directory (or
//! the files and folders of its Xcode Resources build phase) first, then those of the local
//! targets it depends on — or from a whole folder (dot directories and build outputs are
//! skipped). An image set's `Contents.json` names its files by idiom, scale and appearance:
//! the iPhone / universal file of the session's appearance (dark, else any) with the highest
//! scale is used — PNG and JPEG (decoded), SVG or PDF (read as vectors by `swiftpeek-vector`,
//! drawn sharp at any size). HEIC and other formats are reported, not decoded.
//! `template-rendering-intent` makes an image a template (tinted by the foreground style). A
//! color set's colors resolve per appearance like the system colors (sRGB, Display P3 treated
//! as sRGB, gray, 0–1 floats, 0–255 integers or `0xHH` bytes, references to system colors).
//! Folders with `provides-namespace` prefix their sets' names.
//!
//! Outside catalogs, PNG and JPEG files are loose images found by their name (`banner.png`,
//! `banner@2x.png` → `Image("banner")`, catalog sets first), every other file is a bundle
//! resource (`Bundle.module.url(forResource:withExtension:)`), and font files (`.ttf`,
//! `.otf`, `.ttc`) become the project's [`FontTable`] for `Font.custom`. The Swift symbols
//! Xcode generates for the assets (`Color(.brandPrimary)`, `Image(.logo)`,
//! `.foregroundStyle(.brandPrimary)`) are derived from the names ([`AssetSymbols`]).
//!
//! A scan can reuse a previous one ([`Assets::scan_locations`]): catalog sets whose files did
//! not change (names, lengths, modification times), the fonts and the decoded images are kept.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use serde_json::Value as Json;
use swiftpeek_interp::{AssetSymbols, ResourceReader};
use swiftpeek_render::{Color, Image, decode_jpeg, decode_png};
use swiftpeek_text::FontTable;
use swiftpeek_vector::VectorImage;

/// Largest image file read.
const MAX_IMAGE_BYTES: u64 = 16 * 1024 * 1024;
/// Largest `Contents.json` read.
const MAX_JSON_BYTES: u64 = 1024 * 1024;
/// Most bytes of font files read in all.
const MAX_FONT_TOTAL: u64 = 96 * 1024 * 1024;
/// Largest resource file given to the code of a project.
const MAX_RESOURCE_BYTES: u64 = 8 * 1024 * 1024;
/// Deepest directory level searched for asset catalogs.
const MAX_SCAN_DEPTH: usize = 8;
/// Most directories visited while scanning.
const MAX_SCAN_DIRS: usize = 20_000;

/// The format of an image file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Png,
    Jpeg,
    Svg,
    Pdf,
    /// Not decoded (HEIC…): its extension.
    Other,
}

fn format_of(path: &Path) -> Format {
    match extension(path).as_str() {
        "png" => Format::Png,
        "jpg" | "jpeg" => Format::Jpeg,
        "svg" => Format::Svg,
        "pdf" => Format::Pdf,
        _ => Format::Other,
    }
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// An appearance of a set entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Appearance {
    Any,
    Light,
    Dark,
}

impl Appearance {
    /// Preference for a scheme: lower is better; `None`: not usable.
    fn rank(self, dark: bool) -> u8 {
        match (self, dark) {
            (Self::Dark, true) | (Self::Light, false) => 0,
            (Self::Any, _) => 1,
            _ => 2,
        }
    }
}

#[derive(Debug, Clone)]
struct Variant {
    file: PathBuf,
    scale: f32,
    appearance: Appearance,
    /// `iphone` (preferred) rather than `universal`.
    iphone: bool,
}

#[derive(Debug, Clone)]
enum Source {
    /// An image set of a catalog (its directory) or a loose image file (its stem's files).
    Set {
        /// Cache key of the decoded image: the set directory or the first file.
        id: PathBuf,
        variants: Vec<Variant>,
        template: bool,
    },
    Memory(Arc<Image>, f32),
}

/// A drawable picture.
#[derive(Debug, Clone)]
pub enum Picture {
    /// Pixels and their scale (pixels per point).
    Raster(Arc<Image>, f32),
    /// A vector image (SVG / PDF), drawn at any size.
    Vector(Arc<VectorImage>),
}

impl Picture {
    /// Size in points.
    #[must_use]
    pub fn size(&self) -> (f32, f32) {
        match self {
            #[allow(clippy::cast_precision_loss)]
            Self::Raster(i, s) => (i.width as f32 / s, i.height as f32 / s),
            Self::Vector(v) => (v.width, v.height),
        }
    }
}

/// An image asset ready to draw.
#[derive(Debug, Clone)]
pub struct ImageAsset {
    /// What to draw.
    pub picture: Picture,
    /// `template-rendering-intent: template`: drawn in the foreground style.
    pub template: bool,
}

/// A color asset value.
#[derive(Debug, Clone, PartialEq)]
pub enum AssetColor {
    /// A color.
    Rgba(Color),
    /// A system color (`systemBlueColor` → `systemBlue`), resolved by the theme.
    System(String),
}

#[derive(Debug, Clone, Default)]
struct ColorSet {
    entries: Vec<(Appearance, AssetColor)>,
}

/// A catalog set read from disk, kept with the stamp of its directory's files.
#[derive(Debug, Clone)]
enum SetValue {
    Image(Option<Source>),
    Color(Option<ColorSet>),
}

/// Decoded images, by source id and appearance.
type DecodeCache = BTreeMap<(PathBuf, bool), Result<ImageAsset, String>>;

/// What a scan reused from the previous one ([`Assets::rescan`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScanStats {
    /// Catalog sets read (their `Contents.json` parsed).
    pub sets_read: usize,
    /// Catalog sets kept from the previous scan (their files did not change).
    pub sets_reused: usize,
    /// Directories listed.
    pub dirs: usize,
    /// The fonts were kept from the previous scan.
    pub fonts_reused: bool,
    /// Decoded images kept from the previous scan.
    pub images_kept: usize,
}

/// The resources of a project.
#[derive(Debug, Default, Clone)]
pub struct Assets {
    images: BTreeMap<String, Source>,
    /// Loose image files of the targets (`banner.png`, `photo@2x.jpg`), by name.
    loose: BTreeMap<String, Source>,
    colors: BTreeMap<String, ColorSet>,
    /// Resource files outside catalogs, by bundle path (`seed.json`, `Data/seed.json`).
    files: BTreeMap<String, PathBuf>,
    fonts: Arc<FontTable>,
    /// Font files that are not fonts (path).
    bad_fonts: Vec<String>,
    /// Stamps of the font files read (path, length, modification time).
    font_stamps: Vec<(PathBuf, u64, Option<SystemTime>)>,
    /// Length and modification time of the loose image files.
    loose_stamps: BTreeMap<PathBuf, FileStamp>,
    /// Parsed catalog sets by directory, with the stamp of their files.
    sets: BTreeMap<PathBuf, (u64, SetValue)>,
    stats: ScanStats,
    cache: Arc<Mutex<DecodeCache>>,
}

/// Length and modification time of a file.
type FileStamp = (u64, Option<SystemTime>);

/// A directory entry with what the stamps need.
struct Entry {
    path: PathBuf,
    name: String,
    dir: bool,
    len: u64,
    modified: Option<SystemTime>,
}

/// Lists a directory (sorted by name); `DirEntry::metadata` costs no extra system call on
/// Windows.
fn list(dir: &Path) -> Vec<Entry> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<Entry> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let t = e.file_type().ok()?;
            if !t.is_dir() && !t.is_file() {
                return None;
            }
            let meta = e.metadata().ok();
            Some(Entry {
                path: e.path(),
                name: e.file_name().to_string_lossy().into_owned(),
                dir: t.is_dir(),
                len: meta.as_ref().map_or(0, std::fs::Metadata::len),
                modified: meta.and_then(|m| m.modified().ok()),
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The listings of `dirs`, in order. Large catalogs are listed by up to four threads: a set is
/// one directory, and on Windows the listing system call dominates a warm rescan.
fn list_many(dirs: &[&Path]) -> Vec<Vec<Entry>> {
    const PARALLEL_FROM: usize = 32;
    if dirs.len() < PARALLEL_FROM {
        return dirs.iter().map(|d| list(d)).collect();
    }
    let workers = std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .clamp(1, 4);
    let chunk = dirs.len().div_ceil(workers);
    let mut out: Vec<Vec<Entry>> = Vec::with_capacity(dirs.len());
    std::thread::scope(|scope| {
        let handles: Vec<_> = dirs
            .chunks(chunk)
            .map(|part| scope.spawn(move || part.iter().map(|d| list(d)).collect::<Vec<_>>()))
            .collect();
        for (part, handle) in dirs.chunks(chunk).zip(handles) {
            // A worker that failed is redone here, so the result never depends on threads.
            out.extend(
                handle
                    .join()
                    .unwrap_or_else(|_| part.iter().map(|d| list(d)).collect()),
            );
        }
    });
    out
}

/// A stamp of a set directory: names, lengths and modification times of its files.
fn stamp(entries: &[Entry]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for e in entries {
        eat(e.name.as_bytes());
        eat(&e.len.to_le_bytes());
        let t = e
            .modified
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        eat(&t.to_le_bytes());
        eat(&[u8::from(e.dir)]);
    }
    h
}

fn skipped(name: &str) -> bool {
    name.starts_with('.')
        || matches!(
            name,
            "target" | "node_modules" | "build" | "Build" | "DerivedData" | "Pods" | "Carthage"
        )
}

/// The name a loose image file is found by, its scale and whether it is the iPhone variant
/// (`photo@2x~iphone.png` → `photo`, 2, true); `None` for an iPad-only file.
fn loose_name(file_name: &str) -> Option<(String, f32, bool)> {
    let stem = file_name.rsplit_once('.').map_or(file_name, |(s, _)| s);
    let (stem, iphone) = match stem.rsplit_once('~') {
        Some((s, "iphone")) => (s, true),
        Some((_, "ipad")) => return None,
        _ => (stem, false),
    };
    let (stem, scale) = match stem.rsplit_once('@') {
        Some((s, "2x")) => (s, 2.0),
        Some((s, "3x")) => (s, 3.0),
        Some((s, "1x")) => (s, 1.0),
        _ => (stem, 1.0),
    };
    (!stem.is_empty()).then(|| (stem.to_owned(), scale, iphone))
}

/// One scan over resource locations, reusing what a previous scan read.
struct Scanner<'a> {
    label_root: &'a Path,
    exclude: &'a [PathBuf],
    previous: Option<&'a Assets>,
    out: Assets,
    font_files: Vec<Entry>,
    visited: usize,
    seen: BTreeSet<PathBuf>,
}

impl Scanner<'_> {
    fn excluded(&self, path: &Path) -> bool {
        self.exclude.iter().any(|e| path.starts_with(e))
    }

    fn location(&mut self, path: &Path) {
        if self.excluded(path) || !self.seen.insert(path.to_path_buf()) {
            return;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if path.is_dir() {
            if name.ends_with(".xcassets") {
                self.catalog_dir(path, 0, String::new());
            } else {
                self.plain_dir(path, path, 0);
            }
        } else if let Some(parent) = path.parent()
            && let Ok(meta) = std::fs::metadata(path)
        {
            // A file of a build phase. Not a listing of its folder: a large project has
            // thousands of them.
            let entry = Entry {
                path: path.to_path_buf(),
                name,
                dir: false,
                len: meta.len(),
                modified: meta.modified().ok(),
            };
            self.file(entry, parent);
        }
    }

    /// A directory outside catalogs: fonts, loose images, resource files, nested catalogs.
    fn plain_dir(&mut self, dir: &Path, base: &Path, depth: usize) {
        self.visited += 1;
        if self.visited > MAX_SCAN_DIRS {
            return;
        }
        self.out.stats.dirs += 1;
        for e in list(dir) {
            if self.excluded(&e.path) {
                continue;
            }
            if e.dir {
                if e.name.ends_with(".xcassets") {
                    if self.seen.insert(e.path.clone()) {
                        self.catalog_dir(&e.path, depth + 1, String::new());
                    }
                } else if !skipped(&e.name) && depth < MAX_SCAN_DEPTH {
                    self.plain_dir(&e.path, base, depth + 1);
                }
            } else {
                self.file(e, base);
            }
        }
    }

    fn file(&mut self, e: Entry, base: &Path) {
        let ext = extension(&e.path);
        if ext == "swift" {
            return;
        }
        if matches!(ext.as_str(), "ttf" | "otf" | "ttc") {
            // In the bundle too: `Bundle.url(forResource: "Icons", withExtension: "ttf")`.
            self.out.files.insert(e.name.clone(), e.path.clone());
            self.font_files.push(e);
            return;
        }
        // `Shop-Info.plist`: the `Info.plist` of the product. The first one is the target's own
        // (an embedded extension or a package may have another).
        if e.name.ends_with("Info.plist") {
            let files = &mut self.out.files;
            files
                .entry("Info.plist".to_owned())
                .or_insert_with(|| e.path.clone());
            if e.name == "Info.plist" {
                return;
            }
        }
        // Bundle paths: the flattened name (`.process`) and every trailing part of its path
        // below its location (`.copy` keeps folders: `Data/seed.json`, `Resources/Data/…`).
        if let Ok(rel) = e.path.strip_prefix(base) {
            let parts: Vec<String> = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect();
            for i in 0..parts.len() {
                if let Some(tail) = parts.get(i..) {
                    self.out.files.insert(tail.join("/"), e.path.clone());
                }
            }
        }
        self.out.files.insert(e.name.clone(), e.path.clone());
        if matches!(ext.as_str(), "png" | "jpg" | "jpeg")
            && let Some((name, scale, iphone)) = loose_name(&e.name)
        {
            self.out
                .loose_stamps
                .insert(e.path.clone(), (e.len, e.modified));
            let variant = Variant {
                file: e.path.clone(),
                scale,
                appearance: Appearance::Any,
                iphone,
            };
            match self.out.loose.get_mut(&name) {
                Some(Source::Set { variants, .. }) => variants.push(variant),
                _ => {
                    self.out.loose.insert(
                        name,
                        Source::Set {
                            id: e.path.clone(),
                            variants: vec![variant],
                            template: false,
                        },
                    );
                }
            }
        }
    }

    /// The inside of a catalog (or of one of its folders).
    fn catalog_dir(&mut self, dir: &Path, depth: usize, prefix: String) {
        self.visited += 1;
        if self.visited > MAX_SCAN_DIRS {
            return;
        }
        self.out.stats.dirs += 1;
        let entries: Vec<Entry> = list(dir).into_iter().filter(|e| e.dir).collect();
        let set_dirs: Vec<&Path> = entries
            .iter()
            .filter(|e| e.name.ends_with(".imageset") || e.name.ends_with(".colorset"))
            .map(|e| e.path.as_path())
            .collect();
        let mut listings = list_many(&set_dirs).into_iter();
        for e in &entries {
            let (key, is_image) = if let Some(set) = e.name.strip_suffix(".imageset") {
                (format!("{prefix}{set}"), true)
            } else if let Some(set) = e.name.strip_suffix(".colorset") {
                (format!("{prefix}{set}"), false)
            } else {
                if e.name.contains('.') {
                    // App icons, symbol sets, data sets…: not drawn.
                    continue;
                }
                if depth < MAX_SCAN_DEPTH + 8 {
                    let prefix = if provides_namespace(&e.path) {
                        format!("{prefix}{}/", e.name)
                    } else {
                        prefix.clone()
                    };
                    self.catalog_dir(&e.path, depth + 1, prefix);
                }
                continue;
            };
            let files = listings.next().unwrap_or_default();
            self.out.stats.dirs += 1;
            let st = stamp(&files);
            let reused = self
                .previous
                .and_then(|p| p.sets.get(&e.path))
                .filter(|(s, v)| *s == st && matches!(v, SetValue::Image(_)) == is_image)
                .map(|(_, v)| v.clone());
            let value = if let Some(v) = reused {
                self.out.stats.sets_reused += 1;
                v
            } else {
                self.out.stats.sets_read += 1;
                if is_image {
                    SetValue::Image(image_set(&e.path, &files))
                } else {
                    SetValue::Color(color_set(&e.path))
                }
            };
            match &value {
                SetValue::Image(Some(src)) => {
                    self.out.images.entry(key).or_insert_with(|| src.clone());
                }
                SetValue::Color(Some(c)) => {
                    self.out.colors.entry(key).or_insert_with(|| c.clone());
                }
                _ => {}
            }
            self.out.sets.insert(e.path.clone(), (st, value));
        }
    }

    fn finish(mut self) -> Assets {
        // Fonts, in path order; kept from the previous scan when no file changed.
        self.font_files.sort_by(|a, b| a.path.cmp(&b.path));
        self.font_files.dedup_by(|a, b| a.path == b.path);
        let stamps: Vec<(PathBuf, u64, Option<SystemTime>)> = self
            .font_files
            .iter()
            .map(|e| (e.path.clone(), e.len, e.modified))
            .collect();
        match self.previous.filter(|p| p.font_stamps == stamps) {
            Some(p) => {
                self.out.fonts = Arc::clone(&p.fonts);
                self.out.bad_fonts.clone_from(&p.bad_fonts);
                self.out.stats.fonts_reused = true;
            }
            None => {
                let mut fonts = FontTable::new();
                let mut total = 0u64;
                for e in &self.font_files {
                    if total + e.len > MAX_FONT_TOTAL {
                        break;
                    }
                    let Ok(bytes) = std::fs::read(&e.path) else {
                        continue;
                    };
                    total += e.len;
                    let label = e
                        .path
                        .strip_prefix(self.label_root)
                        .unwrap_or(&e.path)
                        .to_string_lossy()
                        .replace('\\', "/");
                    if fonts.add(label.clone(), bytes) == 0 {
                        self.out.bad_fonts.push(label);
                    }
                }
                self.out.fonts = Arc::new(fonts);
            }
        }
        self.out.font_stamps = stamps;
        // Decoded images whose sources did not change.
        if let Some(prev) = self.previous {
            let kept_ids: BTreeSet<PathBuf> = self
                .out
                .images
                .values()
                .chain(self.out.loose.values())
                .filter_map(|s| match s {
                    Source::Set { id, .. } => Some(id.clone()),
                    Source::Memory(..) => None,
                })
                .filter(|id| {
                    // Same stamp for a set; for a loose image, the same variant files.
                    prev.sets
                        .get(id)
                        .zip(self.out.sets.get(id))
                        .is_some_and(|((a, _), (b, _))| a == b)
                        || (prev.loose_files(id) == self.out.loose_files(id)
                            && !prev.loose_files(id).is_empty())
                })
                .collect();
            if let (Ok(old), Ok(mut new)) = (prev.cache.lock(), self.out.cache.lock()) {
                for (k, v) in old.iter() {
                    if kept_ids.contains(&k.0) {
                        new.insert(k.clone(), v.clone());
                    }
                }
                self.out.stats.images_kept = new.len();
            }
        }
        self.out
    }
}

impl Assets {
    /// No assets.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// The asset catalogs, loose images, resource files and fonts under `root`.
    #[must_use]
    pub fn scan(root: &Path) -> Self {
        Self::scan_locations(root, &[root.to_path_buf()], None)
    }

    /// [`Self::scan_locations`] skipping the `exclude` paths.
    fn scan_excluding(
        label_root: &Path,
        locations: &[PathBuf],
        exclude: &[PathBuf],
        previous: Option<&Self>,
    ) -> Self {
        let mut s = Scanner {
            label_root,
            exclude,
            previous,
            out: Self::default(),
            font_files: Vec::new(),
            visited: 0,
            seen: BTreeSet::new(),
        };
        for l in locations {
            s.location(l);
        }
        s.finish()
    }

    /// The resources of a preview's scope: its target's locations first, then those of the
    /// targets it depends on (`swiftpeek_index::Scope::resources`).
    #[must_use]
    pub fn for_scope(scope: &swiftpeek_index::Scope, previous: Option<&Self>) -> Self {
        Self::scan_excluding(scope.root(), scope.resources(), scope.excluded(), previous)
    }

    /// Scans resource `locations` (directories, `.xcassets` catalogs, single files; earlier
    /// locations win name clashes). Catalog sets whose files did not change (names, lengths,
    /// modification times), the fonts when no font file changed, and the decoded images of
    /// unchanged sources are taken from `previous` instead of being read again. Font labels
    /// are relative to `label_root`.
    #[must_use]
    pub fn scan_locations(
        label_root: &Path,
        locations: &[PathBuf],
        previous: Option<&Self>,
    ) -> Self {
        Self::scan_excluding(label_root, locations, &[], previous)
    }

    /// What the scan read and reused.
    #[must_use]
    pub fn stats(&self) -> ScanStats {
        self.stats
    }

    /// The files of the loose image `id` with their stamps (empty if there is none).
    fn loose_files(&self, id: &Path) -> Vec<(PathBuf, Option<FileStamp>)> {
        self.loose
            .values()
            .find_map(|s| match s {
                Source::Set {
                    id: i, variants, ..
                } if i == id => Some(
                    variants
                        .iter()
                        .map(|v| (v.file.clone(), self.loose_stamps.get(&v.file).copied()))
                        .collect(),
                ),
                _ => None,
            })
            .unwrap_or_default()
    }

    /// Adds an in-memory image (tests, embedders).
    pub fn insert(&mut self, name: &str, image: Image, scale: f32) {
        self.images.insert(
            name.to_owned(),
            Source::Memory(Arc::new(image), scale.max(1.0)),
        );
    }

    /// Image asset names (catalog sets), sorted.
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        self.images.keys().cloned().collect()
    }

    /// Names of the loose image files of the targets, sorted.
    #[must_use]
    pub fn loose_names(&self) -> Vec<String> {
        self.loose.keys().cloned().collect()
    }

    /// Color asset names, sorted.
    #[must_use]
    pub fn color_names(&self) -> Vec<String> {
        self.colors.keys().cloned().collect()
    }

    /// Resource files outside catalogs, by bundle path (`seed.json`, and `Data/seed.json`
    /// for a file in a subfolder), sorted.
    #[must_use]
    pub fn files(&self) -> Vec<String> {
        self.files.keys().cloned().collect()
    }

    /// The project's fonts.
    #[must_use]
    pub fn fonts(&self) -> Arc<FontTable> {
        Arc::clone(&self.fonts)
    }

    /// Font files that could not be read as fonts (paths relative to the root).
    #[must_use]
    pub fn unreadable_fonts(&self) -> &[String] {
        &self.bad_fonts
    }

    /// The Swift symbols Xcode generates for the color and image assets, and the bundle's
    /// resource files.
    #[must_use]
    pub fn symbols(&self) -> AssetSymbols {
        let mut s = AssetSymbols::default();
        for name in self.colors.keys() {
            if let Some(sym) = symbol_name(name, &["Color", "Colour"]) {
                if let Some(ns) = namespace_path(name) {
                    s.colors
                        .entry(format!("{ns}.{sym}"))
                        .or_insert_with(|| name.clone());
                }
                s.colors.entry(sym).or_insert_with(|| name.clone());
            }
        }
        for name in self.images.keys() {
            if let Some(sym) = symbol_name(name, &["Image"]) {
                if let Some(ns) = namespace_path(name) {
                    s.images
                        .entry(format!("{ns}.{sym}"))
                        .or_insert_with(|| name.clone());
                }
                s.images.entry(sym).or_insert_with(|| name.clone());
            }
        }
        s.files = self.files.keys().cloned().collect();
        s.fonts = self
            .fonts
            .faces()
            .iter()
            .map(|f| (f.family.clone(), f.postscript.clone()))
            .collect();
        s
    }

    /// Reads resource files for the interpreter (`Data(contentsOf: url)`), when they are asked
    /// for and up to [`MAX_RESOURCE_BYTES`].
    #[must_use]
    pub fn resource_reader(&self) -> ResourceReader {
        let files = self.files.clone();
        ResourceReader(Rc::new(move |name| {
            let path = files.get(name)?;
            let meta = std::fs::metadata(path).ok()?;
            if meta.len() > MAX_RESOURCE_BYTES {
                return None;
            }
            std::fs::read(path).ok()
        }))
    }

    fn key<'a, T>(map: &'a BTreeMap<String, T>, name: &str) -> Option<(&'a String, &'a T)> {
        map.get_key_value(name)
            .or_else(|| map.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)))
    }

    /// The color named `name` in a light or dark appearance; `None` if missing.
    #[must_use]
    pub fn color(&self, name: &str, dark: bool) -> Option<AssetColor> {
        let (_, set) = Self::key(&self.colors, name)?;
        set.entries
            .iter()
            .min_by_key(|(a, _)| a.rank(dark))
            .map(|(_, c)| c.clone())
    }

    /// The source of image `name`: a catalog set, else a loose file (also by its file name,
    /// `photo.jpg`).
    fn source(&self, name: &str) -> Option<&Source> {
        if let Some((_, s)) = Self::key(&self.images, name) {
            return Some(s);
        }
        if let Some((_, s)) = Self::key(&self.loose, name) {
            return Some(s);
        }
        let (stem, ext) = name.rsplit_once('.')?;
        matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg")
            .then(|| Self::key(&self.loose, stem).map(|(_, s)| s))
            .flatten()
    }

    /// The image named `name` in a light or dark appearance: `Ok(None)` if there is no such
    /// asset, `Err(reason)` if it exists but cannot be drawn (unsupported format, unreadable
    /// file).
    ///
    /// # Errors
    /// The reason an existing asset cannot be drawn.
    pub fn image(&self, name: &str, dark: bool) -> Result<Option<ImageAsset>, String> {
        let Some(src) = self.source(name) else {
            return Ok(None);
        };
        let id = match src {
            Source::Set { id, .. } => id.clone(),
            Source::Memory(..) => return load(src, dark).map(Some),
        };
        let cache_key = (id, dark);
        if let Ok(cache) = self.cache.lock()
            && let Some(hit) = cache.get(&cache_key)
        {
            return hit.clone().map(Some);
        }
        let loaded = load(src, dark);
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(cache_key, loaded.clone());
        }
        loaded.map(Some)
    }
}

/// Loads the best drawable variant of a set.
fn load(src: &Source, dark: bool) -> Result<ImageAsset, String> {
    let (variants, template) = match src {
        Source::Memory(i, s) => {
            return Ok(ImageAsset {
                picture: Picture::Raster(Arc::clone(i), *s),
                template: false,
            });
        }
        Source::Set {
            variants, template, ..
        } => (variants, *template),
    };
    let mut ranked: Vec<&Variant> = variants.iter().collect();
    ranked.sort_by(|a, b| {
        a.appearance
            .rank(dark)
            .cmp(&b.appearance.rank(dark))
            .then(b.iphone.cmp(&a.iphone))
            .then(b.scale.total_cmp(&a.scale))
            .then(a.file.cmp(&b.file))
    });
    let mut problem = None;
    for v in ranked {
        let format = format_of(&v.file);
        if format == Format::Other {
            let ext = v
                .file
                .extension()
                .map(|e| e.to_string_lossy().to_ascii_uppercase())
                .unwrap_or_else(|| "this".to_owned());
            problem.get_or_insert(format!("{ext} images are not decoded"));
            continue;
        }
        let bytes = std::fs::metadata(&v.file)
            .ok()
            .filter(|m| m.len() <= MAX_IMAGE_BYTES)
            .and_then(|_| std::fs::read(&v.file).ok());
        let Some(bytes) = bytes else {
            problem.get_or_insert_with(|| "its file cannot be read".to_owned());
            continue;
        };
        let picture = match format {
            Format::Png => decode_png(&bytes)
                .ok()
                .map(|i| Picture::Raster(Arc::new(i), v.scale.max(1.0))),
            Format::Jpeg => decode_jpeg(&bytes)
                .ok()
                .map(|i| Picture::Raster(Arc::new(i), v.scale.max(1.0))),
            Format::Svg => swiftpeek_vector::parse_svg(&bytes)
                .ok()
                .map(|i| Picture::Vector(Arc::new(i))),
            Format::Pdf => swiftpeek_vector::parse_pdf(&bytes)
                .ok()
                .map(|i| Picture::Vector(Arc::new(i))),
            Format::Other => None,
        };
        match picture {
            Some(picture) => return Ok(ImageAsset { picture, template }),
            None => {
                problem.get_or_insert_with(|| "its file cannot be decoded".to_owned());
            }
        }
    }
    Err(problem.unwrap_or_else(|| "it has no image file".to_owned()))
}

fn read_json(path: &Path) -> Option<Json> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > MAX_JSON_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn provides_namespace(dir: &Path) -> bool {
    read_json(&dir.join("Contents.json"))
        .and_then(|j| j.get("properties")?.get("provides-namespace")?.as_bool())
        .unwrap_or(false)
}

/// The idiom of an entry is drawn on an iPhone: `Some(true)` for `iphone`, `Some(false)`
/// for `universal` (or none).
fn iphone_idiom(entry: &Json) -> Option<bool> {
    match entry.get("idiom").and_then(Json::as_str) {
        None | Some("universal") => Some(false),
        Some("iphone") => Some(true),
        _ => None,
    }
}

/// The luminosity appearance of an entry; `None` for a high-contrast variant.
fn appearance(entry: &Json) -> Option<Appearance> {
    let mut out = Appearance::Any;
    for a in entry
        .get("appearances")
        .and_then(Json::as_array)
        .map_or(&[][..], Vec::as_slice)
    {
        match (
            a.get("appearance").and_then(Json::as_str),
            a.get("value").and_then(Json::as_str),
        ) {
            (Some("luminosity"), Some("dark")) => out = Appearance::Dark,
            (Some("luminosity"), Some("light")) => out = Appearance::Light,
            (Some("contrast"), Some("high")) => return None,
            _ => {}
        }
    }
    Some(out)
}

fn image_set(dir: &Path, listed: &[Entry]) -> Option<Source> {
    let mut variants = Vec::new();
    let mut template = false;
    if let Some(json) = read_json(&dir.join("Contents.json")) {
        template = json
            .get("properties")
            .and_then(|p| p.get("template-rendering-intent"))
            .and_then(Json::as_str)
            == Some("template");
        for entry in json
            .get("images")
            .and_then(Json::as_array)
            .map_or(&[][..], Vec::as_slice)
        {
            let Some(file) = entry.get("filename").and_then(Json::as_str) else {
                continue;
            };
            if file.contains("..") || file.contains('/') || file.contains('\\') {
                continue;
            }
            let (Some(iphone), Some(appearance)) = (iphone_idiom(entry), appearance(entry)) else {
                continue;
            };
            let scale = entry
                .get("scale")
                .and_then(Json::as_str)
                .and_then(|s| s.trim_end_matches('x').parse::<f32>().ok())
                .filter(|s| s.is_finite() && *s >= 1.0 && *s <= 4.0)
                .unwrap_or(1.0);
            variants.push(Variant {
                file: dir.join(file),
                scale,
                appearance,
                iphone,
            });
        }
    }
    if variants.is_empty() {
        // No (usable) Contents.json: the image files of the folder, scale from the name.
        let files: Vec<PathBuf> = listed
            .iter()
            .filter(|e| !e.dir)
            .map(|e| e.path.clone())
            .filter(|p| {
                p.extension()
                    .is_some_and(|e| !e.eq_ignore_ascii_case("json"))
            })
            .collect();
        for file in files {
            let stem = file
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let scale = if stem.ends_with("@3x") {
                3.0
            } else if stem.ends_with("@2x") {
                2.0
            } else {
                1.0
            };
            variants.push(Variant {
                file,
                scale,
                appearance: Appearance::Any,
                iphone: false,
            });
        }
    }
    (!variants.is_empty()).then(|| Source::Set {
        id: dir.to_path_buf(),
        variants,
        template,
    })
}

fn color_set(dir: &Path) -> Option<ColorSet> {
    let json = read_json(&dir.join("Contents.json"))?;
    let mut set = ColorSet::default();
    let mut ranked: Vec<(u8, Appearance, AssetColor)> = Vec::new();
    for entry in json
        .get("colors")
        .and_then(Json::as_array)
        .map_or(&[][..], Vec::as_slice)
    {
        let (Some(iphone), Some(appearance)) = (iphone_idiom(entry), appearance(entry)) else {
            continue;
        };
        let Some(color) = entry.get("color").and_then(color_value) else {
            continue;
        };
        // Wide-gamut variants after the sRGB ones; iPhone entries before universal ones.
        let p3 = entry.get("display-gamut").and_then(Json::as_str) == Some("display-P3");
        ranked.push((u8::from(p3) * 2 + u8::from(!iphone), appearance, color));
    }
    ranked.sort_by_key(|(r, _, _)| *r);
    for (_, a, c) in ranked {
        if !set.entries.iter().any(|(x, _)| *x == a) {
            set.entries.push((a, c));
        }
    }
    (!set.entries.is_empty()).then_some(set)
}

/// A component: `"0.5"` / `0.5` (0–1), `"128"` (0–255), `"0x80"` (byte).
fn component(v: &Json) -> Option<f32> {
    #[allow(clippy::cast_possible_truncation)]
    let f = match v {
        Json::Number(n) => n.as_f64()? as f32,
        Json::String(s) => {
            let s = s.trim();
            if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
                f32::from(u8::from_str_radix(hex, 16).ok()?) / 255.0
            } else if s.contains('.') {
                s.parse::<f32>().ok()?
            } else {
                // Integers are 8-bit values ("1.000" is how Xcode writes floating point).
                s.parse::<f32>().ok()? / 255.0
            }
        }
        _ => return None,
    };
    f.is_finite().then(|| f.clamp(0.0, 1.0))
}

fn color_value(c: &Json) -> Option<AssetColor> {
    if let Some(r) = c.get("reference").and_then(Json::as_str) {
        let name = r.strip_suffix("Color").unwrap_or(r);
        return Some(AssetColor::System(name.to_owned()));
    }
    let comps = c.get("components")?;
    let alpha = comps.get("alpha").and_then(component).unwrap_or(1.0);
    if let (Some(r), Some(g), Some(b)) = (
        comps.get("red").and_then(component),
        comps.get("green").and_then(component),
        comps.get("blue").and_then(component),
    ) {
        return Some(AssetColor::Rgba(Color::rgba(r, g, b, alpha)));
    }
    let w = comps.get("white").and_then(component)?;
    Some(AssetColor::Rgba(Color::rgba(w, w, w, alpha)))
}

/// The nested type path Xcode generates for the namespace folders of an asset name
/// (`Fountain/Terracotta` → `Fountain`): each folder's symbol in upper camel case.
fn namespace_path(asset: &str) -> Option<String> {
    let (folders, _) = asset.rsplit_once('/')?;
    let parts: Vec<String> = folders
        .split('/')
        .filter_map(|f| symbol_name(f, &[]))
        .map(|sym| {
            let sym = sym.trim_start_matches('_');
            let mut c = sym.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect())
                .unwrap_or_default()
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join("."))
}

/// The Swift symbol Xcode generates for an asset name (lower camel case, words split on
/// non-alphanumerics and case changes, a trailing type word dropped, a leading digit escaped
/// with `_`); `None` when nothing is left.
#[must_use]
pub fn symbol_name(asset: &str, suffixes: &[&str]) -> Option<String> {
    let last = asset.rsplit('/').next().unwrap_or(asset);
    // Words: runs of alphanumerics; inside a run, a capital after a lowercase letter or
    // digit starts a word, and in a run of capitals the last one starts a word before a
    // lowercase letter (`URLIcon` → `URL`, `Icon`).
    let mut words: Vec<String> = Vec::new();
    for run in last.split(|c: char| !c.is_alphanumeric()) {
        let chars: Vec<char> = run.chars().collect();
        let mut cur = String::new();
        for (i, &c) in chars.iter().enumerate() {
            let prev = i.checked_sub(1).and_then(|p| chars.get(p)).copied();
            let next = chars.get(i + 1).copied();
            let boundary = c.is_uppercase()
                && prev.is_some_and(|p| {
                    p.is_lowercase()
                        || p.is_ascii_digit()
                        || (p.is_uppercase() && next.is_some_and(char::is_lowercase))
                });
            if boundary && !cur.is_empty() {
                words.push(std::mem::take(&mut cur));
            }
            cur.push(c);
        }
        if !cur.is_empty() {
            words.push(cur);
        }
    }
    if words.len() > 1
        && let Some(last_word) = words.last()
        && suffixes.iter().any(|s| last_word == s)
    {
        words.pop();
    }
    let mut out = String::new();
    for (i, w) in words.iter().enumerate() {
        if i == 0 {
            out.push_str(&w.to_lowercase());
        } else {
            let mut cs = w.chars();
            if let Some(f) = cs.next() {
                out.extend(f.to_uppercase());
                out.push_str(cs.as_str());
            }
        }
    }
    if out.is_empty() {
        return None;
    }
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    Some(out)
}
