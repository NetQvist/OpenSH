//! Weather clutter on radar (`documentation/simulation/sensors-radar.md`, "Weather
//! clutter"). Part of [`super`].
//!
//! Waves near a set and rain return echoes of their own, and a small target's echo is lost
//! among them. The sea's clutter is strongest close to the set and fades with range (the
//! sea seen at grazing angles returns less); it grows with the sea state and reaches
//! farther from a higher aerial. Rain clutters every range at once and also weakens the
//! beam, the more the shorter the wave length. A target is seen by the share of its echo
//! that stands out of the clutter: `area² / (area + clutter)`, so a ship's echo (hundreds
//! of square metres) barely changes while a periscope's or a snorkel's (under one square
//! metre) drowns in a rough sea near the set. The same rules hold for the boats' sets and
//! the enemy's (escort and aircraft radars).
//!
//! The data has no clutter: its radar waves and fog weights are 0 in every set
//! (`Sensors.cfg` `Radar waves factor`, `Radar fog factor`), so the range itself takes
//! nothing from the weather; every constant here is a *guess*
//! (`documentation/open-values.md`).

use glam::DVec3;

use super::warning::Band;
use crate::state::{SimState, UnitId};

/// Sea states (WMO) of no sea clutter and of full sea clutter. *Guesses* (white caps from
/// a slight sea; a rough sea fills the near screen).
pub const SEA_CLUTTER_STATE: (f64, f64) = (2.0, 6.0);
/// Clutter echo (m²) of a full sea right by the set. *Guess.*
pub const SEA_CLUTTER_ECHO: f64 = 10.0;
/// Range (m) at which the sea's clutter has fallen to 1/e for an aerial of
/// [`REFERENCE_AERIAL`]; it grows with the square root of the aerial's height. *Guess.*
pub const SEA_CLUTTER_RANGE: f64 = 4000.0;
/// Aerial height (m) of [`SEA_CLUTTER_RANGE`].
pub const REFERENCE_AERIAL: f64 = 10.0;
/// Clutter echo (m²) of the heaviest rain by band (metre, 10 cm, 3 cm). *Guesses* (rain
/// returns grow steeply as the wave length shortens).
pub const RAIN_CLUTTER_ECHO: [f64; 3] = [0.2, 3.0, 8.0];
/// Share of the range lost in the heaviest rain by band (metre, 10 cm, 3 cm). *Guesses.*
pub const RAIN_RANGE_LOSS: [f64; 3] = [0.0, 0.1, 0.3];

/// The weather's clutter at a set: the sea's and the rain's, each 0..1.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Clutter {
    /// Sea clutter 0 (a slight sea or calmer) .. 1 (a rough sea or worse).
    pub sea: f64,
    /// Rain clutter: the precipitation's intensity 0..1.
    pub rain: f64,
}

/// The index of `band` in the per-band tables.
fn slot(band: Band) -> usize {
    match band {
        Band::Metre => 0,
        Band::TenCentimetre => 1,
        Band::ThreeCentimetre => 2,
    }
}

impl Clutter {
    /// No clutter.
    pub const NONE: Self = Self {
        sea: 0.0,
        rain: 0.0,
    };

    /// The clutter of a sea of WMO state `sea_state` and precipitation `rain` (0..1).
    pub fn of(sea_state: f64, rain: f64) -> Self {
        let (lo, hi) = SEA_CLUTTER_STATE;
        let sea = ((sea_state - lo) / (hi - lo)).clamp(0.0, 1.0);
        Self {
            sea: if sea.is_nan() { 0.0 } else { sea },
            rain: if rain.is_nan() {
                0.0
            } else {
                rain.clamp(0.0, 1.0)
            },
        }
    }

    /// How far the sea's clutter reaches (m, its 1/e range) from an aerial `aerial` m up.
    pub fn sea_range(aerial: f64) -> f64 {
        SEA_CLUTTER_RANGE * (aerial.max(0.5) / REFERENCE_AERIAL).sqrt()
    }

    /// The clutter's echo (m²) at `range` from a set of `band` with its aerial `aerial` m
    /// up: the sea's, fading with range, and the rain's.
    pub fn echo(&self, band: Band, range: f64, aerial: f64) -> f64 {
        let r = range / Self::sea_range(aerial);
        self.sea * SEA_CLUTTER_ECHO * (-r * r).exp() + self.rain * RAIN_CLUTTER_ECHO[slot(band)]
    }

    /// The part of a target's echo `area` (m²) that stands out of the clutter at `range`:
    /// `area² / (area + clutter)` (the area itself without clutter).
    pub fn through(&self, band: Band, area: f64, range: f64, aerial: f64) -> f64 {
        let c = self.echo(band, range, aerial);
        if c <= 0.0 || area <= 0.0 {
            return area;
        }
        area * area / (area + c)
    }

    /// The factor the rain leaves on the range of a set of `band`.
    pub fn range_factor(&self, band: Band) -> f64 {
        1.0 - RAIN_RANGE_LOSS[slot(band)] * self.rain
    }

    /// One level 0..1 for the scope: the larger of the two.
    pub fn level(&self) -> f64 {
        self.sea.max(self.rain)
    }
}

/// The clutter at a set on unit `id` at `at` (none unless `Tuning::radar_clutter`, which
/// stays off: twoteam/behaviour_spec_two_team.md 2.15 (A)): the sea state where the unit is
/// (`weather::local_sea`, else the environment's) and the precipitation there.
pub fn at_unit(state: &SimState, id: UnitId, at: DVec3) -> Clutter {
    if !state.tuning.radar_clutter {
        return Clutter::NONE;
    }
    let sea = crate::weather::local_sea::unit_sea_state(state, id)
        .unwrap_or(state.sensors.environment.sea_state);
    let rain = crate::weather::conditions_at(state, at).map_or(0.0, |c| c.precip_intensity);
    Clutter::of(sea, rain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_echoes_drown_near_the_set_in_a_rough_sea() {
        let calm = Clutter::of(1.0, 0.0);
        let rough = Clutter::of(6.0, 0.0);
        assert_eq!(calm, Clutter::NONE);
        assert_eq!(rough.sea, 1.0);
        // A periscope (0.1 m²) at 1.5 km from a 6 m aerial: almost nothing left.
        let scope = rough.through(Band::Metre, 0.1, 1500.0, 6.0);
        assert!(scope < 0.002, "{scope}");
        // A surfaced boat (170 m²) and a ship barely change.
        assert!(rough.through(Band::Metre, 170.0, 1500.0, 6.0) > 0.9 * 170.0);
        // Far out the sea's clutter has gone.
        assert!(rough.through(Band::Metre, 0.1, 15_000.0, 6.0) > 0.099);
        // A higher aerial sees the clutter farther.
        assert!(Clutter::sea_range(20.0) > Clutter::sea_range(6.0));
        assert_eq!(calm.through(Band::Metre, 0.1, 500.0, 6.0), 0.1);
    }

    #[test]
    fn rain_hurts_the_short_waves_most() {
        let rain = Clutter::of(0.0, 1.0);
        assert_eq!(rain.range_factor(Band::Metre), 1.0);
        assert!(rain.range_factor(Band::ThreeCentimetre) < rain.range_factor(Band::TenCentimetre));
        let snorkel = |b| rain.through(b, 0.5, 20_000.0, 10.0);
        assert!(snorkel(Band::ThreeCentimetre) < snorkel(Band::TenCentimetre));
        assert!(snorkel(Band::TenCentimetre) < snorkel(Band::Metre));
        assert_eq!(rain.level(), 1.0);
        assert_eq!(Clutter::of(f64::NAN, f64::NAN), Clutter::NONE);
    }
}
