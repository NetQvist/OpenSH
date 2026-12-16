//! Small scalar helpers: smooth steps.
//!
//! Each function is the exact expression its former copies used (results feed saves,
//! replay hashes and pictures compared byte for byte): keep the operation order.

/// Hermite smooth step of `x` between the edges `e0` and `e1`: `t = (x − e0) / (e1 − e0)`
/// clamped to `0..=1`, then `t² (3 − 2t)`.
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// [`smoothstep`] in `f64`.
pub fn smoothstep_f64(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The smooth step on `0..1`: `t` clamped to `0..=1`, then `t² (3 − 2t)`.
pub fn smooth01(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// [`smooth01`] in `f64`.
pub fn smooth01_f64(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_and_middle() {
        assert_eq!(smoothstep(1.0, 3.0, 0.0), 0.0);
        assert_eq!(smoothstep(1.0, 3.0, 2.0), 0.5);
        assert_eq!(smoothstep(1.0, 3.0, 9.0), 1.0);
        // Falling edges (e0 > e1) run the other way.
        assert_eq!(smoothstep(3.0, 1.0, 3.0), 0.0);
        assert_eq!(smoothstep_f64(-1.0, 1.0, 0.0), 0.5);
        assert_eq!(smooth01(-2.0), 0.0);
        assert_eq!(smooth01(0.5), 0.5);
        assert_eq!(smooth01_f64(7.0), 1.0);
    }

    #[test]
    fn same_bits_as_the_former_copies() {
        let old = |e0: f32, e1: f32, x: f32| {
            let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        for x in [-0.3f32, 0.1, 0.333, 0.71, 1.4] {
            assert_eq!(
                smoothstep(0.05, 0.9, x).to_bits(),
                old(0.05, 0.9, x).to_bits()
            );
            assert_eq!(smooth01(x).to_bits(), old(0.0, 1.0, x).to_bits());
            let x = f64::from(x);
            assert_eq!(smooth01_f64(x), smoothstep_f64(0.0, 1.0, x));
        }
    }
}
