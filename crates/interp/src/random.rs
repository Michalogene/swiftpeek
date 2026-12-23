//! Random numbers: SwiftPeek's own reproducible sequence, or the generator of the project
//! (`using: &generator`) with the algorithms of the Swift standard library, so that a seeded
//! generator draws the numbers it draws on a device.

use std::cell::RefCell;
use std::rc::Rc;

use swiftpeek_syntax::Span;

use crate::call::CallArg;
use crate::interp::{Ctx, Interp, R};
use crate::value::{BindingValue, Str, Value};

/// Where the numbers come from.
pub(crate) enum Source {
    /// The sequence of the interpreter.
    Own,
    /// A `RandomNumberGenerator` of the project.
    User(Rc<RefCell<Value>>),
}

impl Source {
    /// The generator among the evaluated arguments of a call.
    pub(crate) fn of(args: &[(Option<Str>, Value)]) -> Self {
        args.iter()
            .find(|(l, _)| l.as_deref() == Some("using"))
            .and_then(|(_, v)| match v {
                Value::Binding(b) => match &**b {
                    BindingValue::Cell(c)
                        if matches!(&*c.borrow(), Value::Struct(_) | Value::Object(_)) =>
                    {
                        Some(Self::User(Rc::clone(c)))
                    }
                    _ => None,
                },
                _ => None,
            })
            .unwrap_or(Self::Own)
    }

    fn next(&self, interp: &mut Interp, span: Span, ctx: &Ctx) -> R<u64> {
        let Self::User(cell) = self else {
            return Ok(interp.next_random());
        };
        let generator = cell.borrow().clone();
        let v = interp.call_mutating(cell, generator, "next", span, ctx)?;
        Ok(crate::ops::bits(&v).unwrap_or(0))
    }

    /// A number in `0..<bound` (`RandomNumberGenerator.next(upperBound:)`).
    pub(crate) fn below(&self, interp: &mut Interp, bound: u64, span: Span, ctx: &Ctx) -> R<u64> {
        if matches!(self, Self::Own) {
            return Ok(interp.next_random() % bound.max(1));
        }
        let wide = |r: u64| {
            let m = u128::from(r) * u128::from(bound);
            #[allow(clippy::cast_possible_truncation)]
            ((m >> 64) as u64, m as u64)
        };
        let (mut high, mut low) = wide(self.next(interp, span, ctx)?);
        if low < bound {
            let threshold = bound.wrapping_neg() % bound.max(1);
            while low < threshold {
                interp.tick(ctx.file, span)?;
                (high, low) = wide(self.next(interp, span, ctx)?);
            }
        }
        Ok(high)
    }

    /// A number in `0..<1` (`0...1` if `closed`), as `Double.random(in:using:)` draws it.
    #[allow(clippy::cast_precision_loss)]
    pub(crate) fn unit(&self, interp: &mut Interp, closed: bool, span: Span, ctx: &Ctx) -> R<f64> {
        const MAX: u64 = 1 << 53;
        let r = match self {
            Self::Own => interp.next_random() >> 11,
            Self::User(_) if closed => self.below(interp, MAX + 1, span, ctx)?,
            Self::User(_) => self.next(interp, span, ctx)? & (MAX - 1),
        };
        Ok(r as f64 / MAX as f64)
    }

    /// `Bool.random(using:)`.
    pub(crate) fn bool(&self, interp: &mut Interp, span: Span, ctx: &Ctx) -> R<bool> {
        Ok(match self {
            Self::Own => interp.next_random() & 1 == 1,
            Self::User(_) => (self.next(interp, span, ctx)? >> 17) & 1 == 0,
        })
    }

    /// `shuffled(using:)`.
    pub(crate) fn shuffle(
        &self,
        interp: &mut Interp,
        mut v: Vec<Value>,
        span: Span,
        ctx: &Ctx,
    ) -> R<Vec<Value>> {
        let n = v.len();
        if matches!(self, Self::Own) {
            for i in (1..n).rev() {
                let bound = u64::try_from(i + 1).unwrap_or(1);
                let j = usize::try_from(interp.next_random() % bound).unwrap_or(0);
                v.swap(i, j);
            }
            return Ok(v);
        }
        for i in 0..n.saturating_sub(1) {
            let left = u64::try_from(n - i).unwrap_or(1);
            let j = usize::try_from(self.below(interp, left, span, ctx)?).unwrap_or(0);
            v.swap(i, i + j);
        }
        Ok(v)
    }
}

/// `true` for the standard functions that take a `using:` generator.
fn takes_generator(name: &str) -> bool {
    matches!(
        name.rsplit('.').next().unwrap_or(name),
        "random" | "randomElement" | "shuffled" | "shuffle"
    )
}

impl Interp {
    /// Replaces the `using: &generator` argument of a standard function by a cell; what the
    /// function draws from it is written back with [`Interp::write_generator`].
    pub(crate) fn generator_cell(
        &mut self,
        name: &str,
        args: &mut [CallArg<'_>],
        ctx: &Ctx,
    ) -> R<Option<(crate::place::Place, Rc<RefCell<Value>>)>> {
        if !takes_generator(name) {
            return Ok(None);
        }
        for a in args.iter_mut() {
            if a.label.as_deref() == Some("using")
                && let Some((place, cell)) = self.inout_cell(a, ctx)?
            {
                return Ok(Some((place, cell)));
            }
        }
        Ok(None)
    }

    /// Stores what is left of a generator after a call.
    pub(crate) fn write_generator(
        &mut self,
        cell: Option<(crate::place::Place, Rc<RefCell<Value>>)>,
        span: Span,
        ctx: &Ctx,
    ) -> R<()> {
        if let Some((place, cell)) = cell {
            let v = cell.borrow().clone();
            self.assign_place(&place, v, span, ctx)?;
        }
        Ok(())
    }
}
