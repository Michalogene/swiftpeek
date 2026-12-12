//! Rasterizer tests: pixels of simple shapes, determinism, PNG round trip, hostile lists.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;

fn list(items: Vec<Item>) -> DisplayList {
    DisplayList {
        size: Size::new(40.0, 20.0),
        background: Color::WHITE,
        items,
    }
}

fn px(f: &Frame, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * f.width + x) * 4) as usize;
    [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2], f.rgba[i + 3]]
}

fn red() -> Paint {
    Paint::Solid(Color::rgba(1.0, 0.0, 0.0, 1.0))
}

#[test]
fn fills_a_rect_at_the_device_scale() {
    let l = list(vec![Item::Fill {
        shape: Shape::Rect(Rect::new(10.0, 5.0, 10.0, 10.0)),
        paint: red(),
    }]);
    let f = rasterize(&l, 3.0);
    assert_eq!((f.width, f.height), (120, 60));
    assert_eq!(px(&f, 45, 30), [255, 0, 0, 255]);
    assert_eq!(px(&f, 25, 30), [255, 255, 255, 255]);
    assert_eq!(px(&f, 95, 30), [255, 255, 255, 255]);
}

#[test]
fn rounded_corners_and_ellipses_leave_the_corner_empty() {
    for shape in [
        Shape::RoundedRect {
            rect: Rect::new(0.0, 0.0, 20.0, 20.0),
            radius: 8.0,
            continuous: true,
        },
        Shape::RoundedRect {
            rect: Rect::new(0.0, 0.0, 20.0, 20.0),
            radius: 8.0,
            continuous: false,
        },
        Shape::Ellipse(Rect::new(0.0, 0.0, 20.0, 20.0)),
    ] {
        let f = rasterize(
            &list(vec![Item::Fill {
                shape,
                paint: red(),
            }]),
            2.0,
        );
        assert_eq!(px(&f, 1, 1), [255, 255, 255, 255]);
        assert_eq!(px(&f, 20, 20), [255, 0, 0, 255]);
    }
}

#[test]
fn opacity_and_clip_groups() {
    let l = list(vec![
        Item::PushOpacity(0.5),
        Item::PushClip(Shape::Rect(Rect::new(0.0, 0.0, 20.0, 20.0))),
        Item::Fill {
            shape: Shape::Rect(Rect::new(0.0, 0.0, 40.0, 20.0)),
            paint: Paint::Solid(Color::BLACK),
        },
        Item::Pop,
        Item::Pop,
    ]);
    let f = rasterize(&l, 1.0);
    let inside = px(&f, 5, 5);
    assert!((126..=129).contains(&inside[0]), "{inside:?}");
    assert_eq!(px(&f, 30, 5), [255, 255, 255, 255]);
}

#[test]
fn gradients_interpolate() {
    let l = list(vec![Item::Fill {
        shape: Shape::Rect(Rect::new(0.0, 0.0, 40.0, 20.0)),
        paint: Paint::Linear {
            start: Point::new(0.0, 0.0),
            end: Point::new(40.0, 0.0),
            stops: vec![
                Stop {
                    offset: 0.0,
                    color: Color::BLACK,
                },
                Stop {
                    offset: 1.0,
                    color: Color::WHITE,
                },
            ],
        },
    }]);
    let f = rasterize(&l, 1.0);
    assert!(px(&f, 1, 10)[0] < 20);
    assert!(px(&f, 38, 10)[0] > 235);
    let mid = px(&f, 20, 10)[0];
    assert!((100..160).contains(&mid), "{mid}");
}

#[test]
fn rendering_and_png_are_deterministic_and_round_trip() {
    let l = list(vec![
        Item::Shadow {
            rect: Rect::new(5.0, 5.0, 20.0, 8.0),
            radius: 4.0,
            blur: 6.0,
            color: Color::rgba(0.0, 0.0, 0.0, 0.3),
        },
        Item::Stroke {
            shape: Shape::Ellipse(Rect::new(2.0, 2.0, 16.0, 16.0)),
            paint: red(),
            width: 1.5,
        },
    ]);
    let a = rasterize(&l, 3.0);
    let b = rasterize(&l, 3.0);
    assert!(diff(&a, &b).is_identical());
    let png_a = encode_png(&a).unwrap();
    assert_eq!(png_a, encode_png(&b).unwrap());
    let back: Frame = decode_png(&png_a).unwrap().into();
    assert!(diff(&a, &back).is_identical());
}

#[test]
fn images_are_scaled_into_their_rect() {
    let image = Arc::new(Image {
        width: 2,
        height: 1,
        rgba: vec![0, 0, 255, 255, 0, 255, 0, 255],
    });
    let l = list(vec![Item::Image {
        rect: Rect::new(0.0, 0.0, 40.0, 20.0),
        image,
    }]);
    let f = rasterize(&l, 1.0);
    let left = px(&f, 4, 10);
    let right = px(&f, 36, 10);
    assert!(left[2] > 200 && left[1] < 60, "{left:?}");
    assert!(right[1] > 200 && right[2] < 60, "{right:?}");
}

#[test]
fn hostile_lists_are_total() {
    let nan = f32::NAN;
    let mut items = vec![
        Item::Fill {
            shape: Shape::Rect(Rect::new(nan, nan, nan, nan)),
            paint: red(),
        },
        Item::Fill {
            shape: Shape::RoundedRect {
                rect: Rect::new(0.0, 0.0, f32::INFINITY, 4.0),
                radius: nan,
                continuous: true,
            },
            paint: Paint::Radial {
                center: Point::new(nan, 0.0),
                start_radius: -1.0,
                end_radius: nan,
                stops: vec![],
            },
        },
        Item::Fill {
            shape: Shape::Path(vec![PathEl::LineTo(Point::new(1.0, 1.0)), PathEl::Close]),
            paint: red(),
        },
        Item::Stroke {
            shape: Shape::Rect(Rect::new(0.0, 0.0, 4.0, 4.0)),
            paint: red(),
            width: f32::INFINITY,
        },
        Item::Image {
            rect: Rect::new(0.0, 0.0, 4.0, 4.0),
            image: Arc::new(Image {
                width: 3,
                height: 3,
                rgba: vec![1, 2, 3],
            }),
        },
        Item::Pop,
        Item::PushOpacity(nan),
    ];
    for _ in 0..200 {
        items.push(Item::PushClip(Shape::Rect(Rect::new(0.0, 0.0, 30.0, 30.0))));
    }
    let l = DisplayList {
        size: Size::new(nan, f32::INFINITY),
        background: Color::rgba(nan, 2.0, -1.0, 1.0),
        items,
    };
    let f = rasterize(&l, nan);
    assert_eq!(f.rgba.len(), (f.width * f.height * 4) as usize);
    assert!(decode_png(b"not a png").is_err());
}
