//! Structured diagnostics in the shape of ARCHITECTURE §4.11.

use std::fmt;

pub use swiftpeek_syntax::Severity;
use swiftpeek_syntax::{Range, SyntaxDiagnostic};

/// Diagnostic category (ARCHITECTURE §4.11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    /// Parsing and lowering.
    Syntax,
    /// Names, imports, declarations.
    Semantic,
    /// Interpretation.
    Runtime,
    /// Layout.
    Layout,
    /// Images, colors, fonts.
    Asset,
    /// Human Interface Guidelines checks.
    Hig,
}

impl Category {
    /// Lower-case name used in JSON.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Syntax => "syntax",
            Self::Semantic => "semantic",
            Self::Runtime => "runtime",
            Self::Layout => "layout",
            Self::Asset => "asset",
            Self::Hig => "hig",
        }
    }
}

/// A diagnostic attached to a file of the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Stable code (`import.unsupported`, `syntax.missing`, …).
    pub code: &'static str,
    /// Severity.
    pub severity: Severity,
    /// Category.
    pub category: Category,
    /// Human-readable message.
    pub message: String,
    /// File key (path relative to the project root, `/` separators).
    pub file: String,
    /// Location in the file, when there is one.
    pub range: Option<Range>,
    /// Suggested next step.
    pub hint: Option<String>,
}

impl Diagnostic {
    /// Converts a syntax diagnostic of `file`.
    #[must_use]
    pub fn from_syntax(file: &str, d: &SyntaxDiagnostic) -> Self {
        Self {
            code: d.code.as_str(),
            severity: d.code.severity(),
            category: Category::Syntax,
            message: d.message.clone(),
            file: file.to_owned(),
            range: Some(d.range),
            hint: None,
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.file)?;
        if let Some(range) = self.range {
            write!(f, ":{range}")?;
        }
        write!(
            f,
            "  {} {} [{}]  {}",
            self.severity.as_str(),
            self.code,
            self.category.as_str(),
            self.message
        )?;
        if let Some(hint) = &self.hint {
            write!(f, " (hint: {hint})")?;
        }
        Ok(())
    }
}
