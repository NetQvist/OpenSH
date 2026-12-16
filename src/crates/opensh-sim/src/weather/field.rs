//! Weather by position (`documentation/simulation/sensors-light-weather.md`, "Weather").
//!
//! The scenario's weather ([`super::DynamicWeather`]) is the weather of the region; this
//! coarse field lays drifting fronts over it, so two places some tens of kilometres apart
//! can have different fog, rain and wind. The field is value noise on a square lattice of
//! [`CELL_M`] cells (one random number per lattice corner, a hash of the scenario seed),
//! smoothly blended between the corners; the whole pattern drifts downwind at
//! [`FRONT_SPEED_SHARE`] of the wind, so fog banks and squalls pass over a boat that lies
//! still. The anomaly is anchored to zero at the player's start, so a mission begins in
//! exactly its own weather. The data has no such field: every constant here is a *guess*
//! (`documentation/open-values.md`).

use glam::DVec2;
use opensh_core::fog_patches::{self, FogPatches};
use opensh_core::visibility;

use super::{Conditions, MAX_WIND};

/// Side of one lattice cell (m): a weather feature (a fog bank, a squall line) spans about
/// this. *Guess* (fronts and fog banks are tens to hundreds of kilometres across).
pub const CELL_M: f64 = 60_000.0;
/// Fronts drift downwind at this share of the wind speed. *Guess.*
pub const FRONT_SPEED_SHARE: f64 = 0.6;
/// Slowest drift of the fronts (m/s), so a calm does not freeze the pattern. *Guess.*
pub const FRONT_MIN_SPEED: f64 = 2.0;
/// Wind added at a full anomaly (m/s). *Guess.*
pub const WIND_SPREAD: f64 = 3.0;
/// Fog visibility divided (anomaly 1) or multiplied (−1) by this. *Guess.*
pub const FOG_SPREAD: f64 = 3.0;
/// Precipitation intensity added at a full anomaly. *Guess.*
pub const PRECIP_SPREAD: f64 = 0.4;
/// Cloud cover added at a full anomaly. *Guess.*
pub const CLOUD_SPREAD: f64 = 0.3;
/// Anomaly strength of a campaign patrol's weather. *Our choice.*
pub const PATROL_AMPLITUDE: f64 = 1.0;
/// Anomaly strength of a mission whose weather may vary (half a patrol's: a mission's
/// weather stays near its author's). *Our choice.* A fixed mission weather has none.
pub const MISSION_AMPLITUDE: f64 = 0.5;

/// The field's running state (saved with the weather).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FieldState {
    /// How far the pattern has drifted since the start (m, world x/z).
    pub offset: DVec2,
    /// The raw anomaly at the player's start (subtracted everywhere); `None` until the first
    /// update.
    pub anchor: Option<f64>,
    /// Where the weather is "here": the player's position at the last update (x/z).
    pub at: DVec2,
    /// The scenario seed (set at each update).
    pub seed: u64,
    /// The raw fog-patch value at the player's start (`opensh_core::fog_patches`); `None`
    /// until the first update.
    pub patch_anchor: Option<f64>,
}

impl FieldState {
    /// The anomaly −1..1 at `p` (x/z), before the amplitude: the raw noise less the anchor.
    /// 0 before the field is anchored.
    pub fn anomaly(&self, p: DVec2) -> f64 {
        let Some(anchor) = self.anchor else {
            return 0.0;
        };
        (noise(self.seed, p - self.offset) - anchor).clamp(-1.0, 1.0)
    }

    /// Moves the pattern downwind for `dt` seconds under `c`'s wind.
    pub fn drift(&mut self, c: &Conditions, dt: f64) {
        if dt.is_nan() || dt <= 0.0 {
            return;
        }
        let speed = (c.wind_speed * FRONT_SPEED_SHARE).max(FRONT_MIN_SPEED);
        self.offset += crate::sea::wind_direction(c.wind_heading_deg) * speed * dt;
    }

    /// Anchors the field at `p` (the player's start) if not anchored yet.
    pub fn anchor_at(&mut self, p: DVec2) {
        if self.anchor.is_none() {
            self.anchor = Some(noise(self.seed, p - self.offset));
        }
        if self.patch_anchor.is_none() {
            self.patch_anchor = Some(fog_patches::raw(self.seed, p - self.offset));
        }
    }

    /// The fog patches of this field with patchiness `strength` (none before the first
    /// update): they drift with the fronts and are anchored at the player's start.
    pub fn patches(&self, strength: f64) -> FogPatches {
        match self.patch_anchor {
            Some(anchor) => FogPatches {
                seed: self.seed,
                offset: self.offset,
                anchor,
                strength,
            },
            None => FogPatches::NONE,
        }
    }
}

/// `base` shifted by the anomaly `x` (−1 better .. 1 worse, amplitude applied).
pub fn apply(base: &Conditions, x: f64) -> Conditions {
    if x == 0.0 || !x.is_finite() {
        return *base;
    }
    let clear = visibility::fog_level_visibility(0);
    let thick = visibility::fog_level_visibility(3);
    let wind = (base.wind_speed + x * WIND_SPREAD).clamp(0.0, MAX_WIND);
    let sea_wind = (base.sea_wind_speed + x * WIND_SPREAD).clamp(0.0, MAX_WIND);
    Conditions {
        fog_visibility_m: within_fog_range(
            base.fog_visibility_m * FOG_SPREAD.powf(-x),
            base.fog_visibility_m,
            clear,
            thick,
        ),
        cloud_cover: (base.cloud_cover + x * CLOUD_SPREAD).clamp(0.0, 1.0),
        deck: base.deck,
        precip_intensity: (base.precip_intensity + x * PRECIP_SPREAD).clamp(0.0, 1.0),
        wind_speed: wind,
        wind_heading_deg: base.wind_heading_deg,
        sea_wind_speed: sea_wind,
        sea_wind_heading_deg: base.sea_wind_heading_deg,
    }
}

/// `v` kept between the thickest fog level `thick` and clear air `clear`, or `base` where
/// that lies outside them.
fn within_fog_range(v: f64, base: f64, clear: f64, thick: f64) -> f64 {
    v.clamp(thick.min(base), clear.max(base))
}

/// `c` with its fog thickened or thinned by the fog patches `patches` at `p` (x/z, m),
/// patchy as its own fog is ([`fog_patches::patchiness`]); kept between the thickest fog
/// level and clear air.
pub fn with_patches(c: &Conditions, patches: &FogPatches, p: DVec2) -> Conditions {
    let strength = fog_patches::patchiness(c.fog_visibility_m);
    if strength <= 0.0 {
        return *c;
    }
    let f = FogPatches {
        strength,
        ..*patches
    }
    .factor(p);
    Conditions {
        fog_visibility_m: within_fog_range(
            c.fog_visibility_m * f,
            c.fog_visibility_m,
            visibility::fog_level_visibility(0),
            visibility::fog_level_visibility(3),
        ),
        ..*c
    }
}

/// Smooth value noise −1..1 at `p` (m) for `seed`: lattice values blended with a
/// smoothstep.
pub fn noise(seed: u64, p: DVec2) -> f64 {
    let q = p / CELL_M;
    let (i, j) = (q.x.floor(), q.y.floor());
    let (fx, fy) = (q.x - i, q.y - j);
    let s = |t: f64| t * t * (3.0 - 2.0 * t);
    let (sx, sy) = (s(fx), s(fy));
    let v = |di: f64, dj: f64| lattice(seed, (i + di) as i64, (j + dj) as i64);
    let a = v(0.0, 0.0) + (v(1.0, 0.0) - v(0.0, 0.0)) * sx;
    let b = v(0.0, 1.0) + (v(1.0, 1.0) - v(0.0, 1.0)) * sx;
    a + (b - a) * sy
}

/// The lattice value −1..1 at corner (`i`, `j`).
fn lattice(seed: u64, i: i64, j: i64) -> f64 {
    let n = (i as u64).wrapping_mul(opensh_core::rng::GOLDEN)
        ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    2.0 * super::roll(seed ^ 0x4649_454C_4400_0000, n, 0x51) - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::Weather as Levels;

    #[test]
    fn the_field_is_zero_at_the_anchor_and_varies_away() {
        let mut f = FieldState {
            seed: 7,
            ..FieldState::default()
        };
        f.anchor_at(DVec2::ZERO);
        assert_eq!(f.anomaly(DVec2::ZERO), 0.0);
        let spread = (0..20)
            .map(|k| {
                f.anomaly(DVec2::new(k as f64 * 37_000.0, -k as f64 * 23_000.0))
                    .abs()
            })
            .fold(0.0, f64::max);
        assert!(spread > 0.2, "{spread}");
        // Worse weather where the anomaly is positive.
        let base = Conditions::settled(&Levels {
            wind_speed: 8.0,
            ..Levels::default()
        });
        let worse = apply(&base, 1.0);
        assert!(worse.wind_speed > base.wind_speed);
        assert!(worse.fog_visibility_m <= base.fog_visibility_m);
        assert!(apply(&base, -1.0).fog_visibility_m <= visibility::fog_level_visibility(0));
        // The pattern drifts downwind.
        f.drift(&base, 3600.0);
        assert!(f.offset.length() > 10_000.0);
    }
}
