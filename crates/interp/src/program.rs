//! The program: every file of a project and the declarations the interpreter needs (types with
//! their members merged from extensions, global functions and variables), with `#if` clauses
//! resolved. AST pieces are cloned once into `Rc`s so that values (closures, bound methods)
//! never borrow the syntax tree.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use swiftpeek_api::{ParamSpec, Ty};
use swiftpeek_index::ProjectIndex;
use swiftpeek_syntax::ast::{self, Decl, DeclKind, Stmt, StmtKind, TypeDeclKind};
use swiftpeek_syntax::visit::{Visitor, walk_decl, walk_expr, walk_stmt};
use swiftpeek_syntax::{ParsedFile, Span, parse_file};

use crate::value::Str;
use swiftpeek_syntax::ifconfig::active_clause;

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
    /// A `@propertyWrapper` type of the project (or of the prelude): the storage is an
    /// instance of it, read and written through `wrappedValue`.
    Custom,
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
            "Query" | "FetchRequest" => Self::Query,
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
#[derive(Debug, Clone)]
pub struct StoredProp {
    /// Name.
    pub name: Str,
    /// `let`.
    pub is_let: bool,
    /// Declared type.
    pub ty: Option<Ty>,
    /// The type as written when the owner is generic (`[Item]` where `ty` is `[Any]`), which
    /// decoding needs.
    pub written: Option<Ty>,
    /// Initial value.
    pub init: Option<Rc<ast::Expr>>,
    /// `lazy var`: the initial value is evaluated at the first access, with `self`.
    pub lazy: bool,
    /// Property wrapper.
    pub wrapper: Option<Wrapper>,
    /// The wrapper attribute (`@Environment(\.dismiss)`, `@AppStorage("key")`).
    pub wrapper_attr: Option<Rc<ast::Attribute>>,
    /// The binding when it has `willSet` / `didSet` observers.
    pub observers: Option<Rc<ast::VarBinding>>,
    /// `@ViewBuilder var content: Content`: the memberwise initializer takes a builder
    /// closure.
    pub builder: bool,
    /// Other attributes, which may name a project property wrapper (`@Clamped(0...10)`);
    /// [`Wrapper::Custom`] when one does.
    pub other_attrs: Vec<Rc<ast::Attribute>>,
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
    /// Names of the generic parameters.
    pub generics: Vec<Str>,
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
    /// Attributes, which may name a project property wrapper (`@Setting("key") static var`).
    pub attrs: Vec<Rc<ast::Attribute>>,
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
    /// Default of each associated value (`case image(Image, width: Double? = nil)`).
    pub defaults: Vec<Option<Rc<ast::Expr>>>,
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

impl Member {
    /// The file that declares the member.
    #[must_use]
    pub fn file(&self) -> FileId {
        match self {
            Self::Computed(c) => c.file,
            Self::Method(f) => f.file,
            Self::Subscript(s) => s.file,
            Self::StaticVar(v) => v.file,
        }
    }
}

/// A global variable (lazily initialized, like Swift globals).
#[derive(Debug)]
pub struct GlobalVar {
    /// Name.
    pub name: Str,
    /// `private` to its file.
    pub private: bool,
    /// Initial value.
    pub init: Option<Rc<ast::Expr>>,
    /// Accessors of a computed variable (`var files: FileManager { .default }`).
    pub computed: Option<Rc<ComputedDef>>,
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
    /// The declaration body has initializers. Those of extensions leave a class the ones it
    /// inherits and its implicit `init()`.
    pub own_inits: bool,
    /// Enum cases in order.
    pub cases: Vec<Rc<CaseDef>>,
    /// Raw-value type of an enum (`String`, `Int`).
    pub raw_type: Option<Str>,
    /// Conforms to `View`.
    pub is_view: bool,
    /// Declared with `@propertyWrapper`.
    pub is_property_wrapper: bool,
    /// A SwiftData model (`@Model`).
    pub is_model: bool,
    /// One of its properties reads the environment or runs a query.
    pub reads_environment: bool,
    /// `private` to its file.
    pub private: bool,
    /// Names of its generic parameters, in order.
    pub generics: Vec<Str>,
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
    /// Top-level names several files declare (`private enum Metrics` in two files, the same
    /// helper in two packages): which declaration each file means.
    homonyms: Homonyms,
    /// Local types by the place they are declared at.
    locals: BTreeMap<(FileId, u32), Str>,
    /// Names only a scope resolves: local types and generic parameters.
    pub(crate) scoped_names: BTreeSet<Str>,
    /// Private statics of extensions, by type, name and file: other files do not see them
    /// (`private static let footnote` in an `extension Font` leaves `Font.footnote` alone).
    private_statics: BTreeSet<(Str, Str, FileId)>,
}

/// The types declared in a body, with the block each one stands in, and the other names
/// for types: generic parameters of its local functions, type aliases. The bodies of these types look for their own.
#[derive(Default)]
struct LocalTypes {
    block: u32,
    types: Vec<(u32, Decl)>,
    names: Vec<Str>,
}

impl LocalTypes {
    fn block(&mut self, start: u32, walk: impl FnOnce(&mut Self)) {
        let outer = std::mem::replace(&mut self.block, start);
        walk(self);
        self.block = outer;
    }
}

impl Visitor for LocalTypes {
    fn visit_decl(&mut self, decl: &Decl) {
        match &decl.kind {
            DeclKind::Type(t) if t.kind == TypeDeclKind::Extension => {}
            DeclKind::Type(_) => self.types.push((self.block, decl.clone())),
            DeclKind::Func(f) => {
                let names = f.generics.iter().map(|g| Rc::from(g.name.as_str()));
                self.names.extend(names);
                self.block(decl.span.start, |v| walk_decl(v, decl));
            }
            DeclKind::TypeAlias(a) => self.names.push(Rc::from(a.name.as_str())),
            _ => walk_decl(self, decl),
        }
    }

    fn visit_stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Decl(_) | StmtKind::Expr(_) | StmtKind::Return(_) => walk_stmt(self, stmt),
            _ => self.block(stmt.span.start, |v| walk_stmt(v, stmt)),
        }
    }

    fn visit_expr(&mut self, expr: &ast::Expr) {
        if matches!(expr.kind, ast::ExprKind::Closure(_)) {
            self.block(expr.span.start, |v| walk_expr(v, expr));
        } else {
            walk_expr(self, expr);
        }
    }

    fn visit_type(&mut self, _: &ast::Type) {}
}

/// Separates a name from the number that tells homonyms apart in type, variable and alias
/// keys (never shown: see [`display_name`]).
const HOMONYM: char = '\u{1}';

/// `text` without the marks that tell homonyms apart.
#[must_use]
pub(crate) fn display_name(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains(HOMONYM) {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == HOMONYM {
            while chars.next_if(char::is_ascii_digit).is_some() {}
            // The frame of a local type (`Screen.<frame>.Row`) has no name of its own.
            if out.is_empty() || out.ends_with('.') {
                chars.next_if_eq(&'.');
            }
        } else {
            out.push(c);
        }
    }
    std::borrow::Cow::Owned(out)
}

/// One of several top-level declarations of a name.
#[derive(Debug, Clone)]
struct Homonym {
    file: FileId,
    private: bool,
    key: Str,
}

/// The declarations of the names several files declare, in file order.
#[derive(Debug, Default)]
struct Homonyms {
    types: BTreeMap<Str, Vec<Homonym>>,
    vars: BTreeMap<Str, Vec<Homonym>>,
    aliases: BTreeMap<Str, Vec<Homonym>>,
}

/// The declaration `file` means: its own, else the visible one whose file is the closest in
/// the folder tree (same module); `None` when the others are private to their files.
fn pick<'a>(list: &'a [Homonym], file: FileId, files: &[SourceUnit]) -> Option<&'a Str> {
    if let Some(own) = list.iter().find(|h| h.file == file) {
        return Some(&own.key);
    }
    let key_of = |id: FileId| files.get(id as usize).map_or("", |f| f.key.as_str());
    let from = key_of(file);
    let mut best: Option<(usize, &Str)> = None;
    for h in list.iter().filter(|h| !h.private) {
        let near = common_folders(from, key_of(h.file));
        if best.is_none_or(|(n, _)| near > n) {
            best = Some((near, &h.key));
        }
    }
    best.map(|(_, k)| k)
}

fn common_folders(a: &str, b: &str) -> usize {
    let folders = |s: &'_ str| {
        s.rsplit_once('/')
            .map_or(String::new(), |(d, _)| d.to_owned())
    };
    let (a, b) = (folders(a), folders(b));
    a.split('/')
        .zip(b.split('/'))
        .take_while(|(x, y)| x == y && !x.is_empty())
        .count()
}

/// Records one more declaration of `name`; returns the key to declare it under.
fn homonym_key(
    map: &mut BTreeMap<Str, Vec<Homonym>>,
    name: &Str,
    first: Option<(FileId, bool)>,
    file: FileId,
    private: bool,
) -> Option<Str> {
    let list = map.entry(Rc::clone(name)).or_default();
    if let Some((file, private)) = first
        && !list.iter().any(|h| h.key == *name)
    {
        list.insert(
            0,
            Homonym {
                file,
                private,
                key: Rc::clone(name),
            },
        );
    }
    if list.iter().any(|h| h.file == file) {
        return None; // declared twice in the same file: the first one wins.
    }
    let key: Str = Rc::from(format!("{name}{HOMONYM}{}", list.len() + 1));
    list.push(Homonym {
        file,
        private,
        key: Rc::clone(&key),
    });
    Some(key)
}

fn is_private(decl: &Decl) -> bool {
    decl.has_modifier("private") || decl.has_modifier("fileprivate")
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
    model: bool,
    private: bool,
    generics: Generics,
}

impl Program {
    /// `true` when the static `name` that `file` declares in an extension of `owner` is
    /// private to that file.
    pub(crate) fn is_private_static(&self, owner: &Str, name: &Str, file: FileId) -> bool {
        self.private_statics
            .contains(&(Rc::clone(owner), Rc::clone(name), file))
    }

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

    /// The type a top-level (or dotted) name means in `file`.
    pub(crate) fn type_in(&self, name: &str, file: FileId) -> Option<&Rc<TypeDef>> {
        if !self.homonyms.types.is_empty() {
            let (head, rest) = name
                .split_once('.')
                .map_or((name, None), |(h, r)| (h, Some(r)));
            if let Some(list) = self.homonyms.types.get(head)
                && let Some(key) = pick(list, file, &self.files)
            {
                return match rest {
                    Some(rest) => self.types.get(format!("{key}.{rest}").as_str()),
                    None => self.types.get(key),
                };
            }
        }
        self.types.get(name)
    }

    /// The global variable `name` means in `file`.
    pub(crate) fn var_key(&self, name: &str, file: FileId) -> Option<Str> {
        if let Some(list) = self.homonyms.vars.get(name)
            && let Some(key) = pick(list, file, &self.files)
        {
            return Some(Rc::clone(key));
        }
        self.vars.get_key_value(name).map(|(k, _)| Rc::clone(k))
    }

    /// The type alias `name` means in `file`.
    pub(crate) fn alias_in(&self, name: &str, file: FileId) -> Option<&Ty> {
        if let Some(list) = self.homonyms.aliases.get(name)
            && let Some(key) = pick(list, file, &self.files)
        {
            return self.aliases.get(key);
        }
        self.aliases.get(name)
    }

    /// The local type declared at `start` of `file`.
    pub(crate) fn local_type(&self, file: FileId, start: u32) -> Option<&Rc<TypeDef>> {
        self.locals
            .get(&(file, start))
            .and_then(|k| self.types.get(k))
    }

    /// `true` for the files of the prelude (the last ones).
    pub(crate) fn is_prelude(&self, file: FileId) -> bool {
        usize::try_from(file).is_ok_and(|i| i + PRELUDE.len() >= self.files.len())
    }

    /// Declared types (not extension-only ones), in name order.
    pub fn declared_types(&self) -> impl Iterator<Item = &Rc<TypeDef>> {
        self.types.values().filter(|t| t.declared)
    }

    fn build(mut files: Vec<SourceUnit>) -> Self {
        // The prelude comes last, so project files keep their ids and win on duplicates.
        files.extend(
            PRELUDE
                .iter()
                .zip(prelude())
                .map(|((key, _), parsed)| SourceUnit {
                    key: (*key).to_owned(),
                    parsed: Arc::clone(parsed),
                    imports: Vec::new(),
                }),
        );
        let mut b = Build {
            types: BTreeMap::new(),
            funcs: BTreeMap::new(),
            vars: BTreeMap::new(),
            aliases: BTreeMap::new(),
            extensions: Vec::new(),
            homonyms: Homonyms::default(),
            locals: BTreeMap::new(),
            scoped_names: BTreeSet::new(),
            private_statics: BTreeSet::new(),
            alias_files: BTreeMap::new(),
            compositions: BTreeMap::new(),
            files,
        };
        let parsed: Vec<Arc<ParsedFile>> = b.files.iter().map(|f| Arc::clone(&f.parsed)).collect();
        for (i, file) in parsed.iter().enumerate() {
            let id = FileId::try_from(i).unwrap_or(FileId::MAX);
            b.items(id, &file.ast.items);
        }
        // `extension Outer.Inner` after the extensions that may declare `Inner`.
        let mut extensions = std::mem::take(&mut b.extensions);
        extensions.sort_by_key(|(_, decl)| match &decl.kind {
            DeclKind::Type(t) => crate::eval::strip_module(&t.name.name).matches('.').count(),
            _ => 0,
        });
        for (file, decl) in &extensions {
            if let DeclKind::Type(t) = &decl.kind {
                b.extension(*file, decl, t);
            }
        }
        b.absolute_types();
        let types = b.finish();
        Self {
            files: b.files,
            types,
            funcs: b.funcs,
            vars: b.vars,
            aliases: b.aliases,
            homonyms: b.homonyms,
            locals: b.locals,
            scoped_names: b.scoped_names,
            private_statics: b.private_statics,
        }
    }
}

/// The element of the arrays an extension is about: `extension [Mail]`,
/// `extension Array where Element == Mail`.
fn array_element(written: &str, t: &ast::TypeDecl) -> Option<String> {
    if let Some(inner) = written.strip_prefix('[').and_then(|w| w.strip_suffix(']')) {
        return (!inner.contains([':', '['])).then(|| inner.trim().to_owned());
    }
    if written != "Array" {
        return None;
    }
    t.requirements.iter().find_map(|r| match &r.kind {
        ast::RequirementKind::SameType(ty) if r.subject.last_name() == Some("Element") => {
            ty.dotted_name()
        }
        _ => None,
    })
}

/// The interpreter prelude: several files, so that they are parsed in parallel.
const PRELUDE: [(&str, &str); 21] = [
    ("<prelude>/coredata", include_str!("prelude/coredata.swift")),
    ("<prelude>/core", include_str!("prelude/core.swift")),
    ("<prelude>/coding", include_str!("prelude/coding.swift")),
    (
        "<prelude>/formatting",
        include_str!("prelude/formatting.swift"),
    ),
    ("<prelude>/units", include_str!("prelude/units.swift")),
    ("<prelude>/services", include_str!("prelude/services.swift")),
    ("<prelude>/system", include_str!("prelude/system.swift")),
    ("<prelude>/combine", include_str!("prelude/combine.swift")),
    (
        "<prelude>/environment",
        include_str!("prelude/environment.swift"),
    ),
    (
        "<prelude>/swiftdata",
        include_str!("prelude/swiftdata.swift"),
    ),
    (
        "<prelude>/publishers",
        include_str!("prelude/publishers.swift"),
    ),
    (
        "<prelude>/interaction",
        include_str!("prelude/interaction.swift"),
    ),
    ("<prelude>/drawing", include_str!("prelude/drawing.swift")),
    ("<prelude>/graphics", include_str!("prelude/graphics.swift")),
    ("<prelude>/devices", include_str!("prelude/devices.swift")),
    ("<prelude>/location", include_str!("prelude/location.swift")),
    ("<prelude>/imaging", include_str!("prelude/imaging.swift")),
    ("<prelude>/packages", include_str!("prelude/packages.swift")),
    ("<prelude>/widgets", include_str!("prelude/widgets.swift")),
    ("<prelude>/regex", include_str!("prelude/regex.swift")),
    ("<prelude>/uikit", include_str!("prelude/uikit.swift")),
];

/// Threads that read the prelude. The syntax trees being read at the same time set the memory the
/// process keeps; more threads do not start a preview sooner.
const PRELUDE_THREADS: usize = 3;

/// The parsed prelude (parsed once per process).
fn prelude() -> &'static [Arc<ParsedFile>] {
    static PARSED: OnceLock<Vec<Arc<ParsedFile>>> = OnceLock::new();
    PARSED.get_or_init(|| {
        let slots: Vec<OnceLock<ParsedFile>> = PRELUDE.iter().map(|_| OnceLock::new()).collect();
        // The longest files first, so that the threads end together.
        let mut order: Vec<_> = PRELUDE.iter().zip(&slots).collect();
        order.sort_by_key(|((_, source), _)| std::cmp::Reverse(source.len()));
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..PRELUDE_THREADS {
                // Files left by threads that cannot start are read by the line below.
                let _ = std::thread::Builder::new()
                    .name("swiftpeek-prelude".to_owned())
                    .stack_size(swiftpeek_syntax::FRONTEND_STACK_SIZE)
                    .spawn_scoped(scope, || {
                        while let Some(((_, source), slot)) =
                            order.get(next.fetch_add(1, Ordering::Relaxed))
                        {
                            let _ = slot.set(parse_file(source));
                        }
                    });
            }
        });
        PRELUDE
            .iter()
            .zip(slots)
            .map(|((_, source), slot)| {
                Arc::new(slot.into_inner().unwrap_or_else(|| parse_file(source)))
            })
            .collect()
    })
}

/// Starts reading the bundled declarations (the registry and the prelude) in the background, so
/// that they are ready when the project is. Optional: the first program waits for them anyway.
pub fn warm_up() {
    for work in [
        || {
            prelude();
        },
        || {
            let _ = swiftpeek_api::api();
        },
    ] {
        let _ = std::thread::Builder::new()
            .name("swiftpeek-warm-up".to_owned())
            .stack_size(swiftpeek_syntax::FRONTEND_STACK_SIZE)
            .spawn(work);
    }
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
///
/// Generic parameters stand for their constraint: `func style<S: ShapeStyle>(_ s: S)` takes a
/// `ShapeStyle`, which is what `.style(.tint)` needs to resolve `.tint`.
pub(crate) fn param_specs(params: &[ast::Param], generics: &Generics) -> Vec<ParamSpec> {
    params
        .iter()
        .map(|p| ParamSpec {
            label: p.call_label().map(str::to_owned),
            name: p.name.name.clone(),
            ty: p
                .ty
                .as_ref()
                .map_or(Ty::Any, |t| generics.apply(Ty::from_ast(t))),
            default: p.default.as_ref().map(|_| "default".to_owned()),
            variadic: p.variadic,
            inout: p.modifiers.iter().any(|m| m == "inout"),
            builder: p.modifiers.iter().any(|m| m.ends_with("Builder")),
            autoclosure: p.modifiers.iter().any(|m| m == "@autoclosure"),
        })
        .collect()
}

/// Generic parameters in scope and the type each stands for (its constraint, or any type).
#[derive(Debug, Clone, Default)]
pub(crate) struct Generics(Vec<(Str, Ty)>);

impl Generics {
    fn with(&self, params: &[ast::GenericParam], requirements: &[ast::Requirement]) -> Self {
        let mut out = self.0.clone();
        for g in params {
            let constraint = g.constraint.as_ref().or_else(|| {
                requirements.iter().find_map(|r| match &r.kind {
                    ast::RequirementKind::Conforms(t)
                        if r.subject.dotted_name().as_deref() == Some(g.name.as_str()) =>
                    {
                        Some(t)
                    }
                    _ => None,
                })
            });
            let ty = constraint.map_or(Ty::Any, Ty::from_ast);
            // Protocols without members to look up say nothing about a value.
            let ty = match ty.name() {
                Some(
                    "Equatable" | "Hashable" | "Comparable" | "Sendable" | "Codable" | "Decodable"
                    | "Encodable" | "Identifiable" | "CaseIterable" | "Error" | "RawRepresentable",
                ) => Ty::Any,
                _ => ty,
            };
            out.insert(0, (Rc::from(g.name.as_str()), ty));
        }
        Self(out)
    }

    /// `ty` with generic parameters replaced.
    fn apply(&self, ty: Ty) -> Ty {
        if self.0.is_empty() {
            return ty;
        }
        match ty {
            Ty::Any => Ty::Any,
            Ty::Named { name, args } => {
                if args.is_empty()
                    && let Some((_, t)) = self.0.iter().find(|(n, _)| **n == *name)
                {
                    return t.clone();
                }
                Ty::Named {
                    name,
                    args: args.into_iter().map(|a| self.apply(a)).collect(),
                }
            }
            Ty::Optional(t) => Ty::Optional(Box::new(self.apply(*t))),
            Ty::Array(t) => Ty::Array(Box::new(self.apply(*t))),
            Ty::Dict(k, v) => Ty::Dict(Box::new(self.apply(*k)), Box::new(self.apply(*v))),
            Ty::Tuple(elems) => {
                Ty::Tuple(elems.into_iter().map(|(l, t)| (l, self.apply(t))).collect())
            }
            Ty::Func { params, result } => Ty::Func {
                params: params.into_iter().map(|t| self.apply(t)).collect(),
                result: Box::new(self.apply(*result)),
            },
        }
    }
}

struct Build {
    files: Vec<SourceUnit>,
    homonyms: Homonyms,
    locals: BTreeMap<(FileId, u32), Str>,
    scoped_names: BTreeSet<Str>,
    private_statics: BTreeSet<(Str, Str, FileId)>,
    alias_files: BTreeMap<Str, (FileId, bool)>,
    /// Protocols of the aliases of a composition (`typealias StoryView = Story & View`).
    compositions: BTreeMap<Str, Vec<Str>>,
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
                StmtKind::Expr(e) => {
                    if let ast::ExprKind::Macro(m) = &e.kind {
                        self.macro_types(file, m);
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
            DeclKind::Macro(m) => self.macro_types(file, m),
            DeclKind::Func(f) => {
                self.note_generics(&f.generics);
                if let Some(body) = &f.body {
                    self.local_types(file, None, &body.stmts);
                }
                let def = func_def(file, decl, f, None, &Generics::default());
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
                    self.local_types_in(file, None, binding.init.as_ref());
                    for body in binding.accessors.iter().filter_map(|a| a.body.as_ref()) {
                        self.local_types(file, None, &body.stmts);
                    }
                    let mut name: Str = Rc::from(name);
                    if let Some(first) = self.vars.get(&name) {
                        let first = (first.file, first.private);
                        match homonym_key(
                            &mut self.homonyms.vars,
                            &name,
                            Some(first),
                            file,
                            is_private(decl),
                        ) {
                            Some(key) => name = key,
                            None => continue,
                        }
                    }
                    self.vars.insert(
                        Rc::clone(&name),
                        Rc::new(GlobalVar {
                            computed: binding.is_computed().then(|| {
                                Rc::new(ComputedDef {
                                    name: Rc::clone(&name),
                                    binding: Rc::new(binding.clone()),
                                    ty: declared_type(binding),
                                    owner: Rc::from(""),
                                    is_static: false,
                                    builder: decl.has_attr("ViewBuilder"),
                                    file,
                                })
                            }),
                            name,
                            init: binding.init.clone().map(Rc::new),
                            ty: declared_type(binding),
                            private: is_private(decl),
                            file,
                            span: binding.span,
                        }),
                    );
                }
            }
            DeclKind::TypeAlias(a) => {
                let mut name: Str = Rc::from(a.name.as_str());
                if self.aliases.contains_key(&name) || self.homonyms.aliases.contains_key(&name) {
                    match homonym_key(
                        &mut self.homonyms.aliases,
                        &name,
                        self.alias_files.get(&name).copied(),
                        file,
                        is_private(decl),
                    ) {
                        Some(key) => name = key,
                        None => return,
                    }
                }
                self.alias_files
                    .insert(Rc::clone(&name), (file, is_private(decl)));
                if let ast::TypeKind::Composition(parts) = &a.ty.kind {
                    let parts = parts.iter().filter_map(ast::Type::dotted_name);
                    self.compositions.insert(
                        Rc::clone(&name),
                        parts.map(|p| Str::from(p.as_str())).collect(),
                    );
                }
                self.aliases.insert(name, Ty::from_ast(&a.ty));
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
        let mut name: Str = match parent {
            Some(p) => Rc::from(format!("{p}.{}", t.name.name)),
            None => Rc::from(t.name.as_str()),
        };
        let private = is_private(decl);
        let first = self
            .types
            .get(&name)
            .filter(|b| b.declared)
            .map(|b| (b.file, b.private));
        // A `private struct Section` hides SwiftUI's in its own file only.
        let hides = parent.is_none() && private && swiftpeek_api::api().get(&name).is_some();
        if first.is_some() || hides {
            if parent.is_some() {
                return; // duplicate declaration: the first one wins (index: `decl.duplicate`).
            }
            match homonym_key(&mut self.homonyms.types, &name, first, file, private) {
                Some(key) => name = key,
                None => return,
            }
        }
        self.note_generics(&t.generics);
        let generics = Generics::default().with(&t.generics, &t.requirements);
        let builder = self
            .types
            .entry(Rc::clone(&name))
            .or_insert_with(|| TypeBuilder::new(file, decl.span));
        builder.kind = t.kind;
        builder.declared = true;
        builder.private = private;
        builder.generics = generics;
        builder.property_wrapper = decl.attrs.iter().any(|a| a.name.name == "propertyWrapper");
        builder.model = decl.attrs.iter().any(|a| a.name.name == "Model");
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
        let written = crate::eval::strip_module(t.name.name.as_str());
        // `extension [Mail]`, `extension Array where Element == Mail`.
        let element = array_element(written, t);
        let written = if element.is_some() { "Array" } else { written };
        // `extension NSNotification.Name`: an alias stands for the type it names.
        let target = match written.split_once('.') {
            Some((head, rest)) => self.alias_target(head).map(|t| format!("{t}.{rest}")),
            None => self.alias_target(written),
        };
        let written = target.as_deref().unwrap_or(written);
        // `extension Category` may name a nested type; prefer an exact match, then a type of
        // the system (`extension Color` next to a `Theme.Color`), then a unique nested type
        // with that last component.
        let target: Str = if let Some(key) = self.top_key(written, file) {
            key
        } else if swiftpeek_api::api().get(written).is_some()
            || crate::eval::STD_TYPES.contains(&written)
        {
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
        for m in &t.members {
            if let DeclKind::Var(v) = &m.kind
                && (is_private(m) || is_private(decl))
                && (m.has_modifier("static") || m.has_modifier("class"))
            {
                for name in v.bindings.iter().filter_map(|b| b.pattern.binding_name()) {
                    self.private_statics
                        .insert((Rc::clone(&target), Rc::from(name), file));
                }
            }
        }
        let Some(element) = element else {
            self.members(file, &target, &t.members, is_protocol, false);
            return;
        };
        // `static var samples` of `[Mail]` and of `[User]` are not the same.
        let arrays: Str = Rc::from(format!("[{element}]"));
        for m in &t.members {
            let of_type = m.has_modifier("static") || m.has_modifier("class");
            if of_type {
                (self.types.entry(Rc::clone(&arrays)))
                    .or_insert_with(|| TypeBuilder::new(file, decl.span));
            }
            let owner = if of_type { &arrays } else { &target };
            self.member(file, owner, m, false, false);
        }
    }

    /// The type the alias `name` stands for, unless a type has that name.
    fn alias_target(&self, name: &str) -> Option<String> {
        if self.types.contains_key(name) {
            return None;
        }
        match self.aliases.get(name)? {
            Ty::Named { name: target, .. } if target != name => {
                Some(crate::eval::strip_module(target).to_owned())
            }
            _ => None,
        }
    }

    /// The key of the project type `name` (dotted or not) means in `file`.
    fn top_key(&self, name: &str, file: FileId) -> Option<Str> {
        let (head, rest) = name
            .split_once('.')
            .map_or((name, None), |(h, r)| (h, Some(r)));
        if let Some(list) = self.homonyms.types.get(head)
            && let Some(key) = pick(list, file, &self.files)
        {
            let full = match rest {
                Some(rest) => format!("{key}.{rest}"),
                None => key.to_string(),
            };
            return self
                .types
                .get_key_value(full.as_str())
                .map(|(k, _)| Rc::clone(k));
        }
        self.types.get_key_value(name).map(|(k, _)| Rc::clone(k))
    }

    fn note_generics(&mut self, params: &[ast::GenericParam]) {
        for g in params {
            self.scoped_names.insert(Rc::from(g.name.as_str()));
        }
    }

    /// Types declared in the closures of a macro (`#Preview { struct Host: View { … } … }`).
    fn macro_types(&mut self, file: FileId, m: &ast::MacroExpansion) {
        for t in &m.trailing {
            self.local_types(file, None, &t.closure.body);
        }
    }

    /// Declares the types written inside a body, at any depth ([`LocalTypes`]). They are
    /// members of a nameless frame nested in `owner`, so that they see each other and the
    /// members of `owner`; the body names them through its scope (`Interp::exec_decl`).
    fn local_types(&mut self, file: FileId, owner: Option<&Str>, stmts: &[Stmt]) {
        let mut found = LocalTypes::default();
        for s in stmts {
            found.visit_stmt(s);
        }
        self.declare_locals(file, owner, found);
    }

    /// [`Self::local_types`] of the closures in an initial value.
    fn local_types_in(&mut self, file: FileId, owner: Option<&Str>, value: Option<&ast::Expr>) {
        let Some(value) = value else { return };
        let mut found = LocalTypes::default();
        found.visit_expr(value);
        self.declare_locals(file, owner, found);
    }

    fn declare_locals(&mut self, file: FileId, owner: Option<&Str>, found: LocalTypes) {
        self.scoped_names.extend(found.names);
        for (block, d) in found.types {
            let DeclKind::Type(t) = &d.kind else { continue };
            let dot = if owner.is_some() { "." } else { "" };
            let prefix = owner.map_or("", |o| &**o);
            let frame_at = |at: u32| format!("{prefix}{dot}{HOMONYM}{file}{at:010}");
            let mut frame = frame_at(block);
            if self
                .types
                .contains_key(&*format!("{frame}.{}", t.name.name))
            {
                // The same name in two closures of a statement.
                frame = frame_at(d.span.start);
            }
            let frame: Str = Rc::from(frame);
            self.types.entry(Rc::clone(&frame)).or_insert_with(|| {
                let mut b = TypeBuilder::new(file, d.span);
                b.parent = owner.cloned();
                b
            });
            self.type_decl(file, &d, t, Some(&frame));
            self.scoped_names.insert(Rc::from(t.name.as_str()));
            self.locals.insert(
                (file, d.span.start),
                Rc::from(format!("{frame}.{}", t.name.name)),
            );
        }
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
                    self.local_types_in(file, Some(owner), binding.init.as_ref());
                    for a in &binding.accessors {
                        if let Some(body) = &a.body {
                            self.local_types(file, Some(owner), &body.stmts);
                        }
                    }
                    let Some(b) = self.types.get_mut(owner) else {
                        return;
                    };
                    let written = declared_type(binding);
                    let ty = written.clone().map(|t| b.generics.apply(t));
                    let written = written.filter(|_| !b.generics.0.is_empty());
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
                            attrs: m.attrs.iter().cloned().map(Rc::new).collect(),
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
                        // `@FocusState var focused: Bool` starts as `false`.
                        let focus_flag = binding.init.is_none()
                            && matches!(&wrapper_attr, Some((Wrapper::FocusState, _)))
                            && ty.as_ref().and_then(Ty::name) == Some("Bool");
                        let init = if focus_flag {
                            Some(Rc::new(ast::Expr {
                                kind: ast::ExprKind::Bool(false),
                                span: binding.span,
                            }))
                        } else {
                            binding.init.clone().map(Rc::new)
                        };
                        b.stored.push(Rc::new(StoredProp {
                            name,
                            is_let: v.mutability == ast::Mutability::Let,
                            ty,
                            written,
                            init,
                            // The default of an `@Entry` is read, not stored.
                            lazy: (m.has_modifier("lazy") || m.has_attr("Entry"))
                                && binding.init.is_some(),
                            wrapper: wrapper_attr.as_ref().map(|(w, _)| *w),
                            wrapper_attr: wrapper_attr.map(|(_, a)| a),
                            observers: has_observers.then(|| Rc::new(binding.clone())),
                            builder: m.attrs.iter().any(|a| a.name.name == "ViewBuilder"),
                            other_attrs: m
                                .attrs
                                .iter()
                                .filter(|a| Wrapper::from_attr(&a.name.name).is_none())
                                .map(|a| Rc::new(a.clone()))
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
                self.note_generics(&f.generics);
                if let Some(body) = &f.body {
                    self.local_types(file, Some(owner), &body.stmts);
                }
                let Some(b) = self.types.get_mut(owner) else {
                    return;
                };
                let def = func_def(file, m, f, Some(owner), &b.generics);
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
                self.note_generics(&i.generics);
                if let Some(body) = &i.body {
                    self.local_types(file, Some(owner), &body.stmts);
                }
                if let Some(b) = self.types.get_mut(owner) {
                    let generics = b.generics.with(&i.generics, &i.requirements);
                    let def = Rc::new(InitDef {
                        decl: Rc::new(i.clone()),
                        params: param_specs(&i.params, &generics),
                        owner: Rc::clone(owner),
                        file,
                        span: m.span,
                    });
                    b.inits.push(def);
                    if in_body {
                        b.init_in_body = true;
                    }
                }
            }
            DeclKind::Subscript(s) => {
                if let Some(b) = self.types.get_mut(owner) {
                    let generics = b.generics.with(&s.generics, &[]);
                    let def = Rc::new(SubscriptDef {
                        decl: Rc::new(s.clone()),
                        params: param_specs(&s.params, &generics),
                        owner: Rc::clone(owner),
                        file,
                    });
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
                                let label = p
                                    .label
                                    .as_ref()
                                    .map(|l| l.name.clone())
                                    .filter(|l| l != "_");
                                let name = label.clone().unwrap_or_else(|| i.to_string());
                                ParamSpec {
                                    default: p.default.as_ref().map(|_| "default".to_owned()),
                                    ..ParamSpec::new(label.as_deref(), &name, Ty::from_ast(&p.ty))
                                }
                            })
                            .collect()
                    });
                    b.cases.push(Rc::new(CaseDef {
                        name: Rc::from(e.name.as_str()),
                        params,
                        raw: e.raw_value.clone().map(Rc::new),
                        defaults: e
                            .params
                            .iter()
                            .flatten()
                            .map(|p| p.default.clone().map(Rc::new))
                            .collect(),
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

    /// Makes the types of signatures and properties absolute. `Variant` written in `TierBadge`
    /// means `TierBadge.Variant` for every caller, whatever the caller calls `Variant`.
    fn absolute_types(&mut self) {
        // Names that may mean something else than a top-level type.
        let mut relative: BTreeSet<Str> = BTreeSet::new();
        for key in self.types.keys().chain(self.aliases.keys()) {
            if let Some((_, last)) = key.rsplit_once('.') {
                relative.insert(Rc::from(last));
            }
        }
        relative.extend(self.homonyms.types.keys().cloned());
        relative.extend(self.homonyms.aliases.keys().cloned());
        if relative.is_empty() {
            return;
        }
        // What a nested alias stands for is written in the scope of its owner
        // (`typealias Metadata = [String: Value]` in `Store` is `[String: Store.Value]`).
        let names: BTreeSet<Str> = self.types.keys().cloned().collect();
        let mut targets = Vec::new();
        for (key, target) in &self.aliases {
            let Some((owner, _)) = key.rsplit_once('.') else {
                continue;
            };
            let Some(file) = self.types.get(owner).map(|t| t.file) else {
                continue;
            };
            let fixed = crate::infer::map_named(target, &mut |name| {
                let head = name.split('.').next().unwrap_or(name);
                relative
                    .contains(head)
                    .then(|| self.absolute_name(name, Some(owner), file, &names, 0))
                    .flatten()
            });
            if let Some(t) = fixed {
                targets.push((Rc::clone(key), t));
            }
        }
        self.aliases.extend(targets);
        let mut types = std::mem::take(&mut self.types);
        let mut funcs = std::mem::take(&mut self.funcs);
        let mut vars = std::mem::take(&mut self.vars);
        let absolute = |ty: &Ty, owner: Option<&str>, file: FileId| {
            crate::infer::map_named(ty, &mut |name| {
                let head = name.split('.').next().unwrap_or(name);
                if !relative.contains(head) {
                    return None;
                }
                self.absolute_name(name, owner, file, &names, 0)
            })
        };
        let fix = |ty: &mut Option<Ty>, owner: Option<&str>, file: FileId| {
            if let Some(t) = ty.as_ref().and_then(|t| absolute(t, owner, file)) {
                *ty = Some(t);
            }
        };
        let fix_params = |params: &mut [ParamSpec], owner: Option<&str>, file: FileId| {
            for p in params {
                if let Some(t) = absolute(&p.ty, owner, file) {
                    p.ty = t;
                }
            }
        };
        for (name, b) in &mut types {
            let owner = Some(&**name);
            for p in b.stored.iter_mut().filter_map(Rc::get_mut) {
                fix(&mut p.ty, owner, p.file);
                fix(&mut p.written, owner, p.file);
            }
            for i in b.inits.iter_mut().filter_map(Rc::get_mut) {
                fix_params(&mut i.params, owner, i.file);
            }
            for c in b.cases.iter_mut().filter_map(Rc::get_mut) {
                if let Some(params) = &mut c.params {
                    fix_params(params, owner, c.file);
                }
            }
            let members = b.members.values_mut().chain(b.statics.values_mut());
            for m in members.flatten() {
                match m {
                    Member::Computed(c) => {
                        if let Some(c) = Rc::get_mut(c) {
                            fix(&mut c.ty, owner, c.file);
                        }
                    }
                    Member::Method(f) => {
                        if let Some(f) = Rc::get_mut(f) {
                            fix(&mut f.result, owner, f.file);
                            fix_params(&mut f.params, owner, f.file);
                        }
                    }
                    Member::Subscript(s) => {
                        if let Some(s) = Rc::get_mut(s) {
                            fix_params(&mut s.params, owner, s.file);
                        }
                    }
                    Member::StaticVar(v) => {
                        if let Some(v) = Rc::get_mut(v) {
                            fix(&mut v.ty, owner, v.file);
                        }
                    }
                }
            }
        }
        for f in funcs.values_mut().flatten().filter_map(Rc::get_mut) {
            fix(&mut f.result, None, f.file);
            fix_params(&mut f.params, None, f.file);
        }
        for v in vars.values_mut().filter_map(Rc::get_mut) {
            fix(&mut v.ty, None, v.file);
        }
        self.types = types;
        self.funcs = funcs;
        self.vars = vars;
    }

    /// What `name`, written in `owner` (in `file`), means if that is not the top-level type of
    /// the same name.
    fn absolute_name(
        &self,
        name: &str,
        owner: Option<&str>,
        file: FileId,
        types: &BTreeSet<Str>,
        depth: u8,
    ) -> Option<Ty> {
        if depth > 8 || crate::eval::strip_module(name).len() != name.len() {
            return None;
        }
        let mut scope = owner;
        while let Some(s) = scope {
            let nested = format!("{s}.{name}");
            if types.contains(nested.as_str()) {
                return Some(Ty::named(&nested));
            }
            if let Some(target) = self.aliases.get(nested.as_str()) {
                let mapped = crate::infer::map_named(target, &mut |n| {
                    (n != name)
                        .then(|| self.absolute_name(n, Some(s), file, types, depth + 1))
                        .flatten()
                });
                return Some(mapped.unwrap_or_else(|| target.clone()));
            }
            scope = s.rsplit_once('.').map(|(h, _)| h);
        }
        let (head, rest) = name
            .split_once('.')
            .map_or((name, None), |(h, r)| (h, Some(r)));
        if let Some(list) = self.homonyms.types.get(head)
            && let Some(key) = pick(list, file, &self.files)
            && **key != *head
        {
            let key = rest.map_or_else(|| key.to_string(), |rest| format!("{key}.{rest}"));
            return Some(Ty::named(&key));
        }
        if let Some(list) = self.homonyms.aliases.get(name)
            && let Some(key) = pick(list, file, &self.files)
        {
            return self.aliases.get(key).cloned();
        }
        None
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
            && let Some(resolved) = self.resolve_from(first, b.parent.as_deref(), b.file)
            && self
                .types
                .get(&resolved)
                .is_some_and(|t| t.kind == TypeDeclKind::Class)
            && let Some(sup) = self.freeze(&resolved, done, visiting)
        {
            stored.extend(sup.stored.iter().cloned());
            superclass = Some(resolved);
        }
        stored.extend(b.stored.iter().map(|p| self.with_custom_wrapper(p, name)));

        let conformances = self.conformances(b, superclass.as_ref(), done);
        // A shape is a view too (it fills itself with the foreground style).
        let is_view = conformances.iter().any(|c| {
            matches!(
                &**c,
                "View"
                    | "Shape"
                    | "InsettableShape"
                    | "UIViewRepresentable"
                    | "UIViewControllerRepresentable"
            )
        });
        let raw_type = if b.kind == TypeDeclKind::Enum {
            b.inherits
                .iter()
                .find(|i| {
                    matches!(
                        &***i,
                        "String"
                            | "Int"
                            | "Double"
                            | "Character"
                            | "Float"
                            | "CGFloat"
                            | "UInt"
                            | "Int8"
                            | "Int16"
                            | "Int32"
                            | "Int64"
                            | "UInt8"
                            | "UInt16"
                            | "UInt32"
                            | "UInt64"
                    )
                })
                .cloned()
        } else {
            None
        };
        let is_model = b.model
            || superclass
                .as_ref()
                .and_then(|s| done.get(s))
                .is_some_and(|s| s.is_model);
        let reads_environment = stored.iter().any(|p| {
            matches!(
                p.wrapper,
                Some(Wrapper::Environment | Wrapper::Query | Wrapper::Custom)
            )
        });
        let short: Str = Rc::from(&*display_name(name.rsplit('.').next().unwrap_or(name)));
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
            own_inits: b.init_in_body,
            cases: b.cases.clone(),
            raw_type,
            is_view,
            is_property_wrapper: b.property_wrapper,
            is_model,
            reads_environment,
            private: b.private,
            generics: b
                .generics
                .0
                .iter()
                .rev()
                .map(|(n, _)| Rc::clone(n))
                .collect(),
        });
        done.insert(Rc::clone(name), Rc::clone(&def));
        Some(def)
    }

    /// `prop` with [`Wrapper::Custom`] when one of its attributes names a property wrapper of
    /// the project.
    fn with_custom_wrapper(&self, prop: &Rc<StoredProp>, owner: &Str) -> Rc<StoredProp> {
        if prop.wrapper.is_some() {
            return Rc::clone(prop);
        }
        let custom = prop.other_attrs.iter().find(|a| {
            self.resolve_from(&a.name.name, Some(owner), prop.file)
                .and_then(|k| self.types.get(&k))
                .is_some_and(|t| t.declared && t.property_wrapper)
        });
        match custom {
            Some(attr) => Rc::new(StoredProp {
                wrapper: Some(Wrapper::Custom),
                wrapper_attr: Some(Rc::clone(attr)),
                ..(**prop).clone()
            }),
            None => Rc::clone(prop),
        }
    }

    /// Resolves a type name written inside `context` (in `file`) to a project type.
    fn resolve_from(&self, name: &str, context: Option<&str>, file: FileId) -> Option<Str> {
        let mut ctx = context.map(str::to_owned);
        while let Some(c) = ctx {
            let candidate = format!("{c}.{name}");
            if let Some((k, _)) = self.types.get_key_value(candidate.as_str()) {
                return Some(Rc::clone(k));
            }
            ctx = c.rsplit_once('.').map(|(h, _)| h.to_owned());
        }
        self.top_key(name, file)
    }

    fn conformances(
        &self,
        b: &TypeBuilder,
        superclass: Option<&Str>,
        done: &BTreeMap<Str, Rc<TypeDef>>,
    ) -> Vec<Str> {
        let api = swiftpeek_api::api();
        let mut out: Vec<Str> = Vec::new();
        let mut queue: Vec<(Str, Option<Str>, FileId)> = b
            .inherits
            .iter()
            .map(|i| (Rc::clone(i), b.parent.clone(), b.file))
            .collect();
        if b.model {
            for c in ["PersistentModel", "Observable", "Identifiable", "Hashable"] {
                queue.push((Str::from(c), None, b.file));
            }
        }
        if let Some(sup) = superclass.and_then(|s| done.get(s)) {
            for c in &sup.conformances {
                queue.push((Rc::clone(c), None, b.file));
            }
        }
        let mut i = 0;
        while let Some((name, ctx, file)) = queue.get(i).cloned() {
            i += 1;
            let plain = crate::eval::strip_module(&name);
            let resolved = self
                .resolve_from(plain, ctx.as_deref(), file)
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
                    queue.push((Rc::clone(parent), t.parent.clone(), t.file));
                }
            } else {
                out.push(Rc::clone(&resolved));
                // `struct Intro: StoryView` with `typealias StoryView = Story & View`.
                for part in self.compositions.get(&resolved).into_iter().flatten() {
                    queue.push((Rc::clone(part), None, file));
                }
                for a in api.ancestors(&resolved).into_iter().skip(1) {
                    queue.push((Rc::from(a), None, file));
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
            model: false,
            private: false,
            generics: Generics::default(),
        }
    }
}

/// The type a variable declares, or the one its initial value spells out: `var ids =
/// [Item.ID]()` is a `[Item.ID]`.
pub(crate) fn declared_type(binding: &ast::VarBinding) -> Option<Ty> {
    if let Some(t) = &binding.ty {
        return Some(Ty::from_ast(t));
    }
    let ast::ExprKind::Call(call) = &binding.init.as_ref()?.kind else {
        return None;
    };
    match type_expr(&call.callee)? {
        t @ (Ty::Array(_) | Ty::Dict(..)) => Some(t),
        t @ Ty::Named { .. } if t.name() == Some("Set") => Some(t),
        _ => None,
    }
}

/// A type written as an expression (`[Item.ID]` parses as a literal when the name is
/// qualified).
pub(crate) fn type_expr(e: &ast::Expr) -> Option<Ty> {
    let capitalized = |n: &str| n.starts_with(char::is_uppercase);
    match &e.kind {
        ast::ExprKind::Type(t) => Some(Ty::from_ast(t)),
        ast::ExprKind::Ident(n) if capitalized(n) => Some(Ty::named(n)),
        ast::ExprKind::Member { base, name } if capitalized(&name.name) => {
            let base = type_expr(base)?;
            Some(Ty::named(&format!("{}.{}", base.name()?, name.name)))
        }
        ast::ExprKind::Array(items) => match items.as_slice() {
            [t] => Some(Ty::Array(Box::new(type_expr(t)?))),
            _ => None,
        },
        ast::ExprKind::Dict(pairs) => match pairs.as_slice() {
            [(k, v)] => Some(Ty::Dict(Box::new(type_expr(k)?), Box::new(type_expr(v)?))),
            _ => None,
        },
        _ => None,
    }
}

/// A local function (declared in a body).
pub(crate) fn local_func_def(file: FileId, decl: &Decl, f: &ast::FuncDecl) -> Rc<FuncDef> {
    func_def(file, decl, f, None, &Generics::default())
}

fn func_def(
    file: FileId,
    decl: &Decl,
    f: &ast::FuncDecl,
    owner: Option<&Str>,
    generics: &Generics,
) -> Rc<FuncDef> {
    let generics = generics.with(&f.generics, &f.requirements);
    // The protocol requirements declared `@ViewBuilder`: `ViewModifier.body(content:)` and
    // `makeBody(configuration:)` of the style protocols.
    let implicit_builder = owner.is_some()
        && match (f.name.as_str(), f.params.as_slice()) {
            ("body", [p]) => p.call_label() == Some("content"),
            ("makeBody", [p]) => p.call_label() == Some("configuration"),
            _ => false,
        };
    Rc::new(FuncDef {
        name: Rc::from(f.name.as_str()),
        decl: Rc::new(f.clone()),
        params: param_specs(&f.params, &generics),
        result: f.result.as_ref().map(|t| generics.apply(Ty::from_ast(t))),
        owner: owner.cloned(),
        is_static: decl.has_modifier("static") || decl.has_modifier("class"),
        is_mutating: decl.has_modifier("mutating"),
        builder: decl.has_attr("ViewBuilder") || implicit_builder,
        generics: f
            .generics
            .iter()
            .map(|g| Rc::from(g.name.as_str()))
            .collect(),
        file,
        span: decl.span,
    })
}
