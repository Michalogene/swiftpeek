//! Invariant checks for the project readers, shared by the stable fuzzer (`cargo xtask fuzz
//! --target project`) and its replay: a `Package.swift` or an Xcode `project.pbxproj` is
//! untrusted input (Stage 14b).

use std::path::{Path, PathBuf};

use crate::{ProjectIndex, Scope};

/// What a project input of [`check_project`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectInput {
    /// A SwiftPM manifest.
    Package,
    /// The `project.pbxproj` of an Xcode project.
    Pbxproj,
}

impl ProjectInput {
    /// Every kind.
    pub const ALL: [Self; 2] = [Self::Package, Self::Pbxproj];

    /// The kind of a seed file, by its name.
    #[must_use]
    pub fn of(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_str()?;
        if name == "Package.swift" || name.ends_with(".package.swift") {
            Some(Self::Package)
        } else if name.ends_with(".pbxproj") {
            Some(Self::Pbxproj)
        } else {
            None
        }
    }

    /// The extension of a saved input of this kind.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Package => "package.swift",
            Self::Pbxproj => "pbxproj",
        }
    }
}

/// Source files of the check project, relative to its directory: the layouts the SwiftPM and
/// Xcode seeds of `fixtures/projects/` use.
const FILES: [&str; 6] = [
    "Sources/App/AppView.swift",
    "Sources/Core/Model.swift",
    "Sources/Model.swift",
    "App/ContentView.swift",
    "App/Shared/Helper.swift",
    "Tests/AppTests/AppTests.swift",
];

/// Writes `bytes` as the manifest of kind `kind` of a small project under `dir` (emptied first),
/// then detects the scope of each of its files. Checks: no panic; detection is deterministic;
/// the root is an ancestor of the file and of every listed Swift file, which exist; the index of
/// the scope refreshes without error and holds the file when the scope lists it.
///
/// Call it on a large stack: the manifest is parsed as Swift.
///
/// # Errors
/// The first violated invariant, or an I/O error preparing `dir`.
pub fn check_project(dir: &Path, kind: ProjectInput, bytes: &[u8]) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(dir);
    let write = |path: PathBuf, data: &[u8]| -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&path, data).map_err(|e| format!("{}: {e}", path.display()))
    };
    for file in FILES {
        write(
            dir.join(file),
            b"import SwiftUI\nstruct V: View { var body: some View { Text(\"x\") } }\n",
        )?;
    }
    match kind {
        ProjectInput::Package => write(dir.join("Package.swift"), bytes)?,
        ProjectInput::Pbxproj => write(dir.join("App.xcodeproj/project.pbxproj"), bytes)?,
    }
    // Like `Scope::detect`: `absolute` resolves `..` on Windows only.
    let base = crate::scope::normalize(&std::path::absolute(dir).map_err(|e| e.to_string())?);
    for file in FILES {
        let path = base.join(file);
        // A file in no target is previewed with a folder scope (as the engine does).
        let detected = Scope::detect(&path);
        if Scope::detect(&path) != detected {
            return Err(format!("{file}: two detections differ"));
        }
        let scope = detected.unwrap_or_else(|| Scope::folder(&base));
        let root = scope.root();
        if !path.starts_with(root) {
            return Err(format!(
                "{file}: root {} is not an ancestor",
                root.display()
            ));
        }
        if scope.summary().is_empty() {
            return Err(format!("{file}: empty summary"));
        }
        let listed = scope.swift_files();
        for key in &listed {
            let p = root.join(key);
            if !p.is_file() {
                return Err(format!("{file}: listed file {key} does not exist"));
            }
        }
        let mut index = ProjectIndex::with_scope(scope);
        index.refresh();
        let key = path
            .strip_prefix(index.root())
            .map(crate::relative_key)
            .unwrap_or_default();
        if listed.contains(&key) && index.file(&key).is_none() {
            return Err(format!("{file}: listed but not indexed"));
        }
    }
    Ok(())
}
