//! Characters the bundled fonts do not have: emoji, Chinese, Japanese, Korean and symbols (ADR-0036).
//!
//! The engine reads no system font. Whoever embeds it may give a [`FallbackFonts`]: it is asked for
//! a font only when a text has a character that needs it, and hands over its bytes (on Windows,
//! `swiftpeek-shell-win` maps the font files of the system). Without one, as in every test and golden,
//! these characters are Inter's "no glyph" box. Either way a character that no font has is listed in
//! [`crate::TextLayout::missing`].
//!
//! [`TextSystem::segments`] cuts a text into the ranges that leave the bundled fonts. A text
//! without any is laid out exactly as if this module did not exist.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, OnceLock};

use parley::FontData;
use parley::fontique::Blob;
use read_fonts::types::GlyphId;
use read_fonts::{FontRef, TableProvider};

use crate::{FontSpec, TextSystem};

/// A font the bundled ones are completed with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FallbackFont {
    /// Color emoji.
    Emoji,
    /// Symbols in one color (arrows, mathematics, the text form of emoji).
    Symbols,
    /// Japanese: kana and the Japanese form of Han characters.
    Japanese,
    /// Simplified Chinese.
    SimplifiedChinese,
    /// Traditional Chinese.
    TraditionalChinese,
    /// Korean.
    Korean,
}

impl FallbackFont {
    /// Whether the font exists in a bold version worth asking for.
    fn has_bold(self) -> bool {
        !matches!(self, Self::Emoji | Self::Symbols)
    }
}

/// Bytes of a font that several text systems share.
pub type FontBytes = Arc<dyn AsRef<[u8]> + Send + Sync>;

/// A font file (one face of it), shared without copies.
#[derive(Debug, Clone)]
pub struct FallbackFile(FontData);

impl FallbackFile {
    /// The face `index` of a font file or collection.
    #[must_use]
    pub fn new(bytes: FontBytes, index: u32) -> Self {
        Self(FontData::new(Blob::new(bytes), index))
    }
}

/// Where the fonts of the characters the engine does not have come from.
pub trait FallbackFonts: Send + Sync {
    /// The file of `font`, in its bold version or not; `None` if there is none. Called at most once
    /// per font by each text system, and only when a text needs it.
    fn font(&self, font: FallbackFont, bold: bool) -> Option<FallbackFile>;
}

static INSTALLED: OnceLock<Arc<dyn FallbackFonts>> = OnceLock::new();

/// Gives every text system created from now on in this process the fonts of `fonts`. The first call
/// wins. Programs call it, libraries and tests do not: their output stays the same everywhere.
pub fn install_fallback_fonts(fonts: Arc<dyn FallbackFonts>) {
    let _ = INSTALLED.set(fonts);
}

/// What [`install_fallback_fonts`] installed.
pub(crate) fn installed() -> Option<Arc<dyn FallbackFonts>> {
    INSTALLED.get().cloned()
}

/// The language a text is in, as far as the form of its Han characters is concerned: Unicode gives
/// `直` one number, and each language its own drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Language {
    /// Neither Chinese, Japanese nor Korean: the text itself decides (Japanese with kana, Korean
    /// with hangul, else simplified Chinese).
    #[default]
    Other,
    /// Japanese.
    Japanese,
    /// Chinese, simplified.
    SimplifiedChinese,
    /// Chinese, traditional.
    TraditionalChinese,
    /// Korean.
    Korean,
}

impl Language {
    /// The language of a locale identifier (`ja_JP`, `zh-Hant-HK`, `ko`).
    #[must_use]
    pub fn of_locale(id: &str) -> Self {
        let id = id.to_ascii_lowercase().replace('-', "_");
        let mut parts = id.split('_');
        match parts.next() {
            Some("ja") => Self::Japanese,
            Some("ko") => Self::Korean,
            Some("zh") => {
                // The script, else the one of the region.
                match parts.next() {
                    Some("hant" | "tw" | "hk" | "mo") => Self::TraditionalChinese,
                    _ => Self::SimplifiedChinese,
                }
            }
            _ => Self::Other,
        }
    }

    /// This language, or the one the characters of `text` tell.
    pub(crate) fn or_of(self, text: &str) -> Self {
        if self != Self::Other || text.is_ascii() {
            return self;
        }
        let mut found = Self::Other;
        for c in text.chars() {
            match script(c) {
                Some(Script::Kana) => return Self::Japanese,
                Some(Script::Hangul) => found = Self::Korean,
                Some(Script::Bopomofo) if found == Self::Other => {
                    found = Self::TraditionalChinese;
                }
                _ => {}
            }
        }
        found
    }

    /// The font of Han characters.
    fn han(self) -> FallbackFont {
        match self {
            Self::Japanese => FallbackFont::Japanese,
            Self::Korean => FallbackFont::Korean,
            Self::TraditionalChinese => FallbackFont::TraditionalChinese,
            Self::Other | Self::SimplifiedChinese => FallbackFont::SimplifiedChinese,
        }
    }
}

/// The East Asian scripts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Script {
    Kana,
    Hangul,
    Bopomofo,
    /// Han characters, and the punctuation and width forms the three languages share.
    Han,
}

fn script(c: char) -> Option<Script> {
    match c {
        '\u{3040}'..='\u{30FF}'
        | '\u{31F0}'..='\u{31FF}'
        | '\u{FF66}'..='\u{FF9F}'
        | '\u{1AFF0}'..='\u{1B16F}' => Some(Script::Kana),
        '\u{1100}'..='\u{11FF}'
        | '\u{3130}'..='\u{318F}'
        | '\u{A960}'..='\u{A97F}'
        | '\u{AC00}'..='\u{D7FF}'
        | '\u{FFA1}'..='\u{FFDC}' => Some(Script::Hangul),
        '\u{3100}'..='\u{312F}' | '\u{31A0}'..='\u{31BF}' => Some(Script::Bopomofo),
        '\u{2E80}'..='\u{303F}'
        | '\u{3190}'..='\u{319F}'
        | '\u{31C0}'..='\u{31EF}'
        | '\u{3200}'..='\u{4DBF}'
        | '\u{4E00}'..='\u{9FFF}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{FE10}'..='\u{FE1F}'
        | '\u{FE30}'..='\u{FE4F}'
        | '\u{FF01}'..='\u{FF65}'
        | '\u{FFE0}'..='\u{FFE6}'
        | '\u{20000}'..='\u{3FFFF}' => Some(Script::Han),
        _ => None,
    }
}

const TEXT_STYLE: char = '\u{FE0E}';
const EMOJI_STYLE: char = '\u{FE0F}';
const JOINER: char = '\u{200D}';
const KEYCAP: char = '\u{20E3}';
const BLACK_FLAG: char = '\u{1F3F4}';

fn is_regional(c: char) -> bool {
    matches!(c, '\u{1F1E6}'..='\u{1F1FF}')
}

fn is_skin_tone(c: char) -> bool {
    matches!(c, '\u{1F3FB}'..='\u{1F3FF}')
}

fn is_tag(c: char) -> bool {
    matches!(c, '\u{E0020}'..='\u{E007F}')
}

/// Characters that draw nothing by themselves: never reported as missing.
fn is_invisible(c: char) -> bool {
    c.is_control()
        || c.is_whitespace()
        || matches!(c,
            '\u{AD}' | '\u{34F}' | '\u{61C}' | '\u{115F}' | '\u{1160}' | '\u{3164}' | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{E0000}'..='\u{E0FFF}')
}

/// How many characters of `c` the emoji that starts there takes, and whether they ask for an emoji
/// (a variation selector, a skin tone, a joiner, a keycap) instead of leaving it to the fonts.
fn emoji_sequence(c: &[(usize, char)]) -> (usize, bool) {
    let at = |i: usize| c.get(i).map(|(_, c)| *c);
    let (mut n, mut asked) = (1, false);
    loop {
        while let Some(next) = at(n)
            && (next == EMOJI_STYLE || next == KEYCAP || is_skin_tone(next) || is_tag(next))
        {
            asked = true;
            n += 1;
        }
        if at(n) == Some(JOINER)
            && at(n + 1).is_some_and(|c| c >= '\u{2190}' && script(c).is_none())
        {
            asked = true;
            n += 2;
        } else {
            return (n, asked);
        }
    }
}

/// The flag that starts at `c`: how many characters it takes, and the letters of its region (`FR`;
/// `ENG` for the tag sequence `gbeng`).
fn flag(c: &[(usize, char)]) -> Option<(usize, Letters)> {
    let first = c.first()?.1;
    let upper = |v: u32| u8::try_from(v).ok().filter(u8::is_ascii_uppercase);
    if is_regional(first) {
        let second = c.get(1).map(|(_, c)| *c).filter(|c| is_regional(*c))?;
        let letter = |c: char| upper(u32::from(c) - 0x1F1E6 + u32::from(b'A'));
        return Some((2, [letter(first)?, letter(second)?, 0]));
    }
    if first != BLACK_FLAG {
        return None;
    }
    let tags: Vec<char> = c
        .iter()
        .skip(1)
        .map(|(_, c)| *c)
        .take_while(|c| is_tag(*c))
        .collect();
    // `gb`, three letters, and the end of the sequence.
    let [_, _, a, b, d, '\u{E007F}'] = tags.as_slice() else {
        return None;
    };
    let letter = |c: char| upper((u32::from(c) - 0xE0000).wrapping_sub(0x20));
    Some((7, [letter(*a)?, letter(*b)?, letter(*d)?]))
}

/// Two or three capital letters (the last one may be 0).
pub(crate) type Letters = [u8; 3];

/// What a range of a text is, for the lines made of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Mark {
    /// Text in the bundled or project fonts.
    #[default]
    Text,
    /// Text in a fallback font.
    Fallback,
    /// Emoji.
    Emoji,
    /// A flag that the emoji font does not have (its position in the text keeps equal ones apart).
    Flag(Letters, u32),
}

/// A range of a text that leaves the bundled fonts.
#[derive(Debug, Clone)]
pub(crate) struct Segment {
    pub(crate) range: Range<usize>,
    pub(crate) mark: Mark,
    /// The family it is set in (`None`: the bundled ones).
    pub(crate) family: Option<Arc<str>>,
    /// Korean: lines break between words only.
    pub(crate) keep_words: bool,
}

/// A fallback font a text system has opened.
pub(crate) struct Face {
    font: FontData,
    family: Arc<str>,
}

impl Face {
    fn glyph(&self, c: char) -> Option<GlyphId> {
        glyph(self.font.data.as_ref(), self.font.index, c)
    }

    /// Has a glyph in color for `c` (or any glyph, in a font without the `COLR` table; the frame of
    /// keycaps, which only has colors around a digit).
    fn has_color(&self, c: char) -> bool {
        let Some(id) = self.glyph(c) else {
            return false;
        };
        if c == KEYCAP {
            return true;
        }
        let Some(colr) = FontRef::from_index(self.font.data.as_ref(), self.font.index)
            .ok()
            .and_then(|f| f.colr().ok())
        else {
            return true;
        };
        colr.v1_base_glyph(id).is_some() || colr.v0_base_glyph(id).is_some()
    }
}

/// The glyph of `c` in a font file.
pub(crate) fn glyph(data: &[u8], index: u32, c: char) -> Option<GlyphId> {
    let font = FontRef::from_index(data, index).ok()?;
    font.cmap()
        .ok()?
        .map_codepoint(c)
        .filter(|g| g.to_u32() != 0)
}

/// The fallback fonts of a text system, and what it knows of the characters met so far.
#[derive(Default)]
pub(crate) struct Fallback {
    source: Option<Arc<dyn FallbackFonts>>,
    faces: HashMap<(FallbackFont, bool), Option<Face>>,
    /// Characters the bundled fonts have.
    bundled: HashMap<char, bool>,
    /// Flags the emoji font has.
    flags: HashMap<Letters, bool>,
    /// See `TextSystem::flag_size`.
    pub(crate) flag_sizes: HashMap<Letters, f32>,
}

impl Fallback {
    pub(crate) fn new(source: Option<Arc<dyn FallbackFonts>>) -> Self {
        Self {
            source,
            ..Self::default()
        }
    }
}

/// Characters remembered before the memory is cleared.
const MEMORY: usize = 16_384;

impl TextSystem {
    /// The bundled fonts have `c`.
    fn bundles(&mut self, c: char) -> bool {
        if c.is_ascii() {
            return true;
        }
        if let Some(known) = self.fallback.bundled.get(&c) {
            return *known;
        }
        let has = [
            crate::INTER_VARIABLE,
            crate::NOTO_SANS_ARABIC,
            crate::NOTO_SANS_HEBREW,
        ]
        .into_iter()
        .any(|font| glyph(font, 0, c).is_some());
        if self.fallback.bundled.len() >= MEMORY {
            self.fallback.bundled.clear();
        }
        self.fallback.bundled.insert(c, has);
        has
    }

    /// The fallback font `font`, opened now if it was not yet.
    fn face(&mut self, font: FallbackFont, bold: bool) -> Option<&Face> {
        let bold = bold && font.has_bold();
        if !self.fallback.faces.contains_key(&(font, bold)) {
            let source = self.fallback.source.clone()?;
            let file = source
                .font(font, bold)
                .or_else(|| bold.then(|| source.font(font, false)).flatten());
            let face = file.and_then(|f| self.register(f));
            self.fallback.faces.insert((font, bold), face);
        }
        self.fallback.faces.get(&(font, bold))?.as_ref()
    }

    /// Makes a font known to the shaper, under its own family name.
    fn register(&mut self, FallbackFile(font): FallbackFile) -> Option<Face> {
        let registered = self.fcx.collection.register_fonts(font.data.clone(), None);
        let (id, _) = registered
            .into_iter()
            .find(|(_, faces)| faces.iter().any(|f| f.index() == font.index))?;
        let family = Arc::from(self.fcx.collection.family_name(id)?.replace('"', ""));
        Some(Face { font, family })
    }

    /// The first font of `fonts` that has `c`.
    fn first_with(&mut self, fonts: &[FallbackFont], c: char, bold: bool) -> Option<Arc<str>> {
        fonts.iter().find_map(|&font| {
            let face = self.face(font, bold)?;
            face.glyph(c)?;
            Some(Arc::clone(&face.family))
        })
    }

    /// The emoji font, if it has `c` in color.
    fn emoji_with(&mut self, c: char) -> Option<Arc<str>> {
        let face = self.face(FallbackFont::Emoji, false)?;
        face.has_color(c).then(|| Arc::clone(&face.family))
    }

    /// The emoji font, if it draws the flag `text` as one glyph.
    fn emoji_with_flag(&mut self, text: &str, letters: Letters) -> Option<Arc<str>> {
        let family = Arc::clone(&self.face(FallbackFont::Emoji, false)?.family);
        let known = self.fallback.flags.get(&letters).copied();
        let has = known.unwrap_or_else(|| {
            // One glyph: a font may have the letters of a flag but not the flag. And not the black
            // flag alone: a font without the flag of Scotland leaves the tags after it out.
            let glyphs = self.glyphs_in(text, &family);
            let first = text.chars().next().map(String::from).unwrap_or_default();
            let has =
                glyphs.len() == 1 && glyphs != [0] && glyphs != self.glyphs_in(&first, &family);
            self.fallback.flags.insert(letters, has);
            has
        });
        has.then_some(family)
    }

    /// The ranges of `text` that leave the bundled fonts (and the project's font of `spec`), and the
    /// characters that no font has.
    pub(crate) fn segments(&mut self, text: &str, spec: &FontSpec) -> (Vec<Segment>, Vec<char>) {
        let (mut out, mut missing): (Vec<Segment>, Vec<char>) = (Vec::new(), Vec::new());
        if text.is_ascii() {
            return (out, missing);
        }
        let own = self.project_font(spec);
        // What the weights of the fonts give for a text of this weight (CSS font matching).
        let bold = spec.weight > 500.0;
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        let mut i = 0;
        while let Some(rest) = chars.get(i..).filter(|r| !r.is_empty()) {
            let Some(&(start, c)) = rest.first() else {
                break;
            };
            let end_of = |n: usize| chars.get(i + n).map_or(text.len(), |(at, _)| *at);
            let mut push = |n: usize, mark: Mark, family: Option<Arc<str>>, keep_words: bool| {
                let end = end_of(n);
                if let Some(last) = out.last_mut()
                    && last.range.end == start
                    && (last.mark, &last.family, last.keep_words) == (mark, &family, keep_words)
                {
                    last.range.end = end;
                } else {
                    out.push(Segment {
                        range: start..end,
                        mark,
                        family,
                        keep_words,
                    });
                }
            };
            if let Some((n, letters)) = flag(rest) {
                let flag = text.get(start..end_of(n)).unwrap_or("");
                match self.emoji_with_flag(flag, letters) {
                    Some(family) => push(n, Mark::Emoji, Some(family), false),
                    None => {
                        let at = u32::try_from(start).unwrap_or(u32::MAX);
                        push(n, Mark::Flag(letters, at), None, false);
                    }
                }
                i += n;
                continue;
            }
            // `1️⃣`: the only emoji that start with a character of plain text.
            let (n, asked) = if c.is_ascii() {
                let keycap = rest.iter().take(3).any(|(_, c)| *c == KEYCAP);
                match (c, keycap) {
                    ('0'..='9' | '#' | '*', true) => emoji_sequence(rest),
                    _ => (1, false),
                }
            } else {
                emoji_sequence(rest)
            };
            let has = c.is_ascii()
                || own
                    .as_ref()
                    .is_some_and(|(data, index)| glyph(data, *index, c).is_some())
                || self.bundles(c);
            // Inter has ⬜, which is an emoji without asking.
            let is_text = has && c != '\u{2B1C}' && !asked;
            if is_text || is_invisible(c) {
                i += 1;
                continue;
            }
            let as_text = rest.get(1).is_some_and(|(_, c)| *c == TEXT_STYLE);
            if !as_text
                && (script(c).is_none() || asked)
                // The digit of a keycap has no color of its own.
                && let Some(family) = self.emoji_with(if c.is_ascii() { KEYCAP } else { c })
            {
                push(n, Mark::Emoji, Some(family), false);
                i += n;
                continue;
            }
            if has {
                // An emoji asked for, and no emoji font: what the text fonts lack of it.
                let lacks = rest
                    .iter()
                    .take(n)
                    .map(|(_, c)| *c)
                    .find(|c| !is_invisible(*c) && !is_skin_tone(*c) && !self.bundles(*c));
                missing.extend(lacks.filter(|c| !missing.contains(c)));
                i += n;
                continue;
            }
            let han = spec.language.han();
            let family = match script(c) {
                Some(Script::Kana) => self.first_with(
                    &[FallbackFont::Japanese, han, FallbackFont::Korean],
                    c,
                    bold,
                ),
                Some(Script::Hangul) => self.first_with(&[FallbackFont::Korean], c, bold),
                Some(Script::Bopomofo) => {
                    self.first_with(&[FallbackFont::TraditionalChinese, han], c, bold)
                }
                Some(Script::Han) => self.first_with(
                    &[
                        han,
                        FallbackFont::SimplifiedChinese,
                        FallbackFont::TraditionalChinese,
                        FallbackFont::Japanese,
                        FallbackFont::Korean,
                    ],
                    c,
                    bold,
                ),
                // Not a script whose fonts are asked for: do not open files for nothing.
                None if c < '\u{2000}' || matches!(c, '\u{E000}'..='\u{F8FF}') => None,
                None => self.first_with(&[FallbackFont::Symbols, han], c, bold),
            };
            if family.is_some() {
                push(1, Mark::Fallback, family, script(c) == Some(Script::Hangul));
                i += 1;
            } else {
                if !missing.contains(&c) {
                    missing.push(c);
                }
                // The parts of an emoji are not reported one by one.
                i += n;
            }
        }
        (out, missing)
    }
}
