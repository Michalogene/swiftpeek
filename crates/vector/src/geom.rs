//! Affine transforms, Bézier helpers and polynomial trigonometry (no libm transcendental:
//! `sin`, `cos` and `atan2` may differ in the last bit between C runtimes, ADR-0008).

use swiftpeek_render::{PathEl, Point};

/// `[a b c d e f]`: `x' = a x + c y + e`, `y' = b x + d y + f` (the SVG / PDF matrix).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Affine(pub(crate) [f64; 6]);

impl Affine {
    pub(crate) const IDENTITY: Self = Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    pub(crate) fn translate(x: f64, y: f64) -> Self {
        Self([1.0, 0.0, 0.0, 1.0, x, y])
    }

    pub(crate) fn scale(x: f64, y: f64) -> Self {
        Self([x, 0.0, 0.0, y, 0.0, 0.0])
    }

    /// A rotation by `degrees` (clockwise on screen, y down).
    pub(crate) fn rotate(degrees: f64) -> Self {
        let (s, c) = sin_cos(degrees.to_radians());
        Self([c, s, -s, c, 0.0, 0.0])
    }

    pub(crate) fn skew_x(degrees: f64) -> Self {
        Self([1.0, 0.0, tan(degrees.to_radians()), 1.0, 0.0, 0.0])
    }

    pub(crate) fn skew_y(degrees: f64) -> Self {
        Self([1.0, tan(degrees.to_radians()), 0.0, 1.0, 0.0, 0.0])
    }

    /// `self` applied after `inner` (`self ∘ inner`).
    pub(crate) fn then(self, outer: Self) -> Self {
        let [a, b, c, d, e, f] = self.0;
        let [a2, b2, c2, d2, e2, f2] = outer.0;
        Self([
            a2 * a + c2 * b,
            b2 * a + d2 * b,
            a2 * c + c2 * d,
            b2 * c + d2 * d,
            a2 * e + c2 * f + e2,
            b2 * e + d2 * f + f2,
        ])
    }

    pub(crate) fn apply(self, x: f64, y: f64) -> (f64, f64) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }

    /// The factor lengths grow by (square root of the determinant).
    pub(crate) fn scale_factor(self) -> f64 {
        let [a, b, c, d, ..] = self.0;
        (a * d - b * c).abs().sqrt()
    }

    pub(crate) fn is_finite(self) -> bool {
        self.0.iter().all(|v| v.is_finite())
    }
}

/// A path being built in user space and stored transformed.
#[derive(Debug, Clone)]
pub(crate) struct PathBuilder {
    pub(crate) els: Vec<PathEl>,
    transform: Affine,
    /// Current point and start of the subpath, in user space.
    pub(crate) current: (f64, f64),
    start: (f64, f64),
    open: bool,
    /// Elements allowed before the path is cut.
    budget: usize,
}

fn pt(p: (f64, f64)) -> Point {
    #[allow(clippy::cast_possible_truncation)]
    let c = |v: f64| {
        if v.is_finite() {
            v.clamp(-1e7, 1e7) as f32
        } else {
            0.0
        }
    };
    Point::new(c(p.0), c(p.1))
}

impl PathBuilder {
    pub(crate) fn new(transform: Affine, budget: usize) -> Self {
        Self {
            els: Vec::new(),
            transform,
            current: (0.0, 0.0),
            start: (0.0, 0.0),
            open: false,
            budget,
        }
    }

    fn push(&mut self, el: PathEl) {
        if self.els.len() < self.budget {
            self.els.push(el);
        }
    }

    fn t(&self, p: (f64, f64)) -> Point {
        pt(self.transform.apply(p.0, p.1))
    }

    pub(crate) fn move_to(&mut self, x: f64, y: f64) {
        self.push(PathEl::MoveTo(self.t((x, y))));
        self.current = (x, y);
        self.start = (x, y);
        self.open = true;
    }

    fn ensure_open(&mut self) {
        if !self.open {
            let (x, y) = self.current;
            self.move_to(x, y);
        }
    }

    pub(crate) fn line_to(&mut self, x: f64, y: f64) {
        self.ensure_open();
        self.push(PathEl::LineTo(self.t((x, y))));
        self.current = (x, y);
    }

    pub(crate) fn quad_to(&mut self, x1: f64, y1: f64, x: f64, y: f64) {
        self.ensure_open();
        self.push(PathEl::QuadTo(self.t((x1, y1)), self.t((x, y))));
        self.current = (x, y);
    }

    pub(crate) fn curve_to(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, x: f64, y: f64) {
        self.ensure_open();
        self.push(PathEl::CurveTo(
            self.t((x1, y1)),
            self.t((x2, y2)),
            self.t((x, y)),
        ));
        self.current = (x, y);
    }

    pub(crate) fn close(&mut self) {
        if self.open {
            self.push(PathEl::Close);
        }
        self.current = self.start;
        self.open = false;
    }

    /// An elliptical arc from the current point (SVG `A`, implementation notes F.6.5).
    #[allow(clippy::too_many_arguments, clippy::many_single_char_names)]
    pub(crate) fn arc_to(
        &mut self,
        rx: f64,
        ry: f64,
        rotation: f64,
        large: bool,
        sweep: bool,
        x: f64,
        y: f64,
    ) {
        let (x0, y0) = self.current;
        let (mut rx, mut ry) = (rx.abs(), ry.abs());
        if (x0 - x).abs() < 1e-12 && (y0 - y).abs() < 1e-12 {
            return;
        }
        if rx < 1e-12 || ry < 1e-12 || !rx.is_finite() || !ry.is_finite() {
            self.line_to(x, y);
            return;
        }
        let (sin_phi, cos_phi) = sin_cos(rotation.to_radians());
        let dx = (x0 - x) / 2.0;
        let dy = (y0 - y) / 2.0;
        let x1p = cos_phi * dx + sin_phi * dy;
        let y1p = -sin_phi * dx + cos_phi * dy;
        let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
        if lambda > 1.0 {
            let s = lambda.sqrt();
            rx *= s;
            ry *= s;
        }
        let num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
        let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
        let mut coef = if den > 0.0 {
            (num / den).max(0.0).sqrt()
        } else {
            0.0
        };
        if large == sweep {
            coef = -coef;
        }
        let cxp = coef * rx * y1p / ry;
        let cyp = -coef * ry * x1p / rx;
        let cx = cos_phi * cxp - sin_phi * cyp + (x0 + x) / 2.0;
        let cy = sin_phi * cxp + cos_phi * cyp + (y0 + y) / 2.0;
        let ux = (x1p - cxp) / rx;
        let uy = (y1p - cyp) / ry;
        let vx = (-x1p - cxp) / rx;
        let vy = (-y1p - cyp) / ry;
        let theta1 = atan2(uy, ux);
        let mut delta = atan2(ux * vy - uy * vx, ux * vx + uy * vy);
        let tau = std::f64::consts::TAU;
        if !sweep && delta > 0.0 {
            delta -= tau;
        } else if sweep && delta < 0.0 {
            delta += tau;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let segments = ((delta.abs() / (tau / 4.0)).ceil() as usize).clamp(1, 8);
        #[allow(clippy::cast_precision_loss)]
        let step = delta / segments as f64;
        let k = 4.0 / 3.0 * tan(step / 4.0);
        let point = |t: f64| {
            let (s, c) = sin_cos(t);
            (
                cx + rx * c * cos_phi - ry * s * sin_phi,
                cy + rx * c * sin_phi + ry * s * cos_phi,
            )
        };
        let deriv = |t: f64| {
            let (s, c) = sin_cos(t);
            (
                -rx * s * cos_phi - ry * c * sin_phi,
                -rx * s * sin_phi + ry * c * cos_phi,
            )
        };
        let mut t = theta1;
        for i in 0..segments {
            let t2 = t + step;
            let p0 = point(t);
            let d0 = deriv(t);
            let p3 = if i + 1 == segments { (x, y) } else { point(t2) };
            let d3 = deriv(t2);
            self.curve_to(
                p0.0 + k * d0.0,
                p0.1 + k * d0.1,
                p3.0 - k * d3.0,
                p3.1 - k * d3.1,
                p3.0,
                p3.1,
            );
            t = t2;
        }
    }

    /// An ellipse as four cubics.
    pub(crate) fn ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64) {
        const K: f64 = 0.552_284_749_830_793_4;
        self.move_to(cx + rx, cy);
        self.curve_to(cx + rx, cy + ry * K, cx + rx * K, cy + ry, cx, cy + ry);
        self.curve_to(cx - rx * K, cy + ry, cx - rx, cy + ry * K, cx - rx, cy);
        self.curve_to(cx - rx, cy - ry * K, cx - rx * K, cy - ry, cx, cy - ry);
        self.curve_to(cx + rx * K, cy - ry, cx + rx, cy - ry * K, cx + rx, cy);
        self.close();
    }

    /// A rectangle with elliptical corners.
    pub(crate) fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, rx: f64, ry: f64) {
        const K: f64 = 0.552_284_749_830_793_4;
        let rx = rx.clamp(0.0, w / 2.0);
        let ry = ry.clamp(0.0, h / 2.0);
        if rx <= 0.0 || ry <= 0.0 {
            self.move_to(x, y);
            self.line_to(x + w, y);
            self.line_to(x + w, y + h);
            self.line_to(x, y + h);
            self.close();
            return;
        }
        let (kx, ky) = (rx * K, ry * K);
        self.move_to(x + rx, y);
        self.line_to(x + w - rx, y);
        self.curve_to(x + w - rx + kx, y, x + w, y + ry - ky, x + w, y + ry);
        self.line_to(x + w, y + h - ry);
        self.curve_to(
            x + w,
            y + h - ry + ky,
            x + w - rx + kx,
            y + h,
            x + w - rx,
            y + h,
        );
        self.line_to(x + rx, y + h);
        self.curve_to(x + rx - kx, y + h, x, y + h - ry + ky, x, y + h - ry);
        self.line_to(x, y + ry);
        self.curve_to(x, y + ry - ky, x + rx - kx, y, x + rx, y);
        self.close();
    }
}

/// `(sin, cos)` of `radians` by polynomials (accurate to about 1e-10).
pub(crate) fn sin_cos(radians: f64) -> (f64, f64) {
    if !radians.is_finite() {
        return (0.0, 1.0);
    }
    let turns = radians / std::f64::consts::TAU;
    let q = (turns * 4.0 + 0.5).floor();
    let x = (turns - q * 0.25) * std::f64::consts::TAU;
    let x2 = x * x;
    let s = x
        * (1.0
            + x2 * (-1.0 / 6.0
                + x2 * (1.0 / 120.0
                    + x2 * (-1.0 / 5040.0 + x2 * (1.0 / 362_880.0 + x2 * (-1.0 / 39_916_800.0))))));
    let c = 1.0
        + x2 * (-0.5
            + x2 * (1.0 / 24.0
                + x2 * (-1.0 / 720.0
                    + x2 * (1.0 / 40_320.0 + x2 * (-1.0 / 3_628_800.0 + x2 / 479_001_600.0)))));
    #[allow(clippy::cast_possible_truncation)]
    let quadrant = if q.abs() < 1e15 {
        (q as i64).rem_euclid(4)
    } else {
        0
    };
    match quadrant {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

pub(crate) fn tan(radians: f64) -> f64 {
    let (s, c) = sin_cos(radians);
    if c.abs() < 1e-12 { 0.0 } else { s / c }
}

/// `atan2(y, x)` in radians by range reduction and a series (accurate to about 1e-11).
pub(crate) fn atan2(y: f64, x: f64) -> f64 {
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_6, PI};
    if !x.is_finite() || !y.is_finite() || (x == 0.0 && y == 0.0) {
        return 0.0;
    }
    let (ax, ay) = (x.abs(), y.abs());
    // atan of z in [0, 1].
    let (z, swapped) = if ay > ax {
        (ax / ay, true)
    } else {
        (ay / ax, false)
    };
    const SQRT3: f64 = 1.732_050_807_568_877_2;
    const TAN_PI_12: f64 = 0.267_949_192_431_122_7;
    let (z, shift) = if z > TAN_PI_12 {
        ((z * SQRT3 - 1.0) / (SQRT3 + z), FRAC_PI_6)
    } else {
        (z, 0.0)
    };
    let z2 = z * z;
    let mut term = z;
    let mut sum = 0.0;
    for k in 0..12 {
        let n = f64::from(2 * k + 1);
        if k % 2 == 0 {
            sum += term / n;
        } else {
            sum -= term / n;
        }
        term *= z2;
    }
    let mut a = sum + shift;
    if swapped {
        a = FRAC_PI_2 - a;
    }
    if x < 0.0 {
        a = PI - a;
    }
    if y < 0.0 { -a } else { a }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn trigonometry_matches_libm() {
        for i in -400..400 {
            let a = f64::from(i) * 0.0217;
            let (s, c) = sin_cos(a);
            assert!(
                (s - a.sin()).abs() < 1e-9 && (c - a.cos()).abs() < 1e-9,
                "{a}"
            );
        }
        for i in -50..50 {
            for j in -50..50 {
                let (y, x) = (f64::from(i) * 0.37, f64::from(j) * 0.29);
                if x == 0.0 && y == 0.0 {
                    continue;
                }
                assert!((atan2(y, x) - y.atan2(x)).abs() < 1e-9, "{y} {x}");
            }
        }
        assert_eq!(atan2(0.0, 0.0), 0.0);
        assert_eq!(sin_cos(f64::NAN), (0.0, 1.0));
    }

    #[test]
    fn a_half_circle_arc_ends_where_asked() {
        let mut p = PathBuilder::new(Affine::IDENTITY, 100);
        p.move_to(0.0, 10.0);
        p.arc_to(10.0, 10.0, 0.0, false, true, 20.0, 10.0);
        assert_eq!(p.els.len(), 3);
        let PathEl::CurveTo(_, _, end) = p.els[2] else {
            panic!("{:?}", p.els)
        };
        assert_eq!((end.x, end.y), (20.0, 10.0));
        // The top of the arc (sweep = clockwise on screen) is at y = 0.
        let PathEl::CurveTo(_, _, mid) = p.els[1] else {
            panic!()
        };
        assert!((mid.x - 10.0).abs() < 1e-4 && mid.y.abs() < 1e-4, "{mid:?}");
    }

    #[test]
    fn transforms_compose_in_order() {
        let t = Affine::translate(10.0, 0.0).then(Affine::scale(2.0, 2.0));
        assert_eq!(t.apply(1.0, 1.0), (22.0, 2.0));
        let r = Affine::rotate(90.0);
        let (x, y) = r.apply(1.0, 0.0);
        assert!(x.abs() < 1e-12 && (y - 1.0).abs() < 1e-12);
    }
}
