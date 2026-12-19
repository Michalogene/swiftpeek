//! Target discovery (Stage 14b): the SwiftPM and Xcode fixtures of `fixtures/projects/`, and
//! manifests written into temporary directories.

use std::path::{Path, PathBuf};

use crate::modules::ModuleSupport;
use crate::{ProjectIndex, Scope, ScopeKind, Severity, TargetKind};

fn projects() -> PathBuf {
    crate::scope::normalize(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/projects"))
}

fn scope(rel: &str) -> Scope {
    Scope::detect(&projects().join(rel)).unwrap_or_else(|| panic!("{rel}: no target"))
}

fn keys(scope: &Scope) -> Vec<String> {
    scope.swift_files()
}

fn rel(scope: &Scope, paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|p| crate::relative_key(p.strip_prefix(scope.root()).unwrap_or(p)))
        .collect()
}

/// A fresh temporary directory removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("swiftpeek-scope-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, rel: &str, text: &str) -> PathBuf {
        let path = self.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_package_target_sees_its_dependencies_and_their_local_package() {
    let s = scope("Shop/Sources/ShopUI/ProductCard.swift");
    assert_eq!(s.kind(), ScopeKind::Package);
    assert_eq!(s.target(), Some(("ShopUI", TargetKind::Library)));
    assert_eq!(s.dependencies(), ["ShopCore", "DesignKit"]);
    // The root holds both packages, so keys stay relative.
    assert_eq!(s.root(), projects());
    assert_eq!(
        keys(&s),
        [
            "DesignKit/Sources/DesignKit/PillButton.swift",
            "Shop/Sources/ShopCore/Product.swift",
            "Shop/Sources/ShopUI/ProductCard.swift",
        ]
    );
    // The target's own resources come first.
    assert_eq!(
        rel(&s, s.resources()),
        [
            "Shop/Sources/ShopUI",
            "Shop/Sources/ShopCore",
            "DesignKit/Sources/DesignKit"
        ]
    );
    assert_eq!(
        rel(&s, s.manifests()),
        ["Shop/Package.swift", "DesignKit/Package.swift"]
    );
    assert_eq!(
        s.summary(),
        "package target ShopUI (library) of Shop/Package.swift + ShopCore, DesignKit"
    );
    assert!(s.modules().contains(&"DesignKit".to_owned()));
    assert!(!s.modules().contains(&"ShopUITests".to_owned()));
}

#[test]
fn other_targets_of_the_package() {
    let app = scope("Shop/Sources/ShopApp/ShopApp.swift");
    assert_eq!(app.target(), Some(("ShopApp", TargetKind::App)));
    assert_eq!(app.dependencies(), ["ShopUI", "ShopCore", "DesignKit"]);
    let legacy = scope("Shop/Sources/Legacy/ProductCard.swift");
    assert_eq!(legacy.target(), Some(("Legacy", TargetKind::Library)));
    assert!(legacy.dependencies().is_empty());
    assert_eq!(keys(&legacy), ["Sources/Legacy/ProductCard.swift"]);
    // Only the package itself: its root is the package directory.
    assert_eq!(legacy.root(), projects().join("Shop"));
    let tests = scope("Shop/Tests/ShopUITests/ProductCardTests.swift");
    assert_eq!(tests.target(), Some(("ShopUITests", TargetKind::Test)));
    assert_eq!(tests.dependencies(), ["ShopUI", "ShopCore", "DesignKit"]);
    let kit = scope("DesignKit/Sources/DesignKit/PillButton.swift");
    assert_eq!(kit.target(), Some(("DesignKit", TargetKind::Library)));
    assert_eq!(kit.root(), projects().join("DesignKit"));
}

#[test]
fn an_index_of_a_package_target_has_no_foreign_declarations() {
    let index = ProjectIndex::open(&projects().join("Shop/Sources/ShopUI/ProductCard.swift"));
    assert_eq!(index.len(), 3);
    // Legacy's `ProductCard` is not in the scope: no duplicate declaration.
    let codes: Vec<&str> = index.diagnostics().iter().map(|d| d.code).collect();
    assert!(codes.is_empty(), "{codes:?}");
    let file = index.file("Shop/Sources/ShopUI/ProductCard.swift").unwrap();
    let support: Vec<_> = file
        .facts
        .imports
        .iter()
        .map(|i| (i.module.as_str(), i.support))
        .collect();
    assert_eq!(
        support,
        [
            ("SwiftUI", ModuleSupport::Supported),
            ("ShopCore", ModuleSupport::Local),
            ("DesignKit", ModuleSupport::Local)
        ]
    );
    // The whole folder, as before Stage 14b, would see both cards.
    let mut folder = ProjectIndex::new(projects().join("Shop"));
    folder.refresh();
    assert!(
        folder
            .diagnostics()
            .iter()
            .any(|d| d.code == "decl.duplicate")
    );
}

#[test]
fn an_xcode_app_target() {
    let s = scope("XcodeShop/XcodeShop/ContentView.swift");
    assert_eq!(s.kind(), ScopeKind::Xcode);
    assert_eq!(s.target(), Some(("XcodeShop", TargetKind::App)));
    // The widget extension is a build dependency, not a module: only the package product.
    assert_eq!(s.dependencies(), ["DesignKit"]);
    assert_eq!(
        keys(&s),
        [
            "DesignKit/Sources/DesignKit/PillButton.swift",
            "XcodeShop/Shared/Model.swift",
            "XcodeShop/XcodeShop/ContentView.swift",
            "XcodeShop/XcodeShop/XcodeShopApp.swift",
        ]
    );
    assert_eq!(
        rel(&s, s.resources()),
        [
            "XcodeShop/XcodeShop/Assets.xcassets",
            "XcodeShop/XcodeShop/hero.jpg",
            "DesignKit/Sources/DesignKit"
        ]
    );
    assert_eq!(
        rel(&s, s.manifests()),
        [
            "XcodeShop/XcodeShop.xcodeproj/project.pbxproj",
            "DesignKit/Package.swift"
        ]
    );
}

#[test]
fn an_xcode_synchronized_folder_without_its_exceptions() {
    let s = scope("XcodeShop/Widgets/StatusWidget.swift");
    assert_eq!(
        s.target(),
        Some(("XcodeShopWidgets", TargetKind::Extension))
    );
    assert_eq!(keys(&s), ["Widgets/StatusWidget.swift"]);
    assert_eq!(rel(&s, s.resources()), ["Widgets"]);
    // An excluded file belongs to no target.
    assert!(Scope::detect(&projects().join("XcodeShop/Widgets/Old/Legacy.swift")).is_none());
}

#[test]
fn files_in_no_target_fall_back_to_a_folder() {
    for f in [
        "XcodeShop/Scratch/Notes.swift",
        "XcodeShop/XcodeShop/Unlisted.swift",
    ] {
        assert!(Scope::detect(&projects().join(f)).is_none(), "{f}");
    }
    let index = ProjectIndex::open(&projects().join("XcodeShop/Scratch/Notes.swift"));
    assert_eq!(index.scope().kind(), ScopeKind::Folder);
    assert_eq!(index.root(), projects().join("XcodeShop"));
    assert_eq!(index.len(), 7);
}

#[test]
fn manifest_paths_sources_and_excludes() {
    let tmp = TempDir::new("paths");
    tmp.write(
        "Package.swift",
        r#"import PackageDescription
let package = Package(
    name: "Kit",
    targets: [
        .target(name: "Kit", path: "Code/Kit", exclude: ["Old"], sources: ["UI", "Model"]),
        .target(name: "Other", path: "Code/Other"),
    ]
)"#,
    );
    let file = tmp.write("Code/Kit/UI/Card.swift", "struct Card {}");
    tmp.write("Code/Kit/Model/Item.swift", "struct Item {}");
    tmp.write("Code/Kit/Old/Card.swift", "struct Card {}");
    tmp.write("Code/Kit/Scripts/gen.swift", "print(1)");
    tmp.write("Code/Other/Other.swift", "struct Other {}");
    let s = Scope::detect(&file).unwrap();
    assert_eq!(s.target(), Some(("Kit", TargetKind::Library)));
    assert_eq!(
        keys(&s),
        ["Code/Kit/Model/Item.swift", "Code/Kit/UI/Card.swift"]
    );
    // Outside `sources:`: no target.
    assert!(Scope::detect(&tmp.0.join("Code/Kit/Scripts/gen.swift")).is_none());
}

#[test]
fn a_file_excluded_from_one_target_stays_in_the_other() {
    // One synchronized folder, two targets that split its files with exceptions.
    let tmp = TempDir::new("shared-folder");
    tmp.write(
        "App.xcodeproj/project.pbxproj",
        r#"// !$*UTF8*$!
{
  objects = {
    P = { isa = PBXProject; mainGroup = G; targets = (APP, KIT); };
    G = { isa = PBXGroup; children = (SRC); sourceTree = "<group>"; };
    SRC = { isa = PBXFileSystemSynchronizedRootGroup; exceptions = (EAPP, EKIT); path = Sources; sourceTree = "<group>"; };
    EAPP = { isa = PBXFileSystemSynchronizedBuildFileExceptionSet; membershipExceptions = (Kit/Card.swift, Old.swift); target = APP; };
    EKIT = { isa = PBXFileSystemSynchronizedBuildFileExceptionSet; membershipExceptions = (Screen.swift, Old.swift); target = KIT; };
    APP = { isa = PBXNativeTarget; name = App; productType = "com.apple.product-type.application"; buildPhases = (); dependencies = (D); fileSystemSynchronizedGroups = (SRC); };
    KIT = { isa = PBXNativeTarget; name = Kit; productType = "com.apple.product-type.framework"; buildPhases = (); dependencies = (); fileSystemSynchronizedGroups = (SRC); };
    D = { isa = PBXTargetDependency; target = KIT; };
  };
  rootObject = P;
}"#,
    );
    let screen = tmp.write("Sources/Screen.swift", "struct Screen {}");
    let card = tmp.write("Sources/Kit/Card.swift", "struct Card {}");
    let old = tmp.write("Sources/Old.swift", "struct Old {}");
    let s = Scope::detect(&screen).unwrap();
    assert_eq!(s.target(), Some(("App", TargetKind::App)));
    assert_eq!(keys(&s), ["Sources/Kit/Card.swift", "Sources/Screen.swift"]);
    assert_eq!(rel(&s, s.excluded()), ["Sources/Old.swift"; 2]);
    assert!(s.covers(&screen) && s.covers(&card) && !s.covers(&old));
    let kit = Scope::detect(&card).unwrap();
    assert_eq!(kit.target(), Some(("Kit", TargetKind::Library)));
    assert_eq!(keys(&kit), ["Sources/Kit/Card.swift"]);
}

#[test]
fn a_single_target_may_live_directly_in_sources() {
    let tmp = TempDir::new("single");
    tmp.write(
        "Package.swift",
        "import PackageDescription\nlet package = Package(name: \"Solo\", targets: [.executableTarget(name: \"Solo\"), .testTarget(name: \"SoloTests\")])",
    );
    let file = tmp.write("Sources/Main.swift", "struct Main {}");
    let s = Scope::detect(&file).unwrap();
    assert_eq!(s.target(), Some(("Solo", TargetKind::App)));
    assert_eq!(keys(&s), ["Sources/Main.swift"]);
}

#[test]
fn an_unreadable_manifest_uses_swiftpm_conventions() {
    let tmp = TempDir::new("conventions");
    tmp.write(
        "Package.swift",
        "import PackageDescription\nlet names = [\"A\", \"B\"]\nlet package = Package(name: \"P\", targets: names.map { .target(name: $0) })",
    );
    let file = tmp.write("Sources/A/A.swift", "struct A {}");
    tmp.write("Sources/B/B.swift", "struct B {}");
    tmp.write("Scripts/tool.swift", "print(1)");
    let index = ProjectIndex::open(&file);
    assert_eq!(index.scope().target(), Some(("A", TargetKind::Library)));
    assert_eq!(index.scope().dependencies(), ["B"]);
    let keys: Vec<&str> = index.files().map(|f| f.key.as_str()).collect();
    assert_eq!(keys, ["Sources/A/A.swift", "Sources/B/B.swift"]);
    let diags = index.diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, "project.manifest");
    assert_eq!(diags[0].severity, Severity::Info);
    assert_eq!(diags[0].file, "Package.swift");
}

/// `products: XcodeSupport.products + […]` (Pocket Casts, WordPress): the Xcode target links a
/// product whose name is computed.
#[test]
fn a_computed_product_of_a_local_package_brings_its_modules() {
    let tmp = TempDir::new("computed-products");
    tmp.write(
        "Shop.xcodeproj/project.pbxproj",
        r#"// !$*UTF8*$!
{ objects = {
    FR1 = {isa = PBXFileReference; path = App.swift; sourceTree = "<group>"; };
    FR2 = {isa = PBXFileReference; lastKnownFileType = wrapper; path = Modules; sourceTree = SOURCE_ROOT; };
    BF1 = {isa = PBXBuildFile; fileRef = FR1; };
    G0 = {isa = PBXGroup; children = (FR1, FR2); sourceTree = "<group>"; };
    SP1 = {isa = PBXSourcesBuildPhase; files = (BF1); };
    T1 = {isa = PBXNativeTarget; name = Shop; buildPhases = (SP1); packageProductDependencies = (PP1); productType = "com.apple.product-type.application"; };
    PP1 = {isa = XCSwiftPackageProductDependency; productName = XcodeTarget_Shop; };
    P1 = {isa = PBXProject; mainGroup = G0; projectDirPath = ""; targets = (T1); };
}; rootObject = P1; }"#,
    );
    tmp.write(
        "Modules/Package.swift",
        "import PackageDescription\nlet package = Package(name: \"Modules\", products: Support.products + [.library(name: \"Core\", targets: [\"Core\"])], targets: Support.targets + [.target(name: \"Core\"), .testTarget(name: \"CoreTests\", dependencies: [\"Core\"])])",
    );
    tmp.write("Modules/Sources/Core/Core.swift", "struct Core {}");
    tmp.write("Modules/Tests/CoreTests/T.swift", "struct T {}");
    let file = tmp.write("App.swift", "struct A {}");
    let index = ProjectIndex::open(&file);
    assert_eq!(index.scope().dependencies(), ["Core"]);
}

#[test]
fn cyclic_and_broken_local_packages_terminate() {
    let tmp = TempDir::new("cycle");
    tmp.write(
        "A/Package.swift",
        r#"let package = Package(name: "A", dependencies: [.package(path: "../B"), .package(path: "../Missing")], targets: [.target(name: "A", dependencies: [.product(name: "B", package: "B")])])"#,
    );
    tmp.write(
        "B/Package.swift",
        r#"let package = Package(name: "B", products: [.library(name: "B", targets: ["B"])], dependencies: [.package(path: "../A")], targets: [.target(name: "B", dependencies: [.product(name: "A", package: "a")])])"#,
    );
    let file = tmp.write("A/Sources/A/A.swift", "struct A {}");
    tmp.write("B/Sources/B/B.swift", "struct B {}");
    let s = Scope::detect(&file).unwrap();
    // B depends back on A (no product named A: the target of that name); A appears once.
    assert_eq!(s.dependencies(), ["B"]);
    assert_eq!(keys(&s), ["A/Sources/A/A.swift", "B/Sources/B/B.swift"]);
    // Garbage manifests and projects never panic.
    let junk = TempDir::new("junk");
    junk.write("Package.swift", "\u{0}{{{{ .target(name:");
    std::fs::create_dir_all(junk.0.join("J.xcodeproj")).unwrap();
    junk.write(
        "J.xcodeproj/project.pbxproj",
        "{ objects = { X = (; }; rootObject = X; ",
    );
    let f = junk.write("Sources/J/J.swift", "struct J {}");
    let _ = Scope::detect(&f);
}

#[test]
fn projects_cannot_widen_the_scope_beyond_their_directory() {
    // SwiftPM: a target path outside the package root is ignored (SwiftPM rejects it).
    let tmp = TempDir::new("escape-package");
    tmp.write(
        "Package.swift",
        r#"let package = Package(name: "P", targets: [.target(name: "App"), .target(name: "Disk", path: "/"), .target(name: "Up", path: "../..")])"#,
    );
    let file = tmp.write("Sources/App/App.swift", "struct App {}");
    let index = ProjectIndex::open(&file);
    let s = index.scope();
    assert_eq!(s.target(), Some(("App", TargetKind::Library)));
    assert_eq!(
        crate::scope::normalize(s.root()),
        crate::scope::normalize(&tmp.0)
    );
    let diags = index.diagnostics();
    let notes: Vec<&str> = diags
        .iter()
        .filter(|d| d.code == "project.manifest")
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(
        notes.iter().all(|m| m.contains("outside the package root")),
        "{notes:?}"
    );

    // Xcode: a synchronized folder containing the project directory is confined to it.
    let tmp = TempDir::new("escape-xcode");
    tmp.write(
        "X.xcodeproj/project.pbxproj",
        r#"{ objects = { 1 = { isa = PBXFileSystemSynchronizedRootGroup; path = /; sourceTree = "<absolute>"; }; 2 = { isa = PBXNativeTarget; name = App; productType = "com.apple.product-type.application"; fileSystemSynchronizedGroups = (1, 3); }; 3 = { isa = PBXFileSystemSynchronizedRootGroup; path = ../../..; sourceTree = "<group>"; }; 9 = { isa = PBXProject; targets = (2); }; }; rootObject = 9; }"#,
    );
    let file = tmp.write("App/ContentView.swift", "struct V {}");
    let s = Scope::detect(&file).unwrap();
    assert_eq!(s.kind(), ScopeKind::Xcode);
    assert_eq!(
        crate::scope::normalize(s.root()),
        crate::scope::normalize(&tmp.0)
    );
    assert_eq!(keys(&s), ["App/ContentView.swift"]);
    assert_eq!(rel(&s, s.resources()), [""]);
    assert!(
        s.diagnostics()
            .iter()
            .any(|d| d.message.contains("confines it to the project directory"))
    );
}

#[test]
fn the_project_fuzz_check_holds_on_the_fixtures_and_garbage() {
    use crate::check::{ProjectInput, check_project};
    let inputs = [
        (ProjectInput::Package, projects().join("Shop/Package.swift")),
        (
            ProjectInput::Package,
            projects().join("DesignKit/Package.swift"),
        ),
        (
            ProjectInput::Pbxproj,
            projects().join("XcodeShop/XcodeShop.xcodeproj/project.pbxproj"),
        ),
    ];
    let dir = projects().join("../../target/test-check-project");
    for (kind, path) in inputs {
        assert_eq!(ProjectInput::of(&path), Some(kind), "{}", path.display());
        let bytes = std::fs::read(&path).unwrap();
        let half = bytes.get(..bytes.len() / 2).unwrap().to_vec();
        let hostile: &[u8] = match kind {
            ProjectInput::Package => {
                b"let p = Package(name: \"P\", targets: [.target(name: \"App\", path: \"../../../..\"), .target(name: \"Core\", path: \"/\")])"
            }
            ProjectInput::Pbxproj => {
                b"{ objects = { 1 = { isa = PBXFileSystemSynchronizedRootGroup; path = /; sourceTree = \"<absolute>\"; }; 2 = { isa = PBXNativeTarget; name = App; fileSystemSynchronizedGroups = (1, 3); }; 3 = { isa = PBXFileSystemSynchronizedRootGroup; path = ../../..; sourceTree = \"<group>\"; }; 9 = { isa = PBXProject; targets = (2); }; }; rootObject = 9; }"
            }
        };
        for input in [
            bytes,
            half,
            hostile.to_vec(),
            b"\xff garbage {(".to_vec(),
            Vec::new(),
        ] {
            let dir = dir.clone();
            let r = std::thread::Builder::new()
                .stack_size(swiftpeek_syntax::FRONTEND_STACK_SIZE)
                .spawn(move || check_project(&dir, kind, &input))
                .unwrap()
                .join()
                .unwrap();
            assert_eq!(r, Ok(()), "{kind:?}");
        }
    }
}

#[test]
fn a_scope_covers_its_sources_resources_and_manifests_only() {
    let ui = scope("Shop/Sources/ShopUI/ProductCard.swift");
    let p = projects();
    for covered in [
        "Shop/Sources/ShopUI/ProductCard.swift",
        "Shop/Sources/ShopUI/NewFile.swift",
        "Shop/Sources/ShopUI/Resources/Media.xcassets/Brand.colorset/Contents.json",
        "Shop/Sources/ShopCore/Product.swift",
        "DesignKit/Sources/DesignKit/PillButton.swift",
        "Shop/Package.swift",
        "DesignKit/Package.swift",
        "Elsewhere/Package.swift",
    ] {
        assert!(ui.covers(&p.join(covered)), "{covered}");
    }
    for outside in [
        "Shop/Sources/Legacy/ProductCard.swift",
        "Shop/Sources/ShopApp/ShopApp.swift",
        "Shop/Tests/ShopUITests/ProductCardTests.swift",
        "XcodeShop/XcodeShop/ContentView.swift",
    ] {
        assert!(!ui.covers(&p.join(outside)), "{outside}");
    }
    // Canonical (verbatim) and plain spellings of the same path agree.
    let file = p.join("Shop/Sources/ShopUI/ProductCard.swift");
    if let Ok(canon) = std::fs::canonicalize(&file) {
        assert!(ui.covers(&canon));
    }
    let legacy = scope("Shop/Sources/Legacy/ProductCard.swift");
    assert!(legacy.covers(&p.join("Shop/Sources/Legacy/ProductCard.swift")));
    assert!(!legacy.covers(&p.join("Shop/Sources/ShopUI/ProductCard.swift")));
    // A folder scope covers everything under its root.
    let folder = Scope::folder(p.join("Shop"));
    assert!(folder.covers(&p.join("Shop/Sources/Legacy/x.swift")));
    assert!(!folder.covers(&p.join("DesignKit/Sources/DesignKit/PillButton.swift")));
}
