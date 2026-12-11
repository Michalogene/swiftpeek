//! The program: every file of a project and the declarations the interpreter needs (types with
//! their members merged from extensions, global functions and variables), with `#if` clauses
//! resolved. AST pieces are cloned once into `Rc`s so that values (closures, bound methods)
//! never borrow the syntax tree.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use swiftpeek_api::{ParamSpec, Ty};
use swiftpeek_index::ProjectIndex;
use swiftpeek_syntax::ast::{self, Decl, DeclKind, Stmt, StmtKind, TypeDeclKind};
use swiftpeek_syntax::{ParsedFile, Span, parse_file};

use crate::ifconfig::active_clause;
use crate::value::Str;

/// Index of a file in [`Program::files`].
pub type FileId = u32;

/// A file of the program.
#[derive(Debug)]
pub struct SourceUnit {
    /// File key (path relative to the project root, `/` separators).
    pub key: String,
    /// The parsed file.
    pub parsed: Arc<ParsedFile>,
    /// Imported modules.
    pub imports: Vec<String>,
}

/// SwiftUI property wrappers the interpreter knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrapper {
    /// `@State`.
    State,
    /// `@Binding`.
    Binding,
    /// `@StateObject`.
    StateObject,
    /// `@ObservedObject`.
    ObservedObject,
    /// `@EnvironmentObject`.
    EnvironmentObject,
    /// `@Environment`.
    Environment,
    /// `@FocusState`.
    FocusState,
    /// `@AppStorage`.
    AppStorage,
    /// `@SceneStorage`.
    SceneStorage,
    /// `@Published`.
    Published,
    /// `@Bindable`.
    Bindable,
    /// `@Namespace`.
    Namespace,
    /// `@GestureState`.
    GestureState,
    /// `@ScaledMetric`.
    ScaledMetric,
    /// `@Query` (SwiftData, stubbed).
    Query,
}

impl Wrapper {
    pub(crate) fn from_attr(name: &str) -> Option<Self> {
        Some(match name.rsplit('.').next().unwrap_or(name) {
            "State" => Self::State,
            "Binding" => Self::Binding,
            "StateObject" => Self::StateObject,
            "ObservedObject" => Self::ObservedObject,
            "EnvironmentObject" => Self::EnvironmentObject,
            "Environment" => Self::Environment,
            "FocusState" | "AccessibilityFocusState" => Self::FocusState,
            "AppStorage" => Self::AppStorage,
            "SceneStorage" => Self::SceneStorage,
            "Published" => Self::Published,
            "Bindable" => Self::Bindable,
            "Namespace" => Self::Namespace,
            "GestureState" => Self::GestureState,
            "ScaledMetric" => Self::ScaledMetric,
            "Query" => Self::Query,
            _ => return None,
        })
    }

    /// `true` when the storage is a binding cell that reads and writes go through.
    #[must_use]
    pub fn is_cell(self) -> bool {
        matches!(
            self,
            Self::State
                | Self::Binding
                | Self::FocusState
                | Self::AppStorage
                | Self::SceneStorage
                | Self::GestureState
        )
    }

    /// `true` when the memberwise initializer does not take the property.
    #[must_use]
    pub fn outside_memberwise(self) -> bool {
        matches!(
            self,
            Self::Environment
                | Self::EnvironmentObject
                | Self::FocusState
                | Self::Namespace
                | Self::GestureState
                | Self::Query
                | Self::ScaledMetric
        )
    }
}

/// A stored instance property.
#[derive(Debug)]
pub struct StoredProp {
    /// Name.
    pub name: Str,
    /// `let`.
    pub is_let: bool,
    /// Declared type.
    pub ty: Option<Ty>,
    /// Initial value.
    pub init: Option<Rc<ast::Expr>>,
    /// Property wrapper.
    pub wrapper: Option<Wrapper>,
    /// The wrapper attribute (`@Environment(\.dismiss)`, `@AppStorage("key")`).
    pub wrapper_attr: Option<Rc<ast::Attribute>>,
    /// The binding when it has `willSet` / `didSet` observers.
    pub observers: Option<Rc<ast::VarBinding>>,
    /// `@ViewBuilder var content: Content`: the memberwise initializer takes a builder
    /// closure.
    pub builder: bool,
    /// Other attributes, which may name a project property wrapper (`@Clamped`; not applied
    /// yet, ADR-0007).
    pub other_attrs: Vec<Str>,
    /// Declaring type.
    pub owner: Str,
    /// File.
    pub file: FileId,
    /// Declaration span.
    pub span: Span,
}

/// A function or method.
#[derive(Debug)]
pub struct FuncDef {
    /// Name.
    pub name: Str,
    /// Syntax.
    pub decl: Rc<ast::FuncDecl>,
    /// Signature.
    pub params: Vec<ParamSpec>,
    /// Result type.
    pub result: Option<Ty>,
    /// Declaring type (`None` for global and local functions).
    pub owner: Option<Str>,
    /// `static` / `class`.
    pub is_static: bool,
    /// `mutating`.
    pub is_mutating: bool,
    /// `@ViewBuilder` body.
    pub builder: bool,
    /// File.
    pub file: FileId,
    /// Declaration span.
    pub span: Span,
}

/// An initializer.
#[derive(Debug)]
pub struct InitDef {
    /// Syntax.
    pub decl: Rc<ast::InitDecl>,
    /// Signature.
    pub params: Vec<ParamSpec>,
    /// Declaring type.
    pub owner: Str,
    /// File.
    pub file: FileId,
    /// Declaration span.
    pub span: Span,
}

/// A computed property (instance or static).
#[derive(Debug)]
pub struct ComputedDef {
    /// Name.
    pub name: Str,
    /// Syntax (accessors).
    pub binding: Rc<ast::VarBinding>,
    /// Declared type.
    pub ty: Option<Ty>,
    /// Declaring type.
    pub owner: Str,
    /// `static`.
    pub is_static: bool,
    /// Result-builder getter (`body` of a view, `@ViewBuilder var`).
    pub builder: bool,
    /// File.
    pub file: FileId,
}

/// A static stored property (lazily initialized).
#[derive(Debug)]
pub struct StaticVarDef {
    /// Name.
    pub name: Str,
    /// Initial value.
    pub init: Option<Rc<ast::Expr>>,
    /// Declared type.
    pub ty: Option<Ty>,
    /// Declaring type.
    pub owner: Str,
    /// File.
    pub file: FileId,
    /// Declaration span.
    pub span: Span,
}

/// A subscript.
#[derive(Debug)]
pub struct SubscriptDef {
    /// Syntax.
    pub decl: Rc<ast::SubscriptDecl>,
    /// Signature.
    pub params: Vec<ParamSpec>,
    /// Declaring type.
    pub owner: Str,
    /// File.
    pub file: FileId,
}

/// An enum case.
#[derive(Debug)]
pub struct CaseDef {
    /// Name.
    pub name: Str,
    /// Associated values.
    pub params: Option<Vec<ParamSpec>>,
    /// Explicit raw value.
    pub raw: Option<Rc<ast::Expr>>,
    /// File.
    pub file: FileId,
}

/// A member other than a stored instance property.
#[derive(Debug, Clone)]
pub enum Member {
    /// Computed property.
    Computed(Rc<ComputedDef>),
    /// Method.
    Method(Rc<FuncDef>),
    /// Subscript.
    Subscript(Rc<SubscriptDef>),
    /// Static stored property.
    StaticVar(Rc<StaticVarDef>),
}

/// A global variable (lazily initialized, like Swift globals).
#[derive(Debug)]
pub struct GlobalVar {
    /// Name.
    pub name: Str,
    /// Initial value.
    pub init: Option<Rc<ast::Expr>>,
    /// Declared type.
    pub ty: Option<Ty>,
    /// File.
    pub file: FileId,
    /// Declaration span.
    pub span: Span,
}

/// A type of the program: its declaration merged with its extensions. Types that are only
/// extended (`extension View`, `extension Color`) have `declared == false`.
#[derive(Debug)]
pub struct TypeDef {
    /// Qualified name (`Event.Category`).
    pub name: Str,
    /// Last component.
    pub short: Str,
    /// Keyword (`Extension` for extension-only types).
    pub kind: TypeDeclKind,
    /// `true` when the project declares the type (not only extends it).
    pub declared: bool,
    /// File of the declaration (or first extension).
    pub file: FileId,
    /// Span of the declaration.
    pub span: Span,
    /// Enclosing type.
    pub parent: Option<Str>,
    /// Inherited types as written (declaration then extensions).
    pub inherits: Vec<Str>,
    /// Superclass (a class of the project).
    pub superclass: Option<Str>,
    /// Every protocol it conforms to, transitively (project names qualified).
    pub conformances: Vec<Str>,
    /// Stored instance properties, inherited ones first.
    pub stored: Vec<Rc<StoredProp>>,
    /// Instance members.
    pub members: BTreeMap<Str, Vec<Member>>,
    /// Static members.
    pub statics: BTreeMap<Str, Vec<Member>>,
    /// Initializers.
    pub inits: Vec<Rc<InitDef>>,
    /// Structs: the memberwise initializer exists (no `init` in the declaration body).
    pub memberwise: bool,
    /// Enum cases in order.
    pub cases: Vec<Rc<CaseDef>>,
    /// Raw-value type of an enum (`String`, `Int`).
    pub raw_type: Option<Str>,
    /// Conforms to `View`.
    pub is_view: bool,
    /// Declared with `@propertyWrapper`.
    pub is_property_wrapper: bool,
}

impl TypeDef {
    /// Index of the stored property `name`.
    #[must_use]
    pub fn field_index(&self, name: &str) -> Option<usize> {
        self.stored.iter().position(|p| &*p.name == name)
    }

    /// The case `name`.
    #[must_use]
    pub fn case(&self, name: &str) -> Option<&Rc<CaseDef>> {
        self.cases.iter().find(|c| &*c.name == name)
    }

    /// `true` for classes and actors.
    #[must_use]
    pub fn is_class(&self) -> bool {
        matches!(self.kind, TypeDeclKind::Class | TypeDeclKind::Actor)
    }

    /// `true` for protocols.
    #[must_use]
    pub fn is_protocol(&self) -> bool {
        self.kind == TypeDeclKind::Protocol
    }

    /// `true` if it conforms to `proto` (or is it).
    #[must_use]
    pub fn conforms_to(&self, proto: &str) -> bool {
        &*self.name == proto
            || &*self.short == proto
            || self.conformances.iter().any(|c| &**c == proto)
    }
}

/// Every declaration of a project, ready for evaluation.
#[derive(Debug, Default)]
pub struct Program {
    pub(crate) files: Vec<SourceUnit>,
    pub(crate) types: BTreeMap<Str, Rc<TypeDef>>,
    pub(crate) funcs: BTreeMap<Str, Vec<Rc<FuncDef>>>,
    pub(crate) vars: BTreeMap<Str, Rc<GlobalVar>>,
    pub(crate) aliases: BTreeMap<Str, Ty>,
}

/// Mutable form of a [`TypeDef`] while building.
struct TypeBuilder {
    kind: TypeDeclKind,
    declared: bool,
    file: FileId,
    span: Span,
    parent: Option<Str>,
    inherits: Vec<Str>,
    stored: Vec<Rc<StoredProp>>,
    members: BTreeMap<Str, Vec<Member>>,
    statics: BTreeMap<Str, Vec<Member>>,
    inits: Vec<Rc<InitDef>>,
    init_in_body: bool,
    cases: Vec<Rc<CaseDef>>,
    property_wrapper: bool,
}

impl Program {
    /// A program made of one file.
    #[must_use]
    pub fn from_source(key: &str, source: &str) -> Self {
        Self::from_sources(&[(key, source)])
    }

    /// A program made of several `(key, source)` files.
    #[must_use]
    pub fn from_sources(sources: &[(&str, &str)]) -> Self {
        let files = sources
            .iter()
            .map(|(key, source)| {
                let parsed = Arc::new(parse_file(source));
                let imports = imports_of(&parsed);
                SourceUnit {
                    key: (*key).to_owned(),
                    parsed,
                    imports,
                }
            })
            .collect();
        Self::build(files)
    }

    /// The program of an indexed project (files in key order).
    #[must_use]
    pub fn from_index(index: &ProjectIndex) -> Self {
        let files = index
            .files()
            .map(|f| SourceUnit {
                key: f.key.clone(),
                parsed: Arc::clone(&f.parsed),
                imports: f.facts.imports.iter().map(|i| i.module.clone()).collect(),
            })
            .collect();
        Self::build(files)
    }

    /// The files, in key order, then the interpreter prelude.
    #[must_use]
    pub fn files(&self) -> &[SourceUnit] {
        &self.files
    }

    /// The id of the file `key`.
    #[must_use]
    pub fn file_id(&self, key: &str) -> Option<FileId> {
        self.files
            .iter()
            .position(|f| f.key == key)
            .and_then(|i| FileId::try_from(i).ok())
    }

    /// The file `id`.
    #[must_use]
    pub fn file(&self, id: FileId) -> Option<&SourceUnit> {
        self.files.get(id as usize)
    }

    /// The type named exactly `name` (qualified).
    #[must_use]
    pub fn type_named(&self, name: &str) -> Option<&Rc<TypeDef>> {
        self.types.get(name)
    }

    /// Declared types (not extension-only ones), in name order.
    pub fn declared_types(&self) -> impl Iterator<Item = &Rc<TypeDef>> {
        self.types.values().filter(|t| t.declared)
    }

    fn build(mut files: Vec<SourceUnit>) -> Self {
        // The prelude is the last file, so project files keep their ids and win on duplicates.
        files.push(SourceUnit {
            key: PRELUDE_KEY.to_owned(),
            parsed: prelude(),
            imports: Vec::new(),
        });
        let mut b = Build {
            types: BTreeMap::new(),
            funcs: BTreeMap::new(),
            vars: BTreeMap::new(),
            aliases: BTreeMap::new(),
            extensions: Vec::new(),
        };
        for (i, file) in files.iter().enumerate() {
            let id = FileId::try_from(i).unwrap_or(FileId::MAX);
            b.items(id, &file.parsed.ast.items);
        }
        let extensions = std::mem::take(&mut b.extensions);
        for (file, decl) in &extensions {
            if let DeclKind::Type(t) = &decl.kind {
                b.extension(*file, decl, t);
            }
        }
        let types = b.finish();
        Self {
            files,
            types,
            funcs: b.funcs,
            vars: b.vars,
            aliases: b.aliases,
        }
    }
}

/// Key of the interpreter prelude (`src/prelude.swift`).
pub(crate) const PRELUDE_KEY: &str = "<prelude>";

/// The parsed prelude (parsed once per process).
fn prelude() -> Arc<ParsedFile> {
    static PRELUDE: OnceLock<Arc<ParsedFile>> = OnceLock::new();
    Arc::clone(PRELUDE.get_or_init(|| Arc::new(parse_file(include_str!("prelude.swift")))))
}

fn imports_of(parsed: &ParsedFile) -> Vec<String> {
    parsed
        .ast
        .decls()
        .filter_map(|d| match &d.kind {
            DeclKind::Import(i) => i.module().map(str::to_owned),
            _ => None,
        })
        .collect()
}

/// Converts AST parameters to registry-style signatures.
pub(crate) fn param_specs(params: &[ast::Param]) -> Vec<ParamSpec> {
    params
        .iter()
        .map(|p| ParamSpec {
            label: p.call_label().map(str::to_owned),
            name: p.name.name.clone(),
            ty: p.ty.as_ref().map_or(Ty::Any, Ty::from_ast),
            default: p.default.as_ref().map(|_| "default".to_owned()),
            variadic: p.variadic,
            inout: p.modifiers.iter().any(|m| m == "inout"),
            builder: p.modifiers.iter().any(|m| m.ends_with("Builder")),
        })
        .collect()
}

struct Build {
    types: BTreeMap<Str, TypeBuilder>,
    funcs: BTreeMap<Str, Vec<Rc<FuncDef>>>,
    vars: BTreeMap<Str, Rc<GlobalVar>>,
    aliases: BTreeMap<Str, Ty>,
    extensions: Vec<(FileId, Rc<Decl>)>,
}

impl Build {
    fn items(&mut self, file: FileId, items: &[Stmt]) {
        for stmt in items {
            match &stmt.kind {
                StmtKind::Decl(decl) => self.top_decl(file, decl),
                StmtKind::IfConfig(config) => {
                    let active =
                        active_clause(config.clauses.iter().map(|c| c.condition.as_deref()));
                    if let Some(clause) = active.and_then(|i| config.clauses.get(i)) {
                        self.items(file, &clause.items);
                    }
                }
                _ => {}
            }
        }
    }

    fn top_decl(&mut self, file: FileId, decl: &Decl) {
        match &decl.kind {
            DeclKind::Type(t) if t.kind == TypeDeclKind::Extension => {
                self.extensions.push((file, Rc::new(decl.clone())));
            }
            DeclKind::Type(t) => self.type_decl(file, decl, t, None),
            DeclKind::Func(f) => {
                let def = func_def(file, decl, f, None);
                self.funcs
                    .entry(Rc::clone(&def.name))
                    .or_default()
                    .push(def);
            }
            DeclKind::Var(v) => {
                for binding in &v.bindings {
                    let Some(name) = binding.pattern.binding_name() else {
                        continue;
                    };
                    let name: Str = Rc::from(name);
                    self.vars.entry(Rc::clone(&name)).or_insert_with(|| {
                        Rc::new(GlobalVar {
                            name,
                            init: binding.init.clone().map(Rc::new),
                            ty: binding.ty.as_ref().map(Ty::from_ast),
                            file,
                            span: binding.span,
                        })
                    });
                }
            }
            DeclKind::TypeAlias(a) => {
                self.aliases
                    .entry(Rc::from(a.name.as_str()))
                    .or_insert_with(|| Ty::from_ast(&a.ty));
            }
            DeclKind::IfConfig(config) => {
                let active = active_clause(config.clauses.iter().map(|c| c.condition.as_deref()));
                if let Some(clause) = active.and_then(|i| config.clauses.get(i)) {
                    for d in &clause.items {
                        self.top_decl(file, d);
                    }
                }
            }
            _ => {}
        }
    }

    fn type_decl(&mut self, file: FileId, decl: &Decl, t: &ast::TypeDecl, parent: Option<&str>) {
        let name: Str = match parent {
            Some(p) => Rc::from(format!("{p}.{}", t.name.name)),
            None => Rc::from(t.name.as_str()),
        };
        if self.types.get(&name).is_some_and(|b| b.declared) {
            return; // duplicate declaration: the first one wins (index: `decl.duplicate`).
        }
        let builder = self
            .types
            .entry(Rc::clone(&name))
            .or_insert_with(|| TypeBuilder::new(file, decl.span));
        builder.kind = t.kind;
        builder.declared = true;
        builder.property_wrapper = decl.attrs.iter().any(|a| a.name.name == "propertyWrapper");
        builder.file = file;
        builder.span = decl.span;
        builder.parent = parent.map(Rc::from);
        let inherits: Vec<Str> = t
            .inherits
            .iter()
            .filter_map(ast::Type::dotted_name)
            .map(Rc::from)
            .collect();
        builder.inherits.splice(0..0, inherits);
        self.members(
            file,
            &name,
            &t.members,
            t.kind == TypeDeclKind::Protocol,
            true,
        );
    }

    fn extension(&mut self, file: FileId, decl: &Decl, t: &ast::TypeDecl) {
        let written = t.name.name.as_str();
        // `extension Category` may name a nested type; prefer an exact match, then a unique
        // nested type with that last component.
        let target: Str = if self.types.contains_key(written) {
            Rc::from(written)
        } else {
            let suffix = format!(".{written}");
            let mut nested = self.types.keys().filter(|k| k.ends_with(&suffix));
            match (nested.next(), nested.next()) {
                (Some(only), None) => Rc::clone(only),
                _ => Rc::from(written),
            }
        };
        let builder = self
            .types
            .entry(Rc::clone(&target))
            .or_insert_with(|| TypeBuilder::new(file, decl.span));
        for ty in &t.inherits {
            if let Some(n) = ty.dotted_name() {
                let n: Str = Rc::from(n);
                if !builder.inherits.contains(&n) {
                    builder.inherits.push(n);
                }
            }
        }
        let is_protocol = builder.kind == TypeDeclKind::Protocol;
        self.members(file, &target, &t.members, is_protocol, false);
    }

    fn members(
        &mut self,
        file: FileId,
        owner: &Str,
        members: &[Decl],
        in_protocol: bool,
        in_body: bool,
    ) {
        for m in members {
            self.member(file, owner, m, in_protocol, in_body);
        }
    }

    #[allow(clippy::too_many_lines)]
    fn member(&mut self, file: FileId, owner: &Str, m: &Decl, in_protocol: bool, in_body: bool) {
        let is_static = m.has_modifier("static") || m.has_modifier("class");
        match &m.kind {
            DeclKind::Type(t) if t.kind != TypeDeclKind::Extension => {
                self.type_decl(file, m, t, Some(owner));
            }
            DeclKind::IfConfig(config) => {
                let active = active_clause(config.clauses.iter().map(|c| c.condition.as_deref()));
                if let Some(clause) = active.and_then(|i| config.clauses.get(i)) {
                    for d in &clause.items {
                        self.member(file, owner, d, in_protocol, in_body);
                    }
                }
            }
            DeclKind::Var(v) => {
                let view_owner = self.types.get(owner).is_some_and(|b| {
                    b.inherits
                        .iter()
                        .any(|i| &**i == "View" || &**i == "SwiftUI.View")
                });
                for binding in &v.bindings {
                    let Some(name) = binding.pattern.binding_name() else {
                        continue;
                    };
                    let name: Str = Rc::from(name);
                    let computed = binding.is_computed();
                    if in_protocol && !computed {
                        continue; // requirement
                    }
                    let ty = binding.ty.as_ref().map(Ty::from_ast);
                    let Some(b) = self.types.get_mut(owner) else {
                        return;
                    };
                    if computed {
                        let builder = m.has_attr("ViewBuilder")
                            || (&*name == "body" && !is_static && (view_owner || in_protocol));
                        let def = Rc::new(ComputedDef {
                            name: Rc::clone(&name),
                            binding: Rc::new(binding.clone()),
                            ty,
                            owner: Rc::clone(owner),
                            is_static,
                            builder,
                            file,
                        });
                        let map = if is_static {
                            &mut b.statics
                        } else {
                            &mut b.members
                        };
                        map.entry(name).or_default().push(Member::Computed(def));
                    } else if is_static {
                        let def = Rc::new(StaticVarDef {
                            name: Rc::clone(&name),
                            init: binding.init.clone().map(Rc::new),
                            ty,
                            owner: Rc::clone(owner),
                            file,
                            span: binding.span,
                        });
                        b.statics
                            .entry(name)
                            .or_default()
                            .push(Member::StaticVar(def));
                    } else {
                        let wrapper_attr = m.attrs.iter().find_map(|a| {
                            Wrapper::from_attr(&a.name.name).map(|w| (w, Rc::new(a.clone())))
                        });
                        let has_observers = binding.accessors.iter().any(|a| {
                            matches!(
                                a.kind,
                                ast::AccessorKind::WillSet | ast::AccessorKind::DidSet
                            )
                        });
                        b.stored.push(Rc::new(StoredProp {
                            name,
                            is_let: v.mutability == ast::Mutability::Let,
                            ty,
                            init: binding.init.clone().map(Rc::new),
                            wrapper: wrapper_attr.as_ref().map(|(w, _)| *w),
                            wrapper_attr: wrapper_attr.map(|(_, a)| a),
                            observers: has_observers.then(|| Rc::new(binding.clone())),
                            builder: m.attrs.iter().any(|a| a.name.name == "ViewBuilder"),
                            other_attrs: m
                                .attrs
                                .iter()
                                .filter(|a| Wrapper::from_attr(&a.name.name).is_none())
                                .map(|a| Rc::from(a.name.name.as_str()))
                                .collect(),
                            owner: Rc::clone(owner),
                            file,
                            span: binding.span,
                        }));
                    }
                }
            }
            DeclKind::Func(f) => {
                if in_protocol && f.body.is_none() {
                    return;
                }
                let def = func_def(file, m, f, Some(owner));
                let Some(b) = self.types.get_mut(owner) else {
                    return;
                };
                let map = if is_static {
                    &mut b.statics
                } else {
                    &mut b.members
                };
                map.entry(Rc::clone(&def.name))
                    .or_default()
                    .push(Member::Method(def));
            }
            DeclKind::Init(i) => {
                if in_protocol && i.body.is_none() {
                    return;
                }
                let def = Rc::new(InitDef {
                    decl: Rc::new(i.clone()),
                    params: param_specs(&i.params),
                    owner: Rc::clone(owner),
                    file,
                    span: m.span,
                });
                if let Some(b) = self.types.get_mut(owner) {
                    b.inits.push(def);
                    if in_body {
                        b.init_in_body = true;
                    }
                }
            }
            DeclKind::Subscript(s) => {
                let def = Rc::new(SubscriptDef {
                    decl: Rc::new(s.clone()),
                    params: param_specs(&s.params),
                    owner: Rc::clone(owner),
                    file,
                });
                if let Some(b) = self.types.get_mut(owner) {
                    let map = if is_static {
                        &mut b.statics
                    } else {
                        &mut b.members
                    };
                    map.entry(Rc::from("subscript"))
                        .or_default()
                        .push(Member::Subscript(def));
                }
            }
            DeclKind::EnumCase(elements) => {
                let Some(b) = self.types.get_mut(owner) else {
                    return;
                };
                for e in elements {
                    let params = e.params.as_ref().map(|ps| {
                        ps.iter()
                            .enumerate()
                            .map(|(i, p)| {
                                let label = p.label.as_ref().map(|l| l.name.clone());
                                let name = label.clone().unwrap_or_else(|| i.to_string());
                                ParamSpec::new(label.as_deref(), &name, Ty::from_ast(&p.ty))
                            })
                            .collect()
                    });
                    b.cases.push(Rc::new(CaseDef {
                        name: Rc::from(e.name.as_str()),
                        params,
                        raw: e.raw_value.clone().map(Rc::new),
                        file,
                    }));
                }
            }
            DeclKind::TypeAlias(a) => {
                self.aliases
                    .entry(Rc::from(format!("{owner}.{}", a.name.name)))
                    .or_insert_with(|| Ty::from_ast(&a.ty));
            }
            _ => {}
        }
    }

    /// Freezes the builders: inheritance, conformances, raw types.
    fn finish(&mut self) -> BTreeMap<Str, Rc<TypeDef>> {
        let names: Vec<Str> = self.types.keys().cloned().collect();
        let mut done: BTreeMap<Str, Rc<TypeDef>> = BTreeMap::new();
        for name in &names {
            let mut visiting = BTreeSet::new();
            self.freeze(name, &mut done, &mut visiting);
        }
        done
    }

    fn freeze(
        &self,
        name: &Str,
        done: &mut BTreeMap<Str, Rc<TypeDef>>,
        visiting: &mut BTreeSet<Str>,
    ) -> Option<Rc<TypeDef>> {
        if let Some(d) = done.get(name) {
            return Some(Rc::clone(d));
        }
        if !visiting.insert(Rc::clone(name)) {
            return None; // inheritance cycle
        }
        let b = self.types.get(name)?;
        // Superclass: the first inherited name that is a class of the project.
        let mut superclass = None;
        let mut stored = Vec::new();
        if b.kind == TypeDeclKind::Class
            && let Some(first) = b.inherits.first()
            && let Some(resolved) = self.resolve_from(first, b.parent.as_deref())
            && self
                .types
                .get(&resolved)
                .is_some_and(|t| t.kind == TypeDeclKind::Class)
            && let Some(sup) = self.freeze(&resolved, done, visiting)
        {
            stored.extend(sup.stored.iter().cloned());
            superclass = Some(resolved);
        }
        stored.extend(b.stored.iter().cloned());

        let conformances = self.conformances(b, superclass.as_ref(), done);
        let is_view = conformances.iter().any(|c| &**c == "View");
        let raw_type = if b.kind == TypeDeclKind::Enum {
            b.inherits
                .iter()
                .find(|i| {
                    matches!(
                        &***i,
                        "String" | "Int" | "Double" | "Character" | "Float" | "UInt" | "Int8"
                    )
                })
                .cloned()
        } else {
            None
        };
        let short: Str = Rc::from(name.rsplit('.').next().unwrap_or(name));
        let def = Rc::new(TypeDef {
            name: Rc::clone(name),
            short,
            kind: if b.declared {
                b.kind
            } else {
                TypeDeclKind::Extension
            },
            declared: b.declared,
            file: b.file,
            span: b.span,
            parent: b.parent.clone(),
            inherits: b.inherits.clone(),
            superclass,
            conformances,
            stored,
            members: b.members.clone(),
            statics: b.statics.clone(),
            inits: b.inits.clone(),
            memberwise: b.kind == TypeDeclKind::Struct && !b.init_in_body,
            cases: b.cases.clone(),
            raw_type,
            is_view,
            is_property_wrapper: b.property_wrapper,
        });
        done.insert(Rc::clone(name), Rc::clone(&def));
        Some(def)
    }

    /// Resolves a type name written inside `context` to a project type.
    fn resolve_from(&self, name: &str, context: Option<&str>) -> Option<Str> {
        let mut ctx = context.map(str::to_owned);
        while let Some(c) = ctx {
            let candidate = format!("{c}.{name}");
            if let Some((k, _)) = self.types.get_key_value(candidate.as_str()) {
                return Some(Rc::clone(k));
            }
            ctx = c.rsplit_once('.').map(|(h, _)| h.to_owned());
        }
        self.types.get_key_value(name).map(|(k, _)| Rc::clone(k))
    }

    fn conformances(
        &self,
        b: &TypeBuilder,
        superclass: Option<&Str>,
        done: &BTreeMap<Str, Rc<TypeDef>>,
    ) -> Vec<Str> {
        let api = swiftpeek_api::api();
        let mut out: Vec<Str> = Vec::new();
        let mut queue: Vec<(Str, Option<Str>)> = b
            .inherits
            .iter()
            .map(|i| (Rc::clone(i), b.parent.clone()))
            .collect();
        if let Some(sup) = superclass.and_then(|s| done.get(s)) {
            for c in &sup.conformances {
                queue.push((Rc::clone(c), None));
            }
        }
        let mut i = 0;
        while let Some((name, ctx)) = queue.get(i).cloned() {
            i += 1;
            let plain = name.strip_prefix("SwiftUI.").unwrap_or(&name);
            let resolved = self
                .resolve_from(plain, ctx.as_deref())
                .unwrap_or_else(|| Rc::from(plain));
            if out.contains(&resolved) {
                continue;
            }
            if let Some(t) = self.types.get(&resolved)
                && t.declared
            {
                if t.kind == TypeDeclKind::Class && Some(&resolved) == superclass {
                    continue;
                }
                out.push(Rc::clone(&resolved));
                for parent in &t.inherits {
                    queue.push((Rc::clone(parent), t.parent.clone()));
                }
            } else {
                out.push(Rc::clone(&resolved));
                for a in api.ancestors(&resolved).into_iter().skip(1) {
                    queue.push((Rc::from(a), None));
                }
            }
        }
        out
    }
}

impl TypeBuilder {
    fn new(file: FileId, span: Span) -> Self {
        Self {
            kind: TypeDeclKind::Extension,
            declared: false,
            file,
            span,
            parent: None,
            inherits: Vec::new(),
            stored: Vec::new(),
            members: BTreeMap::new(),
            statics: BTreeMap::new(),
            inits: Vec::new(),
            init_in_body: false,
            cases: Vec::new(),
            property_wrapper: false,
        }
    }
}

/// A local function (declared in a body).
pub(crate) fn local_func_def(file: FileId, decl: &Decl, f: &ast::FuncDecl) -> Rc<FuncDef> {
    func_def(file, decl, f, None)
}

fn func_def(file: FileId, decl: &Decl, f: &ast::FuncDecl, owner: Option<&Str>) -> Rc<FuncDef> {
    Rc::new(FuncDef {
        name: Rc::from(f.name.as_str()),
        decl: Rc::new(f.clone()),
        params: param_specs(&f.params),
        result: f.result.as_ref().map(Ty::from_ast),
        owner: owner.cloned(),
        is_static: decl.has_modifier("static") || decl.has_modifier("class"),
        is_mutating: decl.has_modifier("mutating"),
        builder: decl.has_attr("ViewBuilder"),
        file,
        span: decl.span,
    })
}
