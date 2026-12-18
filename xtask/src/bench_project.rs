//! `cargo xtask bench-project [--files N] [--runs R] [--budget] [--dir D]`: performance on a
//! large generated project (Stage 14b, ADR-0026), measured in this process through the engine
//! the MCP server and the window app use. Build xtask in release first
//! (`cargo build --release -p xtask`, then `target/release/xtask bench-project`): a debug
//! build measures the debug engine.
//!
//! The project (written to `target/bench-project/` by default, deterministic) is a SwiftPM
//! package: a `Feature` target with N Swift screens (default 400, each a navigation stack, a
//! list, a row view, a custom font, catalog colors and images, and a `#Preview`), a `Model`
//! target it depends on (N / 5 files), an app target, and an unrelated `Legacy` target (N / 4
//! files) that the preview's scope leaves out; `Feature` has an asset catalog of 300 color sets
//! and 150 image sets (PNG @2x and SVG), 40 loose PNG / JPEG images and 4 fonts.
//!
//! Measured (wall clock, milliseconds): the cold `open_preview` (scope detection, index,
//! resource scan, evaluation, layout), its screenshot, then `--runs` times each: a reload with
//! nothing changed, a reload after an edit of the previewed file, after an edit of another
//! file of the target, after a color set changed, and (Stage 14c) the hot reload of two
//! sessions previewing the target after an edit (`Engine::reload_changed`, one index refresh
//! and one resource scan for both); plus the index and the resource scan on their own (cold
//! and warm). `--budget` fails when the cold open is above 1 500 ms, the p95 of a reload after
//! an edit is above 150 ms (ADR-0026), or the p95 of the two-session reload is above 1.6 times
//! that of one session plus 10 ms (ADR-0027: the shared work is not done twice).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

use swiftpeek_protocol::{Json, json, parse_request};

/// Options of `cargo xtask bench-project`.
#[derive(Debug, Clone)]
pub(crate) struct BenchOptions {
    pub(crate) files: usize,
    pub(crate) runs: usize,
    pub(crate) budget: bool,
    pub(crate) dir: PathBuf,
}

/// Cold `open_preview` budget, in milliseconds.
const COLD_OPEN_MS: f64 = 1500.0;
/// p95 budget of a reload after an edit, in milliseconds.
const EDIT_RELOAD_MS: f64 = 150.0;
/// Most a two-session reload may cost, as a factor of the one-session reload (p95, plus
/// [`TWO_SESSIONS_SLACK_MS`]): the evaluation is per session, the disk work is shared.
const TWO_SESSIONS_FACTOR: f64 = 1.6;
const TWO_SESSIONS_SLACK_MS: f64 = 10.0;

impl BenchOptions {
    pub(crate) fn parse(root: &Path, args: &[&str]) -> Option<Self> {
        let mut o = Self {
            files: 400,
            runs: 15,
            budget: false,
            dir: root.join("target/bench-project"),
        };
        let mut it = args.iter();
        while let Some(&flag) = it.next() {
            match flag {
                "--budget" => o.budget = true,
                "--files" => o.files = it.next()?.parse().ok().filter(|n| *n >= 5)?,
                "--runs" => o.runs = it.next()?.parse().ok().filter(|n| *n >= 1)?,
                "--dir" => o.dir = PathBuf::from(it.next()?),
                _ => return None,
            }
        }
        Some(o)
    }
}

// ---- the generated project ----------------------------------------------------------------

fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, bytes)
}

fn screen(i: usize, models: usize) -> String {
    let m = i % models;
    format!(
        r#"import SwiftUI
import Model

/// Generated screen {i}.
struct Screen{i}: View {{
    @State private var count = {count}
    @State private var enabled = true
    let items = Item{m}.samples

    var body: some View {{
        NavigationStack {{
            List {{
                Section("Header {i}") {{
                    ForEach(items) {{ item in
                        Row{i}(title: item.name, value: item.id * {mul})
                    }}
                }}
                Section {{
                    Button("Tap \(count)") {{ count += 1 }}
                    Toggle("Enabled", isOn: $enabled)
                    Text("Accent").foregroundStyle(Color("color{c}"))
                    Image("icon{icon}")
                    Image("photo{photo}")
                }}
            }}
            .navigationTitle("Screen {i}")
        }}
    }}
}}

struct Row{i}: View {{
    let title: String
    let value: Int

    var body: some View {{
        HStack {{
            Image(systemName: "star.fill")
            Text(title).font(.custom("PeekTest-Regular", size: 15))
            Spacer()
            Text("\(value)").foregroundStyle(.secondary)
        }}
    }}
}}

#Preview {{
    Screen{i}()
}}
"#,
        count = i % 7,
        mul = i % 13 + 1,
        c = i % 300,
        icon = i % 150,
        photo = i % 40,
    )
}

fn model(j: usize) -> String {
    format!(
        r#"import Foundation

/// Generated model {j}.
struct Item{j}: Identifiable {{
    let id: Int
    let name: String
    var price: Double

    static let samples: [Item{j}] = (0..<6).map {{ Item{j}(id: $0, name: "Item {j}.\($0)", price: Double($0) * 1.5) }}

    func discounted(_ p: Double) -> Double {{
        price * (1 - p)
    }}
}}
"#
    )
}

/// A solid @2x PNG of 48 × 48 pixels.
fn icon_png(i: usize) -> Vec<u8> {
    #[allow(clippy::cast_possible_truncation)]
    let (r, g, b) = (
        (i * 37 % 256) as u8,
        (i * 91 % 256) as u8,
        (i * 53 % 256) as u8,
    );
    let frame = swiftpeek_render::Frame {
        width: 48,
        height: 48,
        rgba: [r, g, b, 255].repeat(48 * 48),
    };
    swiftpeek_render::encode_png(&frame).unwrap_or_default()
}

fn color_set(i: usize) -> String {
    let c = |k: usize| format!("{:.3}", (i * k % 1000) as f64 / 1000.0);
    format!(
        r#"{{ "colors": [
  {{ "idiom": "universal", "color": {{ "color-space": "srgb", "components": {{ "red": "{}", "green": "{}", "blue": "{}", "alpha": "1.000" }} }} }},
  {{ "idiom": "universal", "appearances": [ {{ "appearance": "luminosity", "value": "dark" }} ], "color": {{ "color-space": "srgb", "components": {{ "red": "{}", "green": "{}", "blue": "{}", "alpha": "1.000" }} }} }}
], "info": {{ "author": "xcode", "version": 1 }} }}
"#,
        c(17),
        c(29),
        c(41),
        c(43),
        c(59),
        c(71)
    )
}

/// Writes the project; returns the previewed file.
fn generate(root: &Path, o: &BenchOptions) -> std::io::Result<PathBuf> {
    let dir = &o.dir;
    let _ = std::fs::remove_dir_all(dir);
    let models = (o.files / 5).max(1);
    write(
        &dir.join("Package.swift"),
        br#"// swift-tools-version:5.9
// Generated by `cargo xtask bench-project` (Stage 14b).
import PackageDescription

let package = Package(
    name: "Bench",
    targets: [
        .executableTarget(name: "BenchApp", dependencies: ["Feature"]),
        .target(name: "Feature", dependencies: ["Model"], resources: [.process("Resources")]),
        .target(name: "Model"),
        .target(name: "Legacy"),
    ]
)
"#,
    )?;
    write(
        &dir.join("Sources/BenchApp/BenchApp.swift"),
        b"import SwiftUI\nimport Feature\n\n@main\nstruct BenchApp: App {\n    var body: some Scene { WindowGroup { Screen0() } }\n}\n",
    )?;
    for i in 0..o.files {
        write(
            &dir.join(format!(
                "Sources/Feature/Screens/Group{}/Screen{i}.swift",
                i / 50
            )),
            screen(i, models).as_bytes(),
        )?;
    }
    for j in 0..models {
        write(
            &dir.join(format!("Sources/Model/Item{j}.swift")),
            model(j).as_bytes(),
        )?;
    }
    for k in 0..(o.files / 4).max(1) {
        write(
            &dir.join(format!("Sources/Legacy/Old{k}.swift")),
            format!("import SwiftUI\n\nstruct Old{k}: View {{\n    var body: some View {{ Text(\"Old {k}\") }}\n}}\n").as_bytes(),
        )?;
    }
    let res = dir.join("Sources/Feature/Resources");
    let cat = res.join("Assets.xcassets");
    write(
        &cat.join("Contents.json"),
        br#"{ "info": { "author": "xcode", "version": 1 } }"#,
    )?;
    for i in 0..300 {
        write(
            &cat.join(format!("Colors/color{i}.colorset/Contents.json")),
            color_set(i).as_bytes(),
        )?;
    }
    for i in 0..150 {
        let set = cat.join(format!("Icons/icon{i}.imageset"));
        if i % 5 == 0 {
            write(
                &set.join("Contents.json"),
                format!(r#"{{ "images": [ {{ "filename": "icon{i}.svg", "idiom": "universal" }} ], "properties": {{ "template-rendering-intent": "template" }} }}"#).as_bytes(),
            )?;
            write(
                &set.join(format!("icon{i}.svg")),
                br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><path d="M12 2l3 7h7l-5.5 4.5 2 7.5-6.5-4.5-6.5 4.5 2-7.5L2 9h7z" fill="black"/></svg>"#,
            )?;
        } else {
            write(
                &set.join("Contents.json"),
                format!(r#"{{ "images": [ {{ "filename": "icon{i}@2x.png", "idiom": "universal", "scale": "2x" }} ] }}"#).as_bytes(),
            )?;
            write(&set.join(format!("icon{i}@2x.png")), &icon_png(i))?;
        }
    }
    let photo = root.join("fixtures/projects/Shop/Sources/ShopUI/Resources/Photos/photo.jpg");
    let jpeg = std::fs::read(photo)?;
    for i in 0..40 {
        if i % 4 == 0 {
            write(&res.join(format!("Photos/photo{i}.jpg")), &jpeg)?;
        } else {
            write(
                &res.join(format!("Photos/photo{i}@2x.png")),
                &icon_png(i + 500),
            )?;
        }
    }
    let fonts = root.join("fixtures/projects/BrandApp/Sources/BrandApp/Resources/Fonts");
    for (from, to) in [
        ("PeekTest-Regular.ttf", "Fonts/PeekTest-Regular.ttf"),
        ("PeekTest-Bold.ttf", "Fonts/PeekTest-Bold.ttf"),
        ("PeekTest-Regular.ttf", "Fonts/Extra/BenchA.ttf"),
        ("PeekTest-Bold.ttf", "Fonts/Extra/BenchB.ttf"),
    ] {
        write(&res.join(to), &std::fs::read(fonts.join(from))?)?;
    }
    Ok(dir.join("Sources/Feature/Screens/Group0/Screen7.swift"))
}

// ---- measurements -------------------------------------------------------------------------

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// (median, p95, max) of samples.
fn stats(samples: &[f64]) -> (f64, f64, f64) {
    let mut v = samples.to_vec();
    v.sort_by(f64::total_cmp);
    let at = |q: f64| {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        let i = ((v.len() as f64 - 1.0) * q).round() as usize;
        v.get(i).copied().unwrap_or(0.0)
    };
    (at(0.5), at(0.95), v.last().copied().unwrap_or(0.0))
}

struct Report {
    text: String,
    failures: usize,
}

impl Report {
    fn line(&mut self, name: &str, samples: &[f64]) {
        let (med, p95, max) = stats(samples);
        if samples.len() == 1 {
            let _ = writeln!(self.text, "| {name} | {med:.1} | | |");
        } else {
            let _ = writeln!(self.text, "| {name} | {med:.1} | {p95:.1} | {max:.1} |");
        }
    }
}

fn run_engine(file: &Path, o: &BenchOptions, report: &mut Report) -> Result<(), String> {
    let path = file.to_string_lossy().into_owned();
    let open =
        || parse_request("open_preview", &json!({ "path": path })).map_err(|e| e.to_string());
    let ok = |out: &swiftpeek_protocol::Outcome| -> Result<Json, String> {
        if out.is_error {
            Err(format!("{}: {}", out.summary, out.data))
        } else {
            Ok(out.data.clone())
        }
    };

    let t = Instant::now();
    let mut engine = swiftpeek_engine::Engine::new(o.dir.clone());
    let out = engine.execute(open()?);
    let cold = ms(t);
    let data = ok(&out)?;
    let st = engine.last_open();
    let warnings = data
        .get("warnings")
        .and_then(Json::as_array)
        .map_or(0, Vec::len);
    let _ = writeln!(
        report.text,
        "project: {} Swift files in scope ({} parsed), {} directories listed, {} catalog sets read; \
         {warnings} warnings; target {}\n",
        st.files,
        st.parsed,
        st.assets.dirs,
        st.assets.sets_read,
        data.get("target").unwrap_or(&Json::Null)
    );
    let _ = writeln!(
        report.text,
        "| operation | median ms | p95 ms | max ms |\n|---|---|---|---|"
    );
    report.line(
        "cold open_preview (detect, index, scan, evaluate, layout)",
        &[cold],
    );
    let t = Instant::now();
    ok(&engine
        .execute(parse_request("screenshot", &json!({ "scale": 3 })).map_err(|e| e.to_string())?))?;
    report.line("screenshot @3x (raster + PNG)", &[ms(t)]);

    let mut unchanged = Vec::new();
    for _ in 0..o.runs {
        let t = Instant::now();
        ok(&engine.execute(open()?))?;
        unchanged.push(ms(t));
        if engine.last_open().parsed != 0 {
            return Err("an unchanged reload parsed files".into());
        }
    }
    report.line("reload, nothing changed", &unchanged);

    let source = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    let mut edits = Vec::new();
    for n in 0..o.runs {
        std::fs::write(file, source.replace("Tap ", &format!("Tap{n} ")))
            .map_err(|e| e.to_string())?;
        let t = Instant::now();
        ok(&engine.execute(open()?))?;
        edits.push(ms(t));
        if engine.last_open().parsed != 1 {
            return Err(format!(
                "an edit reparsed {} files",
                engine.last_open().parsed
            ));
        }
    }
    report.line("reload after an edit of the previewed file", &edits);

    let last = o.files - 1;
    let other = o.dir.join(format!(
        "Sources/Feature/Screens/Group{}/Screen{last}.swift",
        last / 50
    ));
    let other_source = std::fs::read_to_string(&other).map_err(|e| e.to_string())?;
    let mut others = Vec::new();
    for n in 0..o.runs {
        std::fs::write(&other, other_source.replace("Tap ", &format!("Tap{n} ")))
            .map_err(|e| e.to_string())?;
        let t = Instant::now();
        ok(&engine.execute(open()?))?;
        others.push(ms(t));
    }
    report.line(
        "reload after an edit of another file of the target",
        &others,
    );

    let color = o
        .dir
        .join("Sources/Feature/Resources/Assets.xcassets/Colors/color7.colorset/Contents.json");
    let mut assets = Vec::new();
    for n in 0..o.runs {
        std::fs::write(&color, color_set(n + 1000)).map_err(|e| e.to_string())?;
        let t = Instant::now();
        ok(&engine.execute(open()?))?;
        assets.push(ms(t));
        if engine.last_open().assets.sets_read != 1 {
            return Err("a color set edit re-read other sets".into());
        }
    }
    report.line("reload after a color set changed", &assets);

    // A second session (window) on the same target, then hot reloads of both after an edit.
    ok(&engine.execute(
        parse_request(
            "open_preview",
            &json!({ "path": path, "new_session": true }),
        )
        .map_err(|e| e.to_string())?,
    ))?;
    if engine.last_open().parsed != 0 || engine.last_open().assets.sets_read != 0 {
        return Err("a second session of the target read the disk again".into());
    }
    let mut both = Vec::new();
    for n in 0..o.runs {
        std::fs::write(file, source.replace("Tap ", &format!("Both{n} ")))
            .map_err(|e| e.to_string())?;
        let t = Instant::now();
        let reloaded = engine.reload_changed(std::slice::from_ref(&file.to_path_buf()));
        both.push(ms(t));
        if reloaded.len() != 2 || reloaded.iter().any(|(_, o)| o.is_error) {
            return Err(format!("{} sessions reloaded", reloaded.len()));
        }
        if engine.last_open().parsed != 0 {
            return Err("the second session parsed the edit again".into());
        }
    }
    report.line(
        "hot reload of two sessions of the target after an edit",
        &both,
    );
    std::fs::write(file, &source).map_err(|e| e.to_string())?;

    if o.budget {
        let (_, p95, _) = stats(&edits);
        if cold > COLD_OPEN_MS {
            let _ = writeln!(
                report.text,
                "\nFAIL: cold open {cold:.0} ms > {COLD_OPEN_MS} ms"
            );
            report.failures += 1;
        }
        if p95 > EDIT_RELOAD_MS {
            let _ = writeln!(
                report.text,
                "\nFAIL: reload after an edit p95 {p95:.0} ms > {EDIT_RELOAD_MS} ms"
            );
            report.failures += 1;
        }
        let (_, p95_both, _) = stats(&both);
        let limit = p95 * TWO_SESSIONS_FACTOR + TWO_SESSIONS_SLACK_MS;
        if p95_both > limit {
            let _ = writeln!(
                report.text,
                "\nFAIL: two-session reload p95 {p95_both:.0} ms > {limit:.0} ms ({TWO_SESSIONS_FACTOR} × one session + {TWO_SESSIONS_SLACK_MS} ms)"
            );
            report.failures += 1;
        }
    }
    Ok(())
}

fn run_parts(file: &Path, o: &BenchOptions, report: &mut Report) {
    let _ = writeln!(report.text, "\n| part | ms |\n|---|---|");
    let t = Instant::now();
    let index = swiftpeek_index::ProjectIndex::open(file);
    let _ = writeln!(
        report.text,
        "| index, cold ({} files) | {:.1} |",
        index.len(),
        ms(t)
    );
    let mut index = index;
    let t = Instant::now();
    let _ = index.refresh();
    let _ = writeln!(
        report.text,
        "| index refresh, nothing changed | {:.1} |",
        ms(t)
    );
    let t = Instant::now();
    let _ = index.clone();
    let _ = writeln!(report.text, "| index clone | {:.1} |", ms(t));
    let mut folder = swiftpeek_index::ProjectIndex::new(o.dir.clone());
    let t = Instant::now();
    let _ = folder.refresh();
    let _ = writeln!(
        report.text,
        "| index of the whole folder (before Stage 14b), cold ({} files) | {:.1} |",
        folder.len(),
        ms(t)
    );
    let t = Instant::now();
    let a = swiftpeek_runtime::Assets::for_scope(index.scope(), None);
    let _ = writeln!(report.text, "| resource scan, cold | {:.1} |", ms(t));
    let t = Instant::now();
    let b = swiftpeek_runtime::Assets::for_scope(index.scope(), Some(&a));
    let _ = writeln!(
        report.text,
        "| resource scan, warm ({} sets reused) | {:.1} |",
        b.stats().sets_reused,
        ms(t)
    );
}

/// Generates the project and measures it; returns the number of budget failures.
pub(crate) fn run(root: &Path, o: &BenchOptions) -> usize {
    let file = match generate(root, o) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("cannot write the project under {}: {e}", o.dir.display());
            return 1;
        }
    };
    let file = std::fs::canonicalize(&file).unwrap_or(file);
    let o2 = o.clone();
    let result = swiftpeek_interp::on_large_stack(move || {
        let mut report = Report {
            text: String::new(),
            failures: 0,
        };
        let r = run_engine(&file, &o2, &mut report);
        run_parts(&file, &o2, &mut report);
        (report, r)
    });
    match result {
        Some((report, Ok(()))) => {
            println!("{}", report.text);
            report.failures
        }
        Some((report, Err(e))) => {
            println!("{}", report.text);
            eprintln!("error: {e}");
            1
        }
        None => {
            eprintln!("error: the engine thread failed");
            1
        }
    }
}
