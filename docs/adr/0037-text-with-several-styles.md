# ADR-0037 — Text with several styles

- Status: accepted (Stage 24)
- Date: 2026-12-25
- Extends ADR-0032 §4: the parts of an `AttributedString` now keep their own attributes.

## Context
Up to 0.4.1 a `Text` had one style. `Text("**bold**")` showed its asterisks, `Text("\(Text("54").bold()) bpm")` and
`Text("a") + Text("b").bold()` lost their styles, and an `AttributedString` had the attributes of the whole string or
none. Agents write all of these, and nothing was reported: the screen was simply wrong.

The difficulty is not the painting. A localized string crosses the whole engine as a string: the program stores it,
passes it to its own views, puts it in a `Label`, a `Button`, a navigation title. Changing its type everywhere would
touch every initializer that takes a title.

## Decision

### 1. Who reads Markdown
The interpreter, at the place where Swift makes a `LocalizedStringKey`: a literal given to a parameter that shows
text, a literal whose type is `LocalizedStringKey`, or `LocalizedStringKey(string)`. A `String` variable, `verbatim:`
and the `value:` of a `LabeledContent` are not read, as on iOS. `markdown.rs` is a small reader of the inline grammar
(emphasis, code, strikethrough, links, automatic links, escapes, `^[…](inflect: true)`), without a dependency.
In these literals an interpolated `Int` is grouped (`12,345`) and a `Double` has six decimals, as on iOS.

### 2. Marks in the string
The result is still a string. Characters of the private use plane 16 say that a style starts: one per combination of
bold, italic, code, strikethrough and link. A `Text` interpolated in a `Text` is another private character, an index in
a table of the interpreter. Marks only exist in localized strings, which a program cannot read back as a `String`:
`String(localized:)`, the UI tree, the diagnostics and the accessibility labels get the text without them.

### 3. One paragraph with runs
The runtime reads a `Text` as a list of parts, each in its own environment (`rich.rs`), then makes one text node.
`TextDraw.runs` is empty when the parts have the same style, which is the case of nearly every text: that path, its
layout and its pixels are the same as before. Otherwise each run has its font, color, lines and background, and the
paragraph is shaped once (`layout_spans`), so that lines break across styles.

### 4. `AttributedString`
The prelude type holds an array of parts. `a[range].font = …` splits them; `range(of:)`, `append`, `runs`, `characters`
and `AttributedString(markdown:)` work on them.

## Consequences
- No golden image of a text with one style changed.
- The tree gives the text of a node with several styles as one string, with the property `styled` that lists the runs.
- Not done: tapping a link inside a text; `code` is drawn with Inter, as every monospaced text (no such font is
  bundled); `baselineOffset`, `kerning` and `tracking` of one part of a text.
- A string that really contains characters of plane 16 (nobody assigns them) would lose them.

## Alternatives
- *A type for localized strings in every value*: correct, but hundreds of places read a title as a string.
- *One node per styled part in a row*: cannot wrap lines.
- *`pulldown-cmark`*: 100 to 200 KiB for block syntax that `Text` ignores, and without `inflect`.
