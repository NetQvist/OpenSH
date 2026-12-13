//! One mechanism for the data sets' extra sensor factors (`documentation/simulation/sensors.md`,
//! "Sensor factors"): the enemy's sensors by year of the war, a boat near the surface,
//! shallow water, thermal layers and moonlight. Stock has none of them
//! ([`SensorFactors::default`] changes nothing); OAE's values come from its global tuning
//! file (*data*, read by the executable: `opensh::profile::load_tuning`).
//!
//! The file names the effects and their sizes but not the arithmetic, so the forms here are
//! *our reading*: an effect `e` with weight `w` (0..1, how fully it applies here) divides a
//! sensor's range by `1 + e × w` ([`impairment`]); on the enemy's sensors `w` is also scaled
//! by the year's factor (the file: 1 = "fully impacted by depth charges, thermal layers
//! etc.", 0.1 = "slightly affected"). Weights fall linearly with depth to the effect's
//! maximum depth.

use opensh_core::astro::JulianDay;

/// A depth-limited effect on hydrophone and sonar (near the surface, shallow water).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DepthEffect {
    /// Effect on hydrophones.
    pub hydrophone: f64,
    /// Effect on sonar.
    pub sonar: f64,
    /// Depth (m) at which the effect has faded out.
    pub max_depth: f64,
}

impl DepthEffect {
    /// The weight at `depth` m: 1 at the surface, falling linearly to 0 at
    /// [`DepthEffect::max_depth`].
    pub fn weight(&self, depth: f64) -> f64 {
        if self.max_depth <= 0.0 {
            return 0.0;
        }
        (1.0 - depth.max(0.0) / self.max_depth).clamp(0.0, 1.0)
    }
}

/// One region's thermal layer.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ThermalRegion {
    /// Largest effect on hydrophones.
    pub hydrophone: f64,
    /// Largest effect on sonar.
    pub sonar: f64,
    /// How far the layer moves below its offset (m).
    pub amplitude: f64,
    /// Shallowest layer depth (m).
    pub offset: f64,
    /// Sharpness of the sound deflection (negative; the file's k-factor).
    pub k: f64,
}

impl ThermalRegion {
    fn blend(a: &Self, b: &Self, t: f64) -> Self {
        let m = |x: f64, y: f64| x + (y - x) * t;
        Self {
            hydrophone: m(a.hydrophone, b.hydrophone),
            sonar: m(a.sonar, b.sonar),
            amplitude: m(a.amplitude, b.amplitude),
            offset: m(a.offset, b.offset),
            k: m(a.k, b.k),
        }
    }
}

/// Thermal layers by region: polar, seasonal (temperate) and tropical waters by latitude.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ThermalLayers {
    /// Distance north or south of the equator (map metres) where the polar region starts.
    pub polar_start_m: f64,
    /// Where the seasonal region starts.
    pub season_start_m: f64,
    /// Width of the transition zones as a share of their start.
    pub transition: f64,
    /// Mean days between the layer's moves.
    pub move_days: f64,
    /// Wind mixes the water down to at most this depth (m) at the strongest wind.
    pub wind_depth: f64,
    /// Polar region.
    pub polar: ThermalRegion,
    /// Seasonal region.
    pub season: ThermalRegion,
    /// Tropical region.
    pub tropical: ThermalRegion,
}

impl ThermalLayers {
    /// The region's values at `north_m` (map metres from the equator), blended linearly
    /// across the transition zones.
    pub fn region(&self, north_m: f64) -> ThermalRegion {
        let lat = north_m.abs();
        let ramp = |start: f64| {
            let w = (self.transition.max(0.0) * start).max(1.0);
            ((lat - (start - 0.5 * w)) / w).clamp(0.0, 1.0)
        };
        let to_season = ramp(self.season_start_m);
        let to_polar = ramp(self.polar_start_m);
        let warm = ThermalRegion::blend(&self.tropical, &self.season, to_season);
        ThermalRegion::blend(&warm, &self.polar, to_polar)
    }

    /// The layer depth (m) in `region` at simulated second `seconds` with wind `wind` m/s:
    /// the offset plus a share of the amplitude drawn anew every [`ThermalLayers::move_days`]
    /// (a hash of `seed`), at least the wind-mixed depth (`wind_depth` × wind / 15 m/s).
    /// *Our reading* of the file's keys.
    pub fn layer_depth(&self, region: &ThermalRegion, seed: u64, seconds: f64, wind: f64) -> f64 {
        let period = self.move_days.max(0.01) * 86_400.0;
        let n = (seconds.max(0.0) / period) as u64;
        let u = crate::rng::unit_random(
            seed,
            crate::time::Tick(n),
            crate::state::UnitId(0),
            crate::rng::Stream::ThermalLayer.salt(),
        );
        let mixed = self.wind_depth * (wind / crate::weather::MAX_WIND).clamp(0.0, 1.0);
        (region.offset + region.amplitude * u).max(mixed)
    }
}

/// Moonlight on the visual detection at night.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moonlight {
    /// Share of the night's darkness loss a full moon takes away.
    pub full_moon_impact: f64,
    /// The moon's light under a cloudy sky, as a share of a clear sky's (an overcast sky
    /// passes none).
    pub cloudy_share: f64,
    /// Moon elevation (degrees) below which its light fades.
    pub fade_elevation_deg: f64,
}

/// Cloud cover below which the sky counts as clear, and from which overcast. *Our choice.*
pub const MOON_CLOUD_LIMITS: (f64, f64) = (0.3, 0.85);

impl Moonlight {
    /// The moon's weight 0..1 with `illuminated` fraction, at `elevation_deg`, under
    /// `cover`.
    pub fn weight(&self, illuminated: f64, elevation_deg: f64, cover: f64) -> f64 {
        if elevation_deg <= 0.0 {
            return 0.0;
        }
        let height = if self.fade_elevation_deg > 0.0 {
            (elevation_deg / self.fade_elevation_deg).min(1.0)
        } else {
            1.0
        };
        let sky = if cover < MOON_CLOUD_LIMITS.0 {
            1.0
        } else if cover < MOON_CLOUD_LIMITS.1 {
            self.cloudy_share.clamp(0.0, 1.0)
        } else {
            0.0
        };
        illuminated.clamp(0.0, 1.0) * height * sky
    }

    /// Daylight as the visual model sees it under a moon of `weight`: the darkness
    /// (1 − daylight) less the full moon's impact × weight.
    pub fn lit(&self, daylight: f64, weight: f64) -> f64 {
        let dark = 1.0 - daylight.clamp(0.0, 1.0);
        1.0 - dark * (1.0 - self.full_moon_impact.clamp(0.0, 1.0) * weight.clamp(0.0, 1.0))
    }
}

/// The data set's sensor factors (`tuning::Tuning::sensor_factors`). `Default`: none
/// (stock).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SensorFactors {
    /// How strongly the effects below act on the enemy's sensors, by year (first year,
    /// factor), oldest first; empty: fully (1).
    pub year_effect: Vec<(i32, f64)>,
    /// A boat near the surface is hidden in the waves' noise.
    pub near_surface: Option<DepthEffect>,
    /// Echoes in shallow water (the sea depth under the boat).
    pub shallow_water: Option<DepthEffect>,
    /// Thermal layers.
    pub thermal: Option<ThermalLayers>,
    /// Moonlight on visual detection.
    pub moonlight: Option<Moonlight>,
}

impl SensorFactors {
    /// True if nothing is set (stock).
    pub fn is_empty(&self) -> bool {
        self.near_surface.is_none()
            && self.shallow_water.is_none()
            && self.thermal.is_none()
            && self.moonlight.is_none()
    }

    /// The enemy's year factor in `year`: the latest entry not after it (the first entry
    /// before the table), 1 without a table or a year.
    pub fn year_factor(&self, year: Option<i32>) -> f64 {
        let Some(y) = year else { return 1.0 };
        self.year_effect
            .iter()
            .rev()
            .find(|(from, _)| *from <= y)
            .or(self.year_effect.first())
            .map_or(1.0, |(_, f)| f.max(0.0))
    }
}

/// A sensor's range multiplier under effect `effect` at weight `weight`: 1 / (1 + e × w).
/// *Our reading.*
pub fn impairment(effect: f64, weight: f64) -> f64 {
    1.0 / (1.0 + effect.max(0.0) * weight.max(0.0))
}

/// What the acoustic sensors need of the factors for one update.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AcousticFactors {
    /// The year factor on the enemy's sensors.
    pub year: f64,
    /// Near the surface.
    pub near_surface: Option<DepthEffect>,
    /// Shallow water.
    pub shallow_water: Option<DepthEffect>,
    /// The thermal layer here: (depth m, region).
    pub layer: Option<(f64, ThermalRegion)>,
}

impl AcousticFactors {
    /// None of them.
    pub const NONE: AcousticFactors = AcousticFactors {
        year: 1.0,
        near_surface: None,
        shallow_water: None,
        layer: None,
    };

    /// The (hydrophone, sonar) range multipliers for a listener at keel depth `listener`
    /// against a target at keel depth `target` with `floor` m of water under it (`None`:
    /// deep), for an enemy (AI) listener (`enemy`: the year factor applies) or the player's
    /// own (near the surface only for the listener itself, thermal layers, no year factor).
    /// Near the surface and shallow water act on the enemy only against a boat
    /// (`boat_target`).
    pub fn ranges(
        &self,
        enemy: bool,
        boat_target: bool,
        listener: f64,
        target: f64,
        floor: Option<f64>,
    ) -> (f64, f64) {
        let year = if enemy { self.year } else { 1.0 };
        let (mut h, mut s) = (1.0, 1.0);
        if let Some(e) = self.near_surface.filter(|_| boat_target || !enemy) {
            // The enemy hears a boat near the surface worse; the boat near the surface
            // hears worse itself.
            let w = e.weight(if enemy { target } else { listener }) * year;
            h *= impairment(e.hydrophone, w);
            s *= impairment(e.sonar, w);
        }
        if enemy
            && boat_target
            && let (Some(e), Some(floor)) = (self.shallow_water, floor)
        {
            let w = e.weight(floor) * year;
            h *= impairment(e.hydrophone, w);
            s *= impairment(e.sonar, w);
        }
        if let Some((depth, r)) = self.layer {
            let (top, bottom) = if listener < target {
                (listener, target)
            } else {
                (target, listener)
            };
            if top < depth && bottom > depth {
                let w = (1.0 - (r.k.min(0.0) * (bottom - depth)).exp()).clamp(0.0, 1.0) * year;
                h *= impairment(r.hydrophone, w);
                s *= impairment(r.sonar, w);
            }
        }
        (h, s)
    }
}

/// The factors for this update of the acoustic sensors: the year from the mission's
/// clock, the thermal region at the player's latitude (else the mission origin's), its
/// layer depth under the wind here.
pub fn acoustic(state: &crate::state::SimState) -> AcousticFactors {
    let f = &state.tuning.sensor_factors;
    if f.is_empty() {
        return AcousticFactors::NONE;
    }
    let clock = state.sensors.sky;
    let seconds = state.tick.0 as f64 / f64::from(crate::time::TICKS_PER_SECOND);
    let year = clock.map(|c| year_of(c.time_at(seconds as u64)));
    let layer = f.thermal.map(|t| {
        let at = state
            .player()
            .map_or(glam::DVec3::ZERO, |p| state.bodies[p.index()].position);
        // Map metres north of the equator (the world position's z points south).
        let north = clock.map_or(0.0, |c| -c.origin.offset(at).0.z);
        let region = t.region(north);
        let wind = crate::weather::wind_speed(state).unwrap_or(0.0);
        (t.layer_depth(&region, state.seed, seconds, wind), region)
    });
    AcousticFactors {
        year: f.year_factor(year),
        near_surface: f.near_surface,
        shallow_water: f.shallow_water,
        layer,
    }
}

/// The year of instant `t`.
pub fn year_of(t: JulianDay) -> i32 {
    t.to_utc().year
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_changes_nothing_and_the_year_softens_the_effects() {
        let f = SensorFactors::default();
        assert!(f.is_empty());
        assert_eq!(f.year_factor(Some(1943)), 1.0);
        assert_eq!(
            AcousticFactors::NONE.ranges(true, true, 10.0, 80.0, Some(20.0)),
            (1.0, 1.0)
        );
        let f = SensorFactors {
            year_effect: vec![(1939, 1.0), (1941, 0.9), (1943, 0.5), (1945, 0.1)],
            ..SensorFactors::default()
        };
        assert_eq!(f.year_factor(Some(1938)), 1.0);
        assert_eq!(f.year_factor(Some(1944)), 0.5);
        let shallow = DepthEffect {
            hydrophone: 0.0,
            sonar: 8.0,
            max_depth: 100.0,
        };
        let a = AcousticFactors {
            year: 1.0,
            shallow_water: Some(shallow),
            ..AcousticFactors::NONE
        };
        // 50 m of water: weight 0.5, sonar range / 5.
        let (h, s) = a.ranges(true, true, 5.0, 40.0, Some(50.0));
        assert_eq!(h, 1.0);
        assert!((s - 0.2).abs() < 1e-12);
        let late = AcousticFactors { year: 0.1, ..a };
        assert!(late.ranges(true, true, 5.0, 40.0, Some(50.0)).1 > 0.6);
    }
}
