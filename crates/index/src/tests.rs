use std::path::{Path, PathBuf};

use crate::modules::ModuleSupport;
use crate::{ProjectIndex, Severity, find_project_root, swift_files};

/// A fresh, empty temporary directory removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("swiftpeek-index-{name}-{}", std::process::id()));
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

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn crate_name_is_prefixed() {
    assert!(crate::CRATE_NAME.starts_with("swiftpeek-"));
}

#[test]
fn root_is_the_nearest_marker() {
    let tmp = TempDir::new("roots");
    let file = tmp.write("pkg/Sources/App/Views/Home.swift", "struct Home {}");
    tmp.write("pkg/Package.swift", "// swift-tools-version: 5.9");
    assert_eq!(find_project_root(&file), tmp.path().join("pkg"));

    let file = tmp.write("xc/App/Home.swift", "struct Home {}");
    std::fs::create_dir_all(tmp.path().join("xc/App.xcodeproj")).unwrap();
    assert_eq!(find_project_root(&file), tmp.path().join("xc"));

    let file = tmp.write("repo/a/b/Home.swift", "struct Home {}");
    std::fs::create_dir_all(tmp.path().join("repo/.git")).unwrap();
    assert_eq!(find_project_root(&file), tmp.path().join("repo"));
    assert_eq!(
        find_project_root(&tmp.path().join("repo/a")),
        tmp.path().join("repo")
    );
}

#[test]
fn root_falls_back_to_the_file_directory() {
    // The temporary directory may itself sit inside a repository on some machines; only
    // check the fallback when no ancestor is a root.
    let tmp = TempDir::new("loose");
    let file = tmp.write("loose/Home.swift", "struct Home {}");
    let root = find_project_root(&file);
    let has_marker_above = tmp
        .path()
        .ancestors()
        .any(|d| d.join(".git").exists() || d.join("Package.swift").is_file());
    if !has_marker_above {
        assert_eq!(root, tmp.path().join("loose"));
    }
}

#[test]
fn scan_skips_hidden_and_build_directories() {
    let tmp = TempDir::new("scan");
    tmp.write("A.swift", "");
    tmp.write("Sources/B.swift", "");
    tmp.write(".build/C.swift", "");
    tmp.write("DerivedData/D.swift", "");
    tmp.write("Pods/E.swift", "");
    tmp.write("node_modules/F.swift", "");
    tmp.write("Sources/Assets.xcassets/G.swift", "");
    tmp.write("App.xcodeproj/H.swift", "");
    tmp.write("Sources/fr.lproj/I.swift", "");
    tmp.write("Sources/xcassets/J.swift", "");
    tmp.write("notes.txt", "");
    tmp.write("target/CACHEDIR.TAG", "");
    tmp.write("target/K.swift", "");
    assert_eq!(
        swift_files(tmp.path()),
        ["A.swift", "Sources/B.swift", "Sources/xcassets/J.swift"]
    );
}

#[test]
fn cache_tracks_added_changed_and_removed_files() {
    let tmp = TempDir::new("cache");
    tmp.write("A.swift", "struct A {}");
    tmp.write("B.swift", "struct B {}");
    let mut index = ProjectIndex::new(tmp.path());
    let first = index.refresh();
    assert_eq!(first.added, ["A.swift", "B.swift"]);

    let again = index.refresh();
    assert_eq!(again.unchanged, 2);
    assert!(again.added.is_empty() && again.changed.is_empty());

    tmp.write("A.swift", "struct A { var x = 1 }");
    std::fs::remove_file(tmp.path().join("B.swift")).unwrap();
    tmp.write("C.swift", "struct C {}");
    let third = index.refresh();
    assert_eq!(third.changed, ["A.swift"]);
    assert_eq!(third.removed, ["B.swift"]);
    assert_eq!(third.added, ["C.swift"]);
    assert_eq!(index.lookup("B").count(), 0);
    assert_eq!(index.lookup("C").count(), 1);
}

#[test]
fn in_memory_contents_override_the_disk() {
    let tmp = TempDir::new("memory");
    tmp.write("A.swift", "struct A {}");
    let mut index = ProjectIndex::new(tmp.path());
    index.refresh();
    index.set_file("A.swift", "struct Renamed {}\n#Preview { Renamed() }");
    assert_eq!(index.lookup("Renamed").count(), 1);
    // A refresh keeps the unsaved buffer.
    let report = index.refresh();
    assert_eq!(report.unchanged, 1);
    assert_eq!(index.lookup("Renamed").count(), 1);
    assert_eq!(index.previews().count(), 1);
    index.forget_file("A.swift");
    index.refresh();
    assert_eq!(index.lookup("A").count(), 1);
}

#[test]
fn duplicates_and_entry_points() {
    let tmp = TempDir::new("dups");
    tmp.write(
        "A.swift",
        "import SwiftUI\n@main struct MyApp: App { var body: some Scene { WindowGroup { Text(\"a\") } } }\nstruct Item {}\n",
    );
    tmp.write(
        "B.swift",
        "@main struct Other {}\nstruct Item {}\n#if DEBUG\nstruct Flag {}\n#else\nstruct Flag {}\n#endif\n",
    );
    let mut index = ProjectIndex::new(tmp.path());
    index.refresh();
    let codes: Vec<_> = index
        .diagnostics()
        .into_iter()
        .map(|d| (d.code, d.file, d.range.unwrap().start.line))
        .collect();
    assert_eq!(
        codes,
        [
            ("app.multiple-main", "B.swift".to_owned(), 1),
            ("decl.duplicate", "B.swift".to_owned(), 2)
        ]
    );
    let entries: Vec<_> = index
        .app_entries()
        .map(|(f, e)| (f, e.type_name.as_str(), e.is_app))
        .collect();
    assert_eq!(
        entries,
        [("A.swift", "MyApp", true), ("B.swift", "Other", false)]
    );
    assert!(index.lookup("Flag").all(|s| s.symbol.conditional));
}

#[test]
fn nested_types_extensions_and_views() {
    let tmp = TempDir::new("nested");
    tmp.write(
        "A.swift",
        "struct Order { enum Status { case open } }\nstruct Card {}\nextension Card: View { var body: some View { Text(\"x\") } }\nextension Order.Status: Equatable {}\n",
    );
    let mut index = ProjectIndex::new(tmp.path());
    index.refresh();
    assert_eq!(index.lookup("Order.Status").count(), 1);
    let views: Vec<_> = index
        .view_types()
        .iter()
        .map(|s| s.symbol.name.clone())
        .collect();
    assert_eq!(views, ["Card"]);
    let ext: Vec<_> = index
        .extensions_of("Order.Status")
        .map(|(_, e)| e.conformances.clone())
        .collect();
    assert_eq!(ext, [vec!["Equatable".to_owned()]]);
}

#[test]
fn local_and_unknown_modules() {
    let tmp = TempDir::new("modules");
    tmp.write(
        "Package.swift",
        "// swift-tools-version: 5.9\nimport PackageDescription\nlet package = Package(name: \"App\", targets: [.target(name: \"App\", dependencies: [\"Core\"]), .target(name: \"Core\")])\n",
    );
    tmp.write(
        "Sources/App/Home.swift",
        "import SwiftUI\nimport Core\nimport Kingfisher\nimport SwiftData\nimport MapKit\n@Model final class Note { var title = \"\" }\nstruct Home: View { @Query var notes: [Note]\n var body: some View { Map().mapStyle(.standard) } }\n",
    );
    std::fs::create_dir_all(tmp.path().join("Sources/Core")).unwrap();
    let index = ProjectIndex::open(&tmp.path().join("Sources/App/Home.swift"));
    assert_eq!(index.root(), tmp.path());
    let file = index.file("Sources/App/Home.swift").unwrap();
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
            ("Core", ModuleSupport::Local),
            ("Kingfisher", ModuleSupport::Unknown),
            ("SwiftData", ModuleSupport::Partial),
            ("MapKit", ModuleSupport::Unsupported)
        ]
    );
    let codes: Vec<_> = index.diagnostics().into_iter().map(|d| d.code).collect();
    assert_eq!(
        codes,
        ["import.unknown", "import.partial", "import.unsupported"]
    );
    let stubs: Vec<_> = file
        .facts
        .stub_uses
        .iter()
        .map(|u| u.symbol.as_str())
        .collect();
    assert_eq!(stubs, ["Map", "mapStyle"]);
}

#[test]
fn unreadable_and_non_utf8_files_do_not_stop_the_index() {
    let tmp = TempDir::new("encoding");
    std::fs::write(tmp.path().join("Bad.swift"), b"struct A {}\n// caf\xe9\n").unwrap();
    let mut index = ProjectIndex::new(tmp.path());
    index.refresh();
    assert_eq!(index.lookup("A").count(), 1);
    let diags = index.diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, "file.encoding");
    assert_eq!(diags[0].severity, Severity::Warning);
}

#[test]
fn report_is_deterministic() {
    let tmp = TempDir::new("determinism");
    for i in 0..12 {
        tmp.write(
            &format!("V{i}.swift"),
            &format!("import SwiftUI\nstruct V{i}: View {{ var body: some View {{ Text(\"{i}\") }} }}\n#Preview {{ V{i}() }}\n"),
        );
    }
    let mut a = ProjectIndex::new(tmp.path());
    a.refresh();
    let mut b = ProjectIndex::new(tmp.path());
    b.refresh();
    assert_eq!(a.report(), b.report());
    assert_eq!(a.previews().count(), 12);
}
