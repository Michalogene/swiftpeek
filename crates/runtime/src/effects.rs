//! Drawing effects: transforms (`rotationEffect`, `transformEffect`…), blur, color filters,
//! blend modes and masks. They change how a view is drawn, never its layout.

use swiftpeek_index::{Category, Severity};
use swiftpeek_interp::Value;
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Alignment, Kind};
use swiftpeek_render::{Affine, Blend, ColorMatrix, sin_cos_turns};

use crate::build::{Builder, Env, member_name};
use crate::style::{self, arg_f, native, number};
use crate::tree::{Draw, NodeId, num};

/// The rotation of the plane seen after turning it by `turns` around an axis in space (no
/// perspective).
fn rotation_3d(turns: f32, (x, y, z): (f32, f32, f32)) -> Affine {
    let l = (x * x + y * y + z * z).sqrt();
    if !l.is_finite() || l <= f32::EPSILON {
        return Affine::IDENTITY;
    }
    let (x, y, z) = (x / l, y / l, z / l);
    let (s, c) = sin_cos_turns(turns);
    let k = 1.0 - c;
    Affine::new(
        c + x * x * k,
        y * x * k + z * s,
        x * y * k - z * s,
        c + y * y * k,
        0.0,
        0.0,
    )
}

impl Builder<'_> {
    /// Wraps node `k` in the node of a drawing effect; `None` for other modifiers.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn effect_modifier(
        &mut self,
        n: &NativeValue,
        member: &str,
        k: NodeId,
        env: &Env,
        path: &str,
    ) -> Option<NodeId> {
        let first = n.args.first().map(|(_, a)| a.clone());
        let amount = |d: f32| {
            let v = first.as_ref().and_then(number).unwrap_or(d);
            if v.is_finite() { v } else { d }
        };
        let anchor = n
            .arg("anchor")
            .and_then(style::unit_point)
            .map_or((0.5, 0.5), |u| (u.x, u.y));
        let turns = || first.as_ref().and_then(style::angle_turns).unwrap_or(0.0);
        let degrees = |t: f32| format!("{}°", num(t * 360.0));
        let (draw, text) = match member {
            "rotationEffect" => {
                let t = turns();
                if t == 0.0 {
                    return Some(k);
                }
                let matrix = Affine::rotate(t);
                (Draw::Transform { matrix, anchor }, degrees(t))
            }
            "rotation3DEffect" => {
                let t = turns();
                let axis = match n.arg("axis") {
                    Some(Value::Tuple(a)) => {
                        let part = |name: &str, i: usize| {
                            a.element(name)
                                .or_else(|| a.0.get(i).map(|(_, v)| v))
                                .and_then(number)
                                .unwrap_or(0.0)
                        };
                        (part("x", 0), part("y", 1), part("z", 2))
                    }
                    _ => (0.0, 0.0, 1.0),
                };
                if t == 0.0 {
                    return Some(k);
                }
                if axis.0 != 0.0 || axis.1 != 0.0 {
                    self.diag(
                        "view.approximated",
                        Severity::Info,
                        Category::Layout,
                        "`.rotation3DEffect` is drawn without perspective.".to_owned(),
                    );
                }
                let matrix = rotation_3d(t, axis);
                if matrix.determinant().abs() < 1e-4 {
                    // Seen from the side.
                    let w = self.wrap(k, ".rotation3DEffect", Kind::Passthrough, Draw::Hidden);
                    self.prop(w, "", degrees(t));
                    return Some(w);
                }
                (Draw::Transform { matrix, anchor }, degrees(t))
            }
            "transformEffect" | "projectionEffect" => {
                let t = first.as_ref().map(|v| match native(v) {
                    Some(p) => p.args.first().map_or(Value::Nil, |(_, a)| a.clone()),
                    None => v.clone(),
                });
                let matrix = t
                    .and_then(|t| crate::shapes::affine_of(self.interp, &t))
                    .unwrap_or_default();
                let anchor = (0.0, 0.0);
                (Draw::Transform { matrix, anchor }, String::new())
            }
            "flipsForRightToLeftLayoutDirection" => {
                if !env.rtl || !matches!(first, Some(Value::Bool(true))) {
                    return Some(k);
                }
                let matrix = Affine::scale(-1.0, 1.0);
                (Draw::Transform { matrix, anchor }, String::new())
            }
            "blur" => {
                let r = arg_f(n, "radius").unwrap_or(0.0);
                if !r.is_finite() || r <= 0.0 {
                    return Some(k);
                }
                (Draw::Blur(r), num(r))
            }
            "blendMode" => {
                let name = member_name(first.as_ref()).unwrap_or_default();
                let mode = Blend::from_name(&name);
                if mode == Blend::Normal {
                    return Some(k);
                }
                if mode == Blend::PlusDarker {
                    self.diag(
                        "view.approximated",
                        Severity::Info,
                        Category::Layout,
                        "Blend mode `.plusDarker` is drawn as `.multiply`.".to_owned(),
                    );
                }
                (Draw::Blend(mode), name)
            }
            "compositingGroup" | "drawingGroup" => {
                // Only matters around something that blends with what is under it.
                if !self.blends(k, 0) {
                    return Some(k);
                }
                (Draw::Blend(Blend::Normal), String::new())
            }
            "brightness" | "contrast" | "saturation" | "grayscale" => {
                let d = if matches!(member, "contrast" | "saturation") {
                    1.0
                } else {
                    0.0
                };
                let a = amount(d);
                if a == d {
                    return Some(k);
                }
                let m = match member {
                    "brightness" => ColorMatrix::brightness(a),
                    "contrast" => ColorMatrix::contrast(a),
                    "saturation" => ColorMatrix::saturation(a),
                    _ => ColorMatrix::saturation(1.0 - a),
                };
                (Draw::Colors(Box::new(m)), num(a))
            }
            "hueRotation" => {
                let t = turns();
                (
                    Draw::Colors(Box::new(ColorMatrix::hue_rotation(t))),
                    degrees(t),
                )
            }
            "colorMultiply" => {
                let c = first.as_ref().and_then(|c| self.color_of(c, env))?;
                (Draw::Colors(Box::new(ColorMatrix::multiply(c))), c.hex())
            }
            "colorInvert" => (Draw::Colors(Box::new(ColorMatrix::invert())), String::new()),
            "luminanceToAlpha" => (
                Draw::Colors(Box::new(ColorMatrix::luminance_to_alpha())),
                String::new(),
            ),
            "mask" => {
                let alignment = n
                    .arg("alignment")
                    .and_then(style::alignment)
                    .unwrap_or(Alignment::CENTER);
                let content = n.arg("mask").or(first.as_ref()).cloned()?;
                let w = self.wrap(k, ".mask", Kind::Overlay { alignment }, Draw::Mask);
                for m in self.build_arg(&content, env, &format!("{path}|mask")) {
                    self.add_child(w, m);
                }
                return Some(w);
            }
            _ => return None,
        };
        let w = self.wrap(k, &format!(".{member}"), Kind::Passthrough, draw);
        if !text.is_empty() {
            self.prop(w, "", text);
        }
        Some(w)
    }

    /// Whether something under node `k` blends with what is drawn under it.
    fn blends(&self, k: NodeId, depth: usize) -> bool {
        let Some(n) = self.tree.get(k) else {
            return false;
        };
        match n.draw {
            Draw::Blend(Blend::Normal) => false,
            Draw::Blend(_) => true,
            _ => depth < 100 && n.children.iter().any(|&c| self.blends(c, depth + 1)),
        }
    }
}
