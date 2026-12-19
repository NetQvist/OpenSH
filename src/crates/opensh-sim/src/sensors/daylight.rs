//! Daylight for the visual sensors (owner: sensors): the light level 0..1 of
//! [`super::SensorEnvironment::daylight`] from the mission's date and time, the player's
//! position, the moon and the cloud cover. Model and guesses: `documentation/simulation/sensors.md`,
//! "Sensors", "Daylight".
//!
//! The sun and moon come from `opensh_core::astro::sky_state`, the same call the renderer's
//! sky uses (`opensh::sky::SunClock`), so the picture and the sensors share one sun. The
//! light is the horizontal illuminance (lux) of the sun, the moon and the starlit sky,
//! dimmed by the cloud deck, read on a logarithmic scale between a dark overcast night
//! ([`DARK_LUX`], daylight 0) and a dull day ([`DAY_LUX`], daylight 1): the eye's response
//! is about logarithmic, and a lookout sees as well under an overcast noon as under a clear
//! one.
//!
//! [`SkyClock`] lives in `SensorState::sky`; the mission loader sets it
//! (`mission::build_scenario`, the slice). [`update`] runs first in every tick and
//! recomputes the light every [`UPDATE_SECONDS`] of simulated time (deterministic: from the
//! tick count). Without a clock the environment's daylight stays as set (tests, scripts).

pub mod envlight;
pub mod place;
mod save;
pub use save::SavedSky;

use opensh_core::astro::{
    JulianDay, MoonPhase, Observer, Refraction, SkyState, UtcDateTime, sky_state,
};
use opensh_core::coords::WorldPos;

use crate::state::SimState;
use crate::time::TICKS_PER_SECOND;

/// Simulated seconds between light updates (the renderer's sky uses the same step).
pub const UPDATE_SECONDS: u64 = 10;
/// Illuminance (lux) that counts as full daylight for the eye: a dull overcast day.
/// *Guess* (public figures: an overcast day 1000–10 000 lux, sunset about 400 lux).
pub const DAY_LUX: f64 = 1000.0;
/// Illuminance (lux) that counts as complete darkness: an overcast moonless night.
/// *Guess* (public figures: clear starlight about 0.001 lux, under cloud less).
pub const DARK_LUX: f64 = 1.0e-4;
/// Illuminance of the clear moonless night sky (stars and airglow), lux. Public figure.
pub const STARLIGHT_LUX: f64 = 1.0e-3;
/// Illuminance of the full moon at the zenith, lux. Public figure (0.1–0.3 lux).
pub const FULL_MOON_LUX: f64 = 0.25;
/// Share of the light a full deck lets through (sun, moon and stars alike). *Guess*
/// (an overcast day is about a tenth to a third of a clear one).
pub const OVERCAST_TRANSMISSION: f64 = 0.2;
/// Cloud cover for the mission's `Clouds` levels 0..2 (Clear, Partial, Overcast): the
/// renderer's reading (`opensh_render::weather::CLOUD_LEVEL_COVER`).
pub const CLOUD_LEVEL_COVER: [f64; 3] = [0.0, 0.5, 1.0];
/// Cloud cover with precipitation (`Precip` > 0): at least this (the renderer's rule).
pub const PRECIP_MIN_COVER: f64 = 0.85;

/// Horizontal illuminance of the sun on a clear day by its geometric elevation: (elevation
/// degrees, log10 lux), linear in between. *Approximate public figures* (standard curves of
/// daylight against solar altitude): sunset (−0.8°) about 400 lux, the end of civil
/// twilight (−6°) about 3 lux, of nautical twilight (−12°) about 0.01 lux; from −18° the
/// sun adds nothing to the starlight.
const SUN_LOG_LUX: [(f64, f64); 10] = [
    (-18.0, -4.0),
    (-12.0, -2.0),
    (-6.0, 0.5),
    (-0.8, 2.6),
    (5.0, 3.8),
    (10.0, 4.2),
    (20.0, 4.6),
    (30.0, 4.85),
    (60.0, 5.0),
    (90.0, 5.05),
];

/// Horizontal illuminance (lux) of the sun at geometric elevation `elevation_deg` under a
/// clear sky (0 below −18°).
pub fn sun_lux(elevation_deg: f64) -> f64 {
    let (first, last) = (SUN_LOG_LUX[0], SUN_LOG_LUX[SUN_LOG_LUX.len() - 1]);
    if elevation_deg.is_nan() || elevation_deg < first.0 {
        return 0.0;
    }
    if elevation_deg >= last.0 {
        return 10f64.powf(last.1);
    }
    let log = SUN_LOG_LUX
        .windows(2)
        .find(|w| elevation_deg <= w[1].0)
        .map_or(last.1, |w| {
            let t = (elevation_deg - w[0].0) / (w[1].0 - w[0].0);
            w[0].1 + t * (w[1].1 - w[0].1)
        });
    10f64.powf(log)
}

/// Horizontal illuminance (lux) of the moon at elevation `elevation_deg` in `phase`:
/// [`FULL_MOON_LUX`] × the phase's brightness (the moon's magnitude against the phase
/// angle ψ in degrees, 0.026 ψ + 4·10⁻⁹ ψ⁴, a standard fit from the astronomy literature:
/// a quarter moon about a tenth of the full) × sin(elevation); 0 below the horizon.
pub fn moon_lux(elevation_deg: f64, phase: &MoonPhase) -> f64 {
    if elevation_deg.is_nan() || elevation_deg <= 0.0 {
        return 0.0;
    }
    let psi = phase.phase_angle_deg.clamp(0.0, 180.0);
    let magnitude = 0.026 * psi + 4.0e-9 * psi.powi(4);
    FULL_MOON_LUX * 10f64.powf(-0.4 * magnitude) * elevation_deg.to_radians().sin()
}

/// Cloud cover 0..1 from the mission's `Clouds` and `Precip` levels (out of range clamped).
pub fn cloud_cover(clouds: i64, precip: i64) -> f64 {
    let level = clouds.clamp(0, CLOUD_LEVEL_COVER.len() as i64 - 1) as usize;
    let cover = CLOUD_LEVEL_COVER[level];
    if precip > 0 {
        cover.max(PRECIP_MIN_COVER)
    } else {
        cover
    }
}

/// Total horizontal illuminance (lux) under `sky` with cloud cover `cover` (0..1): sun,
/// moon and starlight, dimmed by the deck.
pub fn illuminance(sky: &SkyState, sun_geometric_deg: f64, cover: f64) -> f64 {
    let clear = sun_lux(sun_geometric_deg)
        + moon_lux(sky.moon.elevation_deg, &sky.moon_phase)
        + STARLIGHT_LUX;
    clear * (1.0 - cover.clamp(0.0, 1.0) * (1.0 - OVERCAST_TRANSMISSION))
}

/// Daylight 0..1 for an illuminance in lux: log-linear between [`DARK_LUX`] and
/// [`DAY_LUX`].
pub fn daylight_of_lux(lux: f64) -> f64 {
    if lux.is_nan() || lux <= 0.0 {
        return 0.0;
    }
    ((lux.log10() - DARK_LUX.log10()) / (DAY_LUX.log10() - DARK_LUX.log10())).clamp(0.0, 1.0)
}

/// The light at one place and instant.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Light {
    /// Sun elevation (degrees, geometric: no refraction).
    pub sun_elevation_deg: f64,
    /// Moon elevation (degrees, with standard refraction, as drawn).
    pub moon_elevation_deg: f64,
    /// Moon illuminated fraction 0..1.
    pub moon_illuminated: f64,
    /// Horizontal illuminance (lux) under the clouds.
    pub lux: f64,
    /// Daylight 0..1 ([`daylight_of_lux`]).
    pub daylight: f64,
}

/// The light at `lat`/`lon` (degrees) at `time` with cloud cover `cover`.
pub fn light_at(time: JulianDay, lat: f64, lon: f64, cover: f64) -> Light {
    let observer = Observer::sea_level(lat, lon);
    let sky = sky_state(time, &observer, Refraction::Standard);
    let sun_geometric = opensh_core::astro::sun_horizontal(time, &observer, Refraction::None);
    let lux = illuminance(&sky, sun_geometric.elevation_deg, cover);
    Light {
        sun_elevation_deg: sun_geometric.elevation_deg,
        moon_elevation_deg: sky.moon.elevation_deg,
        moon_illuminated: sky.moon_phase.illuminated_fraction,
        lux,
        daylight: daylight_of_lux(lux),
    }
}

/// The mission's clock for the light: start instant, the mission frame's origin and the
/// cloud cover (fixed for the mission: the weather does not change yet).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyClock {
    /// Mission start (UT).
    pub start: JulianDay,
    /// Map position of the mission frame's origin.
    pub origin: WorldPos,
    /// Cloud cover 0..1 ([`cloud_cover`]).
    pub cloud_cover: f64,
    /// The light at the last update.
    pub light: Option<Light>,
    /// Seconds the clock was moved by the debug panel
    /// ([`crate::debug::DebugCommand::ShiftClock`]; 0 normally).
    pub shift_s: i64,
    bucket: Option<u64>,
}

impl SkyClock {
    /// A clock for a mission starting at `start` with its frame's origin at `origin`.
    pub fn new(start: JulianDay, origin: WorldPos, cloud_cover: f64) -> Self {
        Self {
            start,
            origin,
            cloud_cover: cloud_cover.clamp(0.0, 1.0),
            light: None,
            shift_s: 0,
            bucket: None,
        }
    }

    /// A clock from a mission's start `(year, month, day, hour, minute, second)` UTC,
    /// origin and `Clouds`/`Precip` levels; `None` for an invalid date.
    pub fn from_mission(
        start_utc: (i32, u32, u32, u32, u32, u32),
        origin: WorldPos,
        clouds: i64,
        precip: i64,
    ) -> Option<Self> {
        let (y, mo, d, h, mi, s) = start_utc;
        let t = UtcDateTime::new(
            y,
            u8::try_from(mo).ok()?,
            u8::try_from(d).ok()?,
            u8::try_from(h).ok()?,
            u8::try_from(mi).ok()?,
            f64::from(s),
        )?;
        Some(Self::new(
            t.julian_day(),
            origin,
            cloud_cover(clouds, precip),
        ))
    }

    /// The instant `seconds` (whole) after the start (moved by [`Self::shift_s`]).
    pub fn time_at(&self, seconds: u64) -> JulianDay {
        self.start.add_seconds(
            i64::try_from(seconds)
                .unwrap_or(i64::MAX)
                .saturating_add(self.shift_s),
        )
    }

    /// Moves the clock by `seconds` (the debug panel); the light is recomputed at the next
    /// update.
    pub fn shift_by(&mut self, seconds: i64) {
        self.shift_s = self.shift_s.saturating_add(seconds);
        self.bucket = None;
    }
}

/// Per tick, first: with a [`SkyClock`], recomputes the light every [`UPDATE_SECONDS`] at
/// the player's position (else the mission origin) and sets the sensors' daylight (the
/// environment's: what the escorts' night tactics, periscope heads and wakes read), and the
/// light by place ([`place`]) that lights each target for the lookouts.
pub fn update(state: &mut SimState) {
    let Some(mut clock) = state.sensors.sky else {
        return;
    };
    let step = UPDATE_SECONDS * u64::from(TICKS_PER_SECOND);
    let bucket = state.tick.0 / step;
    if clock.bucket == Some(bucket) {
        return;
    }
    let at = state
        .player()
        .map_or(glam::DVec3::ZERO, |p| state.bodies[p.index()].position);
    let geo = clock.origin.offset(at).to_geo();
    let light = light_at(
        clock.time_at(bucket * UPDATE_SECONDS),
        geo.lat,
        geo.lon,
        clock.cloud_cover,
    );
    clock.bucket = Some(bucket);
    clock.light = Some(light);
    state.sensors.sky = Some(clock);
    state.sensors.environment.daylight = light.daylight;
    place::refresh(state, &clock, bucket);
}

/// The sun's own light in the mission's light table at the last update: the table's
/// sun-light term (`envlight`: its luminance × multiplier; no ambient light, no moon) at
/// the sun's elevation where the light was taken, for the mission's cloud cover. This is the
/// measure the enemy's night rules compare with their threshold (about 0.21): night falls
/// soon after sunset under a clear sky. A table whose overcast sun gives no light even at
/// noon (a pack that lights its overcast sky by the ambient term alone) is read with its
/// broken-cloud sun instead, so that an overcast day is still day for the enemy. `None`
/// without a sky clock, before its first update, or without a light table.
pub fn table_sun_light(state: &SimState) -> Option<f64> {
    let clock = state.sensors.sky?;
    let light = clock.light?;
    let table = state.sensors.env_light.as_ref()?;
    let mut weather = envlight::weather_type(clock.cloud_cover);
    if weather == OVERCAST_TYPE
        && table
            .sample(OVERCAST_TYPE, 90.0)
            .is_some_and(|(_, sun)| sun <= DARK_SUN)
    {
        weather = OVERCAST_TYPE - 1;
    }
    table
        .sample(weather, light.sun_elevation_deg)
        .map(|(_, sun)| sun)
}

/// The light the enemy's night rules read (escort night plans, torpedo-wake lookouts):
/// [`table_sun_light`] when the mission has a light table, else the environment's daylight
/// (scenarios and tests that set the light by hand).
pub fn night_light(state: &SimState) -> f64 {
    table_sun_light(state).unwrap_or(state.sensors.environment.daylight)
}

/// The light table's overcast sky (`envlight::weather_type`).
const OVERCAST_TYPE: usize = 2;
/// A table sun at or below this gives no light (`table_sun_light`).
const DARK_SUN: f64 = 1e-6;

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_core::coords::GeoPos;

    fn jd(y: i32, mo: u8, d: u8, h: u8, mi: u8) -> JulianDay {
        UtcDateTime::new(y, mo, d, h, mi, 0.0).unwrap().julian_day()
    }

    #[test]
    fn sun_table_is_monotonic_and_bounded() {
        assert_eq!(sun_lux(-30.0), 0.0);
        assert_eq!(sun_lux(f64::NAN), 0.0);
        let mut last = 0.0;
        for e in -18..=90 {
            let l = sun_lux(f64::from(e));
            assert!(l >= last, "{e}: {l} < {last}");
            last = l;
        }
        assert!((sun_lux(-6.0) - 10f64.powf(0.5)).abs() < 1e-9);
        assert!(sun_lux(95.0) > 100_000.0);
    }

    #[test]
    fn day_night_and_moon_levels() {
        // Clear noon, overcast noon: full daylight.
        assert_eq!(daylight_of_lux(sun_lux(50.0)), 1.0);
        assert_eq!(daylight_of_lux(sun_lux(50.0) * OVERCAST_TRANSMISSION), 1.0);
        // Clear moonless night: a small light; overcast: darker.
        let clear = daylight_of_lux(STARLIGHT_LUX);
        let overcast = daylight_of_lux(STARLIGHT_LUX * OVERCAST_TRANSMISSION);
        assert!((0.1..0.2).contains(&clear), "{clear}");
        assert!(overcast < clear && overcast > 0.0);
        // A high full moon lights the night well; a quarter much less.
        let full = MoonPhase {
            illuminated_fraction: 1.0,
            phase_angle_deg: 0.0,
            cycle: 0.5,
        };
        let quarter = MoonPhase {
            illuminated_fraction: 0.5,
            phase_angle_deg: 90.0,
            cycle: 0.25,
        };
        let f = moon_lux(60.0, &full);
        let q = moon_lux(60.0, &quarter);
        assert!((q / f - 0.09).abs() < 0.02, "{}", q / f);
        assert_eq!(moon_lux(-1.0, &full), 0.0);
        let moonlit = daylight_of_lux(f + STARLIGHT_LUX);
        assert!((0.4..0.55).contains(&moonlit), "{moonlit}");
    }

    #[test]
    fn cloud_levels() {
        assert_eq!(cloud_cover(0, 0), 0.0);
        assert_eq!(cloud_cover(1, 0), 0.5);
        assert_eq!(cloud_cover(9, 0), 1.0);
        assert_eq!(cloud_cover(0, 1), PRECIP_MIN_COVER);
    }

    #[test]
    fn dawn_rises_through_the_twilights() {
        // 50 N 20 W, 1941-06-01: the sun is lowest about 01:20 UTC, rises about 05:25;
        // from 01:30 the light climbs through the twilights to full day, never falling.
        let mut last = -1.0;
        let mut seen = Vec::new();
        for minute in (0..=7 * 60).step_by(5) {
            let t = jd(1941, 6, 1, 1, 30).add_seconds(minute * 60);
            let l = light_at(t, 50.0, -20.0, 0.0);
            assert!(
                l.daylight >= last - 1e-9,
                "{minute}: {} < {last}",
                l.daylight
            );
            last = l.daylight;
            seen.push((l.sun_elevation_deg, l.daylight));
        }
        let at = |el: f64| {
            seen.iter()
                .min_by(|a, b| (a.0 - el).abs().total_cmp(&(b.0 - el).abs()))
                .unwrap()
                .1
        };
        assert!(at(-12.0) < 0.35, "nautical dawn {}", at(-12.0));
        assert!((0.55..0.75).contains(&at(-6.0)), "civil dawn {}", at(-6.0));
        assert!(at(0.0) > 0.85, "sunrise {}", at(0.0));
        assert_eq!(last, 1.0);
    }

    #[test]
    fn the_clock_sets_the_sensors_daylight() {
        // 50 N 20 W, 1941-06-01 01:00 UTC (local night), clear: dark without any hand
        // setting; noon is day.
        let origin = WorldPos::from_geo(GeoPos::new(-20.0, 50.0, 0.0));
        let mut state = SimState::new(1);
        state.sensors.sky = SkyClock::from_mission((1941, 6, 1, 1, 0, 0), origin, 0, 0);
        update(&mut state);
        let night = state.sensors.environment.daylight;
        assert!(night < 0.3, "{night}");
        state.sensors.sky = SkyClock::from_mission((1941, 6, 1, 13, 0, 0), origin, 2, 0);
        update(&mut state);
        assert_eq!(state.sensors.environment.daylight, 1.0);
        // Only every `UPDATE_SECONDS`: a hand setting holds until the next update.
        state.sensors.environment.daylight = 0.5;
        state.tick.0 += 1;
        update(&mut state);
        assert_eq!(state.sensors.environment.daylight, 0.5);
        state.tick.0 = UPDATE_SECONDS * u64::from(TICKS_PER_SECOND);
        update(&mut state);
        assert_eq!(state.sensors.environment.daylight, 1.0);
        assert!(SkyClock::from_mission((1941, 13, 1, 0, 0, 0), origin, 0, 0).is_none());
    }

    #[test]
    fn night_light_reads_the_table_or_falls_back_to_the_daylight() {
        use crate::asw::escort::{NIGHT, is_night};
        // Without a light table: the daylight as set by hand, night below the threshold.
        let mut state = SimState::new(1);
        state.sensors.environment.daylight = 0.5;
        assert_eq!(night_light(&state), 0.5);
        assert!(!is_night(&state));
        state.sensors.environment.daylight = NIGHT - 0.01;
        assert!(is_night(&state));
    }
}
