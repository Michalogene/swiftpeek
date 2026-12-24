//! `swiftpeek` — the single SwiftPeek binary (CLI dispatch).
//!
//! Commands: `--version`, `parse`, `index`, `eval`, `render`, the window app (`swiftpeek
//! [file]`, `app`, `quit`), the MCP server (`mcp`: a bridge to the app; `mcp --headless`: the
//! engine in-process), agent configuration (`setup`) and checks (`doctor`).

#![forbid(unsafe_code)]
// The CLI talks to the terminal by design.
#![allow(clippy::print_stdout, clippy::print_stderr)]

/// Like `println!`, but a closed pipe (`swiftpeek index . | head`) is not an error.
macro_rules! outln {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), $($arg)*);
    }};
}

/// Like `print!`, but a closed pipe is not an error.
macro_rules! out {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = write!(std::io::stdout(), $($arg)*);
    }};
}

mod doctor;
mod setup;

use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "\
SwiftPeek — native Windows preview engine for SwiftUI

Usage:
  swiftpeek [file.swift]            Open the floating preview window (or bring the running one
                                    to the front), optionally on <file>; returns at once
  swiftpeek app [file.swift]        Run the window app in this process (used by the above)
  swiftpeek quit                    Close the running window app
  swiftpeek --version [--verbose]   Print the version
  swiftpeek parse <file.swift>      Print a CST summary and the syntax errors
  swiftpeek parse --ast <file>      Print the typed AST and all syntax diagnostics
  swiftpeek parse --sexp <file>     Print the raw tree-sitter CST as an S-expression
  swiftpeek parse --cst <file>      Print the full CST (anonymous tokens and fields included)
  swiftpeek index <path>            Index the project of <path>: files, declarations,
                                    previews, imports, stubs and diagnostics
  swiftpeek eval <file.swift>       Evaluate the first preview of <file> (with the Swift
                                    files of its directory) and print its view tree, or run
                                    the file as a script (top-level statements, print
                                    output) when it has no preview
  swiftpeek eval --preview <N> <file>   Evaluate preview N (from 0)
  swiftpeek eval --script <file>    Run <file> alone as a script
  swiftpeek render [options] <file.swift>
                                    Render the first preview of <file> to a PNG
      -o, --output <out.png>        Output file (default: <file name>.png in the current
                                    directory)
      --preview <N>                 Render preview N (from 0)
      --device <id>                 Device profile: iphone-16-pro (default), iphone-se-3,
                                    iphone-16e, iphone-17-pro, iphone-17-pro-max, iphone-air
      --landscape                   Hold the device in landscape (top on the left)
      --dynamic-type <size>         Dynamic Type size: xSmall … large (default) … xxxLarge,
                                    accessibility1 … accessibility5 (or ax1 … ax5)
      --locale <id>                 Locale numbers and dates are formatted in: en_US
                                    (default), en_GB, fr_FR, de_DE, es_ES, it_IT, pt_BR,
                                    ja_JP, ar, he_IL (Arabic and Hebrew lay out right to left)
      --rtl / --ltr                 Force the layout direction
      --theme <ios18|ios26>         iOS look of the bars and controls (default: the
                                    device's; ios26 on the iPhone 17 family and Air)
      --dark                        Dark color scheme
      --no-chrome                   Do not draw the status bar, Dynamic Island and home
                                    indicator
      --tree                        Print the UI tree (frames in points) as JSON
      --layout                      Print the view tree with frames as indented text
      --hig                         Also run the HIG checks (touch targets, safe area,
                                    offscreen, contrast, truncation, overlaps) and list them
                                    with the diagnostics; --hig-overlay also draws them on
                                    the PNG
  swiftpeek mcp                     Run the MCP server on stdin / stdout, driving the window
                                    app (started if needed, shared with the person and other
                                    agents); stdout carries only protocol messages
  swiftpeek mcp --headless          The same tools with the engine in-process and no window
                                    (CI, remote agents)
  swiftpeek setup <agent> [options] Add SwiftPeek's MCP server (this binary, `mcp`) to an
                                    agent's configuration: claude (~/.claude.json), cursor
                                    (~/.cursor/mcp.json) or codex (~/.codex/config.toml).
                                    Shows the change as a diff; an equivalent entry is left
                                    alone, a different one is only replaced with --force
      --project                     Project scope in the current directory: .mcp.json
                                    (claude) or .cursor/mcp.json (cursor)
      --dry-run                     Show the diff, write nothing
      --force                       Replace a different existing `swiftpeek` server
      --exe <path>                  Launch <path> instead of this binary (e.g. a package
                                    manager's shim); a Scoop install uses its `current`
                                    path by default so the entry survives updates
  swiftpeek doctor [--json] [file.swift]
                                    Check the installation: version, engine self-test, the
                                    running app (never started by doctor), agent
                                    configurations, and the project and previews of <file>
  swiftpeek --help                  Print this help

Environment: SWIFTPEEK_INSTANCE=<name> selects an independent app instance;
SWIFTPEEK_HIDDEN=1 keeps the app's window hidden (tests); SWIFTPEEK_TIMING=1 logs the
app's startup milestones on stderr (any other value: a file the lines are appended to).

Exit codes: 0 = success, 1 = errors found (syntax or runtime errors; doctor failures;
setup refused to replace an entry), 2 = usage or I/O error.";

/// Engine crates linked into this binary, reported by `--version --verbose`.
const COMPONENTS: &[&str] = &[
    swiftpeek_syntax::CRATE_NAME,
    swiftpeek_index::CRATE_NAME,
    swiftpeek_api::CRATE_NAME,
    swiftpeek_interp::CRATE_NAME,
    swiftpeek_runtime::CRATE_NAME,
    swiftpeek_layout::CRATE_NAME,
    swiftpeek_text::CRATE_NAME,
    swiftpeek_symbols::CRATE_NAME,
    swiftpeek_render::CRATE_NAME,
    swiftpeek_devices::CRATE_NAME,
    swiftpeek_lint::CRATE_NAME,
    swiftpeek_engine::CRATE_NAME,
    swiftpeek_protocol::CRATE_NAME,
    swiftpeek_mcp::CRATE_NAME,
    swiftpeek_shell_win::CRATE_NAME,
];

fn main() -> ExitCode {
    swiftpeek_shell_win::timing("main entered");
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The front-end recurses up to `MAX_DEPTH` levels: run on a thread with a large stack
    // instead of the 1 MiB main thread of Windows (ADR-0006).
    let worker = std::thread::Builder::new()
        .name("swiftpeek-cli".to_owned())
        .stack_size(swiftpeek_syntax::FRONTEND_STACK_SIZE)
        .spawn(move || run(&args));
    match worker.map(std::thread::JoinHandle::join) {
        Ok(Ok(code)) => code,
        _ => {
            eprintln!("error: internal failure (this is a bug, please report it)");
            ExitCode::from(3)
        }
    }
}

fn run(args: &[String]) -> ExitCode {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if matches!(args.first(), Some(&("eval" | "render" | "mcp" | "app"))) {
        swiftpeek_interp::warm_up();
    }
    swiftpeek_shell_win::use_system_fonts();
    // `swiftpeek <command> --help` (a file named `-h` is not a Swift file).
    if args.iter().skip(1).any(|a| matches!(*a, "--help" | "-h")) {
        outln!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    match args.as_slice() {
        ["--version" | "-V"] => {
            outln!("{}", version_line());
            ExitCode::SUCCESS
        }
        ["--version" | "-V", "--verbose" | "-v"] => {
            outln!("{}", version_line());
            outln!("grammar: {}", swiftpeek_syntax::GRAMMAR_VERSION);
            outln!(
                "default device: {}",
                swiftpeek_devices::default_device().name
            );
            outln!("components: {}", COMPONENTS.join(", "));
            ExitCode::SUCCESS
        }
        ["--help" | "-h" | "help"] => {
            outln!("{USAGE}");
            ExitCode::SUCCESS
        }
        ["parse", file] => parse_command(Path::new(file), false),
        ["index", path] => index_command(Path::new(path)),
        ["parse", "--sexp", file] => parse_command(Path::new(file), true),
        ["parse", "--cst", file] => cst_command(Path::new(file)),
        ["parse", "--ast", file] => ast_command(Path::new(file)),
        ["eval", file] => eval_command(Path::new(file), None, false),
        ["eval", "--script", file] => eval_command(Path::new(file), None, true),
        ["eval", "--preview", n, file] => match n.parse::<usize>() {
            Ok(n) => eval_command(Path::new(file), Some(n), false),
            Err(_) => {
                eprintln!("error: --preview expects a number, got `{n}`");
                ExitCode::from(2)
            }
        },
        ["render", rest @ ..] => render_command(rest),
        ["mcp"] => mcp_command(false),
        ["mcp", "--headless"] => mcp_command(true),
        [] => window_command(None),
        ["app"] => app_command(None),
        ["app", file] => app_command(Some(file)),
        ["quit"] => quit_command(),
        ["setup", rest @ ..] => setup_command(rest),
        ["doctor", rest @ ..] => doctor_command(rest),
        [file] if !file.starts_with('-') && file.ends_with(".swift") => window_command(Some(file)),
        _ => {
            eprintln!(
                "error: unrecognized arguments: {}\n\n{USAGE}",
                args.join(" ")
            );
            ExitCode::from(2)
        }
    }
}

/// The path of this executable (the command agents are configured to run).
fn this_exe() -> std::path::PathBuf {
    std::env::current_exe().unwrap_or_else(|_| "swiftpeek.exe".into())
}

/// `swiftpeek setup <claude|cursor|codex> [--project] [--dry-run] [--force] [--exe <path>]`.
fn setup_command(args: &[&str]) -> ExitCode {
    let parsed = match setup::parse_args(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!(
                "error: {e}\n\nUsage: swiftpeek setup <claude|cursor|codex> [--project] [--dry-run] [--force] [--exe <path>]"
            );
            return ExitCode::from(2);
        }
    };
    let mut out = String::new();
    let result = setup::run(&parsed, &this_exe(), &setup::Env::from_process(), &mut out);
    out!("{out}");
    match result {
        Ok(setup::Outcome::Refused) => ExitCode::from(1),
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

/// `swiftpeek doctor [--json] [file.swift]`.
fn doctor_command(args: &[&str]) -> ExitCode {
    let parsed = match doctor::parse_args(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}\n\nUsage: swiftpeek doctor [--json] [file.swift]");
            return ExitCode::from(2);
        }
    };
    let checks = doctor::checks(&this_exe(), &setup::Env::from_process(), parsed.file);
    if parsed.json {
        outln!("{:#}", doctor::render_json(&checks));
    } else {
        out!("{}", doctor::render_text(&checks));
    }
    if doctor::counts(&checks).0 > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// `swiftpeek mcp [--headless]`: the MCP stdio server, bridged to the window app or with an
/// in-process engine.
fn mcp_command(headless: bool) -> ExitCode {
    let stdin = std::io::stdin().lock();
    let stdout = std::io::stdout().lock();
    #[cfg(windows)]
    if !headless {
        let inst = match instance() {
            Ok(i) => i,
            Err(code) => return code,
        };
        let exe = std::env::current_exe().unwrap_or_else(|_| "swiftpeek".into());
        let backend = BridgeBackend(swiftpeek_shell_win::bridge::Bridge::new(
            inst,
            exe,
            env!("CARGO_PKG_VERSION"),
        ));
        return serve_mcp(stdin, stdout, backend);
    }
    if !headless {
        eprintln!("swiftpeek: the preview window needs Windows; serving MCP headless");
    }
    let engine = match swiftpeek_engine::EngineHandle::spawn() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("error: cannot start the engine: {e}");
            return ExitCode::from(2);
        }
    };
    serve_mcp(stdin, stdout, |req| engine.call(req))
}

fn serve_mcp(
    stdin: impl std::io::BufRead,
    stdout: impl std::io::Write,
    backend: impl swiftpeek_mcp::Backend,
) -> ExitCode {
    match swiftpeek_mcp::serve(stdin, stdout, backend, env!("CARGO_PKG_VERSION")) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: MCP transport: {e}");
            ExitCode::from(2)
        }
    }
}

/// The MCP backend of `swiftpeek mcp`: tool calls go to the app over its pipe.
#[cfg(windows)]
struct BridgeBackend(swiftpeek_shell_win::bridge::Bridge);

#[cfg(windows)]
impl swiftpeek_mcp::Backend for BridgeBackend {
    fn call(&mut self, _req: swiftpeek_protocol::Request) -> swiftpeek_protocol::Outcome {
        // Every call arrives through `call_tool`, with the raw arguments to forward.
        swiftpeek_protocol::Outcome::error(
            "engine.internal-error",
            "The bridge forwards raw tool calls only.",
            swiftpeek_protocol::json!({}),
        )
    }

    fn call_tool(
        &mut self,
        tool: &str,
        arguments: &swiftpeek_protocol::Json,
        _req: swiftpeek_protocol::Request,
    ) -> swiftpeek_protocol::Outcome {
        self.0.call(tool, arguments)
    }
}

/// This user's app instance (`SWIFTPEEK_INSTANCE` selects another one).
#[cfg(windows)]
fn instance() -> Result<swiftpeek_shell_win::instance::Instance, ExitCode> {
    let suffix = std::env::var("SWIFTPEEK_INSTANCE").ok();
    swiftpeek_shell_win::instance::Instance::current(suffix.as_deref()).map_err(|e| {
        eprintln!("error: cannot identify the current user: {e}");
        ExitCode::from(2)
    })
}

/// `swiftpeek app [file]`: the window app, in this process.
#[cfg(windows)]
fn app_command(file: Option<&str>) -> ExitCode {
    let opts = swiftpeek_shell_win::AppOptions {
        file: file.map(std::path::PathBuf::from),
        hidden: std::env::var("SWIFTPEEK_HIDDEN").is_ok_and(|v| v == "1"),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        instance: std::env::var("SWIFTPEEK_INSTANCE").ok(),
    };
    ExitCode::from(u8::try_from(swiftpeek_shell_win::run_app(&opts)).unwrap_or(2))
}

/// `swiftpeek [file]`: hands the file to the running app, or starts the app detached.
#[cfg(windows)]
fn window_command(file: Option<&str>) -> ExitCode {
    use swiftpeek_protocol::wire::ClientMsg;
    let inst = match instance() {
        Ok(i) => i,
        Err(code) => return code,
    };
    let path = file.map(|f| {
        let p = Path::new(f);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir().unwrap_or_default().join(p)
        }
    });
    if let Some(p) = &path
        && !p.is_file()
    {
        eprintln!("error: {} is not a file", p.display());
        return ExitCode::from(2);
    }
    let pipe = inst.pipe_name();
    let wait = std::time::Duration::from_millis(200);
    if let Ok(mut client) = swiftpeek_shell_win::client::Client::connect(&pipe, wait) {
        let msg = match &path {
            // The window showing it, the empty window, or a new window.
            Some(p) => ClientMsg::Open {
                path: p.display().to_string(),
            },
            None => ClientMsg::Show,
        };
        return match client.send(&msg) {
            Ok(out) => {
                outln!("{}", out.summary);
                if out.is_error {
                    ExitCode::from(1)
                } else {
                    ExitCode::SUCCESS
                }
            }
            Err(e) => {
                eprintln!("error: the running SwiftPeek app did not answer: {e}");
                ExitCode::from(2)
            }
        };
    }
    let exe = std::env::current_exe().unwrap_or_else(|_| "swiftpeek".into());
    let mut args = vec!["app".to_owned()];
    if let Some(p) = &path {
        args.push(p.display().to_string());
    }
    if let Err(e) = swiftpeek_shell_win::bridge::launch_app(&exe, &args) {
        eprintln!("error: cannot start the SwiftPeek app: {e}");
        return ExitCode::from(2);
    }
    match swiftpeek_shell_win::client::Client::connect(&pipe, std::time::Duration::from_secs(10))
        .and_then(|mut c| c.hello())
    {
        Ok(h) => {
            outln!("SwiftPeek {} is running (pid {}).", h.version, h.pid);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: the SwiftPeek app did not start: {e}");
            ExitCode::from(2)
        }
    }
}

/// `swiftpeek quit`: closes the running app.
#[cfg(windows)]
fn quit_command() -> ExitCode {
    let inst = match instance() {
        Ok(i) => i,
        Err(code) => return code,
    };
    let wait = std::time::Duration::from_millis(200);
    match swiftpeek_shell_win::client::Client::connect(&inst.pipe_name(), wait) {
        Ok(mut c) => match c.send(&swiftpeek_protocol::wire::ClientMsg::Quit) {
            Ok(out) => {
                drop(c);
                // Wait until the app is gone (its pipe disappears when the process exits).
                let start = std::time::Instant::now();
                while start.elapsed() < std::time::Duration::from_secs(5) {
                    match swiftpeek_shell_win::client::Client::connect(
                        &inst.pipe_name(),
                        std::time::Duration::ZERO,
                    ) {
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                        _ => std::thread::sleep(std::time::Duration::from_millis(20)),
                    }
                }
                outln!("{}", out.summary);
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::from(2)
            }
        },
        Err(_) => {
            outln!("SwiftPeek is not running.");
            ExitCode::SUCCESS
        }
    }
}

#[cfg(not(windows))]
fn app_command(_file: Option<&str>) -> ExitCode {
    eprintln!(
        "error: the preview window needs Windows; use `swiftpeek render` or `swiftpeek mcp --headless`"
    );
    ExitCode::from(2)
}

#[cfg(not(windows))]
fn window_command(file: Option<&str>) -> ExitCode {
    app_command(file)
}

#[cfg(not(windows))]
fn quit_command() -> ExitCode {
    app_command(None)
}

fn version_line() -> String {
    format!("swiftpeek {}", env!("CARGO_PKG_VERSION"))
}

fn read_source(path: &Path) -> Result<String, ExitCode> {
    match std::fs::read(path) {
        Ok(bytes) => {
            let source = String::from_utf8_lossy(&bytes).into_owned();
            if std::str::from_utf8(&bytes).is_err() {
                eprintln!(
                    "warning: {} is not valid UTF-8; invalid bytes were replaced",
                    path.display()
                );
            }
            Ok(source)
        }
        Err(err) => {
            eprintln!("error: cannot read {}: {err}", path.display());
            Err(ExitCode::from(2))
        }
    }
}

fn index_command(path: &Path) -> ExitCode {
    if !path.exists() {
        eprintln!("error: {} does not exist", path.display());
        return ExitCode::from(2);
    }
    let index = swiftpeek_index::ProjectIndex::open(path);
    outln!("root: {}", index.root().display());
    outln!("scope: {}", index.scope().summary());
    out!("{}", index.report());
    let has_errors = index
        .diagnostics()
        .iter()
        .any(|d| d.severity == swiftpeek_index::Severity::Error);
    if has_errors {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// The project index of `path` and its index key: the file's SwiftPM / Xcode target and the
/// local targets it depends on, else the file's directory (fixtures live in one directory
/// each, and a repository may hold several unrelated sample apps).
fn index_for(path: &Path) -> (swiftpeek_index::ProjectIndex, Option<String>) {
    let scope = swiftpeek_index::Scope::detect(path).unwrap_or_else(|| {
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        swiftpeek_index::Scope::folder(dir)
    });
    let mut index = swiftpeek_index::ProjectIndex::with_scope(scope);
    index.refresh();
    let key = std::fs::canonicalize(path)
        .ok()
        .and_then(|p| {
            let root = std::fs::canonicalize(index.root()).ok()?;
            p.strip_prefix(root)
                .ok()
                .map(|r| r.to_string_lossy().replace('\\', "/"))
        })
        .or_else(|| index.key_of(path));
    (index, key)
}

/// Options of `swiftpeek render`.
struct RenderArgs<'a> {
    file: &'a str,
    output: Option<&'a str>,
    preview: usize,
    options: swiftpeek_runtime::RenderOptions,
    tree: bool,
    layout: bool,
    hig: bool,
    hig_overlay: bool,
}

fn parse_render_args<'a>(args: &[&'a str]) -> Result<RenderArgs<'a>, String> {
    let mut r = RenderArgs {
        file: "",
        output: None,
        preview: 0,
        options: swiftpeek_runtime::RenderOptions::default(),
        tree: false,
        layout: false,
        hig: false,
        hig_overlay: false,
    };
    let mut file = None;
    let mut landscape = false;
    let mut direction = None;
    let mut it = args.iter();
    while let Some(&a) = it.next() {
        match a {
            "--landscape" => landscape = true,
            "--rtl" => direction = Some(true),
            "--theme" => {
                r.options.ios = match it.next().copied() {
                    Some("ios18") => Some(18),
                    Some("ios26") => Some(26),
                    Some("auto") => None,
                    _ => return Err("--theme expects ios18, ios26 or auto".into()),
                };
            }
            "--ltr" => direction = Some(false),
            "--locale" => {
                let id = it.next().ok_or("--locale expects an identifier")?;
                r.options.locale = swiftpeek_runtime::locale::by_id(id).ok_or_else(|| {
                    let ids: Vec<&str> = swiftpeek_runtime::locale::ALL
                        .iter()
                        .map(|l| l.id)
                        .collect();
                    format!("unknown locale `{id}` (known: {})", ids.join(", "))
                })?;
            }
            "--dynamic-type" => {
                let s = it.next().ok_or("--dynamic-type expects a size")?;
                r.options.dynamic_type = swiftpeek_runtime::DynamicTypeSize::from_name(s)
                    .ok_or_else(|| {
                        let all: Vec<&str> = swiftpeek_runtime::DynamicTypeSize::ALL
                            .iter()
                            .map(|d| d.as_str())
                            .collect();
                        format!(
                            "unknown Dynamic Type size `{s}` (known: {})",
                            all.join(", ")
                        )
                    })?;
            }
            "-o" | "--output" => {
                r.output = Some(it.next().ok_or("-o expects a file name")?);
            }
            "--preview" => {
                let n = it.next().ok_or("--preview expects a number")?;
                r.preview = n
                    .parse()
                    .map_err(|_| format!("--preview expects a number, got `{n}`"))?;
            }
            "--device" => {
                let id = it.next().ok_or("--device expects a device id")?;
                r.options.device = swiftpeek_devices::by_id(id).ok_or_else(|| {
                    let ids: Vec<&str> = swiftpeek_devices::ALL.iter().map(|d| d.id).collect();
                    format!("unknown device `{id}` (known: {})", ids.join(", "))
                })?;
            }
            "--dark" => r.options.scheme = swiftpeek_runtime::Scheme::Dark,
            "--light" => r.options.scheme = swiftpeek_runtime::Scheme::Light,
            "--no-chrome" => r.options.chrome = false,
            "--tree" => r.tree = true,
            "--layout" => r.layout = true,
            "--hig" => r.hig = true,
            "--hig-overlay" => {
                r.hig = true;
                r.hig_overlay = true;
            }
            f if !f.starts_with('-') && file.is_none() => file = Some(f),
            other => return Err(format!("unexpected argument `{other}`")),
        }
    }
    r.options.right_to_left = direction.unwrap_or(r.options.locale.rtl);
    if landscape {
        r.options.device = r
            .options
            .device
            .oriented(swiftpeek_devices::Orientation::Landscape);
    }
    r.file = file.ok_or("render expects a .swift file")?;
    Ok(r)
}

fn render_command(args: &[&str]) -> ExitCode {
    let r = match parse_render_args(args) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let path = Path::new(r.file);
    if !path.is_file() {
        eprintln!("error: {} is not a file", path.display());
        return ExitCode::from(2);
    }
    let (index, key) = index_for(path);
    let assets = swiftpeek_runtime::Assets::for_scope(index.scope(), None);
    let count =
        (key.as_deref()).map_or(0, |k| swiftpeek_runtime::screens(&index, k, &assets).len());
    let Some(key) = key.filter(|_| r.preview < count) else {
        eprintln!(
            "error: {} has {count} preview(s); there is no preview {}",
            path.display(),
            r.preview
        );
        return ExitCode::from(2);
    };
    let start = std::time::Instant::now();
    let Some(rendered) =
        swiftpeek_runtime::render_preview(&index, &key, r.preview, r.options, assets)
    else {
        eprintln!("error: cannot evaluate preview {} of {key}", r.preview);
        return ExitCode::from(2);
    };
    let elapsed = start.elapsed();
    let findings = if r.hig {
        swiftpeek_lint::check(&rendered, r.options.device)
    } else {
        Vec::new()
    };
    let frame = if r.hig_overlay {
        let mut list = rendered.list.clone();
        let mut text = swiftpeek_text::TextSystem::new();
        swiftpeek_lint::overlay(&mut list, &findings, &mut text);
        swiftpeek_render::rasterize(&list, f32::from(r.options.device.scale))
    } else {
        rendered.frame.clone()
    };
    let png = match swiftpeek_render::encode_png(&frame) {
        Ok(png) => png,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    let out = r.output.map_or_else(
        || {
            let stem = path
                .file_stem()
                .map_or_else(|| "preview".into(), |s| s.to_string_lossy().into_owned());
            std::path::PathBuf::from(format!("{stem}.png"))
        },
        std::path::PathBuf::from,
    );
    if let Err(e) = std::fs::write(&out, &png) {
        eprintln!("error: cannot write {}: {e}", out.display());
        return ExitCode::from(2);
    }
    if r.tree {
        out!("{}", rendered.ui_tree_json(&r.options));
    }
    if r.layout {
        out!("{}", rendered.layout_dump());
    }
    for d in &rendered.diagnostics {
        eprintln!("// {d}");
    }
    for f in &findings {
        let d = swiftpeek_index::Diagnostic {
            code: f.code,
            severity: f.severity,
            category: swiftpeek_index::Category::Hig,
            message: f.message.clone(),
            file: f
                .source
                .as_ref()
                .map(|s| s.file.clone())
                .unwrap_or_default(),
            range: f.source.as_ref().map(|s| s.range),
            hint: f.hint.clone(),
        };
        eprintln!("// {d}");
    }
    if r.hig {
        eprintln!("{} HIG finding(s)", findings.len());
    }
    eprintln!(
        "rendered preview {} of {key} on {} ({}) to {} ({}×{} px) in {:.1} ms",
        r.preview,
        r.options.device.name,
        r.options.scheme.as_str(),
        out.display(),
        rendered.frame.width,
        rendered.frame.height,
        elapsed.as_secs_f64() * 1000.0
    );
    let failed = rendered
        .diagnostics
        .iter()
        .any(|d| d.severity == swiftpeek_index::Severity::Error);
    if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn eval_command(path: &Path, preview: Option<usize>, script: bool) -> ExitCode {
    let source = match read_source(path) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let config = swiftpeek_interp::Config::default();
    let evaluation = if script {
        None
    } else {
        let (index, key) = index_for(path);
        let count = key.as_deref().map_or(0, |k| index.previews_in(k).count());
        match (key, preview) {
            (Some(key), Some(n)) if n < count => {
                outln!("preview {n} of {key}");
                swiftpeek_interp::evaluate_preview(&index, &key, n, config.clone())
            }
            (_, Some(n)) => {
                eprintln!(
                    "error: {} has {count} preview(s); there is no preview {n}",
                    path.display()
                );
                return ExitCode::from(2);
            }
            (Some(key), None) if count > 0 => {
                outln!("preview 0 of {key}");
                swiftpeek_interp::evaluate_preview(&index, &key, 0, config.clone())
            }
            _ => None,
        }
    };
    let evaluation = evaluation.unwrap_or_else(|| {
        let key = path
            .file_name()
            .map_or_else(|| "main.swift".into(), |n| n.to_string_lossy().into_owned());
        swiftpeek_interp::run_script(&key, &source, config)
    });
    out!("{}", evaluation.tree);
    out!("{}", evaluation.output);
    for d in &evaluation.diagnostics {
        outln!("// {d}");
    }
    let failed = evaluation
        .diagnostics
        .iter()
        .any(|d| d.severity == swiftpeek_index::Severity::Error);
    if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn ast_command(path: &Path) -> ExitCode {
    let source = match read_source(path) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let parsed = swiftpeek_syntax::parse_file(&source);
    outln!("file: {}", path.display());
    for d in &parsed.diagnostics {
        outln!("// {d}");
    }
    out!("{}", parsed.dump_ast());
    if parsed.has_errors() {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn cst_command(path: &Path) -> ExitCode {
    match std::fs::read(path) {
        Ok(bytes) => {
            out!(
                "{}",
                swiftpeek_syntax::cst_dump(&String::from_utf8_lossy(&bytes))
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: cannot read {}: {err}", path.display());
            ExitCode::from(2)
        }
    }
}

fn parse_command(path: &Path, sexp: bool) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("error: cannot read {}: {err}", path.display());
            return ExitCode::from(2);
        }
    };
    let source = String::from_utf8_lossy(&bytes);
    if matches!(source, std::borrow::Cow::Owned(_)) {
        eprintln!(
            "warning: {} is not valid UTF-8; invalid bytes were replaced",
            path.display()
        );
    }
    if sexp {
        return match swiftpeek_syntax::parse_tree(&source) {
            Some(tree) => {
                outln!("{}", pretty_sexp(&tree.root_node().to_sexp()));
                if tree.root_node().has_error() {
                    ExitCode::from(1)
                } else {
                    ExitCode::SUCCESS
                }
            }
            None => {
                eprintln!("error: the Swift parser produced no tree");
                ExitCode::from(2)
            }
        };
    }
    let summary = swiftpeek_syntax::parse(&source);
    outln!("file: {}", path.display());
    out!("{summary}");
    if summary.is_clean() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

/// Indents a one-line S-expression, one node per line.
fn pretty_sexp(sexp: &str) -> String {
    let mut out = String::with_capacity(sexp.len() * 2);
    let mut depth = 0usize;
    for (i, ch) in sexp.char_indices() {
        match ch {
            '(' => {
                if i > 0 {
                    out.push('\n');
                    out.push_str(&"  ".repeat(depth));
                }
                depth += 1;
                out.push('(');
            }
            ')' => {
                depth = depth.saturating_sub(1);
                out.push(')');
            }
            _ => out.push(ch),
        }
    }
    out
}
