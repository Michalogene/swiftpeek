//! `cargo xtask symbols`: compiles the SF Symbol mapping table (`crates/symbols/mapping.txt`)
//! and the open-source SVG glyphs it names (`assets/symbols/`) into the compact path data the
//! `swiftpeek-symbols` crate embeds (`crates/symbols/data/symbols.bin`), and writes the coverage
//! report `docs/symbols.md` (ADR-0009).
//!
//! The generated file is committed: the product build never parses SVG, and every platform
//! embeds the same bytes. SVG arcs become cubic Béziers and Lucide's strokes are expanded to
//! outlines here, with kurbo, so the renderer only fills paths (no trigonometry at run time).
//!
//! `--import <phosphor-package> <lucide-package>` first copies the SVG files the table needs from
//! unpacked npm packages (`@phosphor-icons/core`, `lucide-static`) into `assets/symbols/`.
//! `--check` regenerates in memory and fails if the committed data is stale.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use kurbo::{
    BezPath, Cap, Circle, Ellipse, Join, PathEl, Point, Rect, RoundedRect, Shape, Stroke,
    StrokeOpts,
};

/// Format version of `symbols.bin`.
const VERSION: u16 = 1;
/// Quantization: coordinates are stored as `round(unit * QUANT)` in an `i16`.
const QUANT: f64 = 4096.0;
/// Lucide stroke widths (24-unit box) matching Phosphor's regular and bold weights (16 and
/// 24 units of 256).
const LUCIDE_REGULAR: f64 = 1.5;
const LUCIDE_BOLD: f64 = 2.25;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Set {
    Phosphor,
    Lucide,
}

impl Set {
    fn tag(self) -> u8 {
        match self {
            Self::Phosphor => 0,
            Self::Lucide => 1,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Phosphor => "Phosphor",
            Self::Lucide => "Lucide",
        }
    }
}

/// One SF name and the icon it maps to.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    name: String,
    set: Set,
    icon: String,
    fill: bool,
    derived: bool,
}

/// A glyph to compile: set, icon, weight variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Variant {
    Regular,
    Bold,
    Fill,
}

/// Paths of the workspace.
struct Paths {
    mapping: PathBuf,
    assets: PathBuf,
    out: PathBuf,
    report: PathBuf,
    /// The iOS Simulator reference whose SF Symbol metrics feed `metrics.txt`.
    reference: PathBuf,
    metrics: PathBuf,
}

impl Paths {
    fn new(root: &Path) -> Self {
        Self {
            mapping: root.join("crates/symbols/mapping.txt"),
            assets: root.join("assets/symbols"),
            out: root.join("crates/symbols/data/symbols.bin"),
            report: root.join("docs/symbols.md"),
            reference: root.join("fixtures/conformance/iphone-16-pro.json"),
            metrics: root.join("crates/symbols/data/metrics.txt"),
        }
    }
}

/// Entry point. Returns `false` on failure (after printing why).
#[allow(clippy::print_stderr, clippy::print_stdout)]
pub(crate) fn run(root: &Path, args: &[&str]) -> bool {
    let paths = Paths::new(root);
    let result = match args {
        [] => generate(&paths, false),
        ["--check"] => generate(&paths, true),
        ["--import", ph, lu] => {
            import(&paths, Path::new(ph), Path::new(lu)).and_then(|()| generate(&paths, false))
        }
        _ => Err(
            "usage: cargo xtask symbols [--check | --import <phosphor-pkg> <lucide-pkg>]"
                .to_owned(),
        ),
    };
    match result {
        Ok(summary) => {
            println!("{summary}");
            true
        }
        Err(e) => {
            eprintln!("xtask symbols: {e}");
            false
        }
    }
}

/// Where a variant of an icon lives under a Phosphor or Lucide root.
fn icon_file(root: &Path, set: Set, icon: &str, variant: Variant) -> PathBuf {
    // `airplane@90` is `airplane`, turned.
    let icon = icon.split('@').next().unwrap_or(icon);
    match (set, variant) {
        (Set::Phosphor, Variant::Regular) => root.join("regular").join(format!("{icon}.svg")),
        (Set::Phosphor, Variant::Bold) => root.join("bold").join(format!("{icon}-bold.svg")),
        (Set::Phosphor, Variant::Fill) => root.join("fill").join(format!("{icon}-fill.svg")),
        (Set::Lucide, _) => root.join(format!("{icon}.svg")),
    }
}

/// The table: explicit entries plus derived names whose Phosphor files exist under `ph_root`.
fn entries(text: &str, ph_root: &Path) -> Result<Vec<Entry>, String> {
    let mut explicit: BTreeMap<String, Entry> = BTreeMap::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        let (name, set, icon, fill) = match parts.as_slice() {
            [n, s, icon] => (*n, *s, *icon, false),
            [n, s, icon, "fill"] => (*n, *s, *icon, true),
            _ => return Err(format!("mapping.txt:{}: malformed line `{line}`", i + 1)),
        };
        let set = match set {
            "ph" => Set::Phosphor,
            "lu" => Set::Lucide,
            other => return Err(format!("mapping.txt:{}: unknown set `{other}`", i + 1)),
        };
        if fill && set == Set::Lucide {
            return Err(format!("mapping.txt:{}: Lucide has no fill weight", i + 1));
        }
        let e = Entry {
            name: name.to_owned(),
            set,
            icon: icon.to_owned(),
            fill,
            derived: false,
        };
        if explicit.insert(name.to_owned(), e).is_some() {
            return Err(format!("mapping.txt:{}: duplicate name `{name}`", i + 1));
        }
    }
    let exists = |icon: &str| icon_file(ph_root, Set::Phosphor, icon, Variant::Regular).is_file();
    let mut all = explicit.clone();
    let add = |all: &mut BTreeMap<String, Entry>, name: String, icon: String, fill: bool| {
        all.entry(name.clone()).or_insert(Entry {
            name,
            set: Set::Phosphor,
            icon,
            fill,
            derived: true,
        });
    };
    for e in explicit.values() {
        if e.set != Set::Phosphor || e.fill {
            continue;
        }
        let suffixed = [".circle", ".square", ".slash"]
            .iter()
            .any(|s| e.name.ends_with(s));
        let mut outlines = vec![(e.name.clone(), e.icon.clone())];
        for (suffix, icon_suffix) in [
            (".circle", "-circle"),
            (".square", "-square"),
            (".slash", "-slash"),
        ] {
            let icon = format!("{}{icon_suffix}", e.icon);
            let name = format!("{}{suffix}", e.name);
            if !suffixed && exists(&icon) && !explicit.contains_key(&name) {
                add(&mut all, name.clone(), icon.clone(), false);
                outlines.push((name, icon));
            }
        }
        for (name, icon) in outlines {
            let fill_name = format!("{name}.fill");
            if !explicit.contains_key(&fill_name) {
                add(&mut all, fill_name, icon, true);
            }
        }
    }
    Ok(all.into_values().collect())
}

/// The glyph variants an entry needs: `(regular, bold)`.
fn variants(e: &Entry) -> (Variant, Variant) {
    if e.fill {
        (Variant::Fill, Variant::Fill)
    } else {
        (Variant::Regular, Variant::Bold)
    }
}

/// Copies the SVG files the table needs from the npm packages into `assets/symbols/`.
fn import(paths: &Paths, ph_pkg: &Path, lu_pkg: &Path) -> Result<(), String> {
    let text = fs::read_to_string(&paths.mapping).map_err(|e| format!("mapping.txt: {e}"))?;
    let ph_src = ph_pkg.join("assets");
    let lu_src = lu_pkg.join("icons");
    let table = entries(&text, &ph_src)?;
    let ph_dst = paths.assets.join("phosphor");
    let lu_dst = paths.assets.join("lucide");
    let _ = fs::remove_dir_all(&ph_dst);
    let _ = fs::remove_dir_all(&lu_dst);
    let mut needed: BTreeSet<(Set, String, Variant)> = BTreeSet::new();
    for e in &table {
        let (r, b) = variants(e);
        needed.insert((e.set, e.icon.clone(), r));
        needed.insert((e.set, e.icon.clone(), b));
    }
    for (set, icon, variant) in &needed {
        let (src_root, dst_root) = match set {
            Set::Phosphor => (&ph_src, &ph_dst),
            Set::Lucide => (&lu_src, &lu_dst),
        };
        let src = icon_file(src_root, *set, icon, *variant);
        let dst = icon_file(dst_root, *set, icon, *variant);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", src.display()))?;
    }
    for (pkg, dst) in [(ph_pkg, &ph_dst), (lu_pkg, &lu_dst)] {
        fs::copy(pkg.join("LICENSE"), dst.join("LICENSE"))
            .map_err(|e| format!("{}: {e}", pkg.display()))?;
    }
    Ok(())
}

/// Builds the data and the report; writes them, or compares them with the committed files.
fn generate(paths: &Paths, check: bool) -> Result<String, String> {
    let text = fs::read_to_string(&paths.mapping).map_err(|e| format!("mapping.txt: {e}"))?;
    let ph_root = paths.assets.join("phosphor");
    let lu_root = paths.assets.join("lucide");
    let table = entries(&text, &ph_root)?;
    let mut glyph_ids: BTreeMap<(Set, String, Variant), u16> = BTreeMap::new();
    let mut glyphs: Vec<Vec<u8>> = Vec::new();
    let mut rows: Vec<(String, u16, u16, Set)> = Vec::new();
    for e in &table {
        let (rv, bv) = variants(e);
        let mut ids = [0u16; 2];
        for (slot, v) in ids.iter_mut().zip([rv, bv]) {
            let key = (e.set, e.icon.clone(), v);
            if let Some(&id) = glyph_ids.get(&key) {
                *slot = id;
                continue;
            }
            let root = match e.set {
                Set::Phosphor => &ph_root,
                Set::Lucide => &lu_root,
            };
            let file = icon_file(root, e.set, &e.icon, v);
            let svg = fs::read_to_string(&file).map_err(|err| {
                format!(
                    "{} (for `{}`): {err}; run `cargo xtask symbols --import …`",
                    file.display(),
                    e.name
                )
            })?;
            let mut path =
                compile_svg(&svg, e.set, v).map_err(|err| format!("{}: {err}", file.display()))?;
            if let Some((_, turn)) = e.icon.split_once('@') {
                let turn: f64 = turn
                    .parse()
                    .map_err(|_| format!("`{}`: not an angle in degrees", e.icon))?;
                let center = Point::new(0.5, 0.5);
                path.apply_affine(kurbo::Affine::rotate_about(turn.to_radians(), center));
            }
            let id = u16::try_from(glyphs.len()).map_err(|_| "too many glyphs".to_owned())?;
            glyphs.push(encode(&path));
            glyph_ids.insert(key, id);
            *slot = id;
        }
        rows.push((e.name.clone(), ids[0], ids[1], e.set));
    }
    let data = pack(&glyphs, &rows)?;
    let report = report(&table, data.len());
    let summary = format!(
        "{} names ({} explicit, {} derived), {} glyphs, {} bytes",
        table.len(),
        table.iter().filter(|e| !e.derived).count(),
        table.iter().filter(|e| e.derived).count(),
        glyphs.len(),
        data.len()
    );
    let metrics = metrics_text(&paths.reference)?;
    if check {
        let old = fs::read(&paths.out).map_err(|e| format!("{}: {e}", paths.out.display()))?;
        if !same_data(&old, &data) {
            return Err(format!(
                "{} is stale; run `cargo xtask symbols`",
                paths.out.display()
            ));
        }
        let old_report = fs::read_to_string(&paths.report).unwrap_or_default();
        if old_report.replace("\r\n", "\n") != report {
            return Err(format!(
                "{} is stale; run `cargo xtask symbols`",
                paths.report.display()
            ));
        }
        let old_metrics = fs::read_to_string(&paths.metrics).unwrap_or_default();
        if old_metrics.replace("\r\n", "\n") != metrics {
            return Err(format!(
                "{} is stale; run `cargo xtask symbols`",
                paths.metrics.display()
            ));
        }
        return Ok(format!("up to date: {summary}"));
    }
    if let Some(parent) = paths.out.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    fs::write(&paths.out, &data).map_err(|e| format!("{}: {e}", paths.out.display()))?;
    fs::write(&paths.report, report).map_err(|e| format!("{}: {e}", paths.report.display()))?;
    fs::write(&paths.metrics, metrics).map_err(|e| format!("{}: {e}", paths.metrics.display()))?;
    Ok(summary)
}

/// The weights and scales the harness measures, in the order `metrics.txt` lists them.
const WEIGHT_NAMES: [&str; 5] = ["ultraLight", "regular", "semibold", "bold", "black"];
const SCALE_NAMES: [&str; 3] = ["small", "medium", "large"];

/// `crates/symbols/data/metrics.txt` from the SF Symbol table of an iOS Simulator reference
/// (ADR-0019): `s <name> <width> <height> <baseline>` per measured name at the regular weight
/// and medium scale, and `v <weight> <scale> <width factor> <height factor>` per configuration,
/// all in ten-thousandths (sizes of the point size). Only numbers measured by the harness are
/// written: no artwork. A reference without symbols gives a table without rows.
fn metrics_text(reference: &Path) -> Result<String, String> {
    use swiftpeek_conformance::reference::{SymbolMetric, parse};
    let mut out = String::from(
        "# SF Symbol layout metrics measured in the iOS Simulator by the conformance harness\n\
         # (numbers only, no artwork; ADR-0019). Generated by `cargo xtask symbols` from\n\
         # fixtures/conformance/iphone-16-pro.json: do not edit.\n\
         # s <name> <width> <height> <baseline>: regular weight, medium scale;\n\
         # v <weight> <scale> <width factor> <height factor>; values in 1/10000 of the point size.\n",
    );
    let text = match fs::read_to_string(reference) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(format!("{}: {e}", reference.display())),
    };
    let r = parse(&text).map_err(|e| format!("{}: {e}", reference.display()))?;
    let Some(t) = r.symbols.filter(|t| t.point_size > 0.0) else {
        return Ok(out);
    };
    let unit = |v: f32| -> i64 {
        // Bounded: sizes are a few hundred points at most.
        #[allow(clippy::cast_possible_truncation)]
        let q = (f64::from(v) / f64::from(t.point_size) * 10_000.0).round() as i64;
        q
    };
    let size = |m: &SymbolMetric| m.swiftui.filter(|s| s.0 > 0.0 && s.1 > 0.0);
    // Factors: the mean ratio of each configuration to the regular / medium one of the same
    // name, over the names measured in every configuration.
    let mut groups: BTreeMap<(usize, usize), (f64, f64, u32)> = BTreeMap::new();
    let weight_rank = |w: &str| WEIGHT_NAMES.iter().position(|x| *x == w);
    let scale_rank = |s: &str| SCALE_NAMES.iter().position(|x| *x == s);
    for v in &t.variants {
        let base = t
            .variants
            .iter()
            .find(|b| b.name == v.name && b.weight == "regular" && b.scale == "medium");
        let (Some(b), Some(s), Some(w), Some(sc)) = (
            base.and_then(size),
            size(v),
            weight_rank(&v.weight),
            scale_rank(&v.scale),
        ) else {
            continue;
        };
        let g = groups.entry((w, sc)).or_insert((0.0, 0.0, 0));
        g.0 += f64::from(s.0) / f64::from(b.0);
        g.1 += f64::from(s.1) / f64::from(b.1);
        g.2 += 1;
    }
    for ((w, sc), (fw, fh, n)) in &groups {
        let q = |f: f64| -> i64 {
            #[allow(clippy::cast_possible_truncation)]
            let q = (f / f64::from(*n) * 10_000.0).round() as i64;
            q
        };
        let (Some(weight), Some(scale)) = (WEIGHT_NAMES.get(*w), SCALE_NAMES.get(*sc)) else {
            continue;
        };
        let _ = writeln!(out, "v {weight} {scale} {} {}", q(*fw), q(*fh));
    }
    let mut rows: Vec<&SymbolMetric> = t.entries.iter().filter(|m| size(m).is_some()).collect();
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    rows.dedup_by(|a, b| a.name == b.name);
    for m in rows {
        let Some((w, h)) = size(m) else { continue };
        let _ = writeln!(
            out,
            "s {} {} {} {}",
            m.name,
            unit(w),
            unit(h),
            unit(m.baseline)
        );
    }
    Ok(out)
}

/// Equal data, allowing one quantum of difference per coordinate (kurbo's stroker and arc
/// conversion use libm, whose last bit may differ between platforms).
fn same_data(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    // Header and tables must match exactly; coordinates are compared as i16 with tolerance.
    let Some(ops_start) = ops_offset(a) else {
        return false;
    };
    if a.get(..ops_start) != b.get(..ops_start) {
        return false;
    }
    let (Some(ra), Some(rb)) = (a.get(ops_start..), b.get(ops_start..)) else {
        return false;
    };
    let mut i = 0;
    while i < ra.len() {
        let (Some(&op_a), Some(&op_b)) = (ra.get(i), rb.get(i)) else {
            return false;
        };
        if op_a != op_b {
            return false;
        }
        i += 1;
        let n = match op_a {
            0 | 1 => 2,
            2 => 4,
            3 => 6,
            _ => 0,
        };
        for _ in 0..n {
            let (Some(&[a0, a1]), Some(&[b0, b1])) = (ra.get(i..i + 2), rb.get(i..i + 2)) else {
                return false;
            };
            let va = i16::from_le_bytes([a0, a1]);
            let vb = i16::from_le_bytes([b0, b1]);
            if (i32::from(va) - i32::from(vb)).abs() > 1 {
                return false;
            }
            i += 2;
        }
    }
    true
}

/// Start of the ops section of a packed file.
fn ops_offset(d: &[u8]) -> Option<usize> {
    let g = usize::from(u16::from_le_bytes([*d.get(6)?, *d.get(7)?]));
    let n = usize::from(u16::from_le_bytes([*d.get(8)?, *d.get(9)?]));
    let mut at = 10 + g * 8;
    for _ in 0..n {
        let len = usize::from(*d.get(at)?);
        at += 1 + len + 5;
    }
    Some(at)
}

/// Layout of `symbols.bin` (little endian):
/// `"SPSY" u16 version u16 glyphs u16 names`, then `glyphs × (u32 offset, u32 length)` into the
/// ops section, then `names × (u8 len, name, u16 regular, u16 bold, u8 set)` sorted by name,
/// then the ops: `u8 op` (0 move, 1 line, 2 quad, 3 cubic, 4 close) followed by its points as
/// `i16` pairs in units of 1/4096 of the icon box (y down).
fn pack(glyphs: &[Vec<u8>], rows: &[(String, u16, u16, Set)]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    out.extend_from_slice(b"SPSY");
    out.extend_from_slice(&VERSION.to_le_bytes());
    let g = u16::try_from(glyphs.len()).map_err(|_| "too many glyphs")?;
    let n = u16::try_from(rows.len()).map_err(|_| "too many names")?;
    out.extend_from_slice(&g.to_le_bytes());
    out.extend_from_slice(&n.to_le_bytes());
    let mut offset = 0u32;
    for gl in glyphs {
        let len = u32::try_from(gl.len()).map_err(|_| "glyph too large")?;
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        offset += len;
    }
    let mut sorted: Vec<&(String, u16, u16, Set)> = rows.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, r, b, set) in sorted {
        let len = u8::try_from(name.len()).map_err(|_| format!("name too long: {name}"))?;
        out.push(len);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&r.to_le_bytes());
        out.extend_from_slice(&b.to_le_bytes());
        out.push(set.tag());
    }
    for gl in glyphs {
        out.extend_from_slice(gl);
    }
    Ok(out)
}

fn q(v: f64) -> [u8; 2] {
    #[allow(clippy::cast_possible_truncation)]
    let i = (v * QUANT)
        .round()
        .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16;
    i.to_le_bytes()
}

fn encode(path: &BezPath) -> Vec<u8> {
    let mut out = Vec::new();
    let pt = |out: &mut Vec<u8>, p: Point| {
        out.extend_from_slice(&q(p.x));
        out.extend_from_slice(&q(p.y));
    };
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                out.push(0);
                pt(&mut out, p);
            }
            PathEl::LineTo(p) => {
                out.push(1);
                pt(&mut out, p);
            }
            PathEl::QuadTo(a, p) => {
                out.push(2);
                pt(&mut out, a);
                pt(&mut out, p);
            }
            PathEl::CurveTo(a, b, p) => {
                out.push(3);
                pt(&mut out, a);
                pt(&mut out, b);
                pt(&mut out, p);
            }
            PathEl::ClosePath => out.push(4),
        }
    }
    out
}

/// A parsed SVG element: tag name and attributes.
struct Element {
    tag: String,
    attrs: BTreeMap<String, String>,
}

impl Element {
    fn num(&self, key: &str) -> f64 {
        self.attrs
            .get(key)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .unwrap_or(0.0)
    }
}

/// The drawable elements of a (simple, machine-written) SVG file.
fn elements(svg: &str) -> Vec<Element> {
    let mut out = Vec::new();
    let mut rest = svg;
    while let Some(start) = rest.find('<') {
        rest = &rest[start + 1..];
        let Some(end) = rest.find('>') else { break };
        let tag_text = &rest[..end];
        rest = &rest[end + 1..];
        if tag_text.starts_with('/') || tag_text.starts_with('!') || tag_text.starts_with('?') {
            continue;
        }
        let tag_text = tag_text.trim_end_matches('/');
        let name_end = tag_text
            .find(|c: char| c.is_whitespace())
            .unwrap_or(tag_text.len());
        let tag = tag_text[..name_end].to_owned();
        let mut attrs = BTreeMap::new();
        let mut a = &tag_text[name_end..];
        while let Some(eq) = a.find('=') {
            let key = a[..eq].trim().to_owned();
            let after = a[eq + 1..].trim_start();
            let Some(quote) = after.chars().next() else {
                break;
            };
            let Some(close) = after[1..].find(quote) else {
                break;
            };
            attrs.insert(key, after[1..=close].to_owned());
            a = &after[close + 2..];
        }
        out.push(Element { tag, attrs });
    }
    out
}

/// The outline of one element (`None` for non-drawing elements).
fn element_path(e: &Element) -> Result<Option<BezPath>, String> {
    let tolerance = 0.01;
    let p = match e.tag.as_str() {
        "path" => {
            let d = e.attrs.get("d").map_or("", String::as_str);
            BezPath::from_svg(d).map_err(|err| format!("bad path data: {err:?}"))?
        }
        "circle" => Circle::new((e.num("cx"), e.num("cy")), e.num("r")).to_path(tolerance),
        "ellipse" => Ellipse::new((e.num("cx"), e.num("cy")), (e.num("rx"), e.num("ry")), 0.0)
            .to_path(tolerance),
        "rect" => {
            let r = Rect::new(
                e.num("x"),
                e.num("y"),
                e.num("x") + e.num("width"),
                e.num("y") + e.num("height"),
            );
            let rx = e.num("rx").max(e.num("ry"));
            if rx > 0.0 {
                RoundedRect::from_rect(r, rx).to_path(tolerance)
            } else {
                r.to_path(tolerance)
            }
        }
        "line" => {
            let mut b = BezPath::new();
            b.move_to((e.num("x1"), e.num("y1")));
            b.line_to((e.num("x2"), e.num("y2")));
            b
        }
        "polyline" | "polygon" => {
            let nums: Vec<f64> = e
                .attrs
                .get("points")
                .map_or("", String::as_str)
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter_map(|s| s.parse().ok())
                .collect();
            let mut b = BezPath::new();
            for (i, &[x, y]) in nums.as_chunks::<2>().0.iter().enumerate() {
                if i == 0 {
                    b.move_to((x, y));
                } else {
                    b.line_to((x, y));
                }
            }
            if e.tag == "polygon" {
                b.close_path();
            }
            b
        }
        _ => return Ok(None),
    };
    Ok(Some(p))
}

/// The subpaths of a path.
fn subpaths(p: &BezPath) -> Vec<BezPath> {
    let mut out: Vec<BezPath> = Vec::new();
    for el in p.elements() {
        if matches!(el, PathEl::MoveTo(_)) || out.is_empty() {
            out.push(BezPath::new());
        }
        if let Some(last) = out.last_mut() {
            last.push(*el);
        }
    }
    out
}

/// Expands a stroked subpath into outlines with a consistent winding (positive outer loops,
/// negative holes), so that the union of all strokes fills correctly with the non-zero rule.
fn stroke_subpath(sub: &BezPath, width: f64) -> BezPath {
    let style = Stroke::new(width)
        .with_caps(Cap::Round)
        .with_join(Join::Round);
    let outline = kurbo::stroke(sub.iter(), &style, &StrokeOpts::default(), 0.005);
    let loops = subpaths(&outline);
    let mut out = BezPath::new();
    let biggest = loops.iter().map(|l| l.area().abs()).fold(0.0f64, f64::max);
    for l in loops {
        let a = l.area();
        let outer = loops_is_outer(a.abs(), biggest);
        let l = if (a < 0.0) == outer {
            l.reverse_subpaths()
        } else {
            l
        };
        out.extend(l);
    }
    out
}

/// With two loops (a closed subpath's stroke), the smaller is the hole; a single loop is outer.
fn loops_is_outer(area: f64, biggest: f64) -> bool {
    area >= biggest * 0.999
}

/// Compiles one SVG glyph to a path in unit coordinates of its box (0…1, y down).
fn compile_svg(svg: &str, set: Set, variant: Variant) -> Result<BezPath, String> {
    let els = elements(svg);
    let view = els
        .iter()
        .find(|e| e.tag == "svg")
        .and_then(|e| e.attrs.get("viewBox"))
        .map(|v| {
            v.split_whitespace()
                .filter_map(|s| s.parse::<f64>().ok())
                .collect::<Vec<_>>()
        })
        .and_then(|v| v.get(2).copied())
        .filter(|s| *s > 0.0)
        .ok_or("missing viewBox")?;
    let mut out = BezPath::new();
    for e in &els {
        let Some(path) = element_path(e)? else {
            continue;
        };
        match set {
            Set::Phosphor => {
                if e.attrs.get("fill").is_some_and(|f| f == "none") {
                    continue;
                }
                out.extend(path);
            }
            Set::Lucide => {
                let width = match variant {
                    Variant::Bold => LUCIDE_BOLD,
                    _ => LUCIDE_REGULAR,
                };
                if e.attrs.get("fill").is_some_and(|f| f == "currentColor") {
                    for sub in subpaths(&path) {
                        let sub = if sub.area() < 0.0 {
                            sub.reverse_subpaths()
                        } else {
                            sub
                        };
                        out.extend(sub);
                    }
                }
                for sub in subpaths(&path) {
                    out.extend(stroke_subpath(&sub, width));
                }
            }
        }
    }
    let scale = kurbo::Affine::scale(1.0 / view);
    out.apply_affine(scale);
    Ok(out)
}

/// `docs/symbols.md`.
fn report(table: &[Entry], bytes: usize) -> String {
    let mut s = String::new();
    let explicit = table.iter().filter(|e| !e.derived).count();
    let phosphor = table.iter().filter(|e| e.set == Set::Phosphor).count();
    let lucide = table.iter().filter(|e| e.set == Set::Lucide).count();
    let _ = writeln!(s, "# SF Symbols coverage\n");
    let _ = writeln!(
        s,
        "Generated by `cargo xtask symbols` from `crates/symbols/mapping.txt` (do not edit).\n"
    );
    let _ = writeln!(
        s,
        "SwiftPeek never ships Apple's SF Symbols: each name below is drawn with a glyph from \
         [Phosphor](https://phosphoricons.com) 2.1.1 (MIT) or [Lucide](https://lucide.dev) \
         1.91.0 (ISC). Unmapped names fall back to the closest mapped prefix \
         (`symbol.approximated`) or a neutral glyph (`symbol.unmapped`).\n"
    );
    let _ = writeln!(
        s,
        "- **{} names** ({explicit} explicit, {} derived `.fill` / `.circle` / `.square` / \
         `.slash` variants)",
        table.len(),
        table.len() - explicit
    );
    let _ = writeln!(s, "- {phosphor} drawn with Phosphor, {lucide} with Lucide");
    let _ = writeln!(s, "- embedded data: {bytes} bytes\n");
    let _ = writeln!(s, "| SF Symbol | Glyph | Set |");
    let _ = writeln!(s, "|---|---|---|");
    for e in table {
        let weight = if e.fill { " (fill)" } else { "" };
        let derived = if e.derived { " *(derived)*" } else { "" };
        let _ = writeln!(
            s,
            "| `{}` | `{}`{weight}{derived} | {} |",
            e.name,
            e.icon,
            e.set.name()
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The committed `symbols.bin` and `docs/symbols.md` match `mapping.txt` and the vendored
    /// SVGs (run `cargo xtask symbols` after editing the mapping).
    #[test]
    fn committed_symbol_data_is_up_to_date() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let summary = generate(&Paths::new(&root), true);
        assert!(summary.is_ok(), "{summary:?}");
    }

    #[test]
    fn parses_svg_elements() {
        let els = elements(
            r#"<svg viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="10"/><path d="M1 2L3 4"/></svg>"#,
        );
        assert_eq!(els.len(), 3);
        assert_eq!(els[1].tag, "circle");
        assert!((els[1].num("r") - 10.0).abs() < 1e-9);
        assert_eq!(els[2].attrs.get("d").map(String::as_str), Some("M1 2L3 4"));
    }

    #[test]
    fn compiles_and_encodes_a_glyph() {
        let svg =
            r#"<svg viewBox="0 0 256 256" fill="currentColor"><path d="M0,0H256V256Z"/></svg>"#;
        let p = compile_svg(svg, Set::Phosphor, Variant::Regular).map_err(|e| e.to_string());
        let p = p.unwrap_or_default();
        let bytes = encode(&p);
        // move, line, line, close: 1 + 4, 1 + 4, 1 + 4, 1.
        assert_eq!(bytes.len(), 16);
        assert_eq!(bytes.last(), Some(&4));
    }

    #[test]
    fn lucide_strokes_become_positive_outlines() {
        let svg =
            r#"<svg viewBox="0 0 24 24"><path d="M4 12h16"/><circle cx="12" cy="12" r="6"/></svg>"#;
        let p = compile_svg(svg, Set::Lucide, Variant::Regular).unwrap_or_default();
        let loops = subpaths(&p);
        assert!(loops.len() >= 3, "{}", loops.len());
        let positive = loops.iter().filter(|l| l.area() > 0.0).count();
        assert!(positive >= 2);
    }

    #[test]
    fn derives_variants_only_when_files_exist() {
        let dir = std::env::temp_dir().join("swiftpeek-xtask-symbols-test");
        let _ = fs::remove_dir_all(&dir);
        let regular = dir.join("regular");
        fs::create_dir_all(&regular).ok();
        fs::write(regular.join("x.svg"), "").ok();
        fs::write(regular.join("x-circle.svg"), "").ok();
        let t = entries("xmark ph x\nxmark.square ph x\n", &dir).unwrap_or_default();
        let names: Vec<&str> = t.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "xmark",
                "xmark.circle",
                "xmark.circle.fill",
                "xmark.fill",
                "xmark.square",
                "xmark.square.fill"
            ]
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
