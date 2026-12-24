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
    assert!((127..=128).contains(&inside[0]), "{inside:?}");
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

fn black_square(x: f32, y: f32, side: f32) -> Item {
    Item::Fill {
        shape: Shape::Rect(Rect::new(x, y, side, side)),
        paint: Paint::Solid(Color::BLACK),
    }
}

#[test]
fn transforms_turn_what_follows_until_their_pop() {
    // A bar along the top edge of a 10 pt square, turned a quarter about its centre.
    let turn = Affine::rotate(0.25).about(Point::new(15.0, 10.0));
    let l = list(vec![
        Item::PushTransform(turn),
        Item::Fill {
            shape: Shape::Rect(Rect::new(10.0, 5.0, 10.0, 2.0)),
            paint: Paint::Solid(Color::BLACK),
        },
        Item::Pop,
        black_square(30.0, 5.0, 4.0),
    ]);
    let f = rasterize(&l, 2.0);
    assert_eq!(px(&f, 37, 20), [0, 0, 0, 255]);
    assert_eq!(px(&f, 24, 11), [255; 4]);
    // The next command is not turned.
    assert_eq!(px(&f, 64, 14), [0, 0, 0, 255]);
}

#[test]
fn a_blur_spreads_and_a_mask_cuts() {
    let blurred = rasterize(
        &list(vec![
            Item::PushEffect(Effect::Blur(2.0)),
            black_square(15.0, 5.0, 10.0),
            Item::Pop,
        ]),
        2.0,
    );
    let edge = px(&blurred, 30, 20)[0];
    assert!((110..=145).contains(&edge), "{edge}");
    assert!(px(&blurred, 27, 20)[0] < 250);
    assert_eq!(px(&blurred, 5, 20), [255; 4]);
    let masked = rasterize(
        &list(vec![
            Item::PushEffect(Effect::Mask(vec![Item::Fill {
                shape: Shape::Rect(Rect::new(0.0, 0.0, 20.0, 20.0)),
                paint: Paint::Solid(Color::rgba(1.0, 0.0, 0.0, 0.5)),
            }])),
            black_square(15.0, 5.0, 10.0),
            Item::Pop,
        ]),
        2.0,
    );
    assert_eq!(px(&masked, 45, 20), [255; 4]);
    let half = px(&masked, 35, 20)[0];
    assert!((127..=128).contains(&half), "{half}");
}

#[test]
fn blends_and_colors_apply_to_the_group() {
    let gray = Paint::Solid(Color::rgba(0.5, 0.5, 0.5, 1.0));
    let full = Shape::Rect(Rect::new(0.0, 0.0, 40.0, 20.0));
    let f = rasterize(
        &list(vec![
            Item::Fill {
                shape: full.clone(),
                paint: red(),
            },
            Item::PushBlend(Blend::Multiply),
            Item::Fill {
                shape: full.clone(),
                paint: gray.clone(),
            },
            Item::Pop,
        ]),
        1.0,
    );
    let [r, g, b, _] = px(&f, 5, 5);
    assert!((127..=128).contains(&r) && g == 0 && b == 0, "{r} {g} {b}");
    let f = rasterize(
        &list(vec![
            Item::PushEffect(Effect::Colors(ColorMatrix::invert())),
            Item::Fill {
                shape: full,
                paint: red(),
            },
            Item::Pop,
        ]),
        1.0,
    );
    assert_eq!(px(&f, 5, 5), [0, 255, 255, 255]);
}

#[test]
fn a_sweep_gradient_turns_clockwise_from_its_start() {
    let f = rasterize(
        &list(vec![Item::Fill {
            shape: Shape::Rect(Rect::new(0.0, 0.0, 40.0, 20.0)),
            paint: Paint::Sweep {
                center: Point::new(20.0, 10.0),
                start: 0.25,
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
        }]),
        1.0,
    );
    // From the bottom: left is a quarter, top half, right three quarters.
    let at = |x, y| px(&f, x, y)[0];
    assert!((55..=75).contains(&at(1, 10)), "{}", at(1, 10));
    assert!((115..=140).contains(&at(20, 0)), "{}", at(20, 0));
    assert!((180..=200).contains(&at(38, 9)), "{}", at(38, 9));
}

#[test]
fn hostile_groups_do_not_panic() {
    let nan = f32::NAN;
    let mut items = Vec::new();
    for _ in 0..200 {
        items.push(Item::PushEffect(Effect::Blur(1e9)));
        items.push(Item::PushTransform(Affine::new(
            nan, 1e30, -1e30, 0.0, nan, 1e30,
        )));
    }
    items.push(black_square(1e30, nan, 1e30));
    items.push(black_square(-1e6, -1e6, 3e6));
    items.push(Item::Pop);
    items.push(Item::PushEffect(Effect::Mask(Vec::new())));
    let f = rasterize(&list(items), 3.0);
    assert_eq!((f.width, f.height), (120, 60));
}

/// Halves of black and red under a material that covers the middle of them.
fn backdrop(opacity: f32) -> Frame {
    let half = |x: f32, paint: Paint| Item::Fill {
        shape: Shape::Rect(Rect::new(x, 0.0, 20.0, 20.0)),
        paint,
    };
    rasterize(
        &list(vec![
            half(0.0, Paint::Solid(Color::rgba(0.0, 0.0, 0.0, 1.0))),
            half(20.0, red()),
            Item::Fill {
                shape: Shape::Rect(Rect::new(10.0, 0.0, 20.0, 20.0)),
                paint: Paint::Backdrop {
                    blur: 2.0,
                    saturation: 1.0,
                    tint: Color::rgba(1.0, 1.0, 1.0, 0.5),
                    opacity,
                },
            },
        ]),
        2.0,
    )
}

#[test]
fn a_backdrop_blurs_and_tints_what_is_under_it() {
    let f = backdrop(1.0);
    // Outside: untouched, with a sharp edge between frames.
    assert_eq!(px(&f, 10, 20), [0, 0, 0, 255]);
    assert_eq!(px(&f, 70, 20), [255, 0, 0, 255]);
    // Inside: the edge at x = 20 pt is spread, and half white covers it.
    let reds: Vec<u8> = [24, 37, 40, 43, 56]
        .iter()
        .map(|&x| px(&f, x, 20)[0])
        .collect();
    assert!(reds.windows(2).all(|w| w[0] < w[1]), "{reds:?}");
    for x in [24, 40, 56] {
        let [_, g, b, a] = px(&f, x, 20);
        assert!(
            (127..=128).contains(&g) && g == b && a == 255,
            "{g} {b} {a}"
        );
    }
    // Deterministic, and without effect when transparent.
    assert_eq!(f, backdrop(1.0));
    let clear = backdrop(0.0);
    assert_eq!(px(&clear, 38, 20), [0, 0, 0, 255]);
    assert_eq!(px(&clear, 42, 20), [255, 0, 0, 255]);
}

#[test]
fn many_backdrops_stay_bounded() {
    // Each one would redraw all the previous ones: past the budget they are flat tints.
    let one = Item::Fill {
        shape: Shape::Rect(Rect::new(0.0, 0.0, 40.0, 20.0)),
        paint: Paint::Backdrop {
            blur: 1.0e9,
            saturation: f32::NAN,
            tint: Color::rgba(0.0, 0.0, 1.0, 0.1),
            opacity: 1.0,
        },
    };
    let f = rasterize(&list(vec![one; 400]), 1.0);
    assert!(px(&f, 20, 10)[2] > 200);
}

#[test]
fn a_shadow_is_the_blurred_opacity_of_its_group() {
    let shadow = Effect::Shadow {
        color: Color::rgba(0.0, 0.0, 1.0, 1.0),
        blur: 2.0,
        x: 10.0,
        y: 0.0,
    };
    let f = rasterize(
        &list(vec![
            Item::PushEffect(shadow),
            black_square(5.0, 5.0, 10.0),
            Item::Pop,
        ]),
        2.0,
    );
    // Moved by 10 points, in its own color; the group itself is not drawn.
    assert_eq!(px(&f, 40, 20), [0, 0, 255, 255]);
    assert_eq!(px(&f, 16, 20), [255; 4]);
    let edge = px(&f, 50, 20)[0];
    assert!((90..=165).contains(&edge), "{edge}");
}

#[test]
fn contrast_follows_what_is_under_the_group() {
    let over = |under: Color| {
        let area = Rect::new(10.0, 5.0, 10.0, 10.0);
        let f = rasterize(
            &list(vec![
                Item::Fill {
                    shape: Shape::Rect(Rect::new(0.0, 0.0, 30.0, 20.0)),
                    paint: Paint::Solid(under),
                },
                Item::PushEffect(Effect::Contrast {
                    area,
                    light: Color::WHITE,
                }),
                black_square(10.0, 5.0, 10.0),
                Item::Pop,
            ]),
            2.0,
        );
        px(&f, 30, 20)[0]
    };
    // The teal and the light blue iOS 18.6 puts white and black text on.
    assert_eq!(over(Color::rgba(0.23, 0.70, 0.78, 1.0)), 255);
    assert_eq!(over(Color::rgba(0.45, 0.80, 0.98, 1.0)), 0);
    assert_eq!(over(Color::BLACK), 255);
    assert_eq!(over(Color::WHITE), 0);
}

#[test]
fn continuous_corners_ease_only_where_there_is_room() {
    // Where the outline leaves the top edge, from the top left corner.
    let leaves = |radii: [f32; 4], height: f32| {
        let outline = uneven_outline(Rect::new(0.0, 0.0, 200.0, height), radii, true);
        let points = outline.iter().filter_map(|e| match *e {
            PathEl::MoveTo(p) | PathEl::LineTo(p) | PathEl::CurveTo(_, _, p) => Some(p),
            _ => None,
        });
        points
            .filter(|p| p.y.abs() < 0.01 && p.x < 100.0)
            .map(|p| p.x)
            .fold(f32::MAX, f32::min)
    };
    // 1.528 times the radius with room, and that side keeps it when the other has none.
    assert!((leaves([20.0; 4], 200.0) - 30.57).abs() < 0.1);
    assert!((leaves([20.0; 4], 40.0) - 30.57).abs() < 0.1);
    // Each corner has its own radius; a corner without one is sharp.
    assert!((leaves([10.0, 40.0, 0.0, 0.0], 200.0) - 15.29).abs() < 0.1);
    assert!(leaves([0.0, 40.0, 0.0, 0.0], 200.0) < 0.01);
}

/// The last pixel of a side that ends between two pixels has the color of the drawing, not a mix
/// with the background: around a screen at 125 %, that mix was a light line.
#[test]
fn a_side_that_ends_between_two_pixels_keeps_the_color_of_the_drawing() {
    let mut l = list(vec![Item::Fill {
        shape: Shape::Rect(Rect::new(0.0, 0.0, 10.0, 6.0)),
        paint: red(),
    }]);
    l.size = Size::new(10.0, 6.0);
    let f = rasterize(&l, 1.25);
    assert_eq!((f.width, f.height), (13, 8));
    assert!(
        f.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [255, 0, 0, 255])
    );
    // Whole pixels are left as they are drawn.
    let mut half = l.clone();
    half.items = vec![Item::Fill {
        shape: Shape::Rect(Rect::new(0.0, 0.0, 9.0, 6.0)),
        paint: red(),
    }];
    let f = rasterize(&half, 1.0);
    assert_eq!(px(&f, 9, 0), [255, 255, 255, 255]);
    assert_eq!(px(&f, 8, 5), [255, 0, 0, 255]);
}
