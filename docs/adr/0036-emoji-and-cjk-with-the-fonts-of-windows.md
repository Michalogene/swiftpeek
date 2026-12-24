# ADR-0036 — Emoji, Chinese, Japanese and Korean with the fonts of Windows

- Status: accepted (Stage 23)
- Date: 2026-12-24
- Supersedes the last sentence of ADR-0003 ("Decision") on the fallback to system fonts; extends ADR-0021 §2.
  Number 0035 is reserved by work that is not on this branch.

## Context
Up to 0.4.0 an emoji or a Chinese, Japanese or Korean character was drawn as a "no glyph" box, without a word
about it. Code written by agents is full of emoji. A font for each of these scripts weighs 5 to 20 MB, more than
the whole budget of the executable (20 MiB), and the emoji of Apple cannot be redistributed. Windows 10 and 11
come with fonts for all of them.

## Decision

### 1. The fonts installed with Windows, read in place
| For | File in `Windows\Fonts` |
|---|---|
| Emoji | Segoe UI Emoji (`seguiemj.ttf`) |
| Symbols the bundled fonts do not have | Segoe UI Symbol (`seguisym.ttf`) |
| Japanese | Yu Gothic Medium and Bold, else MS Gothic |
| Chinese | Microsoft YaHei (simplified), Microsoft JhengHei (traditional), else SimSun, MingLiU |
| Korean | Malgun Gothic |

They are never copied: not in the repository, not in the executable, not in the release archive. If the font of
one language does not have a Han character, the others are tried.

### 2. The engine asks, the shell answers
`swiftpeek_text::FallbackFonts` is a trait with one question: the file of this font, in this weight? The engine
crates stay portable and without `unsafe`. `shell-win/src/fonts.rs` answers with a **read-only mapping** of the
file, kept open without write sharing so that nobody changes the bytes under it. `swiftpeek` installs the provider
once, at start, for the window, `render` and the MCP server alike.

A file is opened when a text first needs it, once per process. A screen in Latin opens none: it costs neither
time nor memory. Of a mapped font, only the pages of the characters drawn are loaded, and Windows can take them
back.

### 3. What goes to a fallback font
The bundled fonts keep every character they have; a text is cut in ranges, each with one font.
- **Emoji**: characters that are emoji by default, and any sequence that asks for one (variation selector 16, skin
  tones, zero width joiners, keycaps, flags). Characters that are a text by default and that Inter has (❤ ☀ ⚠ ↗)
  stay a text unless they are followed by that selector, as Unicode says.
- **Flags**: Segoe UI Emoji has no flag of a country. A flag the font does not have is drawn as its letters on
  a plate (`FR`, `SCT`) of the width of an emoji, not as two loose letters.
- **Han characters** have forms that differ between languages. They follow the locale of the view, then the script
  of the text itself (kana: Japanese, hangul: Korean), then simplified Chinese.
- Emoji keep their colors and take the opacity of the text; they are neither slanted nor spaced by it.
- Lines break between any two Han characters or kana except where punctuation forbids it, and between words in Korean.
- The line height stays the one of the text style, so a character never moves the rest of the screen.

Editing steps over a whole emoji: a family is one Backspace. `zh_CN`, `zh_TW` and `ko_KR` join the locale table.

### 4. A character without a font is said
`font.missing-glyph` (warning, `asset`) names the characters and the first view that shows them.

### 5. Tests never read a system font
The provider is not installed in unit tests, and the tests that run the executable set
`SWIFTPEEK_SYSTEM_FONTS=0`, which works for anybody who wants pictures that do not depend on the machine.
Small fonts drawn for the project by a script (`fixtures/fonts`, OFL) take the place of the ones of Windows in the
tests of the fallback and in the goldens of `fixtures/languages`.

## Consequences
- **The picture of these characters depends on the version of Windows.** Microsoft redraws its emoji and adds new
  ones with updates; a screenshot with an emoji may differ between two machines. Same machine, same picture; and
  a screen without these characters is the same bytes everywhere, as before. This is the one exception to the rule
  of determinism, and `SWIFTPEEK_SYSTEM_FONTS=0` closes it.
- **The drawing is not the one of iOS.** Emoji have Microsoft's design and are wider (1.37 em); the Chinese,
  Japanese and Korean faces are not PingFang, Hiragino and Apple SD Gothic Neo. Widths, and so line breaks, may
  differ from an iPhone. This was not compared with the simulator.
- Weights are regular or bold, nothing between. Vertical text and ruby are not covered, nor are other scripts
  (Thai, Devanagari…; Arabic and Hebrew have bundled fonts): the new diagnostic reports their characters.
- Outside Windows no provider exists: the characters are boxes, with the diagnostic.
- No new dependency.

## Alternatives
- **Bundling Noto Emoji and Noto CJK** (OFL): the same picture everywhere, but about 10 MB for the emoji and
  15 MB or more per language. Possible later as an optional download.
- **DirectWrite** for the fallback or the drawing: a second text engine in the window only, whereas the pictures
  of the window, of `render` and of MCP must be the same.
- **Reading the files in memory**: simple, but 13 to 20 MB each, for a window that has 50.
