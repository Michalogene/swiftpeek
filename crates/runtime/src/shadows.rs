//! `.shadow`: every shape, text and image drawn inside casts its own shadow, on whatever was
//! drawn before it (iOS 18.6 Simulator: a white card on a white panel under one `.shadow` has
//! a shadow on the panel). A group with a clip, an opacity or an effect of its own casts one.

use swiftpeek_layout::Rect;
use swiftpeek_render::{Color, Effect, Item, Paint, Shape};

/// A shadow to cast.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Shadow {
    pub(crate) color: Color,
    /// SwiftUI's radius: twice the standard deviation of the blur.
    pub(crate) radius: f32,
    pub(crate) x: f32,
    pub(crate) y: f32,
}

/// `items` with the shadow of each of them drawn before it.
pub(crate) fn cast(items: Vec<Item>, shadow: Shadow) -> Vec<Item> {
    if shadow.color.a.is_nan() || shadow.color.a <= 0.0 {
        return items;
    }
    let mut out = Vec::with_capacity(items.len() + 8);
    // What has no shadow of a simple form: one shadow for a run of them.
    let mut run: Vec<Item> = Vec::new();
    let mut items = items.into_iter();
    while let Some(item) = items.next() {
        if !opens(&item) {
            if let Some(simple) = simple(&item, shadow) {
                flush(&mut run, &mut out, shadow);
                out.push(simple);
                out.push(item);
            } else {
                run.push(item);
            }
            continue;
        }
        let clip = match &item {
            Item::PushClip(shape) => rounded(shape),
            _ => None,
        };
        let mut group = vec![item];
        let mut open = 1usize;
        while open > 0 {
            let Some(next) = items.next() else {
                group.extend(std::iter::repeat_n(Item::Pop, open));
                break;
            };
            if opens(&next) {
                open += 1;
            } else if matches!(next, Item::Pop) {
                open -= 1;
            }
            group.push(next);
        }
        // A clip that its content fills casts the shadow of its shape.
        match clip {
            Some((rect, radius)) if group.iter().skip(1).take(8).any(|i| covers(i, rect)) => {
                flush(&mut run, &mut out, shadow);
                out.push(of_rect(rect, radius, 1.0, shadow));
                out.append(&mut group);
            }
            _ => run.append(&mut group),
        }
    }
    flush(&mut run, &mut out, shadow);
    out
}

/// Ends a run: its shadow, then its commands.
fn flush(run: &mut Vec<Item>, out: &mut Vec<Item>, shadow: Shadow) {
    if run.iter().any(draws) {
        out.push(Item::PushEffect(Effect::Shadow {
            color: shadow.color,
            blur: shadow.radius,
            x: shadow.x,
            y: shadow.y,
        }));
        // Shadows cast none: nested `.shadow`s cost the sum of their contents, not a product.
        let mut inside = 0usize;
        for item in run.iter() {
            if inside > 0 {
                if opens(item) {
                    inside += 1;
                } else if matches!(item, Item::Pop) {
                    inside -= 1;
                }
            } else if matches!(item, Item::PushEffect(Effect::Shadow { .. })) {
                inside = 1;
            } else if !matches!(item, Item::Shadow { .. }) {
                out.push(item.clone());
            }
        }
        out.push(Item::Pop);
    }
    out.append(run);
}

fn opens(item: &Item) -> bool {
    matches!(
        item,
        Item::PushClip(_)
            | Item::PushOpacity(_)
            | Item::PushTransform(_)
            | Item::PushBlend(_)
            | Item::PushEffect(_)
    )
}

/// Whether a command can leave a pixel.
fn draws(item: &Item) -> bool {
    match item {
        Item::Fill { paint, .. } | Item::Stroke { paint, .. } | Item::Glyphs { paint, .. } => {
            !matches!(paint, Paint::Solid(c) if c.a <= 0.0)
        }
        Item::Image { .. } => true,
        _ => false,
    }
}

/// The opacity of a paint that is the same everywhere.
fn opacity(paint: &Paint) -> Option<f32> {
    match paint {
        Paint::Solid(c) => Some(c.a),
        Paint::Linear { stops, .. } | Paint::Radial { stops, .. } | Paint::Sweep { stops, .. } => {
            stops.iter().all(|s| s.color.a >= 1.0).then_some(1.0)
        }
        Paint::Backdrop { opacity, .. } => Some(*opacity),
    }
}

/// A rectangle with one corner radius, if `shape` is one.
fn rounded(shape: &Shape) -> Option<(Rect, f32)> {
    match shape {
        Shape::Rect(r) => Some((*r, 0.0)),
        Shape::RoundedRect { rect, radius, .. } => Some((*rect, *radius)),
        Shape::Ellipse(r) if (r.width - r.height).abs() < 0.01 => Some((*r, r.width / 2.0)),
        _ => None,
    }
}

fn of_rect(rect: Rect, radius: f32, opacity: f32, shadow: Shadow) -> Item {
    Item::Shadow {
        rect: rect.offset(shadow.x, shadow.y),
        radius,
        blur: shadow.radius,
        color: shadow.color.with_opacity(opacity),
    }
}

/// The shadow of a filled rounded rectangle, which needs no picture of it.
fn simple(item: &Item, shadow: Shadow) -> Option<Item> {
    let Item::Fill { shape, paint } = item else {
        return None;
    };
    let (rect, radius) = rounded(shape)?;
    let opacity = opacity(paint).filter(|o| *o > 0.0)?;
    Some(of_rect(rect, radius, opacity, shadow))
}

/// Whether a command fills `area` with an opaque paint.
fn covers(item: &Item, area: Rect) -> bool {
    let Item::Fill { shape, paint } = item else {
        return false;
    };
    let Some((r, radius)) = rounded(shape) else {
        return false;
    };
    radius <= 0.0
        && opacity(paint).is_some_and(|o| o >= 1.0)
        && r.x <= area.x + 0.5
        && r.y <= area.y + 0.5
        && r.max_x() >= area.max_x() - 0.5
        && r.max_y() >= area.max_y() - 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHADOW: Shadow = Shadow {
        color: Color::BLACK,
        radius: 4.0,
        x: 0.0,
        y: 2.0,
    };

    fn fill(rect: Rect, alpha: f32) -> Item {
        Item::Fill {
            shape: Shape::Rect(rect),
            paint: Paint::Solid(Color::rgba(1.0, 0.0, 0.0, alpha)),
        }
    }

    #[test]
    fn every_shape_casts_its_own_shadow() {
        let (outer, inner) = (
            Rect::new(0.0, 0.0, 100.0, 100.0),
            Rect::new(20.0, 20.0, 40.0, 40.0),
        );
        let out = cast(vec![fill(outer, 1.0), fill(inner, 0.5)], SHADOW);
        let [
            Item::Shadow { rect: a, .. },
            _,
            Item::Shadow { rect: b, color, .. },
            _,
        ] = &out[..]
        else {
            panic!("{out:?}");
        };
        assert_eq!((a.y, b.y), (2.0, 22.0));
        assert!((color.a - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_clipped_picture_casts_the_shadow_of_its_shape() {
        let r = Rect::new(0.0, 0.0, 100.0, 60.0);
        let clip = Item::PushClip(Shape::Ellipse(Rect::new(20.0, 0.0, 60.0, 60.0)));
        let out = cast(vec![clip.clone(), fill(r, 1.0), Item::Pop], SHADOW);
        assert!(matches!(&out[0], Item::Shadow { radius, .. } if (*radius - 30.0).abs() < 1e-6));
        // Not filled to its edges: the shadow of what shows.
        let small = fill(Rect::new(30.0, 10.0, 10.0, 10.0), 1.0);
        let out = cast(vec![clip, small, Item::Pop], SHADOW);
        assert!(matches!(&out[0], Item::PushEffect(Effect::Shadow { .. })));
        assert_eq!(out.len(), 2 + 3 + 3);
    }

    #[test]
    fn nothing_drawn_casts_no_shadow_and_nested_shadows_add_up() {
        let clear = fill(Rect::new(0.0, 0.0, 10.0, 10.0), 0.0);
        assert_eq!(cast(vec![clear.clone()], SHADOW), vec![clear]);
        let mut items = vec![Item::Fill {
            shape: Shape::Ellipse(Rect::new(0.0, 0.0, 30.0, 10.0)),
            paint: Paint::Solid(Color::BLACK),
        }];
        for _ in 0..40 {
            items = cast(items, SHADOW);
        }
        assert_eq!(items.len(), 1 + 40 * 3);
        // Unbalanced lists are closed.
        assert_eq!(cast(vec![Item::PushOpacity(0.5)], SHADOW).len(), 2);
    }
}
