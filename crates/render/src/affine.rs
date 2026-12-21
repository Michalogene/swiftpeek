//! Affine transforms of drawing commands (`rotationEffect`, `GraphicsContext` transforms,
//! `Path.applying`), with deterministic rotations ([`crate::sin_cos_turns`]).

use crate::{PathEl, Point};

/// A 2D affine transform, with the layout of `CGAffineTransform`:
/// `x' = a·x + c·y + tx`, `y' = b·x + d·y + ty`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    /// See the type.
    pub a: f32,
    /// See the type.
    pub b: f32,
    /// See the type.
    pub c: f32,
    /// See the type.
    pub d: f32,
    /// Horizontal translation.
    pub tx: f32,
    /// Vertical translation.
    pub ty: f32,
}

impl Default for Affine {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Affine {
    /// No change.
    pub const IDENTITY: Self = Self::new(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);

    /// A transform from its six components.
    #[must_use]
    pub const fn new(a: f32, b: f32, c: f32, d: f32, tx: f32, ty: f32) -> Self {
        Self { a, b, c, d, tx, ty }
    }

    /// A translation.
    #[must_use]
    pub const fn translate(x: f32, y: f32) -> Self {
        Self::new(1.0, 0.0, 0.0, 1.0, x, y)
    }

    /// A scale about the origin.
    #[must_use]
    pub const fn scale(x: f32, y: f32) -> Self {
        Self::new(x, 0.0, 0.0, y, 0.0, 0.0)
    }

    /// A rotation about the origin, in turns (clockwise on screen, where y grows downward).
    #[must_use]
    pub fn rotate(turns: f32) -> Self {
        let (s, c) = crate::sin_cos_turns(turns);
        Self::new(c, s, -s, c, 0.0, 0.0)
    }

    /// `self` applied about the point `p` instead of the origin.
    #[must_use]
    pub fn about(self, p: Point) -> Self {
        Self::translate(-p.x, -p.y)
            .then(self)
            .then(Self::translate(p.x, p.y))
    }

    /// `self`, then `next`.
    #[must_use]
    pub fn then(self, next: Self) -> Self {
        let (s, n) = (self, next);
        Self::new(
            s.a * n.a + s.b * n.c,
            s.a * n.b + s.b * n.d,
            s.c * n.a + s.d * n.c,
            s.c * n.b + s.d * n.d,
            s.tx * n.a + s.ty * n.c + n.tx,
            s.tx * n.b + s.ty * n.d + n.ty,
        )
    }

    /// The image of a point.
    #[must_use]
    pub fn point(self, p: Point) -> Point {
        Point::new(
            self.a * p.x + self.c * p.y + self.tx,
            self.b * p.x + self.d * p.y + self.ty,
        )
    }

    /// The determinant: the factor areas are multiplied by.
    #[must_use]
    pub fn determinant(self) -> f32 {
        self.a * self.d - self.b * self.c
    }

    /// The mean factor lengths are multiplied by.
    #[must_use]
    pub fn mean_scale(self) -> f32 {
        self.determinant().abs().sqrt()
    }

    /// The inverse transform (`None` when the transform flattens the plane).
    #[must_use]
    pub fn inverse(self) -> Option<Self> {
        let det = self.determinant();
        if !det.is_finite() || det.abs() < 1e-12 {
            return None;
        }
        let (a, b) = (self.d / det, -self.b / det);
        let (c, d) = (-self.c / det, self.a / det);
        Some(Self::new(
            a,
            b,
            c,
            d,
            -(self.tx * a + self.ty * c),
            -(self.tx * b + self.ty * d),
        ))
    }

    /// `true` when every component is a number.
    #[must_use]
    pub fn is_finite(self) -> bool {
        [self.a, self.b, self.c, self.d, self.tx, self.ty]
            .iter()
            .all(|v| v.is_finite())
    }

    /// The image of a path element.
    #[must_use]
    pub fn el(self, e: PathEl) -> PathEl {
        match e {
            PathEl::MoveTo(p) => PathEl::MoveTo(self.point(p)),
            PathEl::LineTo(p) => PathEl::LineTo(self.point(p)),
            PathEl::QuadTo(c, p) => PathEl::QuadTo(self.point(c), self.point(p)),
            PathEl::CurveTo(c, d, p) => {
                PathEl::CurveTo(self.point(c), self.point(d), self.point(p))
            }
            PathEl::Close => PathEl::Close,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Point, b: Point) -> bool {
        (a.x - b.x).abs() < 1e-4 && (a.y - b.y).abs() < 1e-4
    }

    #[test]
    fn rotates_clockwise_about_a_point_and_inverts() {
        let t = Affine::rotate(0.25).about(Point::new(10.0, 10.0));
        assert!(close(
            t.point(Point::new(20.0, 10.0)),
            Point::new(10.0, 20.0)
        ));
        let back = t.inverse().unwrap_or_default();
        assert!(close(
            back.point(t.point(Point::new(3.0, 7.0))),
            Point::new(3.0, 7.0)
        ));
        assert_eq!(Affine::scale(0.0, 1.0).inverse(), None);
        assert!((Affine::scale(2.0, 8.0).mean_scale() - 4.0).abs() < 1e-6);
    }
}
