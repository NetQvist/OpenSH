//! Relief byte → height in metres (`notes/formats/bfd.md`, "Relief byte").
//!
//! What the data shows (Confirmed/Likely): 46 is sea level, 0..45 sea floor (0 = deep
//! ocean), 47..255 land, strongly compressive (about one step per metre near sea level, tens
//! of metres per step in mountains); 49 is a fill for land at or below sea level and ice
//! shelves.
//!
//! **The metre values are provisional (confidence Low).** Land uses the note's fit
//! `v = 46 + 40 ln(1 + h / 50 m)`, inverted. The sea floor has no evidence for metres at
//! all; it uses the same shape with a steeper scale chosen so that 0 (deep ocean) maps to
//! about -4,000 m. Replace both once black-box observations exist; everything that needs a
//! height goes through [`metres`], so this is the only place to change.

use std::sync::LazyLock;

/// Relief byte of sea level.
pub const SEA_LEVEL: u8 = 46;
/// Relief byte used for land at or below sea level and for ice shelves (a fill value).
pub const BELOW_SEA_LEVEL_FILL: u8 = 49;

/// Land: bytes per e-fold of `(1 + h / LAND_H0)`.
const LAND_STEPS_PER_E: f64 = 40.0;
const LAND_H0: f64 = 50.0;
/// Sea floor: chosen so that byte 0 is about -4,000 m (assumption, no data evidence).
const SEA_STEPS_PER_E: f64 = 46.0 / 4.394_449_154_672_439; // 46 / ln(81)
const SEA_H0: f64 = 50.0;

static TABLE: LazyLock<[f32; 256]> = LazyLock::new(|| {
    let mut t = [0.0f32; 256];
    for (v, out) in t.iter_mut().enumerate() {
        let steps = v as f64 - f64::from(SEA_LEVEL);
        let h = if steps >= 0.0 {
            LAND_H0 * ((steps / LAND_STEPS_PER_E).exp() - 1.0)
        } else {
            -SEA_H0 * ((-steps / SEA_STEPS_PER_E).exp() - 1.0)
        };
        *out = h as f32;
    }
    t
});

/// Height in metres for a relief byte (provisional, see the module docs).
pub fn metres(relief: u8) -> f32 {
    TABLE[usize::from(relief)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monotonic_and_anchored() {
        assert_eq!(metres(SEA_LEVEL), 0.0);
        assert!((metres(0) + 4_000.0).abs() < 1.0);
        assert!(
            metres(47) > 0.0 && metres(47) < 2.0,
            "about a metre per step near 46"
        );
        for v in 1..=255u8 {
            assert!(metres(v) > metres(v - 1));
        }
        // The note's anchors: ~183 m at 109, several km at 232.
        assert!((150.0..250.0).contains(&metres(109)));
        assert!((3_000.0..6_000.0).contains(&metres(232)));
    }
}
