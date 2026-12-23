//! Xcode projects (`*.xcodeproj/project.pbxproj`, Stage 14b, ADR-0026): native targets, the
//! Swift files of their Sources build phase, the files of their Resources build phase, Xcode 16
//! synchronized folders (minus their membership exceptions), target dependencies and the
//! products of local Swift packages they use.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::manifest::TargetKind;
use crate::plist::{self, Plist};

/// Largest `project.pbxproj` read.
const MAX_PBXPROJ_BYTES: u64 = 32 << 20;
/// Deepest group nesting followed.
const MAX_GROUP_DEPTH: usize = 64;

/// A native target of an Xcode project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct XcodeTarget {
    pub(crate) name: String,
    pub(crate) kind: Option<TargetKind>,
    /// Swift files of the Sources build phase (absolute).
    pub(crate) sources: Vec<PathBuf>,
    /// Synchronized folders (absolute) and the files excluded from this target in them.
    pub(crate) synced: Vec<(PathBuf, Vec<PathBuf>)>,
    /// Files and folders of the Resources build phase, and the `Info.plist` (absolute).
    pub(crate) resources: Vec<PathBuf>,
    /// Names of the targets of this project it depends on.
    pub(crate) deps: Vec<String>,
    /// Products of Swift packages it uses: (product name, local package directory if known).
    pub(crate) products: Vec<(String, Option<PathBuf>)>,
}

/// A read Xcode project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct XcodeProject {
    pub(crate) targets: Vec<XcodeTarget>,
    /// Local Swift packages referenced by the project (absolute directories).
    pub(crate) local_packages: Vec<PathBuf>,
}

/// Reads `project.pbxproj` of the project bundle `xcodeproj`; `Err` with a reason when it
/// cannot be read.
pub(crate) fn read(xcodeproj: &Path) -> Result<XcodeProject, String> {
    let file = xcodeproj.join("project.pbxproj");
    let meta = std::fs::metadata(&file).map_err(|_| "project.pbxproj is missing".to_owned())?;
    if meta.len() > MAX_PBXPROJ_BYTES {
        return Err("project.pbxproj is too large".to_owned());
    }
    let bytes = std::fs::read(&file).map_err(|e| format!("project.pbxproj: {e}"))?;
    let text = String::from_utf8_lossy(&bytes);
    let project_dir = xcodeproj.parent().unwrap_or(Path::new("."));
    parse(&text, project_dir).ok_or_else(|| "project.pbxproj cannot be read".to_owned())
}

/// Reads the text of a `project.pbxproj` whose project directory is `project_dir`.
pub(crate) fn parse(text: &str, project_dir: &Path) -> Option<XcodeProject> {
    let root = plist::parse(text)?;
    let objects = root.get("objects")?;
    let Plist::Dict(objects) = objects else {
        return None;
    };
    let obj = |id: &str| objects.get(id);
    let isa = |id: &str| obj(id).and_then(|o| o.str("isa"));
    let project = obj(root.str("rootObject")?)?;
    let base =
        crate::scope::normalize(&project_dir.join(project.str("projectDirPath").unwrap_or("")));

    // Where every group and file reference is: walk the group tree from the main group.
    let mut paths: BTreeMap<String, PathBuf> = BTreeMap::new();
    if let Some(main) = project.str("mainGroup") {
        let mut stack = vec![(main.to_owned(), base.clone(), 0usize)];
        let mut seen = BTreeSet::new();
        while let Some((id, parent, depth)) = stack.pop() {
            if depth > MAX_GROUP_DEPTH || !seen.insert(id.clone()) {
                continue;
            }
            let Some(o) = obj(&id) else { continue };
            let Some(path) = located(o, &parent, &base) else {
                continue;
            };
            for child in o.strs("children") {
                stack.push((child.to_owned(), path.clone(), depth + 1));
            }
            paths.insert(id, path);
        }
    }
    let path_of = |id: &str| -> Option<PathBuf> {
        paths
            .get(id)
            .cloned()
            .or_else(|| obj(id).and_then(|o| located(o, &base, &base)))
    };

    // Local packages: Xcode 15+ references, then package folders added to a group.
    let mut local_packages: Vec<PathBuf> = Vec::new();
    let mut package_dirs: BTreeMap<&str, PathBuf> = BTreeMap::new();
    for r in project.strs("packageReferences") {
        if isa(r) == Some("XCLocalSwiftPackageReference")
            && let Some(rel) = obj(r).and_then(|o| o.str("relativePath"))
        {
            let dir = crate::scope::normalize(&base.join(rel));
            package_dirs.insert(r, dir.clone());
            if !local_packages.contains(&dir) {
                local_packages.push(dir);
            }
        }
    }
    for (id, path) in &paths {
        // Only what can be a folder: a disk access for each file of a project of 15,000 files
        // took seconds.
        let folder = path.extension().is_none()
            || obj(id)
                .and_then(|o| o.str("lastKnownFileType"))
                .is_some_and(|t| matches!(t, "wrapper" | "folder"));
        if folder && path.join("Package.swift").is_file() && !local_packages.contains(path) {
            local_packages.push(path.clone());
        }
    }

    let mut targets = Vec::new();
    let names: BTreeMap<&str, &str> = project
        .strs("targets")
        .into_iter()
        .filter_map(|id| Some((id, obj(id)?.str("name")?)))
        .collect();
    for id in project.strs("targets") {
        let Some(t) = obj(id) else { continue };
        if t.str("isa") != Some("PBXNativeTarget") {
            continue;
        }
        let mut target = XcodeTarget {
            name: t.str("name").unwrap_or_default().to_owned(),
            kind: Some(product_kind(t.str("productType").unwrap_or_default())),
            ..XcodeTarget::default()
        };
        for phase in t.strs("buildPhases") {
            let Some(p) = obj(phase) else { continue };
            let sources = match p.str("isa") {
                Some("PBXSourcesBuildPhase") => true,
                Some("PBXResourcesBuildPhase") => false,
                _ => continue,
            };
            for bf in p.strs("files") {
                let Some(file_ref) = obj(bf).and_then(|b| b.str("fileRef")) else {
                    continue;
                };
                // A variant group (localized files) stands for its children.
                let refs: Vec<&str> = match isa(file_ref) {
                    Some("PBXVariantGroup") => obj(file_ref)
                        .map(|g| g.strs("children"))
                        .unwrap_or_default(),
                    _ => vec![file_ref],
                };
                for r in refs {
                    let Some(path) = path_of(r) else { continue };
                    if sources {
                        if path.extension().is_some_and(|e| e == "swift") {
                            target.sources.push(path);
                        }
                    } else {
                        target.resources.push(path);
                    }
                }
            }
        }
        // `INFOPLIST_FILE` of the first configuration (Debug): the product's `Info.plist`.
        if let Some(rel) = t
            .str("buildConfigurationList")
            .and_then(obj)
            .and_then(|l| l.strs("buildConfigurations").first().copied())
            .and_then(obj)
            .and_then(|c| c.get("buildSettings"))
            .and_then(|s| s.str("INFOPLIST_FILE"))
        {
            let rel = rel
                .trim_start_matches("$(SRCROOT)/")
                .trim_start_matches("$(PROJECT_DIR)/");
            if !rel.contains("$(") {
                target
                    .resources
                    .push(crate::scope::normalize(&base.join(rel)));
            }
        }
        for g in t.strs("fileSystemSynchronizedGroups") {
            let Some(dir) = path_of(g) else { continue };
            let mut excluded = Vec::new();
            for ex in obj(g).map(|o| o.strs("exceptions")).unwrap_or_default() {
                let Some(e) = obj(ex) else { continue };
                if e.str("target").is_some_and(|t| t != id) {
                    continue;
                }
                for m in e.strs("membershipExceptions") {
                    excluded.push(crate::scope::normalize(&dir.join(m)));
                }
            }
            target.synced.push((dir, excluded));
        }
        for d in t.strs("dependencies") {
            if let Some(dep) = obj(d).and_then(|o| o.str("target"))
                && let Some(name) = names.get(dep)
            {
                target.deps.push((*name).to_owned());
            }
        }
        for p in t.strs("packageProductDependencies") {
            let Some(o) = obj(p) else { continue };
            let Some(product) = o.str("productName") else {
                continue;
            };
            // `plugin:` products are build tools.
            if product.starts_with("plugin:") {
                continue;
            }
            let dir = o
                .str("package")
                .and_then(|pk| package_dirs.get(pk).cloned());
            target.products.push((product.to_owned(), dir));
        }
        targets.push(target);
    }
    Some(XcodeProject {
        targets,
        local_packages,
    })
}

/// The location of a group or file reference given its parent group's location.
fn located(o: &Plist, parent: &Path, base: &Path) -> Option<PathBuf> {
    let path = o.str("path").unwrap_or("");
    let dir = match o.str("sourceTree").unwrap_or("<group>") {
        "<group>" => parent.to_path_buf(),
        "SOURCE_ROOT" => base.to_path_buf(),
        // On Windows a rooted path without a drive (`/Users/…`) is on the project's drive.
        "<absolute>" => base
            .components()
            .take_while(|c| matches!(c, std::path::Component::Prefix(_)))
            .collect(),
        // Built products, SDK and developer files are not part of the project.
        _ => return None,
    };
    Some(crate::scope::normalize(&dir.join(path)))
}

fn product_kind(product_type: &str) -> TargetKind {
    let t = product_type.trim_start_matches("com.apple.product-type.");
    if t.starts_with("application") {
        TargetKind::App
    } else if t.starts_with("app-extension") || t.contains("extensionkit") {
        TargetKind::Extension
    } else if t.starts_with("bundle.unit-test") || t.starts_with("bundle.ui-testing") {
        TargetKind::Test
    } else if t.starts_with("framework") || t.starts_with("library") {
        TargetKind::Library
    } else {
        TargetKind::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PBXPROJ: &str = r#"// !$*UTF8*$!
{
	archiveVersion = 1;
	objectVersion = 77;
	objects = {
		BF1 = {isa = PBXBuildFile; fileRef = FR1 /* ContentView.swift */; };
		BF2 = {isa = PBXBuildFile; fileRef = FR2 /* Assets.xcassets */; };
		BF3 = {isa = PBXBuildFile; fileRef = FR3; };
		BF4 = {isa = PBXBuildFile; fileRef = VG1; };
		BF5 = {isa = PBXBuildFile; productRef = PP1; };
		FR1 = {isa = PBXFileReference; lastKnownFileType = sourcecode.swift; path = ContentView.swift; sourceTree = "<group>"; };
		FR2 = {isa = PBXFileReference; lastKnownFileType = folder.assetcatalog; path = Assets.xcassets; sourceTree = "<group>"; };
		FR3 = {isa = PBXFileReference; path = "Shared/Model.swift"; sourceTree = SOURCE_ROOT; };
		FR4 = {isa = PBXFileReference; path = Shop.app; sourceTree = BUILT_PRODUCTS_DIR; };
		FR5 = {isa = PBXFileReference; path = en.lproj/Main.strings; sourceTree = "<group>"; };
		VG1 = {isa = PBXVariantGroup; children = (FR5); name = Main.strings; sourceTree = "<group>"; };
		G0 = {isa = PBXGroup; children = (G1, G2, FR4); sourceTree = "<group>"; };
		G1 = {isa = PBXGroup; children = (FR1, FR2, VG1); path = Shop; sourceTree = "<group>"; };
		G2 = {isa = PBXGroup; children = (FR3); name = Shared; sourceTree = "<group>"; };
		SG1 = {isa = PBXFileSystemSynchronizedRootGroup; exceptions = (EX1); path = Widgets; sourceTree = "<group>"; };
		EX1 = {isa = PBXFileSystemSynchronizedBuildFileExceptionSet; membershipExceptions = (Info.plist, "Old/Legacy.swift"); target = T2; };
		SP1 = {isa = PBXSourcesBuildPhase; files = (BF1, BF3); };
		RP1 = {isa = PBXResourcesBuildPhase; files = (BF2, BF4); };
		FP1 = {isa = PBXFrameworksBuildPhase; files = (BF5); };
		TD1 = {isa = PBXTargetDependency; target = T2; };
		T1 = {isa = PBXNativeTarget; name = Shop; buildPhases = (SP1, RP1, FP1); dependencies = (TD1); packageProductDependencies = (PP1); productType = "com.apple.product-type.application"; };
		T2 = {isa = PBXNativeTarget; name = ShopWidgets; buildPhases = (); fileSystemSynchronizedGroups = (SG1); productType = "com.apple.product-type.app-extension"; };
		T3 = {isa = PBXNativeTarget; name = ShopTests; productType = "com.apple.product-type.bundle.unit-test"; };
		PP1 = {isa = XCSwiftPackageProductDependency; package = LP1; productName = DesignSystem; };
		LP1 = {isa = XCLocalSwiftPackageReference; relativePath = ../Packages/DesignSystem; };
		P1 = {isa = PBXProject; mainGroup = G0; packageReferences = (LP1); projectDirPath = ""; targets = (T1, T2, T3); };
	};
	rootObject = P1;
}
"#;

    #[test]
    fn reads_targets_phases_groups_and_packages() {
        let dir = Path::new("/work/Shop");
        let p = parse(PBXPROJ, dir).unwrap();
        assert_eq!(p.targets.len(), 3);
        let app = &p.targets[0];
        assert_eq!(app.name, "Shop");
        assert_eq!(app.kind, Some(TargetKind::App));
        assert_eq!(
            app.sources,
            [
                dir.join("Shop/ContentView.swift"),
                dir.join("Shared/Model.swift")
            ]
        );
        assert_eq!(
            app.resources,
            [
                dir.join("Shop/Assets.xcassets"),
                dir.join("Shop/en.lproj/Main.strings")
            ]
        );
        assert_eq!(app.deps, ["ShopWidgets"]);
        assert_eq!(
            app.products,
            [(
                "DesignSystem".to_owned(),
                Some(PathBuf::from("/work/Packages/DesignSystem"))
            )]
        );
        let widgets = &p.targets[1];
        assert_eq!(widgets.kind, Some(TargetKind::Extension));
        assert_eq!(
            widgets.synced,
            [(
                dir.join("Widgets"),
                vec![
                    dir.join("Widgets/Info.plist"),
                    dir.join("Widgets/Old/Legacy.swift")
                ]
            )]
        );
        assert_eq!(p.targets[2].kind, Some(TargetKind::Test));
        assert_eq!(
            p.local_packages,
            [PathBuf::from("/work/Packages/DesignSystem")]
        );
    }

    #[test]
    fn broken_projects_never_panic() {
        let dir = Path::new("/w");
        assert!(parse("", dir).is_none());
        assert!(parse("{objects = {}; }", dir).is_none());
        // Cycles in the group tree and dangling references.
        let cyclic = r#"{ objects = {
            G = {isa = PBXGroup; children = (G, H, X); path = a; };
            H = {isa = PBXGroup; children = (G); path = ".."; };
            S = {isa = PBXSourcesBuildPhase; files = (B, Q); };
            B = {isa = PBXBuildFile; fileRef = Y; };
            T = {isa = PBXNativeTarget; buildPhases = (S, S); dependencies = (Z); fileSystemSynchronizedGroups = (W); };
            P = {isa = PBXProject; mainGroup = G; targets = (T, T, U); };
        }; rootObject = P; }"#;
        let p = parse(cyclic, dir).unwrap();
        assert_eq!(p.targets.len(), 2);
        for cut in 0..PBXPROJ.len() {
            if PBXPROJ.is_char_boundary(cut) {
                let _ = parse(&PBXPROJ[..cut], dir);
            }
        }
    }
}
