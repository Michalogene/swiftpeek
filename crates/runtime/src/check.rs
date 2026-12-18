//! Invariants of the rendering pipeline for fuzzing (`cargo xtask fuzz --target render`).

use swiftpeek_index::ProjectIndex;
use swiftpeek_interp::check::fuzz_config;

use crate::{Assets, RenderOptions, Scheme, Session};

/// Most previews of one input that are rendered.
const MAX_PREVIEWS: usize = 2;

/// Renders each preview of `source` (as `main.swift`, iPhone SE, no chrome) and checks the
/// invariants: frames are finite and non-negative, the image has the device size, the node and
/// frame counts match; with `twice`, a second session gives the same pixels and UI tree, and the
/// same interaction (taps, typing, keys, back, drag, fling, virtual time) on both sessions never
/// panics and gives the same pixels. `Err` describes the first violation.
///
/// Call it on a large stack ([`swiftpeek_interp::on_large_stack`]).
pub fn check_render(source: &str, twice: bool) -> Result<(), String> {
    let mut index = ProjectIndex::new("in-memory");
    index.set_file("main.swift", source);
    let count = index.previews_in("main.swift").count().min(MAX_PREVIEWS);
    for n in 0..count {
        // Previews alternate the scheme; every third one is laid out at an accessibility
        // size, every fourth one in landscape, every fifth one right to left in Arabic and
        // every other one with the iOS 26 (Liquid Glass) theme.
        let options = RenderOptions {
            device: if n % 4 == 3 {
                swiftpeek_devices::IPHONE_SE_3.oriented(swiftpeek_devices::Orientation::Landscape)
            } else {
                &swiftpeek_devices::IPHONE_SE_3
            },
            scheme: if n % 2 == 0 {
                Scheme::Light
            } else {
                Scheme::Dark
            },
            chrome: false,
            dynamic_type: if n % 3 == 2 {
                crate::DynamicTypeSize::Accessibility3
            } else {
                crate::DynamicTypeSize::Large
            },
            locale: if n % 5 == 4 {
                crate::locale::by_id("ar").unwrap_or(&crate::locale::EN_US)
            } else {
                &crate::locale::EN_US
            },
            right_to_left: n % 5 == 4,
            ios: Some(if n % 2 == 1 { 26 } else { 18 }),
        };
        let open = || {
            Session::open_with(
                &index,
                "main.swift",
                n,
                options,
                Assets::empty(),
                fuzz_config(),
            )
        };
        let Some(mut session) = open() else {
            return Err(format!("preview {n} was listed but could not be opened"));
        };
        let r = session.render();
        if r.frames.len() != r.tree.nodes.len() {
            return Err(format!(
                "preview {n}: {} frames for {} nodes",
                r.frames.len(),
                r.tree.nodes.len()
            ));
        }
        if let Some(f) = r.frames.iter().find(|f| {
            !(f.x.is_finite()
                && f.y.is_finite()
                && f.width >= 0.0
                && f.height >= 0.0
                && f.width.is_finite()
                && f.height.is_finite())
        }) {
            return Err(format!("preview {n}: invalid frame {f:?}"));
        }
        if (r.frame.width, r.frame.height) != (750, 1334) {
            return Err(format!(
                "preview {n}: image is {}×{}",
                r.frame.width, r.frame.height
            ));
        }
        if twice {
            let Some(mut again) = open() else {
                return Err(format!("preview {n} could not be opened twice"));
            };
            let b = again.render();
            if b.frame != r.frame || b.ui_tree_json(&options) != r.ui_tree_json(&options) {
                return Err(format!("preview {n}: two renders differ"));
            }
            // The same interaction (taps, typing, back, drag, fling, time) on both sessions
            // never panics and gives the same pixels.
            let tappable: Vec<String> = r
                .tree
                .nodes
                .iter()
                .filter(|n| n.tappable)
                .map(|n| n.id.clone())
                .take(8)
                .collect();
            let mid = swiftpeek_layout::Point::new(187.0, 400.0);
            let mut last = Vec::new();
            for s in [&mut session, &mut again] {
                for id in &tappable {
                    let _ = s.tap(id);
                    let _ = s.type_text(None, "fuzz é\n", false, false);
                    let _ = s.key(crate::Key::Backspace);
                    let _ = s.render();
                }
                let _ = s.tap_at(mid);
                let _ = s.drag(mid, swiftpeek_layout::Point::new(187.0, 200.0));
                let _ = s.fling(mid, 0.0, 2000.0);
                s.advance(500.0);
                let _ = s.key(crate::Key::Return);
                let _ = s.navigate_back();
                s.settle();
                last.push(s.render().frame);
            }
            if last.first() != last.get(1) {
                return Err(format!(
                    "preview {n}: the same interaction gave different pixels"
                ));
            }
        }
    }
    Ok(())
}

/// What a resource input of [`check_assets`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetInput {
    /// An SVG image set file.
    Svg,
    /// A PDF image set file.
    Pdf,
    /// A PNG image set file.
    Png,
    /// A JPEG image set file (Stage 14b).
    Jpeg,
    /// The `Contents.json` of an image set (next to a valid SVG and PNG).
    ImageSet,
    /// The `Contents.json` of a color set.
    ColorSet,
    /// A font file of the project.
    Font,
}

impl AssetInput {
    /// Every kind.
    pub const ALL: [Self; 7] = [
        Self::Svg,
        Self::Pdf,
        Self::Png,
        Self::Jpeg,
        Self::ImageSet,
        Self::ColorSet,
        Self::Font,
    ];

    /// The kind of a seed file: by extension, and `Contents.json` by the set it is in.
    #[must_use]
    pub fn of(path: &std::path::Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        let parent = path
            .parent()
            .and_then(|p| p.extension())
            .and_then(|e| e.to_str())
            .unwrap_or("");
        let name = path.file_name()?.to_str()?;
        Some(match ext.as_str() {
            "svg" => Self::Svg,
            "pdf" => Self::Pdf,
            "png" => Self::Png,
            "jpg" | "jpeg" => Self::Jpeg,
            "ttf" | "otf" | "ttc" => Self::Font,
            "json" if parent == "colorset" || name.ends_with(".colorset.json") => Self::ColorSet,
            "json" if parent == "imageset" || name.ends_with(".imageset.json") => Self::ImageSet,
            _ => return None,
        })
    }

    /// The extension of a saved input of this kind.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Svg => "svg",
            Self::Pdf => "pdf",
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::ImageSet => "imageset.json",
            Self::ColorSet => "colorset.json",
            Self::Font => "ttf",
        }
    }
}

const SVG_SEED: &[u8] =
    br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="5" fill="#f00"/></svg>"##;

/// Writes `bytes` as a resource of kind `kind` in a one-catalog project under `dir` (emptied
/// first), scans it and renders a preview that draws it at its own size and stretched, its
/// colors and the project's fonts, on iPhone SE in light then dark. Checks: no panic, finite
/// frames, the image size; with `twice`, a second scan and render give the same pixels.
///
/// Call it on a large stack ([`swiftpeek_interp::on_large_stack`]).
///
/// # Errors
/// The first violated invariant, or an I/O error preparing `dir`.
pub fn check_assets(
    dir: &std::path::Path,
    kind: AssetInput,
    bytes: &[u8],
    twice: bool,
) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(dir);
    let set = dir.join("Assets.xcassets/Pic.imageset");
    let colors = dir.join("Assets.xcassets/Tint.colorset");
    let fonts = dir.join("Fonts");
    for d in [&set, &colors, &fonts] {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let write = |path: std::path::PathBuf, data: &[u8]| {
        std::fs::write(&path, data).map_err(|e| format!("{}: {e}", path.display()))
    };
    let contents = |file: &str| {
        format!(
            r#"{{"images":[{{"filename":"{file}","idiom":"universal"}},{{"filename":"b.png","idiom":"universal","appearances":[{{"appearance":"luminosity","value":"dark"}}]}}],"properties":{{"template-rendering-intent":"template"}}}}"#
        )
    };
    let png = swiftpeek_render::encode_png(&swiftpeek_render::Frame {
        width: 2,
        height: 2,
        rgba: vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 128,
        ],
    })
    .map_err(|e| e.to_string())?;
    write(set.join("b.png"), &png)?;
    write(
        colors.join("Contents.json"),
        br#"{"colors":[{"color":{"components":{"red":"0.2","green":"0.4","blue":"0.6","alpha":"1"}},"idiom":"universal"}]}"#,
    )?;
    match kind {
        AssetInput::Svg => {
            write(set.join("a.svg"), bytes)?;
            write(set.join("Contents.json"), contents("a.svg").as_bytes())?;
        }
        AssetInput::Pdf => {
            write(set.join("a.pdf"), bytes)?;
            write(set.join("Contents.json"), contents("a.pdf").as_bytes())?;
        }
        AssetInput::Png => {
            write(set.join("a.png"), bytes)?;
            write(set.join("Contents.json"), contents("a.png").as_bytes())?;
        }
        AssetInput::Jpeg => {
            write(set.join("a.jpg"), bytes)?;
            write(set.join("Contents.json"), contents("a.jpg").as_bytes())?;
        }
        AssetInput::ImageSet => {
            write(set.join("a.svg"), SVG_SEED)?;
            write(set.join("a.png"), &png)?;
            write(set.join("Contents.json"), bytes)?;
        }
        AssetInput::ColorSet => write(colors.join("Contents.json"), bytes)?,
        AssetInput::Font => write(fonts.join("F.ttf"), bytes)?,
    }

    let render = |scheme: Scheme| -> Result<swiftpeek_render::Frame, String> {
        let assets = Assets::scan(dir);
        // The first face by its PostScript name and by its family, kept to safe characters.
        let safe = |s: &str| -> String {
            s.chars()
                .filter(|c| c.is_ascii_alphanumeric() || " -_".contains(*c))
                .take(64)
                .collect()
        };
        let table = assets.fonts();
        let (ps, family) = table
            .faces()
            .first()
            .map(|f| (safe(&f.postscript), safe(&f.family)))
            .unwrap_or_default();
        let source = format!(
            r#"import SwiftUI
#Preview {{
    VStack {{
        Image("Pic")
        Image("Pic").resizable().frame(width: 120, height: 40)
        Image(.pic).renderingMode(.original).foregroundStyle(Color.tint)
        Text("Ag é 42").font(.custom("{ps}", size: 17)).foregroundStyle(Color("Tint"))
        Text("Ag").font(.custom("{family}", size: 30, relativeTo: .title)).bold()
        Color(.tint).frame(height: 4)
    }}
}}
"#
        );
        let mut index = ProjectIndex::new(dir);
        index.set_file("main.swift", &source);
        let options = RenderOptions {
            device: &swiftpeek_devices::IPHONE_SE_3,
            scheme,
            chrome: false,
            ..RenderOptions::default()
        };
        let Some(mut session) =
            Session::open_with(&index, "main.swift", 0, options, assets, fuzz_config())
        else {
            return Err("the preview could not be opened".to_owned());
        };
        let r = session.render();
        if let Some(f) = r.frames.iter().find(|f| {
            !(f.x.is_finite()
                && f.y.is_finite()
                && f.width.is_finite()
                && f.height.is_finite()
                && f.width >= 0.0
                && f.height >= 0.0)
        }) {
            return Err(format!("{scheme:?}: invalid frame {f:?}"));
        }
        if (r.frame.width, r.frame.height) != (750, 1334) {
            return Err(format!(
                "{scheme:?}: image is {}×{}",
                r.frame.width, r.frame.height
            ));
        }
        Ok(r.frame)
    };
    for scheme in [Scheme::Light, Scheme::Dark] {
        let a = render(scheme)?;
        if twice && render(scheme)? != a {
            return Err(format!("{scheme:?}: two renders differ"));
        }
    }
    Ok(())
}
