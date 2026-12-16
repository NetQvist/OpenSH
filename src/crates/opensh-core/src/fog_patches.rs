//! Fog patches (`documentation/simulation/sensors-light-weather.md`, "Weather", Fog patches).
//!
//! Sea fog is seldom even: banks a few kilometres across, with thinner lanes between them.
//! Over the weather's own fog (the scenario's, varied by the coarse fronts) this field
//! thickens and thins the fog by position: value noise on a square world lattice of
//! [`CELL_M`] cells (one random number per corner from the scenario's seed, a smoothstep
//! between corners) plus a finer octave, drifting with the weather's fronts. The fog
//! visibility at a place is the weather's divided by [`SPREAD`] raised to the patch value
//! there (−1 thin .. 1 thick) times the fog's patchiness ([`patchiness`]: none in clear
//! air, full from the first fog level). The value is anchored to zero at the player's
//! start, so a scenario begins in exactly its own fog. The simulation (sighting ranges)
//! and the renderer (the drawn fog) read this one function, so the picture shows the fog
//! the lookouts see through. The data has no such field: the constants are *guesses*
//! (`documentation/open-values.md`).

use glam::DVec2;

use crate::rng::{GOLDEN, splitmix64, unit_f64};
use crate::visibility::fog_level_visibility;

/// Side of one lattice cell of the coarse octave (m): a fog bank spans about this. *Guess*
/// (sea fog banks are a few to some tens of kilometres across).
pub const CELL_M: f64 = 6_000.0;
/// The finer octave's cell (m) and its weight against the coarse one. *Guesses.*
pub const FINE_CELL_M: f64 = 2_300.0;
/// See [`FINE_CELL_M`].
pub const FINE_WEIGHT: f64 = 0.35;
/// The fog visibility is divided (patch value 1) or multiplied (−1) by this at full
/// patchiness. *Guess.*
pub const SPREAD: f64 = 3.0;

/// How patchy a fog of visibility `fog_visibility_m` is, 0..1: none in the clear day's
/// haze (the fog level 0 visibility) and above, full at the first fog level's visibility
/// and below, log-linear between. *Our choice*: haze is even, fog lies in banks.
pub fn patchiness(fog_visibility_m: f64) -> f64 {
    if !fog_visibility_m.is_finite() || fog_visibility_m <= 0.0 {
        return 0.0;
    }
    let clear = fog_level_visibility(0).ln();
    let first = fog_level_visibility(1).ln();
    ((clear - fog_visibility_m.ln()) / (clear - first)).clamp(0.0, 1.0)
}

/// One scenario's fog patches: everything a reader needs to evaluate the field anywhere.
/// The default has no patches (factor 1 everywhere).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FogPatches {
    /// The scenario's seed.
    pub seed: u64,
    /// How far the pattern has drifted (m, world x/z; the weather's fronts' drift).
    pub offset: DVec2,
    /// The raw patch value at the player's start (subtracted everywhere).
    pub anchor: f64,
    /// Patchiness 0..1 now ([`patchiness`] of the fog where the player is).
    pub strength: f64,
}

impl FogPatches {
    /// No patches anywhere.
    pub const NONE: Self = Self {
        seed: 0,
        offset: DVec2::ZERO,
        anchor: 0.0,
        strength: 0.0,
    };

    /// The patch value −1 (thin) .. 1 (thick) at world position `p` (x/z, m), anchored.
    pub fn value(&self, p: DVec2) -> f64 {
        (raw(self.seed, p - self.offset) - self.anchor).clamp(-1.0, 1.0)
    }

    /// The factor on the fog visibility at `p`: [`SPREAD`]^(−strength × value). 1 without
    /// patches.
    pub fn factor(&self, p: DVec2) -> f64 {
        if self.strength <= 0.0 || !self.strength.is_finite() {
            return 1.0;
        }
        SPREAD.powf(-self.strength.min(1.0) * self.value(p))
    }

    /// No patches anywhere (factor 1).
    pub fn is_flat(&self) -> bool {
        self.strength <= 0.0 || !self.strength.is_finite()
    }
}

/// The unanchored patch value at `p` (pattern coordinates, m): two octaves of value noise,
/// −1..1.
pub fn raw(seed: u64, p: DVec2) -> f64 {
    let coarse = octave(seed, p / CELL_M, 0x464F_4750_4131);
    let fine = octave(
        seed,
        p / FINE_CELL_M + DVec2::new(0.37, 0.61),
        0x464F_4750_4132,
    );
    (coarse + FINE_WEIGHT * fine) / (1.0 + FINE_WEIGHT)
}

/// Smooth value noise −1..1 at `q` (in cells).
fn octave(seed: u64, q: DVec2, salt: u64) -> f64 {
    let (i, j) = (q.x.floor(), q.y.floor());
    let s = |t: f64| t * t * (3.0 - 2.0 * t);
    let (sx, sy) = (s(q.x - i), s(q.y - j));
    let v = |di: f64, dj: f64| lattice(seed ^ salt, (i + di) as i64, (j + dj) as i64);
    let a = v(0.0, 0.0) + (v(1.0, 0.0) - v(0.0, 0.0)) * sx;
    let b = v(0.0, 1.0) + (v(1.0, 1.0) - v(0.0, 1.0)) * sx;
    a + (b - a) * sy
}

/// The lattice value −1..1 at corner (`i`, `j`).
fn lattice(seed: u64, i: i64, j: i64) -> f64 {
    let n = (i as u64).wrapping_mul(GOLDEN) ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    2.0 * unit_f64(splitmix64(seed ^ splitmix64(n))) - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haze_is_even_and_fog_is_patchy() {
        assert_eq!(patchiness(fog_level_visibility(0)), 0.0);
        assert_eq!(patchiness(30_000.0), 0.0);
        assert_eq!(patchiness(fog_level_visibility(1)), 1.0);
        assert_eq!(patchiness(fog_level_visibility(3)), 1.0);
        let mid = patchiness(15_500.0);
        assert!(mid > 0.0 && mid < 1.0, "{mid}");
        assert_eq!(patchiness(f64::NAN), 0.0);
    }

    #[test]
    fn patches_vary_within_the_spread_and_start_at_the_anchor() {
        let start = DVec2::new(1200.0, -800.0);
        let mut f = FogPatches {
            seed: 9,
            strength: 1.0,
            ..FogPatches::NONE
        };
        f.anchor = raw(f.seed, start - f.offset);
        assert!((f.factor(start) - 1.0).abs() < 1e-12);
        let (mut lo, mut hi) = (f64::INFINITY, 0.0f64);
        for k in 0..400 {
            let p = DVec2::new(k as f64 * 731.0, (k % 37) as f64 * 1913.0);
            let x = f.factor(p);
            assert!((1.0 / SPREAD - 1e-9..=SPREAD + 1e-9).contains(&x), "{x}");
            lo = lo.min(x);
            hi = hi.max(x);
        }
        assert!(lo < 0.7 && hi > 1.4, "{lo} {hi}");
        // Smooth: 50 m apart the fog barely changes.
        let a = f.factor(DVec2::new(5000.0, 5000.0));
        let b = f.factor(DVec2::new(5050.0, 5000.0));
        assert!((a / b - 1.0).abs() < 0.05, "{a} {b}");
        // No patches: 1 everywhere.
        assert_eq!(FogPatches::NONE.factor(DVec2::new(3e4, 1e4)), 1.0);
    }

    #[test]
    fn the_pattern_drifts_with_its_offset() {
        let f = FogPatches {
            seed: 4,
            strength: 1.0,
            ..FogPatches::NONE
        };
        let moved = FogPatches {
            offset: DVec2::new(2500.0, 0.0),
            ..f
        };
        let p = DVec2::new(7000.0, 300.0);
        assert_eq!(moved.factor(p + DVec2::new(2500.0, 0.0)), f.factor(p));
    }
}
