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
}
