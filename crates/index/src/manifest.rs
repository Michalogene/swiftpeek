//! A reader for SwiftPM manifests (`Package.swift`) over the typed AST (Stage 14b, ADR-0026).
//!
//! The manifest is Swift code; SwiftPeek does not run it. Every target declaration anywhere in
//! the file is collected — `.target(name:…)`, `.executableTarget`, `.testTarget`, `.macro`,
//! `.plugin`, `.binaryTarget`, `.systemLibrary`, also as `Target.target(…)` — so targets kept
//! in variables or appended later (`package.targets += […]`) are found too. Arguments are read
//! when they are literals (`name: "App"`, `path: "Sources/App"`, `exclude: ["README.md"]`,
//! `resources: [.process("Resources")]`); anything computed is ignored.

use std::path::{Path, PathBuf};

use swiftpeek_syntax::ast::{Arg, Call, Expr, ExprKind};
use swiftpeek_syntax::visit::{self, Visitor};

/// Largest manifest read.
pub(crate) const MAX_MANIFEST_BYTES: u64 = 1 << 20;

/// What a target builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetKind {
    /// An app (Xcode application target, SwiftPM `executableTarget`).
    App,
    /// A library / framework module.
    Library,
    /// An app extension (widgets, …).
    Extension,
    /// Tests (unit or UI).
    Test,
    /// Macros, plugins, binary and system targets, aggregate targets: no previewable sources.
    Other,
}

impl TargetKind {
    /// Lower-case name for reports.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Library => "library",
            Self::Extension => "extension",
            Self::Test => "test",
            Self::Other => "other",
        }
    }
}

/// A target dependency as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Dep {
    /// `"Core"` or `.byName(name: "Core")`: a target of this package or a product of a dependency.
    ByName(String),
    /// `.target(name: "Core")`.
    Target(String),
    /// `.product(name: "DesignSystem", package: "design-system")`.
    Product { name: String, package: String },
}

/// A resource rule (`.process`, `.copy`, `.embedInCode`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResourceRule {
    /// Path relative to the target directory.
    pub(crate) path: String,
}

/// A target of a manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackageTarget {
    pub(crate) name: String,
    pub(crate) kind: TargetKind,
    /// `path:` (relative to the package).
    pub(crate) path: Option<String>,
    /// `exclude:` (relative to the target directory).
    pub(crate) exclude: Vec<String>,
    /// `sources:` (relative to the target directory); `None`: every file.
    pub(crate) sources: Option<Vec<String>>,
    pub(crate) resources: Vec<ResourceRule>,
    pub(crate) deps: Vec<Dep>,
}

/// A product (`.library`, `.executable`, `.iOSApplication`…) and its targets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Product {
    pub(crate) name: String,
    pub(crate) targets: Vec<String>,
}

/// A read manifest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Manifest {
    /// `Package(name:)`.
    pub(crate) name: Option<String>,
    pub(crate) targets: Vec<PackageTarget>,
    pub(crate) products: Vec<Product>,
    /// `.package(path:)` dependencies (relative to the package).
    pub(crate) local_packages: Vec<String>,
    /// `products:` is not a plain array (`XcodeSupport.products + […]`): some products have
    /// no readable declaration.
    pub(crate) computed_products: bool,
}

/// Reads the manifest text `source` (parsed on a thread with the front-end stack).
pub(crate) fn read(source: &str) -> Manifest {
    let parsed = crate::project::in_parallel(&[source], |s| swiftpeek_syntax::parse_file(s));
    let mut m = Collector::default();
    if let Some(Some(p)) = parsed.first() {
        visit::walk_file(&mut m, &p.ast);
    }
    m.0
}

/// The default directory of a target without `path:` (SwiftPM's search order).
pub(crate) fn default_target_dir(
    package: &Path,
    target: &PackageTarget,
    single: bool,
) -> Option<PathBuf> {
    let roots: &[&str] = match target.kind {
        TargetKind::Test => &["Tests", "Sources", "Source", "src", "srcs"],
        TargetKind::Other => &["Plugins", "Sources", "Source", "src", "srcs"],
        _ => &["Sources", "Source", "src", "srcs"],
    };
    for r in roots {
        let dir = package.join(r).join(&target.name);
        if dir.is_dir() {
            return Some(dir);
        }
    }
    // A package with a single regular target may keep its sources directly in `Sources/`.
    (single && package.join("Sources").is_dir()).then(|| package.join("Sources"))
}

#[derive(Default)]
struct Collector(Manifest);

fn callee_name(call: &Call) -> Option<&str> {
    match &call.callee.kind {
        ExprKind::ImplicitMember(name) => Some(name.as_str()),
        ExprKind::Member { base, name } => match &base.kind {
            ExprKind::Ident(t)
                if matches!(t.as_str(), "Target" | "Product" | "Package" | "Resource") =>
            {
                Some(name.as_str())
            }
            _ => None,
        },
        ExprKind::Ident(name) if name == "Package" => Some("Package"),
        _ => None,
    }
}

fn arg<'a>(args: &'a [Arg], label: &str) -> Option<&'a Expr> {
    args.iter()
        .find(|a| a.label.as_ref().is_some_and(|l| l.as_str() == label))
        .map(|a| &a.value)
}

fn string(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Str(s) => s.as_plain(),
        _ => None,
    }
}

fn strings(e: &Expr) -> Vec<String> {
    match &e.kind {
        ExprKind::Array(items) => items.iter().filter_map(string).collect(),
        _ => Vec::new(),
    }
}

fn first_unlabelled(args: &[Arg]) -> Option<&Expr> {
    args.iter().find(|a| a.label.is_none()).map(|a| &a.value)
}

fn dep(e: &Expr) -> Option<Dep> {
    if let Some(s) = string(e) {
        return Some(Dep::ByName(s));
    }
    let ExprKind::Call(call) = &e.kind else {
        return None;
    };
    let name = arg(&call.args, "name").and_then(string);
    match callee_name(call)? {
        "target" => name.map(Dep::Target),
        "byName" => name.map(Dep::ByName),
        "product" => Some(Dep::Product {
            name: name?,
            package: arg(&call.args, "package")
                .and_then(string)
                .unwrap_or_default(),
        }),
        _ => None,
    }
}

fn resource(e: &Expr) -> Option<ResourceRule> {
    let ExprKind::Call(call) = &e.kind else {
        return None;
    };
    match callee_name(call)? {
        "process" | "copy" | "embedInCode" => Some(ResourceRule {
            path: first_unlabelled(&call.args).and_then(string)?,
        }),
        _ => None,
    }
}

impl Visitor for Collector {
    fn visit_expr(&mut self, e: &Expr) {
        let ExprKind::Call(call) = &e.kind else {
            visit::walk_expr(self, e);
            return;
        };
        let kind = match callee_name(call) {
            Some("target") => Some(TargetKind::Library),
            Some("executableTarget") => Some(TargetKind::App),
            Some("testTarget") => Some(TargetKind::Test),
            Some("macro" | "plugin" | "binaryTarget" | "systemLibrary") => Some(TargetKind::Other),
            _ => None,
        };
        if let Some(kind) = kind
            && let Some(name) = arg(&call.args, "name").and_then(string)
        {
            let target = PackageTarget {
                name,
                kind,
                path: arg(&call.args, "path").and_then(string),
                exclude: arg(&call.args, "exclude").map(strings).unwrap_or_default(),
                sources: arg(&call.args, "sources").map(strings),
                resources: match arg(&call.args, "resources").map(|e| &e.kind) {
                    Some(ExprKind::Array(items)) => items.iter().filter_map(resource).collect(),
                    _ => Vec::new(),
                },
                deps: match arg(&call.args, "dependencies").map(|e| &e.kind) {
                    Some(ExprKind::Array(items)) => items.iter().filter_map(dep).collect(),
                    _ => Vec::new(),
                },
            };
            if !self.0.targets.iter().any(|t| t.name == target.name) {
                self.0.targets.push(target);
            }
            // A target declaration holds no other declaration.
            return;
        }
        match callee_name(call) {
            Some("Package") => {
                if self.0.name.is_none() {
                    self.0.name = arg(&call.args, "name").and_then(string);
                    self.0.computed_products = arg(&call.args, "products")
                        .is_some_and(|e| !matches!(e.kind, ExprKind::Array(_)));
                }
            }
            Some("library" | "executable" | "iOSApplication" | "plugin" | "macro") => {
                if let (Some(name), Some(targets)) = (
                    arg(&call.args, "name").and_then(string),
                    arg(&call.args, "targets").map(strings),
                ) {
                    self.0.products.push(Product { name, targets });
                }
            }
            Some("package") => {
                if let Some(path) = arg(&call.args, "path").and_then(string)
                    && !self.0.local_packages.contains(&path)
                {
                    self.0.local_packages.push(path);
                }
            }
            _ => {}
        }
        visit::walk_expr(self, e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_targets_products_and_local_packages() {
        let m = read(
            r#"// swift-tools-version:5.9
import PackageDescription

let core: Target = .target(name: "Core", path: "Shared/Core", exclude: ["README.md"])

let package = Package(
    name: "Shop",
    products: [
        .library(name: "ShopUI", targets: ["ShopUI"]),
        .iOSApplication(name: "Shop", targets: ["App"]),
    ],
    dependencies: [
        .package(path: "../DesignSystem"),
        .package(url: "https://example.com/x.git", from: "1.0.0"),
    ],
    targets: [
        .executableTarget(name: "App", dependencies: ["ShopUI", .product(name: "DS", package: "DesignSystem")]),
        .target(
            name: "ShopUI",
            dependencies: [.target(name: "Core"), .byName(name: "Missing")],
            resources: [.process("Resources"), .copy("Data/seed.json")]
        ),
        core,
        .testTarget(name: "ShopUITests", dependencies: ["ShopUI"]),
    ]
)
package.targets += [Target.macro(name: "Macros", dependencies: [])]
"#,
        );
        assert_eq!(m.name.as_deref(), Some("Shop"));
        let names: Vec<(&str, TargetKind)> = m
            .targets
            .iter()
            .map(|t| (t.name.as_str(), t.kind))
            .collect();
        assert_eq!(
            names,
            [
                ("Core", TargetKind::Library),
                ("App", TargetKind::App),
                ("ShopUI", TargetKind::Library),
                ("ShopUITests", TargetKind::Test),
                ("Macros", TargetKind::Other),
            ]
        );
        let core = &m.targets[0];
        assert_eq!(core.path.as_deref(), Some("Shared/Core"));
        assert_eq!(core.exclude, ["README.md"]);
        let app = &m.targets[1];
        assert_eq!(
            app.deps,
            [
                Dep::ByName("ShopUI".into()),
                Dep::Product {
                    name: "DS".into(),
                    package: "DesignSystem".into()
                }
            ]
        );
        let ui = &m.targets[2];
        assert_eq!(
            ui.deps,
            [Dep::Target("Core".into()), Dep::ByName("Missing".into())]
        );
        let res: Vec<&str> = ui.resources.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(res, ["Resources", "Data/seed.json"]);
        assert_eq!(m.products.len(), 2);
        assert_eq!(m.products[1].targets, ["App"]);
        assert_eq!(m.local_packages, ["../DesignSystem"]);
    }

    #[test]
    fn broken_manifests_never_panic() {
        for text in [
            "",
            "let package = Package(",
            ".target(name:)",
            ".target(name: 1, path: [])",
            "Package(targets: [.target(name: \"A\", dependencies: [.product(name: \"x\")])])",
            "\u{0}\u{ff}{{{{",
        ] {
            let _ = read(text);
        }
    }
}
