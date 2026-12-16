//! Deterministic random-number building blocks (ADR 0010, ADR 0016: results depend on seeds
//! and identities, never on call order or thread count).
//!
//! SplitMix64 (Steele, Lea, Flood 2014; public-domain constants) for counter-based hashes,
//! Marsaglia's xorshift64 and Vigna's xorshift64* for small sequential streams. Each
//! function is the exact bit mixing its former copies used.

/// The 64-bit golden-ratio increment of SplitMix64.
pub const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;

/// SplitMix64's finaliser alone (no increment).
pub fn finalize(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// One SplitMix64 step: `z + GOLDEN`, then [`finalize`].
pub fn splitmix64(z: u64) -> u64 {
    finalize(z.wrapping_add(GOLDEN))
}

/// A uniform number in `[0, 1)` from the top 53 bits of `bits`.
pub fn unit_f64(bits: u64) -> f64 {
    (bits >> 11) as f64 / (1u64 << 53) as f64
}

/// A uniform number in `[0, 1)` from the top 24 bits of `bits` (`(bits >> 40) / 2²⁴`).
pub fn unit_f32(bits: u64) -> f32 {
    (bits >> 40) as f32 / (1u64 << 24) as f32
}

/// A uniform number in `[0, 1)` from the top 24 bits of a 32-bit hash (`(h >> 8) / 2²⁴`).
pub fn unit_f32_of_u32(h: u32) -> f32 {
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// A 32-bit integer finaliser (xor-shifts 15, 12, 15; multipliers `0x2C1B_3C6D`,
/// `0x297A_2D39`): the effects' and the eyepiece's hashes run their input through it.
pub fn mix32(mut h: u32) -> u32 {
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    h
}

/// The 64-bit finaliser `fmix64` of Appleby's Murmur hash, version 3 (public domain).
pub fn fmix64(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    x = x.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    x ^ (x >> 33)
}

/// Marsaglia's xorshift64 (shifts 13, 7, 17): advances `state` and returns the new state.
/// `state` must not be 0.
pub fn xorshift64(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

/// Vigna's xorshift64* (shifts 12, 25, 27, multiplier `0x2545_F491_4F6C_DD1D`): advances
/// `state` and returns the scrambled output. `state` must not be 0.
pub fn xorshift64_star(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *state = x;
    x.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_values() {
        // SplitMix64's first output from seed 0 (the reference sequence).
        assert_eq!(splitmix64(0), 0xE220_A839_7B1D_CDAF);
        assert_eq!(finalize(GOLDEN), splitmix64(0));
        let u = unit_f64(u64::MAX);
        assert!(u < 1.0 && u > 0.999_999);
        let mut s = 1;
        assert_eq!(xorshift64(&mut s), s);
        assert_ne!(s, 1);
        let mut t = 1;
        let a = xorshift64_star(&mut t);
        assert_eq!(a, t.wrapping_mul(0x2545_F491_4F6C_DD1D));
    }

    #[test]
    fn small_mixers_and_conversions() {
        assert_eq!(unit_f32(0), 0.0);
        let top = unit_f32(u64::MAX);
        assert!(top < 1.0 && top > 0.999_999);
        assert_eq!(unit_f32_of_u32(u32::MAX), top);
        assert_eq!(unit_f32_of_u32(1 << 31), 0.5);
        // The former inline forms give the same bits.
        for b in [1u64, 0xDEAD_BEEF_0123_4567, u64::MAX / 3] {
            let old = (b >> 40) as f32 / (1u64 << 24) as f32;
            assert_eq!(unit_f32(b).to_bits(), old.to_bits());
            let h = (b >> 7) as u32;
            let old32 = (h >> 8) as f32 * (1.0 / 16_777_216.0);
            assert_eq!(unit_f32_of_u32(h).to_bits(), old32.to_bits());
        }
        assert_eq!(mix32(0), 0);
        assert_ne!(mix32(1), 1);
        assert_eq!(fmix64(0), 0);
        assert_ne!(fmix64(1), finalize(1));
    }
}
