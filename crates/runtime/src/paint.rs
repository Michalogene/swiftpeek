//! From a laid-out [`ViewTree`] to a display list: text measurement for layout, then painting
//! in tree order (backgrounds before their base, overlays after).

use std::sync::Arc;

use swiftpeek_layout::{Measure, NodeId as LayoutId, Proposal, Rect, Size, Tree};
use swiftpeek_render::{Color, Glyph, GlyphRun, Item, Paint, PathEl, Point, Shape, Stop};
use swiftpeek_text::{TextLayout, TextOptions, TextSystem};

use crate::tree::{Draw, Fill, NodeId, ShapeKind, TextDraw, ViewTree};

/// The layout tree mirroring a view tree (same node ids).
pub(crate) fn layout_tree(tree: &ViewTree) -> Tree {
    let mut t = Tree::new();
    for n in &tree.nodes {
        let mut node = swiftpeek_layout::Node::new(n.layout);
        node.children = n.children.clone();
        node.priority = n.priority;
        node.ignores_safe_area = n.ignores_safe_area;
        t.push(node);
    }
    t
}

/// Leaf sizes: text through the text system, other leaves by their intrinsic size.
pub(crate) struct Measurer<'a> {
    pub(crate) tree: &'a ViewTree,
    pub(crate) text: &'a mut TextSystem,
    pub(crate) scale: f32,
}

/// Lays out `t` at `width`; when the paragraph is taller than `height`, keeps the lines that
/// fit (at least one) and truncates the rest with "…", like `Text` does in a short frame.
pub(crate) fn fit_text(
    text: &mut TextSystem,
    t: &TextDraw,
    width: Option<f32>,
    height: Option<f32>,
    scale: f32,
) -> Arc<TextLayout> {
    let options = |line_limit| TextOptions {
        max_width: width,
        line_limit,
        align: t.align,
    };
    let l = text.layout(&t.text, &t.font, options(t.line_limit));
    let slack = 1.0 / scale.max(1.0);
    if let Some(h) = height.filter(|h| h.is_finite())
        && l.lines > 1
        && l.height > h + slack
    {
        #[allow(clippy::cast_precision_loss)]
        let per_line = l.height / l.lines as f32;
        if per_line > 0.0 {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let fit = ((h + slack) / per_line).floor().max(1.0) as usize;
            if fit < l.lines {
                return text.layout(&t.text, &t.font, options(Some(fit)));
            }
        }
    }
    l
}

impl Measurer<'_> {
    fn ceil_px(&self, v: f32) -> f32 {
        (v * self.scale - 1e-3).ceil().max(0.0) / self.scale
    }
}

impl Measure for Measurer<'_> {
    fn measure(&mut self, node: LayoutId, p: Proposal) -> Size {
        let Some(n) = self.tree.get(node) else {
            return Size::ZERO;
        };
        match &n.draw {
            Draw::Text(t) => {
                let l = fit_text(self.text, t, p.width, p.height, self.scale);
                Size::new(self.ceil_px(l.width), self.ceil_px(l.height))
            }
            _ => n.intrinsic.unwrap_or(Size::ZERO),
        }
    }

    fn baselines(&mut self, node: LayoutId, size: Size) -> Option<(f32, f32)> {
        let n = self.tree.get(node)?;
        match &n.draw {
            Draw::Text(t) => {
                let width = size.width + 1.0 / self.scale + 0.01;
                let l = fit_text(self.text, t, Some(width), Some(size.height), self.scale);
                Some((l.first_baseline, l.last_baseline))
            }
            Draw::Symbol { .. } => Some((size.height * 0.82, size.height * 0.82)),
            _ => None,
        }
    }
}

/// Paints a laid-out tree.
pub(crate) struct Painter<'a> {
    pub(crate) tree: &'a ViewTree,
    pub(crate) frames: &'a [Rect],
    pub(crate) text: &'a mut TextSystem,
    pub(crate) scale: f32,
    pub(crate) items: Vec<Item>,
    pub(crate) unmapped_symbols: Vec<String>,
}

/// A render paint for a fill over `frame`.
pub(crate) fn paint_of(fill: &Fill, frame: Rect) -> Paint {
    let at = |u: crate::tree::UnitPoint| {
        Point::new(frame.x + u.x * frame.width, frame.y + u.y * frame.height)
    };
    let stops = |s: &[(f32, Color)]| {
        s.iter()
            .map(|(o, c)| Stop {
                offset: *o,
                color: *c,
            })
            .collect::<Vec<_>>()
    };
    match fill {
        Fill::Color(c) => Paint::Solid(*c),
        Fill::Linear {
            stops: s,
            start,
            end,
        } => Paint::Linear {
            start: at(*start),
            end: at(*end),
            stops: stops(s),
        },
        Fill::Radial {
            stops: s,
            center,
            start_radius,
            end_radius,
        } => Paint::Radial {
            center: at(*center),
            start_radius: *start_radius,
            end_radius: *end_radius,
            stops: stops(s),
        },
    }
}

/// The render shape of a view shape in `f`.
pub(crate) fn shape_in(shape: ShapeKind, f: Rect) -> Shape {
    match shape {
        ShapeKind::Rect => Shape::Rect(f),
        ShapeKind::RoundedRect { radius, continuous } => Shape::RoundedRect {
            rect: f,
            radius,
            continuous,
        },
        ShapeKind::Circle => {
            let d = f.width.min(f.height);
            Shape::Ellipse(Rect::new(
                f.x + (f.width - d) / 2.0,
                f.y + (f.height - d) / 2.0,
                d,
                d,
            ))
        }
        ShapeKind::Ellipse => Shape::Ellipse(f),
        ShapeKind::Capsule => Shape::RoundedRect {
            rect: f,
            radius: f.width.min(f.height) / 2.0,
            continuous: false,
        },
    }
}

impl Painter<'_> {
    fn frame(&self, id: NodeId) -> Rect {
        self.frames.get(id).copied().unwrap_or_default()
    }

    pub(crate) fn paint(&mut self, id: NodeId, depth: usize) {
        let Some(n) = self.tree.get(id) else {
            return;
        };
        if depth > 400 {
            return;
        }
        let f = self.frame(id);
        let mut pops = 0;
        match &n.draw {
            Draw::Hidden => return,
            Draw::Opacity(o) => {
                if o.is_nan() || *o <= 0.0 {
                    return;
                }
                if *o < 1.0 {
                    self.items.push(Item::PushOpacity(*o));
                    pops += 1;
                }
            }
            Draw::Clip(shape) => {
                self.items.push(Item::PushClip(shape_in(*shape, f)));
                pops += 1;
            }
            Draw::Shadow {
                color,
                radius,
                x,
                y,
            } => {
                let r = self.shadow_radius(id, f);
                if color.a > 0.0 {
                    self.items.push(Item::Shadow {
                        rect: f.offset(*x, *y),
                        radius: r,
                        blur: *radius,
                        color: *color,
                    });
                }
            }
            Draw::Text(t) => self.text(t, f),
            Draw::Shape {
                shape,
                fill,
                stroke,
            } => {
                if let Some(fill) = fill {
                    self.items.push(Item::Fill {
                        shape: shape_in(*shape, f),
                        paint: paint_of(fill, f),
                    });
                }
                if let Some((style, width, inset)) = stroke {
                    let r = if *inset {
                        Rect::new(
                            f.x + width / 2.0,
                            f.y + width / 2.0,
                            (f.width - width).max(0.0),
                            (f.height - width).max(0.0),
                        )
                    } else {
                        f
                    };
                    self.items.push(Item::Stroke {
                        shape: shape_in(*shape, r),
                        paint: paint_of(style, f),
                        width: *width,
                    });
                }
            }
            Draw::Image { image } => {
                if let Some(i) = self.tree.images.get(*image) {
                    self.items.push(Item::Image {
                        rect: f,
                        image: Arc::clone(i),
                    });
                }
            }
            Draw::Symbol { name, fill, weight } => self.symbol(name, fill, *weight, f),
            Draw::Divider(c) => self.items.push(Item::Fill {
                shape: Shape::Rect(f),
                paint: Paint::Solid(*c),
            }),
            Draw::Switch { on, tint, off } => self.switch(*on, *tint, *off, f),
            Draw::Placeholder { label, dark } => self.placeholder(label, *dark, f),
            Draw::None => {}
        }
        let children = &n.children;
        match n.layout {
            swiftpeek_layout::Kind::Background { .. } => {
                for &c in children.iter().skip(1) {
                    self.paint(c, depth + 1);
                }
                if let Some(&base) = children.first() {
                    self.paint(base, depth + 1);
                }
            }
            _ => {
                for &c in children {
                    self.paint(c, depth + 1);
                }
            }
        }
        for _ in 0..pops {
            self.items.push(Item::Pop);
        }
    }

    /// Corner radius of the first shape under a shadow (its silhouette).
    fn shadow_radius(&self, id: NodeId, f: Rect) -> f32 {
        let mut cur = Some(id);
        let mut steps = 0;
        while let Some(i) = cur {
            let Some(n) = self.tree.get(i) else { break };
            steps += 1;
            if steps > 32 {
                break;
            }
            match &n.draw {
                Draw::Shape { shape, .. } | Draw::Clip(shape) => {
                    return match shape {
                        ShapeKind::RoundedRect { radius, .. } => *radius,
                        ShapeKind::Capsule | ShapeKind::Circle | ShapeKind::Ellipse => {
                            f.width.min(f.height) / 2.0
                        }
                        ShapeKind::Rect => 0.0,
                    };
                }
                _ => {}
            }
            cur = match n.layout {
                swiftpeek_layout::Kind::Background { .. } => n.children.get(1).copied(),
                _ => n.children.first().copied(),
            };
        }
        0.0
    }

    fn text(&mut self, t: &TextDraw, f: Rect) {
        let width = f.width + 1.0 / self.scale + 0.01;
        let l = fit_text(self.text, t, Some(width), Some(f.height), self.scale);
        let paint = paint_of(&t.fill, f);
        // Lines narrower than the frame (frame wider than the text) follow the alignment.
        let dx = match t.align {
            swiftpeek_text::TextAlign::Leading => 0.0,
            swiftpeek_text::TextAlign::Center => ((f.width - l.width) / 2.0).max(0.0),
            swiftpeek_text::TextAlign::Trailing => (f.width - l.width).max(0.0),
        };
        for run in &l.runs {
            self.items.push(Item::Glyphs {
                run: GlyphRun {
                    font: run.font.clone(),
                    size: run.size,
                    coords: run.coords.clone(),
                    skew: run.skew,
                    glyphs: run
                        .glyphs
                        .iter()
                        .map(|g| Glyph {
                            id: g.id,
                            x: f.x + dx + g.x,
                            y: f.y + g.y,
                        })
                        .collect(),
                },
                paint: paint.clone(),
            });
        }
        let thickness = (t.font.size / 17.0).max(1.0 / self.scale);
        if t.underline && l.lines > 0 {
            self.items.push(Item::Fill {
                shape: Shape::Rect(Rect::new(
                    f.x + dx,
                    f.y + l.first_baseline + 2.0,
                    l.width,
                    thickness,
                )),
                paint: paint.clone(),
            });
        }
        if t.strikethrough && l.lines > 0 {
            self.items.push(Item::Fill {
                shape: Shape::Rect(Rect::new(
                    f.x + dx,
                    f.y + l.first_baseline - t.font.size * 0.3,
                    l.width,
                    thickness,
                )),
                paint,
            });
        }
    }

    /// A few simple symbols are drawn as strokes; the others use a neutral glyph until the
    /// Stage 5 mapping to Phosphor / Lucide.
    fn symbol(&mut self, name: &str, fill: &Fill, weight: f32, f: Rect) {
        let paint = paint_of(fill, f);
        let s = f.width.min(f.height);
        let cx = f.x + f.width / 2.0;
        let cy = f.y + f.height / 2.0;
        let w = (s * 0.09 * (weight / 400.0).clamp(0.5, 2.2)).max(1.0 / self.scale);
        let h = s * 0.36;
        let p = |x: f32, y: f32| Point::new(cx + x * h, cy + y * h);
        let stroke = |els: Vec<PathEl>| Item::Stroke {
            shape: Shape::Path(els),
            paint: paint.clone(),
            width: w,
        };
        let base = name.trim_end_matches(".fill").trim_end_matches(".circle");
        let filled = name.ends_with(".fill");
        let item = match base {
            "plus" => stroke(vec![
                PathEl::MoveTo(p(-1.0, 0.0)),
                PathEl::LineTo(p(1.0, 0.0)),
                PathEl::MoveTo(p(0.0, -1.0)),
                PathEl::LineTo(p(0.0, 1.0)),
            ]),
            "minus" => stroke(vec![
                PathEl::MoveTo(p(-1.0, 0.0)),
                PathEl::LineTo(p(1.0, 0.0)),
            ]),
            "xmark" => stroke(vec![
                PathEl::MoveTo(p(-0.8, -0.8)),
                PathEl::LineTo(p(0.8, 0.8)),
                PathEl::MoveTo(p(0.8, -0.8)),
                PathEl::LineTo(p(-0.8, 0.8)),
            ]),
            "checkmark" => stroke(vec![
                PathEl::MoveTo(p(-0.9, 0.05)),
                PathEl::LineTo(p(-0.3, 0.7)),
                PathEl::LineTo(p(0.9, -0.8)),
            ]),
            "chevron.right" => stroke(vec![
                PathEl::MoveTo(p(-0.35, -0.9)),
                PathEl::LineTo(p(0.45, 0.0)),
                PathEl::LineTo(p(-0.35, 0.9)),
            ]),
            "chevron.left" => stroke(vec![
                PathEl::MoveTo(p(0.35, -0.9)),
                PathEl::LineTo(p(-0.45, 0.0)),
                PathEl::LineTo(p(0.35, 0.9)),
            ]),
            "chevron.down" => stroke(vec![
                PathEl::MoveTo(p(-0.9, -0.35)),
                PathEl::LineTo(p(0.0, 0.45)),
                PathEl::LineTo(p(0.9, -0.35)),
            ]),
            "chevron.up" => stroke(vec![
                PathEl::MoveTo(p(-0.9, 0.35)),
                PathEl::LineTo(p(0.0, -0.45)),
                PathEl::LineTo(p(0.9, 0.35)),
            ]),
            "circle" => {
                let r = Rect::new(cx - h * 1.2, cy - h * 1.2, h * 2.4, h * 2.4);
                if filled {
                    Item::Fill {
                        shape: Shape::Ellipse(r),
                        paint: paint.clone(),
                    }
                } else {
                    Item::Stroke {
                        shape: Shape::Ellipse(r),
                        paint: paint.clone(),
                        width: w,
                    }
                }
            }
            "square" => {
                let r = Rect::new(cx - h * 1.1, cy - h * 1.1, h * 2.2, h * 2.2);
                let shape = Shape::RoundedRect {
                    rect: r,
                    radius: h * 0.4,
                    continuous: true,
                };
                if filled {
                    Item::Fill {
                        shape,
                        paint: paint.clone(),
                    }
                } else {
                    Item::Stroke {
                        shape,
                        paint: paint.clone(),
                        width: w,
                    }
                }
            }
            _ => {
                if !self.unmapped_symbols.iter().any(|u| u == name) {
                    self.unmapped_symbols.push(name.to_owned());
                }
                let r = Rect::new(cx - h * 1.05, cy - h * 1.05, h * 2.1, h * 2.1);
                let shape = Shape::RoundedRect {
                    rect: r,
                    radius: h * 0.55,
                    continuous: true,
                };
                let dot = Rect::new(cx - h * 0.28, cy - h * 0.28, h * 0.56, h * 0.56);
                self.items.push(Item::Fill {
                    shape: Shape::Ellipse(dot),
                    paint: paint.clone(),
                });
                Item::Stroke {
                    shape,
                    paint: paint.clone(),
                    width: w,
                }
            }
        };
        self.items.push(item);
    }

    fn switch(&mut self, on: bool, tint: Color, off: Color, f: Rect) {
        let track = Rect::new(
            f.x + (f.width - 51.0).max(0.0) / 2.0,
            f.y + (f.height - 31.0).max(0.0) / 2.0,
            51.0_f32.min(f.width),
            31.0_f32.min(f.height),
        );
        self.items.push(Item::Fill {
            shape: Shape::RoundedRect {
                rect: track,
                radius: track.height / 2.0,
                continuous: false,
            },
            paint: Paint::Solid(if on { tint } else { off }),
        });
        let d = (track.height - 4.0).max(0.0);
        let x = if on {
            track.max_x() - 2.0 - d
        } else {
            track.x + 2.0
        };
        let knob = Rect::new(x, track.y + 2.0, d, d);
        self.items.push(Item::Shadow {
            rect: knob.offset(0.0, 3.0),
            radius: d / 2.0,
            blur: 8.0,
            color: Color::rgba(0.0, 0.0, 0.0, 0.15),
        });
        self.items.push(Item::Fill {
            shape: Shape::Ellipse(knob),
            paint: Paint::Solid(Color::WHITE),
        });
    }

    fn placeholder(&mut self, label: &str, dark: bool, f: Rect) {
        if f.width <= 0.0 || f.height <= 0.0 {
            return;
        }
        let (bg, line, fg) = if dark {
            (
                Color::rgb8(0x2C, 0x2C, 0x2E, 1.0),
                Color::rgb8(0x48, 0x48, 0x4A, 1.0),
                Color::rgb8(235, 235, 245, 0.6),
            )
        } else {
            (
                Color::rgb8(0xE5, 0xE5, 0xEA, 1.0),
                Color::rgb8(0xC7, 0xC7, 0xCC, 1.0),
                Color::rgb8(60, 60, 67, 0.6),
            )
        };
        self.items.push(Item::PushClip(Shape::Rect(f)));
        self.items.push(Item::Fill {
            shape: Shape::Rect(f),
            paint: Paint::Solid(bg),
        });
        self.items.push(Item::Stroke {
            shape: Shape::Path(vec![
                PathEl::MoveTo(Point::new(f.x, f.y)),
                PathEl::LineTo(Point::new(f.max_x(), f.max_y())),
                PathEl::MoveTo(Point::new(f.max_x(), f.y)),
                PathEl::LineTo(Point::new(f.x, f.max_y())),
            ]),
            paint: Paint::Solid(line),
            width: 1.0,
        });
        self.items.push(Item::Stroke {
            shape: Shape::Rect(Rect::new(
                f.x + 0.5,
                f.y + 0.5,
                f.width - 1.0,
                f.height - 1.0,
            )),
            paint: Paint::Solid(line),
            width: 1.0,
        });
        if f.width > 24.0 && f.height > 14.0 && !label.is_empty() {
            let spec = swiftpeek_text::style_spec(swiftpeek_text::TextStyle::Caption);
            let l = self.text.layout(
                label,
                &spec,
                TextOptions {
                    max_width: Some(f.width - 8.0),
                    line_limit: Some(2),
                    align: swiftpeek_text::TextAlign::Center,
                },
            );
            let ox = f.x + (f.width - l.width) / 2.0;
            let oy = f.y + (f.height - l.height) / 2.0;
            let pad = Rect::new(ox - 4.0, oy - 2.0, l.width + 8.0, l.height + 4.0);
            self.items.push(Item::Fill {
                shape: Shape::RoundedRect {
                    rect: pad,
                    radius: 4.0,
                    continuous: true,
                },
                paint: Paint::Solid(bg),
            });
            for run in &l.runs {
                self.items.push(Item::Glyphs {
                    run: GlyphRun {
                        font: run.font.clone(),
                        size: run.size,
                        coords: run.coords.clone(),
                        skew: run.skew,
                        glyphs: run
                            .glyphs
                            .iter()
                            .map(|g| Glyph {
                                id: g.id,
                                x: ox + g.x,
                                y: oy + g.y,
                            })
                            .collect(),
                    },
                    paint: Paint::Solid(fg),
                });
            }
        }
        self.items.push(Item::Pop);
    }
}
