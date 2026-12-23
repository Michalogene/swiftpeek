//! `cargo xtask fuzz`: a dependency-free mutation fuzzer for the Swift front-end and the
//! interpreter on stable Rust.
//!
//! It complements the coverage-guided `cargo fuzz run parse_lower` / `eval` targets in `fuzz/`
//! (nightly): seeds are every `.swift` file under `fixtures/`, mutations are byte edits, Swift
//! tokens from a dictionary, splices between files and deep nesting. With `--target parse`
//! (or `all`, the default) each input goes through `swiftpeek_syntax::check::check_source`
//! (parse + lower + span invariants + printing) and, for one input in four,
//! `check_incremental`; with `--target eval` (or `all`) through
//! `swiftpeek_interp::check::check_eval` (script mode and previews: no panic, bounded steps,
//! valid diagnostics; one input in eight is evaluated twice for determinism); with `--target
//! render` (or `all`) through `swiftpeek_runtime::check::check_render` (view tree, layout,
//! paint and raster on iPhone SE: finite frames, image size, determinism and taps on the
//! inputs evaluated twice). With `--target setup` (or `all`, one input in four) agent
//! configuration files seeded from `fixtures/setup/` are mutated with JSON / TOML tokens and
//! planned by `swiftpeek_agentconf` (`check::check_config`: no panic, idempotent writes, the
//! entry reads back, JSON outside the entry untouched). With `--target assets` (or `all`, one
//! input in eight) project resources seeded from `fixtures/projects/` (SVG, PDF, PNG,
//! image set and color set `Contents.json`, fonts) are mutated with XML / PDF / JSON tokens,
//! written into a one-catalog project under `target/fuzz-work/` and rendered by
//! `swiftpeek_runtime::check::check_assets` (no panic, finite frames, deterministic pixels).
//! A panic, an
//! invariant violation or an input that takes more than 10 s is saved under
//! `target/fuzz-artifacts/` and fails the run.
//!
//! The PRNG is seeded (`--seed`), so a run is reproducible for a given number of iterations.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Options of a fuzz run.
#[derive(Debug, Clone)]
pub(crate) struct FuzzOptions {
    pub(crate) seconds: u64,
    pub(crate) seed: u64,
    pub(crate) jobs: usize,
    pub(crate) target: Target,
}

/// What each input goes through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// Parse + lower invariants.
    Parse,
    /// Evaluation invariants.
    Eval,
    /// Rendering invariants (build, layout, paint, raster, taps).
    Render,
    /// Agent configuration planning (`swiftpeek setup`).
    Setup,
    /// Project resources: asset catalogs, vector images, fonts.
    Assets,
    /// Project files: `Package.swift` manifests and Xcode `project.pbxproj` (Stage 14b).
    Project,
    /// All of them.
    All,
}

impl Target {
    pub(crate) fn parse(s: &str) -> Option<Self> {
        match s {
            "parse" => Some(Self::Parse),
            "eval" => Some(Self::Eval),
            "render" => Some(Self::Render),
            "setup" => Some(Self::Setup),
            "assets" => Some(Self::Assets),
            "project" => Some(Self::Project),
            "all" => Some(Self::All),
            _ => None,
        }
    }

    fn parse_lower(self) -> bool {
        matches!(self, Self::Parse | Self::All)
    }

    fn eval(self) -> bool {
        matches!(self, Self::Eval | Self::All)
    }

    fn render(self) -> bool {
        matches!(self, Self::Render | Self::All)
    }

    fn setup(self) -> bool {
        matches!(self, Self::Setup | Self::All)
    }

    fn assets(self) -> bool {
        matches!(self, Self::Assets | Self::All)
    }

    fn project(self) -> bool {
        matches!(self, Self::Project | Self::All)
    }
}

/// The checks of one input.
#[derive(Debug, Clone, Copy)]
struct Checks {
    target: Target,
    /// `(cut, length)` of an edit for the incremental-edit invariant.
    incremental: Option<(usize, usize)>,
    /// Evaluate twice and compare.
    twice: bool,
}

const DICTIONARY: &[&str] = &[
    "{",
    "}",
    "(",
    ")",
    "[",
    "]",
    "<",
    ">",
    "\"",
    "\"\"\"",
    "#\"",
    "\"#",
    "\\(",
    "\\",
    ".",
    ",",
    ":",
    ";",
    "->",
    "=",
    "==",
    "+=",
    "?",
    "!",
    "@",
    "#",
    "`",
    "_",
    "$0",
    "$x",
    "\\.",
    "..<",
    "...",
    "&&",
    "||",
    "??",
    "&",
    "/a+/",
    "#/x/#",
    "\n",
    " ",
    "\t",
    "//",
    "/*",
    "*/",
    "\r\n",
    "#if DEBUG",
    "#if os(iOS)",
    "#elseif",
    "#else",
    "#endif",
    "#Preview",
    "#Preview(\"N\")",
    "#warning(\"w\")",
    "#selector(f)",
    "@State",
    "@Previewable",
    "@main",
    "@available(iOS 17, *)",
    "@ViewBuilder",
    "@escaping",
    "var",
    "let",
    "func",
    "struct",
    "class",
    "enum",
    "case",
    "switch",
    "default:",
    "if",
    "if let x",
    "guard",
    "else",
    "for",
    "in",
    "while",
    "repeat",
    "do",
    "catch",
    "try",
    "try?",
    "await",
    "return",
    "throw",
    "defer",
    "init",
    "init?",
    "deinit",
    "subscript",
    "extension",
    "protocol",
    "typealias",
    "associatedtype",
    "where",
    "some",
    "any",
    "inout",
    "async",
    "throws",
    "throws(E)",
    "rethrows",
    "consuming",
    "each",
    "repeat each",
    "willSet",
    "didSet",
    "get",
    "set",
    "operator",
    "infix",
    "prefix",
    "precedencegroup",
    "macro",
    "actor",
    "static",
    "private",
    "public",
    "mutating",
    "override",
    "is",
    "as?",
    "as!",
    "nil",
    "true",
    "self",
    "Self",
    "super",
    "Text(\"a\")",
    ".padding()",
    ".foregroundStyle(.red)",
    "VStack {",
    "x",
    "0",
    "1.5",
    "0x1F",
    "\u{e9}",
    "\u{1F600}",
    "\u{200B}",
];

/// JSON / TOML tokens for the `setup` target.
const SETUP_DICTIONARY: &[&str] = &[
    "{",
    "}",
    "[",
    "]",
    "[[",
    "]]",
    "\"",
    "'",
    "\"\"\"",
    "'''",
    ":",
    ",",
    "=",
    ".",
    "#",
    "\\",
    "\\u0000",
    "\\\"",
    "\\'",
    "\n",
    "\r\n",
    "\t",
    " ",
    "\u{feff}",
    "null",
    "true",
    "1e999",
    "\"mcpServers\"",
    "\"swiftpeek\"",
    "\"command\"",
    "\"args\"",
    "\"mcp\"",
    "{\"swiftpeek\": {}}",
    "\"mcpServers\": {}",
    "[mcp_servers]",
    "[mcp_servers.swiftpeek]",
    "[mcp_servers.swiftpeek.env]",
    "[mcp_servers.\"swiftpeek\"]",
    "mcp_servers.swiftpeek.command",
    "command = ",
    "args = ",
    "[\"mcp\"]",
    "[\n\"mcp\",\n]",
    "{ command = \"x\" }",
    "é",
    "𝄞",
];

/// Tokens of the resource formats (SVG / XML, PDF, `Contents.json`).
/// Tokens of SwiftPM manifests and old-style property lists.
const PROJECT_DICTIONARY: &[&str] = &[
    ".target(name: \"App\"",
    ".executableTarget(name: \"App\", dependencies: [\"Core\"])",
    ".testTarget(name: \"AppTests\", dependencies: [\"App\"])",
    ".product(name: \"Core\", package: \"Core\")",
    ".package(path: \"..\")",
    ".package(path: \"/\")",
    "path: \"..\"",
    "path: \"Sources/App\"",
    "exclude: [\"Model.swift\"]",
    "resources: [.process(\"Resources\")]",
    "sources: [\"..\"]",
    "dependencies: [",
    "targets: [",
    "products: [.library(name: \"Core\", targets: [\"Core\"])]",
    "isa = PBXNativeTarget;",
    "isa = PBXGroup;",
    "isa = PBXFileReference;",
    "isa = PBXBuildFile;",
    "isa = PBXSourcesBuildPhase;",
    "isa = PBXResourcesBuildPhase;",
    "isa = PBXFileSystemSynchronizedRootGroup;",
    "isa = PBXFileSystemSynchronizedBuildFileExceptionSet;",
    "isa = PBXTargetDependency;",
    "isa = XCLocalSwiftPackageReference;",
    "isa = XCSwiftPackageProductDependency;",
    "productType = \"com.apple.product-type.application\";",
    "productType = \"com.apple.product-type.app-extension\";",
    "sourceTree = \"<group>\";",
    "sourceTree = SOURCE_ROOT;",
    "sourceTree = \"<absolute>\";",
    "path = ..;",
    "path = /;",
    "children = (",
    "files = (",
    "buildPhases = (",
    "fileSystemSynchronizedGroups = (",
    "membershipExceptions = (",
    "relativePath = ../;",
    "mainGroup = 5A000001;",
    "5A000001",
    "rootObject = 5A000001;",
    "objects = {",
    "{",
    "}",
    "(",
    ")",
    ";",
    "\"",
    "/* comment */",
    "// comment\n",
    "<0a0b>",
];

const ASSET_DICTIONARY: &[&str] = &[
    "<svg>",
    "</svg>",
    "<g>",
    "</g>",
    "<path d=\"M0 0L10 10z\"/>",
    "<use href=\"#a\"/>",
    " id=\"a\"",
    " transform=\"rotate(45) scale(-1e9)\"",
    " viewBox=\"0 0 0 0\"",
    " width=\"1e38\"",
    " fill=\"url(#a)\"",
    " fill-rule=\"evenodd\"",
    " stroke-width=\"NaN\"",
    "<linearGradient id=\"a\" href=\"#a\">",
    "<stop offset=\"2\"/>",
    "A1 1 0 1 1",
    "&amp;",
    "&#x0;",
    "<![CDATA[",
    "<!--",
    "-->",
    "obj",
    "endobj",
    "stream\n",
    "endstream",
    "/Length 999999",
    "/Filter /FlateDecode",
    "/Kids [1 0 R]",
    "/MediaBox [0 0 1e30 -5]",
    "1 0 R",
    "<<",
    ">>",
    "[",
    "]",
    " re f",
    " cm",
    " q Q",
    " Do",
    "xref",
    "trailer",
    "\"appearances\"",
    "\"luminosity\"",
    "\"dark\"",
    "\"components\"",
    "\"0x\"",
    "\"-1e999\"",
    "\"display-p3\"",
    "\"platform\" : \"ios\"",
    "\"reference\" : \"systemRedColor\"",
    "\"scale\" : \"0x\"",
    "\"filename\" : \"../../x.svg\"",
    "\"idiom\" : \"iphone\"",
    "{",
    "}",
    ",",
    "null",
    "\u{0}",
    "é",
];

/// xorshift64*: tiny, seeded, good enough for mutation choices.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            usize::try_from(self.next() % (n as u64)).unwrap_or(0)
        }
    }
}

fn seeds(root: &Path) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "swift")
                && let Ok(bytes) = std::fs::read(&path)
            {
                out.push(bytes);
            }
        }
    }
    out.push(Vec::new());
    out
}

/// Resource seeds: every recognized resource under `fixtures/projects/`.
fn asset_seeds(dir: &Path) -> Vec<(swiftpeek_runtime::check::AssetInput, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                stack.push(path);
            } else if let Some(kind) = swiftpeek_runtime::check::AssetInput::of(&path)
                && let Ok(bytes) = std::fs::read(&path)
            {
                out.push((kind, bytes));
            }
        }
    }
    for kind in swiftpeek_runtime::check::AssetInput::ALL {
        out.push((kind, Vec::new()));
    }
    out
}

/// One `assets` input, rendered in the worker's directory.
fn run_asset(
    dir: &Path,
    kind: swiftpeek_runtime::check::AssetInput,
    bytes: &[u8],
    twice: bool,
) -> Result<(), String> {
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        swiftpeek_runtime::check::check_assets(dir, kind, bytes, twice)
    }));
    match outcome {
        Ok(result) => result.map_err(|e| format!("assets {kind:?}: {e}")),
        Err(payload) => Err(format!(
            "assets {kind:?} panic: {}",
            panic_message(&*payload)
        )),
    }
}

/// Project seeds: every `Package.swift` and `project.pbxproj` under `fixtures/projects/`.
fn project_seeds(dir: &Path) -> Vec<(swiftpeek_index::check::ProjectInput, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                stack.push(path);
            } else if let Some(kind) = swiftpeek_index::check::ProjectInput::of(&path)
                && let Ok(bytes) = std::fs::read(&path)
            {
                out.push((kind, bytes));
            }
        }
    }
    for kind in swiftpeek_index::check::ProjectInput::ALL {
        out.push((kind, Vec::new()));
    }
    out
}

/// One `project` input, written in the worker's directory.
fn run_project(
    dir: &Path,
    kind: swiftpeek_index::check::ProjectInput,
    bytes: &[u8],
) -> Result<(), String> {
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        swiftpeek_index::check::check_project(dir, kind, bytes)
    }));
    match outcome {
        Ok(result) => result.map_err(|e| format!("project {kind:?}: {e}")),
        Err(payload) => Err(format!(
            "project {kind:?} panic: {}",
            panic_message(&*payload)
        )),
    }
}

/// Agent configuration seeds: every `.json` / `.toml` file under `fixtures/setup/`.
fn setup_seeds(dir: &Path) -> Vec<(swiftpeek_agentconf::Format, Vec<u8>)> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        let format = match path.extension().and_then(|e| e.to_str()) {
            Some("json") => swiftpeek_agentconf::Format::Json,
            Some("toml") => swiftpeek_agentconf::Format::Toml,
            _ => continue,
        };
        if let Ok(bytes) = std::fs::read(&path) {
            out.push((format, bytes));
        }
    }
    out.push((swiftpeek_agentconf::Format::Json, Vec::new()));
    out.push((swiftpeek_agentconf::Format::Toml, Vec::new()));
    out
}

/// One `setup` input: planned in `format` with one of the sample entries.
fn run_setup(format: swiftpeek_agentconf::Format, text: &str, entry: usize) -> Result<(), String> {
    let entries = swiftpeek_agentconf::check::sample_entries();
    let Some(entry) = entries.get(entry % entries.len().max(1)) else {
        return Ok(());
    };
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        swiftpeek_agentconf::check::check_config(format, text, entry)
    }));
    match outcome {
        Ok(result) => result.map_err(|e| format!("setup {format:?}: {e}")),
        Err(payload) => Err(format!(
            "setup {format:?} panic: {}",
            panic_message(&*payload)
        )),
    }
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "non-string panic payload".to_owned())
}

fn mutate(rng: &mut Rng, seeds: &[Vec<u8>], input: &mut Vec<u8>, dictionary: &[&str]) {
    let rounds = 1 + rng.below(8);
    for _ in 0..rounds {
        let len = input.len();
        match rng.below(9) {
            // Flip a byte.
            0 if len > 0 => {
                let i = rng.below(len);
                if let Some(b) = input.get_mut(i) {
                    *b ^= 1 << rng.below(8);
                }
            }
            // Delete a range.
            1 if len > 0 => {
                let start = rng.below(len);
                let end = (start + 1 + rng.below(64)).min(len);
                input.drain(start..end);
            }
            // Duplicate a range.
            2 if len > 0 => {
                let start = rng.below(len);
                let end = (start + 1 + rng.below(128)).min(len);
                let chunk: Vec<u8> = input
                    .get(start..end)
                    .map(<[u8]>::to_vec)
                    .unwrap_or_default();
                let at = rng.below(len + 1);
                input.splice(at..at, chunk);
            }
            // Splice a range of another seed.
            3 => {
                let other = seeds
                    .get(rng.below(seeds.len()))
                    .map_or(&[][..], Vec::as_slice);
                if !other.is_empty() {
                    let start = rng.below(other.len());
                    let end = (start + 1 + rng.below(256)).min(other.len());
                    let at = rng.below(len + 1);
                    input.splice(at..at, other.get(start..end).unwrap_or(&[]).iter().copied());
                }
            }
            // Truncate.
            4 if len > 0 => input.truncate(rng.below(len)),
            // Deep nesting.
            5 => {
                let (open, close) = [
                    ("(", ")"),
                    ("[", "]"),
                    ("{", "}"),
                    ("if a {", "}"),
                    ("f(", ")"),
                ]
                .get(rng.below(5))
                .copied()
                .unwrap_or(("(", ")"));
                let depth = 1 + rng.below(400);
                let at = rng.below(len + 1);
                let mut chunk = open.repeat(depth).into_bytes();
                if rng.below(2) == 0 {
                    chunk.extend(close.repeat(depth).into_bytes());
                }
                input.splice(at..at, chunk);
            }
            // Insert / replace with dictionary tokens.
            _ => {
                let token = dictionary
                    .get(rng.below(dictionary.len()))
                    .copied()
                    .unwrap_or(" ");
                let at = rng.below(len + 1);
                if rng.below(3) == 0 && at < len {
                    let end = (at + 1 + rng.below(8)).min(len);
                    input.splice(at..end, token.bytes());
                } else {
                    input.splice(at..at, token.bytes());
                }
            }
        }
    }
    input.truncate(256 * 1024);
}

fn run_one(source: &str, checks: Checks) -> Result<(), String> {
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        if checks.target.parse_lower() {
            swiftpeek_syntax::check::check_source(source)?;
            if let Some((cut, len)) = checks.incremental {
                swiftpeek_syntax::check::check_incremental(source, cut, len)?;
            }
        }
        if checks.target.eval() {
            swiftpeek_interp::check::check_eval(source, checks.twice)
                .map_err(|e| format!("eval: {e}"))?;
        }
        if checks.target.render() {
            swiftpeek_runtime::check::check_render(source, checks.twice)
                .map_err(|e| format!("render: {e}"))?;
        }
        Ok::<(), String>(())
    }));
    match outcome {
        Ok(result) => result,
        Err(payload) => Err(format!("panic: {}", panic_message(&*payload))),
    }
}

fn save(dir: &Path, kind: &str, source: &str, why: &str) -> PathBuf {
    save_as(dir, kind, source, why, "swift")
}

fn save_as(dir: &Path, kind: &str, source: &str, why: &str, ext: &str) -> PathBuf {
    let _ = std::fs::create_dir_all(dir);
    let hash = fnv1a(source.as_bytes());
    let path = dir.join(format!("{kind}-{hash:016x}.{ext}"));
    let _ = std::fs::write(&path, source);
    let _ = std::fs::write(path.with_extension("txt"), why);
    path
}

fn save_bytes(dir: &Path, bytes: &[u8], why: &str, ext: &str) -> PathBuf {
    let _ = std::fs::create_dir_all(dir);
    let hash = fnv1a(bytes);
    let path = dir.join(format!("failure-{hash:016x}.{ext}"));
    let _ = std::fs::write(&path, bytes);
    let _ = std::fs::write(dir.join(format!("failure-{hash:016x}.txt")), why);
    path
}

/// FNV-1a (artifact names only).
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h: u64, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Shared state between the workers and the watchdog.
struct Shared {
    stop: AtomicBool,
    failed: AtomicBool,
    iterations: AtomicU64,
    /// Per worker: the input being checked and when it started.
    current: Vec<Mutex<(String, Instant)>>,
}

/// Runs the fuzzer; returns the number of failures (0 = clean).
pub(crate) fn fuzz(root: &Path, options: &FuzzOptions) -> usize {
    let seeds = Arc::new(seeds(&root.join("fixtures")));
    let config_seeds = Arc::new(setup_seeds(&root.join("fixtures").join("setup")));
    let asset_seeds = Arc::new(asset_seeds(&root.join("fixtures").join("projects")));
    let project_seeds = Arc::new(project_seeds(&root.join("fixtures").join("projects")));
    // One folder per process: two runs at the same time must not write each other's projects.
    let work = root
        .join("target")
        .join("fuzz-work")
        .join(std::process::id().to_string());
    let artifacts = root.join("target").join("fuzz-artifacts");
    let jobs = options.jobs.max(1);
    let shared = Arc::new(Shared {
        stop: AtomicBool::new(false),
        failed: AtomicBool::new(false),
        iterations: AtomicU64::new(0),
        current: (0..jobs)
            .map(|_| Mutex::new((String::new(), Instant::now())))
            .collect(),
    });
    let failures = Arc::new(Mutex::new(Vec::<PathBuf>::new()));
    // Panics are reported as failures; keep the default hook from flooding the terminal.
    std::panic::set_hook(Box::new(|_| {}));

    eprintln!(
        "fuzzing {:?} for {} s with {jobs} worker(s), seed {}, {} Swift / {} resource / {} project seed inputs",
        options.target,
        options.seconds,
        options.seed,
        seeds.len(),
        asset_seeds.len(),
        project_seeds.len()
    );
    let start = Instant::now();
    let deadline = start + Duration::from_secs(options.seconds);
    let mut handles = Vec::new();
    for worker in 0..jobs {
        let seeds = Arc::clone(&seeds);
        let config_seeds = Arc::clone(&config_seeds);
        let asset_seeds = Arc::clone(&asset_seeds);
        let project_seeds = Arc::clone(&project_seeds);
        let dir = work.join(format!("worker-{worker}"));
        let shared = Arc::clone(&shared);
        let failures = Arc::clone(&failures);
        let artifacts = artifacts.clone();
        let target = options.target;
        let seed = options
            .seed
            .wrapping_add(worker as u64 * 0x9e37_79b9_7f4a_7c15);
        let handle = std::thread::Builder::new()
            .name(format!("fuzz-{worker}"))
            .stack_size(swiftpeek_syntax::FRONTEND_STACK_SIZE)
            .spawn(move || {
                let mut rng = Rng::new(seed);
                let config_bytes: Vec<Vec<u8>> =
                    config_seeds.iter().map(|(_, b)| b.clone()).collect();
                let asset_bytes: Vec<Vec<u8>> =
                    asset_seeds.iter().map(|(_, b)| b.clone()).collect();
                let project_bytes: Vec<Vec<u8>> =
                    project_seeds.iter().map(|(_, b)| b.clone()).collect();
                while !shared.stop.load(Ordering::Relaxed) {
                    let project_turn =
                        target == Target::Project || (target.project() && rng.below(8) == 0);
                    if project_turn {
                        let (kind, mut bytes) = project_seeds
                            .get(rng.below(project_seeds.len()))
                            .cloned()
                            .unwrap_or((swiftpeek_index::check::ProjectInput::Package, Vec::new()));
                        mutate(&mut rng, &project_bytes, &mut bytes, PROJECT_DICTIONARY);
                        if let Some(slot) = shared.current.get(worker)
                            && let Ok(mut slot) = slot.lock()
                        {
                            *slot = (String::from_utf8_lossy(&bytes).into_owned(), Instant::now());
                        }
                        let result =
                            swiftpeek_interp::on_large_stack(|| run_project(&dir, kind, &bytes))
                                .unwrap_or_else(|| Err("worker failure".to_owned()));
                        if let Err(why) = result {
                            let path = save_bytes(&artifacts, &bytes, &why, kind.extension());
                            eprintln!(
                                "FAILURE ({}): {}",
                                path.display(),
                                why.lines().next().unwrap_or("")
                            );
                            shared.failed.store(true, Ordering::Relaxed);
                            if let Ok(mut f) = failures.lock() {
                                f.push(path);
                            }
                        }
                        shared.iterations.fetch_add(1, Ordering::Relaxed);
                        continue;
                    }
                    let asset_turn =
                        target == Target::Assets || (target.assets() && rng.below(8) == 0);
                    if asset_turn {
                        let (kind, mut bytes) = asset_seeds
                            .get(rng.below(asset_seeds.len()))
                            .cloned()
                            .unwrap_or((swiftpeek_runtime::check::AssetInput::Svg, Vec::new()));
                        mutate(&mut rng, &asset_bytes, &mut bytes, ASSET_DICTIONARY);
                        if let Some(slot) = shared.current.get(worker)
                            && let Ok(mut slot) = slot.lock()
                        {
                            *slot = (String::from_utf8_lossy(&bytes).into_owned(), Instant::now());
                        }
                        let twice = rng.below(8) == 0;
                        let result = swiftpeek_interp::on_large_stack(|| {
                            run_asset(&dir, kind, &bytes, twice)
                        })
                        .unwrap_or_else(|| Err("worker failure".to_owned()));
                        if let Err(why) = result {
                            let path = save_bytes(&artifacts, &bytes, &why, kind.extension());
                            eprintln!(
                                "FAILURE ({}): {}",
                                path.display(),
                                why.lines().next().unwrap_or("")
                            );
                            shared.failed.store(true, Ordering::Relaxed);
                            if let Ok(mut f) = failures.lock() {
                                f.push(path);
                            }
                        }
                        shared.iterations.fetch_add(1, Ordering::Relaxed);
                        continue;
                    }
                    let setup_turn =
                        target == Target::Setup || (target.setup() && rng.below(4) == 0);
                    if setup_turn {
                        let (format, base) = config_seeds
                            .get(rng.below(config_seeds.len()))
                            .cloned()
                            .unwrap_or((swiftpeek_agentconf::Format::Json, Vec::new()));
                        // One input in four is read in the other format.
                        let format = match (format, rng.below(4) == 0) {
                            (swiftpeek_agentconf::Format::Json, true) => {
                                swiftpeek_agentconf::Format::Toml
                            }
                            (swiftpeek_agentconf::Format::Toml, true) => {
                                swiftpeek_agentconf::Format::Json
                            }
                            (f, false) => f,
                        };
                        let mut bytes = base;
                        mutate(&mut rng, &config_bytes, &mut bytes, SETUP_DICTIONARY);
                        let text = String::from_utf8_lossy(&bytes).into_owned();
                        if let Some(slot) = shared.current.get(worker)
                            && let Ok(mut slot) = slot.lock()
                        {
                            *slot = (text.clone(), Instant::now());
                        }
                        if let Err(why) = run_setup(format, &text, rng.below(8)) {
                            let ext = match format {
                                swiftpeek_agentconf::Format::Json => "json",
                                swiftpeek_agentconf::Format::Toml => "toml",
                            };
                            let path = save_as(&artifacts, "failure", &text, &why, ext);
                            eprintln!(
                                "FAILURE ({}): {}",
                                path.display(),
                                why.lines().next().unwrap_or("")
                            );
                            shared.failed.store(true, Ordering::Relaxed);
                            if let Ok(mut f) = failures.lock() {
                                f.push(path);
                            }
                        }
                        shared.iterations.fetch_add(1, Ordering::Relaxed);
                        continue;
                    }
                    let base = seeds
                        .get(rng.below(seeds.len()))
                        .cloned()
                        .unwrap_or_default();
                    let mut bytes = base;
                    mutate(&mut rng, &seeds, &mut bytes, DICTIONARY);
                    let source = String::from_utf8_lossy(&bytes).into_owned();
                    let incremental =
                        (rng.below(4) == 0).then(|| (rng.below(source.len() + 1), rng.below(64)));
                    let checks = Checks {
                        target,
                        incremental,
                        twice: rng.below(8) == 0,
                    };
                    if let Some(slot) = shared.current.get(worker)
                        && let Ok(mut slot) = slot.lock()
                    {
                        *slot = (source.clone(), Instant::now());
                    }
                    if let Err(why) = run_one(&source, checks) {
                        let path = save(&artifacts, "failure", &source, &why);
                        eprintln!(
                            "FAILURE ({}): {}",
                            path.display(),
                            why.lines().next().unwrap_or("")
                        );
                        shared.failed.store(true, Ordering::Relaxed);
                        if let Ok(mut f) = failures.lock() {
                            f.push(path);
                        }
                    }
                    shared.iterations.fetch_add(1, Ordering::Relaxed);
                }
            });
        if let Ok(h) = handle {
            handles.push(h);
        }
    }

    // Watchdog and progress.
    let mut last_report = Instant::now();
    let mut hung = 0;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(250));
        for slot in &shared.current {
            if let Ok(slot) = slot.lock()
                && slot.1.elapsed() > Duration::from_secs(10)
                && !slot.0.is_empty()
            {
                let path = save(&artifacts, "timeout", &slot.0, "input took more than 10 s");
                eprintln!("TIMEOUT: {}", path.display());
                hung += 1;
            }
        }
        if hung > 0 {
            break;
        }
        if last_report.elapsed() >= Duration::from_secs(30) {
            last_report = Instant::now();
            let n = shared.iterations.load(Ordering::Relaxed);
            let secs = start.elapsed().as_secs_f64();
            eprintln!("  {:>4.0} s  {n} inputs  ({:.0}/s)", secs, n as f64 / secs);
        }
    }
    shared.stop.store(true, Ordering::Relaxed);
    if hung > 0 {
        // A hung worker cannot be joined; report and leave.
        return hung;
    }
    for h in handles {
        let _ = h.join();
    }
    let _ = std::panic::take_hook();
    let _ = std::fs::remove_dir_all(&work);
    let n = shared.iterations.load(Ordering::Relaxed);
    let count = failures.lock().map_or(1, |f| f.len());
    eprintln!(
        "done: {n} inputs in {:.0} s, {count} failure(s){}",
        start.elapsed().as_secs_f64(),
        if count > 0 {
            format!(", artifacts in {}", artifacts.display())
        } else {
            String::new()
        }
    );
    count
}

/// Re-checks saved inputs (`cargo xtask fuzz --replay <file>…`).
pub(crate) fn replay(files: &[&str], target: Target) -> usize {
    let mut failures = 0;
    for file in files {
        let Ok(bytes) = std::fs::read(file) else {
            eprintln!("cannot read {file}");
            failures += 1;
            continue;
        };
        if let Some(kind) = swiftpeek_index::check::ProjectInput::of(Path::new(file)) {
            let dir = std::env::temp_dir().join("swiftpeek-fuzz-replay-project");
            let result = swiftpeek_interp::on_large_stack(move || run_project(&dir, kind, &bytes))
                .unwrap_or_else(|| Err("worker failure".to_owned()));
            match result {
                Ok(()) => eprintln!("{file}: ok"),
                Err(why) => {
                    eprintln!("{file}: {why}");
                    failures += 1;
                }
            }
            continue;
        }
        if let Some(kind) = swiftpeek_runtime::check::AssetInput::of(Path::new(file)) {
            let dir = std::env::temp_dir().join("swiftpeek-fuzz-replay");
            let result =
                swiftpeek_interp::on_large_stack(move || run_asset(&dir, kind, &bytes, true))
                    .unwrap_or_else(|| Err("worker failure".to_owned()));
            match result {
                Ok(()) => eprintln!("{file}: ok"),
                Err(why) => {
                    eprintln!("{file}: {why}");
                    failures += 1;
                }
            }
            continue;
        }
        let source = String::from_utf8_lossy(&bytes).into_owned();
        let config = Path::new(file)
            .extension()
            .is_some_and(|e| e == "json" || e == "toml");
        if config || target == Target::Setup {
            let mut why = None;
            for format in [
                swiftpeek_agentconf::Format::Json,
                swiftpeek_agentconf::Format::Toml,
            ] {
                for entry in 0..swiftpeek_agentconf::check::sample_entries().len() {
                    if let Err(e) = run_setup(format, &source, entry) {
                        why.get_or_insert(e);
                    }
                }
            }
            match why {
                None => eprintln!("{file}: ok"),
                Some(why) => {
                    eprintln!("{file}: {why}");
                    failures += 1;
                }
            }
            continue;
        }
        let result = std::thread::Builder::new()
            .stack_size(swiftpeek_syntax::FRONTEND_STACK_SIZE)
            .spawn(move || {
                let checks = Checks {
                    target,
                    incremental: None,
                    twice: true,
                };
                run_one(&source, checks)
            })
            .map(|h| h.join());
        match result {
            Ok(Ok(Ok(()))) => eprintln!("{file}: ok"),
            Ok(Ok(Err(why))) => {
                eprintln!("{file}: {why}");
                failures += 1;
            }
            _ => {
                eprintln!("{file}: worker failure");
                failures += 1;
            }
        }
    }
    failures
}
