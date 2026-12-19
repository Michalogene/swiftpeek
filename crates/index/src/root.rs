//! Project root detection and Swift file discovery.

use std::path::{Path, PathBuf};

/// Markers that make a directory a project root, checked from the file upwards.
fn is_root(dir: &Path) -> bool {
    if dir.join("Package.swift").is_file() || dir.join(".git").exists() {
        return true;
    }
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            e.path()
                .extension()
                .is_some_and(|ext| ext == "xcodeproj" || ext == "xcworkspace")
        })
    })
}

/// The project root of `path` (a file or a directory): the nearest ancestor containing
/// `Package.swift`, a `*.xcodeproj` / `*.xcworkspace` or `.git`; otherwise the directory of
/// `path` itself (ARCHITECTURE §4.2).
#[must_use]
pub fn find_project_root(path: &Path) -> PathBuf {
    let start = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
    };
    let start = if start.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        start
    };
    // The last ancestor of a relative path is the empty path: it means the current directory.
    let found = start.ancestors().find(|dir| is_root(dir)).map(|dir| {
        if dir.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            dir.to_path_buf()
        }
    });
    found.unwrap_or(start)
}

/// Directory names never scanned for sources: hidden and build directories, and the bundles
/// that hold no Swift source (an asset catalog alone can be hundreds of directories).
pub(crate) fn skipped_dir(name: &str) -> bool {
    name.starts_with('.')
        || matches!(
            name,
            "DerivedData" | "Pods" | "Carthage" | "node_modules" | "build" | "Build"
        )
        || [".xcassets", ".xcodeproj", ".xcworkspace", ".lproj"]
            .iter()
            .any(|ext| name.len() > ext.len() && name.ends_with(ext))
}

/// `true` for a build cache marked with `CACHEDIR.TAG` (<https://bford.info/cachedir/>), like
/// the `target` directory of Cargo.
pub(crate) fn is_cache(entries: &[std::fs::DirEntry]) -> bool {
    entries.iter().any(|e| e.file_name() == "CACHEDIR.TAG")
}

/// Upper bound on the number of files one scan indexes (protects against scanning a home
/// directory by mistake).
pub const MAX_FILES: usize = 10_000;

/// All `.swift` files under `root`, as sorted paths relative to `root` with `/` separators.
/// Hidden and build directories are skipped; symlinked directories are not followed.
#[must_use]
pub fn swift_files(root: &Path) -> Vec<String> {
    swift_files_stamped(root)
        .into_iter()
        .map(|(k, _)| k)
        .collect()
}

/// [`swift_files`] with the modification time and length of each file, read from the
/// directory listing (one system call per directory on Windows instead of one per file).
pub(crate) fn swift_files_stamped(root: &Path) -> Vec<(String, Option<crate::project::Stamp>)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let entries: Vec<std::fs::DirEntry> = entries.flatten().collect();
        if dir != root && is_cache(&entries) {
            continue;
        }
        for entry in entries {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if file_type.is_dir() {
                if !skipped_dir(&name) {
                    stack.push(path);
                }
            } else if file_type.is_file()
                && name.ends_with(".swift")
                && let Ok(rel) = path.strip_prefix(root)
            {
                out.push((relative_key(rel), crate::project::entry_stamp(&entry)));
            }
        }
        if out.len() >= MAX_FILES {
            break;
        }
    }
    out.sort();
    out.truncate(MAX_FILES);
    out
}

/// A relative path as an index key: components joined with `/`.
#[must_use]
pub fn relative_key(rel: &Path) -> String {
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// Names of the local SwiftPM modules (`Sources/<Name>/` next to `Package.swift`).
#[must_use]
pub fn local_modules(root: &Path) -> Vec<String> {
    if !root.join("Package.swift").is_file() {
        return Vec::new();
    }
    let mut names: Vec<String> = std::fs::read_dir(root.join("Sources"))
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}
