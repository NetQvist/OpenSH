//! Seeded, counter-based random numbers for wave phases (ADR 0015).
//!
//! Every spectrum cell draws its two Gaussian numbers from a hash of `(seed, cascade, cell)`
//! instead of a sequential stream, so the result does not depend on iteration order or
//! thread count (ADR 0010) and a cell keeps its numbers when the sea state changes.
//! The mixer is SplitMix64's finaliser (Steele, Lea, Flood 2014, public domain constants).

const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;

fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// 64 random bits for the counter `(a, b, c)` under `seed`.
pub fn hash(seed: u64, a: u64, b: u64, c: u64) -> u64 {
    let mut h = mix(seed.wrapping_add(GOLDEN));
    h = mix(h ^ a.wrapping_add(GOLDEN.wrapping_mul(2)));
    h = mix(h ^ b.wrapping_add(GOLDEN.wrapping_mul(3)));
    mix(h ^ c.wrapping_add(GOLDEN.wrapping_mul(4)))
}

/// Uniform in the open interval (0, 1) from 53 random bits.
fn unit_open(bits: u64) -> f64 {
    ((bits >> 11) as f64 + 0.5) * (1.0 / (1u64 << 53) as f64)
}

/// Two independent standard normal numbers for the counter `(a, b)` (Box–Muller).
pub fn gaussian_pair(seed: u64, a: u64, b: u64) -> (f64, f64) {
    let u1 = unit_open(hash(seed, a, b, 0));
    let u2 = unit_open(hash(seed, a, b, 1));
    let r = (-2.0 * u1.ln()).sqrt();
    let (s, c) = (std::f64::consts::TAU * u2).sin_cos();
    (r * c, r * s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaussian_moments() {
        let (mut sum, mut sq) = (0.0, 0.0);
        let n = 50_000u64;
        for i in 0..n {
            let (a, b) = gaussian_pair(7, i, 3);
            sum += a + b;
            sq += a * a + b * b;
        }
        let m = sum / (2 * n) as f64;
        let v = sq / (2 * n) as f64 - m * m;
        assert!(m.abs() < 0.02, "mean {m}");
        assert!((v - 1.0).abs() < 0.02, "variance {v}");
    }

    #[test]
    fn seed_and_counter_matter() {
        assert_ne!(hash(1, 2, 3, 4), hash(2, 2, 3, 4));
        assert_ne!(hash(1, 2, 3, 4), hash(1, 3, 2, 4));
        assert_eq!(gaussian_pair(9, 1, 1), gaussian_pair(9, 1, 1));
    }
}
