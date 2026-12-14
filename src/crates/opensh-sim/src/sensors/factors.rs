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
    /// How far the layer sinks below its offset over the year (m; deepest at the end of
    /// winter, *our reading*).
    pub amplitude: f64,
    /// Shallowest layer depth (m).
    pub offset: f64,
    /// Largest random move of the layer around its seasonal depth (m; the whole span).
    pub spread: f64,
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
            spread: m(a.spread, b.spread),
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
    /// The boat's interior ambience is lowered by at most this share below the layer (the
    /// file: "interior ambient sound attenuation when passing a thermal layer"; 0..1).
    pub interior_attenuation: f64,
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

    /// The layer depth (m) in `region` at simulated second `seconds` with wind `wind` m/s,
    /// `season` 0..1 (1 at the end of winter, [`season_of`]): the offset plus the amplitude
    /// × season plus a random move within ± half the spread, drawn anew every
    /// [`ThermalLayers::move_days`] (a hash of `seed`), never above the offset and at least
    /// the wind-mixed depth (`wind_depth` × wind / 15 m/s). *Our reading* of the file's
    /// keys.
    pub fn layer_depth(
        &self,
        region: &ThermalRegion,
        seed: u64,
        seconds: f64,
        wind: f64,
        season: f64,
    ) -> f64 {
        let period = self.move_days.max(0.01) * 86_400.0;
        let n = (seconds.max(0.0) / period) as u64;
        let u = crate::rng::unit_random(
            seed,
            crate::time::Tick(n),
            crate::state::UnitId(0),
            crate::rng::Stream::ThermalLayer.salt(),
        );
        let mixed = self.wind_depth * (wind / crate::weather::MAX_WIND).clamp(0.0, 1.0);
        let seasonal = region.offset + region.amplitude * season.clamp(0.0, 1.0);
        (seasonal + region.spread * (u - 0.5))
            .max(region.offset)
            .max(mixed)
    }

    /// The share (0..1) by which the interior ambience is lowered for a boat at `depth` m
    /// under a layer at `layer` m in `region`: the attenuation × the layer's weight
    /// (1 − e^(k × (depth − layer))) below it, none above. *Our reading.*
    pub fn interior_quiet(&self, region: &ThermalRegion, layer: f64, depth: f64) -> f64 {
        if depth <= layer {
            return 0.0;
        }
        let w = (1.0 - (region.k.min(0.0) * (depth - layer)).exp()).clamp(0.0, 1.0);
        (self.interior_attenuation * w).clamp(0.0, 1.0)
    }
}

/// The season's share 0..1 of the layer's yearly sinking at `north_m` (map metres north of
/// the equator) on day `day_of_year` (1..366): 1 at the end of winter (1 March in the
/// north, 1 September in the south), 0 half a year later, a cosine between. *Our reading.*
pub fn season_of(day_of_year: f64, north_m: f64) -> f64 {
    let deepest = if north_m >= 0.0 { 60.0 } else { 243.0 };
    0.5 * (1.0 + (std::f64::consts::TAU * (day_of_year - deepest) / 365.25).cos())
}

/// Moonlight on the visual detection at night, and how much moonlight is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moonlight {
    /// Share of the night's darkness loss a full moon takes away (0 without the crew
    /// visuals switch: the moon then only changes what is drawn).
    pub full_moon_impact: f64,
    /// The moon's light under a cloudy sky, as a share of a clear sky's (an overcast sky
    /// passes none).
    pub cloudy_share: f64,
    /// Moon elevation (degrees) below which its light fades.
    pub fade_elevation_deg: f64,
    /// The drawn moonlight under a clear sky, as a multiple of the set's own (the file's
    /// "Moon light multiplier": "the amount of moonlight and not so much detection").
    pub light_multiplier: f64,
}

/// Cloud cover below which the sky counts as clear, and from which overcast. *Our choice.*
pub const MOON_CLOUD_LIMITS: (f64, f64) = (0.3, 0.85);
/// Width of the cloud cover over which the sky's class blends into the next around each
/// of [`MOON_CLOUD_LIMITS`], so a thickening deck dims the moon smoothly. *Our choice.*
pub const MOON_CLOUD_BLEND: f64 = 0.1;

impl Moonlight {
    /// The share 0..1 of the moon's light that passes a sky of `cover`: 1 clear, the
    /// cloudy share cloudy, 0 overcast (the file's three classes), blended across
    /// [`MOON_CLOUD_BLEND`] around each limit.
    pub fn sky_share(&self, cover: f64) -> f64 {
        let step = |limit: f64| {
            let t = ((cover - limit) / MOON_CLOUD_BLEND + 0.5).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let cloudy = self.cloudy_share.clamp(0.0, 1.0);
        let (a, b) = (step(MOON_CLOUD_LIMITS.0), step(MOON_CLOUD_LIMITS.1));
        1.0 + a * (cloudy - 1.0) - b * cloudy
    }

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
        illuminated.clamp(0.0, 1.0) * height * self.sky_share(cover)
    }

    /// The drawn moonlight's multiple of the set's own under `cover`: the multiplier ×
    /// the sky's share (the file: clear the multiplier, cloudy × the cloudy share,
    /// overcast, rain and mist none). The phase and the moon's height are drawn already.
    pub fn drawn_light(&self, cover: f64) -> f64 {
        self.light_multiplier.max(0.0) * self.sky_share(cover)
    }

    /// Daylight as the visual model sees it under a moon of `weight`: the darkness
    /// (1 − daylight) less the full moon's impact × weight.
    pub fn lit(&self, daylight: f64, weight: f64) -> f64 {
        let dark = 1.0 - daylight.clamp(0.0, 1.0);
        1.0 - dark * (1.0 - self.full_moon_impact.clamp(0.0, 1.0) * weight.clamp(0.0, 1.0))
    }
}

/// The night's visual fog factors by fog level (0..3) and moon (the file's "Night visual
/// fog factor FM <n>" / "NM <n>"; its comment: used at night instead of `Sensors.cfg`'s
/// visual fog factor, higher = shorter detection; 0 = the day's value). Full-moon values
/// exist for the light fog levels only.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NightFog {
    /// Under a full moon, by fog level.
    pub full_moon: Vec<f64>,
    /// Under a new moon, by fog level.
    pub new_moon: Vec<f64>,
}

impl NightFog {
    /// The visual fog factor at fog level `level` under a moon of weight `moon` (0..1,
    /// [`Moonlight::weight`]) at `daylight`, from the day's `day`: the new-moon value
    /// moved towards the full-moon one by the moon (a level without a full-moon value keeps
    /// the new-moon one), eased in by the darkness (1 − daylight). *Our reading.*
    pub fn factor(&self, level: usize, moon: f64, daylight: f64, day: f64) -> f64 {
        let pick = |v: &[f64]| v.get(level).copied().filter(|x| *x > 0.0);
        let new = pick(&self.new_moon).unwrap_or(day);
        let night =
            pick(&self.full_moon).map_or(new, |full| new + moon.clamp(0.0, 1.0) * (full - new));
        let dark = 1.0 - daylight.clamp(0.0, 1.0);
        day + dark * (night - day)
    }
}

/// The night's fog distances by fog level and moon (the file's "Night
/// ObjectsRelativeZMax FM <n>" / "NM <n>"; its comment: used at night instead of the day's
/// `ObjectsRelativeZMax` of the sky scene's fog ranges, higher = more distant fog and a
/// longer detection range; 0 = the day's value). Full-moon values exist for the light fog
/// levels only.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NightFogDistance {
    /// Under a full moon, by fog level.
    pub full_moon: Vec<f64>,
    /// Under a new moon, by fog level (before [`NightFogDistance::new_moon_impact`]).
    pub new_moon: Vec<f64>,
    /// Factor on the new-moon values (the file's "Impact new moon on ObjectsRelativeZMax").
    pub new_moon_impact: f64,
    /// The day's `ObjectsRelativeZMax` by fog level (the sky scene's `EnvSim.FogDistances[]`,
    /// `opensh_world::SeaConstants::fog_distances`).
    pub day: Vec<f64>,
}

impl NightFogDistance {
    /// The factor on the visibility at fog level `level` under a moon of weight `moon`
    /// (0..1, [`Moonlight::weight`]) at `daylight`: the night's fog distance over the
    /// day's (the new-moon value × its impact moved towards the full-moon one by the moon;
    /// a level without a full-moon value keeps the new-moon one; a level without either or
    /// without a day value keeps the day's), eased in by the darkness (1 − daylight), as
    /// [`NightFog::factor`]. *Our reading*: the fog ranges are relative to one far
    /// distance, so the visibility scales with them.
    pub fn visibility_scale(&self, level: usize, moon: f64, daylight: f64) -> f64 {
        let pick = |v: &[f64]| v.get(level).copied().filter(|x| *x > 0.0);
        let Some(day) = pick(&self.day) else {
            return 1.0;
        };
        let new = pick(&self.new_moon).map(|v| v * self.new_moon_impact.max(0.0));
        let full = pick(&self.full_moon);
        let night = match (new, full) {
            (Some(n), Some(f)) => n + moon.clamp(0.0, 1.0) * (f - n),
            (Some(n), None) => n,
            (None, Some(f)) => day + moon.clamp(0.0, 1.0) * (f - day),
            (None, None) => day,
        };
        let dark = 1.0 - daylight.clamp(0.0, 1.0);
        1.0 + dark * (night / day - 1.0)
    }
}

/// What the night does to the sight and to the picture now: one source for the visual
/// sensors ([`crate::sensors::update`]) and the drawn sky (the snapshot's
/// [`crate::weather::WeatherView`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NightLook {
    /// The moon's weight 0..1 ([`Moonlight::weight`]; 0 without the set's moonlight).
    pub moon: f64,
    /// The fog level here (0..3, [`fog_level_of`]).
    pub fog_level: usize,
    /// The drawn moonlight's multiple of the set's own ([`Moonlight::drawn_light`]; 1
    /// without).
    pub moon_light: f64,
    /// The factor on the visibility, the watch's and the drawn fog's
    /// ([`NightFogDistance::visibility_scale`]; 1 without).
    pub visibility_scale: f64,
}

impl NightLook {
    /// Nothing changed (stock).
    pub const NONE: NightLook = NightLook {
        moon: 0.0,
        fog_level: 0,
        moon_light: 1.0,
        visibility_scale: 1.0,
    };
}

/// The night's look now: the moon from the sky clock's last light under its cloud cover,
/// the fog level of the weather here (else of the sensors' visibility), the sky's
/// daylight (before the moon's correction).
pub fn night_look(state: &crate::state::SimState) -> NightLook {
    let f = &state.tuning.sensor_factors;
    let Some(m) = f.moonlight else {
        return NightLook::NONE;
    };
    let Some(clock) = state.sensors.sky else {
        return NightLook::NONE;
    };
    let cover = clock.cloud_cover;
    let moon = clock.light.map_or(0.0, |l| {
        m.weight(l.moon_illuminated, l.moon_elevation_deg, cover)
    });
    let env = &state.sensors.environment;
    let fog_level = state.weather.as_ref().map_or_else(
        || fog_level_of(env.visibility),
        |w| fog_level_of(w.here().fog_visibility_m),
    );
    NightLook {
        moon,
        fog_level,
        moon_light: m.drawn_light(cover),
        visibility_scale: f
            .night_fog_distance
            .as_ref()
            .map_or(1.0, |d| d.visibility_scale(fog_level, moon, env.daylight)),
    }
}

/// The fog level (0..3) nearest to a visibility (m), as the weather's levels
/// (shared with the HUD's visibility report).
pub use opensh_core::visibility::nearest_fog_level as fog_level_of;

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
    /// The night's visual fog factors (with the moonlight's switch).
    pub night_fog: Option<NightFog>,
    /// The night's fog distances (with the moonlight's switch).
    pub night_fog_distance: Option<NightFogDistance>,
    /// The enemy's sonar and hydrophones work this much better or worse per patrol: a
    /// factor in 1 ± this on their ranges, drawn from the patrol's seed (OAE's random sonar
    /// option; *our choice* of the form; 0: off).
    pub random_sonar: f64,
    /// The thermal layer is this much shallower or deeper per patrol: a factor in 1 ± this
    /// on its depth, drawn from the patrol's seed (OAE's random thermocline option; *our
    /// choice*; 0: off).
    pub random_thermocline: f64,
}

impl SensorFactors {
    /// True if nothing is set (stock).
    pub fn is_empty(&self) -> bool {
        self.near_surface.is_none()
            && self.shallow_water.is_none()
            && self.thermal.is_none()
            && self.moonlight.is_none()
            && self.night_fog.is_none()
            && self.night_fog_distance.is_none()
            && self.random_sonar == 0.0
    }

    /// A factor in 1 ± `spread` for `salt` under the patrol's `seed`.
    fn patrol_factor(seed: u64, spread: f64, salt: u64) -> f64 {
        let u = crate::rng::unit_random(
            seed,
            crate::time::Tick(0),
            crate::state::UnitId(0),
            crate::rng::Stream::ThermalLayer.salt() ^ salt,
        );
        1.0 + spread.clamp(0.0, 0.9) * (2.0 * u - 1.0)
    }

    /// The patrol's factors on the enemy's (hydrophone, sonar) ranges ([`random_sonar`]).
    ///
    /// [`random_sonar`]: SensorFactors::random_sonar
    pub fn enemy_acoustic_scale(&self, seed: u64) -> (f64, f64) {
        if self.random_sonar <= 0.0 {
            return (1.0, 1.0);
        }
        (
            Self::patrol_factor(seed, self.random_sonar, 0x4859_4452),
            Self::patrol_factor(seed, self.random_sonar, 0x534f_4e41),
        )
    }

    /// The patrol's factor on the thermal layer's depth ([`random_thermocline`]).
    ///
    /// [`random_thermocline`]: SensorFactors::random_thermocline
    pub fn thermocline_scale(&self, seed: u64) -> f64 {
        if self.random_thermocline <= 0.0 {
            return 1.0;
        }
        Self::patrol_factor(seed, self.random_thermocline, 0x5448_4552)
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
    /// The patrol's factors on the enemy's (hydrophone, sonar) ranges (random sonar).
    pub enemy_scale: (f64, f64),
}

impl AcousticFactors {
    /// None of them.
    pub const NONE: AcousticFactors = AcousticFactors {
        year: 1.0,
        near_surface: None,
        shallow_water: None,
        layer: None,
        enemy_scale: (1.0, 1.0),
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
        if enemy {
            h *= self.enemy_scale.0;
            s *= self.enemy_scale.1;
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
    AcousticFactors {
        year: f.year_factor(year),
        near_surface: f.near_surface,
        shallow_water: f.shallow_water,
        layer: layer_here(state),
        enemy_scale: f.enemy_acoustic_scale(state.seed),
    }
}

/// The thermal layer at the player's latitude (else the mission origin's) now: its depth
/// (the season from the mission's clock, the wind here, the patrol's random factor) and
/// region; `None` without thermal layers.
pub fn layer_here(state: &crate::state::SimState) -> Option<(f64, ThermalRegion)> {
    let f = &state.tuning.sensor_factors;
    let t = f.thermal?;
    let clock = state.sensors.sky;
    let seconds = state.tick.0 as f64 / f64::from(crate::time::TICKS_PER_SECOND);
    let at = state
        .player()
        .map_or(glam::DVec3::ZERO, |p| state.bodies[p.index()].position);
    // Map metres north of the equator (the world position's z points south).
    let north = clock.map_or(0.0, |c| -c.origin.offset(at).0.z);
    let region = t.region(north);
    let wind = crate::weather::wind_speed(state).unwrap_or(0.0);
    let season = clock.map_or(0.5, |c| {
        let u = c.time_at(seconds as u64).to_utc();
        let before: f64 = [
            31.0, 28.0, 31.0, 30.0, 31.0, 30.0, 31.0, 31.0, 30.0, 31.0, 30.0,
        ]
        .iter()
        .take(usize::from(u.month.clamp(1, 12)) - 1)
        .sum();
        season_of(before + f64::from(u.day), north)
    });
    let depth =
        t.layer_depth(&region, state.seed, seconds, wind, season) * f.thermocline_scale(state.seed);
    Some((depth, region))
}

/// The share (0..1) by which the player's interior ambience is lowered below the thermal
/// layer ([`ThermalLayers::interior_quiet`]); 0 without layers or a player.
pub fn interior_quiet(state: &crate::state::SimState) -> f64 {
    let (Some(t), Some(p)) = (state.tuning.sensor_factors.thermal, state.player()) else {
        return 0.0;
    };
    let Some((layer, region)) = layer_here(state) else {
        return 0.0;
    };
    t.interior_quiet(&region, layer, state.bodies[p.index()].depth())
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

    fn season_region() -> (ThermalLayers, ThermalRegion) {
        let r = ThermalRegion {
            hydrophone: 3.0,
            sonar: 2.5,
            amplitude: 100.0,
            offset: 80.0,
            spread: 250.0,
            k: -0.085,
        };
        let t = ThermalLayers {
            move_days: 1.0,
            interior_attenuation: 0.4,
            season: r,
            ..ThermalLayers::default()
        };
        (t, r)
    }

    #[test]
    fn the_layer_moves_by_season_and_spread_and_quiets_the_interior_below_it() {
        let (t, r) = season_region();
        // Deepest at the end of winter in the north, shallowest half a year later.
        assert!((season_of(60.0, 1.0) - 1.0).abs() < 1e-9);
        assert!(season_of(243.0, 1.0) < 0.01);
        assert!(season_of(243.0, -1.0) > 0.99);
        // Over many moves the layer spreads within ± half the spread around the season's
        // depth, never above the offset.
        let depths: Vec<f64> = (0..200)
            .map(|d| t.layer_depth(&r, 9, f64::from(d) * 86_400.0, 0.0, 1.0))
            .collect();
        assert!(depths.iter().all(|d| (80.0..=180.0 + 125.0).contains(d)));
        assert!(depths.iter().any(|d| *d > 250.0) && depths.iter().any(|d| *d < 120.0));
        // The same day keeps its depth.
        assert_eq!(
            t.layer_depth(&r, 9, 10.0, 0.0, 1.0),
            t.layer_depth(&r, 9, 20_000.0, 0.0, 1.0)
        );
        // Interior ambience: nothing above the layer, up to 40 % well below it.
        assert_eq!(t.interior_quiet(&r, 100.0, 60.0), 0.0);
        let deep = t.interior_quiet(&r, 100.0, 160.0);
        assert!(deep > 0.39 && deep <= 0.4, "{deep}");
        assert!(t.interior_quiet(&r, 100.0, 105.0) < 0.2);
    }

    #[test]
    fn night_fog_follows_moon_level_and_darkness() {
        let n = NightFog {
            full_moon: vec![1.4, 1.35],
            new_moon: vec![1.2, 1.0, 1.0, 1.2],
        };
        // Day: the day's factor; full night: new moon's, a full moon's where it has one.
        assert_eq!(n.factor(0, 1.0, 1.0, 1.0), 1.0);
        assert!((n.factor(0, 0.0, 0.0, 1.0) - 1.2).abs() < 1e-12);
        assert!((n.factor(0, 1.0, 0.0, 1.0) - 1.4).abs() < 1e-12);
        assert!((n.factor(3, 1.0, 0.0, 1.0) - 1.2).abs() < 1e-12);
        // Half dark, half moon at level 1: 1 + 0.5 × (1.175 − 1).
        assert!((n.factor(1, 0.5, 0.5, 1.0) - 1.0875).abs() < 1e-12);
        assert_eq!(fog_level_of(20_000.0), 0);
        assert_eq!(fog_level_of(500.0), 3);
    }

    #[test]
    fn the_moon_passes_the_sky_by_its_class_blended_at_the_limits() {
        let m = Moonlight {
            full_moon_impact: 0.6,
            cloudy_share: 0.6,
            fade_elevation_deg: 50.0,
            light_multiplier: 3.2,
        };
        assert_eq!(m.sky_share(0.0), 1.0);
        assert!((m.sky_share(0.5) - 0.6).abs() < 1e-12);
        assert_eq!(m.sky_share(1.0), 0.0);
        // Halfway through each blend, halfway between the classes; no jump anywhere.
        assert!((m.sky_share(0.3) - 0.8).abs() < 1e-12);
        assert!((m.sky_share(0.85) - 0.3).abs() < 1e-12);
        for i in 0..1000 {
            let c = f64::from(i) / 1000.0;
            assert!(
                (m.sky_share(c + 0.001) - m.sky_share(c)).abs() < 0.02,
                "{c}"
            );
        }
        assert!((m.drawn_light(0.0) - 3.2).abs() < 1e-12);
        assert!((m.weight(1.0, 25.0, 0.0) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn night_fog_distance_scales_the_visibility_by_moon_and_darkness() {
        let d = NightFogDistance {
            full_moon: vec![0.35, 0.30],
            new_moon: vec![0.25, 0.20, 0.15, 0.09],
            new_moon_impact: 1.0,
            day: vec![0.8, 0.45, 0.25, 0.05],
        };
        assert_eq!(d.visibility_scale(0, 1.0, 1.0), 1.0);
        assert!((d.visibility_scale(0, 0.0, 0.0) - 0.3125).abs() < 1e-12);
        assert!((d.visibility_scale(0, 1.0, 0.0) - 0.4375).abs() < 1e-12);
        // Level 3 has no full-moon value: the new moon's, here more than the day's.
        assert!((d.visibility_scale(3, 1.0, 0.0) - 1.8).abs() < 1e-12);
        // Half dark, half moon at level 1: 1 + 0.5 × (0.25 / 0.45 − 1).
        assert!(
            (d.visibility_scale(1, 0.5, 0.5) - (1.0 + 0.5 * (0.25 / 0.45 - 1.0))).abs() < 1e-12
        );
        // Without the day's values nothing changes.
        let none = NightFogDistance {
            day: Vec::new(),
            ..d.clone()
        };
        assert_eq!(none.visibility_scale(0, 0.0, 0.0), 1.0);
        // The new moon's impact scales the new-moon values.
        let half = NightFogDistance {
            new_moon_impact: 0.5,
            ..d
        };
        assert!((half.visibility_scale(2, 0.0, 0.0) - 0.3).abs() < 1e-12);
    }

    #[test]
    fn random_options_scale_per_patrol_and_only_the_enemy() {
        let f = SensorFactors {
            random_sonar: 0.2,
            random_thermocline: 0.25,
            ..SensorFactors::default()
        };
        assert!(!f.is_empty());
        let scales: Vec<(f64, f64)> = (0..50).map(|s| f.enemy_acoustic_scale(s)).collect();
        assert!(
            scales
                .iter()
                .all(|(h, s)| (0.8..=1.2).contains(h) && (0.8..=1.2).contains(s))
        );
        assert!(scales.iter().any(|(h, _)| *h < 0.9) && scales.iter().any(|(h, _)| *h > 1.1));
        assert_eq!(f.enemy_acoustic_scale(3), f.enemy_acoustic_scale(3));
        assert!((0..50).all(|s| (0.75..=1.25).contains(&f.thermocline_scale(s))));
        assert_eq!(SensorFactors::default().enemy_acoustic_scale(3), (1.0, 1.0));
        assert_eq!(SensorFactors::default().thermocline_scale(3), 1.0);
        let a = AcousticFactors {
            enemy_scale: (0.8, 1.1),
            ..AcousticFactors::NONE
        };
        assert_eq!(a.ranges(true, true, 5.0, 40.0, None), (0.8, 1.1));
        assert_eq!(a.ranges(false, false, 5.0, 40.0, None), (1.0, 1.0));
    }
}
