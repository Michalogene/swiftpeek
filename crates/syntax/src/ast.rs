//! The typed Swift AST produced by lowering the tree-sitter CST.
//!
//! Design rules:
//! - Every node carries a [`Span`] (byte offsets into the file it came from).
//! - The AST is *total*: syntax errors become [`DeclKind::Error`], [`StmtKind::Error`],
//!   [`ExprKind::Error`], [`PatternKind::Error`] or [`TypeKind::Error`] nodes, and valid syntax
//!   that the lowering does not model becomes an `Unsupported` node; the healthy parts of a
//!   half-typed file are always kept.
//! - Names are stored without backticks; literals keep their source spelling so that the
//!   interpreter decides how to evaluate them.
//! - No tree-sitter type appears here (ADR-0002).

use std::sync::Arc;

use crate::Span;

/// An identifier with its span. Backticks (`` `default` ``) are removed.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Ident {
    /// The name.
    pub name: String,
    /// Where it was written.
    pub span: Span,
}

impl Ident {
    /// The name as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.name
    }
}

/// A whole source file: top-level statements and declarations in source order.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceFile {
    /// Top-level items (declarations are wrapped in [`StmtKind::Decl`]).
    pub items: Vec<Stmt>,
    /// The whole file.
    pub span: Span,
}

impl SourceFile {
    /// Top-level declarations, in source order (declarations inside `#if` clauses included).
    pub fn decls(&self) -> impl Iterator<Item = &Decl> {
        let mut out = Vec::new();
        collect_stmt_decls(&self.items, &mut out);
        out.into_iter()
    }
}

fn collect_stmt_decls<'a>(stmts: &'a [Stmt], out: &mut Vec<&'a Decl>) {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Decl(decl) => out.push(decl),
            StmtKind::IfConfig(config) => {
                for clause in &config.clauses {
                    collect_stmt_decls(&clause.items, out);
                }
            }
            _ => {}
        }
    }
}

/// A `{ … }` block of statements.
///
/// The bodies of functions, initializers and accessors are shared (`Arc`): a program keeps its own
/// copy of the declarations of every file, prelude included, but not of what they contain.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// Statements in order.
    pub stmts: Vec<Stmt>,
    /// The block, braces included when present.
    pub span: Span,
}

/// An attribute such as `@State`, `@Environment(\.dismiss)` or `@available(iOS 17, *)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    /// Attribute name without `@` (may be dotted, e.g. `SwiftUI.State`).
    pub name: Ident,
    /// Arguments, when the attribute has parentheses. Arguments that are not expressions
    /// (`iOS 17`, `*`) are [`ExprKind::Unsupported`] nodes covering their text.
    pub args: Option<Vec<Arg>>,
    /// The whole attribute.
    pub span: Span,
}

// ---------------------------------------------------------------------------------------------
// Declarations
// ---------------------------------------------------------------------------------------------

/// A declaration with its attributes and modifiers.
#[derive(Debug, Clone, PartialEq)]
pub struct Decl {
    /// Attributes in source order (`@State`, `@MainActor`, `@Previewable`, …).
    pub attrs: Vec<Attribute>,
    /// Modifiers in source order, spelled without spaces (`private`, `private(set)`, `static`,
    /// `final`, `override`, `mutating`, `nonisolated(unsafe)`, `weak`, `lazy`, …).
    pub modifiers: Vec<String>,
    /// What is declared.
    pub kind: DeclKind,
    /// The whole declaration.
    pub span: Span,
}

impl Decl {
    /// `true` if the declaration has the attribute `@name` (last dotted component compared).
    #[must_use]
    pub fn has_attr(&self, name: &str) -> bool {
        self.attr(name).is_some()
    }

    /// The attribute `@name`, if present (last dotted component compared).
    #[must_use]
    pub fn attr(&self, name: &str) -> Option<&Attribute> {
        self.attrs
            .iter()
            .find(|a| a.name.name.rsplit('.').next() == Some(name))
    }

    /// `true` if the declaration has the modifier `m` (exact spelling).
    #[must_use]
    pub fn has_modifier(&self, m: &str) -> bool {
        self.modifiers.iter().any(|x| x == m)
    }

    /// The declared name, when the declaration has a single one.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        match &self.kind {
            DeclKind::Type(t) => Some(t.name.as_str()),
            DeclKind::Func(f) => Some(f.name.as_str()),
            DeclKind::TypeAlias(t) => Some(t.name.as_str()),
            DeclKind::AssociatedType(t) => Some(t.name.as_str()),
            DeclKind::Var(v) => match v.bindings.as_slice() {
                [binding] => binding.pattern.binding_name(),
                _ => None,
            },
            DeclKind::Init(_) => Some("init"),
            DeclKind::Deinit(_) => Some("deinit"),
            DeclKind::Subscript(_) => Some("subscript"),
            DeclKind::Import(i) => i.path.first().map(Ident::as_str),
            DeclKind::Operator(o) => Some(&o.name),
            DeclKind::Macro(m) => Some(m.name.as_str()),
            DeclKind::EnumCase(_)
            | DeclKind::IfConfig(_)
            | DeclKind::CompilerDiagnostic { .. }
            | DeclKind::Unsupported(_)
            | DeclKind::Error => None,
        }
    }
}

/// The kinds of declarations.
#[derive(Debug, Clone, PartialEq)]
pub enum DeclKind {
    /// `import SwiftUI`, `import struct Foo.Bar`.
    Import(ImportDecl),
    /// `struct`, `class`, `enum`, `actor`, `extension`, `protocol`.
    Type(TypeDecl),
    /// `let` / `var` (stored, computed, observed; one or more bindings).
    Var(VarDecl),
    /// `func` (including operator functions and protocol requirements without body).
    Func(FuncDecl),
    /// `init`.
    Init(InitDecl),
    /// `deinit`.
    Deinit(Option<Block>),
    /// `subscript`.
    Subscript(SubscriptDecl),
    /// `case a, b(Int)` inside an enum.
    EnumCase(Vec<EnumCaseElement>),
    /// `typealias`.
    TypeAlias(TypeAliasDecl),
    /// `associatedtype` inside a protocol.
    AssociatedType(AssociatedTypeDecl),
    /// `infix operator ** : MultiplicationPrecedence`.
    Operator(OperatorDecl),
    /// A freestanding macro in member position (`#Preview` inside a type is invalid Swift, but
    /// other declaration macros may appear there).
    Macro(MacroExpansion),
    /// `#if … #elseif … #else … #endif` around member declarations.
    IfConfig(IfConfig<Decl>),
    /// `#warning("…")` / `#error("…")`.
    CompilerDiagnostic {
        /// `true` for `#error`.
        is_error: bool,
        /// The message text.
        message: String,
    },
    /// Valid syntax the lowering does not model (the string is the CST kind).
    Unsupported(String),
    /// Broken syntax.
    Error,
}

/// `import [kind] A.B.C`.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportDecl {
    /// Import kind for scoped imports (`struct`, `func`, …).
    pub kind: Option<String>,
    /// Module path; the first component is the module.
    pub path: Vec<Ident>,
}

impl ImportDecl {
    /// The imported module (first path component), if any.
    #[must_use]
    pub fn module(&self) -> Option<&str> {
        self.path.first().map(Ident::as_str)
    }
}

/// The keyword of a nominal type declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypeDeclKind {
    /// `struct`.
    Struct,
    /// `class`.
    Class,
    /// `enum`.
    Enum,
    /// `actor`.
    Actor,
    /// `extension`.
    Extension,
    /// `protocol`.
    Protocol,
}

impl TypeDeclKind {
    /// The Swift keyword.
    #[must_use]
    pub fn keyword(self) -> &'static str {
        match self {
            Self::Struct => "struct",
            Self::Class => "class",
            Self::Enum => "enum",
            Self::Actor => "actor",
            Self::Extension => "extension",
            Self::Protocol => "protocol",
        }
    }
}

/// A type declaration (or an extension).
#[derive(Debug, Clone, PartialEq)]
pub struct TypeDecl {
    /// Keyword.
    pub kind: TypeDeclKind,
    /// Declared name; for an extension, the extended type spelled without generic arguments
    /// (`Foo.Bar`).
    pub name: Ident,
    /// Generic parameters.
    pub generics: Vec<GenericParam>,
    /// Inherited types / conformances (for an extension: the added conformances).
    pub inherits: Vec<Type>,
    /// `where` requirements.
    pub requirements: Vec<Requirement>,
    /// Member declarations.
    pub members: Vec<Decl>,
}

impl TypeDecl {
    /// `true` if the type lists `name` among its inherited types (last component compared).
    #[must_use]
    pub fn inherits_from(&self, name: &str) -> bool {
        self.inherits.iter().any(|t| t.last_name() == Some(name))
    }
}

/// A generic parameter `T`, `T: View` or `each T`.
#[derive(Debug, Clone, PartialEq)]
pub struct GenericParam {
    /// Parameter name.
    pub name: Ident,
    /// Conformance constraint after `:`.
    pub constraint: Option<Type>,
    /// `true` for a parameter pack (`each T`).
    pub is_pack: bool,
}

/// A `where` requirement.
#[derive(Debug, Clone, PartialEq)]
pub struct Requirement {
    /// The constrained type (`T`, `T.Body`).
    pub subject: Type,
    /// Conformance (`T: P`) or same-type (`T == U`).
    pub kind: RequirementKind,
}

/// The two kinds of `where` requirements.
#[derive(Debug, Clone, PartialEq)]
pub enum RequirementKind {
    /// `T: P`.
    Conforms(Type),
    /// `T == U`.
    SameType(Type),
}

/// `let` or `var`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mutability {
    /// `let`.
    Let,
    /// `var`.
    Var,
}

impl Mutability {
    /// The keyword.
    #[must_use]
    pub fn keyword(self) -> &'static str {
        match self {
            Self::Let => "let",
            Self::Var => "var",
        }
    }
}

/// A `let` / `var` declaration with one or more bindings.
#[derive(Debug, Clone, PartialEq)]
pub struct VarDecl {
    /// `let` or `var`.
    pub mutability: Mutability,
    /// `var a = 1, b = 2` has two bindings.
    pub bindings: Vec<VarBinding>,
}

/// One binding of a variable declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct VarBinding {
    /// The bound pattern (usually [`PatternKind::Binding`]).
    pub pattern: Pattern,
    /// Type annotation.
    pub ty: Option<Type>,
    /// Initial value.
    pub init: Option<Expr>,
    /// Accessors: a computed property has `get` (and maybe `set`); an observed one has
    /// `willSet` / `didSet`; a protocol requirement has bodiless `get` / `set`.
    pub accessors: Vec<Accessor>,
    /// The binding.
    pub span: Span,
}

impl VarBinding {
    /// `true` for a computed property (has a `get` accessor with a body).
    #[must_use]
    pub fn is_computed(&self) -> bool {
        self.accessors
            .iter()
            .any(|a| a.kind == AccessorKind::Get && a.body.is_some())
    }
}

/// Kinds of property accessors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccessorKind {
    /// `get` (also the shorthand `var x: T { … }`).
    Get,
    /// `set`.
    Set,
    /// `_modify` / `modify`.
    Modify,
    /// `willSet`.
    WillSet,
    /// `didSet`.
    DidSet,
}

impl AccessorKind {
    /// The keyword.
    #[must_use]
    pub fn keyword(self) -> &'static str {
        match self {
            Self::Get => "get",
            Self::Set => "set",
            Self::Modify => "modify",
            Self::WillSet => "willSet",
            Self::DidSet => "didSet",
        }
    }
}

/// A property or subscript accessor.
#[derive(Debug, Clone, PartialEq)]
pub struct Accessor {
    /// Which accessor.
    pub kind: AccessorKind,
    /// Explicit parameter name (`set(v)`, `didSet(old)`).
    pub param: Option<Ident>,
    /// Effects (`get async throws`).
    pub effects: Effects,
    /// Body; `None` for a protocol requirement.
    pub body: Option<Arc<Block>>,
    /// The accessor.
    pub span: Span,
}

/// `async` / `throws` effects of a function, closure, accessor or function type.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Effects {
    /// `async`.
    pub is_async: bool,
    /// `throws`, `throws(E)` or `rethrows`.
    pub throws: Option<Throws>,
}

/// The throwing behaviour of a function.
#[derive(Debug, Clone, PartialEq)]
pub enum Throws {
    /// `throws`.
    Untyped,
    /// `throws(E)`.
    Typed(Box<Type>),
    /// `rethrows`.
    Rethrows,
}

/// A function parameter (also used for closure and subscript parameters).
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    /// External label as written (`_` included); `None` when only one name is written.
    pub external: Option<Ident>,
    /// Internal name.
    pub name: Ident,
    /// Type; `None` for untyped closure parameters.
    pub ty: Option<Type>,
    /// Parameter modifiers and attributes (`inout`, `borrowing`, `consuming`, `@escaping`, …).
    pub modifiers: Vec<String>,
    /// `T...`.
    pub variadic: bool,
    /// Default value.
    pub default: Option<Expr>,
    /// The parameter.
    pub span: Span,
}

impl Param {
    /// The argument label used at call sites: `None` for `_`, the external name if written,
    /// otherwise the internal name.
    #[must_use]
    pub fn call_label(&self) -> Option<&str> {
        match &self.external {
            Some(ext) if ext.name == "_" => None,
            Some(ext) => Some(&ext.name),
            None => Some(&self.name.name),
        }
    }
}

/// A `func` declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct FuncDecl {
    /// Function name (an operator for operator functions).
    pub name: Ident,
    /// Generic parameters.
    pub generics: Vec<GenericParam>,
    /// Parameters.
    pub params: Vec<Param>,
    /// Effects.
    pub effects: Effects,
    /// Result type.
    pub result: Option<Type>,
    /// `where` requirements.
    pub requirements: Vec<Requirement>,
    /// Body; `None` for a protocol requirement.
    pub body: Option<Arc<Block>>,
}

/// Failability of an initializer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Failability {
    /// `init`.
    #[default]
    None,
    /// `init?`.
    Optional,
    /// `init!`.
    ImplicitlyUnwrapped,
}

/// An `init` declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct InitDecl {
    /// `init`, `init?` or `init!`.
    pub failability: Failability,
    /// Generic parameters.
    pub generics: Vec<GenericParam>,
    /// Parameters.
    pub params: Vec<Param>,
    /// Effects.
    pub effects: Effects,
    /// `where` requirements.
    pub requirements: Vec<Requirement>,
    /// Body; `None` for a protocol requirement.
    pub body: Option<Arc<Block>>,
}

/// A `subscript` declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct SubscriptDecl {
    /// Generic parameters.
    pub generics: Vec<GenericParam>,
    /// Parameters.
    pub params: Vec<Param>,
    /// Result type.
    pub result: Option<Type>,
    /// Accessors (the shorthand body is a `get`).
    pub accessors: Vec<Accessor>,
}

/// One element of an enum `case` declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct EnumCaseElement {
    /// Case name.
    pub name: Ident,
    /// Associated values, when the case has parentheses.
    pub params: Option<Vec<TupleTypeElem>>,
    /// Raw value (`case a = 1`).
    pub raw_value: Option<Expr>,
    /// `indirect case`.
    pub is_indirect: bool,
    /// The element.
    pub span: Span,
}

/// A `typealias` declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeAliasDecl {
    /// Alias name.
    pub name: Ident,
    /// Generic parameters.
    pub generics: Vec<GenericParam>,
    /// Aliased type.
    pub ty: Type,
}

/// An `associatedtype` declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct AssociatedTypeDecl {
    /// Name.
    pub name: Ident,
    /// Required conformances.
    pub inherits: Vec<Type>,
    /// Default type.
    pub default: Option<Type>,
}

/// An operator declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct OperatorDecl {
    /// `prefix`, `infix` or `postfix`.
    pub fixity: String,
    /// The operator spelling.
    pub name: String,
    /// Precedence group.
    pub group: Option<Ident>,
}

/// A conditional-compilation block (`#if`).
#[derive(Debug, Clone, PartialEq)]
pub struct IfConfig<T> {
    /// `#if`, then `#elseif`s, then an optional `#else`.
    pub clauses: Vec<IfConfigClause<T>>,
}

/// One clause of an [`IfConfig`].
#[derive(Debug, Clone, PartialEq)]
pub struct IfConfigClause<T> {
    /// The condition source text (`DEBUG`, `canImport(UIKit)`); `None` for `#else`.
    pub condition: Option<String>,
    /// Items in the clause.
    pub items: Vec<T>,
    /// From the directive to the next one.
    pub span: Span,
}

// ---------------------------------------------------------------------------------------------
// Statements
// ---------------------------------------------------------------------------------------------

/// A statement.
#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    /// What kind of statement.
    pub kind: StmtKind,
    /// The statement.
    pub span: Span,
}

/// The kinds of statements.
#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    /// An expression statement (calls, assignments, views in a result builder, …).
    Expr(Expr),
    /// A local or top-level declaration.
    Decl(Box<Decl>),
    /// `return [value]`.
    Return(Option<Expr>),
    /// `throw error`.
    Throw(Expr),
    /// `break [label]`.
    Break(Option<Ident>),
    /// `continue [label]`.
    Continue(Option<Ident>),
    /// `fallthrough`.
    Fallthrough,
    /// `if` statement.
    If(Box<IfStmt>),
    /// `guard … else { … }`.
    Guard(Box<GuardStmt>),
    /// `switch`.
    Switch(Box<SwitchStmt>),
    /// `for … in …`.
    For(Box<ForStmt>),
    /// `while`.
    While(Box<WhileStmt>),
    /// `repeat { } while …`.
    RepeatWhile(Box<RepeatWhileStmt>),
    /// `do { } catch { }`.
    Do(Box<DoStmt>),
    /// `defer { }`.
    Defer(Block),
    /// `label: statement`.
    Labeled {
        /// The label.
        label: Ident,
        /// The labelled statement.
        stmt: Box<Stmt>,
    },
    /// `#if` around statements.
    IfConfig(IfConfig<Stmt>),
    /// Broken syntax.
    Error,
}

/// An `if` statement or expression.
#[derive(Debug, Clone, PartialEq)]
pub struct IfStmt {
    /// Comma-separated conditions (all must hold).
    pub conditions: Vec<Condition>,
    /// The `then` block.
    pub then: Block,
    /// The `else` branch.
    pub else_branch: Option<ElseBranch>,
    /// The whole `if`.
    pub span: Span,
}

/// The `else` part of an `if`.
#[derive(Debug, Clone, PartialEq)]
pub enum ElseBranch {
    /// `else if …`.
    If(Box<IfStmt>),
    /// `else { … }`.
    Block(Block),
}

/// One condition of an `if`, `guard` or `while`.
#[derive(Debug, Clone, PartialEq)]
pub struct Condition {
    /// What kind of condition.
    pub kind: ConditionKind,
    /// The condition.
    pub span: Span,
}

/// The kinds of conditions.
#[derive(Debug, Clone, PartialEq)]
pub enum ConditionKind {
    /// A Boolean expression.
    Expr(Expr),
    /// `let x = value`, `var x: T = value` or the shorthand `let x`.
    OptionalBinding {
        /// `let` or `var`.
        mutability: Mutability,
        /// Bound name.
        name: Ident,
        /// Type annotation.
        ty: Option<Type>,
        /// Unwrapped value; `None` for the shorthand `if let x`.
        value: Option<Expr>,
    },
    /// `case pattern = value`.
    Case {
        /// The pattern.
        pattern: Pattern,
        /// The matched value.
        value: Expr,
    },
    /// `#available(iOS 17, *)` / `#unavailable(…)`.
    Availability {
        /// `true` for `#unavailable`.
        unavailable: bool,
        /// Platform specs as written (`iOS 17`, `*`).
        specs: Vec<String>,
    },
    /// Broken syntax.
    Error,
}

/// A `guard` statement.
#[derive(Debug, Clone, PartialEq)]
pub struct GuardStmt {
    /// Conditions.
    pub conditions: Vec<Condition>,
    /// The `else` block (must exit the scope).
    pub else_body: Block,
}

/// A `switch` statement or expression.
#[derive(Debug, Clone, PartialEq)]
pub struct SwitchStmt {
    /// The value switched on.
    pub subject: Expr,
    /// Cases in order.
    pub cases: Vec<SwitchCase>,
    /// The whole `switch`.
    pub span: Span,
}

/// One `case` (or `default`) of a `switch`.
#[derive(Debug, Clone, PartialEq)]
pub struct SwitchCase {
    /// Patterns; empty for `default`.
    pub patterns: Vec<Pattern>,
    /// `default:`.
    pub is_default: bool,
    /// `@unknown default:`.
    pub is_unknown: bool,
    /// `where` guard.
    pub guard_expr: Option<Expr>,
    /// Statements of the case.
    pub body: Vec<Stmt>,
    /// The case.
    pub span: Span,
}

/// A `for … in …` loop.
#[derive(Debug, Clone, PartialEq)]
pub struct ForStmt {
    /// `for await`.
    pub is_await: bool,
    /// `for try await`.
    pub is_try: bool,
    /// The loop pattern (implicitly binding unless written with `case`).
    pub pattern: Pattern,
    /// The sequence.
    pub sequence: Expr,
    /// `where` filter.
    pub where_clause: Option<Expr>,
    /// The body.
    pub body: Block,
}

/// A `while` loop.
#[derive(Debug, Clone, PartialEq)]
pub struct WhileStmt {
    /// Conditions.
    pub conditions: Vec<Condition>,
    /// The body.
    pub body: Block,
}

/// A `repeat { } while …` loop.
#[derive(Debug, Clone, PartialEq)]
pub struct RepeatWhileStmt {
    /// The body.
    pub body: Block,
    /// The condition.
    pub condition: Expr,
}

/// A `do` statement with its `catch` clauses.
#[derive(Debug, Clone, PartialEq)]
pub struct DoStmt {
    /// The `do` block.
    pub body: Block,
    /// `catch` clauses in order.
    pub catches: Vec<CatchClause>,
}

/// A `catch` clause.
#[derive(Debug, Clone, PartialEq)]
pub struct CatchClause {
    /// The error pattern; `None` binds `error`.
    pub pattern: Option<Pattern>,
    /// `where` guard.
    pub guard_expr: Option<Expr>,
    /// The body.
    pub body: Block,
    /// The clause.
    pub span: Span,
}

// ---------------------------------------------------------------------------------------------
// Expressions
// ---------------------------------------------------------------------------------------------

/// An expression.
#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    /// What kind of expression.
    pub kind: ExprKind,
    /// The expression.
    pub span: Span,
}

impl Expr {
    /// An [`ExprKind::Error`] node.
    #[must_use]
    pub fn error(span: Span) -> Self {
        Self {
            kind: ExprKind::Error,
            span,
        }
    }

    /// `true` for [`ExprKind::Error`].
    #[must_use]
    pub fn is_error(&self) -> bool {
        matches!(self.kind, ExprKind::Error)
    }

    /// The name if this is a plain identifier reference.
    #[must_use]
    pub fn as_ident(&self) -> Option<&str> {
        match &self.kind {
            ExprKind::Ident(name) => Some(name),
            _ => None,
        }
    }

    /// The literal text if this is a string literal without interpolation.
    #[must_use]
    pub fn as_plain_string(&self) -> Option<String> {
        match &self.kind {
            ExprKind::Str(lit) => lit.as_plain(),
            _ => None,
        }
    }
}

/// The kinds of expressions.
#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    /// A name reference (`count`, `$0`, `$draft`, `Text`).
    Ident(String),
    /// `self`.
    SelfRef,
    /// `super`.
    Super,
    /// Integer literal as written (`42`, `0xFF`, `1_000`).
    Int(String),
    /// Floating-point literal as written (`3.14`, `1e-3`).
    Float(String),
    /// `true` / `false`.
    Bool(bool),
    /// `nil`.
    Nil,
    /// String literal (escapes processed, multi-line indentation removed).
    Str(StringLit),
    /// Regex literal as written.
    Regex(String),
    /// `#file`, `#line`, `#selector(Self.tap)`, … as written.
    MagicLiteral(String),
    /// `[a, b]`.
    Array(Vec<Expr>),
    /// `[k: v]` (`[:]` is empty).
    Dict(Vec<(Expr, Expr)>),
    /// `(a, label: b)` with two or more elements, or one labelled element. `()` is empty.
    Tuple(Vec<TupleElem>),
    /// `base.name` (also tuple element access `t.0`).
    Member {
        /// The base.
        base: Box<Expr>,
        /// The member.
        name: Ident,
    },
    /// `.name` — resolved against the contextual type.
    ImplicitMember(Ident),
    /// `base?` inside an optional chain.
    OptionalChain(Box<Expr>),
    /// `base!`.
    ForceUnwrap(Box<Expr>),
    /// A call with arguments and/or trailing closures.
    Call(Box<Call>),
    /// `base[args]`.
    Subscript {
        /// The subscripted value.
        base: Box<Expr>,
        /// Arguments.
        args: Vec<Arg>,
    },
    /// `{ params in body }`.
    Closure(Box<Closure>),
    /// Prefix operator (`-x`, `!flag`, `~bits`, custom).
    Prefix {
        /// Operator spelling.
        op: String,
        /// Operand.
        operand: Box<Expr>,
    },
    /// Postfix operator (custom, `++`).
    Postfix {
        /// Operator spelling.
        op: String,
        /// Operand.
        operand: Box<Expr>,
    },
    /// `&value` passed to an `inout` parameter.
    InOut(Box<Expr>),
    /// Binary operator (precedence already resolved by the grammar).
    Binary {
        /// Operator.
        op: BinaryOp,
        /// Left operand.
        lhs: Box<Expr>,
        /// Right operand.
        rhs: Box<Expr>,
    },
    /// `target = value`, `target += value`, …
    Assign {
        /// Operator.
        op: AssignOp,
        /// Assigned place.
        target: Box<Expr>,
        /// New value.
        value: Box<Expr>,
    },
    /// `cond ? a : b`.
    Ternary {
        /// Condition.
        cond: Box<Expr>,
        /// Value when true.
        then: Box<Expr>,
        /// Value when false.
        otherwise: Box<Expr>,
    },
    /// `a...b`, `a..<b`, `a...`, `...b`, `..<b`.
    Range {
        /// Lower bound.
        start: Option<Box<Expr>>,
        /// Upper bound.
        end: Option<Box<Expr>>,
        /// `...` (closed) vs `..<` (half-open).
        closed: bool,
    },
    /// `x as T`, `x as? T`, `x as! T`.
    Cast {
        /// Value.
        expr: Box<Expr>,
        /// Cast kind.
        kind: CastKind,
        /// Target type.
        ty: Type,
    },
    /// `x is T`.
    Is {
        /// Value.
        expr: Box<Expr>,
        /// Tested type.
        ty: Type,
    },
    /// `try`, `try?`, `try!`.
    Try {
        /// Try kind.
        kind: TryKind,
        /// Operand.
        expr: Box<Expr>,
    },
    /// `await x`.
    Await(Box<Expr>),
    /// `\Root.path`, `\.path`.
    KeyPath(KeyPath),
    /// `#name(args) { trailing }` (an expression or declaration macro).
    Macro(Box<MacroExpansion>),
    /// `if` used as an expression.
    If(Box<IfStmt>),
    /// `switch` used as an expression.
    Switch(Box<SwitchStmt>),
    /// A type in expression position (`[String]()`, `Foo<Int>(…)`).
    Type(Type),
    /// `repeat expr` (value pack expansion).
    PackExpansion(Box<Expr>),
    /// `each value` (pack element).
    PackElement(Box<Expr>),
    /// Valid syntax the lowering does not model (the string is the CST kind).
    Unsupported(String),
    /// Broken or missing syntax.
    Error,
}

/// A call: callee, parenthesized arguments, trailing closures.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    /// What is called.
    pub callee: Expr,
    /// Parenthesized arguments.
    pub args: Vec<Arg>,
    /// Trailing closures in order; the first one is unlabelled.
    pub trailing: Vec<TrailingClosure>,
}

/// An argument (`label: value` or `value`).
#[derive(Debug, Clone, PartialEq)]
pub struct Arg {
    /// Argument label.
    pub label: Option<Ident>,
    /// Argument value.
    pub value: Expr,
    /// The argument.
    pub span: Span,
}

/// A trailing closure with its label (the first one has none).
#[derive(Debug, Clone, PartialEq)]
pub struct TrailingClosure {
    /// Label (`label:` of multiple trailing closures).
    pub label: Option<Ident>,
    /// The closure.
    pub closure: Closure,
}

/// A tuple element.
#[derive(Debug, Clone, PartialEq)]
pub struct TupleElem {
    /// Label.
    pub label: Option<Ident>,
    /// Value.
    pub value: Expr,
}

/// A closure literal.
#[derive(Debug, Clone, PartialEq)]
pub struct Closure {
    /// Attributes (`@MainActor`, `@Sendable`).
    pub attrs: Vec<Attribute>,
    /// Capture list.
    pub captures: Vec<Capture>,
    /// Explicit parameters; `None` when the closure uses `$0`-style or no parameters.
    pub params: Option<Vec<Param>>,
    /// Without explicit parameters: how many the body names (`$0`: 1, `$1`: 2), closures
    /// inside it left out.
    pub shorthand: u8,
    /// Effects.
    pub effects: Effects,
    /// Explicit result type.
    pub result: Option<Type>,
    /// Body statements.
    pub body: Vec<Stmt>,
    /// The closure, braces included.
    pub span: Span,
}

/// One capture-list item (`[weak self, x = y]`).
#[derive(Debug, Clone, PartialEq)]
pub struct Capture {
    /// `weak`, `unowned`, `unowned(unsafe)`.
    pub ownership: Option<String>,
    /// Captured name.
    pub name: Ident,
    /// Explicit value (`x = y`).
    pub value: Option<Expr>,
}

/// A string literal.
#[derive(Debug, Clone, PartialEq)]
pub struct StringLit {
    /// Text and interpolation segments in order (adjacent text is merged).
    pub segments: Vec<StringSegment>,
    /// Which literal syntax.
    pub kind: StringKind,
}

impl StringLit {
    /// The text when there is no interpolation.
    #[must_use]
    pub fn as_plain(&self) -> Option<String> {
        let mut out = String::new();
        for segment in &self.segments {
            match segment {
                StringSegment::Text(t) => out.push_str(t),
                StringSegment::Interpolation(_) => return None,
            }
        }
        Some(out)
    }
}

/// A piece of a string literal.
#[derive(Debug, Clone, PartialEq)]
pub enum StringSegment {
    /// Literal text.
    Text(String),
    /// `\(value)` or `\(value, specifier: "%.1f")`.
    Interpolation(Vec<Arg>),
}

/// The syntax of a string literal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StringKind {
    /// `"…"`.
    Line,
    /// `"""…"""`.
    MultiLine,
    /// `#"…"#` (single or multi-line) with the number of `#`.
    Raw(u8),
}

/// Binary operators.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BinaryOp {
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `/`
    Div,
    /// `%`
    Rem,
    /// `==`
    Eq,
    /// `!=`
    Ne,
    /// `===`
    Identical,
    /// `!==`
    NotIdentical,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// `&&`
    And,
    /// `||`
    Or,
    /// `??`
    Coalesce,
    /// `&`
    BitAnd,
    /// `|`
    BitOr,
    /// `^`
    BitXor,
    /// `<<`
    Shl,
    /// `>>`
    Shr,
    /// Any other operator (`&+`, `**`, `~=`, user-defined).
    Custom(String),
}

impl BinaryOp {
    /// Parses an operator spelling.
    #[must_use]
    pub fn from_spelling(op: &str) -> Self {
        match op {
            "+" => Self::Add,
            "-" => Self::Sub,
            "*" => Self::Mul,
            "/" => Self::Div,
            "%" => Self::Rem,
            "==" => Self::Eq,
            "!=" => Self::Ne,
            "===" => Self::Identical,
            "!==" => Self::NotIdentical,
            "<" => Self::Lt,
            "<=" => Self::Le,
            ">" => Self::Gt,
            ">=" => Self::Ge,
            "&&" => Self::And,
            "||" => Self::Or,
            "??" => Self::Coalesce,
            "&" => Self::BitAnd,
            "|" => Self::BitOr,
            "^" => Self::BitXor,
            "<<" => Self::Shl,
            ">>" => Self::Shr,
            other => Self::Custom(other.to_owned()),
        }
    }

    /// The operator spelling.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Rem => "%",
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Identical => "===",
            Self::NotIdentical => "!==",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::And => "&&",
            Self::Or => "||",
            Self::Coalesce => "??",
            Self::BitAnd => "&",
            Self::BitOr => "|",
            Self::BitXor => "^",
            Self::Shl => "<<",
            Self::Shr => ">>",
            Self::Custom(op) => op,
        }
    }
}

/// Assignment operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AssignOp {
    /// `=`
    Assign,
    /// `+=`
    Add,
    /// `-=`
    Sub,
    /// `*=`
    Mul,
    /// `/=`
    Div,
    /// `%=`
    Rem,
}

impl AssignOp {
    /// The operator spelling.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Assign => "=",
            Self::Add => "+=",
            Self::Sub => "-=",
            Self::Mul => "*=",
            Self::Div => "/=",
            Self::Rem => "%=",
        }
    }

    /// The binary operator a compound assignment applies (`+=` → `+`).
    #[must_use]
    pub fn binary(self) -> Option<BinaryOp> {
        match self {
            Self::Assign => None,
            Self::Add => Some(BinaryOp::Add),
            Self::Sub => Some(BinaryOp::Sub),
            Self::Mul => Some(BinaryOp::Mul),
            Self::Div => Some(BinaryOp::Div),
            Self::Rem => Some(BinaryOp::Rem),
        }
    }
}

/// `as`, `as?`, `as!`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CastKind {
    /// `as`.
    Plain,
    /// `as?`.
    Optional,
    /// `as!`.
    Forced,
}

/// `try`, `try?`, `try!`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TryKind {
    /// `try`.
    Plain,
    /// `try?`.
    Optional,
    /// `try!`.
    Forced,
}

/// A key path literal.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyPath {
    /// Explicit root type (`\Item.name`).
    pub root: Option<Type>,
    /// Components in order.
    pub components: Vec<KeyPathComponent>,
}

/// One key-path component.
#[derive(Debug, Clone, PartialEq)]
pub enum KeyPathComponent {
    /// `.name` (also `.self`).
    Property(Ident),
    /// `?`.
    OptionalChain,
    /// `!`.
    ForceUnwrap,
    /// `[args]`.
    Subscript(Vec<Arg>),
}

/// A freestanding macro expansion `#name<T>(args) { trailing }`.
#[derive(Debug, Clone, PartialEq)]
pub struct MacroExpansion {
    /// Macro name without `#`.
    pub name: Ident,
    /// Explicit generic arguments.
    pub generic_args: Vec<Type>,
    /// Parenthesized arguments.
    pub args: Vec<Arg>,
    /// Trailing closures.
    pub trailing: Vec<TrailingClosure>,
}

// ---------------------------------------------------------------------------------------------
// Patterns
// ---------------------------------------------------------------------------------------------

/// A pattern (in `case`, `for`, `catch`, `let` declarations).
#[derive(Debug, Clone, PartialEq)]
pub struct Pattern {
    /// What kind of pattern.
    pub kind: PatternKind,
    /// The pattern.
    pub span: Span,
}

impl Pattern {
    /// The bound name if this pattern binds exactly one name directly (`x`, `let x`).
    #[must_use]
    pub fn binding_name(&self) -> Option<&str> {
        match &self.kind {
            PatternKind::Binding(name) => Some(name.as_str()),
            PatternKind::ValueBinding { pattern, .. } => pattern.binding_name(),
            _ => None,
        }
    }
}

/// The kinds of patterns.
#[derive(Debug, Clone, PartialEq)]
pub enum PatternKind {
    /// `_`.
    Wildcard,
    /// A name that binds the matched value.
    Binding(Ident),
    /// `let p` / `var p`: names inside `p` bind.
    ValueBinding {
        /// `let` or `var`.
        mutability: Mutability,
        /// The sub-pattern.
        pattern: Box<Pattern>,
    },
    /// `(a, label: b)`.
    Tuple(Vec<TuplePatternElem>),
    /// `.name`, `.name(args)`, `Type.name(args)`.
    EnumCase {
        /// Qualifying expression (`Type` in `Type.name(…)`).
        parent: Option<Box<Expr>>,
        /// Case name.
        name: Ident,
        /// Associated-value patterns, when written.
        args: Option<Vec<TuplePatternElem>>,
    },
    /// `p?`.
    Optional(Box<Pattern>),
    /// `is T`.
    Is(Type),
    /// `p as T`.
    Cast {
        /// The sub-pattern.
        pattern: Box<Pattern>,
        /// Target type.
        ty: Type,
    },
    /// An expression matched with `~=` (`1...3`, `"s"`, `Foo.bar`).
    Expr(Box<Expr>),
    /// Broken syntax.
    Error,
}

/// A tuple-pattern element.
#[derive(Debug, Clone, PartialEq)]
pub struct TuplePatternElem {
    /// Label.
    pub label: Option<Ident>,
    /// Pattern.
    pub pattern: Pattern,
}

// ---------------------------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------------------------

/// A type.
#[derive(Debug, Clone, PartialEq)]
pub struct Type {
    /// What kind of type.
    pub kind: TypeKind,
    /// The type.
    pub span: Span,
}

impl Type {
    /// The last component name of a named type (`Bar` for `Foo.Bar<Int>`).
    #[must_use]
    pub fn last_name(&self) -> Option<&str> {
        match &self.kind {
            TypeKind::Named(components) => components.last().map(|c| c.name.as_str()),
            _ => None,
        }
    }

    /// Dotted name of a named type without generic arguments (`Foo.Bar`).
    #[must_use]
    pub fn dotted_name(&self) -> Option<String> {
        match &self.kind {
            TypeKind::Named(components) => Some(
                components
                    .iter()
                    .map(|c| c.name.as_str())
                    .collect::<Vec<_>>()
                    .join("."),
            ),
            _ => None,
        }
    }
}

/// The kinds of types.
#[derive(Debug, Clone, PartialEq)]
pub enum TypeKind {
    /// `Foo`, `Foo.Bar<Int>`.
    Named(Vec<TypeComponent>),
    /// `T?`.
    Optional(Box<Type>),
    /// `T!`.
    ImplicitlyUnwrapped(Box<Type>),
    /// `[T]`.
    Array(Box<Type>),
    /// `[K: V]`.
    Dictionary {
        /// Key type.
        key: Box<Type>,
        /// Value type.
        value: Box<Type>,
    },
    /// `(A, b: B)`; `()` is `Void`.
    Tuple(Vec<TupleTypeElem>),
    /// `(A) async throws -> R`.
    Function {
        /// Parameter types.
        params: Vec<TupleTypeElem>,
        /// Effects.
        effects: Effects,
        /// Result type.
        result: Box<Type>,
    },
    /// `some P`.
    Opaque(Box<Type>),
    /// `any P`.
    Existential(Box<Type>),
    /// `P & Q`.
    Composition(Vec<Type>),
    /// `T.Type` / `T.Protocol`.
    Metatype {
        /// Base type.
        base: Box<Type>,
        /// `.Protocol` rather than `.Type`.
        is_protocol: bool,
    },
    /// `~Copyable`.
    Suppressed(Ident),
    /// `repeat T`.
    PackExpansion(Box<Type>),
    /// `each T`.
    PackElement(Box<Type>),
    /// Broken or unmodelled type syntax.
    Error,
}

/// One component of a named type.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeComponent {
    /// Name.
    pub name: Ident,
    /// Generic arguments.
    pub args: Vec<Type>,
}

/// A tuple or function-parameter type element.
#[derive(Debug, Clone, PartialEq)]
pub struct TupleTypeElem {
    /// Label.
    pub label: Option<Ident>,
    /// Type.
    pub ty: Type,
    /// Default value (associated values of an enum case only).
    pub default: Option<Expr>,
}
