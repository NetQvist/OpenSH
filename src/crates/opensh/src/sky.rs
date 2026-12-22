//! Sun, moon, stars and weather from the mission's date, time, place and weather keys
//! (`opensh-core::astro`, `documentation/rendering/weather.md`, "Weather and night").
//!
//! The mission frame's origin stands in for the observer: across the few tens of
//! kilometres of a tactical scene the sun moves by a fraction of a degree. The lighting is
//! cached and recomputed when the sun has moved (every [`UPDATE_SECONDS`] of simulated
//! time), since `daylight` integrates the sky dome; the night sky (moon direction, star
//! rotation by the local sidereal time) is updated with it.
//!
//! Weather: at the start the mission's `Fog`, `Clouds`, `Precip` and wind
//! (`opensh_sim::mission::Weather`) through `Weather::from_mission`, with the sea region at
//! the mission origin as the sea type and the mission
//! month; then every frame the simulation's changing weather ([`view_weather`] of the
//! snapshot's `WeatherView`: continuous fog, cover, deck, rain and wind, so the picture
//! follows without pops). Each frame gets the shown simulation time (rain fall, cloud
//! drift) and the world position of the render origin (clouds stay put).
//!
//! Water colours: with the data's environment tables ([`MissionSky::with_water`]) each
//! frame sets the renderer's water look for the sea region, the weather type and the sun's
//! elevation (`opensh_app::sea::WaterTables`; `documentation/rendering/ocean/water-look.md`, "Water look").

use glam::{DVec2, DVec3};
use opensh_app::sea::WaterTables;
use opensh_app::storm_look;
use opensh_core::astro::{Observer, Refraction, greenwich_mean_sidereal_time_deg, sky_state};
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_core::math::smoothstep;
use opensh_render::sky::SkyDesc;
use opensh_render::{Lighting, MissionWeather, NightSky, Renderer, WaterLook, Weather};
use opensh_vfs::Vfs;

use crate::session::MissionInfo;

mod lens;
pub use lens::*;

/// The fill light on outdoor models (`Lighting::ambient_fill`): the ambient on a hull side
/// turned away from the sun at least 0.4 of the direct sun's irradiance, so that a hull side
/// turned away from the morning sun is only a little darker than the lit
/// side (sRGB about 101–115 against 114–121), where the physical sky alone leaves it at
/// about a third. *Tuned* with [`OBJECT_SUN`], under the
/// display exposure that shows the data's sky as stored (`opensh_render::exposure`).
pub const OUTDOOR_FILL: f32 = 0.4;

/// The share of the direct sun on outdoor models (`Lighting::object_sun`, [`object_sun`];
/// the sky, the sea and the land keep the full sun) with the sun [`LOW_SUN_RANGE`]`.1` or
/// more above the horizon. *Tuned*: the
/// sunlit hull shows about its paint's colour at every hour from 05 to 19
/// (sRGB about 115–126) and its shaded side about 0.85 of that, a flat light, where the
/// physical sun on our hulls (exposed for the same sky and sea) gave 150–172 with the sun
/// 15–40° up, abeam. Fitted under the display exposure that shows the data's sky as stored.
pub const OBJECT_SUN: f32 = 0.5;

/// The share of the direct sun on outdoor models with the sun [`LOW_SUN_RANGE`]`.0` or less
/// above the horizon. *Our fit*: there the fill is at its floor (the physical sun is weak),
/// so the lit hull at 05:00 and 19:00 (117, 97, 78 and 122, 107, 88 at a sun 6°
/// and 9.5° up) needs more of the sun than by day; the tables' sunlight also stays bright
/// down to 2° while their ambient light falls (`notes/formats/env.md`). More than the full
/// sun: under the display exposure (the data's sky as stored) a low sun's physical light
/// leaves the lit side dark.
pub const LOW_SUN_OBJECT_SUN: f32 = 1.6;

/// Sun elevations (degrees) over which [`object_sun`] goes from [`LOW_SUN_OBJECT_SUN`] to
/// [`OBJECT_SUN`].
pub const LOW_SUN_RANGE: (f32, f32) = (10.0, 15.0);

/// The share of the direct sun on outdoor models for a sun elevation (degrees):
/// [`LOW_SUN_OBJECT_SUN`] up to 10°, [`OBJECT_SUN`] from 15° (smooth between).
pub fn object_sun(sun_elevation_deg: f32) -> f32 {
    let (a, b) = LOW_SUN_RANGE;
    let t = smoothstep(a, b, sun_elevation_deg);
    LOW_SUN_OBJECT_SUN + (OBJECT_SUN - LOW_SUN_OBJECT_SUN) * t
}

/// Exposure multiplier at night ([`night_exposure`]), on top of the auto-exposure. *Tuned*:
/// at night the picture is about half as bright as it was in sRGB everywhere
/// near the camera (the bridge lit by nothing, the sea 7, 13, 17), where the eye-like
/// auto-exposure lifts a dark scene by 0.75 of its darkness.
pub const NIGHT_EXPOSURE: f32 = 0.8;
/// Sun elevations (degrees) over which the exposure falls from 1 to [`NIGHT_EXPOSURE`]: twilight
/// keeps the day's exposure (03:00 is still blue-grey).
pub const NIGHT_EXPOSURE_RANGE: (f32, f32) = (-10.5, -12.5);

/// The exposure multiplier for a sun elevation (degrees): 1 by day and through twilight,
/// falling smoothly to [`NIGHT_EXPOSURE`] at night.
pub fn night_exposure(sun_elevation_deg: f32) -> f32 {
    let (a, b) = NIGHT_EXPOSURE_RANGE;
    let t = smoothstep(a, b, sun_elevation_deg);
    1.0 + (NIGHT_EXPOSURE - 1.0) * t
}

/// Simulated seconds between lighting updates.
pub const UPDATE_SECONDS: f64 = 10.0;

/// World position (map metres) of the mission frame's origin.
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

    /// Takes a new mission clock (the debug panel's clock shift); recomputed at the next
    /// call.
    pub fn set_info(&mut self, info: MissionInfo) {
        self.info = info;
        self.bucket = None;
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
        self.lighting = Lighting {
            ambient_fill: OUTDOOR_FILL,
            object_sun: object_sun(sky.sun.elevation_deg as f32),
            exposure: night_exposure(sky.sun.elevation_deg as f32),
            ..Lighting::daylight(sky.sun.direction(), SkyDesc::default())
        };
        let lst = greenwich_mean_sidereal_time_deg(t) + lon;
        self.night = NightSky {
            moon_cycle: sky.moon_phase.cycle as f32,
            ..NightSky::at_epoch(sky.moon.direction(), lat, lst, t)
        };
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

/// The renderer's weather for the simulation's weather now (`opensh_sim::weather`): the
/// continuous conditions, so a change is drawn gradually. Cloud base between the decks'
/// bases, fog layer from haze (400 m) to sea fog (200 m) as the fog thickens, wet surfaces
/// fading in with the first rain. The visibility drawn is the fog's × the night's factor
/// (`WeatherView::night`, a data set's night fog distances), as the watch's.
///
/// The fog is one everywhere (`documentation/simulation/sensor-factors.md`).
pub fn view_weather(v: &opensh_sim::weather::WeatherView) -> Weather {
    use opensh_render::{CloudKind, PrecipitationKind};
    let c = &v.conditions;
    let (kind, mix) = Weather::deck_of(c.deck as f32);
    let base = kind.base_m() + (kind.heavier().base_m() - kind.base_m()) * mix;
    let vis = c.fog_visibility_m.max(1.0);
    let (clear, light) = (
        opensh_core::visibility::FOG_LEVEL_VISIBILITY_M[0],
        opensh_core::visibility::FOG_LEVEL_VISIBILITY_M[1],
    );
    let fogginess = ((clear.ln() - vis.ln()) / (clear.ln() - light.ln())).clamp(0.0, 1.0) as f32;
    let i = c.precip_intensity.clamp(0.0, 1.0) as f32;
    let precipitation = match v.precipitation {
        _ if i <= 0.0 => PrecipitationKind::None,
        opensh_core::visibility::Precipitation::Snow => PrecipitationKind::Snow,
        _ => PrecipitationKind::Rain,
    };
    let fade = (i / 0.2).clamp(0.0, 1.0);
    let wind = opensh_sim::sea::wind_direction(c.wind_heading_deg) * c.wind_speed.max(0.0);
    debug_assert!(kind != CloudKind::Storm || mix == 0.0);
    Weather {
        cloud_cover: c.cloud_cover.clamp(0.0, 1.0) as f32,
        cloud_kind: kind,
        cloud_mix: mix,
        cloud_base_m: base,
        visibility_m: (vis * v.night.visibility_scale.max(0.01)) as f32,
        fog_height_m: opensh_render::weather::HAZE_HEIGHT_M
            + (opensh_render::weather::SEA_FOG_HEIGHT_M - opensh_render::weather::HAZE_HEIGHT_M)
                * fogginess,
        precipitation,
        precipitation_intensity: i,
        wetness: if precipitation == PrecipitationKind::Rain {
            (0.5 + 0.5 * i) * fade
        } else {
            0.0
        },
        wind: glam::Vec3::new(wind.x as f32, 0.0, wind.y as f32),
        time_s: 0.0,
        origin: DVec2::ZERO,
        rain_drops: None,
    }
}

/// The colour tables' weather type as a continuous index 0..2 (see
/// `opensh_app::sea::weather_type`): towards 2 as the deck turns overcast, towards 1 as
/// broken cloud covers more than about a third of the sky.
pub fn weather_index(w: &Weather) -> f32 {
    let deck = match w.cloud_kind {
        opensh_render::CloudKind::Broken => w.cloud_mix,
        _ => 1.0,
    }
    .clamp(0.0, 1.0)
        * if w.cloud_cover > 0.0 { 1.0 } else { 0.0 };
    let t = ((w.cloud_cover - 0.2) / 0.2).clamp(0.0, 1.0);
    let broken = t * t * (3.0 - 2.0 * t);
    deck * 2.0 + (1.0 - deck) * broken
}

/// Starts the simulation's weather at `weather` (the scenario's own after `--wind`): the
/// scenario's rules (a mission's header, a patrol's) are kept, the region is the sea type at
/// the origin and the month the mission's (the patrol's climate). Sets the sea, the
/// sky's cover and the sensors' visibility (`SimState::set_weather`). Nothing for a state
/// restored from a save ([`is_restored`]): it keeps its saved weather.
pub fn start_weather(
    state: &mut opensh_sim::SimState,
    weather: opensh_sim::mission::Weather,
    info: &MissionInfo,
    sea_type: Option<i64>,
) {
    use opensh_sim::weather::DynamicWeather;
    // A game loaded from a save goes on in its saved weather (and sea), not the start's.
    if is_restored(state) {
        return;
    }
    let rules = state
        .weather
        .as_ref()
        .map(|w| *w.rules())
        .unwrap_or_default();
    let forced = state.weather.as_ref().map(|w| w.forced().to_vec());
    let mut w = DynamicWeather::new(weather, rules)
        .with_region(sea_type, Some(u32::from(info.start.month)));
    for (at, levels) in forced.into_iter().flatten() {
        w.force(at, levels);
    }
    state.set_weather(Some(w));
}

/// The state was restored from a save (its clock has run): its weather, sea and the
/// sensors' visibility are the saved ones, which the start of a mission must not replace.
pub fn is_restored(state: &opensh_sim::SimState) -> bool {
    state.tick.0 > 0
}

/// Parses `--weather-at`: `t=<seconds>:<weather>` entries separated by `;`, the weather a
/// preset (`calm`, `clear`, `partly`, `overcast`, `fog`, `rain`, `storm`) or the levels
/// `fog,clouds,precip,wind[,heading]`. Presets keep `heading` (the start's).
pub fn parse_weather_changes(
    text: &str,
    heading: f64,
) -> anyhow::Result<Vec<(opensh_sim::Tick, opensh_sim::mission::Weather)>> {
    use anyhow::{Context, anyhow, bail};
    let mut out = Vec::new();
    for entry in text
        .split([';', '\n'])
        .map(str::trim)
        .filter(|e| !e.is_empty())
    {
        let (t, w) = entry
            .strip_prefix("t=")
            .and_then(|r| r.split_once(':'))
            .ok_or_else(|| anyhow!("weather change `{entry}`: expected `t=<seconds>:<weather>`"))?;
        let seconds: f64 = t
            .trim()
            .parse()
            .with_context(|| format!("bad time in `{entry}`"))?;
        if !seconds.is_finite() || seconds < 0.0 {
            bail!("weather change `{entry}`: time must be a non-negative number");
        }
        out.push((
            opensh_sim::Tick::from_seconds(seconds),
            weather_levels(w, heading)?,
        ));
    }
    Ok(out)
}

/// One weather preset or set of levels for a still's start or a timed change.
pub fn weather_levels(w: &str, heading: f64) -> anyhow::Result<opensh_sim::mission::Weather> {
    use anyhow::{Context, bail};
    let level = |fog, clouds, precip, wind_speed| opensh_sim::mission::Weather {
        fog,
        clouds,
        precip,
        wind_heading_deg: heading,
        wind_speed,
    };
    let w = w.trim();
    Ok(match w.to_ascii_lowercase().as_str() {
        "calm" => level(0, 0, 0, 1.0),
        "clear" => level(0, 0, 0, 5.0),
        "partly" => level(0, 1, 0, 6.0),
        "overcast" => level(0, 2, 0, 8.0),
        "fog" => level(3, 1, 0, 2.0),
        "rain" => level(1, 2, 1, 10.0),
        "storm" => level(1, 2, 2, 15.0),
        _ => {
            let v: Vec<f64> = w
                .split(',')
                .map(|x| x.trim().parse::<f64>())
                .collect::<Result<_, _>>()
                .with_context(|| format!("weather `{w}`: a preset or fog,clouds,precip,wind"))?;
            if !(4..=5).contains(&v.len()) {
                bail!("weather `{w}`: fog,clouds,precip,wind[,heading]");
            }
            opensh_sim::mission::Weather {
                wind_heading_deg: v.get(4).copied().unwrap_or(heading),
                ..level(v[0] as i64, v[1] as i64, v[2] as i64, v[3])
            }
        }
    })
}

/// Forces the `--weather-at` changes on the scenario's weather (after [`start_weather`]).
pub fn force_weather_changes(
    state: &mut opensh_sim::SimState,
    text: Option<&str>,
) -> anyhow::Result<()> {
    let Some(text) = text else { return Ok(()) };
    let Some(w) = state.weather.as_mut() else {
        anyhow::bail!("--weather-at: the scenario has no weather");
    };
    for (at, levels) in parse_weather_changes(text, w.start().wind_heading_deg)? {
        w.force(at, levels);
    }
    Ok(())
}

/// The ambience's wind (m/s) and rain intensity 0..1 of the simulation's weather
/// ([`sound_rain`]).
pub fn sound_weather(w: &opensh_sim::weather::WeatherView) -> (f64, f64) {
    (
        w.conditions.wind_speed,
        sound_rain(w.conditions.precip_intensity, w.precipitation),
    )
}

/// The rain (0..1) the ambience hears for precipitation `intensity` (0..1) of `kind`:
/// above 0 exactly while the sky draws rain ([`view_weather`]: any intensity above 0 that is
/// not snow), so the rain loop plays under drawn rain, as loud as it falls, and never under snow.
pub fn sound_rain(intensity: f64, kind: opensh_core::visibility::Precipitation) -> f64 {
    if intensity.is_nan() || kind == opensh_core::visibility::Precipitation::Snow {
        return 0.0;
    }
    intensity.clamp(0.0, 1.0)
}

/// Two water looks blended (`t` 0 → `a`, 1 → `b`).
fn blend_look(a: WaterLook, b: WaterLook, t: f32) -> WaterLook {
    let l = |x: f32, y: f32| x + (y - x) * t;
    WaterLook {
        light: a.light.lerp(b.light, t),
        dark: a.dark.lerp(b.dark, t),
        haze: a.haze.lerp(b.haze, t),
        ambient: a.ambient.lerp(b.ambient, t),
        sun: a.sun.lerp(b.sun, t),
        clouds: a.clouds.lerp(b.clouds, t),
        reflect_min: l(a.reflect_min, b.reflect_min),
        reflect_max: l(a.reflect_max, b.reflect_max),
        fresnel_power: l(a.fresnel_power, b.fresnel_power),
        wake: a.wake.lerp(b.wake, t),
        wake_under: a.wake_under.lerp(b.wake_under, t),
        underwater: a.underwater.lerp(&b.underwater, t),
    }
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
    /// The data's sky (picture, sun, halo, band; `documentation/rendering/sky.md`, "Sky from
    /// the data"); without it the atmosphere model's sky.
    data_sky: Option<opensh_app::sky_data::DataSky>,
    /// The drawn moonlight's multiple (`WeatherView::night`; 0 without the set's own moonlight).
    moon_light: f32,
    /// The sky scene's aurora object's light and opacity (`WeatherView::night`, the
    /// simulation's northern lights; 0: not drawn).
    aurora: (f32, f32),
    /// The season's share where the boat is now (`WeatherView::season`; before the first
    /// one the mission's start), for the lightning.
    season: f64,
    /// Lightning, lens drops and the cloud transition from the data
    /// (`documentation/rendering/storm.md`, "Lightning"); handed to the renderer once.
    storm: Option<opensh_app::storm::StormLook>,
    /// The rain's drops at full strength: the sky scene's `Rain` `DropsNumber` (*data*,
    /// `opensh_world::storm::RainData`; `None` without it: the renderer's cap).
    rain_drops: Option<u32>,
    storm_applied: bool,
    /// The data's caustics picture, handed to the renderer at the next [`Self::apply`].
    caustics: Option<opensh_render::TextureData>,
    /// The lightning schedule's seed (from the mission's start and place).
    storm_seed: u64,
    /// The clock up to which thunder was started ([`MissionSky::thunders`]).
    thunder_clock: std::cell::Cell<Option<f64>>,
}

/// A thunder to start: the flash's effect name, where its bolt stands (mission frame) and
/// the delay (s) its sound takes to the listener.
#[derive(Debug, Clone, PartialEq)]
pub struct Thunder {
    pub effect: String,
    pub at: DVec3,
    pub delay: f32,
}

impl MissionSky {
    /// The lightning's strength in the weather drawn ([`opensh_app::storm::storm_strength`]),
    /// only in its season on today's date where the boat is.
    fn lightning_strength(&self) -> f32 {
        opensh_app::storm::storm_strength(&self.weather, self.season)
    }

    /// The sky of a mission with weather `weather` (see [`mission_weather`]).
    pub fn new(info: MissionInfo, weather: Weather) -> Self {
        Self {
            sun: SunClock::new(info),
            weather,
            world_origin: world_origin(&info),
            water: None,
            data_sky: None,
            moon_light: 0.0,
            aurora: (0.0, 0.0),
            season: season_at_start(&info),
            storm: None,
            rain_drops: None,
            storm_applied: false,
            caustics: None,
            storm_seed: storm_seed(&info),
            thunder_clock: std::cell::Cell::new(None),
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
        self.data_sky = opensh_app::sky_data::DataSky::load(vfs, region)
            .inspect_err(|e| tracing::warn!("sky from the data: {e:#}"))
            .ok();
        self.storm = opensh_app::storm::StormLook::load(vfs);
        self.rain_drops = opensh_world::storm::RainData::load(vfs)
            .inspect_err(|e| tracing::warn!("rain from the data: {e:#}"))
            .ok()
            .and_then(|r| r.drops);
        self.caustics = opensh_app::caustics::load(vfs);
        self
    }

    /// Sets the renderer's lightning flash and lens drops for a frame
    /// (`documentation/rendering/storm.md`): the flash of
    /// the schedule's strike lit at `seconds` (simulation time), standing around `anchor`
    /// (the player's boat at sea level, render frame) and lighting the scene seen from
    /// `eye`; drops on the lens with `lens` wetness (`None`: no lens looked through; spray
    /// near the eye wets even a dry one) on the wall clock `lens_clock`.
    pub fn apply_storm(
        &mut self,
        renderer: &mut Renderer,
        seconds: f64,
        anchor: glam::Vec3,
        eye: glam::Vec3,
        lens: Option<f32>,
        lens_clock: f64,
    ) {
        let Some(storm) = self.storm.as_ref() else {
            renderer.set_lightning(None);
            renderer.set_lens_droplets(None);
            return;
        };
        if !self.storm_applied {
            storm.apply(renderer);
            self.storm_applied = true;
        }
        let flash = storm
            .strike_at(self.storm_seed, seconds, self.lightning_strength())
            .map(|(s, age)| storm.flash(&s, age, anchor, eye, self.weather.cloud_base_m));
        match &flash {
            Some(f) => renderer.set_lightning(Some(&opensh_render::LightningFrame {
                sprites: &f.sprites,
                light: f.light,
            })),
            None => renderer.set_lightning(None),
        }
        renderer.set_lens_droplets(storm.lens(lens, lens_clock).as_ref());
    }

    /// The thunders of the strikes that flashed since the last call (simulation time
    /// `seconds`; the first call starts the count): each from its bolt around `anchor` (the
    /// player's boat, mission frame) to `ears` (mission frame). A jump back in time starts
    /// the count again.
    pub fn thunders(&self, seconds: f64, anchor: DVec3, ears: DVec3) -> Vec<Thunder> {
        let Some(storm) = self.storm.as_ref() else {
            return Vec::new();
        };
        let last = self.thunder_clock.replace(Some(seconds));
        let Some(from) = last.filter(|&t| t <= seconds) else {
            return Vec::new();
        };
        let strength = self.lightning_strength();
        let ears_rel = (ears - anchor).as_vec3();
        storm
            .lightning
            .strikes_between(self.storm_seed, from, seconds, strength)
            .iter()
            .filter_map(|s| {
                let (effect, delay, at) = storm.thunder(s, glam::Vec3::ZERO, ears_rel)?;
                Some(Thunder {
                    effect: effect.to_string(),
                    at: anchor + at.as_dvec3(),
                    delay,
                })
            })
            .collect()
    }

    /// The start (simulation time) of the first flash of the schedule at or after
    /// `seconds` in the weather drawn whose strike stands in front of a camera at `eye`
    /// looking along `forward` (within about 35°) from the flashes' `anchor` (render frame);
    /// none without a storm or the data. Looks a few hundred cells ahead.
    pub fn next_flash(
        &self,
        seconds: f64,
        anchor: glam::Vec3,
        eye: glam::Vec3,
        forward: glam::Vec3,
    ) -> Option<f64> {
        let storm = self.storm.as_ref()?;
        let l = &storm.lightning;
        let strength = self.lightning_strength();
        let cell = (seconds / l.cell_s()).floor() as i64;
        let flat = glam::Vec3::new(forward.x, 0.0, forward.z).normalize_or_zero();
        (cell..cell + 400)
            .filter_map(|c| l.strike(self.storm_seed, c, strength))
            .filter(|s| s.start_s >= seconds)
            .find(|s| {
                let to = opensh_app::storm::StormLook::strike_point(anchor, s) - eye;
                glam::Vec3::new(to.x, 0.0, to.z)
                    .normalize_or_zero()
                    .dot(flat)
                    > 0.82
            })
            .map(|s| s.start_s)
    }

    /// How wet a lens in the open is in the weather drawn (0 … 1).
    pub fn lens_wetness(&self) -> f32 {
        opensh_app::storm::lens_wetness(&self.weather)
    }

    /// The weather drawn.
    pub fn weather(&self) -> &Weather {
        &self.weather
    }

    /// Replaces the weather drawn (each frame from the simulation's, [`view_weather`]).
    pub fn set_weather(&mut self, weather: Weather) {
        self.weather = weather;
    }

    /// Follows the simulation's weather: the weather drawn ([`view_weather`]), the night's
    /// moonlight (`WeatherView::night`, a data set's moon light multiplier) and its northern
    /// lights (the aurora object's light and opacity), and the season for the lightning.
    pub fn follow(&mut self, v: &opensh_sim::weather::WeatherView) {
        self.weather = view_weather(v);
        self.season = v.season;
        self.moon_light = v.night.moon_light.max(0.0) as f32;
        self.aurora = (
            v.night.aurora_light.max(0.0) as f32,
            v.night.aurora_opacity.clamp(0.0, 1.0) as f32,
        );
    }

    /// The sun's clock.
    pub fn sun(&mut self) -> &mut SunClock {
        &mut self.sun
    }

    /// The weather handed to the renderer for a frame at simulation time `seconds` with the
    /// render origin `origin` (mission frame): the weather drawn ([`Self::weather`], the
    /// one value every pass's storm terms and the lightning's strength come from), its
    /// clock, the origin's world position and the data's rain drop count.
    pub fn drawn_weather(&self, seconds: f64, origin: DVec3) -> Weather {
        let at = self.world_origin + origin;
        Weather {
            time_s: seconds,
            origin: DVec2::new(at.x, at.z),
            rain_drops: self.rain_drops,
            ..self.weather
        }
    }

    /// Sets the renderer's weather ([`Self::drawn_weather`]) and night sky for a frame, and
    /// the world clock of its animated textures; returns the frame's lighting (daylight; the
    /// renderer applies the weather to it).
    pub fn apply(&mut self, renderer: &mut Renderer, seconds: f64, origin: DVec3) -> Lighting {
        renderer.set_material_clock(seconds);
        if let Some(picture) = self.caustics.take() {
            opensh_app::caustics::apply(renderer, &picture);
        }
        renderer.set_weather(Some(&self.drawn_weather(seconds, origin)));
        renderer.set_night_sky(Some(&NightSky {
            moon_light_scale: self.moon_light,
            ..self.sun.night_sky(seconds)
        }));
        // The northern lights on the sky scene's aurora object (`sky_banks`; none in a set
        // without it).
        renderer.set_sky_aurora(self.aurora.0, self.aurora.1);
        let lighting = self.sun.lighting(seconds);
        if let Some(water) = &self.water {
            // Between the colour tables' weather types, blended (no pop as the deck turns).
            let x = weather_index(&self.weather).clamp(0.0, 2.0);
            let (lo, t) = (x.floor() as usize, x.fract());
            let elevation = self.sun.sun_elevation_deg() as f32;
            let wind = self.weather.wind.length();
            // The overcast set in rain (`storm_look`): the data has one for every deck.
            let rain = self.weather.precipitation_intensity;
            let colors = |i: usize| {
                storm_look::storm_colors(water.colors().sample(i, elevation), rain, i >= 2)
            };
            let look = water.look_of(&colors(lo), wind);
            let look = if t > 0.0 {
                blend_look(look, water.look_of(&colors(lo + 1), wind), t)
            } else {
                look
            };
            renderer.set_water_look(look);
            if let Some(sky) = self.data_sky.as_mut() {
                if let Some(images) = sky.take_images() {
                    if let Err(e) = renderer.set_sky_images(Some(&images)) {
                        tracing::warn!("sky from the data: {e}");
                    }
                    // The cloud map repeats as the data's cloud dome maps its texture.
                    renderer.set_cloud_tile(sky.cloud_tile_m());
                }
                let set = colors(lo);
                let set = if t > 0.0 {
                    set.lerp(&colors(lo + 1), t)
                } else {
                    set
                };
                // The glitter's reference: the clear weather's set at this sun height.
                let clear = water.colors().sample(0, elevation);
                // The clouds' fog by the fog level of the weather's fog.
                let fog =
                    opensh_core::visibility::fog_level_of(f64::from(self.weather.visibility_m))
                        as f32;
                renderer.set_sky_look(sky.look(elevation, &set, &clear, x, fog));
            }
        }
        lighting
    }
}

/// The season's share at the mission's start and origin.
fn season_at_start(info: &MissionInfo) -> f64 {
    use opensh_sim::weather::{season_day, season_share};
    let day = season_day(u32::from(info.start.month), u32::from(info.start.day), 0.0);
    season_share(day, Some(info.origin_lat_lon.0))
}

/// The lightning schedule's seed of a mission: its start and place, so a mission replays
/// the same flashes.
fn storm_seed(info: &MissionInfo) -> u64 {
    let t = &info.start;
    let date = (t.year as u64) << 40
        | u64::from(t.month) << 32
        | u64::from(t.day) << 24
        | u64::from(t.hour) << 16
        | u64::from(t.minute) << 8;
    let (lat, lon) = info.origin_lat_lon;
    opensh_core::rng::splitmix64(date ^ lat.to_bits() ^ lon.to_bits().rotate_left(17))
}

#[cfg(test)]
mod tests;

/// The storm's one value per frame: the weather drawn feeds the renderer and the lightning.
#[cfg(test)]
mod storm_set_tests {
    use super::*;
    use opensh_core::astro::UtcDateTime;
    use opensh_render::WeatherPreset;

    fn summer_sky(weather: Weather) -> MissionSky {
        let info = MissionInfo {
            start: UtcDateTime::new(1941, 7, 1, 0, 0, 0.0).unwrap(),
            origin_lat_lon: (55.0, -20.0),
            clock_offset_h: 0,
        };
        MissionSky::new(info, weather)
    }

    #[test]
    fn every_storm_term_comes_from_the_weather_drawn() {
        let mut sky = summer_sky(Weather::preset(WeatherPreset::Storm));
        sky.rain_drops = Some(2000);
        let drawn = sky.drawn_weather(12.5, DVec3::new(100.0, 0.0, -40.0));
        // The renderer's weather: the deck, the rain and the wind as drawn, this frame's
        // clock, and the data's drop count.
        let w = sky.weather();
        assert_eq!(drawn.storm_blend(), w.storm_blend());
        assert_eq!(drawn.overcast_blend(), w.overcast_blend());
        assert_eq!(drawn.precipitation_intensity, w.precipitation_intensity);
        assert_eq!(drawn.wind, w.wind);
        assert_eq!((drawn.time_s, drawn.rain_drops), (12.5, Some(2000)));
        assert_eq!(drawn.rain_drops_drawn(1.0), 2000);
        // The lightning's strength from the same weather.
        assert_eq!(sky.lightning_strength(), 1.0);
        assert_eq!(
            sky.lightning_strength(),
            opensh_app::storm::storm_strength(&drawn, 1.0)
        );
        // A new weather reaches both at once: nothing keeps the storm's.
        sky.set_weather(Weather::preset(WeatherPreset::Clear));
        let clear = sky.drawn_weather(13.0, DVec3::ZERO);
        assert_eq!((clear.storm_blend(), clear.overcast_blend()), (0.0, 0.0));
        assert_eq!(clear.rain_drops_drawn(1.0), 0);
        assert_eq!(sky.lightning_strength(), 0.0);
    }

    #[test]
    fn the_lightning_season_is_the_boats_own() {
        // A patrol that set out in March meets thunderstorms in May, and in the south in
        // January.
        let march = MissionInfo {
            start: UtcDateTime::new(1941, 3, 20, 0, 0, 0.0).unwrap(),
            origin_lat_lon: (54.0, 10.0),
            clock_offset_h: 0,
        };
        let mut sky = MissionSky::new(march, Weather::preset(WeatherPreset::Storm));
        assert_eq!(sky.lightning_strength(), 0.0);
        let state = opensh_sim::SimState::new(1);
        let mut w = opensh_sim::weather::DynamicWeather::new(
            opensh_sim::mission::Weather {
                clouds: 2,
                precip: 2,
                ..Default::default()
            },
            opensh_sim::weather::WeatherRules::default(),
        )
        .view(state.sea.sea_state());
        let share = |month, lat| {
            opensh_sim::weather::season_share(
                opensh_sim::weather::season_day(month, 15, 0.0),
                Some(lat),
            )
        };
        for (month, lat, strikes) in [
            (5, 54.0, true),
            (1, 54.0, false),
            (1, -35.0, true),
            (7, -35.0, false),
            (1, 2.0, true),
        ] {
            w.season = share(month, lat);
            sky.follow(&w);
            assert_eq!(sky.lightning_strength() > 0.0, strikes, "{month} at {lat}");
        }
    }
}
