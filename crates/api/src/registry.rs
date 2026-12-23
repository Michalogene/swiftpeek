//! The registry tables, built from Swift interface files parsed by our own front-end.

use std::collections::BTreeMap;

use swiftpeek_syntax::ast::{
    self, Decl, DeclKind, GenericParam, Requirement, RequirementKind, StmtKind, TypeDeclKind,
};
use swiftpeek_syntax::{ParsedFile, parse_file};

use crate::{FuncSpec, ParamSpec, Ty};

/// The kind of a registry type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeKind {
    /// `struct`.
    Struct,
    /// `enum`.
    Enum,
    /// `class`.
    Class,
    /// `protocol`.
    Protocol,
}

/// An enum case of a registry type.
#[derive(Debug, Clone, PartialEq)]
pub struct CaseSpec {
    /// Case name.
    pub name: String,
    /// Associated values, when the case has some.
    pub params: Option<Vec<ParamSpec>>,
}

impl TypeSpec {
    /// `true` if its static member `name` is called (`.fixed(20)`), rather than read.
    #[must_use]
    pub fn has_static_call(&self, name: &str) -> bool {
        self.static_methods.contains_key(name)
            || (self.cases.iter()).any(|c| c.name == name && c.params.is_some())
    }
}

/// A type of the registry with its members.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeSpec {
    /// Qualified name (`Font.Weight`).
    pub name: String,
    /// Kind.
    pub kind: TypeKind,
    /// Conformances and superclass (qualified names, in declaration order).
    pub conforms: Vec<String>,
    /// Initializers in declaration order (the order is the overload preference).
    pub inits: Vec<FuncSpec>,
    /// Instance methods by name.
    pub methods: BTreeMap<String, Vec<FuncSpec>>,
    /// Instance properties.
    pub properties: BTreeMap<String, Ty>,
    /// Static methods by name.
    pub static_methods: BTreeMap<String, Vec<FuncSpec>>,
    /// Static properties.
    pub static_properties: BTreeMap<String, Ty>,
    /// Enum cases in declaration order.
    pub cases: Vec<CaseSpec>,
}

impl TypeSpec {
    fn new(name: String, kind: TypeKind) -> Self {
        Self {
            name,
            kind,
            conforms: Vec::new(),
            inits: Vec::new(),
            methods: BTreeMap::new(),
            properties: BTreeMap::new(),
            static_methods: BTreeMap::new(),
            static_properties: BTreeMap::new(),
            cases: Vec::new(),
        }
    }
}

/// A static member found by [`Api::static_member`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StaticMember<'a> {
    /// An enum case.
    Case {
        /// The type declaring it.
        owner: &'a str,
        /// The case.
        case: &'a CaseSpec,
    },
    /// A static property.
    Property {
        /// The type declaring it.
        owner: &'a str,
        /// Its type.
        ty: &'a Ty,
    },
    /// Static methods (overloads in preference order).
    Methods {
        /// The type declaring them.
        owner: &'a str,
        /// The overloads.
        funcs: &'a [FuncSpec],
    },
    /// A nested type.
    Type(&'a str),
}

/// The API registry: SwiftUI and Foundation surface known to SwiftPeek.
#[derive(Debug, Clone, Default)]
pub struct Api {
    types: BTreeMap<String, TypeSpec>,
    order: Vec<String>,
    functions: BTreeMap<String, Vec<FuncSpec>>,
    aliases: BTreeMap<String, Ty>,
    problems: Vec<String>,
}

/// Protocols whose closures are result builders when they are a parameter's result type.
const BUILDER_RESULTS: &[&str] = &[
    "View",
    "ToolbarContent",
    "CustomizableToolbarContent",
    "Commands",
    "Scene",
    "TableRowContent",
    "TabContent",
    "ChartContent",
];

impl Api {
    /// Builds the registry from interface sources (`(name, text)` pairs).
    #[must_use]
    pub fn from_sources(sources: &[(&str, &str)]) -> Self {
        let parsed: Vec<(&str, ParsedFile)> = sources
            .iter()
            .map(|(name, text)| (*name, parse_file(text)))
            .collect();
        let mut api = Self::default();
        for (name, file) in &parsed {
            for d in &file.diagnostics {
                api.problems.push(format!("{name}: {d}"));
            }
        }
        // Pass 1: every type name, so that member types resolve relative to their context.
        for (_, file) in &parsed {
            for decl in file.ast.decls() {
                api.collect_names(decl, None);
            }
        }
        // Pass 2: members.
        for (name, file) in &parsed {
            let mut builder = Builder {
                api: &mut api,
                file,
                file_name: name,
            };
            for stmt in &file.ast.items {
                match &stmt.kind {
                    StmtKind::Decl(decl) => builder.decl(decl, None, &[]),
                    _ => builder
                        .api
                        .problems
                        .push(format!("{name}: top-level statement ignored")),
                }
            }
        }
        api
    }

    fn collect_names(&mut self, decl: &Decl, parent: Option<&str>) {
        if let DeclKind::Type(t) = &decl.kind {
            let kind = match t.kind {
                TypeDeclKind::Struct | TypeDeclKind::Actor => Some(TypeKind::Struct),
                TypeDeclKind::Class => Some(TypeKind::Class),
                TypeDeclKind::Enum => Some(TypeKind::Enum),
                TypeDeclKind::Protocol => Some(TypeKind::Protocol),
                TypeDeclKind::Extension => None,
            };
            let qualified = match (kind, parent) {
                (Some(_), Some(p)) => format!("{p}.{}", t.name.name),
                _ => t.name.name.clone(),
            };
            if let Some(kind) = kind
                && !self.types.contains_key(&qualified)
            {
                self.types
                    .insert(qualified.clone(), TypeSpec::new(qualified.clone(), kind));
                self.order.push(qualified.clone());
            }
            for member in &t.members {
                self.collect_names(member, Some(&qualified));
            }
        }
    }

    /// Problems met while building the registry (syntax errors, unknown members); empty for
    /// the bundled interfaces (checked by a test).
    #[must_use]
    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    /// Every type in declaration order.
    pub fn types(&self) -> impl Iterator<Item = &TypeSpec> {
        self.order.iter().filter_map(|n| self.types.get(n))
    }

    /// Global functions by name.
    pub fn functions(&self) -> impl Iterator<Item = (&str, &[FuncSpec])> {
        self.functions
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_slice()))
    }

    /// Resolves a (possibly nested, possibly aliased) type name relative to `context`
    /// (`Weight` inside `Font` → `Font.Weight`).
    #[must_use]
    pub fn resolve_name<'a>(&'a self, name: &'a str, context: Option<&str>) -> Option<&'a str> {
        let mut ctx = context.map(str::to_owned);
        while let Some(c) = ctx {
            let candidate = format!("{c}.{name}");
            if let Some((k, _)) = self.types.get_key_value(&candidate) {
                return Some(k);
            }
            ctx = c.rsplit_once('.').map(|(head, _)| head.to_owned());
        }
        if let Some((k, _)) = self.types.get_key_value(name) {
            return Some(k);
        }
        let stripped = name.strip_prefix("SwiftUI.").unwrap_or(name);
        if let Some((k, _)) = self.types.get_key_value(stripped) {
            return Some(k);
        }
        match self.aliases.get(stripped) {
            Some(Ty::Named { name, .. }) => self.types.get_key_value(name).map(|(k, _)| k.as_str()),
            _ => None,
        }
    }

    /// The type named `name` (aliases resolved).
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&TypeSpec> {
        self.resolve_name(name, None)
            .and_then(|n| self.types.get(n))
    }

    /// An alias declared with `typealias`.
    #[must_use]
    pub fn alias(&self, name: &str) -> Option<&Ty> {
        self.aliases.get(name)
    }

    /// `ty` followed by everything it conforms to (breadth first, declaration order).
    #[must_use]
    pub fn ancestors<'a>(&'a self, ty: &'a str) -> Vec<&'a str> {
        let mut out: Vec<&str> = Vec::new();
        let Some(start) = self.resolve_name(ty, None) else {
            return out;
        };
        out.push(start);
        let mut i = 0;
        while let Some(&current) = out.get(i) {
            if let Some(spec) = self.types.get(current) {
                for c in &spec.conforms {
                    if !out.contains(&c.as_str()) {
                        out.push(c);
                    }
                }
            }
            i += 1;
        }
        out
    }

    /// `true` if `ty` is `proto` or conforms to it (transitively).
    #[must_use]
    pub fn conforms_to(&self, ty: &str, proto: &str) -> bool {
        self.ancestors(ty).contains(&proto)
    }

    /// `true` for registry types that are views.
    #[must_use]
    pub fn is_view(&self, ty: &str) -> bool {
        self.conforms_to(ty, "View")
    }

    /// Types conforming to the protocol `proto`, in declaration order.
    pub fn conformers<'a>(&'a self, proto: &'a str) -> impl Iterator<Item = &'a TypeSpec> {
        self.types().filter(move |t| {
            t.kind != TypeKind::Protocol && t.name != proto && self.conforms_to(&t.name, proto)
        })
    }

    /// Instance methods named `name` of `ty` and its ancestors, most specific first.
    #[must_use]
    pub fn methods<'a>(&'a self, ty: &'a str, name: &str) -> Vec<&'a FuncSpec> {
        let mut out = Vec::new();
        for a in self.ancestors(ty) {
            if let Some(funcs) = self.types.get(a).and_then(|t| t.methods.get(name)) {
                out.extend(funcs.iter());
            }
        }
        out
    }

    /// The instance property `name` of `ty` or one of its ancestors.
    #[must_use]
    pub fn property<'a>(&'a self, ty: &'a str, name: &str) -> Option<&'a Ty> {
        self.ancestors(ty)
            .into_iter()
            .find_map(|a| self.types.get(a).and_then(|t| t.properties.get(name)))
    }

    /// The short name of a style type: `insetGrouped` for `InsetGroupedListStyle`.
    #[must_use]
    pub fn style_name(&self, ty: &str) -> Option<String> {
        if !ty.ends_with("Style") {
            return None;
        }
        self.ancestors(ty).into_iter().find_map(|a| {
            let named = &self.types.get(a)?.static_properties;
            let found = named.iter().find(|(_, t)| t.name() == Some(ty));
            found.map(|(name, _)| name.clone())
        })
    }

    /// Initializers of `ty`.
    #[must_use]
    pub fn inits(&self, ty: &str) -> &[FuncSpec] {
        self.get(ty).map_or(&[], |t| t.inits.as_slice())
    }

    /// The static member `name` of `ty`, as an implicit member expression resolves it: the
    /// type's own cases, static properties, static methods and nested types; for a protocol,
    /// then the static members of its conformers (`.red` where a `ShapeStyle` is expected).
    #[must_use]
    pub fn static_member<'a>(&'a self, ty: &'a str, name: &str) -> Option<StaticMember<'a>> {
        let spec = self.get(ty)?;
        if let Some(m) = Self::own_static(spec, name) {
            return Some(m);
        }
        let nested = format!("{}.{name}", spec.name);
        if let Some((k, _)) = self.types.get_key_value(&nested) {
            return Some(StaticMember::Type(k));
        }
        if spec.kind == TypeKind::Protocol {
            // Protocol extensions of ancestors (`extension ShapeStyle` statics on `Shape`).
            for a in self.ancestors(&spec.name).into_iter().skip(1) {
                if let Some(m) = self.types.get(a).and_then(|t| Self::own_static(t, name)) {
                    return Some(m);
                }
            }
            for conformer in self.conformers(&spec.name) {
                if let Some(m) = Self::own_static(conformer, name) {
                    return Some(m);
                }
            }
        }
        None
    }

    fn own_static<'a>(spec: &'a TypeSpec, name: &str) -> Option<StaticMember<'a>> {
        if let Some(case) = spec.cases.iter().find(|c| c.name == name) {
            return Some(StaticMember::Case {
                owner: &spec.name,
                case,
            });
        }
        if let Some(ty) = spec.static_properties.get(name) {
            return Some(StaticMember::Property {
                owner: &spec.name,
                ty,
            });
        }
        if let Some(funcs) = spec.static_methods.get(name) {
            return Some(StaticMember::Methods {
                owner: &spec.name,
                funcs,
            });
        }
        None
    }

    /// The type declaring static methods `name` for `ty`: `ty` itself or, for a protocol,
    /// an ancestor or a conformer (`Shape.rect(cornerRadius:)` next to `Shape.rect`).
    #[must_use]
    pub fn static_method_owner<'a>(&'a self, ty: &str, name: &str) -> Option<&'a str> {
        let spec = self.get(ty)?;
        if spec.static_methods.contains_key(name) {
            return Some(&spec.name);
        }
        if spec.kind != TypeKind::Protocol {
            return None;
        }
        for a in self.ancestors(&spec.name).into_iter().skip(1) {
            if let Some(t) = self.types.get(a)
                && t.static_methods.contains_key(name)
            {
                return Some(&t.name);
            }
        }
        self.conformers(&spec.name)
            .find(|c| c.static_methods.contains_key(name))
            .map(|c| c.name.as_str())
    }

    /// Static methods `name` of `ty` (overloads in preference order), even when a static
    /// property has the same name (`Animation.easeInOut` and `Animation.easeInOut(duration:)`).
    #[must_use]
    pub fn static_methods(&self, ty: &str, name: &str) -> &[FuncSpec] {
        self.get(ty)
            .and_then(|t| t.static_methods.get(name))
            .map_or(&[], Vec::as_slice)
    }

    /// Global functions named `name`.
    #[must_use]
    pub fn function(&self, name: &str) -> &[FuncSpec] {
        self.functions.get(name).map_or(&[], Vec::as_slice)
    }

    /// Types declaring a static member `name` (cases, properties, methods), in declaration
    /// order. Used when an implicit member has no contextual type.
    pub fn types_with_static<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a TypeSpec> {
        self.types()
            .filter(move |t| Self::own_static(t, name).is_some())
    }
}

/// Builds members of one interface file.
struct Builder<'a> {
    api: &'a mut Api,
    file: &'a ParsedFile,
    file_name: &'a str,
}

impl Builder<'_> {
    fn problem(&mut self, span: swiftpeek_syntax::Span, what: &str) {
        let range = self.file.range(span);
        self.api
            .problems
            .push(format!("{}:{range}: {what}", self.file_name));
    }

    fn resolve_ty(&self, ty: &Ty, context: Option<&str>) -> Ty {
        match ty {
            Ty::Named { name, args } => {
                let args: Vec<Ty> = args.iter().map(|a| self.resolve_ty(a, context)).collect();
                match self.api.resolve_name(name, context) {
                    Some(resolved) => Ty::Named {
                        name: resolved.to_owned(),
                        args,
                    },
                    None => Ty::Named {
                        name: name.clone(),
                        args,
                    },
                }
            }
            Ty::Optional(inner) => Ty::Optional(Box::new(self.resolve_ty(inner, context))),
            Ty::Array(inner) => Ty::Array(Box::new(self.resolve_ty(inner, context))),
            Ty::Dict(k, v) => Ty::Dict(
                Box::new(self.resolve_ty(k, context)),
                Box::new(self.resolve_ty(v, context)),
            ),
            Ty::Tuple(elems) => Ty::Tuple(
                elems
                    .iter()
                    .map(|(l, t)| (l.clone(), self.resolve_ty(t, context)))
                    .collect(),
            ),
            Ty::Func { params, result } => Ty::Func {
                params: params.iter().map(|p| self.resolve_ty(p, context)).collect(),
                result: Box::new(self.resolve_ty(result, context)),
            },
            Ty::Any => Ty::Any,
        }
    }

    fn generic_subst(
        generics: &[GenericParam],
        requirements: &[Requirement],
        out: &mut Vec<(String, Ty)>,
    ) {
        for g in generics {
            let to = g.constraint.as_ref().map_or(Ty::Any, Ty::from_ast);
            out.push((g.name.name.clone(), to));
        }
        for r in requirements {
            if let (Some(subject), RequirementKind::Conforms(p)) =
                (r.subject.dotted_name(), &r.kind)
                && let Some(slot) = out.iter_mut().find(|(n, _)| *n == subject)
                && slot.1 == Ty::Any
            {
                slot.1 = Ty::from_ast(p);
            }
        }
    }

    fn decl(&mut self, decl: &Decl, owner: Option<&str>, subst: &[(String, Ty)]) {
        match &decl.kind {
            DeclKind::Type(t) => self.type_decl(decl, t, owner),
            DeclKind::Func(f) => {
                let mut local: Vec<(String, Ty)> = subst.to_vec();
                Self::generic_subst(&f.generics, &f.requirements, &mut local);
                let is_static = decl.has_modifier("static") || decl.has_modifier("class");
                let spec = FuncSpec {
                    name: f.name.name.clone(),
                    params: self.params(&f.params, owner, &local),
                    result: f
                        .result
                        .as_ref()
                        .map(|r| self.resolve_ty(&Ty::from_ast(r).substitute(&local), owner)),
                    is_static,
                    is_mutating: decl.has_modifier("mutating"),
                };
                match owner {
                    None => self
                        .api
                        .functions
                        .entry(spec.name.clone())
                        .or_default()
                        .push(spec),
                    Some(o) => {
                        let Some(t) = self.api.types.get_mut(o) else {
                            return;
                        };
                        let map = if is_static {
                            &mut t.static_methods
                        } else {
                            &mut t.methods
                        };
                        map.entry(spec.name.clone()).or_default().push(spec);
                    }
                }
            }
            DeclKind::Init(i) => {
                let mut local: Vec<(String, Ty)> = subst.to_vec();
                Self::generic_subst(&i.generics, &i.requirements, &mut local);
                let spec = FuncSpec {
                    name: "init".to_owned(),
                    params: self.params(&i.params, owner, &local),
                    result: None,
                    is_static: false,
                    is_mutating: false,
                };
                if let Some(t) = owner.and_then(|o| self.api.types.get_mut(o)) {
                    t.inits.push(spec);
                } else {
                    self.problem(decl.span, "initializer outside a type");
                }
            }
            DeclKind::Var(v) => {
                let is_static = decl.has_modifier("static") || decl.has_modifier("class");
                for b in &v.bindings {
                    let (Some(name), Some(ty)) = (b.pattern.binding_name(), &b.ty) else {
                        self.problem(b.span, "property without a name and a type");
                        continue;
                    };
                    let ty = self.resolve_ty(&Ty::from_ast(ty).substitute(subst), owner);
                    let Some(t) = owner.and_then(|o| self.api.types.get_mut(o)) else {
                        self.problem(b.span, "global variable in an interface");
                        continue;
                    };
                    let map = if is_static {
                        &mut t.static_properties
                    } else {
                        &mut t.properties
                    };
                    map.insert(name.to_owned(), ty);
                }
            }
            DeclKind::EnumCase(elements) => {
                let mut cases = Vec::new();
                for e in elements {
                    let params = e.params.as_ref().map(|ps| {
                        ps.iter()
                            .enumerate()
                            .map(|(i, p)| {
                                let label = p.label.as_ref().map(|l| l.name.clone());
                                let name = label.clone().unwrap_or_else(|| format!("_{i}"));
                                ParamSpec {
                                    label,
                                    name,
                                    ty: self.resolve_ty(&Ty::from_ast(&p.ty), owner),
                                    // The AST keeps no case-parameter defaults: look for `=`
                                    // after the type (`maximum: CGFloat = .infinity`).
                                    default: self
                                        .file
                                        .source()
                                        .get(p.ty.span.end as usize..)
                                        .filter(|rest| rest.trim_start().starts_with('='))
                                        .map(|_| "default".to_owned()),
                                    variadic: false,
                                    inout: false,
                                    builder: false,
                                    autoclosure: false,
                                }
                            })
                            .collect()
                    });
                    cases.push(CaseSpec {
                        name: e.name.name.clone(),
                        params,
                    });
                }
                if let Some(t) = owner.and_then(|o| self.api.types.get_mut(o)) {
                    t.cases.extend(cases);
                } else {
                    self.problem(decl.span, "enum case outside a type");
                }
            }
            DeclKind::TypeAlias(a) => {
                let name = match owner {
                    Some(o) => format!("{o}.{}", a.name.name),
                    None => a.name.name.clone(),
                };
                let ty = self.resolve_ty(&Ty::from_ast(&a.ty), owner);
                self.api.aliases.insert(name, ty);
            }
            DeclKind::AssociatedType(_) | DeclKind::Import(_) => {}
            _ => self.problem(decl.span, "unsupported declaration in an interface"),
        }
    }

    fn type_decl(&mut self, decl: &Decl, t: &ast::TypeDecl, owner: Option<&str>) {
        let name = if t.kind == TypeDeclKind::Extension {
            match self.api.resolve_name(&t.name.name, None) {
                Some(n) => n.to_owned(),
                None => {
                    self.problem(
                        decl.span,
                        &format!("extension of unknown type `{}`", t.name.name),
                    );
                    return;
                }
            }
        } else {
            match owner {
                Some(o) => format!("{o}.{}", t.name.name),
                None => t.name.name.clone(),
            }
        };
        let mut subst = Vec::new();
        Self::generic_subst(&t.generics, &t.requirements, &mut subst);
        let conforms: Vec<String> = t
            .inherits
            .iter()
            .filter_map(|ty| ty.dotted_name())
            .map(|n| {
                self.api
                    .resolve_name(&n, Some(&name))
                    .map_or(n.clone(), str::to_owned)
            })
            .collect();
        if let Some(spec) = self.api.types.get_mut(&name) {
            for c in conforms {
                if !spec.conforms.contains(&c) {
                    spec.conforms.push(c);
                }
            }
        }
        for member in &t.members {
            self.decl(member, Some(&name), &subst);
        }
    }

    fn params(
        &self,
        params: &[ast::Param],
        owner: Option<&str>,
        subst: &[(String, Ty)],
    ) -> Vec<ParamSpec> {
        params
            .iter()
            .map(|p| {
                let ty = p.ty.as_ref().map_or(Ty::Any, |t| {
                    self.resolve_ty(&Ty::from_ast(t).substitute(subst), owner)
                });
                let builder = p.modifiers.iter().any(|m| m.ends_with("Builder"))
                    || match ty.unwrap_optional() {
                        Ty::Func { result, .. } => result
                            .name()
                            .is_some_and(|n| BUILDER_RESULTS.contains(&n) || self.api.is_view(n)),
                        _ => false,
                    };
                ParamSpec {
                    label: p.call_label().map(str::to_owned),
                    name: p.name.name.clone(),
                    ty,
                    default: p
                        .default
                        .as_ref()
                        .map(|d| self.file.text(d.span).to_owned()),
                    variadic: p.variadic,
                    inout: p.modifiers.iter().any(|m| m == "inout"),
                    builder,
                    autoclosure: false,
                }
            })
            .collect()
    }
}
