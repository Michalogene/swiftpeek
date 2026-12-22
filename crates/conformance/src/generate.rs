//! Harness sources: each fixture copied into the harness app with its previews moved into a
//! registry the app iterates, and its identifiers turned into frame probes.
//!
//! The copy differs from the fixture in three ways only:
//! - `#Preview { … }` macros are removed; their bodies become `ConformanceFixture` entries
//!   (`static let` members of `ConformanceFixtures`) at the end of the same file, so private
//!   types of the fixture stay visible to them;
//! - `.accessibilityIdentifier(` becomes [`PROBE`], a harness modifier that sets the same
//!   identifier and records the view's global frame (`conformance/harness/Sources/Probe.swift`);
//! - a top-level name already declared by an earlier fixture (two fixtures may both declare
//!   `SafeAreaView`) is renamed in the later file, as a whole word, because every fixture is
//!   compiled into one module.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use swiftpeek_index::{PreviewSource, extract};
use swiftpeek_syntax::{Span, parse_file};

/// The harness modifier that replaces `.accessibilityIdentifier(` in the copies.
pub const PROBE: &str = ".conformanceIdentifier(";

/// The modifier the fixtures use to name the views to compare.
pub const IDENTIFIER: &str = ".accessibilityIdentifier(";

/// Name of the generated file listing every entry.
pub const LIST_FILE: &str = "ConformanceFixtureList.swift";

/// Name of the generated file listing the SF Symbols whose metrics the harness records.
pub const SYMBOLS_FILE: &str = "ConformanceSymbolList.swift";

/// A fixture file to compile into the harness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureSource {
    /// Path under `fixtures/`, with `/` separators (`layout/L01_VStackAlignment.swift`).
    pub rel: String,
    /// Swift source.
    pub source: String,
}

/// A generated Swift file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedFile {
    /// File name (no directory).
    pub name: String,
    /// Contents.
    pub contents: String,
}

/// One preview the harness renders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Fixture path under `fixtures/`.
    pub file: String,
    /// Index of the preview in the file (as `swiftpeek render --preview`).
    pub preview: usize,
    /// Preview label.
    pub label: String,
    /// Swift name of the registry member.
    pub symbol: String,
}

/// The harness sources of a set of fixtures.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Generated {
    /// The files to write, the list file last.
    pub files: Vec<GeneratedFile>,
    /// Every preview, in file order.
    pub entries: Vec<Entry>,
    /// `file: Old → New` for each renamed declaration.
    pub renamed: Vec<String>,
    /// `file #n: reason` for each preview left out.
    pub skipped: Vec<String>,
}

/// One screen as an app of its own (`cargo xtask conformance screens`): the source without its
/// `#Preview` macros, followed by an `@main` app that shows the first preview full screen.
/// `None` without a preview that can stand alone. Parses Swift: call it on a large stack.
#[must_use]
pub fn standalone(source: &str) -> Option<String> {
    let facts = extract(&parse_file(source));
    let first = facts
        .previews
        .first()
        .filter(|p| p.previewables.is_empty())?;
    let body = slice(source, first.body)?.trim();
    let body = if body.starts_with('{') {
        body.to_owned()
    } else {
        format!("{{\n{body}\n}}")
    };
    let cuts: Vec<Span> = facts
        .previews
        .iter()
        .filter(|p| matches!(p.source, PreviewSource::Macro))
        .map(|p| p.span)
        .collect();
    Some(format!(
        "{copy}\n\nstruct SwiftPeekScreenRoot<Content: View>: View {{\n    \
         @ViewBuilder var content: () -> Content\n    \
         var body: some View {{ content() }}\n}}\n\n\
         @main\nstruct SwiftPeekScreenApp: App {{\n    var body: some Scene {{\n        \
         WindowGroup {{ SwiftPeekScreenRoot {body} }}\n    }}\n}}\n",
        copy = without(source, &cuts),
    ))
}

/// Generates the harness sources for `sources` (sorted by path first, so the output is the
/// same whatever order they come in). Parses Swift: call it on a large stack
/// ([`swiftpeek_interp::on_large_stack`]).
#[must_use]
pub fn generate(sources: &[FixtureSource]) -> Generated {
    let mut sorted: Vec<&FixtureSource> = sources.iter().collect();
    sorted.sort_by(|a, b| a.rel.cmp(&b.rel));
    let mut out = Generated::default();
    let mut taken: BTreeSet<String> = BTreeSet::new();
    for src in sorted {
        let stem = sanitize(src.rel.trim_end_matches(".swift"));
        let parsed = parse_file(&src.source);
        let facts = extract(&parsed);
        let mut renames: BTreeMap<String, String> = BTreeMap::new();
        for sym in &facts.symbols {
            if !taken.insert(sym.name.clone()) {
                let new = format!("{}_{stem}", sym.name);
                out.renamed
                    .push(format!("{}: {} → {new}", src.rel, sym.name));
                renames.insert(sym.name.clone(), new);
            }
        }
        let mut cuts: Vec<Span> = Vec::new();
        let mut members = String::new();
        for (n, p) in facts.previews.iter().enumerate() {
            if matches!(p.source, PreviewSource::Macro) {
                cuts.push(p.span);
            }
            if !p.previewables.is_empty() {
                out.skipped
                    .push(format!("{} #{n}: @Previewable is not supported", src.rel));
                continue;
            }
            let Some(body) = slice(&src.source, p.body) else {
                out.skipped
                    .push(format!("{} #{n}: preview body out of range", src.rel));
                continue;
            };
            let body = body.trim();
            let body = if body.starts_with('{') {
                body.to_owned()
            } else {
                format!("{{\n{body}\n}}")
            };
            let symbol = format!("fixture_{stem}_{n}");
            let _ = write!(
                members,
                "\n    static let {symbol} = ConformanceFixture(\n        file: {file},\n        \
                 preview: {n},\n        label: {label},\n        dark: {dark},\n        \
                 landscape: {landscape},\n        \
                 make: {{ AnyView(ConformancePreviewRoot {body}) }}\n    )\n",
                file = swift_string(&src.rel),
                label = swift_string(&p.label),
                dark = crate::is_dark(&src.rel),
                landscape = crate::is_landscape(&src.rel),
                body = transform(&body, &renames),
            );
            out.entries.push(Entry {
                file: src.rel.clone(),
                preview: n,
                label: p.label.clone(),
                symbol,
            });
        }
        let copy = transform(&without(&src.source, &cuts), &renames);
        let mut contents = format!(
            "// Generated by `cargo xtask conformance prepare` from fixtures/{}. Do not edit.\n\n",
            src.rel
        );
        contents.push_str(copy.trim_end());
        contents.push('\n');
        if !members.is_empty() {
            let _ = write!(contents, "\nextension ConformanceFixtures {{{members}}}\n");
        }
        out.files.push(GeneratedFile {
            name: format!("Fixture_{stem}.swift"),
            contents,
        });
    }
    out.files.push(symbol_list());
    let mut list = String::from(
        "// Generated by `cargo xtask conformance prepare`. Do not edit.\n\n\
         extension ConformanceFixtures {\n    static let all: [ConformanceFixture] = [\n",
    );
    for e in &out.entries {
        let _ = writeln!(list, "        {},", e.symbol);
    }
    list.push_str("    ]\n}\n");
    out.files.push(GeneratedFile {
        name: LIST_FILE.to_owned(),
        contents: list,
    });
    out
}

/// The SF Symbol names SwiftPeek maps (`crates/symbols`), for the harness to measure
/// (`conformance/harness/Sources/Symbols.swift`): sizes only, no artwork.
fn symbol_list() -> GeneratedFile {
    let mut contents = String::from(
        "// Generated by `cargo xtask conformance prepare` from crates/symbols. Do not edit.\n\n\
         enum ConformanceSymbols {\n    static let names: [String] = [\n",
    );
    for (name, _) in swiftpeek_symbols::names() {
        let _ = writeln!(contents, "        {},", swift_string(name));
    }
    contents.push_str("    ]\n}\n");
    GeneratedFile {
        name: SYMBOLS_FILE.to_owned(),
        contents,
    }
}

/// The literal identifiers (`.accessibilityIdentifier("…")` without interpolation) of a
/// source, in order.
#[must_use]
pub fn literal_identifiers(source: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut rest = source;
    while let Some(i) = rest.find(IDENTIFIER) {
        rest = rest.get(i + IDENTIFIER.len()..).unwrap_or("");
        let Some(lit) = rest.strip_prefix('"') else {
            continue;
        };
        if let Some(end) = lit.find('"') {
            let id = lit.get(..end).unwrap_or("");
            if !id.contains('\\') {
                ids.push(id.to_owned());
            }
        }
    }
    ids
}

/// Renames whole words, then turns identifiers into probes.
fn transform(text: &str, renames: &BTreeMap<String, String>) -> String {
    rename_words(text, renames).replace(IDENTIFIER, PROBE)
}

/// Replaces every identifier-like word of `text` found in `map`.
fn rename_words(text: &str, map: &BTreeMap<String, String>) -> String {
    if map.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let flush = |out: &mut String, word: &mut String| {
        match map.get(word.as_str()) {
            Some(new) => out.push_str(new),
            None => out.push_str(word),
        }
        word.clear();
    };
    for c in text.chars() {
        if c.is_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            flush(&mut out, &mut word);
            out.push(c);
        }
    }
    flush(&mut out, &mut word);
    out
}

/// `source` without the byte ranges of `cuts` (each replaced by a short comment).
fn without(source: &str, cuts: &[Span]) -> String {
    let mut cuts: Vec<Span> = cuts.to_vec();
    cuts.sort_by_key(|s| s.start);
    let mut out = String::with_capacity(source.len());
    let mut at = 0usize;
    for c in cuts {
        let (start, end) = (c.start as usize, c.end as usize);
        if start < at || end > source.len() {
            continue;
        }
        let (Some(keep), true) = (source.get(at..start), source.is_char_boundary(end)) else {
            continue;
        };
        out.push_str(keep);
        out.push_str("// #Preview: moved to the ConformanceFixtures registry below.");
        at = end;
    }
    out.push_str(source.get(at..).unwrap_or(""));
    out
}

fn slice(source: &str, span: Span) -> Option<&str> {
    source.get(span.start as usize..span.end as usize)
}

/// A Swift identifier fragment from a path (`layout/L01_X` → `layout_L01_X`).
fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

/// A Swift string literal.
fn swift_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
