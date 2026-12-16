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
//! the mission origin as the sea type (snow in the Arctic outside summer) and the mission
//! month; then every frame the simulation's changing weather ([`view_weather`] of the
//! snapshot's `WeatherView`: continuous fog, cover, deck, rain and wind, so the picture
//! follows without pops). Each frame gets the shown simulation time (rain fall, cloud
//! drift) and the world position of the render origin (clouds stay put).
//!
//! Water colours: with the data's environment tables ([`MissionSky::with_water`]) each
//! frame sets the renderer's water look for the sea region, the weather type and the sun's
//! elevation (`opensh_app::sea::WaterTables`; `documentation/rendering/README.md`, "Water look").

use glam::{DVec2, DVec3};
use opensh_app::sea::WaterTables;
use opensh_core::astro::{Observer, Refraction, greenwich_mean_sidereal_time_deg, sky_state};
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_render::sky::SkyDesc;
use opensh_render::{Lighting, MissionWeather, NightSky, Renderer, WaterLook, Weather};
use opensh_vfs::Vfs;

use crate::session::MissionInfo;

/// The fill light on outdoor models (`Lighting::ambient_fill`): the ambient on a hull side
/// turned away from the sun at least 0.4 of the direct sun's irradiance. Observed by an agent
/// playing the original stock game (2026-12-13, `notes/observed/presentation/daylight.md`):
/// a hull side turned away from the morning sun is only a little darker than the lit
/// side (sRGB about 101–115 against 114–121), where the physical sky alone leaves it at
/// about a third. *Our fit* with [`OBJECT_SUN`] to the daylight comparison, under the
/// display exposure that shows the data's sky as stored (`opensh_render::exposure`).
pub const OUTDOOR_FILL: f32 = 0.4;

/// The share of the direct sun on outdoor models (`Lighting::object_sun`, [`object_sun`];
/// the sky, the sea and the land keep the full sun) with the sun [`LOW_SUN_RANGE`]`.1` or
/// more above the horizon. *Our fit* to the daylight comparison (observed by an agent
/// playing the original stock game, `notes/observed/presentation/daylight.md`): the
/// original's sunlit hull shows about its paint's colour at every hour from 05 to 19
/// (sRGB about 115–126) and its shaded side about 0.85 of that, a flat light, where the
/// physical sun on our hulls (exposed for the same sky and sea) gave 150–172 with the sun
/// 15–40° up, abeam. Fitted under the display exposure that shows the data's sky as stored.
pub const OBJECT_SUN: f32 = 0.5;

/// The share of the direct sun on outdoor models with the sun [`LOW_SUN_RANGE`]`.0` or less
/// above the horizon. *Our fit*: there the fill is at its floor (the physical sun is weak),
/// so the original's lit hull at 05:00 and 19:00 (117, 97, 78 and 122, 107, 88 at a sun 6°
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
    let t = ((sun_elevation_deg - a) / (b - a)).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    LOW_SUN_OBJECT_SUN + (OBJECT_SUN - LOW_SUN_OBJECT_SUN) * t
}

/// Exposure multiplier at night ([`night_exposure`]), on top of the auto-exposure. *Our fit*:
/// at night the original's picture is about half as bright as ours was in sRGB everywhere
/// near the camera (observed by an agent playing the original stock game: its bridge lit by
/// nothing, the sea 7, 13, 17, `notes/observed/presentation/daylight.md`), where the eye-like
/// auto-exposure lifts a dark scene by 0.75 of its darkness.
pub const NIGHT_EXPOSURE: f32 = 0.8;
/// Sun elevations (degrees) over which the exposure falls from 1 to [`NIGHT_EXPOSURE`]: twilight
/// keeps the day's exposure (the original's 03:00 is still blue-grey).
pub const NIGHT_EXPOSURE_RANGE: (f32, f32) = (-10.5, -12.5);

/// The exposure multiplier for a sun elevation (degrees): 1 by day and through twilight,
/// falling smoothly to [`NIGHT_EXPOSURE`] at night.
pub fn night_exposure(sun_elevation_deg: f32) -> f32 {
    let (a, b) = NIGHT_EXPOSURE_RANGE;
    let t = ((sun_elevation_deg - a) / (b - a)).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    1.0 + (NIGHT_EXPOSURE - 1.0) * t
}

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

/// The renderer's weather for the simulation's weather now (`opensh_sim::weather`): the
/// continuous conditions, so a change is drawn gradually. Cloud base between the decks'
/// bases, fog layer from haze (400 m) to sea fog (200 m) as the fog thickens, wet surfaces
/// fading in with the first rain. The visibility drawn is the fog's × the night's factor
/// (`WeatherView::night`, a data set's night fog distances), as the watch's.
///
/// Fog patches: the view's conditions are the weather at the player's boat, its fog patch
/// included; the renderer thickens and thins the fog by the view's `fog_patches` relative
/// to `player` (world x/z of the player's boat, [`player_xz`]), so the drawn fog there is
/// the view's and elsewhere the patches' ratio of it, as the lookouts see. Without a
/// player position one fog everywhere.
pub fn view_weather(v: &opensh_sim::weather::WeatherView, player: Option<DVec2>) -> Weather {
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
    let heading = c.wind_heading_deg.to_radians() as f32;
    let speed = c.wind_speed.max(0.0) as f32;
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
        wind: glam::Vec3::new(heading.sin(), 0.0, -heading.cos()) * speed,
        time_s: 0.0,
        origin: DVec2::ZERO,
        fog_patches: if player.is_some() {
            v.fog_patches
        } else {
            opensh_core::fog_patches::FogPatches::NONE
        },
        fog_reference: player.unwrap_or_default(),
    }
}

/// World x/z of the player's boat in a snapshot (the fog patches' reference,
/// [`view_weather`]); `None` without a player.
pub fn player_xz(snap: &opensh_sim::snapshot::Snapshot) -> Option<DVec2> {
    let id = snap.player.as_ref()?.id;
    snap.units
        .iter()
        .find(|u| u.id == id)
        .map(|u| DVec2::new(u.position.x, u.position.z))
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
/// the origin and the month the mission's (snow, the patrol's climate). Sets the sea, the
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
    let level = |fog, clouds, precip, wind_speed| opensh_sim::mission::Weather {
        fog,
        clouds,
        precip,
        wind_heading_deg: heading,
        wind_speed,
    };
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
        let w = w.trim();
        let levels = match w.to_ascii_lowercase().as_str() {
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
                    .with_context(|| {
                        format!("weather `{w}`: a preset or fog,clouds,precip,wind")
                    })?;
                if !(4..=5).contains(&v.len()) {
                    bail!("weather `{w}`: fog,clouds,precip,wind[,heading]");
                }
                opensh_sim::mission::Weather {
                    wind_heading_deg: v.get(4).copied().unwrap_or(heading),
                    ..level(v[0] as i64, v[1] as i64, v[2] as i64, v[3])
                }
            }
        };
        out.push((opensh_sim::Tick::from_seconds(seconds), levels));
    }
    Ok(out)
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

/// The ambience's wind (m/s) and precipitation level 0..2 of the simulation's weather.
pub fn sound_weather(w: &opensh_sim::weather::WeatherView) -> (f64, i64) {
    let i = w.conditions.precip_intensity;
    (
        w.conditions.wind_speed,
        (i * 2.0).round().clamp(0.0, 2.0) as i64,
    )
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
        underwater: opensh_render::UnderwaterLook {
            extinction: a.underwater.extinction.lerp(b.underwater.extinction, t),
            albedo: a.underwater.albedo.lerp(b.underwater.albedo, t),
            light_falloff: a
                .underwater
                .light_falloff
                .lerp(b.underwater.light_falloff, t),
        },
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
    /// The drawn moonlight's multiple (`WeatherView::night`; 1 normally).
    moon_light: f32,
    /// Lightning, lens drops and the cloud transition from the data
    /// (`documentation/rendering/storm.md`, "Lightning"); handed to the renderer once.
    storm: Option<opensh_app::storm::StormLook>,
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
    /// The sky of a mission with weather `weather` (see [`mission_weather`]).
    pub fn new(info: MissionInfo, weather: Weather) -> Self {
        Self {
            sun: SunClock::new(info),
            weather,
            world_origin: world_origin(&info),
            water: None,
            data_sky: None,
            moon_light: 1.0,
            storm: None,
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
            .strike_at(self.storm_seed, seconds, &self.weather)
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
        let strength = opensh_app::storm::storm_strength(&self.weather);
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
        let strength = opensh_app::storm::storm_strength(&self.weather);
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

    /// Follows the simulation's weather: the weather drawn ([`view_weather`], its fog
    /// patches relative to `player`, the player's boat) and the night's moonlight
    /// (`WeatherView::night`, a data set's moon light multiplier).
    pub fn follow(&mut self, v: &opensh_sim::weather::WeatherView, player: Option<DVec2>) {
        self.weather = view_weather(v, player);
        self.moon_light = v.night.moon_light.max(0.0) as f32;
    }

    /// The sun's clock.
    pub fn sun(&mut self) -> &mut SunClock {
        &mut self.sun
    }

    /// Sets the renderer's weather and night sky for a frame, and the world clock of its
    /// animated textures; returns the frame's lighting (daylight; the renderer applies the
    /// weather to it).
    pub fn apply(&mut self, renderer: &mut Renderer, seconds: f64, origin: DVec3) -> Lighting {
        renderer.set_material_clock(seconds);
        if let Some(picture) = self.caustics.take() {
            opensh_app::caustics::apply(renderer, &picture);
        }
        let at = self.world_origin + origin;
        renderer.set_weather(Some(&Weather {
            time_s: seconds,
            origin: DVec2::new(at.x, at.z),
            ..self.weather
        }));
        renderer.set_night_sky(Some(&NightSky {
            moon_light_scale: self.moon_light,
            ..self.sun.night_sky(seconds)
        }));
        let lighting = self.sun.lighting(seconds);
        if let Some(water) = &self.water {
            // Between the colour tables' weather types, blended (no pop as the deck turns).
            let x = weather_index(&self.weather).clamp(0.0, 2.0);
            let (lo, t) = (x.floor() as usize, x.fract());
            let elevation = self.sun.sun_elevation_deg() as f32;
            let wind = self.weather.wind.length();
            let look = water.look(lo, elevation, wind);
            let look = if t > 0.0 {
                blend_look(look, water.look(lo + 1, elevation, wind), t)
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
                let colors = water.colors();
                let set = colors.sample(lo, elevation);
                let set = if t > 0.0 {
                    set.lerp(&colors.sample(lo + 1, elevation), t)
                } else {
                    set
                };
                // The glitter's reference: the clear weather's set at this sun height.
                let clear = colors.sample(0, elevation);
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

/// How long (s, wall clock) an optic's lens takes to shed the water after it was under the
/// sea. *Our choice* (no observation of the original's optics in rain or a heavy sea).
pub const LENS_DRY_S: f32 = 4.0;

/// How near (m) below the eye a crest must rise to throw its water on the lens (a wave
/// washing over the bridge, a periscope head just clearing the sea): full at the eye,
/// none from this far down. *Our choice*.
pub const LENS_WAVE_REACH: f32 = 1.0;

/// The water on the lens of an optic or the bridge camera (`documentation/rendering/
/// storm.md`, "Lens droplets"): the rain's wetness while the view looks through one, and
/// full after the optic was under the sea (a periscope dipped by the waves) or as wet as
/// a crest came near it ([`LENS_WAVE_REACH`]), drying over [`LENS_DRY_S`]. Spray reaching
/// the eye adds its water in the renderer. Runs on the wall clock: drops run off at their own pace whatever the
/// time compression.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LensWater {
    /// Wall clock (s) since the mission's start, the drops' clock.
    pub clock: f64,
    /// The water left from a dip (0 … 1).
    dip: f32,
}

impl LensWater {
    /// Advances by `dt` (s, wall clock) and returns the lens's wetness: `exposed` when the
    /// view looks through a lens in the open, `clearance` how far (m) the lens stands above
    /// the sea under it (below zero: under the sea, no drops then), `rain` the rain's
    /// wetness. `None` when no lens in the open is looked through.
    pub fn update(&mut self, dt: f32, exposed: bool, clearance: f32, rain: f32) -> Option<f32> {
        self.clock += f64::from(dt.max(0.0));
        if !exposed {
            self.dip = 0.0;
            return None;
        }
        if clearance < 0.0 {
            self.dip = 1.0;
            return None;
        }
        let wave = (1.0 - clearance / LENS_WAVE_REACH).clamp(0.0, 1.0);
        self.dip = (self.dip - dt.max(0.0) / LENS_DRY_S).max(wave);
        Some(rain.max(self.dip).clamp(0.0, 1.0))
    }
}

/// Whether a view looks through a lens that rain wets: the periscopes, the bridge (its
/// camera and binoculars), the UZO and the guns' sights. *Our choice*: the outside cameras
/// (external, free, ship, remote) stay dry, as the observer's rain shots from the external
/// camera show no drops.
pub fn wet_lens_view(mode: crate::view::ViewMode) -> bool {
    use crate::view::ViewMode as M;
    matches!(
        mode,
        M::Periscope | M::ObsPeriscope | M::Bridge | M::Uzo | M::DeckGun | M::Flak
    )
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
mod tests {
    use super::*;
    use opensh_core::astro::UtcDateTime;
    use opensh_render::{CloudKind, PrecipitationKind};

    fn info(month: u8) -> MissionInfo {
        MissionInfo {
            start: UtcDateTime::new(1941, month, 1, 0, 0, 0.0).unwrap(),
            origin_lat_lon: (70.0, 20.0),
            clock_offset_h: 0,
        }
    }

    #[test]
    fn the_object_sun_rises_towards_the_horizon() {
        assert_eq!(object_sun(60.0), OBJECT_SUN);
        assert_eq!(object_sun(15.0), OBJECT_SUN);
        assert_eq!(object_sun(10.0), LOW_SUN_OBJECT_SUN);
        assert_eq!(object_sun(-5.0), LOW_SUN_OBJECT_SUN);
        let mid = object_sun(12.5);
        assert!((mid - 0.5 * (OBJECT_SUN + LOW_SUN_OBJECT_SUN)).abs() < 1e-6);
        assert!(object_sun(11.0) > object_sun(14.0));
        // A flat light: the fill on a shaded side is near the direct sun on a lit one.
        const { assert!(OUTDOOR_FILL >= 0.75 * OBJECT_SUN) };
    }

    #[test]
    fn night_exposure_falls_after_the_twilight() {
        assert_eq!(night_exposure(-9.5), 1.0);
        assert!((night_exposure(-13.0) - NIGHT_EXPOSURE).abs() < 1e-6);
        assert!(night_exposure(-11.5) < 1.0 && night_exposure(-11.5) > NIGHT_EXPOSURE);
    }

    #[test]
    fn the_lens_wets_in_rain_and_after_a_dip() {
        let mut l = LensWater::default();
        assert_eq!(l.update(0.1, true, 5.0, 0.4), Some(0.4));
        assert_eq!(
            l.update(0.1, false, 5.0, 0.4),
            None,
            "outside cameras stay dry"
        );
        assert_eq!(
            l.update(0.1, true, -0.5, 0.0),
            None,
            "no drops under the sea"
        );
        let after = l.update(1.0, true, 5.0, 0.0).unwrap();
        assert!((after - (1.0 - 1.0 / LENS_DRY_S)).abs() < 1e-5);
        assert_eq!(l.update(LENS_DRY_S, true, 5.0, 0.0), Some(0.0));
        assert!((l.clock - (0.3 + 1.0 + f64::from(LENS_DRY_S))).abs() < 1e-6);
        // A crest rising near the lens throws water on it, then it dries.
        let wet = l.update(0.1, true, 0.25 * LENS_WAVE_REACH, 0.0).unwrap();
        assert!((wet - 0.75).abs() < 1e-5);
        let later = l.update(1.0, true, 5.0, 0.0).unwrap();
        assert!((later - (0.75 - 1.0 / LENS_DRY_S)).abs() < 1e-5);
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
            clock_offset_h: 0,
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
        let v = sensor_visibility(&heavy, &info(6), None);
        let want = opensh_core::visibility::FOG_LEVEL_VISIBILITY_M[3];
        assert!((v - want).abs() < 0.01 * want, "{v}");
    }

    #[test]
    fn night_sky_follows_the_clock() {
        let mut sun = SunClock::new(info(6));
        let a = sun.night_sky(0.0);
        let b = sun.night_sky(6.0 * 3600.0);
        assert_ne!(a, b, "the stars turn with the sidereal time");
    }
}
