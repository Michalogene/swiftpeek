//! The resources of a project (Stage 14a, ADR-0025): asset catalogs and font files.
//!
//! Asset catalogs (`*.xcassets`) are found under the project root (dot directories and build
//! outputs are skipped). An image set's `Contents.json` names its files by idiom, scale and
//! appearance: the iPhone / universal file of the session's appearance (dark, else any) with
//! the highest scale is used — PNG (decoded), SVG or PDF (read as vectors by
//! `swiftpeek-vector`, drawn sharp at any size). JPEG, HEIC and other formats are reported,
//! not decoded. `template-rendering-intent` makes an image a template (tinted by the
//! foreground style). A color set's colors resolve per appearance like the system colors
//! (sRGB, Display P3 treated as sRGB, gray, 0–1 floats, 0–255 integers or `0xHH` bytes,
//! references to system colors). Folders with `provides-namespace` prefix their sets' names.
//!
//! Font files (`.ttf`, `.otf`, `.ttc`) anywhere under the root become the project's
//! [`FontTable`] for `Font.custom`. The Swift symbols Xcode generates for the assets
//! (`Color(.brandPrimary)`, `Image(.logo)`, `.foregroundStyle(.brandPrimary)`) are derived
//! from the names ([`AssetSymbols`]).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value as Json;
use swiftpeek_interp::AssetSymbols;
use swiftpeek_render::{Color, Image, decode_png};
use swiftpeek_text::FontTable;
use swiftpeek_vector::VectorImage;

/// Largest image file read.
const MAX_IMAGE_BYTES: u64 = 16 * 1024 * 1024;
/// Largest `Contents.json` read.
const MAX_JSON_BYTES: u64 = 1024 * 1024;
/// Most bytes of font files read in all.
const MAX_FONT_TOTAL: u64 = 96 * 1024 * 1024;
/// Deepest directory level searched for asset catalogs.
const MAX_SCAN_DEPTH: usize = 8;
/// Most directories visited while scanning.
const MAX_SCAN_DIRS: usize = 20_000;

/// The format of an image file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Png,
    Svg,
    Pdf,
    /// Not decoded (JPEG, HEIC…): its extension.
    Other,
}

fn format_of(path: &Path) -> Format {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" => Format::Png,
        "svg" => Format::Svg,
        "pdf" => Format::Pdf,
        _ => Format::Other,
    }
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
    Set {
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

/// The resources of a project.
#[derive(Debug, Default)]
pub struct Assets {
    images: BTreeMap<String, Source>,
    colors: BTreeMap<String, ColorSet>,
    fonts: Arc<FontTable>,
    /// Font files that are not fonts (path).
    bad_fonts: Vec<String>,
    cache: RefCell<BTreeMap<(String, bool), Result<ImageAsset, String>>>,
}

impl Assets {
    /// No assets.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// The asset catalogs and font files under `root`.
    #[must_use]
    pub fn scan(root: &Path) -> Self {
        let mut assets = Self::default();
        let mut fonts = FontTable::new();
        let mut font_bytes = 0u64;
        let mut font_files: Vec<PathBuf> = Vec::new();
        // (directory, depth, inside a catalog, namespace prefix)
        let mut stack = vec![(root.to_path_buf(), 0usize, false, String::new())];
        let mut visited = 0usize;
        while let Some((dir, depth, in_catalog, prefix)) = stack.pop() {
            visited += 1;
            if visited > MAX_SCAN_DIRS {
                break;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut dirs: Vec<PathBuf> = Vec::new();
            for e in entries.filter_map(Result::ok) {
                let path = e.path();
                match e.file_type() {
                    Ok(t) if t.is_dir() => dirs.push(path),
                    Ok(t) if t.is_file() && !in_catalog => {
                        let ext = path
                            .extension()
                            .map(|x| x.to_string_lossy().to_ascii_lowercase())
                            .unwrap_or_default();
                        if matches!(ext.as_str(), "ttf" | "otf" | "ttc") {
                            font_files.push(path);
                        }
                    }
                    _ => {}
                }
            }
            dirs.sort();
            // Popped in reverse: push in reverse to visit in name order.
            for d in dirs.into_iter().rev() {
                let name = d
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if in_catalog {
                    if let Some(set) = name.strip_suffix(".imageset") {
                        let key = format!("{prefix}{set}");
                        if let Some(src) = image_set(&d) {
                            assets.images.entry(key).or_insert(src);
                        }
                        continue;
                    }
                    if let Some(set) = name.strip_suffix(".colorset") {
                        let key = format!("{prefix}{set}");
                        if let Some(c) = color_set(&d) {
                            assets.colors.entry(key).or_insert(c);
                        }
                        continue;
                    }
                    if name.contains('.') {
                        // App icons, symbol sets, data sets…: not drawn.
                        continue;
                    }
                    if depth < MAX_SCAN_DEPTH + 8 {
                        let prefix = if provides_namespace(&d) {
                            format!("{prefix}{name}/")
                        } else {
                            prefix.clone()
                        };
                        stack.push((d, depth + 1, true, prefix));
                    }
                } else if name.ends_with(".xcassets") {
                    stack.push((d, depth + 1, true, String::new()));
                } else if !name.starts_with('.')
                    && !matches!(
                        name.as_str(),
                        "target" | "node_modules" | "build" | "DerivedData" | "Pods" | "Carthage"
                    )
                    && depth < MAX_SCAN_DEPTH
                {
                    stack.push((d, depth + 1, false, String::new()));
                }
            }
        }
        font_files.sort();
        for path in font_files {
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            if font_bytes + meta.len() > MAX_FONT_TOTAL {
                break;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            font_bytes += meta.len();
            let label = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if fonts.add(label.clone(), bytes) == 0 {
                assets.bad_fonts.push(label);
            }
        }
        assets.fonts = Arc::new(fonts);
        assets
    }

    /// Adds an in-memory image (tests, embedders).
    pub fn insert(&mut self, name: &str, image: Image, scale: f32) {
        self.images.insert(
            name.to_owned(),
            Source::Memory(Arc::new(image), scale.max(1.0)),
        );
        if let Ok(mut c) = self.cache.try_borrow_mut() {
            c.clear();
        }
    }

    /// Image asset names, sorted.
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        self.images.keys().cloned().collect()
    }

    /// Color asset names, sorted.
    #[must_use]
    pub fn color_names(&self) -> Vec<String> {
        self.colors.keys().cloned().collect()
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

    /// The Swift symbols Xcode generates for the color and image assets.
    #[must_use]
    pub fn symbols(&self) -> AssetSymbols {
        let mut s = AssetSymbols::default();
        for name in self.colors.keys() {
            if let Some(sym) = symbol_name(name, &["Color", "Colour"]) {
                s.colors.entry(sym).or_insert_with(|| name.clone());
            }
        }
        for name in self.images.keys() {
            if let Some(sym) = symbol_name(name, &["Image"]) {
                s.images.entry(sym).or_insert_with(|| name.clone());
            }
        }
        s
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

    /// The image named `name` in a light or dark appearance: `Ok(None)` if there is no such
    /// asset, `Err(reason)` if it exists but cannot be drawn (unsupported format, unreadable
    /// file).
    ///
    /// # Errors
    /// The reason an existing asset cannot be drawn.
    pub fn image(&self, name: &str, dark: bool) -> Result<Option<ImageAsset>, String> {
        let Some((key, src)) = Self::key(&self.images, name) else {
            return Ok(None);
        };
        let cache_key = (key.clone(), dark);
        if let Ok(cache) = self.cache.try_borrow()
            && let Some(hit) = cache.get(&cache_key)
        {
            return hit.clone().map(Some);
        }
        let loaded = load(src, dark);
        if let Ok(mut cache) = self.cache.try_borrow_mut() {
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
        Source::Set { variants, template } => (variants, *template),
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

fn image_set(dir: &Path) -> Option<Source> {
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
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
            .ok()?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .is_some_and(|e| !e.eq_ignore_ascii_case("json"))
            })
            .collect();
        files.sort();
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
    (!variants.is_empty()).then_some(Source::Set { variants, template })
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
