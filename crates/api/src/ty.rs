//! A simplified, owned Swift type used for contextual typing (expected types of arguments,
//! properties and results) by the registry and the interpreter.

use std::fmt;

use swiftpeek_syntax::ast::{self, TypeKind};

/// A Swift type as far as contextual typing needs it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Ty {
    /// Unknown or unconstrained (`Any`, unconstrained generic parameters, broken syntax).
    Any,
    /// A named type (`Int`, `Font.Weight`, `Binding<Bool>`), dotted without generic arguments.
    Named {
        /// Dotted name.
        name: String,
        /// Generic arguments of the last component.
        args: Vec<Ty>,
    },
    /// `T?` (also `T!`).
    Optional(Box<Ty>),
    /// `[T]`.
    Array(Box<Ty>),
    /// `[K: V]`.
    Dict(Box<Ty>, Box<Ty>),
    /// `(a: A, B)`; `()` is `Named("Void")`.
    Tuple(Vec<(Option<String>, Ty)>),
    /// `(A, B) -> R`.
    Func {
        /// Parameter types.
        params: Vec<Ty>,
        /// Result type.
        result: Box<Ty>,
    },
}

impl Ty {
    /// A named type without generic arguments.
    #[must_use]
    pub fn named(name: &str) -> Self {
        Self::Named {
            name: name.to_owned(),
            args: Vec::new(),
        }
    }

    /// Converts an AST type. `some P` / `any P` become `P`; compositions keep their first
    /// member; metatypes become [`Ty::Any`].
    #[must_use]
    pub fn from_ast(ty: &ast::Type) -> Self {
        match &ty.kind {
            TypeKind::Named(components) => {
                let name = components
                    .iter()
                    .map(|c| c.name.as_str())
                    .collect::<Vec<_>>()
                    .join(".");
                let args: Vec<Ty> = components
                    .last()
                    .map(|c| c.args.iter().map(Self::from_ast).collect())
                    .unwrap_or_default();
                Self::from_name_args(name, args)
            }
            TypeKind::Optional(inner) | TypeKind::ImplicitlyUnwrapped(inner) => {
                Self::Optional(Box::new(Self::from_ast(inner)))
            }
            TypeKind::Array(inner) => Self::Array(Box::new(Self::from_ast(inner))),
            TypeKind::Dictionary { key, value } => Self::Dict(
                Box::new(Self::from_ast(key)),
                Box::new(Self::from_ast(value)),
            ),
            TypeKind::Tuple(elems) => match elems.as_slice() {
                [] => Self::named("Void"),
                [single] if single.label.is_none() => Self::from_ast(&single.ty),
                _ => Self::Tuple(
                    elems
                        .iter()
                        .map(|e| {
                            (
                                e.label.as_ref().map(|l| l.name.clone()),
                                Self::from_ast(&e.ty),
                            )
                        })
                        .collect(),
                ),
            },
            TypeKind::Function { params, result, .. } => Self::Func {
                params: params.iter().map(|p| Self::from_ast(&p.ty)).collect(),
                result: Box::new(Self::from_ast(result)),
            },
            TypeKind::Opaque(inner) | TypeKind::Existential(inner) => Self::from_ast(inner),
            TypeKind::Composition(parts) => parts.first().map_or(Self::Any, Self::from_ast),
            TypeKind::PackExpansion(inner) | TypeKind::PackElement(inner) => Self::from_ast(inner),
            TypeKind::Metatype { .. } | TypeKind::Suppressed(_) | TypeKind::Error => Self::Any,
        }
    }

    fn from_name_args(name: String, mut args: Vec<Ty>) -> Self {
        match (name.as_str(), args.len()) {
            ("Any" | "AnyObject" | "AnyHashable", _) => Self::Any,
            ("Optional" | "Swift.Optional", 1) => Self::Optional(Box::new(args.remove(0))),
            ("Array" | "Swift.Array", 1) => Self::Array(Box::new(args.remove(0))),
            ("Dictionary" | "Swift.Dictionary", 2) => {
                let key = args.remove(0);
                let value = args.remove(0);
                Self::Dict(Box::new(key), Box::new(value))
            }
            _ => Self::Named { name, args },
        }
    }

    /// The dotted name of a named type.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Named { name, .. } => Some(name),
            _ => None,
        }
    }

    /// The type without any optional layers.
    #[must_use]
    pub fn unwrap_optional(&self) -> &Ty {
        let mut ty = self;
        while let Self::Optional(inner) = ty {
            ty = inner;
        }
        ty
    }

    /// `true` for a function type (optional function types included).
    #[must_use]
    pub fn is_function(&self) -> bool {
        matches!(self.unwrap_optional(), Self::Func { .. })
    }

    /// `true` for numeric types (`Int`, `Double`, `CGFloat`, …).
    #[must_use]
    pub fn is_numeric(&self) -> bool {
        self.unwrap_optional()
            .name()
            .is_some_and(|n| is_float_name(n) || is_int_name(n))
    }

    /// `true` for floating-point types (`Double`, `CGFloat`, `Float`, `TimeInterval`).
    #[must_use]
    pub fn is_float(&self) -> bool {
        self.unwrap_optional().name().is_some_and(is_float_name)
    }

    /// Replaces named types listed in `subst` (generic parameters) by their constraint.
    #[must_use]
    pub fn substitute(&self, subst: &[(String, Ty)]) -> Ty {
        match self {
            Self::Named { name, args } => {
                if args.is_empty()
                    && let Some((_, to)) = subst.iter().find(|(n, _)| n == name)
                {
                    return to.clone();
                }
                // `Data.Element`, `Content.Body`: members of a generic parameter are unknown.
                if let Some((head, _)) = name.split_once('.')
                    && subst.iter().any(|(n, _)| n == head)
                {
                    return Self::Any;
                }
                Self::Named {
                    name: name.clone(),
                    args: args.iter().map(|a| a.substitute(subst)).collect(),
                }
            }
            Self::Optional(inner) => Self::Optional(Box::new(inner.substitute(subst))),
            Self::Array(inner) => Self::Array(Box::new(inner.substitute(subst))),
            Self::Dict(k, v) => {
                Self::Dict(Box::new(k.substitute(subst)), Box::new(v.substitute(subst)))
            }
            Self::Tuple(elems) => Self::Tuple(
                elems
                    .iter()
                    .map(|(l, t)| (l.clone(), t.substitute(subst)))
                    .collect(),
            ),
            Self::Func { params, result } => Self::Func {
                params: params.iter().map(|p| p.substitute(subst)).collect(),
                result: Box::new(result.substitute(subst)),
            },
            Self::Any => Self::Any,
        }
    }
}

/// `true` for the names of floating-point types.
#[must_use]
pub fn is_float_name(name: &str) -> bool {
    matches!(
        name,
        "Double" | "CGFloat" | "Float" | "Float32" | "Float64" | "TimeInterval" | "Float80"
    )
}

/// `true` for the names of integer types.
#[must_use]
pub fn is_int_name(name: &str) -> bool {
    matches!(
        name,
        "Int"
            | "Int8"
            | "Int16"
            | "Int32"
            | "Int64"
            | "UInt"
            | "UInt8"
            | "UInt16"
            | "UInt32"
            | "UInt64"
    )
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Any => write!(f, "Any"),
            Self::Named { name, args } => {
                write!(f, "{name}")?;
                if !args.is_empty() {
                    write!(f, "<")?;
                    for (i, a) in args.iter().enumerate() {
                        if i > 0 {
                            write!(f, ", ")?;
                        }
                        write!(f, "{a}")?;
                    }
                    write!(f, ">")?;
                }
                Ok(())
            }
            Self::Optional(inner) => write!(f, "{inner}?"),
            Self::Array(inner) => write!(f, "[{inner}]"),
            Self::Dict(k, v) => write!(f, "[{k}: {v}]"),
            Self::Tuple(elems) => {
                write!(f, "(")?;
                for (i, (l, t)) in elems.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    if let Some(l) = l {
                        write!(f, "{l}: ")?;
                    }
                    write!(f, "{t}")?;
                }
                write!(f, ")")
            }
            Self::Func { params, result } => {
                write!(f, "(")?;
                for (i, p) in params.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{p}")?;
                }
                write!(f, ") -> {result}")
            }
        }
    }
}
