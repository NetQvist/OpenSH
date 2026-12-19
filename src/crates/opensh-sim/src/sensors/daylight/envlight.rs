//! The light on a target for the detection rules, from the environment's colour tables
//! (`documentation/simulation/sensors-light-weather.md`, "Daylight", Light on a target;
//! twoteam/ai_escorts_spec_two_team.md 2.4 "The light on the target" (A; A? the ambient
//! light's own intensity, taken as 1), answers_round5_detect AI 2.6 (A)).
//!
//! The light is the scene's ambient light plus the sun's light, each the luminance
//! `0.3 r + 0.59 g + 0.11 b` (0..1) of its `EnvColors` colour (`AmbientLightColor`,
//! `SunLightColor` × `SunLightMultiplication`) at the sun's altitude, the table's lowest key
//! holding below it (stock −15°). The sun's term is weighted by the smooth half-cosine
//! `½ (1 − cos(altitude) · cos(sun's bearing − bearing to the target))`, the altitude taken
//! no lower than [`SUN_FLOOR_DEG`] ([`sun_weight`]). The moon is not a light source (A?).
//! One table per mission: the mission file's `SeaType` through `Env.cfg` `[EnvColors]`
//! (campaign patrols 0, the Atlantic table), not by position; the weather type by the cloud
//! cover ([`weather_type`], *ours*, as the drawn sea's).

use std::sync::Arc;

use opensh_vfs::Vfs;
use opensh_world::EnvColors;

/// A mission's light table: per weather type the (sun altitude °, ambient luminance,
/// sun-light luminance × `SunLightMultiplication`) keys, highest altitude first.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EnvLight {
    weathers: Vec<Vec<(f64, f64, f64)>>,
}

/// The luminance of an sRGB colour (0..1 components): `0.3 r + 0.59 g + 0.11 b`
/// (twoteam/ai_escorts_spec_two_team.md 2.6 (A)).
pub fn luminance(c: glam::Vec3) -> f64 {
    0.3 * f64::from(c.x) + 0.59 * f64::from(c.y) + 0.11 * f64::from(c.z)
}

/// The colour tables' weather type for a cloud cover 0..1: 0 clear, 1 broken cloud, 2
/// overcast (*ours*: the drawn sea's mapping, `opensh_app::sea::weather_type`).
pub fn weather_type(cover: f64) -> usize {
    if cover >= 0.85 {
        2
    } else if cover > 0.3 {
        1
    } else {
        0
    }
}

impl EnvLight {
    /// From a colour table.
    pub fn from_colors(colors: &EnvColors) -> Self {
        Self {
            weathers: colors
                .weathers
                .iter()
                .map(|sets| {
                    sets.iter()
                        .map(|s| {
                            (
                                f64::from(s.sun_altitude_deg),
                                luminance(s.ambient_light),
                                luminance(s.sun_light)
                                    * f64::from(s.sun_light_multiplication).max(0.0),
                            )
                        })
                        .collect()
                })
                .collect(),
        }
    }

    /// The table of the mission's sea type `sea_type` (`SeaType`: 0 Atlantic, 80
    /// Mediterranean, 150 Arctic; `Env.cfg` `[EnvColors]`), `None` (logged) without one.
    pub fn load(vfs: &Vfs, sea_type: i64) -> Option<Arc<Self>> {
        EnvColors::load_sea_type(vfs, sea_type)
            .map_err(|e| tracing::warn!("light table: {e}; the sky's light used"))
            .ok()
            .map(|c| Arc::new(Self::from_colors(&c)))
    }

    /// The ambient and sun-light luminances of weather type `weather` (clamped to the
    /// table) at sun altitude `altitude` (degrees): linear between the two neighbouring
    /// keys, the end keys beyond them; `None` for an empty table.
    pub fn sample(&self, weather: usize, altitude: f64) -> Option<(f64, f64)> {
        let sets = self
            .weathers
            .get(weather.min(self.weathers.len().checked_sub(1)?))?;
        let first = sets.first()?;
        let alt = if altitude.is_finite() { altitude } else { 0.0 };
        if alt >= first.0 {
            return Some((first.1, first.2));
        }
        for w in sets.windows(2) {
            let (hi, lo) = (w[0], w[1]);
            if alt >= lo.0 {
                let span = hi.0 - lo.0;
                let t = if span > 0.0 { (alt - lo.0) / span } else { 0.0 };
                return Some((lo.1 + (hi.1 - lo.1) * t, lo.2 + (hi.2 - lo.2) * t));
            }
        }
        let last = sets.last()?;
        Some((last.1, last.2))
    }
}

/// The lowest the sun is taken for the direction of its light (degrees): the environment's
/// lowest sun elevation (twoteam/ai_escorts_spec_two_team.md 2.4 (A?: a scene setting, 15°
/// below the horizon unless the scene sets another)).
pub const SUN_FLOOR_DEG: f64 = -15.0;

/// The weight 0..1 of the sun's light on a target seen along compass bearing `bearing_deg`
/// with the sun at azimuth `sun_azimuth_deg` and altitude `sun_altitude_deg`:
/// `½ (1 − cos(altitude) · cos(azimuth − bearing))`, the altitude no lower than
/// [`SUN_FLOOR_DEG`] (answers_round5_detect AI 2.6 (A)). About 0.98 with the sun low behind
/// the observer, ½ abeam or overhead, about 0.02 looking towards it.
pub fn sun_weight(bearing_deg: f64, sun_azimuth_deg: f64, sun_altitude_deg: f64) -> f64 {
    half_cosine(
        bearing_deg,
        sun_azimuth_deg,
        sun_altitude_deg.max(SUN_FLOOR_DEG),
    )
}

/// The half-cosine weight of a light standing at compass bearing `azimuth_deg` and
/// elevation `elevation_deg` from the target, the target seen along `bearing_deg`
/// (2.4 (A): the sun's and every other light's).
pub fn half_cosine(bearing_deg: f64, azimuth_deg: f64, elevation_deg: f64) -> f64 {
    let c = elevation_deg.to_radians().cos() * (azimuth_deg - bearing_deg).to_radians().cos();
    (0.5 * (1.0 - c)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_holds_its_lowest_key_and_the_sun_lights_from_behind() {
        let t = EnvLight {
            weathers: vec![vec![(30.0, 0.5, 0.9), (0.0, 0.2, 0.3), (-15.0, 0.08, 0.06)]],
        };
        assert_eq!(t.sample(0, 60.0), Some((0.5, 0.9)));
        assert_eq!(t.sample(0, -40.0), Some((0.08, 0.06)));
        let (a, s) = t.sample(5, 15.0).unwrap();
        assert!((a - 0.35).abs() < 1e-12 && (s - 0.6).abs() < 1e-12);
        // The half-cosine: the sun behind the observer (looking away from it) about 0.98
        // at night (the altitude held at −15°), abeam or overhead ½, towards it about 0.02.
        assert!((sun_weight(270.0, 90.0, 0.0) - 1.0).abs() < 1e-12);
        assert!((sun_weight(270.0, 90.0, -40.0) - 0.983).abs() < 1e-3);
        assert!((sun_weight(90.0, 90.0, -40.0) - 0.017).abs() < 1e-3);
        assert!((sun_weight(0.0, 90.0, -40.0) - 0.5).abs() < 1e-12);
        assert!((sun_weight(0.0, 90.0, 90.0) - 0.5).abs() < 1e-12);
        assert!((luminance(glam::Vec3::ONE) - 1.0).abs() < 1e-6);
        assert_eq!(weather_type(0.0), 0);
        assert_eq!(weather_type(0.5), 1);
        assert_eq!(weather_type(1.0), 2);
    }

    #[test]
    fn the_tables_sun_light_follows_the_clock_and_the_cloud() {
        use super::super::{SkyClock, table_sun_light, update};
        use opensh_core::coords::{GeoPos, WorldPos};
        // A clear table whose sun lights until 2° below the horizon; an overcast one
        // without sun.
        let table = EnvLight {
            weathers: vec![
                vec![
                    (30.0, 0.4, 1.2),
                    (0.0, 0.2, 0.3),
                    (-2.0, 0.15, 0.1),
                    (-15.0, 0.05, 0.0),
                ],
                vec![(30.0, 0.5, 0.6), (-15.0, 0.05, 0.0)],
                vec![(30.0, 0.8, 0.0), (-15.0, 0.04, 0.0)],
            ],
        };
        let origin = WorldPos::from_geo(GeoPos::new(-20.0, 50.0, 0.0));
        let at_with = |table: &EnvLight, hour: u32, clouds: i64| {
            let mut state = crate::state::SimState::new(1);
            state.sensors.env_light = Some(Arc::new(table.clone()));
            assert_eq!(table_sun_light(&state), None);
            state.sensors.sky = SkyClock::from_mission((1941, 6, 1, hour, 0, 0), origin, clouds, 0);
            update(&mut state);
            table_sun_light(&state).unwrap()
        };
        let at = |hour: u32, clouds: i64| at_with(&table, hour, clouds);
        // 50 N 20 W, 1 June 1941: noon clear (sun about 62° high) the top key; 01:00
        // (the sun far below) none; an overcast sky whose table sun never lights reads the
        // broken sky's sun, so an overcast noon is still day.
        assert!((at(13, 0) - 1.2).abs() < 1e-12);
        assert_eq!(at(1, 0), 0.0);
        assert!((at(13, 2) - 0.6).abs() < 1e-12);
        assert_eq!(at(1, 2), 0.0);
        // An overcast sun that gives some light keeps its own value.
        let mut lit = table.clone();
        lit.weathers[2] = vec![(30.0, 0.8, 0.3), (-15.0, 0.04, 0.0)];
        assert!((at_with(&lit, 13, 2) - 0.3).abs() < 1e-12);
        // The enemy's night reads the table's sun, whatever the scene daylight says: a
        // night clock is night though the daylight (moon, sky glow) is set high, and an
        // overcast noon under the dark-sun table is day.
        use super::super::night_light;
        use crate::asw::escort::is_night;
        let mut state = crate::state::SimState::new(1);
        state.sensors.env_light = Some(Arc::new(table.clone()));
        state.sensors.sky = SkyClock::from_mission((1941, 6, 1, 1, 0, 0), origin, 0, 0);
        update(&mut state);
        state.sensors.environment.daylight = 0.9;
        assert_eq!(night_light(&state), 0.0);
        assert!(is_night(&state));
        state.sensors.sky = SkyClock::from_mission((1941, 6, 1, 13, 0, 0), origin, 2, 0);
        update(&mut state);
        assert!(!is_night(&state));
    }
}
