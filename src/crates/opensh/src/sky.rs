//! Sun, moon, stars and weather from the mission's date, time, place and weather keys
//! (`opensh-core::astro`, `documentation/rendering.md`, "Weather and night").
//!
//! The mission frame's origin stands in for the observer: across the few tens of
//! kilometres of a tactical scene the sun moves by a fraction of a degree. The lighting is
//! cached and recomputed when the sun has moved (every [`UPDATE_SECONDS`] of simulated
//! time), since `daylight` integrates the sky dome; the night sky (moon direction, star
//! rotation by the local sidereal time) is updated with it.
//!
//! Weather: the mission's `Fog`, `Clouds`, `Precip` and wind (`opensh_sim::mission::Weather`)
//! through `Weather::from_mission`, with the sea region at the mission origin as the sea
//! type (snow in the Arctic outside summer) and the mission month; fixed for the mission
//! (the random weather changes belong to the simulation, not done yet). Each frame gets the
//! shown simulation time (rain fall, cloud drift) and the world position of the render
//! origin (clouds stay put).

use glam::{DVec2, DVec3};
use opensh_core::astro::{Observer, Refraction, greenwich_mean_sidereal_time_deg, sky_state};
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_render::sky::SkyDesc;
use opensh_render::{Lighting, MissionWeather, NightSky, Renderer, Weather};
use opensh_vfs::Vfs;

use crate::session::MissionInfo;

/// Simulated seconds between lighting updates.
pub const UPDATE_SECONDS: f64 = 10.0;

/// World position (map metres, ADR 0014) of the mission frame's origin.
pub fn world_origin(info: &MissionInfo) -> DVec3 {
    let (lat, lon) = info.origin_lat_lon;
    WorldPos::from_geo(GeoPos::new(lon, lat, 0.0)).0
}

/// Cached lighting and night sky for the mission's sun and moon.
#[derive(Debug, Clone)]
pub struct SunClock {
    info: MissionInfo,
    bucket: Option<i64>,
    lighting: Lighting,
    night: NightSky,
    elevation_deg: f64,
}

impl SunClock {
    /// For a mission.
    pub fn new(info: MissionInfo) -> Self {
        Self {
            info,
            bucket: None,
            lighting: Lighting::default(),
            night: NightSky::new(glam::Vec3::NEG_Y, info.origin_lat_lon.0, 0.0),
            elevation_deg: 0.0,
        }
    }

    /// Lighting `seconds` after the mission start.
    pub fn lighting(&mut self, seconds: f64) -> Lighting {
        self.update(seconds);
        self.lighting
    }

    /// The night sky (moon, stars) `seconds` after the mission start.
    pub fn night_sky(&mut self, seconds: f64) -> NightSky {
        self.update(seconds);
        self.night
    }

    fn update(&mut self, seconds: f64) {
        let bucket = (seconds / UPDATE_SECONDS).floor() as i64;
        if self.bucket == Some(bucket) {
            return;
        }
        self.bucket = Some(bucket);
        let (lat, lon) = self.info.origin_lat_lon;
        let t = self.info.julian_at(bucket as f64 * UPDATE_SECONDS);
        let sky = sky_state(t, &Observer::sea_level(lat, lon), Refraction::Standard);
        self.elevation_deg = sky.sun.elevation_deg;
        self.lighting = Lighting::daylight(sky.sun.direction(), SkyDesc::default());
        let lst = greenwich_mean_sidereal_time_deg(t) + lon;
        self.night = NightSky::new(sky.moon.direction(), lat, lst);
    }

    /// Sun elevation in degrees at the last update.
    pub fn sun_elevation_deg(&self) -> f64 {
        self.elevation_deg
    }
}

/// The renderer's weather for a mission's weather keys (`sea_type`: the sea region id at
/// the mission origin, if known).
pub fn mission_weather(
    w: &opensh_sim::mission::Weather,
    info: &MissionInfo,
    sea_type: Option<i64>,
) -> Weather {
    Weather::from_mission(&MissionWeather {
        fog: w.fog,
        clouds: w.clouds,
        precip: w.precip,
        wind_heading_deg: w.wind_heading_deg,
        wind_speed: w.wind_speed,
        sea_type,
        month: Some(u32::from(info.start.month)),
    })
}

/// The sea region id (0 Atlantic, 80 Mediterranean, 150 Arctic) at the mission origin;
/// `None` (logged) without the data's sea region map.
pub fn sea_type(vfs: &Vfs, info: &MissionInfo) -> Option<i64> {
    let regions = opensh_world::SeaRegions::open(vfs)
        .inspect_err(|e| tracing::warn!("sea regions: {e}"))
        .ok()?;
    let (lat, lon) = info.origin_lat_lon;
    Some(i64::from(
        regions.region_at(GeoPos::new(lon, lat, 0.0)).id(),
    ))
}

/// The mission's sky for one frame: the weather at the shown time `seconds` with the
/// render origin `origin` (mission frame), and the night sky.
#[derive(Debug, Clone)]
pub struct MissionSky {
    sun: SunClock,
    weather: Weather,
    world_origin: DVec3,
}

impl MissionSky {
    /// The sky of a mission with weather `weather` (see [`mission_weather`]).
    pub fn new(info: MissionInfo, weather: Weather) -> Self {
        Self {
            sun: SunClock::new(info),
            weather,
            world_origin: world_origin(&info),
        }
    }

    /// The weather drawn.
    pub fn weather(&self) -> &Weather {
        &self.weather
    }

    /// The sun's clock.
    pub fn sun(&mut self) -> &mut SunClock {
        &mut self.sun
    }

    /// Sets the renderer's weather and night sky for a frame; returns the frame's
    /// lighting (daylight; the renderer applies the weather to it).
    pub fn apply(&mut self, renderer: &mut Renderer, seconds: f64, origin: DVec3) -> Lighting {
        let at = self.world_origin + origin;
        renderer.set_weather(Some(&Weather {
            time_s: seconds,
            origin: DVec2::new(at.x, at.z),
            ..self.weather
        }));
        renderer.set_night_sky(Some(&self.sun.night_sky(seconds)));
        self.sun.lighting(seconds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_core::astro::UtcDateTime;
    use opensh_render::{CloudKind, PrecipitationKind};

    fn info(month: u8) -> MissionInfo {
        MissionInfo {
            start: UtcDateTime::new(1941, month, 1, 0, 0, 0.0).unwrap(),
            origin_lat_lon: (70.0, 20.0),
        }
    }

    #[test]
    fn mission_keys_become_the_weather() {
        let w = opensh_sim::mission::Weather {
            fog: 0,
            clouds: 0,
            precip: 2,
            wind_heading_deg: 90.0,
            wind_speed: 12.0,
        };
        let rain = mission_weather(&w, &info(7), Some(150));
        assert_eq!(rain.precipitation, PrecipitationKind::Rain);
        assert_eq!(rain.cloud_kind, CloudKind::Storm);
        let snow = mission_weather(&w, &info(1), Some(150));
        assert_eq!(snow.precipitation, PrecipitationKind::Snow);
        assert!((rain.wind.length() - 12.0).abs() < 1e-3);
    }

    #[test]
    fn night_sky_follows_the_clock() {
        let mut sun = SunClock::new(info(6));
        let a = sun.night_sky(0.0);
        let b = sun.night_sky(6.0 * 3600.0);
        assert_ne!(a, b, "the stars turn with the sidereal time");
    }
}
