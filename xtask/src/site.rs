//! `cargo xtask site [--out dir] [--repo owner/name] [--check]`: the documentation site
//! (ADR-0028).
//!
//! The site is the repository's own Markdown rendered to static HTML: one page per entry of
//! [`PAGES`] plus one per ADR, a shared stylesheet, no script, no external request. The same
//! input gives the same bytes. Links between pages are rewritten to their HTML files; links to
//! other files of the repository go to GitHub; a link to a file or a heading that does not
//! exist is an error. `--check` (and a unit test, so `cargo test`) verifies the links of every
//! Markdown file of the repository without writing anything.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use pulldown_cmark::{CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd, html};

/// The site's pages: (section, title in the menu, source, output file). ADRs are added from
/// `docs/adr/`.
const PAGES: &[(&str, &str, &str, &str)] = &[
    ("Start", "Overview", "README.md", "index.html"),
    (
        "Start",
        "Using it with agents",
        "docs/agents.md",
        "agents.html",
    ),
    (
        "Start",
        "VS Code extension",
        "editors/vscode/README.md",
        "vscode.html",
    ),
    ("Reference", "MCP server", "docs/mcp.md", "mcp.html"),
    ("Reference", "MCP tools", "docs/tools.md", "tools.html"),
    (
        "Reference",
        "Diagnostic codes",
        "docs/diagnostics.md",
        "diagnostics.html",
    ),
    (
        "Reference",
        "Compatibility",
        "docs/compatibility.md",
        "compatibility.html",
    ),
    (
        "Reference",
        "Device profiles",
        "docs/devices.md",
        "devices.html",
    ),
    ("Reference", "SF Symbols", "docs/symbols.md", "symbols.html"),
    ("Reference", "Changelog", "CHANGELOG.md", "changelog.html"),
    (
        "Contribute",
        "Contributing",
        "CONTRIBUTING.md",
        "contributing.html",
    ),
    (
        "Contribute",
        "Adding SF Symbols",
        "docs/contributing/symbols.md",
        "contributing-symbols.html",
    ),
    (
        "Contribute",
        "Adding a device",
        "docs/contributing/devices.md",
        "contributing-devices.html",
    ),
    (
        "Contribute",
        "Issue triage",
        "docs/contributing/triage.md",
        "triage.html",
    ),
    (
        "Contribute",
        "Architecture",
        "docs/ARCHITECTURE.md",
        "architecture.html",
    ),
    ("Contribute", "Roadmap", "docs/ROADMAP.md", "roadmap.html"),
    ("Contribute", "Releasing", "docs/release.md", "release.html"),
];

const STYLE: &str = include_str!("../site/style.css");
const DEFAULT_REPO: &str = "Michalogene/swiftpeek";

/// Options of `cargo xtask site`.
#[derive(Debug, Clone)]
pub(crate) struct SiteOptions {
    out: PathBuf,
    repo: String,
    check: bool,
}

impl SiteOptions {
    pub(crate) fn parse(root: &Path, args: &[&str]) -> Option<Self> {
        let mut o = Self {
            out: root.join("target").join("site"),
            repo: DEFAULT_REPO.to_owned(),
            check: false,
        };
        let mut it = args.iter();
        while let Some(&flag) = it.next() {
            match flag {
                "--check" => o.check = true,
                "--out" => o.out = PathBuf::from(*it.next()?),
                "--repo" => o.repo = (*it.next()?).to_owned(),
                _ => return None,
            }
        }
        Some(o)
    }
}

/// Checks every link, then writes the site (unless `--check`).
pub(crate) fn run(root: &Path, o: &SiteOptions) -> Result<String, String> {
    let checked = check_links(root)?;
    let files = build(root, &o.repo)?;
    if o.check {
        return Ok(format!(
            "{checked} Markdown files: every link resolves; {} site files",
            files.len()
        ));
    }
    for (name, bytes) in &files {
        let path = o.out.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(format!("{} files in {}", files.len(), o.out.display()))
}

// ---------------------------------------------------------------------------------------------
// Markdown
// ---------------------------------------------------------------------------------------------

fn parser(text: &str) -> Parser<'_> {
    Parser::new_ext(
        text,
        Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH,
    )
}

/// GitHub's heading anchor: lowercase, spaces to `-`, only letters, digits, `-` and `_`.
fn slug(text: &str) -> String {
    text.trim()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            '-' | '_' => Some(c),
            c if c.is_alphanumeric() => Some(c),
            _ => None,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// A heading: level, plain text, unique anchor.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Heading {
    level: HeadingLevel,
    text: String,
    anchor: String,
}

fn headings(text: &str) -> Vec<Heading> {
    let mut out: Vec<Heading> = Vec::new();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut current: Option<(HeadingLevel, String)> = None;
    for event in parser(text) {
        match event {
            Event::Start(Tag::Heading { level, .. }) => current = Some((level, String::new())),
            Event::End(TagEnd::Heading(_)) => {
                if let Some((level, text)) = current.take() {
                    let base = slug(&text);
                    let n = seen.entry(base.clone()).or_insert(0);
                    let anchor = if *n == 0 { base } else { format!("{base}-{n}") };
                    *n += 1;
                    out.push(Heading {
                        level,
                        text,
                        anchor,
                    });
                }
            }
            Event::Text(t) | Event::Code(t) | Event::InlineHtml(t) => {
                if let Some((_, text)) = &mut current {
                    text.push_str(&t);
                }
            }
            _ => {}
        }
    }
    out
}

/// Where a link of a Markdown file leads.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Link {
    /// `https:`, `mailto:`…
    External,
    /// A path of the repository (normalized, `/` separators; empty = the root) and an anchor.
    Repo {
        path: String,
        anchor: Option<String>,
    },
    /// Outside the repository.
    Escapes,
}

fn resolve(source: &str, dest: &str) -> Link {
    if dest.contains("://") || dest.starts_with("mailto:") {
        return Link::External;
    }
    let (path, anchor) = match dest.split_once('#') {
        Some((p, a)) => (p, Some(a.to_owned())),
        None => (dest, None),
    };
    if path.is_empty() {
        return Link::Repo {
            path: source.to_owned(),
            anchor,
        };
    }
    let mut parts: Vec<&str> = source.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Link::Escapes;
                }
            }
            p => parts.push(p),
        }
    }
    Link::Repo {
        path: parts.join("/"),
        anchor,
    }
}

// ---------------------------------------------------------------------------------------------
// Links of the whole repository
// ---------------------------------------------------------------------------------------------

/// Directories without documentation of ours (build output, fuzzing state).
const SKIPPED: &[&str] = &[
    "target",
    "spikes/target",
    "fuzz/target",
    "fuzz/corpus",
    "fuzz/artifacts",
];

fn markdown_files(root: &Path, dir: &str, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let path = if dir.is_empty() {
            name.clone()
        } else {
            format!("{dir}/{name}")
        };
        if entry.path().is_dir() {
            let hidden = name.starts_with('.') && name != ".github";
            if !hidden && !SKIPPED.contains(&path.as_str()) {
                markdown_files(root, &path, out);
            }
        } else if name.ends_with(".md") {
            out.push(path);
        }
    }
    out.sort();
}

fn read(root: &Path, path: &str) -> Result<String, String> {
    std::fs::read_to_string(root.join(path))
        .map(|t| t.replace("\r\n", "\n"))
        .map_err(|e| format!("{path}: {e}"))
}

/// Verifies the relative links and anchors of every Markdown file; returns their number.
pub(crate) fn check_links(root: &Path) -> Result<usize, String> {
    let mut files = Vec::new();
    markdown_files(root, "", &mut files);
    let mut anchors: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut broken = Vec::new();
    for file in &files {
        let text = read(root, file)?;
        for event in parser(&text) {
            let (Event::Start(Tag::Link { dest_url, .. })
            | Event::Start(Tag::Image { dest_url, .. })) = event
            else {
                continue;
            };
            if let Some(problem) = link_problem(root, file, &dest_url, &mut anchors) {
                broken.push(format!("{file}: `{dest_url}` {problem}"));
            }
        }
    }
    if broken.is_empty() {
        Ok(files.len())
    } else {
        Err(format!("broken links:\n  {}", broken.join("\n  ")))
    }
}

fn link_problem(
    root: &Path,
    source: &str,
    dest: &str,
    anchors: &mut BTreeMap<String, BTreeSet<String>>,
) -> Option<&'static str> {
    let (path, anchor) = match resolve(source, dest) {
        Link::External => return None,
        Link::Escapes => return Some("leaves the repository"),
        Link::Repo { path, anchor } => (path, anchor),
    };
    if !root.join(&path).exists() {
        return Some("does not exist");
    }
    let anchor = anchor?;
    if !path.ends_with(".md") {
        return None; // `file.rs#L10`
    }
    let known = anchors.entry(path.clone()).or_insert_with(|| {
        let text = read(root, &path).unwrap_or_default();
        headings(&text).into_iter().map(|h| h.anchor).collect()
    });
    (!known.contains(&anchor)).then_some("names a heading that does not exist")
}

// ---------------------------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Page {
    section: &'static str,
    menu: String,
    source: String,
    out: String,
}

fn pages(root: &Path) -> Result<Vec<Page>, String> {
    let mut all: Vec<Page> = PAGES
        .iter()
        .map(|(section, menu, source, out)| Page {
            section,
            menu: (*menu).to_owned(),
            source: (*source).to_owned(),
            out: (*out).to_owned(),
        })
        .collect();
    let mut adrs: Vec<String> = std::fs::read_dir(root.join("docs/adr"))
        .map_err(|e| format!("docs/adr: {e}"))?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".md"))
        .collect();
    adrs.sort();
    for name in adrs {
        let source = format!("docs/adr/{name}");
        let title = headings(&read(root, &source)?)
            .into_iter()
            .next()
            .map_or_else(|| name.clone(), |h| h.text);
        all.push(Page {
            section: "Decisions",
            menu: title,
            source,
            out: format!("adr/{}.html", name.trim_end_matches(".md")),
        });
    }
    Ok(all)
}

/// The files of the site: path, bytes.
pub(crate) fn build(root: &Path, repo: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
    let pages = pages(root)?;
    let by_source: BTreeMap<&str, &str> = pages
        .iter()
        .map(|p| (p.source.as_str(), p.out.as_str()))
        .collect();
    let mut images: BTreeSet<String> = BTreeSet::new();
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("style.css".to_owned(), STYLE.replace("\r\n", "\n").into()),
        // Pages serves the files as they are (no Jekyll).
        (".nojekyll".to_owned(), Vec::new()),
    ];
    for page in &pages {
        let text = read(root, &page.source)?;
        let body = render(root, page, &text, repo, &by_source, &mut images)?;
        files.push((
            page.out.clone(),
            layout(page, &pages, &text, &body, repo).into(),
        ));
    }
    for image in images {
        let bytes = std::fs::read(root.join(&image)).map_err(|e| format!("{image}: {e}"))?;
        files.push((format!("files/{image}"), bytes));
    }
    Ok(files)
}

/// `../` as many times as `out` is deep.
fn up(out: &str) -> String {
    "../".repeat(out.matches('/').count())
}

fn render(
    root: &Path,
    page: &Page,
    text: &str,
    repo: &str,
    by_source: &BTreeMap<&str, &str>,
    images: &mut BTreeSet<String>,
) -> Result<String, String> {
    let mut anchors = headings(text).into_iter();
    let mut events = Vec::new();
    let mut problem = None;
    let base = up(&page.out);
    for event in parser(text) {
        events.push(match event {
            Event::Start(Tag::Heading {
                level,
                classes,
                attrs,
                ..
            }) => Event::Start(Tag::Heading {
                level,
                id: anchors.next().map(|h| CowStr::from(h.anchor)),
                classes,
                attrs,
            }),
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let href = match resolve(&page.source, &dest_url) {
                    Link::External => dest_url,
                    Link::Escapes => {
                        problem = Some(format!("{}: `{dest_url}`", page.source));
                        dest_url
                    }
                    Link::Repo { path, anchor } => {
                        let anchor = anchor.map(|a| format!("#{a}")).unwrap_or_default();
                        match by_source.get(path.as_str()) {
                            Some(_) if path == page.source && !anchor.is_empty() => anchor.into(),
                            Some(out) => format!("{base}{out}{anchor}").into(),
                            None => {
                                let kind = if root.join(&path).is_dir() {
                                    "tree"
                                } else {
                                    "blob"
                                };
                                format!("https://github.com/{repo}/{kind}/main/{path}{anchor}")
                                    .into()
                            }
                        }
                    }
                };
                Event::Start(Tag::Link {
                    link_type,
                    dest_url: href,
                    title,
                    id,
                })
            }
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let src = match resolve(&page.source, &dest_url) {
                    Link::Repo { path, .. } => {
                        let src = format!("{base}files/{path}").into();
                        images.insert(path);
                        src
                    }
                    _ => dest_url,
                };
                Event::Start(Tag::Image {
                    link_type,
                    dest_url: src,
                    title,
                    id,
                })
            }
            // `<file>` in prose is text, never markup: the pages carry no raw HTML.
            Event::Html(t) | Event::InlineHtml(t) => Event::Text(t),
            e => e,
        });
    }
    if let Some(p) = problem {
        return Err(format!("link outside the repository: {p}"));
    }
    let mut out = String::with_capacity(text.len() * 2);
    html::push_html(&mut out, events.into_iter());
    // Wide tables scroll inside their own box.
    Ok(out
        .replace("<table>", "<div class=\"table\"><table>")
        .replace("</table>", "</table></div>"))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn layout(page: &Page, pages: &[Page], text: &str, body: &str, repo: &str) -> String {
    let base = up(&page.out);
    let mut nav = String::new();
    let mut section = "";
    for p in pages {
        if p.section != section {
            if !section.is_empty() {
                nav.push_str("</ul></details>\n");
            }
            section = p.section;
            // The long list of decisions stays folded outside its own pages.
            let open = if section == "Decisions" && page.section != section {
                ""
            } else {
                " open"
            };
            let _ = write!(nav, "<details{open}><summary>{section}</summary><ul>");
        }
        let current = if p.out == page.out {
            " aria-current=\"page\""
        } else {
            ""
        };
        let _ = write!(
            nav,
            "<li><a href=\"{base}{}\"{current}>{}</a></li>",
            p.out,
            escape(&p.menu)
        );
    }
    nav.push_str("</ul></details>");
    let second: Vec<Heading> = headings(text)
        .into_iter()
        .filter(|h| h.level == HeadingLevel::H2)
        .collect();
    let mut toc = String::new();
    if second.len() > 2 {
        toc.push_str("<nav class=\"toc\" aria-label=\"On this page\"><p>On this page</p><ul>");
        for h in &second {
            let _ = write!(
                toc,
                "<li><a href=\"#{}\">{}</a></li>",
                h.anchor,
                escape(&h.text)
            );
        }
        toc.push_str("</ul></nav>");
    }
    let title = if page.out == "index.html" {
        "SwiftPeek — SwiftUI previews on Windows".to_owned()
    } else {
        format!("{} — SwiftPeek", page.menu)
    };
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"color-scheme\" content=\"light dark\">\n<title>{}</title>\n\
         <link rel=\"stylesheet\" href=\"{base}style.css\">\n</head>\n<body>\n\
         <a class=\"skip\" href=\"#content\">Skip to content</a>\n\
         <header><a class=\"brand\" href=\"{base}index.html\">SwiftPeek</a>\
         <a href=\"https://github.com/{repo}\">GitHub</a></header>\n\
         <div class=\"page\">\n<nav class=\"menu\" aria-label=\"Documentation\">\n{nav}\n</nav>\n\
         <main id=\"content\">\n{body}\n<p class=\"source\"><a \
         href=\"https://github.com/{repo}/blob/main/{}\">Source of this page</a></p>\n</main>\n\
         {toc}\n</div>\n</body>\n</html>\n",
        escape(&title),
        page.source,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(path: &str, anchor: Option<&str>) -> Link {
        Link::Repo {
            path: path.to_owned(),
            anchor: anchor.map(str::to_owned),
        }
    }

    #[test]
    fn links_resolve_from_their_file() {
        assert_eq!(resolve("docs/mcp.md", "https://a.b/c"), Link::External);
        assert_eq!(
            resolve("docs/mcp.md", "adr/0001-x.md#why"),
            repo("docs/adr/0001-x.md", Some("why"))
        );
        assert_eq!(
            resolve("docs/adr/a.md", "../../README.md"),
            repo("README.md", None)
        );
        assert_eq!(
            resolve("docs/mcp.md", "#tools"),
            repo("docs/mcp.md", Some("tools"))
        );
        assert_eq!(resolve("README.md", "../x.md"), Link::Escapes);
    }

    #[test]
    fn anchors_follow_github() {
        let h = headings("# A `b` & C!\n## Same\n## Same\n### 4.10 MCP server (`crates/mcp`)\n");
        let anchors: Vec<&str> = h.iter().map(|h| h.anchor.as_str()).collect();
        assert_eq!(
            anchors,
            ["a-b--c", "same", "same-1", "410-mcp-server-cratesmcp"]
        );
    }

    #[test]
    fn every_markdown_link_of_the_repository_resolves() {
        let n = check_links(&crate::workspace_root()).unwrap();
        assert!(n > 60, "{n} files");
    }

    #[test]
    fn broken_links_are_reported() {
        let dir = std::env::temp_dir().join(format!("swiftpeek-site-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("docs")).unwrap();
        std::fs::write(dir.join("docs/b.md"), "# B\n## Here\n").unwrap();
        std::fs::write(
            dir.join("a.md"),
            "[ok](docs/b.md#here) [no](docs/c.md) [no](docs/b.md#gone) [out](../x.md)\n\
             ```text\n[code](nowhere.md)\n```\n",
        )
        .unwrap();
        let e = check_links(&dir).unwrap_err();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(e.lines().count(), 4, "{e}");
        assert!(e.contains("`docs/c.md` does not exist"), "{e}");
        assert!(e.contains("`docs/b.md#gone` names a heading"), "{e}");
        assert!(e.contains("`../x.md` leaves the repository"), "{e}");
    }

    /// Every local `href` / `src` of the built site names a file of the site (and an `id` of
    /// the target page), nothing is loaded from elsewhere, and two builds are identical.
    #[test]
    fn the_site_is_self_contained_and_reproducible() {
        let root = crate::workspace_root();
        let files = build(&root, "owner/repo").unwrap();
        assert_eq!(files, build(&root, "owner/repo").unwrap());
        let by_name: BTreeMap<&str, &[u8]> = files
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_slice()))
            .collect();
        assert_eq!(by_name.len(), files.len(), "duplicate output names");
        for (name, bytes) in &files {
            if !name.ends_with(".html") {
                continue;
            }
            let html = std::str::from_utf8(bytes).unwrap();
            assert!(!html.contains("<script"), "{name}");
            for attr in ["href=\"", "src=\""] {
                for part in html.split(attr).skip(1) {
                    let url = part.split('"').next().unwrap();
                    if url.starts_with("https://")
                        || url.starts_with("http://")
                        || url.starts_with("mailto:")
                    {
                        assert_eq!(attr, "href=\"", "{name} loads {url}");
                        continue;
                    }
                    let Link::Repo { path, anchor } = resolve(name, url) else {
                        panic!("{name}: {url}");
                    };
                    let target = by_name
                        .get(path.as_str())
                        .unwrap_or_else(|| panic!("{name}: {url} is not a file of the site"));
                    if let Some(a) = anchor {
                        let target = std::str::from_utf8(target).unwrap();
                        assert!(target.contains(&format!("id=\"{a}\"")), "{name}: {url}");
                    }
                }
            }
        }
    }
}
