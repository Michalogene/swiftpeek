#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::float_cmp
)]

use super::*;

fn fills(image: &VectorImage) -> Vec<(&[PathEl], &Paint, bool)> {
    image
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Fill {
                path,
                paint,
                even_odd,
            } => Some((path.as_slice(), paint, *even_odd)),
            _ => None,
        })
        .collect()
}

fn solid(p: &Paint) -> Color {
    match p {
        Paint::Solid(c) => *c,
        other => panic!("{other:?}"),
    }
}

fn first_point(path: &[PathEl]) -> Point {
    match path.first() {
        Some(PathEl::MoveTo(p)) => *p,
        other => panic!("{other:?}"),
    }
}

#[test]
fn svg_size_comes_from_width_height_or_view_box() {
    let a = parse_svg(br#"<svg width="24" height="12"/>"#).unwrap();
    assert_eq!((a.width, a.height), (24.0, 12.0));
    let b = parse_svg(br#"<svg viewBox="0 0 48 24"/>"#).unwrap();
    assert_eq!((b.width, b.height), (48.0, 24.0));
    let c = parse_svg(br#"<svg width="96" viewBox="0 0 48 24"/>"#).unwrap();
    assert_eq!((c.width, c.height), (96.0, 48.0));
    let d = parse_svg(br#"<svg width="100%" height="100%" viewBox="0 0 10 20"/>"#).unwrap();
    assert_eq!((d.width, d.height), (10.0, 20.0));
    assert_eq!(parse_svg(b"<svg/>"), Err(VectorError::NoSize));
    assert_eq!(parse_svg(b"<html/>"), Err(VectorError::NotRecognized));
    assert_eq!(parse_svg(b""), Err(VectorError::NotRecognized));
}

#[test]
fn svg_shapes_are_mapped_through_the_view_box() {
    let img = parse_svg(
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 10 10">
            <rect x="1" y="2" width="3" height="4" fill="#FF0000"/>
            <circle cx="5" cy="5" r="2" fill="blue" fill-opacity="0.5"/>
        </svg>"##,
    )
    .unwrap();
    let f = fills(&img);
    assert_eq!(f.len(), 2);
    assert_eq!(first_point(f[0].0), Point::new(2.0, 4.0));
    assert_eq!(solid(f[0].1), Color::rgb8(255, 0, 0, 1.0));
    let blue = solid(f[1].1);
    assert_eq!((blue.b, blue.a), (1.0, 0.5));
    // The circle starts at its rightmost point: (5 + 2) × 2.
    assert_eq!(first_point(f[1].0), Point::new(14.0, 10.0));
}

#[test]
fn svg_path_data_handles_every_command() {
    let img = parse_svg(
        br#"<svg width="100" height="100">
            <path d="M10,10 L20 10 H30 V20 h-5 v5 l-5-5 C 1 2 3 4 5 6 S 7 8 9 10 Q 1 1 2 2 T 3 3
                     A 5 5 0 0 1 20 20 a5,5 0 1,0 10,0 Z m 1 1 l 2 2 z" fill-rule="evenodd"/>
            <path d="M0 0l.5.5.5-.5"/>
            <path d="M0 0 A1 1 0 1110 10"/>
        </svg>"#,
    )
    .unwrap();
    let f = fills(&img);
    assert_eq!(f.len(), 3);
    assert!(f[0].2, "even-odd");
    assert!(f[0].0.len() > 15, "{:?}", f[0].0);
    assert!(f[0].0.iter().filter(|e| **e == PathEl::Close).count() == 2);
    // `.5.5` is two numbers; the packed arc flags `11` are two flags.
    assert_eq!(f[1].0.len(), 3);
    assert!(f[2].0.len() >= 2);
}

#[test]
fn svg_styles_cascade_from_attributes_rules_and_style() {
    let img = parse_svg(
        br##"<svg width="10" height="10">
            <style>.a { fill: #00FF00 } rect.b{fill:#0000FF} #c{fill:red} g .d {fill: black}</style>
            <g fill="#123456">
                <rect width="1" height="1"/>
                <rect class="a" width="1" height="1" fill="white"/>
                <rect class="a b" width="1" height="1"/>
                <rect id="c" class="a" width="1" height="1" style="fill: rgb(255, 128, 0)"/>
                <rect class="d" width="1" height="1"/>
                <rect width="1" height="1" fill="none" stroke="black" stroke-width="2"/>
            </g>
        </svg>"##,
    )
    .unwrap();
    let f = fills(&img);
    assert_eq!(f.len(), 5);
    assert_eq!(solid(f[0].1), Color::rgb8(0x12, 0x34, 0x56, 1.0));
    assert_eq!(solid(f[1].1), Color::rgb8(0, 255, 0, 1.0));
    assert_eq!(solid(f[2].1), Color::rgb8(0, 0, 255, 1.0));
    assert_eq!(solid(f[3].1), Color::rgb8(255, 128, 0, 1.0));
    // Descendant selectors are not modelled: the inherited fill.
    assert_eq!(solid(f[4].1), Color::rgb8(0x12, 0x34, 0x56, 1.0));
    let strokes: Vec<f32> = img
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Stroke { width, .. } => Some(*width),
            _ => None,
        })
        .collect();
    assert_eq!(strokes, vec![2.0]);
}

#[test]
fn svg_transforms_use_and_group_opacity() {
    let img = parse_svg(
        br##"<svg width="100" height="100">
            <defs><rect id="r" width="10" height="10"/></defs>
            <symbol id="s" viewBox="0 0 1 1"><rect width="5" height="5"/></symbol>
            <g transform="translate(10 20) scale(2)" opacity="0.5">
                <use href="#r" x="1" y="1"/>
                <use xlink:href="#s"/>
            </g>
            <rect transform="rotate(90 50 50)" x="50" y="50" width="10" height="1"/>
            <g display="none"><rect width="9" height="9"/></g>
            <text>Hi</text>
        </svg>"##,
    )
    .unwrap();
    assert_eq!(img.items.first(), Some(&Item::PushOpacity(0.5)));
    let f = fills(&img);
    assert_eq!(f.len(), 3);
    assert_eq!(first_point(f[0].0), Point::new(12.0, 22.0));
    assert_eq!(first_point(f[1].0), Point::new(10.0, 20.0));
    let p = first_point(f[2].0);
    assert!(
        (p.x - 50.0).abs() < 1e-4 && (p.y - 50.0).abs() < 1e-4,
        "{p:?}"
    );
    let PathEl::LineTo(q) = f[2].0[1] else {
        panic!()
    };
    // Rotated a quarter turn clockwise: the 10 pt side now points down.
    assert!(
        (q.x - 50.0).abs() < 1e-4 && (q.y - 60.0).abs() < 1e-4,
        "{q:?}"
    );
    assert_eq!(img.notes, vec!["text".to_owned()]);
}

#[test]
fn svg_gradients_resolve_units_stops_and_references() {
    let img = parse_svg(
        br##"<svg width="100" height="100">
            <linearGradient id="base"><stop offset="0" stop-color="#000"/><stop offset="100%" style="stop-color:#fff;stop-opacity:.5"/></linearGradient>
            <linearGradient id="g" href="#base" x1="0" y1="0" x2="0" y2="1"/>
            <radialGradient id="u" gradientUnits="userSpaceOnUse" cx="50" cy="50" r="20">
                <stop offset="0" stop-color="red"/><stop offset="1" stop-color="blue"/>
            </radialGradient>
            <rect x="10" y="10" width="20" height="40" fill="url(#g)"/>
            <rect width="100" height="100" fill="url('#u')"/>
            <rect width="1" height="1" fill="url(#missing) green"/>
        </svg>"##,
    )
    .unwrap();
    let f = fills(&img);
    match f[0].1 {
        Paint::Linear { start, end, stops } => {
            assert_eq!(*start, Point::new(10.0, 10.0));
            assert_eq!(*end, Point::new(10.0, 50.0));
            assert_eq!(stops.len(), 2);
            assert_eq!(stops[1].color, Color::rgba(1.0, 1.0, 1.0, 0.5));
        }
        other => panic!("{other:?}"),
    }
    match f[1].1 {
        Paint::Radial {
            center, end_radius, ..
        } => {
            assert_eq!(*center, Point::new(50.0, 50.0));
            assert_eq!(*end_radius, 20.0);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(solid(f[2].1), Color::rgb8(0, 128, 0, 1.0));
}

#[test]
fn svg_reports_what_it_does_not_draw() {
    let img = parse_svg(
        br#"<svg width="10" height="10"><g clip-path="url(#c)"><rect width="1" height="1"/></g>
            <image href="a.png"/><rect width="1" height="1" stroke="red" stroke-dasharray="2 2"/></svg>"#,
    )
    .unwrap();
    assert_eq!(
        img.notes,
        vec!["clipping paths", "dashed strokes", "embedded images"]
    );
}

/// A one-page PDF around `content` (uncompressed).
fn pdf(content: &str, extra: &str) -> Vec<u8> {
    format!(
        "%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n\
         2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 40 20] >> endobj\n\
         3 0 obj << /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /ExtGState << /G1 5 0 R >> {extra} >> >> endobj\n\
         4 0 obj << /Length {} >>\nstream\n{content}\nendstream\nendobj\n\
         5 0 obj << /Type /ExtGState /ca 0.5 >> endobj\n\
         trailer << /Root 1 0 R >>\n%%EOF\n",
        content.len()
    )
    .into_bytes()
}

#[test]
fn pdf_paths_are_flipped_into_image_space() {
    let img = parse_pdf(&pdf(
        "1 0 0 rg 0 0 10 10 re f q /G1 gs 0 0 1 RG 2 w 20 0 m 30 10 l S Q 0.5 g 0 0 m 1 1 l 2 2 2 2 2 2 c h f*",
        "",
    ))
    .unwrap();
    assert_eq!((img.width, img.height), (40.0, 20.0));
    let f = fills(&img);
    assert_eq!(f.len(), 2);
    // The rectangle at the bottom left of the page is at the bottom left of the image.
    assert_eq!(first_point(f[0].0), Point::new(0.0, 20.0));
    assert_eq!(solid(f[0].1), Color::rgba(1.0, 0.0, 0.0, 1.0));
    assert!(f[1].2);
    assert_eq!(solid(f[1].1), Color::rgba(0.5, 0.5, 0.5, 1.0));
    let stroke = img
        .items
        .iter()
        .find_map(|i| match i {
            Item::Stroke { paint, width, path } => Some((paint, *width, path)),
            _ => None,
        })
        .unwrap();
    // `ca` is the fill opacity; the stroke keeps `CA` (1).
    assert_eq!(solid(stroke.0), Color::rgba(0.0, 0.0, 1.0, 1.0));
    assert_eq!(stroke.1, 2.0);
    assert_eq!(first_point(stroke.2), Point::new(20.0, 20.0));
}

#[test]
fn pdf_transforms_forms_and_opacity() {
    let mut bytes = pdf(
        "q 2 0 0 2 0 0 cm /Fm1 Do Q /G1 gs 0 0 1 1 re f BT /F1 12 Tf (Hi) Tj ET",
        "/XObject << /Fm1 6 0 R >>",
    );
    // Append the form XObject.
    let tail = bytes.split_off(bytes.len() - "trailer << /Root 1 0 R >>\n%%EOF\n".len());
    bytes.extend_from_slice(
        b"6 0 obj << /Type /XObject /Subtype /Form /BBox [0 0 5 5] /Matrix [1 0 0 1 3 0] /Length 13 >>\nstream\n0 0 1 1 re f\nendstream\nendobj\n",
    );
    bytes.extend_from_slice(&tail);
    let img = parse_pdf(&bytes).unwrap();
    let f = fills(&img);
    assert_eq!(f.len(), 2);
    // (0, 0) of the form → (3, 0) → (6, 0) on the page → (6, 20) in the image.
    assert_eq!(first_point(f[0].0), Point::new(6.0, 20.0));
    assert_eq!(solid(f[1].1).a, 0.5);
    assert_eq!(img.notes, vec!["text".to_owned()]);
}

#[test]
fn pdf_reads_compressed_object_streams() {
    let content = fdeflate::compress_to_vec(b"0 1 0 rg 0 0 4 4 re f");
    let objects =
        b"1 0 2 47 << /Type /Catalog /Pages 2 0 R >>    << /Type /Pages /Kids [3 0 R] /Count 1 >>";
    let first = objects.iter().position(|c| *c == b'<').unwrap();
    let packed = fdeflate::compress_to_vec(objects);
    let mut pdf = b"%PDF-1.5\n".to_vec();
    pdf.extend_from_slice(
        format!(
            "5 0 obj << /Type /ObjStm /N 2 /First {first} /Filter /FlateDecode /Length {} >>\nstream\n",
            packed.len()
        )
        .as_bytes(),
    );
    pdf.extend_from_slice(&packed);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");
    pdf.extend_from_slice(
        b"3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 8 8] /Contents 4 0 R >> endobj\n",
    );
    // A wrong /Length: the reader falls back to `endstream`.
    pdf.extend_from_slice(b"4 0 obj << /Filter [/FlateDecode] /Length 9999 >>\nstream\n");
    pdf.extend_from_slice(&content);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");
    pdf.extend_from_slice(
        b"6 0 obj << /Type /XRef /Root 1 0 R >>\nstream\n\nendstream\nendobj\n%%EOF",
    );
    let img = parse_pdf(&pdf).unwrap();
    assert_eq!((img.width, img.height), (8.0, 8.0));
    let f = fills(&img);
    assert_eq!(f.len(), 1);
    assert_eq!(solid(f[0].1), Color::rgba(0.0, 1.0, 0.0, 1.0));
}

#[test]
fn damaged_input_never_panics() {
    let base = pdf("1 0 0 rg 0 0 10 10 re f", "");
    let svg = br##"<svg width="10" height="10"><path d="M0 0 C1 2 3 4 5 6 A5 5 0 1 1 9 9z"/><linearGradient id="g"><stop/></linearGradient><rect fill="url(#g)" width="1" height="1"/></svg>"##.to_vec();
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for input in [&base, &svg] {
        for len in 0..input.len() {
            let _ = parse_pdf(&input[..len]);
            let _ = parse_svg(&input[..len]);
        }
        for _ in 0..2000 {
            let mut m = input.clone();
            for _ in 0..1 + next() % 8 {
                let i = usize::try_from(next() % m.len() as u64).unwrap();
                m[i] = u8::try_from(next() % 256).unwrap();
            }
            let _ = parse_pdf(&m);
            let _ = parse_svg(&m);
        }
    }
    assert_eq!(parse_pdf(b"not a pdf"), Err(VectorError::NotRecognized));
    assert_eq!(
        parse_pdf(&vec![b'x'; MAX_FILE_BYTES + 1]),
        Err(VectorError::TooLarge)
    );
}

#[test]
fn deep_nesting_is_bounded() {
    let mut s = String::from(r#"<svg width="1" height="1">"#);
    for _ in 0..10_000 {
        s.push_str("<g>");
    }
    s.push_str(r#"<rect width="1" height="1"/></svg>"#);
    let _ = parse_svg(s.as_bytes()).unwrap();
    let mut p = String::from("%PDF-1.4\n1 0 obj ");
    for _ in 0..10_000 {
        p.push_str("[<<");
    }
    let _ = parse_pdf(p.as_bytes());
}
