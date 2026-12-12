//! Image assets of a project: `*.xcassets/<name>.imageset/*.png`, decoded lazily.
//!
//! Asset catalogs are found under the project root (dot directories and build outputs are
//! skipped). For each image set the PNG with the highest scale suffix (`@3x`, `@2x`, none) is
//! used and its scale divides its pixel size. Color sets, PDF/SVG images and `Contents.json`
//! details arrive with Stage 14.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use swiftpeek_render::{Image, decode_png};

/// Largest image file read.
const MAX_IMAGE_BYTES: u64 = 16 * 1024 * 1024;
/// Deepest directory level searched for asset catalogs.
const MAX_SCAN_DEPTH: usize = 6;
/// Most directories visited while scanning.
const MAX_SCAN_DIRS: usize = 20_000;

#[derive(Debug, Clone)]
enum Source {
    File(PathBuf, f32),
    Memory(Arc<Image>, f32),
}

/// A decoded image and its scale (pixels per point).
type Decoded = (Arc<Image>, f32);

/// The image assets of a project.
#[derive(Debug, Default)]
pub struct Assets {
    images: BTreeMap<String, Source>,
    cache: RefCell<BTreeMap<String, Option<Decoded>>>,
}

impl Assets {
    /// No assets.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// The asset catalogs under `root`.
    #[must_use]
    pub fn scan(root: &Path) -> Self {
        let mut assets = Self::default();
        let mut stack = vec![(root.to_path_buf(), 0usize)];
        let mut visited = 0usize;
        while let Some((dir, depth)) = stack.pop() {
            visited += 1;
            if visited > MAX_SCAN_DIRS {
                break;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut dirs: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .map(|e| e.path())
                .collect();
            dirs.sort();
            for d in dirs {
                let name = d
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if let Some(set) = name.strip_suffix(".imageset") {
                    if let Some(best) = best_png(&d) {
                        assets
                            .images
                            .entry(set.to_owned())
                            .or_insert(Source::File(best.0, best.1));
                    }
                } else if !name.starts_with('.')
                    && !matches!(
                        name.as_str(),
                        "target" | "node_modules" | "build" | "DerivedData" | "Pods"
                    )
                    && depth < MAX_SCAN_DEPTH
                {
                    stack.push((d, depth + 1));
                }
            }
        }
        assets
    }

    /// Adds an in-memory image (tests, embedders).
    pub fn insert(&mut self, name: &str, image: Image, scale: f32) {
        self.images.insert(
            name.to_owned(),
            Source::Memory(Arc::new(image), scale.max(1.0)),
        );
    }

    /// Asset names, sorted.
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        self.images.keys().cloned().collect()
    }

    /// The image named `name` and its scale (pixels per point); `None` if missing or not
    /// decodable.
    #[must_use]
    pub fn image(&self, name: &str) -> Option<(Arc<Image>, f32)> {
        if let Ok(cache) = self.cache.try_borrow()
            && let Some(hit) = cache.get(name)
        {
            return hit.clone();
        }
        let loaded = match self.images.get(name)? {
            Source::Memory(i, s) => Some((Arc::clone(i), *s)),
            Source::File(path, scale) => std::fs::metadata(path)
                .ok()
                .filter(|m| m.len() <= MAX_IMAGE_BYTES)
                .and_then(|_| std::fs::read(path).ok())
                .and_then(|bytes| decode_png(&bytes).ok())
                .map(|i| (Arc::new(i), *scale)),
        };
        if let Ok(mut cache) = self.cache.try_borrow_mut() {
            cache.insert(name.to_owned(), loaded.clone());
        }
        loaded
    }
}

/// The PNG of an image set with the highest scale.
fn best_png(set: &Path) -> Option<(PathBuf, f32)> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(set)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let scale: f32 = if stem.ends_with("@3x") {
                3.0
            } else if stem.ends_with("@2x") {
                2.0
            } else {
                1.0
            };
            (p, scale)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
}
