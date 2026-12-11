//! Parses every `.swift` file under `fixtures/` and snapshots its CST summary and its AST.
//!
//! Gates: every fixture parses with no `ERROR` / `MISSING` node and lowers with no `Error` or
//! `Unsupported` AST node and no diagnostic, except the files listed in [`EXPECTED_BROKEN`],
//! which are broken on purpose.

// Integration-test helpers may panic: a panic is a test failure here, not an engine crash.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};

use swiftpeek_syntax::ast::{Decl, DeclKind, Expr, ExprKind, Pattern, PatternKind, Stmt, StmtKind};
use swiftpeek_syntax::ast::{Type, TypeKind};
use swiftpeek_syntax::visit::{self, Visitor};

/// Counts `Error` and `Unsupported` nodes of every AST category.
#[derive(Default)]
struct BadNodes(Vec<String>);

impl Visitor for BadNodes {
    fn visit_attribute(&mut self, a: &swiftpeek_syntax::ast::Attribute) {
        // Attribute arguments such as `iOS 17` or `*` are verbatim by design.
        for arg in a.args.iter().flatten() {
            if !matches!(arg.value.kind, ExprKind::Unsupported(_)) {
                self.visit_expr(&arg.value);
            }
        }
    }
    fn visit_decl(&mut self, d: &Decl) {
        if matches!(d.kind, DeclKind::Error | DeclKind::Unsupported(_)) {
            self.0.push(format!("decl {:?}", d.span));
        }
        visit::walk_decl(self, d);
    }
    fn visit_stmt(&mut self, s: &Stmt) {
        if matches!(s.kind, StmtKind::Error) {
            self.0.push(format!("stmt {:?}", s.span));
        }
        visit::walk_stmt(self, s);
    }
    fn visit_expr(&mut self, e: &Expr) {
        if matches!(e.kind, ExprKind::Error | ExprKind::Unsupported(_)) {
            self.0.push(format!("expr {:?} {:?}", e.kind, e.span));
        }
        visit::walk_expr(self, e);
    }
    fn visit_pattern(&mut self, p: &Pattern) {
        if matches!(p.kind, PatternKind::Error) {
            self.0.push(format!("pattern {:?}", p.span));
        }
        visit::walk_pattern(self, p);
    }
    fn visit_type(&mut self, t: &Type) {
        if matches!(t.kind, TypeKind::Error) {
            self.0.push(format!("type {:?}", t.span));
        }
        visit::walk_type(self, t);
    }
}

/// Fixtures that contain syntax errors by design (relative to `fixtures/`, `/` separators).
const EXPECTED_BROKEN: &[&str] = &["corpus/18_half_typed/HalfTypedView.swift"];

fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn swift_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            swift_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "swift") {
            out.push(path);
        }
    }
}

#[test]
fn every_fixture_parses_as_expected() {
    let root = fixtures_root();
    let mut files = Vec::new();
    swift_files(&root, &mut files);
    assert!(
        files.len() >= 40,
        "expected the fixture corpus, found {} files",
        files.len()
    );

    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_omit_expression(true);
    let _guard = settings.bind_to_scope();

    for path in files {
        let rel = path
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        // Normalize line endings so a CRLF checkout snapshots identically.
        let source = std::fs::read_to_string(&path)
            .unwrap()
            .replace("\r\n", "\n");
        let summary = swiftpeek_syntax::parse(&source);

        let broken_by_design = EXPECTED_BROKEN.contains(&rel.as_str());
        assert_eq!(!summary.is_clean(), broken_by_design, "{rel}:\n{summary}");

        let name = rel.trim_end_matches(".swift").replace('/', "__");
        insta::assert_snapshot!(name.clone(), summary.to_string());

        let parsed = swiftpeek_syntax::parse_file(&source);
        let mut bad = BadNodes::default();
        visit::walk_file(&mut bad, &parsed.ast);
        if !broken_by_design {
            assert!(
                parsed.diagnostics.is_empty() && bad.0.is_empty(),
                "{rel}: {:?}\n{:?}",
                parsed.diagnostics,
                bad.0
            );
        }
        let mut ast_snapshot = String::new();
        for d in &parsed.diagnostics {
            ast_snapshot.push_str(&format!("// {d}\n"));
        }
        ast_snapshot.push_str(&parsed.dump_ast());
        insta::assert_snapshot!(format!("ast__{name}"), ast_snapshot);
    }
}
