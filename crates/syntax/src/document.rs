//! An editable source document.

use crate::ParsedFile;
use std::fmt;

/// Why an edit was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditError {
    /// The byte range is reversed or outside the document.
    OutOfBounds,
    /// A range bound does not fall on a UTF-8 character boundary.
    NotCharBoundary,
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OutOfBounds => "edit range is outside the document",
            Self::NotCharBoundary => "edit range does not fall on character boundaries",
        })
    }
}

impl std::error::Error for EditError {}

/// An editable source document.
///
/// Every edit reparses and re-lowers the whole file from scratch (well under a millisecond
/// per screen). tree-sitter's incremental reparse is deliberately not used: the fuzzer showed
/// that with the Swift grammar it can resolve ambiguities and errors differently from a fresh
/// parse of the same text, which would make the AST depend on the edit history (ADR-0006).
/// The edit API stays, so incremental parsing can return behind that fuzz invariant.
pub struct Document {
    source: String,
    parsed: ParsedFile,
}

impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Document")
            .field("bytes", &self.source.len())
            .field("diagnostics", &self.parsed.diagnostics.len())
            .finish_non_exhaustive()
    }
}

impl Document {
    /// Parses `source`.
    #[must_use]
    pub fn new(source: impl Into<String>) -> Self {
        let source = source.into();
        let parsed = crate::parse_file(&source);
        Self { source, parsed }
    }

    /// The current source text.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The current AST and diagnostics.
    #[must_use]
    pub fn parsed(&self) -> &ParsedFile {
        &self.parsed
    }

    /// Replaces the bytes `start..end` with `text` and reparses.
    ///
    /// # Errors
    /// [`EditError`] if the range is out of bounds or splits a character; the document is then
    /// left unchanged.
    pub fn edit(&mut self, start: usize, end: usize, text: &str) -> Result<(), EditError> {
        if start > end || end > self.source.len() {
            return Err(EditError::OutOfBounds);
        }
        if !self.source.is_char_boundary(start) || !self.source.is_char_boundary(end) {
            return Err(EditError::NotCharBoundary);
        }
        self.source.replace_range(start..end, text);
        self.parsed = crate::parse_file(&self.source);
        Ok(())
    }

    /// Replaces the whole text (e.g. after a file save).
    pub fn set_source(&mut self, new: &str) {
        if new != self.source {
            *self = Self::new(new);
        }
    }
}
