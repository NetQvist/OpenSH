//! Light by place, and the bright backgrounds a hull stands out against
//! (`documentation/simulation/sensors-light-weather.md`, "Daylight", Light by place and Backlight).
//!
//! The sun and the moon stand differently over places a few tens of kilometres apart, and
//! the clouds differ under the weather's fronts: each target is lit by the light where it
//! is. The light is worked out once per update ([`super::UPDATE_SECONDS`]) for each world
//! lattice cell of [`LIGHT_CELL_M`] that holds a live unit (its centre), and read by the
//! visual pass for the targets in it.
//!
//! A hull above the water seen against a bright background shows as a dark outline: after
//! sunset (and before sunrise) against the glow of the sky over the sun, and at night in
//! the moon's glitter path on the sea. [`PlaceSky::backlight_lux`] gives the brightness of
//! that background for a line of sight, as an illuminance the visual model reads like
//! daylight. The data has no such terms: the forms and constants are ours
//! (`documentation/open-values.md`).

use opensh_core::astro::{Observer, Refraction, sky_state, sun_horizontal};

use super::*;

/// Side of the lattice cell over which the light is taken as one (m). *Our choice*: the
/// sun moves about 0.05° across it, as much as in one light update.
pub const LIGHT_CELL_M: f64 = 5_000.0;
/// How much brighter the horizon sky over the set (or rising) sun is than the light the
/// sun gives the sea at the same depression. *Guess* (twilight skies are many times
/// brighter towards the sun than away from it).
pub const TWILIGHT_GLOW: f64 = 20.0;
/// The glow's spread in azimuth: `cos(Δazimuth)` to this power (towards the sun only).
/// *Guess* (about ±45° to half brightness).
pub const TWILIGHT_SPREAD_POWER: f64 = 2.0;
/// The moon's glitter path behind a hull, as a multiple of the full moon's zenith
/// illuminance at the moon's phase. *Guess* (the path is far brighter than the moonlit
/// sea beside it).
pub const GLITTER_GAIN: f64 = 10.0;
/// Mean square slope of the sea surface `a + b × wind (m/s)`: Cox & Munk (1954), the
/// public figure the drawn sea's glitter also uses (`documentation/rendering/ocean.md`).
pub const SLOPE_VARIANCE: (f64, f64) = (0.003, 5.12e-3);

/// The sky seen from one place at one instant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaceSky {
    /// The light there ([`Light`]).
    pub light: Light,
    /// Sun azimuth (degrees from north through east).
    pub sun_azimuth_deg: f64,
    /// Moon azimuth (degrees from north through east).
    pub moon_azimuth_deg: f64,
    /// The moon's illuminance (lux) were it at the zenith in its present phase.
    pub moon_zenith_lux: f64,
    /// Cloud cover 0..1 there.
    pub cover: f64,
}

/// The sky at `lat`/`lon` (degrees) at `time` under cloud cover `cover` (0..1).
pub fn place_sky(time: JulianDay, lat: f64, lon: f64, cover: f64) -> PlaceSky {
    let observer = Observer::sea_level(lat, lon);
    let sky = sky_state(time, &observer, Refraction::Standard);
    let sun = sun_horizontal(time, &observer, Refraction::None);
    let lux = illuminance(&sky, sun.elevation_deg, cover);
    PlaceSky {
        light: Light {
            sun_elevation_deg: sun.elevation_deg,
            moon_elevation_deg: sky.moon.elevation_deg,
            moon_illuminated: sky.moon_phase.illuminated_fraction,
            lux,
            daylight: daylight_of_lux(lux),
        },
        sun_azimuth_deg: sun.azimuth_deg,
        moon_azimuth_deg: sky.moon.azimuth_deg,
        moon_zenith_lux: moon_lux(90.0, &sky.moon_phase),
        cover: cover.clamp(0.0, 1.0),
    }
}

impl PlaceSky {
    /// The brightness (lux, read as daylight) of the background behind a hull seen along
    /// compass bearing `bearing_deg` with the wind `wind` (m/s) at the hull: the twilight
    /// glow over the sun (sun lux × [`TWILIGHT_GLOW`] × cos(Δaz)^[`TWILIGHT_SPREAD_POWER`],
    /// dimmed by the deck as the light is) plus the moon's glitter path (the moon's zenith
    /// lux × [`GLITTER_GAIN`] × exp(−(θ / 2σ)²), θ the angle between the line of sight and
    /// the moon's mirror image in the sea, σ² the sea's slope variance; none under a full
    /// deck, ×(1 − cover)).
    pub fn backlight_lux(&self, bearing_deg: f64, wind: f64) -> f64 {
        let deck = 1.0 - self.cover * (1.0 - OVERCAST_TRANSMISSION);
        let towards_sun = (bearing_deg - self.sun_azimuth_deg)
            .to_radians()
            .cos()
            .max(0.0);
        let glow = sun_lux(self.light.sun_elevation_deg)
            * TWILIGHT_GLOW
            * towards_sun.powf(TWILIGHT_SPREAD_POWER)
            * deck;
        glow + self.glitter_lux(bearing_deg, wind)
    }

    /// The moon's glitter path's part of [`Self::backlight_lux`].
    fn glitter_lux(&self, bearing_deg: f64, wind: f64) -> f64 {
        let el = self.light.moon_elevation_deg;
        if el.is_nan() || el <= 0.0 || self.cover >= 1.0 {
            return 0.0;
        }
        let width = 2.0 * (SLOPE_VARIANCE.0 + SLOPE_VARIANCE.1 * wind.max(0.0)).sqrt();
        let cos_theta =
            el.to_radians().cos() * (bearing_deg - self.moon_azimuth_deg).to_radians().cos();
        let theta = cos_theta.clamp(-1.0, 1.0).acos();
        self.moon_zenith_lux * GLITTER_GAIN * (-(theta / width).powi(2)).exp() * (1.0 - self.cover)
    }

    /// The brightest background any line of sight can have here ([`Self::backlight_lux`]
    /// looking straight at the glow and the glitter; an upper bound for culling).
    pub fn backlight_max_lux(&self) -> f64 {
        let deck = 1.0 - self.cover * (1.0 - OVERCAST_TRANSMISSION);
        let glow = sun_lux(self.light.sun_elevation_deg) * TWILIGHT_GLOW * deck;
        let glitter = if self.light.moon_elevation_deg > 0.0 {
            self.moon_zenith_lux * GLITTER_GAIN * (1.0 - self.cover)
        } else {
            0.0
        };
        glow + glitter
    }
}

/// The lattice cell holding world position `p`.
pub fn cell_of(p: glam::DVec3) -> [i64; 2] {
    [
        (p.x / LIGHT_CELL_M).floor() as i64,
        (p.z / LIGHT_CELL_M).floor() as i64,
    ]
}

/// The world position of the centre of `cell`.
fn cell_centre(cell: [i64; 2]) -> glam::DVec3 {
    glam::DVec3::new(
        (cell[0] as f64 + 0.5) * LIGHT_CELL_M,
        0.0,
        (cell[1] as f64 + 0.5) * LIGHT_CELL_M,
    )
}

/// The light of every cell holding a live unit, for one light update (`SensorState`).
/// Saved with the sky clock (`super::save`): the cells are those the units held at the
/// update's first tick, which a restored state cannot work out again, and the culling
/// bound (`sensors::reach`) reads them until the next update.
#[derive(Debug, Clone, Default)]
pub struct PlaceLights {
    /// The update the cells were worked out for.
    pub(super) bucket: Option<u64>,
    /// Cells, sorted.
    pub(super) cells: Vec<([i64; 2], PlaceSky)>,
}

impl PlaceLights {
    /// The skies worked out at the last update.
    pub fn skies(&self) -> impl Iterator<Item = &PlaceSky> {
        self.cells.iter().map(|(_, s)| s)
    }

    /// The sky of `cell` if worked out this update.
    fn get(&self, bucket: u64, cell: [i64; 2]) -> Option<PlaceSky> {
        (self.bucket == Some(bucket))
            .then(|| {
                self.cells
                    .binary_search_by(|(c, _)| c.cmp(&cell))
                    .ok()
                    .map(|k| self.cells[k].1)
            })
            .flatten()
    }
}

/// The cloud cover over `p`: the weather's there where it varies by position, else the
/// clock's (the weather here).
fn cover_at(state: &SimState, clock: &SkyClock, p: glam::DVec3) -> f64 {
    state
        .weather
        .as_ref()
        .filter(|w| w.varies_by_position())
        .map_or(clock.cloud_cover, |w| w.conditions_at(p.x, p.z).cloud_cover)
}

/// The sky of `cell` at the clock's update `bucket`, worked out afresh.
fn compute(state: &SimState, clock: &SkyClock, bucket: u64, cell: [i64; 2]) -> PlaceSky {
    let centre = cell_centre(cell);
    let geo = clock.origin.offset(centre).to_geo();
    place_sky(
        clock.time_at(bucket * UPDATE_SECONDS),
        geo.lat,
        geo.lon,
        cover_at(state, clock, centre),
    )
}

/// Works out the light of every cell that holds a live unit (in [`super::update`], at
/// each light update).
pub(super) fn refresh(state: &mut SimState, clock: &SkyClock, bucket: u64) {
    let mut lights = std::mem::take(&mut state.sensors.places);
    lights.bucket = Some(bucket);
    lights.cells.clear();
    let mut cells: Vec<[i64; 2]> = state
        .live_ids()
        .filter(|id| !state.units[id.index()].removed)
        .map(|id| cell_of(state.bodies[id.index()].position))
        .collect();
    cells.sort_unstable();
    cells.dedup();
    lights.cells.extend(
        cells
            .into_iter()
            .map(|c| (c, compute(state, clock, bucket, c))),
    );
    state.sensors.places = lights;
}

/// The sky over world position `p` now (`None` without a mission clock): the cell's of
/// this update, or worked out afresh for a cell no unit held at the update.
pub fn sky_at(state: &SimState, p: glam::DVec3) -> Option<PlaceSky> {
    let clock = state.sensors.sky.as_ref()?;
    let bucket = clock.bucket?;
    let cell = cell_of(p);
    Some(
        state
            .sensors
            .places
            .get(bucket, cell)
            .unwrap_or_else(|| compute(state, clock, bucket, cell)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_core::astro::UtcDateTime;

    fn jd(y: i32, mo: u8, d: u8, h: u8, mi: u8) -> JulianDay {
        UtcDateTime::new(y, mo, d, h, mi, 0.0).unwrap().julian_day()
    }

    #[test]
    fn the_sky_over_the_set_sun_backlights_a_hull() {
        // 50 N 20 W, 1941-06-01: sunset about 21:25 UTC; at 22:00 the sun is a few degrees
        // under the north-western horizon.
        let s = place_sky(jd(1941, 6, 1, 22, 0), 50.0, -20.0, 0.0);
        assert!(s.light.sun_elevation_deg < -2.0 && s.light.sun_elevation_deg > -9.0);
        let west = daylight_of_lux(s.backlight_lux(s.sun_azimuth_deg, 6.0));
        let east = daylight_of_lux(s.backlight_lux(s.sun_azimuth_deg + 180.0, 6.0));
        assert!(west > s.light.daylight + 0.1, "{west} {}", s.light.daylight);
        assert!(west > east + 0.1, "{west} {east}");
        assert!(s.backlight_max_lux() >= s.backlight_lux(s.sun_azimuth_deg, 6.0));
        // An overcast sky dims the glow.
        let grey = place_sky(jd(1941, 6, 1, 22, 0), 50.0, -20.0, 1.0);
        assert!(
            grey.backlight_lux(grey.sun_azimuth_deg, 6.0)
                < 0.5 * s.backlight_lux(s.sun_azimuth_deg, 6.0)
        );
    }

    #[test]
    fn the_moons_glitter_path_lies_under_the_moon_and_widens_with_the_wind() {
        let mut s = place_sky(jd(1941, 6, 1, 1, 0), 50.0, -20.0, 0.0);
        s.light.sun_elevation_deg = -30.0;
        s.light.moon_elevation_deg = 10.0;
        s.moon_azimuth_deg = 150.0;
        s.moon_zenith_lux = FULL_MOON_LUX;
        let on = s.backlight_lux(150.0, 6.0);
        let off = s.backlight_lux(150.0 + 40.0, 6.0);
        assert!(on > 1.0 && off < 0.1 * on, "{on} {off}");
        // A rougher sea spreads the path.
        assert!(s.backlight_lux(170.0, 14.0) > s.backlight_lux(170.0, 2.0));
        // A high moon puts its glitter under the observer, not behind a far hull.
        s.light.moon_elevation_deg = 70.0;
        assert!(s.backlight_lux(150.0, 6.0) < 0.01 * on);
        // No moon, no path; a full deck hides it.
        s.light.moon_elevation_deg = -5.0;
        assert_eq!(s.backlight_lux(150.0, 6.0), 0.0);
        s.light.moon_elevation_deg = 10.0;
        s.cover = 1.0;
        assert_eq!(s.backlight_lux(150.0, 6.0), 0.0);
    }

    #[test]
    fn places_far_apart_have_their_own_light() {
        // Dusk moves west: at the same instant the place 300 km west is lighter.
        let t = jd(1941, 6, 1, 21, 50);
        let east = place_sky(t, 50.0, -20.0, 0.0);
        let west = place_sky(t, 50.0, -24.2, 0.0);
        assert!(west.light.sun_elevation_deg > east.light.sun_elevation_deg + 1.0);
        assert!(west.light.daylight > east.light.daylight);
        assert_eq!(cell_of(glam::DVec3::new(4999.0, 0.0, -1.0)), [0, -1]);
    }
}
