//! `cargo xtask icon [--check]`: the PNG copies of `assets/icon/swiftpeek.svg`, drawn with
//! SwiftPeek's own SVG reader and rasterizer (so: the same bytes on every machine).
//!
//! The VS Code Marketplace refuses SVG icons, and a plugin can only show a file of its own folder:
//! both get a committed PNG, and a unit test fails when one no longer matches the drawing.

use std::path::Path;

use swiftpeek_render::{Color, DisplayList, Item, Shape, encode_png_compact, rasterize};

const SOURCE: &str = "assets/icon/swiftpeek.svg";

/// The committed copies, 256 × 256 pixels like the source.
const COPIES: &[&str] = &["editors/vscode/icon.png", "plugins/swiftpeek/icon.png"];

/// Writes the copies, or (with `check`) reports those that differ from the drawing.
pub(crate) fn run(root: &Path, check: bool) -> Result<String, String> {
    let svg = std::fs::read(root.join(SOURCE)).map_err(|e| format!("{SOURCE}: {e}"))?;
    let png = draw(&svg)?;
    let mut stale = Vec::new();
    for path in COPIES {
        let file = root.join(path);
        if std::fs::read(&file).is_ok_and(|old| old == png) {
            continue;
        }
        stale.push(*path);
        if !check {
            std::fs::write(&file, &png).map_err(|e| format!("{path}: {e}"))?;
        }
    }
    match (stale.is_empty(), check) {
        (true, _) => Ok(format!("{} icons up to date", COPIES.len())),
        (false, false) => Ok(format!("wrote {}", stale.join(", "))),
        (false, true) => Err(format!(
            "{} stale; run `cargo xtask icon`",
            stale.join(", ")
        )),
    }
}

fn draw(svg: &[u8]) -> Result<Vec<u8>, String> {
    let image = swiftpeek_vector::parse_svg(svg).map_err(|e| format!("{SOURCE}: {e:?}"))?;
    let mut list = DisplayList {
        background: Color::rgb8(0, 0, 0, 0.0),
        ..DisplayList::default()
    };
    list.size.width = image.width;
    list.size.height = image.height;
    for item in image.items {
        list.items.push(match item {
            swiftpeek_vector::Item::Fill {
                path,
                paint,
                even_odd: false,
            } => Item::Fill {
                shape: Shape::Path(path),
                paint,
            },
            other => return Err(format!("{SOURCE}: only filled shapes, found {other:?}")),
        });
    }
    encode_png_compact(&rasterize(&list, 1.0)).map_err(|e| format!("{SOURCE}: {}", e.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icons_match_the_drawing() {
        let root = crate::workspace_root();
        run(&root, true).unwrap();
        for path in COPIES {
            let png = std::fs::read(root.join(path)).unwrap();
            let image = swiftpeek_render::decode_png(&png).unwrap();
            assert_eq!((image.width, image.height), (256, 256), "{path}");
        }
    }
}
