//! Function signatures and label-based argument matching (Swift's labelled arguments, default
//! values, variadics and the forward-scan rule for trailing closures).

use crate::Ty;

/// A parameter of a function, initializer or method.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamSpec {
    /// Argument label at call sites (`None` for `_`).
    pub label: Option<String>,
    /// Internal name (used as the argument key of native values).
    pub name: String,
    /// Declared type (generic parameters replaced by their constraint).
    pub ty: Ty,
    /// Default value as written, when there is one.
    pub default: Option<String>,
    /// `T...`.
    pub variadic: bool,
    /// `inout`.
    pub inout: bool,
    /// A result-builder closure (`@ViewBuilder content: () -> Content`).
    pub builder: bool,
    /// `@autoclosure`: the argument is an expression, run when the parameter is called.
    pub autoclosure: bool,
}

impl ParamSpec {
    /// A parameter without default.
    #[must_use]
    pub fn new(label: Option<&str>, name: &str, ty: Ty) -> Self {
        Self {
            label: label.map(str::to_owned),
            name: name.to_owned(),
            ty,
            default: None,
            autoclosure: false,
            variadic: false,
            inout: false,
            builder: false,
        }
    }

    /// `true` if the parameter may be left out.
    #[must_use]
    pub fn is_optional(&self) -> bool {
        self.default.is_some() || self.variadic
    }

    /// `true` if a closure can be passed to this parameter.
    #[must_use]
    pub fn accepts_closure(&self) -> bool {
        self.builder || self.ty.is_function() || matches!(self.ty, Ty::Any)
    }
}

/// A function, method, initializer or static function of the registry.
#[derive(Debug, Clone, PartialEq)]
pub struct FuncSpec {
    /// Name (`init` for initializers).
    pub name: String,
    /// Parameters.
    pub params: Vec<ParamSpec>,
    /// Result type (`None` for `Void` and initializers).
    pub result: Option<Ty>,
    /// `static func`.
    pub is_static: bool,
    /// `mutating func`.
    pub is_mutating: bool,
}

impl FuncSpec {
    /// The Swift-like signature, e.g. `padding(_:_:)`.
    #[must_use]
    pub fn selector(&self) -> String {
        let mut out = format!("{}(", self.name);
        for p in &self.params {
            out.push_str(p.label.as_deref().unwrap_or("_"));
            out.push(':');
        }
        out.push(')');
        out
    }
}

/// The shape of one argument at a call site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArgShape<'a> {
    /// Argument label.
    pub label: Option<&'a str>,
    /// `true` for a trailing closure.
    pub trailing: bool,
}

/// Matches call arguments to parameters.
///
/// Returns, for each parameter, the indices of the arguments bound to it (empty when the
/// default value is used; several for a variadic parameter), or `None` when the call does not
/// fit. Parenthesized arguments match in order by label; then trailing closures follow Swift's
/// forward-scan rule (the unlabelled one goes to the next parameter that accepts a closure,
/// labelled ones match by label).
#[must_use]
pub fn match_call(params: &[ParamSpec], args: &[ArgShape<'_>]) -> Option<Vec<Vec<usize>>> {
    let mut slots: Vec<Vec<usize>> = vec![Vec::new(); params.len()];
    let paren: Vec<usize> = (0..args.len())
        .filter(|&i| args.get(i).is_some_and(|a| !a.trailing))
        .collect();
    let trailing: Vec<usize> = (0..args.len())
        .filter(|&i| args.get(i).is_some_and(|a| a.trailing))
        .collect();

    let mut ai = 0;
    let mut pi = 0;
    while pi < params.len() && ai < paren.len() {
        let p = params.get(pi)?;
        let index = *paren.get(ai)?;
        let arg = args.get(index)?;
        if arg.label == p.label.as_deref() {
            let slot = slots.get_mut(pi)?;
            slot.push(index);
            ai += 1;
            if p.variadic {
                // Following unlabelled arguments belong to the variadic parameter.
                while let Some(&next) = paren.get(ai) {
                    if args.get(next)?.label.is_some() {
                        break;
                    }
                    slot.push(next);
                    ai += 1;
                }
            }
        } else if !p.is_optional() {
            return None;
        }
        pi += 1;
    }
    if ai < paren.len() {
        return None;
    }

    // Trailing closures, forward scan from the first parameter not considered yet.
    for (n, &index) in trailing.iter().enumerate() {
        let arg = args.get(index)?;
        let mut found = None;
        while pi < params.len() {
            let p = params.get(pi)?;
            let fits = if n == 0 && arg.label.is_none() {
                // An untyped parameter takes the closure only when it cannot be skipped.
                let accepts = |p: &ParamSpec| {
                    p.builder || p.ty.is_function() || (matches!(p.ty, Ty::Any) && !p.is_optional())
                };
                // SE-0286: a defaulted parameter is skipped when a later parameter requires
                // the closure (`sheet(isPresented:onDismiss:content:)`).
                accepts(p)
                    && !(p.is_optional()
                        && params
                            .iter()
                            .skip(pi + 1)
                            .any(|q| !q.is_optional() && accepts(q)))
            } else {
                arg.label == p.label.as_deref()
            };
            if fits {
                found = Some(pi);
                break;
            }
            if !p.is_optional() {
                return None;
            }
            pi += 1;
        }
        let pi_found = found?;
        slots.get_mut(pi_found)?.push(index);
        pi = pi_found + 1;
    }

    // Every unbound parameter needs a default.
    for (p, slot) in params.iter().zip(&slots) {
        if slot.is_empty() && !p.is_optional() {
            return None;
        }
    }
    Some(slots)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(label: Option<&str>, ty: Ty) -> ParamSpec {
        ParamSpec::new(label, label.unwrap_or("x"), ty)
    }

    fn closure() -> Ty {
        Ty::Func {
            params: Vec::new(),
            result: Box::new(Ty::named("Void")),
        }
    }

    fn a(label: Option<&str>) -> ArgShape<'_> {
        ArgShape {
            label,
            trailing: false,
        }
    }

    fn t(label: Option<&str>) -> ArgShape<'_> {
        ArgShape {
            label,
            trailing: true,
        }
    }

    #[test]
    fn labels_in_order() {
        let params = vec![p(Some("a"), Ty::Any), p(Some("b"), Ty::Any)];
        assert_eq!(
            match_call(&params, &[a(Some("a")), a(Some("b"))]),
            Some(vec![vec![0], vec![1]])
        );
        assert_eq!(match_call(&params, &[a(Some("b")), a(Some("a"))]), None);
        assert_eq!(match_call(&params, &[a(Some("a"))]), None);
    }

    #[test]
    fn defaults_are_skipped() {
        let mut first = p(Some("alignment"), Ty::Any);
        first.default = Some(".center".into());
        let mut spacing = p(Some("spacing"), Ty::Any);
        spacing.default = Some("nil".into());
        let mut content = p(Some("content"), closure());
        content.builder = true;
        let params = vec![first, spacing, content];
        assert_eq!(
            match_call(&params, &[a(Some("spacing")), t(None)]),
            Some(vec![vec![], vec![0], vec![1]])
        );
        assert_eq!(
            match_call(&params, &[t(None)]),
            Some(vec![vec![], vec![], vec![0]])
        );
        assert_eq!(match_call(&params, &[a(Some("spacing"))]), None);
    }

    #[test]
    fn multiple_trailing_closures() {
        let params = vec![p(Some("action"), closure()), p(Some("label"), closure())];
        assert_eq!(
            match_call(&params, &[t(None), t(Some("label"))]),
            Some(vec![vec![0], vec![1]])
        );
        assert_eq!(
            match_call(&params, &[a(Some("action")), t(None)]),
            Some(vec![vec![0], vec![1]])
        );
    }

    #[test]
    fn variadic_collects_unlabelled_arguments() {
        let mut items = p(None, Ty::Any);
        items.variadic = true;
        let mut sep = p(Some("separator"), Ty::Any);
        sep.default = Some("\" \"".into());
        let params = vec![items, sep];
        assert_eq!(
            match_call(&params, &[a(None), a(None), a(Some("separator"))]),
            Some(vec![vec![0, 1], vec![2]])
        );
        assert_eq!(match_call(&params, &[]), Some(vec![vec![], vec![]]));
    }

    #[test]
    fn trailing_closure_skips_defaulted_non_closure_parameters() {
        let mut role = p(Some("role"), Ty::Any);
        role.default = Some("nil".into());
        let params = vec![
            p(None, Ty::named("String")),
            role,
            p(Some("action"), closure()),
        ];
        assert_eq!(
            match_call(&params, &[a(None), t(None)]),
            Some(vec![vec![0], vec![], vec![1]])
        );
    }
}
