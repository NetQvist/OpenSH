//! Reproducible sine and cosine for wave phases (ADR 0013, ADR 0015).
//!
//! The time evolution of every wave component needs `sin`/`cos` of a phase. Platform maths
//! libraries may differ in the last bit between systems, so phases use this polynomial
//! version built from additions and multiplications only (no FMA, no fast-math): the result
//! is bit-identical wherever IEEE-754 `f32` arithmetic is. The angle is given in **turns**
//! (1 turn = 2π), which makes the range reduction exact.

use std::f32::consts::TAU;

/// Round to the nearest integer (ties to even) for |x| < 2^22, by adding and removing
/// 1.5 · 2^23: exact IEEE arithmetic, no library call (the baseline x86-64 target has no
/// rounding instruction, so `f32::round` is a function call). Never folded away, since
/// Rust does not reassociate floating-point operations.
fn round_small(x: f32) -> f32 {
    const MAGIC: f32 = 12_582_912.0; // 1.5 · 2^23
    (x + MAGIC) - MAGIC
}

/// `(sin, cos)` of `2π · turns`. Absolute error below 2e-7 for |turns| < 2^22 (beyond, the
/// fractional part is not representable in `f32` anyway; reduce in `f64` first).
pub fn sincos_turns(turns: f32) -> (f32, f32) {
    // Reduce to [-0.5, 0.5] turns, then to an octant [-1/8, 1/8] plus a quadrant index.
    let r = turns - round_small(turns);
    let q = round_small(r * 4.0);
    let f = r - q * 0.25;
    let x = f * TAU;
    let x2 = x * x;
    // Taylor series to x^9 / x^10; on |x| <= π/4 the truncation error is below 3e-8.
    let s = x
        * (1.0
            + x2 * (-1.0 / 6.0
                + x2 * (1.0 / 120.0 + x2 * (-1.0 / 5040.0 + x2 * (1.0 / 362_880.0)))));
    let c = 1.0
        + x2 * (-0.5
            + x2 * (1.0 / 24.0
                + x2 * (-1.0 / 720.0 + x2 * (1.0 / 40_320.0 + x2 * (-1.0 / 3_628_800.0)))));
    // Quadrant rotation without branches (phases are random, branches would mispredict):
    // q = 0: (s, c), 1: (c, −s), 2: (−s, −c), 3: (−c, s).
    let q = q as i32;
    let (a, b) = if q & 1 == 0 { (s, c) } else { (c, s) };
    let sign_sin = (1 - (q & 2)) as f32;
    let sign_cos = (1 - ((q + 1) & 2)) as f32;
    (a * sign_sin, b * sign_cos)
}

/// Fractional part of `x` in `[0, 1)`, computed in `f64` (exact for the remainder).
pub fn frac(x: f64) -> f64 {
    x.rem_euclid(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_std_to_2e7() {
        let mut worst = 0.0f32;
        for i in -40_000..=40_000 {
            let t = i as f32 / 9_973.0;
            let (s, c) = sincos_turns(t);
            let a = f64::from(t) * std::f64::consts::TAU;
            worst = worst
                .max((f64::from(s) - a.sin()).abs() as f32)
                .max((f64::from(c) - a.cos()).abs() as f32);
        }
        assert!(worst < 2e-7, "worst error {worst}");
    }

    #[test]
    fn exact_quadrants() {
        assert_eq!(sincos_turns(0.0), (0.0, 1.0));
        assert_eq!(sincos_turns(0.25), (1.0, -0.0));
        assert_eq!(sincos_turns(-0.25).0, -1.0);
        assert_eq!(sincos_turns(1000.5).1, -1.0);
        assert_eq!(round_small(2.5), 2.0);
        assert_eq!(round_small(-3.7), -4.0);
    }
}
