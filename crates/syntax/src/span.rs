//! Source spans (byte offsets) and their conversion to 1-based line / character positions.

use std::fmt;

/// A byte range `[start, end)` into the source text of one file.
///
/// Spans are cheap to copy and compare; convert them to a [`Range`] with a [`LineIndex`] for
/// display. Offsets saturate at `u32::MAX` (sources larger than 4 GiB are not supported).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Span {
    /// Start byte offset (inclusive).
    pub start: u32,
    /// End byte offset (exclusive).
    pub end: u32,
}

impl Span {
    /// Creates a span from byte offsets (saturating).
    #[must_use]
    pub fn new(start: usize, end: usize) -> Self {
        let start = u32::try_from(start).unwrap_or(u32::MAX);
        let end = u32::try_from(end).unwrap_or(u32::MAX).max(start);
        Self { start, end }
    }

    /// The smallest span covering `self` and `other`.
    #[must_use]
    pub fn to(self, other: Self) -> Self {
        Self {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }

    /// Length in bytes.
    #[must_use]
    pub fn len(self) -> usize {
        (self.end - self.start) as usize
    }

    /// `true` for a zero-width span.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.start == self.end
    }

    /// The source text covered by this span (empty if out of bounds).
    #[must_use]
    pub fn text(self, source: &str) -> &str {
        source
            .get(self.start as usize..self.end as usize)
            .unwrap_or("")
    }
}

/// A 1-based position. `column` counts Unicode scalar values from the start of the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Position {
    /// 1-based line.
    pub line: u32,
    /// 1-based column, in characters.
    pub column: u32,
}

/// A source range `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Range {
    /// Start position (inclusive).
    pub start: Position,
    /// End position (exclusive).
    pub end: Position,
}

/// Byte offset → line / character column table for one source text.
///
/// The table only stores line starts; the source is passed again for each lookup so that the
/// index can be stored next to an owned source without self-borrowing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LineIndex {
    /// Byte offset of the start of each line.
    starts: Vec<usize>,
    /// Length of the indexed source in bytes.
    len: usize,
    /// Whether the source ends with `\n`.
    trailing_newline: bool,
}

impl LineIndex {
    /// Builds the line table of `source`.
    #[must_use]
    pub fn new(source: &str) -> Self {
        let mut starts = vec![0];
        starts.extend(source.match_indices('\n').map(|(i, _)| i + 1));
        Self {
            starts,
            len: source.len(),
            trailing_newline: source.ends_with('\n'),
        }
    }

    /// Number of lines (a final line without `\n` counts; an empty source has 0 lines).
    #[must_use]
    pub fn line_count(&self) -> usize {
        if self.len == 0 {
            0
        } else if self.trailing_newline {
            self.starts.len() - 1
        } else {
            self.starts.len()
        }
    }

    /// Position of byte offset `byte` in `source` (clamped to the end of the source).
    ///
    /// `source` must be the text this index was built from.
    #[must_use]
    pub fn position(&self, source: &str, byte: usize) -> Position {
        let byte = byte.min(source.len());
        let line_idx = self
            .starts
            .partition_point(|&s| s <= byte)
            .saturating_sub(1);
        let line_start = self.starts.get(line_idx).copied().unwrap_or(0);
        // Counted on the bytes: an offset inside a character is as good as the next one.
        let column = source
            .as_bytes()
            .get(line_start..byte)
            .map_or(0, |s| s.iter().filter(|b| (**b & 0xC0) != 0x80).count());
        Position {
            line: u32::try_from(line_idx + 1).unwrap_or(u32::MAX),
            column: u32::try_from(column + 1).unwrap_or(u32::MAX),
        }
    }

    /// Range covered by `span` in `source`.
    #[must_use]
    pub fn range(&self, source: &str, span: Span) -> Range {
        Range {
            start: self.position(source, span.start as usize),
            end: self.position(source, span.end as usize),
        }
    }
}

impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

impl fmt::Display for Range {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.start, self.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_count_characters() {
        let src = "é = 1\nab";
        let idx = LineIndex::new(src);
        assert_eq!(idx.position(src, 2), Position { line: 1, column: 2 });
        assert_eq!(idx.position(src, 7), Position { line: 2, column: 1 });
        assert_eq!(idx.position(src, 100), Position { line: 2, column: 3 });
        assert_eq!(idx.line_count(), 2);
        // Inside a character: never past the end of the line.
        assert_eq!(idx.position(src, 1), Position { line: 1, column: 2 });
    }

    #[test]
    fn span_helpers() {
        let a = Span::new(4, 8);
        let b = Span::new(2, 5);
        assert_eq!(a.to(b), Span::new(2, 8));
        assert_eq!(a.len(), 4);
        assert!(Span::new(3, 3).is_empty());
        assert_eq!(Span::new(9, 2), Span::new(9, 9), "end never precedes start");
        assert_eq!(Span::new(0, 3).text("abcdef"), "abc");
        assert_eq!(Span::new(10, 30).text("abc"), "");
    }
}
