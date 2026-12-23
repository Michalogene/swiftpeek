//! `cargo xtask conformance …`: differential conformance against real SwiftUI (ADR-0016,
//! `conformance/README.md`).
//!
//! - `prepare [--out DIR]` — the harness sources for `fixtures/layout` and `fixtures/hig`
//!   (default `conformance/harness/Generated/`). Any OS.
//! - `run [--out DIR] [--ios MAJOR] [--devices id,id] [--timeout SECONDS]` — macOS with Xcode
//!   and XcodeGen: prepares, generates the Xcode project, builds the harness for the
//!   simulator, runs it on a fresh simulator of each device and copies what it recorded to
//!   `DIR/<device>.json` (default `target/conformance`), with the app log and the simulator's
//!   device type profile next to it.
//! - `screens <file.swift>… [--out DIR] [--ios MAJOR] [--device id]` — macOS with Xcode: builds
//!   each file as an app of its own (its first preview, full screen) and writes simulator
//!   screenshots in light and dark (default `target/screens`), with the compiler's messages
//!   for the files it rejects. For maintainers: never commit the images.
//! - `compare <reference.json>… [--fixtures DIR] [--markdown FILE] [--json FILE]
//!   [--fail-on-drift]` — renders the same previews with SwiftPeek and writes the drift
//!   report (Markdown on stdout without `--markdown`). Any OS.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::Value;
use swiftpeek_conformance::compare::{Accepted, Tolerance};
use swiftpeek_conformance::generate::{FixtureSource, generate, standalone};
use swiftpeek_conformance::report::{DeviceReport, json, markdown};
use swiftpeek_conformance::{DEVICES, FIXTURE_SETS, reference};

const BUNDLE_ID: &str = "org.swiftpeek.conformance";

/// Runs `conformance <args>`; `false` on failure (after printing why).
pub(crate) fn run(root: &Path, args: &[&str]) -> bool {
    let result = match args {
        ["prepare", rest @ ..] => prepare_cmd(root, rest),
        ["run", rest @ ..] => run_cmd(root, rest),
        ["screens", rest @ ..] => screens_cmd(root, rest),
        ["compare", rest @ ..] => compare_cmd(root, rest),
        _ => Err(
            "usage: cargo xtask conformance prepare [--out DIR]\n       \
                  | run [--out DIR] [--ios MAJOR] [--devices id,id] [--timeout SECONDS]\n       \
                  | screens <file.swift>... [--out DIR] [--ios MAJOR] [--device id]\n       \
                  | compare <reference.json>... [--fixtures DIR] [--markdown FILE] [--json FILE] \
                  [--fail-on-drift]"
                .to_owned(),
        ),
    };
    match result {
        Ok(()) => true,
        Err(e) => {
            eprintln!("conformance: {e}");
            false
        }
    }
}

/// `--flag value` pairs and positional arguments of a command line.
struct Args<'a> {
    pairs: Vec<(&'a str, &'a str)>,
    rest: Vec<&'a str>,
}

/// Splits `args` into `--flag value` pairs (for `flags`) and positional arguments.
fn split<'a>(args: &[&'a str], flags: &[&str]) -> Result<Args<'a>, String> {
    let mut pairs = Vec::new();
    let mut rest = Vec::new();
    let mut it = args.iter();
    while let Some(&a) = it.next() {
        if flags.contains(&a) {
            let v = it.next().ok_or_else(|| format!("{a} needs a value"))?;
            pairs.push((a, *v));
        } else if a.starts_with("--") && a != "--fail-on-drift" {
            return Err(format!("unknown option {a}"));
        } else {
            rest.push(a);
        }
    }
    Ok(Args { pairs, rest })
}

fn value<'a>(pairs: &[(&str, &'a str)], flag: &str) -> Option<&'a str> {
    pairs
        .iter()
        .rev()
        .find(|(f, _)| *f == flag)
        .map(|(_, v)| *v)
}

// ---------------------------------------------------------------------------------------
// prepare

fn prepare_cmd(root: &Path, args: &[&str]) -> Result<(), String> {
    let Args { pairs, rest } = split(args, &["--out"])?;
    if !rest.is_empty() {
        return Err(format!("unexpected arguments {rest:?}"));
    }
    let out = value(&pairs, "--out").map_or_else(|| default_generated(root), PathBuf::from);
    prepare(root, &out)
}

fn default_generated(root: &Path) -> PathBuf {
    root.join("conformance/harness/Generated")
}

fn prepare(root: &Path, out: &Path) -> Result<(), String> {
    let mut sources = Vec::new();
    for set in FIXTURE_SETS {
        let dir = root.join("fixtures").join(set);
        let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for e in entries {
            let p = e.map_err(|e| e.to_string())?.path();
            if p.extension().is_some_and(|x| x == "swift") {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
                let source =
                    std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                sources.push(FixtureSource {
                    rel: format!("{set}/{}", name.unwrap_or_default()),
                    source,
                });
            }
        }
    }
    let generated = swiftpeek_interp::on_large_stack(move || generate(&sources))
        .ok_or("the generator thread failed")?;
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    // Stale files of fixtures that no longer exist.
    if let Ok(entries) = std::fs::read_dir(out) {
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "swift") {
                std::fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            }
        }
    }
    for f in &generated.files {
        let p = out.join(&f.name);
        std::fs::write(&p, &f.contents).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    println!(
        "wrote {} files ({} previews) to {}",
        generated.files.len(),
        generated.entries.len(),
        out.display()
    );
    for r in &generated.renamed {
        println!("  renamed {r}");
    }
    for s in &generated.skipped {
        println!("  skipped {s}");
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// run (macOS)

fn run_cmd(root: &Path, args: &[&str]) -> Result<(), String> {
    let Args { pairs, rest } = split(args, &["--out", "--ios", "--devices", "--timeout"])?;
    if !rest.is_empty() {
        return Err(format!("unexpected arguments {rest:?}"));
    }
    if !cfg!(target_os = "macos") {
        return Err(
            "`run` needs macOS with Xcode, the iOS Simulator and XcodeGen; \
                    `prepare` and `compare` run anywhere"
                .to_owned(),
        );
    }
    let out = value(&pairs, "--out").map_or_else(|| root.join("target/conformance"), PathBuf::from);
    let ios = value(&pairs, "--ios").unwrap_or("18");
    let timeout = value(&pairs, "--timeout")
        .map_or(Ok(600), str::parse::<u64>)
        .map_err(|e| format!("--timeout: {e}"))?;
    let major: u32 = ios
        .split('.')
        .next()
        .unwrap_or_default()
        .parse()
        .map_err(|_| format!("--ios {ios}: not a number"))?;
    let wanted: Vec<&str> = value(&pairs, "--devices").map_or_else(
        || swiftpeek_conformance::devices_for(major),
        |d| d.split(',').collect(),
    );
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    // Absolute: `xcodebuild` runs in the harness directory, `simctl` in this one.
    let out = std::fs::canonicalize(&out).map_err(|e| format!("{}: {e}", out.display()))?;

    prepare(root, &default_generated(root))?;
    let harness = root.join("conformance/harness");
    let xcode = tool("xcodebuild", &["-version"], None)?;
    let xcode = xcode
        .lines()
        .next()
        .unwrap_or("")
        .trim_start_matches("Xcode ")
        .to_owned();
    println!("Xcode {xcode}");
    tool(
        "xcodegen",
        &["generate", "--spec", "project.yml"],
        Some(&harness),
    )?;
    let derived = out.join("DerivedData");
    let derived_s = derived.to_string_lossy().into_owned();
    tool(
        "xcodebuild",
        &[
            "-project",
            "ConformanceHarness.xcodeproj",
            "-scheme",
            "ConformanceHarness",
            "-configuration",
            "Debug",
            "-sdk",
            "iphonesimulator",
            "-destination",
            "generic/platform=iOS Simulator",
            "-derivedDataPath",
            &derived_s,
            "-quiet",
            "CODE_SIGNING_ALLOWED=NO",
            // The harness has no app icon.
            "ASSETCATALOG_COMPILER_APPICON_NAME=",
            "build",
        ],
        Some(&harness),
    )?;
    let app = derived.join("Build/Products/Debug-iphonesimulator/ConformanceHarness.app");
    if !app.is_dir() {
        return Err(format!("no app at {}", app.display()));
    }

    let runtimes: Value = json_of(&tool(
        "xcrun",
        &["simctl", "list", "runtimes", "--json"],
        None,
    )?)?;
    let (runtime_id, runtime_name) = pick_runtime(&runtimes, ios)?;
    println!("runtime {runtime_name} ({runtime_id})");
    let types: Value = json_of(&tool(
        "xcrun",
        &["simctl", "list", "devicetypes", "--json"],
        None,
    )?)?;

    let mut failures = Vec::new();
    for id in wanted {
        let Some(&(_, type_name, _)) = DEVICES.iter().find(|d| d.0 == id) else {
            failures.push(format!("{id}: unknown device"));
            continue;
        };
        let Some(device_type) = types
            .get("devicetypes")
            .and_then(Value::as_array)
            .and_then(|a| {
                a.iter()
                    .find(|t| t.get("name").and_then(Value::as_str) == Some(type_name))
            })
        else {
            failures.push(format!(
                "{id}: no simulator device type named {type_name:?}"
            ));
            continue;
        };
        let type_id = device_type
            .get("identifier")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if let Some(bundle) = device_type.get("bundlePath").and_then(Value::as_str) {
            let plist = Path::new(bundle).join("Contents/Resources/profile.plist");
            let dest = out.join(format!("{id}-devicetype.json"));
            let _ = tool(
                "plutil",
                &[
                    "-convert",
                    "json",
                    "-o",
                    &dest.to_string_lossy(),
                    &plist.to_string_lossy(),
                ],
                None,
            );
        }
        match run_device(id, type_id, &runtime_id, &app, &out, &xcode, timeout) {
            Ok(path) => println!("{id}: {}", path.display()),
            Err(e) => failures.push(format!("{id}: {e}")),
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n"))
    }
}

/// The iOS runtime and the device type of `id` (`(runtime, device type)` identifiers).
fn simulator_of(id: &str, ios: &str) -> Result<(String, String), String> {
    let list = |what: &str| json_of(&tool("xcrun", &["simctl", "list", what, "--json"], None)?);
    let (runtime, name) = pick_runtime(&list("runtimes")?, ios)?;
    println!("runtime {name} ({runtime})");
    let &(_, type_name, _) = DEVICES
        .iter()
        .find(|d| d.0 == id)
        .ok_or_else(|| format!("{id}: unknown device"))?;
    let types = list("devicetypes")?;
    let device = types
        .get("devicetypes")
        .and_then(Value::as_array)
        .and_then(|a| {
            a.iter()
                .find(|t| t.get("name").and_then(Value::as_str) == Some(type_name))
        })
        .and_then(|t| t.get("identifier")?.as_str())
        .ok_or_else(|| format!("{id}: no simulator device type named {type_name:?}"))?;
    Ok((runtime, device.to_owned()))
}

/// Screenshots of whole screens as iOS draws them, to judge SwiftPeek's by eye (Stage 20a).
fn screens_cmd(root: &Path, args: &[&str]) -> Result<(), String> {
    let Args { pairs, rest } = split(args, &["--out", "--ios", "--device"])?;
    if rest.is_empty() {
        return Err("screens needs at least one Swift file".to_owned());
    }
    let out = value(&pairs, "--out").map_or_else(|| root.join("target/screens"), PathBuf::from);
    let device = value(&pairs, "--device").unwrap_or("iphone-16-pro");
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    // The sources first: any OS can check them.
    let mut apps = Vec::new();
    for file in &rest {
        let source = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
        let name = Path::new(file)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Some(app) =
            swiftpeek_interp::on_large_stack(move || standalone(&source)).ok_or("parser failed")?
        else {
            println!("{name}: no preview that can stand alone");
            continue;
        };
        let swift = out.join(format!("{name}.swift"));
        std::fs::write(&swift, app).map_err(|e| format!("{}: {e}", swift.display()))?;
        apps.push((name, swift));
    }
    if !cfg!(target_os = "macos") {
        return Err("the sources are written, but `screens` needs macOS to run them".to_owned());
    }
    let sdk = tool(
        "xcrun",
        &["--sdk", "iphonesimulator", "--show-sdk-path"],
        None,
    )?;
    let sdk_version = tool(
        "xcrun",
        &["--sdk", "iphonesimulator", "--show-sdk-version"],
        None,
    )?;
    println!("{}", tool("xcodebuild", &["-version"], None)?.trim());
    println!("sdk {}", sdk_version.trim());
    let arch = tool("uname", &["-m"], None)?;
    let target = format!("{}-apple-ios18.0-simulator", arch.trim());
    let (runtime, device_type) = simulator_of(device, value(&pairs, "--ios").unwrap_or("18"))?;
    let udid = tool(
        "xcrun",
        &[
            "simctl",
            "create",
            "SwiftPeek screens",
            &device_type,
            &runtime,
        ],
        None,
    )?
    .trim()
    .to_owned();
    let mut rejected = Vec::new();
    let result = (|| {
        tool("xcrun", &["simctl", "boot", &udid], None)?;
        tool("xcrun", &["simctl", "bootstatus", &udid, "-b"], None)?;
        let clock = ["simctl", "status_bar", &udid, "override", "--time", "9:41"];
        tool("xcrun", &clock, None)?;
        let mut warm_up = true;
        for (name, swift) in &apps {
            if let Err(e) = shoot_screen(
                &udid,
                &mut warm_up,
                name,
                swift,
                (sdk.trim(), sdk_version.trim()),
                &target,
                &out,
            ) {
                let log = out.join(format!("{name}.log"));
                std::fs::write(&log, &e).map_err(|e| format!("{}: {e}", log.display()))?;
                println!("{name}: rejected, see {}", log.display());
                rejected.push(name.clone());
            } else {
                println!("{name}: ok");
            }
        }
        Ok(())
    })();
    let _ = tool("xcrun", &["simctl", "shutdown", &udid], None);
    let _ = tool("xcrun", &["simctl", "delete", &udid], None);
    println!("{} screens, {} rejected", apps.len(), rejected.len());
    result
}

/// Compiles one screen, launches it in light then dark and takes a screenshot of each.
fn shoot_screen(
    udid: &str,
    warm_up: &mut bool,
    name: &str,
    swift: &Path,
    (sdk, sdk_version): (&str, &str),
    target: &str,
    out: &Path,
) -> Result<(), String> {
    let id = format!("{BUNDLE_ID}.{name}");
    let app = out.join("apps").join(format!("{name}.app"));
    std::fs::create_dir_all(&app).map_err(|e| format!("{}: {e}", app.display()))?;
    let plist = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\
         <key>CFBundleIdentifier</key><string>{id}</string>\
         <key>CFBundleExecutable</key><string>{name}</string>\
         <key>CFBundleName</key><string>{name}</string>\
         <key>CFBundlePackageType</key><string>APPL</string>\
         <key>CFBundleVersion</key><string>1</string>\
         <key>CFBundleShortVersionString</key><string>1.0</string>\
         <key>MinimumOSVersion</key><string>18.0</string>\
         <key>LSRequiresIPhoneOS</key><true/>\
         <key>DTPlatformName</key><string>iphonesimulator</string>\
         <key>DTPlatformVersion</key><string>{sdk_version}</string>\
         <key>DTSDKName</key><string>iphonesimulator{sdk_version}</string>\
         <key>UILaunchScreen</key><dict/>\
         <key>UIDeviceFamily</key><array><integer>1</integer></array>\
         <key>CFBundleSupportedPlatforms</key><array><string>iPhoneSimulator</string></array>\
         </dict></plist>\n"
    );
    let info = app.join("Info.plist");
    std::fs::write(&info, plist).map_err(|e| format!("{}: {e}", info.display()))?;
    let exe = app.join(name).to_string_lossy().into_owned();
    let source = swift.to_string_lossy();
    tool(
        "xcrun",
        &[
            "swiftc",
            "-swift-version",
            "5",
            "-parse-as-library",
            "-D",
            "DEBUG",
            "-module-name",
            name,
            "-sdk",
            sdk,
            "-target",
            target,
            &source,
            "-o",
            &exe,
        ],
        None,
    )?;
    // UIKit and SwiftUI keep the look of old systems for apps linked with an old SDK: the
    // version of this one is written down.
    println!("{}", tool("xcrun", &["vtool", "-show-build", &exe], None)?);
    tool(
        "xcrun",
        &[
            "vtool",
            "-set-build-version",
            "iossim",
            "18.0",
            sdk_version,
            "-replace",
            "-output",
            &exe,
            &exe,
        ],
        None,
    )?;
    let app = app.to_string_lossy();
    tool("codesign", &["--force", "--sign", "-", &app], None)?;
    tool("xcrun", &["simctl", "install", udid, &app], None)?;
    for appearance in ["light", "dark"] {
        tool(
            "xcrun",
            &["simctl", "ui", udid, "appearance", appearance],
            None,
        )?;
        tool(
            "xcrun",
            &["simctl", "launch", "--terminate-running-process", udid, &id],
            None,
        )?;
        std::thread::sleep(Duration::from_secs(5));
        // The first application of a simulator that has just started can take much longer; one
        // that crashed never shows. Either way the home screen would be taken for the screen.
        let running = (0..12).any(|i| {
            if i > 0 {
                std::thread::sleep(Duration::from_secs(5));
            }
            tool(
                "xcrun",
                &["simctl", "spawn", udid, "launchctl", "list"],
                None,
            )
            .is_ok_and(|list| list.contains(&id))
        });
        if !running {
            return Err(format!(
                "{name} is not running: it crashed or did not start"
            ));
        }
        if std::mem::take(warm_up) {
            std::thread::sleep(Duration::from_secs(30));
        }
        let png = out.join(format!("{name}-{appearance}.png"));
        tool(
            "xcrun",
            &["simctl", "io", udid, "screenshot", &png.to_string_lossy()],
            None,
        )?;
    }
    let _ = tool("xcrun", &["simctl", "terminate", udid, &id], None);
    Ok(())
}

/// Creates a simulator, runs the harness on it and copies the reference; the simulator is
/// deleted whatever happens.
fn run_device(
    id: &str,
    type_id: &str,
    runtime_id: &str,
    app: &Path,
    out: &Path,
    xcode: &str,
    timeout: u64,
) -> Result<PathBuf, String> {
    let name = format!("SwiftPeek conformance {id}");
    let udid = tool(
        "xcrun",
        &["simctl", "create", &name, type_id, runtime_id],
        None,
    )?
    .trim()
    .to_owned();
    let result = (|| {
        tool("xcrun", &["simctl", "boot", &udid], None)?;
        tool("xcrun", &["simctl", "bootstatus", &udid, "-b"], None)?;
        tool(
            "xcrun",
            &["simctl", "install", &udid, &app.to_string_lossy()],
            None,
        )?;
        let log = out.join(format!("{id}-app.log"));
        let log_s = log.to_string_lossy().into_owned();
        let status = Command::new("xcrun")
            .args([
                "simctl",
                "launch",
                &format!("--stdout={log_s}"),
                &format!("--stderr={log_s}"),
                &udid,
                BUNDLE_ID,
            ])
            .env("SIMCTL_CHILD_SWIFTPEEK_DEVICE", id)
            .env("SIMCTL_CHILD_SWIFTPEEK_XCODE", xcode)
            .status()
            .map_err(|e| format!("xcrun simctl launch: {e}"))?;
        if !status.success() {
            return Err(format!("xcrun simctl launch: {status}"));
        }
        let container = tool(
            "xcrun",
            &["simctl", "get_app_container", &udid, BUNDLE_ID, "data"],
            None,
        )?;
        let docs = Path::new(container.trim()).join("Documents");
        let start = Instant::now();
        while !docs.join("conformance.done").is_file() {
            take_screenshots(&udid, &docs, out, id);
            if start.elapsed() > Duration::from_secs(timeout) {
                return Err(format!(
                    "no result after {timeout} s (see {})",
                    log.display()
                ));
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        let dest = out.join(format!("{id}.json"));
        std::fs::copy(docs.join("conformance.json"), &dest)
            .map_err(|e| format!("{}: {e}", dest.display()))?;
        Ok(dest)
    })();
    let _ = tool("xcrun", &["simctl", "shutdown", &udid], None);
    let _ = tool("xcrun", &["simctl", "delete", &udid], None);
    result
}

/// Answers the harness's screenshot requests (`Documents/shot-<name>.request`, Stage 13b):
/// takes the simulator screenshot as `<out>/<device>-<name>.png`, then writes
/// `shot-<name>.taken`; an image whose request was withdrawn meanwhile (the app stopped
/// waiting) is discarded. The screenshots are CI artifacts for maintainers (they contain
/// Apple's fonts and symbols): never commit them.
fn take_screenshots(udid: &str, docs: &Path, out: &Path, id: &str) {
    let Ok(entries) = std::fs::read_dir(docs) else {
        return;
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|f| {
            f.strip_prefix("shot-")?
                .strip_suffix(".request")
                .map(str::to_owned)
        })
        .collect();
    names.sort();
    for name in names {
        let safe: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let png = out.join(format!("{id}-{safe}.png"));
        let request = docs.join(format!("shot-{name}.request"));
        if let Err(e) = tool(
            "xcrun",
            &["simctl", "io", udid, "screenshot", &png.to_string_lossy()],
            None,
        ) {
            eprintln!("warning: screenshot {name}: {e}");
        }
        // The app withdraws a request it stopped waiting for before it changes the screen:
        // if the request is gone, the image may show the next screen (Stage 14a fix).
        if !request.is_file() {
            let _ = std::fs::remove_file(&png);
            eprintln!("warning: screenshot {name} came too late; discarded");
            continue;
        }
        let _ = std::fs::remove_file(&request);
        let _ = std::fs::write(docs.join(format!("shot-{name}.taken")), b"taken\n");
    }
}

/// The newest available iOS runtime whose version starts with `major` (else the newest iOS
/// runtime, with a warning): `(identifier, name)`.
fn pick_runtime(runtimes: &Value, major: &str) -> Result<(String, String), String> {
    let mut ios: Vec<(Vec<u32>, String, String)> = runtimes
        .get("runtimes")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|r| r.get("isAvailable").and_then(Value::as_bool) != Some(false))
                .filter(|r| {
                    r.get("platform").and_then(Value::as_str) == Some("iOS")
                        || r.get("name")
                            .and_then(Value::as_str)
                            .is_some_and(|n| n.starts_with("iOS"))
                })
                .filter_map(|r| {
                    let version = r.get("version")?.as_str()?;
                    let parts = version
                        .split('.')
                        .map(|p| p.parse::<u32>().unwrap_or(0))
                        .collect();
                    Some((
                        parts,
                        r.get("identifier")?.as_str()?.to_owned(),
                        r.get("name")?.as_str()?.to_owned(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    ios.sort();
    let want: u32 = major
        .parse()
        .map_err(|_| format!("--ios {major}: not a number"))?;
    if let Some((_, id, name)) = ios.iter().rev().find(|r| r.0.first() == Some(&want)) {
        return Ok((id.clone(), name.clone()));
    }
    let (_, id, name) = ios.last().ok_or("no iOS simulator runtime is installed")?;
    eprintln!("warning: no iOS {major} runtime; using {name}");
    Ok((id.clone(), name.clone()))
}

fn json_of(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|e| format!("invalid JSON from simctl: {e}"))
}

/// Runs a tool and returns its standard output; an error with its standard error otherwise.
fn tool(program: &str, args: &[&str], dir: Option<&Path>) -> Result<String, String> {
    let mut c = Command::new(program);
    c.args(args);
    if let Some(d) = dir {
        c.current_dir(d);
    }
    let o = c
        .output()
        .map_err(|e| format!("{program}: {e} (is it installed?)"))?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    } else {
        Err(format!(
            "{program} {}: {}\n{}{}",
            args.join(" "),
            o.status,
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ))
    }
}

// ---------------------------------------------------------------------------------------
// compare

fn compare_cmd(root: &Path, args: &[&str]) -> Result<(), String> {
    let Args { pairs, rest: files } = split(args, &["--fixtures", "--markdown", "--json"])?;
    let fail_on_drift = files.contains(&"--fail-on-drift");
    let files: Vec<&str> = files
        .into_iter()
        .filter(|f| *f != "--fail-on-drift")
        .collect();
    if files.is_empty() {
        return Err("compare needs at least one reference file".to_owned());
    }
    let fixtures = value(&pairs, "--fixtures").map_or_else(|| root.join("fixtures"), PathBuf::from);
    // Understood drifts (`<fixtures>/conformance/accepted.txt`) do not fail the gate.
    let accepted = std::fs::read_to_string(fixtures.join("conformance").join("accepted.txt"))
        .map(|t| Accepted::parse(&t))
        .unwrap_or_default();
    let mut reports = Vec::new();
    for f in &files {
        let text = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
        let r = reference::parse(&text).map_err(|e| format!("{f}: {e}"))?;
        reports.push(DeviceReport::build(r, &fixtures, Tolerance::default()).accept(&accepted));
    }
    let md = markdown(&reports);
    match value(&pairs, "--markdown") {
        Some(p) => std::fs::write(p, &md).map_err(|e| format!("{p}: {e}"))?,
        None => print!("{md}"),
    }
    if let Some(p) = value(&pairs, "--json") {
        std::fs::write(p, json(&reports)).map_err(|e| format!("{p}: {e}"))?;
    }
    let mut problems = 0;
    for r in &reports {
        let counts: Vec<String> = r
            .counts()
            .iter()
            .map(|(v, n)| format!("{} {n}", v.as_str()))
            .collect();
        eprintln!("{}: {}", r.reference.device, counts.join(", "));
        problems += r.problems();
    }
    if fail_on_drift && problems > 0 {
        return Err(format!("{problems} views drift or are missing"));
    }
    Ok(())
}
