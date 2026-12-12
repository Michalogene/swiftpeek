//! Sine and cosine from polynomials, for arcs drawn by the runtime (gauges). libm's `sin_cos`
//! may differ in the last bit between platforms, which would make goldens drift (ADR-0008 §7);
//! these use only additions, multiplications and `floor`, which are exact IEEE operations.

/// `(sin, cos)` of an angle given in turns (1.0 = 360°), accurate to about 1e-7.
#[must_use]
pub fn sin_cos_turns(turns: f32) -> (f32, f32) {
    if !turns.is_finite() {
        return (0.0, 1.0);
    }
    let t = f64::from(turns);
    // Reduce to [-1/8, 1/8] turn around the nearest quarter.
    let q = (t * 4.0 + 0.5).floor();
    let r = t - q * 0.25;
    let x = r * std::f64::consts::TAU;
    let x2 = x * x;
    // Taylor series to x^11 / x^12: |x| <= π/4, error < 1e-10.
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
    let quadrant = (q as i64).rem_euclid(4);
    let (sin, cos) = match quadrant {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    };
    #[allow(clippy::cast_possible_truncation)]
    (sin as f32, cos as f32)
}

#[cfg(test)]
mod tests {
    use super::sin_cos_turns;

    #[test]
    fn matches_known_angles() {
        let close = |a: f32, b: f32| (a - b).abs() < 1e-6;
        for (t, s, c) in [
            (0.0, 0.0, 1.0),
            (0.25, 1.0, 0.0),
            (0.5, 0.0, -1.0),
            (0.75, -1.0, 0.0),
            (1.0, 0.0, 1.0),
            (-0.25, -1.0, 0.0),
            (
                0.125,
                std::f32::consts::FRAC_1_SQRT_2,
                std::f32::consts::FRAC_1_SQRT_2,
            ),
        ] {
            let (ss, cc) = sin_cos_turns(t);
            assert!(close(ss, s) && close(cc, c), "{t}: {ss} {cc}");
        }
        for i in 0..1000 {
            let t = i as f32 / 997.0 - 0.3;
            let (s, c) = sin_cos_turns(t);
            let a = f64::from(t) * std::f64::consts::TAU;
            assert!((f64::from(s) - a.sin()).abs() < 1e-6);
            assert!((f64::from(c) - a.cos()).abs() < 1e-6);
        }
        assert_eq!(sin_cos_turns(f32::NAN), (0.0, 1.0));
    }
}
