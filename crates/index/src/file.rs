//! Per-file facts extracted from the AST: imports, declarations, previews, app entry points and
//! uses of stubbed module symbols.

use std::collections::BTreeSet;

use swiftpeek_syntax::ast::{
    AccessorKind, Attribute, Call, ConditionKind, Decl, DeclKind, ElseBranch, Expr, ExprKind,
    IfStmt, MacroExpansion, Stmt, StmtKind, Type, TypeDecl, TypeDeclKind, TypeKind,
};
use swiftpeek_syntax::ifconfig::active_clause;
use swiftpeek_syntax::visit::{self, Visitor};
use swiftpeek_syntax::{ParsedFile, Range, Span};

use crate::modules::{ModuleSupport, StubKind, module_info};

/// One `import` of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    /// Imported module.
    pub module: String,
    /// Support level ([`ModuleSupport::Local`] is set by the project index).
    pub support: ModuleSupport,
    /// The import declaration.
    pub span: Span,
    /// Its line/column range.
    pub range: Range,
}

/// What a top-level symbol is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SymbolKind {
    /// `struct`.
    Struct,
    /// `class`.
    Class,
    /// `enum`.
    Enum,
    /// `actor`.
    Actor,
    /// `protocol`.
    Protocol,
    /// `typealias`.
    TypeAlias,
    /// Global function.
    Func,
    /// Global variable or constant.
    Var,
}

impl SymbolKind {
    /// Swift keyword.
    #[must_use]
    pub fn keyword(self) -> &'static str {
        match self {
            Self::Struct => "struct",
            Self::Class => "class",
            Self::Enum => "enum",
            Self::Actor => "actor",
            Self::Protocol => "protocol",
            Self::TypeAlias => "typealias",
            Self::Func => "func",
            Self::Var => "var",
        }
    }

    /// `true` for nominal types (`struct`, `class`, `enum`, `actor`, `protocol`).
    #[must_use]
    pub fn is_type(self) -> bool {
        matches!(
            self,
            Self::Struct | Self::Class | Self::Enum | Self::Actor | Self::Protocol
        )
    }
}

/// A declaration visible across the project: a top-level declaration or a type nested in one
/// (named `Outer.Inner`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    /// Qualified name (`TaskItem`, `Order.Status`).
    pub name: String,
    /// Kind.
    pub kind: SymbolKind,
    /// `true` when declared inside an `#if` clause.
    pub conditional: bool,
    /// `true` for a type that conforms to `View` in its declaration.
    pub is_view: bool,
    /// The declaration.
    pub span: Span,
    /// Its line/column range.
    pub range: Range,
}

/// An `extension` of a type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extension {
    /// Extended type (`Foo.Bar`).
    pub extended: String,
    /// Conformances added by the extension.
    pub conformances: Vec<String>,
    /// `true` when it adds a `View` conformance.
    pub adds_view: bool,
    /// The declaration.
    pub span: Span,
    /// Its line/column range.
    pub range: Range,
}

/// Where a preview comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewSource {
    /// A `#Preview` macro.
    Macro,
    /// A child of the `previews` property of a `PreviewProvider` type.
    Provider {
        /// The provider type.
        type_name: String,
        /// Position of the child in the `previews` body (0 when there is a single preview).
        child: usize,
    },
}

/// A `@Previewable` declaration inside a `#Preview` body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewableVar {
    /// Variable name.
    pub name: String,
    /// Property wrapper (`State`, `Binding`, …), when there is one besides `@Previewable`.
    pub wrapper: Option<String>,
    /// The declaration.
    pub span: Span,
}

/// A preview of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    /// Origin.
    pub source: PreviewSource,
    /// Explicit name (`#Preview("Dark")`, `.previewDisplayName("Dark")`).
    pub name: Option<String>,
    /// Name shown in the preview picker: the explicit name, else `Preview` (numbered when a
    /// file has several unnamed previews), else the provider type name.
    pub label: String,
    /// Traits as written (`.sizeThatFitsLayout`, `.landscapeLeft`).
    pub traits: Vec<String>,
    /// `@Previewable` declarations (macro previews only).
    pub previewables: Vec<PreviewableVar>,
    /// The whole macro, or the child expression of a provider.
    pub span: Span,
    /// Its line/column range.
    pub range: Range,
    /// The macro's closure, or the child expression of a provider: what renders.
    pub body: Span,
}

/// An `@main` entry point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    /// Type name.
    pub type_name: String,
    /// `true` when the type conforms to `App` in its declaration.
    pub is_app: bool,
    /// The declaration.
    pub span: Span,
    /// Its line/column range.
    pub range: Range,
}

/// A use of a symbol that the module stub registry knows (first use per symbol and file).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StubUse {
    /// Module that provides the symbol.
    pub module: String,
    /// Symbol name.
    pub symbol: String,
    /// What the stub stands for.
    pub kind: StubKind,
    /// First use.
    pub span: Span,
    /// Its line/column range.
    pub range: Range,
}

/// Everything the index knows about one file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileFacts {
    /// Imports in source order.
    pub imports: Vec<Import>,
    /// Declarations in source order.
    pub symbols: Vec<Symbol>,
    /// Extensions in source order.
    pub extensions: Vec<Extension>,
    /// Previews in source order.
    pub previews: Vec<Preview>,
    /// `@main` types.
    pub entries: Vec<AppEntry>,
    /// Uses of stubbed symbols of the imported modules, sorted by symbol.
    pub stub_uses: Vec<StubUse>,
}

/// Extracts the facts of a parsed file.
#[must_use]
pub fn extract(parsed: &ParsedFile) -> FileFacts {
    let mut cx = Extractor {
        parsed,
        facts: FileFacts::default(),
    };
    cx.items(&parsed.ast.items, false);
    cx.number_unnamed_previews();
    cx.facts.stub_uses = stub_uses(parsed, &cx.facts);
    cx.facts
}

struct Extractor<'p> {
    parsed: &'p ParsedFile,
    facts: FileFacts,
}

impl Extractor<'_> {
    fn range(&self, span: Span) -> Range {
        self.parsed.range(span)
    }

    fn items(&mut self, items: &[Stmt], conditional: bool) {
        for stmt in items {
            match &stmt.kind {
                StmtKind::Decl(decl) => self.decl(decl, conditional),
                StmtKind::IfConfig(config) => {
                    for clause in &config.clauses {
                        self.items(&clause.items, true);
                    }
                }
                StmtKind::Expr(Expr {
                    kind: ExprKind::Macro(m),
                    span,
                }) => self.macro_expansion(m, *span),
                _ => {}
            }
        }
    }

    fn decl(&mut self, decl: &Decl, conditional: bool) {
        let span = decl.span;
        match &decl.kind {
            DeclKind::Import(import) => {
                if let Some(module) = import.module() {
                    self.facts.imports.push(Import {
                        module: module.to_owned(),
                        support: module_info(module).support,
                        span,
                        range: self.range(span),
                    });
                }
            }
            DeclKind::Type(t) => self.type_decl(decl, t, "", conditional),
            DeclKind::TypeAlias(t) => self.symbol(
                &t.name.name,
                SymbolKind::TypeAlias,
                conditional,
                false,
                span,
            ),
            DeclKind::Func(f) => {
                self.symbol(&f.name.name, SymbolKind::Func, conditional, false, span)
            }
            DeclKind::Var(v) => {
                for b in &v.bindings {
                    if let Some(name) = b.pattern.binding_name() {
                        self.symbol(name, SymbolKind::Var, conditional, false, span);
                    }
                }
            }
            DeclKind::Macro(m) => self.macro_expansion(m, span),
            DeclKind::IfConfig(config) => {
                for clause in &config.clauses {
                    for d in &clause.items {
                        self.decl(d, true);
                    }
                }
            }
            _ => {}
        }
    }

    fn symbol(
        &mut self,
        name: &str,
        kind: SymbolKind,
        conditional: bool,
        is_view: bool,
        span: Span,
    ) {
        self.facts.symbols.push(Symbol {
            name: name.to_owned(),
            kind,
            conditional,
            is_view,
            span,
            range: self.range(span),
        });
    }

    fn type_decl(&mut self, decl: &Decl, t: &TypeDecl, outer: &str, conditional: bool) {
        let span = decl.span;
        let qualified = if outer.is_empty() {
            t.name.name.clone()
        } else {
            format!("{outer}.{}", t.name.name)
        };
        let kind = match t.kind {
            TypeDeclKind::Struct => SymbolKind::Struct,
            TypeDeclKind::Class => SymbolKind::Class,
            TypeDeclKind::Enum => SymbolKind::Enum,
            TypeDeclKind::Actor => SymbolKind::Actor,
            TypeDeclKind::Protocol => SymbolKind::Protocol,
            TypeDeclKind::Extension => {
                let conformances: Vec<String> =
                    t.inherits.iter().filter_map(Type::dotted_name).collect();
                self.facts.extensions.push(Extension {
                    adds_view: t.inherits_from("View"),
                    extended: qualified.clone(),
                    conformances,
                    span,
                    range: self.range(span),
                });
                self.nested(t, &qualified, conditional);
                return;
            }
        };
        self.symbol(&qualified, kind, conditional, t.inherits_from("View"), span);
        if decl.has_attr("main") {
            self.facts.entries.push(AppEntry {
                type_name: qualified.clone(),
                is_app: t.inherits_from("App"),
                span,
                range: self.range(span),
            });
        }
        if t.inherits_from("PreviewProvider") {
            self.provider(t, &qualified);
        }
        self.nested(t, &qualified, conditional);
    }

    fn nested(&mut self, t: &TypeDecl, qualified: &str, conditional: bool) {
        for member in &t.members {
            match &member.kind {
                DeclKind::Type(inner) if inner.kind != TypeDeclKind::Extension => {
                    self.type_decl(member, inner, qualified, conditional);
                }
                DeclKind::IfConfig(config) => {
                    for clause in &config.clauses {
                        for d in &clause.items {
                            if let DeclKind::Type(inner) = &d.kind {
                                self.type_decl(d, inner, qualified, true);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    // -- previews ---------------------------------------------------------------------------

    fn macro_expansion(&mut self, m: &MacroExpansion, span: Span) {
        if m.name.name != "Preview" {
            return;
        }
        let mut name = None;
        let mut traits = Vec::new();
        let mut in_traits = false;
        for arg in &m.args {
            match arg.label.as_ref().map(|l| l.name.as_str()) {
                Some("traits") => {
                    in_traits = true;
                    traits.push(self.parsed.text(arg.value.span).trim().to_owned());
                }
                Some(_) => in_traits = false,
                None if in_traits => {
                    traits.push(self.parsed.text(arg.value.span).trim().to_owned())
                }
                None => {
                    if name.is_none() {
                        name = arg.value.as_plain_string();
                    }
                }
            }
        }
        let closure = m.trailing.first().map(|t| &t.closure);
        let previewables = closure
            .map(|c| {
                c.body
                    .iter()
                    .filter_map(|s| match &s.kind {
                        StmtKind::Decl(d) if d.has_attr("Previewable") => Some(d),
                        _ => None,
                    })
                    .flat_map(|d| previewable_vars(d))
                    .collect()
            })
            .unwrap_or_default();
        self.facts.previews.push(Preview {
            source: PreviewSource::Macro,
            label: name.clone().unwrap_or_default(),
            name,
            traits,
            previewables,
            span,
            range: self.range(span),
            body: closure.map_or(span, |c| c.span),
        });
    }

    fn provider(&mut self, t: &TypeDecl, type_name: &str) {
        let Some(body) = t.members.iter().find_map(previews_body) else {
            return;
        };
        let children = provider_previews(body);
        let base_label = type_name
            .strip_suffix("_Previews")
            .unwrap_or(type_name)
            .to_owned();
        let many = children.len() > 1;
        for (i, (span, child)) in children.into_iter().enumerate() {
            let name = child.and_then(display_name);
            let label = name.clone().unwrap_or_else(|| {
                if many {
                    format!("{base_label} {}", i + 1)
                } else {
                    base_label.clone()
                }
            });
            self.facts.previews.push(Preview {
                source: PreviewSource::Provider {
                    type_name: type_name.to_owned(),
                    child: i,
                },
                name,
                label,
                traits: Vec::new(),
                previewables: Vec::new(),
                span,
                range: self.range(span),
                body: span,
            });
        }
    }

    /// Labels unnamed macro previews `Preview`, or `Preview 1`, `Preview 2`… when a file has
    /// several of them.
    fn number_unnamed_previews(&mut self) {
        let unnamed = self
            .facts
            .previews
            .iter()
            .filter(|p| p.source == PreviewSource::Macro && p.name.is_none())
            .count();
        let mut n = 0;
        for p in &mut self.facts.previews {
            if p.source == PreviewSource::Macro && p.name.is_none() {
                n += 1;
                p.label = if unnamed > 1 {
                    format!("Preview {n}")
                } else {
                    "Preview".to_owned()
                };
            }
        }
    }
}

fn previewable_vars(d: &Decl) -> Vec<PreviewableVar> {
    let wrapper = d
        .attrs
        .iter()
        .map(|a: &Attribute| {
            a.name
                .name
                .rsplit('.')
                .next()
                .unwrap_or_default()
                .to_owned()
        })
        .find(|n| n != "Previewable");
    match &d.kind {
        DeclKind::Var(v) => v
            .bindings
            .iter()
            .filter_map(|b| b.pattern.binding_name())
            .map(|name| PreviewableVar {
                name: name.to_owned(),
                wrapper: wrapper.clone(),
                span: d.span,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The body statements of a `static var previews` member.
fn previews_body(member: &Decl) -> Option<&[Stmt]> {
    let DeclKind::Var(v) = &member.kind else {
        return None;
    };
    if !member.has_modifier("static") && !member.has_modifier("class") {
        return None;
    }
    let binding = v
        .bindings
        .iter()
        .find(|b| b.pattern.binding_name() == Some("previews"))?;
    binding
        .accessors
        .iter()
        .find(|a| a.kind == AccessorKind::Get)
        .and_then(|a| a.body.as_ref())
        .map(|b| b.stmts.as_slice())
}

/// The previews of a `previews` body, as Xcode lists them: one per view statement, and one per
/// child of a `Group { … }`. `if #available` and `#if` stand for their active branch; any
/// other control flow is a single preview.
fn provider_previews(body: &[Stmt]) -> Vec<(Span, Option<&Expr>)> {
    fn collect<'a>(stmts: &'a [Stmt], groups: bool, out: &mut Vec<(Span, Option<&'a Expr>)>) {
        for s in stmts {
            match &s.kind {
                StmtKind::Expr(e) | StmtKind::Return(Some(e)) => {
                    let before = out.len();
                    if groups && let Some(children) = group_body(e) {
                        collect(children, false, out);
                    }
                    if out.len() == before {
                        out.push((e.span, Some(e)));
                    }
                }
                StmtKind::IfConfig(c) => {
                    let active = active_clause(c.clauses.iter().map(|c| c.condition.as_deref()));
                    if let Some(clause) = active.and_then(|i| c.clauses.get(i)) {
                        collect(&clause.items, groups, out);
                    }
                }
                StmtKind::If(i) => match available_branch(i) {
                    Some(branch) => collect(branch, groups, out),
                    None => out.push((s.span, None)),
                },
                StmtKind::Switch(_) | StmtKind::For(_) => out.push((s.span, None)),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    collect(body, true, &mut out);
    out
}

/// The branch an `if` with only availability conditions takes: every `#available` holds.
fn available_branch(i: &IfStmt) -> Option<&[Stmt]> {
    let mut holds = true;
    for c in &i.conditions {
        match &c.kind {
            ConditionKind::Availability { unavailable, .. } => holds &= !unavailable,
            _ => return None,
        }
    }
    if holds {
        return Some(&i.then.stmts);
    }
    match &i.else_branch {
        Some(ElseBranch::Block(b)) => Some(&b.stmts),
        Some(ElseBranch::If(next)) => available_branch(next),
        None => Some(&[]),
    }
}

/// The base call of a modifier chain: `Group { … }.padding()` → the `Group { … }` call.
fn base_call(expr: &Expr) -> Option<&Call> {
    let mut e = expr;
    loop {
        match &e.kind {
            ExprKind::Call(call) => match &call.callee.kind {
                ExprKind::Member { base, .. } => e = base,
                _ => return Some(call),
            },
            ExprKind::Member { base, .. } => e = base,
            _ => return None,
        }
    }
}

/// The body of a `Group { … }` (possibly with modifiers).
fn group_body(expr: &Expr) -> Option<&[Stmt]> {
    let call = base_call(expr)?;
    if call.callee.as_ident() != Some("Group") {
        return None;
    }
    Some(&call.trailing.first()?.closure.body)
}

/// The argument of `.previewDisplayName("…")` anywhere in a modifier chain.
fn display_name(expr: &Expr) -> Option<String> {
    let mut e = expr;
    loop {
        match &e.kind {
            ExprKind::Call(call) => match &call.callee.kind {
                ExprKind::Member { base, name } => {
                    if name.name == "previewDisplayName" {
                        return call.args.first().and_then(|a| a.value.as_plain_string());
                    }
                    e = base;
                }
                _ => return None,
            },
            ExprKind::Member { base, .. } => e = base,
            _ => return None,
        }
    }
}

// -- stub uses ----------------------------------------------------------------------------------

/// Collects every name a file references: identifiers, type names and attribute names, plus
/// member names (flagged `true`, they can only match stubbed modifiers).
#[derive(Default)]
struct Names(Vec<(String, Span, bool)>);

impl Visitor for Names {
    fn visit_expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Ident(name) => self.0.push((name.clone(), e.span, false)),
            ExprKind::Member { name, .. } => self.0.push((name.name.clone(), name.span, true)),
            _ => {}
        }
        visit::walk_expr(self, e);
    }
    fn visit_type(&mut self, t: &Type) {
        if let TypeKind::Named(components) = &t.kind
            && let Some(first) = components.first()
        {
            self.0
                .push((first.name.name.clone(), first.name.span, false));
        }
        visit::walk_type(self, t);
    }
    fn visit_attribute(&mut self, a: &Attribute) {
        self.0.push((a.name.name.clone(), a.name.span, false));
        // Attribute arguments are expressions (`@Query(sort: \.date)`), visit them too.
        for arg in a.args.iter().flatten() {
            self.visit_expr(&arg.value);
        }
    }
}

fn stub_uses(parsed: &ParsedFile, facts: &FileFacts) -> Vec<StubUse> {
    let stubbed: Vec<&str> = facts
        .imports
        .iter()
        .filter(|i| {
            matches!(
                i.support,
                ModuleSupport::Unsupported | ModuleSupport::Partial
            )
        })
        .map(|i| i.module.as_str())
        .collect();
    if stubbed.is_empty() {
        return Vec::new();
    }
    // A name declared in this file shadows the stub.
    let declared: BTreeSet<&str> = facts.symbols.iter().map(|s| s.name.as_str()).collect();
    let mut names = Names::default();
    visit::walk_file(&mut names, &parsed.ast);
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (name, span, is_member) in names.0 {
        if declared.contains(name.as_str()) || seen.contains(&name) {
            continue;
        }
        let found = stubbed.iter().find_map(|module| {
            module_info(module)
                .stubs
                .iter()
                .find(|s| s.name == name && (s.kind == StubKind::Modifier) == is_member)
                .map(|s| (*module, *s))
        });
        if let Some((module, stub)) = found {
            seen.insert(name.clone());
            out.push(StubUse {
                module: module.to_owned(),
                symbol: name,
                kind: stub.kind,
                span,
                range: parsed.range(span),
            });
        }
    }
    out.sort_by(|a, b| a.symbol.cmp(&b.symbol));
    out
}
