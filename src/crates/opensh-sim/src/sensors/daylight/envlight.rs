//! The light on a target for the detection rules, from the environment's colour tables
//! (`documentation/simulation/sensors-light-weather.md`, "Daylight", Light on a target;
//! twoteam/ai_escorts_spec_two_team.md 2.6 (A for the rule, A? for the light's strength)).
//!
//! The light is the scene's ambient light plus the sun's light on the target's face
//! towards the observer, each the luminance `0.3 r + 0.59 g + 0.11 b` (0..1) of its
//! `EnvColors` colour (`AmbientLightColor`, `SunLightColor`) at the sun's altitude, the
//! table's lowest key holding below it (stock −15°). The sun's term is weighted 0..1 by
//! the angle between its light and the line of sight: full with the sun behind the
//! observer, none looking towards it (*our reading* of "weighted by the angle", A?). The
//! moon is not a light source (A?). The table is the sea region's at the mission's origin
//! (`data/Env/SeaInf.raw`, `data/Env/EnvColors_*.dat`), the weather type by the cloud
//! cover ([`weather_type`], *ours*, as the drawn sea's).

use std::sync::Arc;

use opensh_vfs::Vfs;
use opensh_world::{EnvColors, SeaRegions};

/// A region's light table: per weather type the (sun altitude °, ambient luminance,
/// sun-light luminance) keys, highest altitude first.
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
    /// From a region's colour table.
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
                                luminance(s.sun_light),
                            )
                        })
                        .collect()
                })
                .collect(),
        }
    }

    /// The table of the sea region at `lat`/`lon` (degrees) of a data set, `None` (logged)
    /// without one; the region map and the tables are read once per data set.
    pub fn load(vfs: &Vfs, lat: f64, lon: f64) -> Option<Arc<Self>> {
        static REGIONS: opensh_assets::shared::Shared<Option<SeaRegions>> =
            opensh_assets::shared::Shared::new();
        static TABLES: opensh_assets::shared::Shared<Vec<Option<Arc<EnvLight>>>> =
            opensh_assets::shared::Shared::new();
        let regions = REGIONS.get_or_build(vfs, || {
            SeaRegions::open(vfs)
                .map_err(|e| tracing::warn!("sea regions: {e}; the Atlantic light table used"))
                .ok()
        });
        let region = regions
            .as_ref()
            .as_ref()
            .map_or(opensh_world::SeaRegion::from_id(0), |r| {
                r.region_at(opensh_core::coords::GeoPos::new(lon, lat, 0.0))
            });
        let tables = TABLES.get_or_build(vfs, || {
            use opensh_world::SeaRegion;
            [
                SeaRegion::Atlantic,
                SeaRegion::Mediterranean,
                SeaRegion::Arctic,
            ]
            .iter()
            .map(|&r| {
                EnvColors::load(vfs, r)
                    .map_err(|e| tracing::warn!("light table: {e}; the sky's light used"))
                    .ok()
                    .map(|c| Arc::new(Self::from_colors(&c)))
            })
            .collect()
        });
        let k = match region {
            opensh_world::SeaRegion::Mediterranean => 1,
            opensh_world::SeaRegion::Arctic => 2,
            _ => 0,
        };
        tables.get(k).cloned().flatten()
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

/// The weight 0..1 of the sun's light on a target's face seen along compass bearing
/// `bearing_deg` with the sun at azimuth `sun_azimuth_deg` and altitude `sun_altitude_deg`:
/// the cosine between the sun's light and the line of sight, 0 when the observer looks
/// towards the sun (A?).
pub fn sun_weight(bearing_deg: f64, sun_azimuth_deg: f64, sun_altitude_deg: f64) -> f64 {
    let c =
        -sun_altitude_deg.to_radians().cos() * (bearing_deg - sun_azimuth_deg).to_radians().cos();
    c.clamp(0.0, 1.0)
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
        // Looking away from the sun (it stands behind the observer): full; towards it: none.
        assert!((sun_weight(270.0, 90.0, 0.0) - 1.0).abs() < 1e-12);
        assert_eq!(sun_weight(90.0, 90.0, 0.0), 0.0);
        assert!((sun_weight(270.0, 90.0, -60.0) - 0.5).abs() < 1e-9);
        assert!((luminance(glam::Vec3::ONE) - 1.0).abs() < 1e-6);
        assert_eq!(weather_type(0.0), 0);
        assert_eq!(weather_type(0.5), 1);
        assert_eq!(weather_type(1.0), 2);
    }
}
