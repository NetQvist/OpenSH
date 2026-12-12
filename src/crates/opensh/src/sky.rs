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
//!
//! Water colours: with the data's environment tables ([`MissionSky::with_water`]) each
//! frame sets the renderer's water look for the sea region, the weather type and the sun's
//! elevation (`opensh_app::sea::WaterTables`; `documentation/rendering.md`, "Water look").

use glam::{DVec2, DVec3};
use opensh_app::sea::{WaterTables, weather_type};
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

/// The visibility at sea level (m) the renderer draws for the mission's weather `w`
/// (`Weather::effective_visibility_m`: fog, precipitation, spray): the game hands the same
/// number to the simulation's visual sensors and to the watch officer's reports.
pub fn sensor_visibility(
    w: &opensh_sim::mission::Weather,
    info: &MissionInfo,
    sea_type: Option<i64>,
) -> f64 {
    f64::from(mission_weather(w, info, sea_type).effective_visibility_m())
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
    water: Option<WaterTables>,
}

impl MissionSky {
    /// The sky of a mission with weather `weather` (see [`mission_weather`]).
    pub fn new(info: MissionInfo, weather: Weather) -> Self {
        Self {
            sun: SunClock::new(info),
            weather,
            world_origin: world_origin(&info),
            water: None,
        }
    }

    /// Adds the data's water colours for the sea region `sea_type` (see [`sea_type`];
    /// `None`: the default sea). Without the tables (logged) the renderer's default look
    /// stays.
    pub fn with_water(mut self, vfs: &Vfs, sea_type: Option<i64>) -> Self {
        let region = opensh_world::SeaRegion::from_id(
            sea_type.and_then(|t| u8::try_from(t).ok()).unwrap_or(0),
        );
        self.water = WaterTables::load(vfs, region)
            .inspect_err(|e| tracing::warn!("water colours: {e:#}"))
            .ok();
        self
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
        let lighting = self.sun.lighting(seconds);
        if let Some(water) = &self.water {
            renderer.set_water_look(water.look(
                weather_type(Some(&self.weather)),
                self.sun.sun_elevation_deg() as f32,
                self.weather.wind.length(),
            ));
        }
        lighting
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
    fn the_sim_light_uses_the_drawn_sun() {
        // The simulation's daylight clock and the renderer's sun clock for one mission see
        // the same sun (the sim's elevation is geometric, the sky's refracted: under 0.6°
        // apart), so the picture and the sensors agree on day, dusk and night.
        let info = MissionInfo {
            start: UtcDateTime::new(1941, 6, 1, 18, 0, 0.0).unwrap(),
            origin_lat_lon: (50.0, -20.0),
        };
        let origin = WorldPos::from_geo(GeoPos::new(-20.0, 50.0, 0.0));
        let clock = opensh_sim::sensors::daylight::SkyClock::from_mission(
            (1941, 6, 1, 18, 0, 0),
            origin,
            0,
            0,
        )
        .unwrap();
        let mut sun = SunClock::new(info);
        let mut last = f64::INFINITY;
        for hour in 0..=6u64 {
            let s = hour * 3600;
            sun.lighting(s as f64);
            let drawn = sun.sun_elevation_deg();
            let light = opensh_sim::sensors::daylight::light_at(clock.time_at(s), 50.0, -20.0, 0.0);
            assert!(
                (drawn - light.sun_elevation_deg).abs() < 0.6,
                "{hour} h: drawn {drawn:.2}°, sim {:.2}°",
                light.sun_elevation_deg
            );
            // Dusk (sunset about 21:15 UTC there): the light falls through the evening.
            assert!(light.daylight <= last, "{hour} h: {}", light.daylight);
            last = light.daylight;
        }
        assert!(last < 0.3, "night by midnight UTC: {last}");
    }

    #[test]
    fn the_sensors_see_as_far_as_the_drawn_fog() {
        // The number the game gives the simulation is the renderer's own, and the mission
        // loader's mapping gives the same (within the renderer's f32).
        for (fog, precip, wind, sea, month) in [
            (3, 0, 7.0, Some(0), 6),
            (0, 2, 15.0, Some(0), 6),
            (1, 1, 5.0, Some(150), 1),
            (0, 0, 22.0, None, 8),
        ] {
            let w = opensh_sim::mission::Weather {
                fog,
                clouds: 1,
                precip,
                wind_heading_deg: 90.0,
                wind_speed: wind,
            };
            let mut i = info(month);
            i.origin_lat_lon = (50.0, -20.0);
            let drawn = sensor_visibility(&w, &i, sea);
            let sim = opensh_sim::mission::weather_visibility(&w, sea, Some(u32::from(month)));
            assert!(
                (drawn - sim).abs() / sim < 1e-4,
                "{fog} {precip} {wind}: drawn {drawn}, sim {sim}"
            );
        }
        let heavy = opensh_sim::mission::Weather {
            fog: 3,
            ..Default::default()
        };
        assert!((sensor_visibility(&heavy, &info(6), None) - 500.0).abs() < 5.0);
    }

    #[test]
    fn night_sky_follows_the_clock() {
        let mut sun = SunClock::new(info(6));
        let a = sun.night_sky(0.0);
        let b = sun.night_sky(6.0 * 3600.0);
        assert_ne!(a, b, "the stars turn with the sidereal time");
    }
}
