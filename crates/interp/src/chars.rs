//! Swift `Character`s: an approximation of extended grapheme clusters (UAX #29) without
//! Unicode tables — combining marks, variation selectors, emoji modifiers and tags, zero-width
//! joiner sequences, regional-indicator pairs and CR LF form one character.

/// The characters of `s`.
#[must_use]
pub fn graphemes(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut prev: Option<char> = None;
    let mut regional_run = 0usize;
    for (i, c) in s.char_indices() {
        let joins = match prev {
            None => false,
            Some(p) => {
                (p == '\r' && c == '\n')
                    || is_extend(c)
                    || p == '\u{200D}' && is_pictographic(c)
                    || is_regional(c) && is_regional(p) && regional_run % 2 == 1
            }
        };
        if !joins && i > start {
            out.push(s.get(start..i).unwrap_or_default());
            start = i;
        }
        regional_run = if is_regional(c) { regional_run + 1 } else { 0 };
        prev = Some(c);
    }
    if start < s.len() {
        out.push(s.get(start..).unwrap_or_default());
    }
    out
}

/// The number of characters of `s`.
pub(crate) fn count(s: &str) -> usize {
    if s.is_ascii() {
        // CR LF is the only multi-scalar ASCII character.
        return s.len() - s.matches("\r\n").count();
    }
    graphemes(s).len()
}

/// Scalars that extend the previous character.
fn is_extend(c: char) -> bool {
    matches!(u32::from(c),
        0x0300..=0x036F      // combining diacritical marks
        | 0x0483..=0x0489
        | 0x0591..=0x05BD
        | 0x0610..=0x061A
        | 0x064B..=0x065F
        | 0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E
        | 0x1AB0..=0x1AFF
        | 0x1DC0..=0x1DFF
        | 0x200C | 0x200D    // ZWNJ, ZWJ
        | 0x20D0..=0x20FF    // combining marks for symbols (keycaps)
        | 0x302A..=0x302F
        | 0x3099 | 0x309A
        | 0xFE00..=0xFE0F    // variation selectors
        | 0xFE20..=0xFE2F
        | 0x1F3FB..=0x1F3FF  // emoji skin-tone modifiers
        | 0xE0020..=0xE007F  // tags (subdivision flags)
        | 0xE0100..=0xE01EF)
}

fn is_regional(c: char) -> bool {
    matches!(u32::from(c), 0x1F1E6..=0x1F1FF)
}

/// Emoji-like scalars that follow a zero-width joiner.
fn is_pictographic(c: char) -> bool {
    matches!(u32::from(c), 0x2190..=0x2BFF | 0x1F000..=0x1FAFF)
}

#[cfg(test)]
mod tests {
    use super::{count, graphemes};

    #[test]
    fn clusters() {
        assert_eq!(graphemes("abc"), ["a", "b", "c"]);
        assert_eq!(count("cafe\u{301}"), 4);
        assert_eq!(count("👍🏽"), 1);
        assert_eq!(count("👨‍👩‍👧"), 1);
        assert_eq!(count("🇫🇷🇩🇪"), 2);
        assert_eq!(count("a\r\nb"), 3);
        assert_eq!(count("1️⃣"), 1);
        assert_eq!(count(""), 0);
        assert_eq!(graphemes("e\u{301}x"), ["e\u{301}", "x"]);
    }
}
